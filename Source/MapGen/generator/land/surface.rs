//! Thin the terrain, subdivide stream banks, then seat each object using
//! the exact triangles that will be drawn. Derived from land_ground.cpp,
//! Overgrowth Online 0.52.
// SPDX-License-Identifier: Apache-2.0
use super::super::simplify;
use super::*;
use std::collections::BTreeMap;

const FINE: usize = 4;
const ROW: usize = N * FINE;
struct Workers;
impl simplify::Parallel for Workers {
    fn chunks<T: Send>(items: &mut [T], size: usize, run: impl Fn(&mut [T]) + Sync) {
        output::rows(items, size, |_, chunk| run(chunk));
    }
}

impl Land {
    fn bank_height(&self, x: f32, z: f32, edge: f32, bed: f32) -> f32 {
        let bank = self.cell(grid(x), grid(z)).bank;
        mix(
            self.height(x, z),
            bed,
            (1. - smooth(0.57, 2.1, edge)) * smooth(-1.6, -0.2, bank),
        )
    }
    pub(super) fn ground(&self, x: f32, z: f32) -> f32 {
        let project = |x: f32| ((x + H as f32) * FINE as f32).clamp(0., (ROW - 2) as f32);
        let (u, v) = (project(x), project(z));
        let (i, j) = (u as usize, v as usize);
        let a = &self.surface[j * ROW + i..];
        let b = &a[ROW..];
        if a[0].min(a[1]).min(b[0].min(b[1])) < -1e6 {
            return self.height(x, z);
        }
        let t = u - i as f32;
        mix(mix(a[0], a[1], t), mix(b[0], b[1], t), v - j as f32)
    }
}

/// Both sides of an edge use one shared decision and midpoint index.
fn refine(l: &mut Land, longest: f32, reach: f32) {
    if l.brooks.is_empty() {
        return;
    }
    let mut vertices = std::mem::take(&mut l.vertices);
    let mut middles = BTreeMap::new();
    let mut middle = |a: u32, b: u32| {
        let edge = (a.min(b), a.max(b));
        *middles.entry(edge).or_insert_with(|| {
            let [ax, _, az] = vertices[edge.0 as usize];
            let [bx, _, bz] = vertices[edge.1 as usize];
            if len(ax - bx, az - bz) > longest {
                return None;
            }
            let (x, z) = (0.5 * (ax + bx), 0.5 * (az + bz));
            let (distance, bed) = l.stream(x, z)?;
            if distance.abs() > reach {
                return None;
            }
            let id = vertices.len() as u32;
            vertices.push([x, l.bank_height(x, z, distance, bed), z]);
            Some(id)
        })
    };
    let mut next = Vec::with_capacity(l.faces.len() * 2);
    for &v in &l.faces {
        let m = [middle(v[0], v[1]), middle(v[1], v[2]), middle(v[2], v[0])];
        match m {
            [None, None, None] => next.push(v),
            [Some(a), Some(b), Some(c)] => {
                next.extend([[v[0], a, c], [a, v[1], b], [c, b, v[2]], [a, b, c]])
            }
            _ => {
                // Rotate until the split edges come first, preserving winding.
                let i = (0..3)
                    .find(|&i| m[i].is_some() && m[(i + 2) % 3].is_none())
                    .unwrap();
                let (a, b, c) = (v[i], v[(i + 1) % 3], v[(i + 2) % 3]);
                let p = m[i].unwrap();
                if let Some(q) = m[(i + 1) % 3] {
                    next.extend([[p, b, q], [a, p, q], [a, q, c]]);
                } else {
                    next.extend([[a, p, c], [p, b, c]]);
                }
            }
        }
    }
    l.faces = next;
    l.vertices = vertices;
}

