// SPDX-License-Identifier: MIT
//! Fast Quadric Mesh Simplification, after Sven Forstmann (2014) and
//! Chris Rorden's minimal version. See FQMS-LICENSE.txt in Lichenthrope
//! or Tools/package/licenses/FastQuadricMeshSimplification.txt in Overdone.
//! Adapted to Rust for Lichenthrope and extended with protected vertices
//! for Overgrowth Online's landscape generator.
//!
//! The face order selects the winning edge when two collapses overlap.
//! Keep the original traversal, rounding, border policy and tie breaks.
//! All work buffers belong to one invocation. Loading one terrain cannot
//! append references to another or retain a previous map's allocations.
use std::ops::{Add, Index, IndexMut, Range, Sub};

#[derive(Clone, Copy, Default, Debug, PartialEq)]
struct Point([f64; 3]);
impl Add for Point {
    type Output = Self;
    fn add(self, b: Self) -> Self {
        Self(std::array::from_fn(|i| self.0[i] + b.0[i]))
    }
}
impl Sub for Point {
    type Output = Self;
    fn sub(self, b: Self) -> Self {
        Self(std::array::from_fn(|i| self.0[i] - b.0[i]))
    }
}
impl Point {
    fn dot(self, Self([x, y, z]): Self) -> f64 {
        x * self.0[0] + y * self.0[1] + z * self.0[2]
    }
    fn cross(self, Self([x, y, z]): Self) -> Self {
        let [a, b, c] = self.0;
        Self([b * z - c * y, c * x - a * z, a * y - b * x])
    }
    fn unit(self) -> Self {
        let len = self.dot(self).sqrt();
        Self(self.0.map(|x| x / len))
    }
}

/// Upper triangle of the symmetric error matrix for a set of planes.
#[derive(Clone, Copy, Default)]
struct Quadric([f64; 10]);
impl Add for Quadric {
    type Output = Self;
    fn add(self, b: Self) -> Self {
        Self(std::array::from_fn(|i| self.0[i] + b.0[i]))
    }
}
impl Quadric {
    fn plane(n: Point, p: Point) -> Self {
        let [a, b, c] = n.0;
        let d = -n.dot(p);
        Self([
            a * a,
            a * b,
            a * c,
            a * d,
            b * b,
            b * c,
            b * d,
            c * c,
            c * d,
            d * d,
        ])
    }
    fn det(self, [a, b, c, d, e, f, g, h, i]: [usize; 9]) -> f64 {
        let m = self.0;
        m[a] * m[e] * m[i] + m[c] * m[d] * m[h] + m[b] * m[f] * m[g]
            - m[c] * m[e] * m[g]
            - m[a] * m[f] * m[h]
            - m[b] * m[d] * m[i]
    }
    fn error(self, Point([x, y, z]): Point) -> f64 {
        let m = self.0;
        m[0] * x * x
            + 2.0 * m[1] * x * y
            + 2.0 * m[2] * x * z
            + 2.0 * m[3] * x
            + m[4] * y * y
            + 2.0 * m[5] * y * z
            + 2.0 * m[6] * y
            + m[7] * z * z
            + 2.0 * m[8] * z
            + m[9]
    }
}

#[derive(Default)]
struct Vertex {
    p: Point,
    q: Quadric,
    begin: usize,
    count: usize,
    border: bool,
    keep: bool,
}
impl Vertex {
    fn refs(&self) -> Range<usize> {
        self.begin..self.begin + self.count
    }
    fn collapse(&self, b: &Self) -> (f64, Point) {
        let q = self.q + b.q;
        let det = q.det([0, 1, 2, 1, 4, 5, 2, 5, 7]);
        if det != 0.0 && !(self.border && b.border) {
            let p = Point([
                -1.0 / det * q.det([1, 2, 3, 4, 5, 6, 5, 7, 8]),
                1.0 / det * q.det([0, 2, 3, 1, 5, 6, 2, 7, 8]),
                -1.0 / det * q.det([0, 1, 3, 1, 4, 6, 2, 5, 8]),
            ]);
            return (q.error(p), p);
        }
        // The original assigns in order on equality. The midpoint wins
        // a tie, then the second endpoint, then the first.
        let middle = Point((self.p + b.p).0.map(|x| x / 2.0));
        let ea = q.error(self.p);
        let eb = q.error(b.p);
        let em = q.error(middle);
        let cost = ea.min(eb.min(em));
        let p = if em == cost {
            middle
        } else if eb == cost {
            b.p
        } else {
            self.p
        };
        (cost, p)
    }
}

