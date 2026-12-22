//! Read the installed OBJ sections and group adjacent leaf triangles.
//! Adapted from tree_baker.cpp, Overgrowth Online 0.52.
// SPDX-License-Identifier: Apache-2.0
use std::collections::BTreeMap;
use std::fmt::Write;
use std::ops::{Add, Mul, Sub};

#[derive(Copy, Clone, Default, Debug)]
pub(super) struct V(pub f64, pub f64, pub f64);
impl Add for V {
    type Output = Self;
    fn add(self, b: Self) -> Self {
        Self(self.0 + b.0, self.1 + b.1, self.2 + b.2)
    }
}
impl Sub for V {
    type Output = Self;
    fn sub(self, b: Self) -> Self {
        Self(self.0 - b.0, self.1 - b.1, self.2 - b.2)
    }
}
impl Mul<f64> for V {
    type Output = Self;
    fn mul(self, k: f64) -> Self {
        Self(self.0 * k, self.1 * k, self.2 * k)
    }
}
impl V {
    pub fn dot(self, b: Self) -> f64 {
        self.0 * b.0 + self.1 * b.1 + self.2 * b.2
    }
    pub fn cross(self, b: Self) -> Self {
        Self(
            self.1 * b.2 - self.2 * b.1,
            self.2 * b.0 - self.0 * b.2,
            self.0 * b.1 - self.1 * b.0,
        )
    }
    pub fn len(self) -> f64 {
        self.dot(self).sqrt()
    }
    pub fn unit(self) -> Self {
        let l = self.len();
        if l > 1e-12 {
            self * (1. / l)
        } else {
            Self(0., 1., 0.)
        }
    }
    pub fn xyz(self) -> [f64; 3] {
        [self.0, self.1, self.2]
    }
}
#[derive(Clone, Copy)]
pub(super) struct Corner {
    pub p: V,
    pub n: V,
    uv: [f64; 2],
}
#[derive(Clone, Copy)]
pub(super) struct Triangle {
    pub corners: [Corner; 3],
    pub group: usize,
}
impl Triangle {
    fn normal(&self) -> V {
        let [a, b, c] = self.corners.map(|corner| corner.p);
        (b - a).cross(c - a)
    }
    pub fn area(&self) -> f64 {
        self.normal().len() * 0.5
    }
}
pub(super) struct Mesh {
    pub tris: Vec<Triangle>,
    pub count: usize,
}
#[derive(Clone, Copy)]
pub(super) struct Bounds {
    pub lo: V,
    pub hi: V,
}
impl Default for Bounds {
    fn default() -> Self {
        let v = V(f64::MAX, f64::MAX, f64::MAX);
        Self {
            lo: v,
            hi: v * (-1.),
        }
    }
}
impl Bounds {
    pub fn include(&mut self, p: V) {
        self.lo = V(self.lo.0.min(p.0), self.lo.1.min(p.1), self.lo.2.min(p.2));
        self.hi = V(self.hi.0.max(p.0), self.hi.1.max(p.1), self.hi.2.max(p.2));
    }
    pub fn of(tris: &[Triangle]) -> Self {
        let mut b = Self::default();
        for t in tris {
            for k in &t.corners {
                b.include(k.p);
            }
        }
        b
    }
    pub fn centre(self) -> V {
        (self.lo + self.hi) * 0.5
    }
    pub fn size(self) -> V {
        self.hi - self.lo
    }
}

fn find(root: &mut [usize], mut i: usize) -> usize {
    while root[i] != i {
        root[i] = root[root[i]];
        i = root[i];
    }
    i
}

