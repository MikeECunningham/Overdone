//! Trace steep bands, dress cliff faces, then add smaller groups of stone.
//! Derived from land_cover.cpp, Overgrowth Online 0.52.
// SPDX-License-Identifier: Apache-2.0
use super::stock::{BLOCK, BOULDER, CAPITAL, FACADE, PALE, PALE_SHELF, PALE_TOWER, PILLAR, SLOPE};
use super::*;

#[derive(Clone, Copy)]
pub(super) struct Face {
    pub x: f32,
    pub z: f32,
    pub nx: f32,
    pub nz: f32,
    pub width: f32,
    pub depth: f32,
    pub height: f32,
}
struct Cliffs {
    rng: Random,
    tris: usize,
    faces: Vec<Face>,
}

fn footprint(l: &mut Land, o: Object) {
    let m = &MODELS[o.model];
    let (a, b) = (1. - 2. * o.qy * o.qy, 2. * o.qy * o.qw);
    let (rx, rz) = (m.depth * o.sx * 0.5, m.width * o.sz * 0.5);
    let pad = 0.9 + 0.5 * o.height * l.dip.abs();
    let top = o.foot.y + o.height;
    let r = (o.radius + 10.) as i32;
    for z in (grid(o.foot.z) - r).max(-H)..=(grid(o.foot.z) + r).min(H - 1) {
        for x in (grid(o.foot.x) - r).max(-H)..=(grid(o.foot.x) + r).min(H - 1) {
            let c = &mut l.cells[at(x, z)];
            let (dx, dz) = (x as f32 - o.foot.x, z as f32 - o.foot.z);
            let (u, v) = ((a * dx - b * dz).abs(), (b * dx + a * dz).abs());
            let above = top + dx * l.dip - c.y;
            if above > -0.8 && u < rx + pad && v < rz + pad {
                c.blocked = true;
            }
            if o.kind == Kind::Crag && u < rx + 8. && v < rz + 6. && above < 9. && above > -9. {
                c.ledge = true;
            }
            let q = sq(u / rx) + sq(v / rz);
            if q < 0.81 {
                c.rock = c.rock.max(above - o.height * (0.06 + 0.44 * q * q));
            }
        }
    }
}

fn material(l: &Land, model: usize, x: i32, z: i32) -> usize {
    let cell = l.cell(x, z);
    let (x, z) = (x as f32, z as f32);
    let side = u32::from(x + 0.3 * z > 60. * noise(z, 7., 200., l.key.wrapping_add(90)))
        + 2 * u32::from(z - 0.3 * x > 60. * noise(x, 9., 200., l.key.wrapping_add(91)));
    let fault = x + 0.53 * z > 278. + 63. * noise(x, z, 153., l.key.wrapping_add(92));
    let model = if (l.key % 10 == side) != fault {
        match model {
            CAPITAL | SLOPE => PALE_SHELF,
            PILLAR | BOULDER => PALE_TOWER,
            _ => PALE,
        }
    } else {
        model
    };
    let shade = l.height(x + 9., z + 9.) > cell.y + 7.;
    model + usize::from(cell.bank < 34. || shade || cell.wet > 0.67)
}