#[derive(Default)]
struct Triangle {
    ids: [u32; 3],
    normal: Point,
    cost: [f64; 3],
    deleted: bool,
    // A changed corner invalidates only its two incident edges. No face
    // with a modified corner is eligible again during the current pass.
    changed: u8,
}
impl Triangle {
    fn update(&mut self, v: &Vertices) {
        let [a, b, c] = self.ids;
        if self.changed & 0b011 != 0 {
            self.cost[0] = v[a].collapse(&v[b]).0;
        }
        if self.changed & 0b110 != 0 {
            self.cost[1] = v[b].collapse(&v[c]).0;
        }
        if self.changed & 0b101 != 0 {
            self.cost[2] = v[c].collapse(&v[a]).0;
        }
        self.changed = 0;
    }
}
struct Vertices(Vec<Vertex>);
impl Index<u32> for Vertices {
    type Output = Vertex;
    fn index(&self, i: u32) -> &Vertex {
        &self.0[i as usize]
    }
}
impl IndexMut<u32> for Vertices {
    fn index_mut(&mut self, i: u32) -> &mut Vertex {
        &mut self.0[i as usize]
    }
}

#[derive(Default, Clone, Copy)]
struct Corner {
    face: u32,
    slot: u32,
}
struct Work {
    v: Vertices,
    faces: Vec<Triangle>,
    refs: Vec<Corner>,
    removed: usize,
}

impl Work {
    fn index(&mut self) {
        self.faces.retain(|t| !t.deleted);
        for v in &mut self.v.0 {
            v.count = 0;
        }
        for t in &self.faces {
            for id in t.ids {
                self.v[id].count += 1;
            }
        }
        let mut tail = 0;
        for v in &mut self.v.0 {
            v.begin = tail;
            tail += v.count;
            v.count = 0;
        }
        self.refs.resize(tail, Corner::default());
        for (n, t) in self.faces.iter().enumerate() {
            for (s, id) in t.ids.iter().enumerate() {
                let v = &mut self.v[*id];
                self.refs[v.begin + v.count] = Corner {
                    face: n as u32,
                    slot: s as u32,
                };
                v.count += 1;
            }
        }
    }

    fn find_borders(&mut self) {
        let mut neighbors: Vec<(u32, u32)> = Vec::new();
        for i in 0..self.v.0.len() {
            neighbors.clear();
            for corner in &self.refs[self.v.0[i].refs()] {
                for id in self.faces[corner.face as usize].ids {
                    if let Some((_, count)) = neighbors.iter_mut().find(|x| x.0 == id) {
                        *count += 1;
                    } else {
                        neighbors.push((id, 1));
                    }
                }
            }
            for &(id, count) in &neighbors {
                if count == 1 {
                    self.v[id].border = true;
                }
            }
        }
    }

    fn planes<P: Parallel>(&mut self) {
        P::chunks(&mut self.faces, 2048, |faces| {
            for t in faces {
                let [a, b, c] = t.ids.map(|id| self.v[id].p);
                t.normal = (b - a).cross(c - a).unit();
            }
        });
        for t in &self.faces {
            let q = Quadric::plane(t.normal, self.v[t.ids[0]].p);
            // Faces contribute in input order. Even a parallel reduction
            // over a fixed set of planes would change the rounding here.
            for id in t.ids {
                self.v[id].q = self.v[id].q + q;
            }
        }
    }

    fn costs<P: Parallel>(&mut self) {
        // All redirects in the previous pass are now committed. A triangle
        // touched several times only needs the last cost. The topology and
        // vertex quadrics stay frozen until every worker returns.
        P::chunks(&mut self.faces, 1024, |faces| {
            for t in faces {
                if t.changed != 0 && !t.deleted {
                    t.update(&self.v);
                }
            }
        });
    }