fn index(word: &str, len: usize) -> Option<usize> {
    let k = word.parse::<isize>().ok()?;
    let i = if k < 0 {
        len.checked_sub(k.unsigned_abs())?
    } else {
        (k as usize).checked_sub(1)?
    };
    (i < len).then_some(i)
}
pub(super) fn read_obj(s: &str) -> Option<Mesh> {
    let mut positions = Vec::new();
    let mut normals = Vec::new();
    let mut uvs = Vec::new();
    let mut tris = Vec::new();
    let mut joints = Vec::new();
    let mut root = Vec::new();
    let mut same = BTreeMap::new();
    let mut face = Vec::new();
    for line in s.lines() {
        let mut words = line.split_ascii_whitespace();
        let Some(kind) = words.next() else {
            continue;
        };
        match kind {
            "v" | "vn" | "vt" => {
                let mut value = || words.next()?.parse::<f64>().ok().filter(|x| x.is_finite());
                let x = value()?;
                let y = value()?;
                if kind == "vt" {
                    uvs.push([x, y]);
                    continue;
                }
                let p = V(x, y, value()?);
                if kind == "vn" {
                    normals.push(p);
                    continue;
                }
                let key = p.xyz().map(|v| (v * 10000.).round() as i64);
                let joint = *same.entry(key).or_insert_with(|| {
                    let id = root.len();
                    root.push(id);
                    id
                });
                joints.push(joint);
                positions.push(p);
            }
            "f" => {
                face.clear();
                for w in words.take_while(|w| !w.starts_with('#')) {
                    let mut parts = w.split('/');
                    let index_p = index(parts.next()?, positions.len())?;
                    let uv = parts
                        .next()
                        .and_then(|s| index(s, uvs.len()))
                        .map(|i| uvs[i])
                        .unwrap_or_default();
                    let n = parts
                        .next()
                        .and_then(|s| index(s, normals.len()))
                        .map(|i| normals[i])
                        .unwrap_or_default();
                    face.push((
                        joints[index_p],
                        Corner {
                            p: positions[index_p],
                            n,
                            uv,
                        },
                    ));
                }
                for i in 2..face.len() {
                    let three = [face[0], face[i - 1], face[i]];
                    let first = find(&mut root, three[0].0);
                    for (joint, _) in &three[1..] {
                        let other = find(&mut root, *joint);
                        root[other] = first;
                    }
                    let mut tri = Triangle {
                        corners: three.map(|c| c.1),
                        group: first,
                    };
                    let n = tri.normal().unit();
                    for c in &mut tri.corners {
                        if c.n.len() < 1e-6 {
                            c.n = n;
                        }
                    }
                    tris.push(tri);
                }
            }
            _ => {}
        }
    }
    if tris.is_empty() {
        return None;
    }
    let mut ids = BTreeMap::new();
    let centre = Bounds::of(&tris).centre();
    for tri in &mut tris {
        let n = ids.len();
        tri.group = *ids.entry(find(&mut root, tri.group)).or_insert(n);
        for k in &mut tri.corners {
            k.p = k.p - centre;
        }
    }
    Some(Mesh {
        tris,
        count: ids.len(),
    })
}

#[derive(Default)]
struct Table {
    lines: String,
    ids: BTreeMap<String, usize>,
}
impl Table {
    fn id(&mut self, line: String) -> usize {
        if let Some(&id) = self.ids.get(&line) {
            return id;
        }
        let id = self.ids.len() + 1;
        self.lines.push_str(&line);
        self.ids.insert(line, id);
        id
    }
}
pub(super) fn write_obj(tris: &[Triangle], origin: V) -> Vec<u8> {
    let mut v = Table::default();
    let mut vt = Table::default();
    let mut vn = Table::default();
    let mut faces = String::new();
    for tri in tris {
        faces.push('f');
        for c in tri.corners {
            let V(x, y, z) = c.p - origin;
            let [u, w] = c.uv;
            let V(a, b, d) = c.n;
            let i = v.id(format!("v {x:.4} {y:.4} {z:.4}\n"));
            let j = vt.id(format!("vt {u:.5} {w:.5}\n"));
            let n = vn.id(format!("vn {a:.3} {b:.3} {d:.3}\n"));
            write!(faces, " {i}/{j}/{n}").unwrap();
        }
        faces.push('\n');
    }
    (v.lines + &vt.lines + &vn.lines + &faces).into_bytes()
}

