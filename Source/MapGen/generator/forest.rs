//! Combine the installed tree prefabs into a small number of material
//! batches and make two lower-detail crowns. Derived from tree_baker.cpp
//! and land_trees.cpp in Overgrowth Online 0.52.
// SPDX-License-Identifier: Apache-2.0

mod mesh;
use super::output::Files;
use mesh::*;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

const SPECIES: [(&str, &str); 7] = [
    ("elm_small", "elm_small"),
    ("elm_large", "elm_large"),
    ("elm_dead", "elm_dead"),
    ("fir_tree", "fir_tree"),
    ("fir_tree_sparse", "fir_tree_sparse"),
    ("fir_dead", "fir_dead"),
    ("pine", "temperate/med_dirty_pineneedles"),
];
pub(super) struct Part {
    pub file: String,
    pub centre: [f64; 3],
    pub tint: [f64; 3],
    near: u32,
    far: u32,
}
pub(super) struct Forest {
    pub files: Files,
    species: Vec<Vec<Part>>,
}

#[derive(Clone, Copy)]
pub(super) enum Detail {
    /// Keep the near crown on a centrepiece a fighter can see throughout the fight.
    Whole,
    /// Select a crown according to viewer distance.
    Normal,
    /// A far silhouette outside the play area.
    Distant,
}

impl Forest {
    pub(super) fn parts(
        &self,
        id: usize,
        mode: Detail,
        mut add: impl FnMut(&str, [f64; 3], [f64; 3], bool),
    ) {
        let parts = &self.species[id];
        for (i, part) in parts.iter().enumerate() {
            let last = i == parts.len() - 1;
            match mode {
                Detail::Distant if i != 0 && !last => continue,
                Detail::Normal if last => continue,
                Detail::Whole if last || part.near > 0 => continue,
                _ => {}
            }
            let bark = i == 0 || part.file.contains("_more") || id == 2 || id == 5;
            if matches!(mode, Detail::Whole) && part.far == 60 {
                add(
                    &part.file.replace("_leaves.xml", "_leaves_whole.xml"),
                    part.centre,
                    part.tint,
                    bark,
                );
            } else {
                add(&part.file, part.centre, part.tint, bark);
            }
        }
    }
    pub(super) fn bake(game: &Path) -> Result<Self, String> {
        let mut files = Vec::new();
        let mut cache = BTreeMap::new();
        let mut species = Vec::new();
        for (name, source) in SPECIES {
            let prefab = read_asset(
                game,
                &format!("Data/Objects/Plants/Trees/prefabs/{source}.xml"),
            )?;
            let mut groups: BTreeMap<String, Group> = BTreeMap::new();
            for rest in prefab.split("<EnvObject ").skip(1) {
                let tag = rest.split('>').next().unwrap_or_default();
                let file = attribute(tag, "type_file")
                    .ok_or_else(|| format!("Missing tree object in {name}"))?;
                if !cache.contains_key(file) {
                    let xml = read_asset(game, file)?;
                    let model =
                        node(&xml, "Model").ok_or_else(|| format!("Missing model in {file}"))?;
                    let mesh = read_obj(&read_asset(game, model)?)
                        .ok_or_else(|| format!("Invalid model {model}"))?;
                    cache.insert(file.to_owned(), (xml, mesh));
                }
                let (xml, mesh) = &cache[file];
                let material = node(xml, "ColorMap").unwrap_or_default();
                let shader = node(xml, "ShaderName").unwrap_or_default();
                let group = groups
                    .entry(format!("{material}|{shader}"))
                    .or_insert_with(|| Group {
                        xml: xml.clone(),
                        leaf: shader.starts_with("plant"),
                        ..Group::default()
                    });
                group.append(tag, mesh)?;
            }
            let groups: Vec<_> = groups.into_values().collect();
            let trunk = groups
                .iter()
                .filter(|g| !g.leaf)
                .min_by(|a, b| a.bounds.lo.1.total_cmp(&b.bounds.lo.1));
            let crown = groups
                .iter()
                .filter(|g| g.leaf)
                .max_by(|a, b| a.area.total_cmp(&b.area));
            let (Some(trunk), Some(crown)) = (trunk, crown) else {
                return Err(format!("No trunk or crown in {name}"));
            };
            let mut foot = Bounds::default();
            let bottom = trunk.bounds.lo.1;
            let cut = bottom + trunk.bounds.size().1 * 0.04;
            for tri in &trunk.tris {
                for c in tri.corners {
                    if c.p.1 < cut {
                        foot.include(c.p);
                    }
                }
            }
            let origin = V(foot.centre().0, bottom, foot.centre().2);
            let mut parts = Vec::new();
            let mut put = |suffix: &str,
                           g: &Group,
                           tris: &[Triangle],
                           near: u32,
                           far: u32|
             -> Result<(), String> {
                let id = format!("{name}_{suffix}");
                let model = format!("Data/Models/_gen/wood/{id}.obj");
                let file = format!("Data/Objects/_gen/wood/{id}.xml");
                let centre = Bounds::of(tris).centre();
                let tint = g.tint.map(|c| c / g.area.max(1e-9));
                files.push((model.clone(), write_obj(tris, centre)));
                files.push((file.clone(), g.object(&model, near, far)?));
                if suffix == "leaves" {
                    files.push((
                        file.replace("_leaves.xml", "_leaves_whole.xml"),
                        g.object(&model, 0, 0)?,
                    ));
                }
                parts.push(Part {
                    file,
                    centre: (centre - origin).xyz(),
                    tint,
                    near,
                    far,
                });
                Ok(())
            };
            put("trunk", trunk, &trunk.tris, 0, 1000)?;
            let wood = groups
                .iter()
                .filter(|g| !g.leaf)
                .map(|g| g.area)
                .sum::<f64>();
            let mut n = 0;
            for g in &groups {
                if !std::ptr::eq(g, trunk)
                    && !std::ptr::eq(g, crown)
                    && g.area > 0.1 * if g.leaf { crown.area } else { wood }
                {
                    n += 1;
                    put(&format!("more{n}"), g, &g.tris, 0, 180)?;
                }
            }
            let mut leaves = crown.tris.clone();
            let mut mid = thinner(&leaves, crown.count, 250.max(leaves.len() / 5), 2.2);
            let mut far = thinner(&leaves, crown.count, 100, 4.);
            shade(&mut leaves, 0.5);
            shade(&mut mid, 0.65);
            shade(&mut far, 0.8);
            put("leaves", crown, &leaves, 0, 60)?;
            put("leaves_mid", crown, &mid, 60, 180)?;
            put("far", crown, &far, 180, 0)?;
            put("far_only", crown, &far, 0, 0)?;
            species.push(parts);
        }
        let flower = read_asset(
            game,
            "Data/Objects/Plants/Groundcover/wildflowers/blue_wildflower.xml",
        )?;
        for colour in ["yellow", "white", "pink"] {
            files.push((
                format!("Data/Objects/_gen/wood/flower_{colour}.xml"),
                flower.as_bytes().to_vec(),
            ));
        }
        Ok(Self { files, species })
    }
}

