//! Bound disk use without touching authored levels, saved variants, or the
//! shared forest library. Only successfully published, reproducible recipes
//! earn a cache marker. Cleanup is best-effort, even on a read-only profile.
// SPDX-License-Identifier: Apache-2.0
use super::*;
use std::time::{SystemTime, UNIX_EPOCH};

const INDEX: &str = "Cache/Generated";
const KEEP: usize = 4;
const GRACE: u64 = 120;

fn directory(root: &Path, name: &str) -> Option<PathBuf> {
    let mut p = root.to_owned();
    for component in name.split('/') {
        p.push(component);
        if !p.symlink_metadata().ok()?.is_dir() {
            return None;
        }
    }
    Some(p)
}

// Don't derive paths from the contents of a cache file. Accept only the
// names written by the generator, its image loaders and the navmesh cache.
fn generated_suffix(dir: &str, suffix: &str) -> bool {
    match dir {
        "Data/Levels/_gen" => matches!(suffix, ".xml" | ".json"),
        "Data/LevelInfo/_gen" => suffix == "_linfo.xml",
        "Data/Objects/_gen" | "Data/Models/_gen" => {
            let Some((water, ending)) = suffix.split_once('.') else {
                return false;
            };
            matches!(
                water,
                "_water" | "_brook0" | "_brook1" | "_brook2" | "_brook3" | "_brook4" | "_brook5"
            ) && if dir == "Data/Objects/_gen" {
                ending == "xml"
            } else {
                matches!(ending, "obj" | "obj.cache")
            }
        }
        "Data/Textures/Terrain/_gen" => {
            let Some((layer, ending)) = suffix.split_once('.') else {
                return false;
            };
            matches!(
                layer,
                "_hm"
                    | "_c"
                    | "_w"
                    | "_grass"
                    | "_tall"
                    | "_flowers"
                    | "_seed"
                    | "_ferns"
                    | "_gravel"
                    | "_litter"
                    | "_yellow"
                    | "_white"
                    | "_pink"
                    | "_brush"
                    | "_tufts"
                    | "_herbs"
            ) && matches!(
                ending,
                "png"
                    | "png.ground"
                    | "png_normal.png"
                    | "png_normal.png_converted.dds"
                    | "png_converted.dds"
                    | "png_image_sample_cache"
                    | "png_hmcache"
                    | "png_hmcache_scaled"
            )
        }
        "Cache/Navigation/v2/_gen" => {
            let mut fields = suffix.split('.');
            fields.next() == Some("")
                && matches!(fields.next(), Some("bare" | "play"))
                && (0..2).all(|_| {
                    fields
                        .next()
                        .is_some_and(|s| s.len() == 32 && s.bytes().all(|b| b.is_ascii_hexdigit()))
                })
                && fields.next() == Some("nav")
                && fields.next().is_none()
        }
        _ => false,
    }
}

fn remove(root: &Path, stem: &str, stamp: &Path) {
    let Ok(modified) = stamp.symlink_metadata().and_then(|m| m.modified()) else {
        return;
    };
    if let Some(path) = directory(root, "Data/Levels/_gen") {
        if let Ok(level) = path.join(format!("{stem}.xml")).symlink_metadata() {
            // An editor or a person may have changed the level since it
            // was generated. Leave the whole set intact if so.
            if !level.is_file() || level.modified().map_or(true, |time| time > modified) {
                return;
            }
        }
    }
    let mut error = false;
    for dir in [
        "Data/Levels/_gen",
        "Data/Textures/Terrain/_gen",
        "Data/Models/_gen",
        "Data/Objects/_gen",
        "Data/LevelInfo/_gen",
        "Cache/Navigation/v2/_gen",
    ] {
        let Some(path) = directory(root, dir) else {
            continue;
        };
        let Ok(files) = fs::read_dir(path) else {
            continue;
        };
        for entry in files.flatten() {
            let filename = entry.file_name();
            if filename
                .to_str()
                .and_then(|s| s.strip_prefix(stem))
                .is_some_and(|s| generated_suffix(dir, s))
                && entry.file_type().is_ok_and(|ty| ty.is_file())
            {
                error |= fs::remove_file(entry.path()).is_err();
            }
        }
    }
    if !error {
        let _ = fs::remove_file(stamp);
    }
}

fn trim(root: &Path, current: &str, now: u64) {
    let Some(index) = directory(root, INDEX) else {
        return;
    };
    let Ok(entries) = fs::read_dir(index) else {
        return;
    };
    let mut previous = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(stem) = name.to_str().and_then(|s| s.strip_suffix(".stamp")) else {
            continue;
        };
        if stem == current || Request::parse(stem).is_none() {
            continue;
        }
        let path = entry.path();
        let Ok(info) = path.symlink_metadata() else {
            continue;
        };
        if !info.is_file() || info.len() > 20 {
            continue;
        }
        if let Some(used) = fs::read_to_string(&path)
            .ok()
            .and_then(|s| s.parse::<u64>().ok())
        {
            previous.push((used, stem.to_owned(), path));
        }
    }
    previous.sort_unstable();
    let count = previous.len().saturating_sub(KEEP - 1);
    for (used, stem, stamp) in previous.into_iter().take(count) {
        if now.saturating_sub(used) > GRACE {
            remove(root, &stem, &stamp);
        }
    }
}

pub(super) fn published(root: &Path, stem: &str) {
    let Ok(clock) = SystemTime::now().duration_since(UNIX_EPOCH) else {
        return;
    };
    let now = clock.as_secs();
    if write(
        root,
        &format!("{INDEX}/{stem}.stamp"),
        now.to_string().as_bytes(),
    )
    .is_ok()
    {
        trim(root, stem, now);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_evict_complete_older_recipes() {
        let dir = std::env::temp_dir().join(format!(
            "og-recipes-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&dir).unwrap();
        let stem = |i| format!("v1_l0_{i:016x}_c0ffee0012345678");
        let level = |i| format!("{LEVEL}{}.xml", stem(i));
        for i in 0..7 {
            write(&dir, &level(i), b"complete").unwrap();
            write(
                &dir,
                &format!("{INDEX}/{}.stamp", stem(i)),
                (10 + i).to_string().as_bytes(),
            )
            .unwrap();
        }
        let other = format!("{TERRAIN}{}_my_map.png", stem(0));
        let texture = format!("{TERRAIN}{}_hm.png.ground", stem(0));
        let nav = format!(
            "Cache/Navigation/v2/_gen/{}.play.{}.{}.nav",
            stem(0),
            "a".repeat(32),
            "b".repeat(32)
        );
        for file in [&other, &texture, &nav] {
            write(&dir, file, b"file").unwrap();
        }
        write(&dir, &format!("{INDEX}/user.stamp"), b"1").unwrap();
        write(&dir, "Data/Levels/_gen/user.xml", b"mine").unwrap();
        let edited = dir.join(level(1));
        let future = SystemTime::now() + std::time::Duration::from_secs(30);
        fs::OpenOptions::new()
            .write(true)
            .open(&edited)
            .unwrap()
            .set_modified(future)
            .unwrap();
        trim(&dir, &stem(6), 17);
        assert!(dir.join(level(0)).exists());
        trim(&dir, &stem(6), 200);
        for i in 0..7 {
            assert_eq!(dir.join(level(i)).exists(), i >= 3 || i == 1);
        }
        assert!(dir.join(other).exists() && dir.join("Data/Levels/_gen/user.xml").exists());
        assert!(!dir.join(texture).exists() && !dir.join(nav).exists());
        fs::remove_dir_all(dir).unwrap();
    }
}