    // Validate a proposal against the unchanged neighborhood. A face with
    // both endpoints disappears. All surviving faces must keep orientation.
    fn valid(&self, p: Point, from: u32, other: u32, erase: &mut Vec<bool>) -> bool {
        erase.clear();
        for &Corner { face, slot } in &self.refs[self.v[from].refs()] {
            let t = &self.faces[face as usize];
            let a = t.ids[(slot as usize + 1) % 3];
            let b = t.ids[(slot as usize + 2) % 3];
            let remove = t.deleted || a == other || b == other;
            erase.push(remove);
            if remove {
                continue;
            }
            let u = (self.v[a].p - p).unit();
            let v = (self.v[b].p - p).unit();
            if u.dot(v).abs() > 0.999 || u.cross(v).unit().dot(t.normal) < 0.2 {
                return false;
            }
        }
        true
    }
    fn redirect(&mut self, source: u32, to: u32, erase: &[bool]) {
        for (i, &remove) in self.v[source].refs().zip(erase) {
            let corner = self.refs[i];
            let t = &mut self.faces[corner.face as usize];
            if t.deleted {
                continue;
            }
            if remove {
                t.deleted = true;
                self.removed += 1;
            } else {
                t.ids[corner.slot as usize] = to;
                t.changed |= 1 << corner.slot;
                self.refs.push(corner);
            }
        }
    }
    fn commit(&mut self, a: u32, b: u32, p: Point, erase_a: &[bool], erase_b: &[bool]) {
        self.v[a].p = p;
        self.v[a].q = self.v[b].q + self.v[a].q;
        let begin = self.refs.len();
        self.redirect(a, a, erase_a);
        self.redirect(b, a, erase_b);
        let count = self.refs.len() - begin;
        let v = &mut self.v[a];
        if count <= v.count {
            self.refs.copy_within(begin.., v.begin);
            self.refs.truncate(begin);
        } else {
            v.begin = begin;
        }
        v.count = count;
    }

    fn reduce<P: Parallel>(&mut self, target: usize, borders_known: bool) {
        let initial = self.faces.len();
        let mut left = vec![];
        let mut right = vec![];
        for iteration in 0..100u64 {
            if initial - self.removed <= target {
                return;
            }
            if iteration % 5 == 0 {
                self.index();
            }
            if iteration == 0 {
                if !borders_known {
                    self.find_borders();
                }
                self.planes::<P>();
            }
            self.costs::<P>();
            // The game always uses exponent seven. 102^7 still fits
            // exactly in a double and doesn't need platform libm pow().
            let threshold = 1.0e-9 * (iteration + 3).pow(7) as f64;
            for i in 0..self.faces.len() {
                let t = &self.faces[i];
                if t.deleted || t.changed != 0 || t.cost.iter().all(|&c| c >= threshold) {
                    continue;
                }
                for s in 0..3 {
                    if t.cost[s] < threshold {
                        let a = t.ids[s];
                        let b = t.ids[(s + 1) % 3];
                        if self.v[a].keep || self.v[b].keep || self.v[a].border != self.v[b].border
                        {
                            continue;
                        }
                        let p = self.v[a].collapse(&self.v[b]).1;
                        if self.valid(p, a, b, &mut left) && self.valid(p, b, a, &mut right) {
                            self.commit(a, b, p, &left, &right);
                            break;
                        }
                    }
                }
                if initial - self.removed <= target {
                    return;
                }
            }
        }
    }

    fn compact(mut self, order: impl Iterator<Item = usize>) -> Mesh {
        drop(self.refs);
        self.faces.retain(|t| !t.deleted);
        for v in &mut self.v.0 {
            v.count = 0;
        }
        for face in &self.faces {
            for id in face.ids {
                self.v[id].count = 1;
            }
        }
        let mut points = Vec::new();
        for i in order {
            let v = &mut self.v.0[i];
            if v.count != 0 {
                v.begin = points.len();
                points.push(v.p.0);
            }
        }
        let faces = self
            .faces
            .into_iter()
            .map(|t| t.ids.map(|i| self.v[i].begin as u32))
            .collect();
        Mesh { points, faces }
    }
}

pub(crate) struct Mesh {
    pub(crate) points: Vec<[f64; 3]>,
    pub(crate) faces: Vec<[u32; 3]>,
}

/// Parallelize read-only cost evaluation, never the ordered edge collapses.
pub(crate) trait Parallel {
    fn chunks<T: Send>(items: &mut [T], size: usize, run: impl Fn(&mut [T]) + Sync);
}

// Lichenthrope also calls this for arbitrary terrain meshes. Overdone's
// native model loader uses its own reducer for those.
#[allow(dead_code)]
pub(crate) fn reduce<P: Parallel>(
    points: impl ExactSizeIterator<Item = ([f64; 3], bool)>,
    faces: impl ExactSizeIterator<Item = [u32; 3]>,
    target: usize,
) -> Result<Mesh, &'static str> {
    if points.len() > u32::MAX as usize || faces.len() > i32::MAX as usize {
        return Err("invalid terrain size");
    }
    let v = Vertices(
        points
            .map(|(p, keep)| Vertex {
                p: Point(p),
                keep,
                ..Default::default()
            })
            .collect(),
    );
    let count = v.0.len();
    run::<P>(v, faces, target, false, 0..count)
}