/// The stock XML mixes the case of asset names. Prefer an exact match,
/// then resolve one path component at a time on case-sensitive systems.
fn resolve(game: &Path, relative: &str) -> Option<PathBuf> {
    if !relative.starts_with("Data/") || relative.contains([':', '\\']) {
        return None;
    }
    let mut path = game.to_path_buf();
    for part in relative.split('/') {
        if part.is_empty() || part == "." || part == ".." {
            return None;
        }
        let exact = path.join(part);
        path = if exact.exists() {
            exact
        } else {
            std::fs::read_dir(path)
                .ok()?
                .filter_map(Result::ok)
                .filter(|entry| {
                    entry
                        .file_name()
                        .to_string_lossy()
                        .eq_ignore_ascii_case(part)
                })
                .map(|entry| entry.path())
                .min()?
        };
    }
    Some(path)
}
fn read_asset(game: &Path, name: &str) -> Result<String, String> {
    let path = resolve(game, name).ok_or_else(|| format!("Missing installed asset {name}"))?;
    std::fs::read_to_string(&path)
        .map(|s| s.replace("\r\n", "\n"))
        .map_err(|e| format!("Cannot read {name}: {e}"))
}

fn node<'a>(xml: &'a str, name: &str) -> Option<&'a str> {
    Some(
        xml.split_once(&format!("<{name}>"))?
            .1
            .split_once(&format!("</{name}>"))?
            .0
            .trim(),
    )
}
fn attribute<'a>(tag: &'a str, key: &str) -> Option<&'a str> {
    let key = format!("{key}=\"");
    tag.match_indices(&key)
        .find(|&(i, _)| i == 0 || tag.as_bytes()[i - 1].is_ascii_whitespace())
        .and_then(|(i, _)| tag[i + key.len()..].split_once('"').map(|(value, _)| value))
}