impl Cliffs {
    #[allow(clippy::too_many_arguments)]
    fn put(
        &mut self,
        l: &mut Land,
        model: usize,
        x: f32,
        z: f32,
        mut yaw: f32,
        height: f32,
        bury: f32,
        kind: Kind,
    ) -> bool {
        if x.abs() > 510. || z.abs() > 510. || l.objects.len() >= 4000 {
            return false;
        }
        let id = material(l, model, grid(x), grid(z));
        let m = &MODELS[id];
        if self.tris + m.triangles > 1_500_000 {
            return false;
        }
        let sy = height / m.height;
        let r = &mut self.rng;
        let mut sx = sy * r.roll(0.81, 1.13);
        let mut sz = sy * r.roll(0.9, 1.23);
        if model == FACADE && id < PALE {
            sx = sy * r.roll(1.09, 1.37);
        }
        if id == PALE || id == PALE + 1 {
            sx = sy * r.roll(0.78, 0.93);
        }
        if matches!(model, BLOCK | CAPITAL) {
            sx = sy * r.roll(0.66, 0.86);
            sz = sy * r.roll(0.81, 1.05);
        }
        let radius = 0.5 * (len(m.depth * sx, m.width * sz) + height * l.dip.abs());
        let c = l.cell(grid(x), grid(z));
        if c.opening <= radius + 1.
            || c.bank < radius + 0.5
            || c.brook < radius + 1.
            || l.distance_to_path(x, z) < radius + 3.5
        {
            return false;
        }
        if model == SLOPE || (kind == Kind::Crag && r.chance(42)) {
            yaw += PI;
        }
        let foot = Point::new(x, l.height(x, z) - height * bury, z);
        let o = Object {
            kind,
            model: id,
            foot,
            scale: sy,
            radius,
            height,
            qy: sin(0.5 * yaw),
            qw: cos(0.5 * yaw),
            tint: r.roll(0.83, 1.04),
            distant: false,
            sx,
            sz,
            mirrored: kind == Kind::Crag && r.chance(46),
        };
        l.objects.push(o);
        self.tris += m.triangles;
        if kind == Kind::Crag {
            footprint(l, o);
        }
        true
    }
    fn finish_group(&mut self, l: &mut Land, first: usize) -> bool {
        if l.objects.len() - first < 3 {
            for o in l.objects.drain(first..) {
                self.tris -= MODELS[o.model].triangles;
            }
            return false;
        }
        for i in first..l.objects.len() {
            footprint(l, l.objects[i]);
        }
        true
    }
    fn wall_at(
        &mut self,
        l: &mut Land,
        mut x: i32,
        mut z: i32,
        direction: f32,
        gap: bool,
        mut width: f32,
    ) {
        for step in 0..24 {
            if l.objects.len() >= 2300 || self.tris >= 1_080_000 {
                return;
            }
            let y = l.cell(x, z).y;
            let (cx, cz) = (x as f32, z as f32);
            let nx = l.height(cx - 7., cz) - l.height(cx + 7., cz);
            let nz = l.height(cx, cz - 7.) - l.height(cx, cz + 7.);
            let rise = len(nx, nz);
            if rise < 8. {
                return;
            }
            let (nx, nz) = (nx / rise, nz / rise);
            let yaw = atan2(-nz, nx);
            if direction > 0. || step != 0 {
                let r = &mut self.rng;
                let id = match r.range(0, 99) {
                    0..=46 => FACADE,
                    47..=65 => BLOCK,
                    66..=80 => PILLAR,
                    _ => SLOPE,
                };
                let mut h = (10. + rise * 0.88).clamp(23., 43.) * r.roll(0.75, 1.21);
                if gap {
                    h *= 0.78;
                }
                if id == BLOCK {
                    h *= 0.72;
                }
                if id == SLOPE {
                    h *= 0.84;
                }
                let offset = r.roll(-0.65, 1.5);
                let angle = yaw + r.roll(-0.27, 0.27);
                let sink = r.roll(0.33, 0.49);
                if l.look.rims {
                    let mut top = y;
                    for j in (4..=20).step_by(4) {
                        top = top.max(l.height(cx - j as f32 * nx, cz - j as f32 * nz));
                    }
                    h = ((top + r.roll(-1.5, 1.) - y) / (1. - sink)).max(8.).min(h);
                }
                if !self.put(
                    l,
                    id,
                    cx + offset * nx,
                    cz + offset * nz,
                    angle,
                    h,
                    sink,
                    Kind::Crag,
                ) && !self.put(l, PILLAR, cx, cz, yaw, 0.73 * h, sink, Kind::Crag)
                {
                    return;
                }
                let o = l.objects.last().unwrap();
                let m = &MODELS[o.model];
                width = m.width * o.sz;
                self.faces.push(Face {
                    x: o.foot.x,
                    z: o.foot.z,
                    nx,
                    nz,
                    width,
                    depth: m.depth * o.sx,
                    height: o.height,
                });
            }
            if gap {
                return;
            }
            let stride = direction * (0.52 * width).clamp(9., 23.);
            let mut best = 0.76;
            let mut candidate = None;
            for j in (-12..=12).step_by(2) {
                let j = j as f32;
                let u = grid(cx - stride * nz + j * nx);
                let v = grid(cz + stride * nx + j * nz);
                if u.abs() > 509 || v.abs() > 509 {
                    continue;
                }
                let next = l.cell(u, v);
                let error = (next.y - y - (u - x) as f32 * l.dip).abs();
                let score = next.slope.min(3.) - 0.084 * error - 0.026 * j.abs();
                if next.rock == 0. && error < 12. && score > best {
                    best = score;
                    candidate = Some((u, v));
                }
            }
            match candidate {
                Some((u, v)) if u != x || v != z => {
                    x = u;
                    z = v;
                }
                _ => return,
            }
        }
    }
    fn walls(&mut self, l: &mut Land) {
        let mut band = Vec::new();
        for z in (-509..=509).step_by(3) {
            for x in (-509..=509).step_by(3) {
                if l.cell(x, z).slope > 1. {
                    band.push(at(x, z));
                }
            }
        }
        band.sort_by(|&a, &b| l.cells[b].slope.total_cmp(&l.cells[a].slope));
        for gap in [false, true] {
            if gap {
                band.sort_by(|&a, &b| l.cells[a].trail.total_cmp(&l.cells[b].trail));
            }
            for &i in &band {
                if l.cells[i].rock > 0. {
                    continue;
                }
                let (x, z) = coords(i);
                let mut open = 0;
                for v in (-9..=9).step_by(3) {
                    for u in (-9..=9).step_by(3) {
                        let c = l.cell((x + u).clamp(-H, H - 1), (z + v).clamp(-H, H - 1));
                        if c.slope > 0.95 && c.rock == 0. {
                            open += 1;
                        }
                    }
                }
                let minimum = if !gap {
                    18
                } else if l.cells[i].trail < 200. {
                    2
                } else {
                    6
                };
                if open < minimum {
                    continue;
                }
                let start = self.faces.len();
                self.wall_at(l, x, z, 1., gap, 0.);
                if !gap && self.faces.len() > start {
                    self.wall_at(l, x, z, -1., false, self.faces[start].width);
                }
            }
        }
    }
    fn dress(&mut self, l: &mut Land) {
        let mut faces = std::mem::take(&mut self.faces);
        for i in (1..faces.len()).rev() {
            faces.swap(i, self.rng.index(i + 1));
        }
        for f in &faces {
            if l.objects.len() >= 2770 || self.tris >= 1_190_000 {
                break;
            }
            let yaw = atan2(-f.nz, f.nx);
            let front = f.depth * 0.48;
            let mut side = 0.36 * f.width;
            let mut x = f.x + front * f.nx;
            let mut z = f.z + front * f.nz;
            let left = l.height(x + side * f.nz, z - side * f.nx);
            let right = l.height(x - side * f.nz, z + side * f.nx);
            if left < right + self.rng.roll(-4., 4.) {
                side = -side;
            }
            x -= side * f.nz;
            z += side * f.nx;
            if self.rng.chance(76) {
                let id = if self.rng.chance(79) { PILLAR } else { SLOPE };
                let h = f.height * self.rng.roll(0.57, 0.99);
                let angle = yaw + self.rng.roll(-0.36, 0.36);
                self.put(l, id, x, z, angle, h, 0.35, Kind::Crag);
            }
            if self.rng.chance(26) {
                for j in 3..=14 {
                    x = f.x - f.nx * j as f32;
                    z = f.z - f.nz * j as f32;
                    if x.abs() > 510. || z.abs() > 510. {
                        break;
                    }
                    if l.cell(grid(x), grid(z)).slope > 0.68 {
                        continue;
                    }
                    let height = self.rng.roll(5., 8.);
                    self.put(l, CAPITAL, x, z, yaw, height, 0.5, Kind::Crag);
                    break;
                }
            }
        }
        for f in &faces {
            if l.objects.len() >= 3430 || self.tris > 1_300_000 {
                break;
            }
            let first = l.objects.len();
            let mut run = 0.5 * f.depth;
            let yaw = atan2(-f.nz, f.nx);
            let mut size = self.rng.roll(5., 12.);
            let spread = self.rng.roll(-0.3, 0.3) * f.width;
            for j in 0..self.rng.range(3, 7) {
                let offset = spread + self.rng.roll(-0.27, 0.27) * (run + 2.);
                let x = f.x + run * f.nx - offset * f.nz;
                let z = f.z + run * f.nz + offset * f.nx;
                if x.abs() > 510. || z.abs() > 510. || l.cell(grid(x), grid(z)).slope > 1.1 {
                    break;
                }
                let angle = yaw + self.rng.roll(-1., 1.);
                if !self.put(
                    l,
                    if j == 0 { BLOCK } else { BOULDER },
                    x,
                    z,
                    angle,
                    size,
                    0.39,
                    Kind::Stone,
                ) {
                    break;
                }
                run += 0.63 * size;
                size *= self.rng.roll(0.54, 0.84);
            }
            self.finish_group(l, first);
        }
        self.faces = faces;
    }
    fn groups(&mut self, l: &mut Land) {
        let (mut px, mut pz) = (0, 0);
        for z in -340..=340 {
            for x in -340..=340 {
                if l.cell(x, z).y > l.cell(px, pz).y {
                    px = x;
                    pz = z;
                }
            }
        }
        let mut count = 0;
        for i in 0..1200 {
            if count >= 40 {
                break;
            }
            let mut x = self.rng.range(-401, 401);
            let mut z = self.rng.range(-401, 401);
            if i == 0 {
                x = px;
                z = pz;
            }
            let c = l.cell(x, z);
            if i > 0
                && (c.blocked || c.slope > 0.51 || c.bank < 35. || c.trail < 21. || c.opening < 23.)
            {
                continue;
            }
            let crest = 4. * c.y
                - l.cell(x - 18, z).y
                - l.cell(x + 18, z).y
                - l.cell(x, z - 18).y
                - l.cell(x, z + 18).y;
            if i > 0 && crest < 6. && (c.forest > 0.3 || !self.rng.chance(12)) {
                continue;
            }
            let angle = self.rng.roll(-3.14, 3.14);
            let mut size = if crest > 6. {
                self.rng.roll(9., 21.)
            } else {
                self.rng.roll(4., 9.)
            };
            if i == 0 {
                size = 24.;
            }
            let n = if i > 0 { self.rng.range(3, 8) } else { 7 };
            let first = l.objects.len();
            for j in 0..n {
                let along = 0.22 * size * (if j % 2 != 0 { j + 1 } else { -j }) as f32;
                let across = self.rng.roll(-0.28, 0.28) * size;
                let u = x as f32 + along * sin(angle) + across * cos(angle);
                let v = z as f32 + along * cos(angle) - across * sin(angle);
                let h = size * (1. - 0.68 * j as f32 / n as f32);
                let kind = if j == 0 {
                    if i > 0 {
                        BLOCK
                    } else {
                        FACADE
                    }
                } else if self.rng.chance(50) {
                    PILLAR
                } else {
                    BOULDER
                };
                if !self.put(l, kind, u, v, angle, h, 0.46, Kind::Stone) {
                    break;
                }
            }
            if self.finish_group(l, first) {
                count += 1;
            }
        }
        let edges = l.shoreline(438);
        for _ in 0..150.min((edges.len() as f32 * l.look.shore_rocks / 25.) as usize) {
            let e = edges[self.rng.index(edges.len())];
            let first = l.objects.len();
            let mut size = self.rng.roll(1.6, 5.3);
            for _ in 0..5 {
                let off = size * 1.2 + self.rng.roll(1., 3.);
                let side = self.rng.roll(-4., 4.);
                let angle = self.rng.roll(-3., 3.);
                if !self.put(
                    l,
                    BOULDER,
                    e.x + off * e.nx - side * e.nz,
                    e.z + off * e.nz + side * e.nx,
                    angle,
                    size,
                    0.41,
                    Kind::Stone,
                ) {
                    break;
                }
                size *= 0.73;
            }
            self.finish_group(l, first);
        }
    }
}
pub(super) fn place(l: &mut Land) -> Vec<Face> {
    let mut cliffs = Cliffs {
        rng: Random::new(l.seed, random::COVER),
        tris: 0,
        faces: Vec::new(),
    };
    cliffs.walls(l);
    cliffs.dress(l);
    cliffs.groups(l);
    cliffs.faces
}