/// The landscape emits faces by column. Keep adjacent faces' vertices
/// contiguous during collapse, then compact them in the original order.
/// The outside row and column are the only boundary of a complete grid.
pub(super) fn grid<P: Parallel>(
    points: Vec<([f64; 3], bool)>,
    width: usize,
    target: usize,
) -> Result<Mesh, &'static str> {
    if width < 2
        || width.checked_mul(width) != Some(points.len())
        || points.len() > i32::MAX as usize / 2
    {
        return Err("invalid terrain grid");
    }
    let count = points.len();
    let v = Vertices(
        points
            .into_iter()
            .enumerate()
            .map(|(i, (p, keep))| Vertex {
                p: Point(p),
                keep,
                border: i < width || i >= count - width || i % width == 0 || i % width == width - 1,
                ..Default::default()
            })
            .collect(),
    );
    let faces = (0..2 * (width - 1) * (width - 1)).map(|i| {
        let a = ((i / 2) / (width - 1) * width + (i / 2) % (width - 1)) as u32;
        let c = a + width as u32 + 1;
        if i % 2 == 0 {
            [a, c - 1, c]
        } else {
            [a, c, a + 1]
        }
    });
    let original = (0..count).map(|i| (i % width) * width + i / width);
    run::<P>(v, faces, target, true, original)
}

fn run<P: Parallel>(
    v: Vertices,
    faces: impl ExactSizeIterator<Item = [u32; 3]>,
    target: usize,
    borders_known: bool,
    order: impl Iterator<Item = usize>,
) -> Result<Mesh, &'static str> {
    let mut triangles = Vec::with_capacity(faces.len());
    for ids in faces {
        if ids.iter().any(|&id| id as usize >= v.0.len()) {
            return Err("invalid terrain indices");
        }
        triangles.push(Triangle {
            ids,
            changed: 0b111,
            ..Default::default()
        });
    }
    let mut work = Work {
        v,
        faces: triangles,
        refs: vec![],
        removed: 0,
    };
    work.reduce::<P>(target, borders_known);
    Ok(work.compact(order))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn singular_ties_prefer_the_midpoint() {
        let a = Vertex {
            p: Point([1., 3., 7.]),
            ..Default::default()
        };
        let b = Vertex {
            p: Point([-1., 7., 5.]),
            ..Default::default()
        };
        assert_eq!(a.collapse(&b), (0., Point([0., 5., 6.])));
    }

    struct Serial;
    impl Parallel for Serial {
        fn chunks<T: Send>(items: &mut [T], size: usize, run: impl Fn(&mut [T]) + Sync) {
            for chunk in items.chunks_mut(size) {
                run(chunk);
            }
        }
    }

    #[test]
    fn grid_matches_the_general_collapse_including_pinned_streams() {
        // The original heightmap traverses faces across columns, then
        // writes vertices row by row. A different tie break changes the map.
        for n in [2usize, 3, 8, 31, 64] {
            for flat in [true, false] {
                let point = |x: usize, z: usize| {
                    let y = if flat {
                        0.
                    } else {
                        ((x * x + 3 * z + x * z) % 11) as f64 / 160.
                    };
                    ([x as f64, y, z as f64], !flat && x == n / 2)
                };
                let original = (0..n * n).map(|i| point(i / n, i % n));
                let faces = (0..2 * (n - 1) * (n - 1)).map(|k| {
                    let i = k / 2 / (n - 1);
                    let j = k / 2 % (n - 1);
                    let a = (i + j * n) as u32;
                    let c = a + n as u32 + 1;
                    if k % 2 == 0 {
                        [a, a + 1, c]
                    } else {
                        [a, c, c - 1]
                    }
                });
                let target = n * n / 7;
                let expected = reduce::<Serial>(original, faces, target).unwrap();
                let packed = (0..n * n).map(|i| point(i % n, i / n)).collect();
                let mesh = grid::<Serial>(packed, n, target).unwrap();
                assert_eq!(mesh.faces, expected.faces);
                assert_eq!(mesh.points.len(), expected.points.len());
                for (a, b) in mesh.points.into_iter().zip(expected.points) {
                    assert_eq!(a.map(f64::to_bits), b.map(f64::to_bits));
                }
            }
        }
    }
}
