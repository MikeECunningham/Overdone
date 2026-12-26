//! A local cache, never a file transfer. Only the typed recipe crosses the
//! network. In particular a remote path is never used as a file to create.
// SPDX-License-Identifier: Apache-2.0

use super::{
    forest::Forest,
    output::{Files, Generated},
    recipe::{Request, LEVEL, TERRAIN},
};
use std::{
    collections::BTreeMap,
    fs,
    io::{self, Write},
    ops::Range,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

mod eviction;
struct Mount {
    game: PathBuf,
    root: PathBuf,
    forest: Forest,
    initial: u64,
    levels: BTreeMap<String, Published>,
}
struct Published {
    digest: u64,
    fixed: Arc<[Range<i32>]>,
    sites: Arc<[[f32; 3]]>,
}
static CACHE: Mutex<Option<Mount>> = Mutex::new(None);

// This is a reproducibility check, not a signature. Bind file names,
// contents and boundaries, including the trees derived from Steam assets.
fn checksum(mut state: u64, files: &Files) -> u64 {
    for (name, data) in files {
        for value in [name.as_bytes(), data.as_slice()] {
            state = super::random::mix64(state ^ value.len() as u64);
            let mut words = value.chunks_exact(8);
            for word in words.by_ref() {
                state = (state ^ u64::from_le_bytes(word.try_into().unwrap()))
                    .wrapping_mul(0x100000001b3);
            }
            for b in words.remainder() {
                state = (state ^ u64::from(*b)).wrapping_mul(0x100000001b3);
            }
        }
    }
    super::random::mix64(state)
}

fn write(root: &Path, relative: &str, data: &[u8]) -> io::Result<()> {
    let mut path = root.to_owned();
    let mut components = relative.split('/').peekable();
    while let Some(part) = components.next() {
        if part.is_empty() || part == "." || part == ".." || part.contains(['\\', ':']) {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        path.push(part);
        if components.peek().is_some() {
            if let Err(err) = fs::create_dir(&path) {
                if err.kind() != io::ErrorKind::AlreadyExists || !path.symlink_metadata()?.is_dir()
                {
                    return Err(err);
                }
            }
        }
    }
    if let Ok(info) = path.symlink_metadata() {
        if !info.is_file() {
            return Err(io::ErrorKind::AlreadyExists.into());
        }
        if info.len() == data.len() as u64 && fs::read(&path)? == data {
            return Ok(());
        }
    }
    // Publish complete files only. Preserve timestamps of unchanged inputs
    // so engine caches for navmeshes and textures stay warm.
    let tmp = path.with_extension(format!("{}.part", std::process::id()));
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&tmp)?;
    let complete = file.write_all(data);
    drop(file);
    let result = complete.and_then(|_| fs::rename(&tmp, path));
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result
}

fn save(root: &Path, files: &Files) -> Result<(), String> {
    for (name, data) in files {
        write(root, name, data).map_err(|e| format!("Cannot cache {name}: {e}"))?;
    }
    Ok(())
}

impl Mount {
    fn new(game: &Path, root: &Path) -> Result<Self, String> {
        if root.as_os_str().is_empty() || game.as_os_str().is_empty() {
            return Err("Game data or profile not mounted".into());
        }
        fs::create_dir_all(root).map_err(|e| e.to_string())?;
        let mut forest = Forest::bake(game)?;
        let initial = checksum(0x4f47454e, &forest.files);
        save(root, &forest.files)?;
        forest.files = Vec::new();
        Ok(Self {
            game: game.to_owned(),
            root: root.to_owned(),
            forest,
            initial,
            levels: BTreeMap::new(),
        })
    }
    fn materialize(
        &mut self,
        request: Request,
        expected: Option<u64>,
        attempt: u8,
    ) -> Result<String, String> {
        let base = request.base();
        let check = |digest: u64| {
            if let Some(tag) = expected {
                if digest != tag {
                    return Err(format!("Generated map differs ({base}, expected {tag:016x}, built {digest:016x}). Check the game version and the installed Overgrowth data."));
                }
            }
            Ok(format!("{base}_{digest:016x}"))
        };
        if let Some(entry) = self.levels.get(&base) {
            let stem = check(entry.digest)?;
            let level = format!("{LEVEL}{stem}.xml");
            if self.root.join(&level).is_file()
                && self.root.join(format!("{TERRAIN}{stem}_hm.png")).is_file()
            {
                return Ok(level);
            }
        }
        let Generated {
            mut files,
            fixed,
            sites,
        } = match request.generate(&base, &self.forest) {
            Ok(generated) => generated,
            Err(reason) => {
                if expected.is_none() && attempt < 5 {
                    if let Some(other) = request.next_candidate() {
                        return self.materialize(other, None, attempt + 1);
                    }
                }
                return Err(format!("Cannot generate {base}: {reason}"));
            }
        };
        let digest = checksum(self.initial, &files);
        let stem = check(digest)?;
        let level = format!("{LEVEL}{stem}.xml");
        for (name, data) in &mut files {
            *name = name.replace(&base, &stem);
            if name.ends_with(".xml") {
                *data = std::str::from_utf8(data)
                    .map_err(|e| e.to_string())?
                    .replace(&base, &stem)
                    .into_bytes();
            }
        }
        if !files.last().is_some_and(|(name, _)| name == &level) {
            return Err("Missing generated level".into());
        }
        save(&self.root, &files)?;
        eviction::published(&self.root, &stem);
        self.levels.insert(
            base,
            Published {
                digest,
                fixed: fixed.into(),
                sites: sites.into(),
            },
        );
        Ok(level)
    }
}

fn generate(
    game: &Path,
    root: &Path,
    request: Request,
    expected: Option<u64>,
) -> Result<String, String> {
    let mut slot = CACHE.lock().map_err(|_| "Generator interrupted")?;
    if !slot
        .as_ref()
        .is_some_and(|m| m.root == root && m.game == game)
    {
        *slot = Some(Mount::new(game, root)?);
    }
    slot.as_mut().unwrap().materialize(request, expected, 0)
}

/// Called once by the lobby leader before announcing a level.
pub fn prepare(game: &Path, root: &Path, request: Request) -> Result<String, String> {
    generate(game, root, request, None)
}

/// Only a complete level materialized from this exact recipe can opt in.
/// A variant sharing the heightmap can have completely different object IDs.
#[allow(dead_code)] // The Overdone FFI only generates the files.
pub fn fixed_scenery(level: &str) -> Option<Arc<[Range<i32>]>> {
    published(level.strip_prefix(LEVEL)?.strip_suffix(".xml")?, |entry| {
        entry.fixed.clone()
    })
}

// A saved variant can change the objects, but still uses its parent's
// shoreline. Validate these samples against the live scene before use.
pub(super) fn objective_sites(asset: &str) -> Option<Arc<[[f32; 3]]>> {
    let stem = asset
        .strip_prefix(LEVEL)
        .and_then(|s| s.strip_suffix(".xml"))
        .or_else(|| asset.strip_prefix(TERRAIN)?.strip_suffix("_hm.png"))?;
    published(stem, |entry| entry.sites.clone())
}

fn published<T>(stem: &str, read: impl FnOnce(&Published) -> T) -> Option<T> {
    let (request, tag) = Request::parse(stem)?;
    let slot = CACHE.lock().ok()?;
    let entry = slot.as_ref()?.levels.get(&request.base())?;
    (entry.digest == tag).then(|| read(entry))
}

/// Joining, loading a save, playing a replay, or opening a build variant
/// that kept just its parent heightmap. The comparison precedes all writes
/// to the map cache. Never accept arbitrary path components from a peer.
pub fn ensure(game: &Path, root: &Path, path: &str) -> Result<(), String> {
    let stem = path
        .strip_prefix(LEVEL)
        .and_then(|s| s.strip_suffix(".xml"))
        .or_else(|| {
            path.strip_prefix(TERRAIN)
                .and_then(|s| s.strip_suffix("_hm.png"))
        })
        .ok_or("Invalid generated map path")?;
    let (request, tag) = Request::parse(stem).ok_or("Unsupported generated map recipe")?;
    generate(game, root, request, Some(tag)).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reject_invalid_remote_path_before_any_io() {
        for name in [
            "other.xml",
            "Data/Levels/_gen/../map.xml",
            "Data/Levels/_gen/v1_a200_0000000000000001_0000000000000001.xml/../x.xml",
        ] {
            let err = ensure(Path::new(""), Path::new(""), name).unwrap_err();
            assert!(err.contains("recipe") || err.contains("path"));
        }
    }
}