#[derive(Default)]
struct Group {
    xml: String,
    leaf: bool,
    turned: bool,
    tris: Vec<Triangle>,
    count: usize,
    bounds: Bounds,
    area: f64,
    tint: [f64; 3],
}
impl Group {
    fn append(&mut self, tag: &str, mesh: &Mesh) -> Result<(), String> {
        let value = |key: &str, default: f64| {
            attribute(tag, key)
                .and_then(|s| s.parse::<f64>().ok())
                .filter(|x| x.is_finite())
                .unwrap_or(default)
        };
        let pos = V(value("t0", 0.), value("t1", 0.), value("t2", 0.));
        let V(sx, sy, sz) = V(value("s0", 1.), value("s1", 1.), value("s2", 1.));
        if sx == 0. || sy == 0. || sz == 0. {
            return Err("Zero scale in tree prefab".into());
        }
        let q = V(value("q0", 0.), value("q1", 0.), value("q2", 0.));
        let w = value("q3", 1.);
        // Some older prefabs store a column-major transform instead of a quaternion.
        let matrix = attribute(tag, "q0").is_none() && attribute(tag, "r0").is_some();
        let r: [f64; 11] =
            std::array::from_fn(|i| value(&format!("r{i}"), if i % 5 == 0 { 1. } else { 0. }));
        self.turned |= if matrix {
            [1, 2, 4, 6, 8, 9].iter().map(|&i| r[i].abs()).sum::<f64>() > 0.02
        } else {
            q.0.abs() + q.1.abs() + q.2.abs() > 0.02
        };
        let turn = |v: V| {
            if matrix {
                let row = |i: usize| r[i] * v.0 + r[i + 4] * v.1 + r[i + 8] * v.2;
                V(row(0), row(1), row(2))
            } else {
                let a = q.cross(v) * 2.;
                v + a * w + q.cross(a)
            }
        };
        let mut area = 0.;
        for mut tri in mesh.tris.iter().copied() {
            for c in &mut tri.corners {
                c.p = pos + turn(V(c.p.0 * sx, c.p.1 * sy, c.p.2 * sz));
                c.n = turn(V(c.n.0 / sx, c.n.1 / sy, c.n.2 / sz)).unit();
                self.bounds.include(c.p);
            }
            tri.group += self.count;
            area += tri.area();
            self.tris.push(tri);
        }
        self.area += area;
        self.count += mesh.count;
        for (i, key) in ["color_r", "color_g", "color_b"].iter().enumerate() {
            self.tint[i] += area * value(key, 1.);
        }
        Ok(())
    }
    fn object(&self, model: &str, near: u32, far: u32) -> Result<Vec<u8>, String> {
        let xml = &self.xml;
        let source = node(xml, "Model").ok_or("Missing tree model")?;
        let mut s = xml.replacen(source, model, 1);
        if self.turned && !self.leaf {
            let shader = node(&s, "ShaderName").ok_or("Missing tree shader")?;
            // Keep old shader aliases and their material inputs together.
            // Dropping DETAILMAP4 leaves a merged fir sampling its pale
            // tint mask directly instead of the four bark textures.
            let base = match shader {
                "detailmap4" => "envobject #DETAILMAP4 #TANGENT",
                "detailmap4tangent" => "envobject #DETAILMAP4 #TANGENT #BASE_TANGENT",
                other if other.starts_with("envobject") => other,
                _ => "envobject #TANGENT",
            };
            s = s.replacen(shader, &format!("{base} #TURNED"), 1);
        }
        if near > 0 || far > 0 {
            let end = s.rfind("</Object>").ok_or("Incomplete tree object")?;
            s.insert_str(
                end,
                &format!("\t<DrawRange near=\"{near}\" far=\"{far}\"/>\n"),
            );
        }
        Ok(s.into_bytes())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn prefab_references_are_data_relative() {
        let root = Path::new(".");
        for s in [
            "Data/../LICENSE",
            "file.xml",
            "Data/C:/bad.xml",
            "Data/\\bad.xml",
            "Data//x.xml",
        ] {
            assert!(resolve(root, s).is_none());
        }
        assert_eq!(attribute(" foo_r0=\"3\" r0=\"1\"", "r0"), Some("1"));
    }
}