/// Keep a spread of large leaf clusters, then redistribute their area over
/// the original bounds. Reducing individual triangles would shred the leaves.
pub(super) fn thinner(tris: &[Triangle], count: usize, target: usize, limit: f64) -> Vec<Triangle> {
    #[derive(Clone, Default)]
    struct Group {
        num: usize,
        area: f64,
        centre: V,
        distance: f64,
        keep: bool,
    }
    let mut groups = vec![Group::default(); count];
    let mut total = 0.;
    for t in tris {
        let g = &mut groups[t.group];
        let area = t.area();
        g.area += area;
        g.num += 1;
        total += area;
        for c in t.corners {
            g.centre = g.centre + c.p * (1. / 3.);
        }
    }
    if total <= 1e-9 {
        return tris.to_vec();
    }
    let average = total / (count.max(1) as f64);
    for g in &mut groups {
        g.centre = g.centre * (1. / g.num.max(1) as f64);
        g.distance = 1e6;
    }
    let mut used = 0;
    let mut area = 0.;
    while used < target {
        let mut score = -1.;
        let mut best = None;
        for (i, g) in groups.iter().enumerate() {
            if g.keep || g.num == 0 {
                continue;
            }
            let value =
                g.distance * (g.area / average).min(2.).sqrt() / (1. + g.num as f64 / 12.).sqrt();
            if value > score {
                best = Some(i);
                score = value;
            }
        }
        let Some(chosen) = best else {
            break;
        };
        let g = &mut groups[chosen];
        g.keep = true;
        used += g.num;
        area += g.area;
        let centre = g.centre;
        for other in &mut groups {
            other.distance = other.distance.min((other.centre - centre).len());
        }
    }
    let factor = (total / area.max(1e-9)).sqrt().min(limit);
    let mut out = Vec::with_capacity(used);
    for tri in tris {
        let g = &groups[tri.group];
        if !g.keep {
            continue;
        }
        let mut t = *tri;
        for c in &mut t.corners {
            c.p = g.centre + (c.p - g.centre) * factor;
        }
        out.push(t);
    }
    let old = Bounds::of(tris);
    let current = Bounds::of(&out);
    let V(x, y, z) = old.size();
    let V(u, v, w) = current.size();
    for t in &mut out {
        for c in &mut t.corners {
            let d = c.p - current.centre();
            c.p = old.centre()
                + V(
                    d.0 * (x / u).min(1.),
                    d.1 * (y / v).min(1.),
                    d.2 * (z / w).min(1.),
                );
        }
    }
    out
}

pub(super) fn shade(tris: &mut [Triangle], blend: f64) {
    let bbox = Bounds::of(tris);
    let V(w, h, d) = bbox.size();
    let centre = bbox.centre() - V(0., h * 0.2, 0.);
    let radius = ((w + d) * 0.25).max(1e-6);
    let high = (h * 0.5).max(1e-6);
    for tri in tris {
        for c in &mut tri.corners {
            let d = c.p - centre;
            let out = V(d.0 / radius, d.1 / high, d.2 / radius).unit();
            let n = c.n.unit();
            let weight = if n.dot(out) < 0. {
                blend - 1.
            } else {
                1. - blend
            };
            c.n = (n * weight + out * blend).unit();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn join_seams_and_triangulate_relative_faces() {
        let mesh = read_obj("v 0 0 0\nv 1 0 0\nv 1 1 0\nv 0 1 0\nv 0 0 0\nf 1 2 3 4\nf -1 -2 -3\n")
            .unwrap();
        assert_eq!(mesh.tris.len(), 3);
        assert_eq!(mesh.count, 1);
        assert!(read_obj("v 0 0 0\nf 1 3 4").is_none());
    }
}