fn thin(l: &mut Land) -> Result<(), String> {
    let mut points = Vec::with_capacity(N * N);
    let mut kept = 0;
    for i in 0..N {
        for j in 0..N {
            let (x, z) = (i as i32 - H, j as i32 - H);
            let y = l.cell(x, z).y;
            let (x, z) = (x as f32, z as f32);
            let stream = l.stream(x, z).filter(|&(edge, _)| edge < 2.3);
            let y = if let Some((edge, bed)) = stream {
                kept += 1;
                f64::from(l.bank_height(x, z, edge, bed))
            } else {
                ((y * 160. + 22400.5) as i32 - 22400) as f64 / 160.
            };
            points.push(([x as f64, y, z as f64], stream.is_some()));
        }
    }
    let faces = (0..2 * (N - 1) * (N - 1)).map(|index| {
        let i = (index / 2) / (N - 1);
        let j = (index / 2) % (N - 1);
        let a = (i + j * N) as u32;
        let c = a + N as u32 + 1;
        if index % 2 == 0 {
            [a, a + 1, c]
        } else {
            [a, c, c - 1]
        }
    });
    let mesh = simplify::reduce::<Workers>(points.into_iter(), faces, 70000 + 2 * kept)?;
    l.vertices = mesh
        .points
        .into_iter()
        .map(|p| p.map(|v| v as f32))
        .collect();
    l.faces = mesh.faces;
    refine(l, 1.5, 1.15);
    refine(l, 0.8, 0.42);
    l.surface = vec![-1e9; ROW * ROW];
    for &face in &l.faces {
        let [[x, y, z], [u, h, v], [r, k, s]] = face.map(|id| {
            let [x, y, z] = l.vertices[id as usize];
            let project = |p| f64::from((p + H as f32) * FINE as f32);
            [project(x), f64::from(y), project(z)]
        });
        let (bx, bz, cx, cz) = (u - x, v - z, r - x, s - z);
        let det = bx * cz - cx * bz;
        if det.abs() < 1e-7 {
            continue;
        }
        let span = |a: f64, b: f64, c: f64| {
            (a.min(b.min(c)).ceil() as usize)..=(a.max(b.max(c)).floor() as usize).min(ROW - 1)
        };
        for j in span(z, v, s) {
            for i in span(x, u, r) {
                let (px, pz) = (i as f64 - x, j as f64 - z);
                let a = (px * cz - cx * pz) / det;
                let b = (bx * pz - px * bz) / det;
                if a < -1e-6 || b < -1e-6 || a + b > 1. + 1e-6 {
                    continue;
                }
                let at = &mut l.surface[j * ROW + i];
                *at = at.max((y + a * (h - y) + b * (k - y)) as f32);
            }
        }
    }
    Ok(())
}

// Each part of the rubble pile has a separate ground contact.
const STONES: [[f32; 3]; 9] = [
    [-0.037, -0.308, 0.495],
    [0.073, -0.285, -0.035],
    [-0.163, -0.406, -0.192],
    [0.239, -0.469, 0.030],
    [-0.169, -0.444, 0.135],
    [0.261, -0.500, -0.338],
    [-0.437, -0.238, -0.046],
    [0.055, -0.257, -0.419],
    [0.472, -0.348, -0.189],
];
pub(super) fn settle(l: &mut Land) -> Result<(), String> {
    thin(l)?;
    let mut objects = std::mem::take(&mut l.objects);
    for o in &mut objects {
        let (x, z) = (o.foot.x, o.foot.z);
        let y = l.ground(x, z);
        let (radius, sink) = match o.kind {
            Kind::Tree => (1.25 * TREES[o.model].trunk * o.scale, 0.21),
            Kind::Shrub => (0.25 * o.radius, 0.10),
            _ => {
                o.foot.y += (y - l.height(x, z)).min(0.);
                continue;
            }
        };
        let mut lowest = y;
        for k in 0..8 {
            let angle = k as f32 * 0.785398;
            lowest = lowest.min(l.ground(x + radius * cos(angle), z + radius * sin(angle)));
        }
        o.foot.y = (y - sink).min(lowest - 0.06).max(y - sink - 0.75);
    }
    l.objects = objects;
    let mut props = std::mem::take(&mut l.props);
    let mut post = 0.;
    for p in &mut props {
        let (h, before) = (p.scale.y * p.mesh.height, p.centre.y);
        let gap = |q: Point| q.y - l.ground(q.x, q.z);
        match p.support {
            Support::Tread => continue,
            Support::Mounted => {
                p.centre.y += post;
                continue;
            }
            Support::Span => {
                let a = gap(p.local(-0.41, -0.5, 0.));
                let b = gap(p.local(0.41, -0.5, 0.));
                p.centre.y -= (a.max(b) + 0.1 * h).max(0.);
            }
            Support::Soil => {
                let contact = |p: &Prop| p.local(p.mesh.contact_x, -0.5, p.mesh.contact_z);
                let v = contact(p);
                p.centre.y += l.ground(v.x, v.z) - l.height(v.x, v.z);
                p.centre.y -= (gap(contact(p)) + (0.15 * h).min(0.03)).max(0.);
                let mut lifted = 0f32;
                for a in [-0.3, 0.3] {
                    for b in [-0.3, 0.3] {
                        lifted = lifted.max(gap(p.local(a, -0.5, b)));
                    }
                }
                p.centre.y -= (lifted - 0.03).max(0.).min(0.25 * h);
                if p.mesh.file.contains("rubble") {
                    let mut hung = -0.03f32;
                    for [x, y, z] in STONES {
                        hung = hung.max(gap(p.local(x, y, z)));
                    }
                    p.centre.y -= (hung + 0.03).min(0.6 * h);
                }
            }
        }
        post = p.centre.y - before;
    }
    l.props = props;
    Ok(())
}
