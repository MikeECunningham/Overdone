//! Trail wear, fords, landmarks, windfalls and scree. Derived from
//! land_cover.cpp, Overgrowth Online 0.52. Random draws are sequenced
//! explicitly, including rejected placements.
// SPDX-License-Identifier: Apache-2.0
use super::cliffs::Face;
use super::stock::*;
use super::*;
use Support::*;

fn track(l: &mut Land, x: f32, z: f32, radius: f32, strength: f32) {
    for v in grid(z) - 3..=grid(z) + 3 {
        for u in grid(x) - 3..=grid(x) + 3 {
            let c = &mut l.cells[at(u, v)];
            let t = 1.
                - smooth(
                    radius - 0.54,
                    radius + 0.54,
                    len(u as f32 - x, v as f32 - z),
                );
            c.wear = c.wear.max(t * strength);
        }
    }
}

pub(super) struct Details<'a> {
    pub l: &'a mut Land,
    rng: Random,
    limit: usize,
}
impl<'a> Details<'a> {
    pub(super) fn new(l: &'a mut Land) -> Self {
        Self {
            rng: Random::new(l.seed, random::PATHS),
            l,
            limit: 25000,
        }
    }
    fn angle(&mut self) -> f32 {
        self.rng.roll(-3.14159, 3.14159)
    }
    fn soil(&mut self, m: &'static Model, x: f32, z: f32, yaw: f32, scale: f32, bury: f32) -> bool {
        self.put(m, x, z, yaw, scale, bury, 1., 1., Soil)
    }
    /// Fit the support plane across the model's footprint. Rotate local
    /// up after yaw, keeping the bottom pivot fixed in world space.
    #[allow(clippy::too_many_arguments)]
    fn put(
        &mut self,
        m: &'static Model,
        x: f32,
        z: f32,
        yaw: f32,
        scale: f32,
        bury: f32,
        vertical: f32,
        conform: f32,
        support: Support,
    ) -> bool {
        let l = &mut self.l;
        if l.props.len() >= self.limit || x.abs() > 500. || z.abs() > 500. {
            return false;
        }
        let a = m.depth * scale * 0.5;
        let b = m.width * scale * 0.5;
        let h = m.height * scale * vertical;
        let radius = len(a, b);
        let c = l.cell(grid(x), grid(z));
        if c.opening < radius + 0.8 || c.rock > 0.12 || c.trunk {
            return false;
        }
        if support != Tread && l.distance_to_path(x, z) <= 2.6 + radius {
            return false;
        }
        let (cs, sn) = (cos(yaw), sin(yaw));
        let sample = |u, v| l.height(x + u * cs + v * sn, z - u * sn + v * cs);
        let u = (sample(a, 0.) - sample(-a, 0.)) * conform / (2. * a);
        let v = (sample(0., b) - sample(0., -b)) * conform / (2. * b);
        let (gx, gz) = (cs * u + sn * v, cs * v - sn * u);
        let up = 1. / (1. + gx * gx + gz * gz).sqrt();
        let w = (0.5 + 0.5 * up).sqrt();
        let k = up / (2. * w);
        let (s, t) = (sin(0.5 * yaw), cos(0.5 * yaw));
        let rise = (0.5 - bury) * h * up;
        let centre = Point::new(x - rise * gx, l.height(x, z) + rise, z - rise * gz);
        let mut prop = Prop {
            mesh: m,
            centre,
            scale: Point::new(scale, vertical * scale, scale),
            qx: -k * (gz * t + gx * s),
            qy: w * s,
            qz: k * (gx * t - gz * s),
            qw: w * t,
            tint: self.rng.roll(0.76, 1.02),
            radius,
            support,
        };
        let depth = |p: Point| l.height(p.x, p.z) - p.y;
        let long = [LOG_MOSS.file, LOG_ROT.file, DRIFT.file].contains(&m.file);
        if support == Span
            || long
            || [
                LOG_SMALL.file,
                LOG_BROKEN.file,
                DRIFT_SMALL.file,
                REDWOOD.file,
            ]
            .contains(&m.file)
        {
            let (dx, dz) = if a > b { (0.41, 0.) } else { (0., 0.41) };
            let left = prop.local(-dx, -0.5, -dz);
            let right = prop.local(dx, -0.5, dz);
            if [left, right]
                .iter()
                .any(|p| l.cell(grid(p.x), grid(p.z)).trunk)
            {
                return false;
            }
            let (lo, hi) = (depth(left), depth(right));
            let mut adjust = lo.min(hi) - (if long { 0.275 } else { 0.14 }) * h;
            let mid = depth(prop.local(0., -0.5, 0.));
            if support != Span {
                adjust = adjust.min(mid - 0.11 * h);
            }
            if lo.max(hi) - adjust > 0.30 * h || mid - adjust > 0.30 * h {
                return false;
            }
            prop.centre.y += adjust;
        }
        if support != Span {
            let sink = depth(prop.local(m.contact_x, -0.5, m.contact_z));
            prop.centre.y -= (0.012f32.min(0.085 * h) - sink).max(0.);
            let embed = depth(prop.local(0., -0.5, 0.)) / h;
            if !(0.099..=0.301).contains(&embed) {
                return false;
            }
        }
        l.props.push(prop);
        true
    }
    fn reserve(&mut self, x: f32, z: f32, radius: f32) {
        let r = (radius + 2.) as i32;
        for v in grid(z) - r..=grid(z) + r {
            for u in grid(x) - r..=grid(x) + r {
                let d = len(u as f32 - x, v as f32 - z);
                if d > radius {
                    continue;
                }
                let c = &mut self.l.cells[at(u, v)];
                c.reserved = true;
                c.forest *= smooth(0.3 * radius, radius, d);
            }
        }
    }
    fn clump(&mut self, m: &'static Model, x: f32, z: f32, n: i32, spread: f32, size: f32) {
        for _ in 0..n {
            let a = self.angle();
            let d = self.rng.roll(0., spread);
            let (u, v) = (x + d * cos(a), z - d * sin(a));
            let c = self.l.cell(grid(u), grid(v));
            if c.slope > 0.91 || c.bank < 0.85 || c.brook < 0.35 || c.wear > 0.24 {
                continue;
            }
            let s = size * self.rng.roll(0.59, 1.24);
            let yaw = self.angle();
            self.put(m, u, v, yaw, s, 0.13, 1., 0.43, Soil);
        }
    }
    pub(super) fn windfalls(&mut self) {
        let mut n = 0;
        for i in 0..3200 {
            if n >= 95 {
                break;
            }
            let mut x = self.rng.roll(-340., 340.);
            let mut z = self.rng.roll(-341., 341.);
            if i < 620 {
                let off = self.rng.roll(-36., 36.);
                let p = self.l.beside(self.rng.index(self.l.route.path.len()), off);
                x = p.x;
                z = p.z;
            }
            let c = *self.l.cell(grid(x), grid(z));
            if c.reserved
                || c.blocked
                || c.forest < 0.81
                || c.opening < 12.
                || c.bank < 15.
                || c.brook < 10.
                || c.trail < 12.
                || c.slope > 0.45
            {
                continue;
            }
            let a = self.angle();
            let (dx, dz) = (cos(a), -sin(a));
            let s = self.rng.roll(0.29, 0.48);
            let r = 0.46 * LOG_MOSS.depth * s;
            let (u, v) = (x + dx * r, z + dz * r);
            let end = self.l.cell(grid(u), grid(v));
            if end.blocked
                || end.reserved
                || (self.l.height(u, v) + self.l.height(x - dx * r, z - dz * r) - 2. * c.y).abs()
                    > 0.36
            {
                continue;
            }
            let moss = c.wet > 0.47;
            if !self.soil(if moss { &LOG_MOSS } else { &LOG_ROT }, x, z, a, s, 0.29) {
                continue;
            }
            self.put(
                if moss { &ROOT } else { &ROOT_ROT },
                u,
                v,
                a + 1.57,
                0.63,
                0.24,
                1.65,
                1.,
                Soil,
            );
            if self.rng.chance(53) {
                self.put(
                    if moss { &STUMP } else { &STUMP_ROT },
                    u + dx,
                    v + dz,
                    a,
                    0.29,
                    0.16,
                    0.68,
                    1.,
                    Soil,
                );
            }
            self.reserve(x, z, r + 5.);
            for j in 0..4 {
                let along = self.rng.roll(-r, 0.7 * r);
                let side = if j % 2 != 0 { -1. } else { 1. } * self.rng.roll(1., 3.);
                let fx = x + dx * along - dz * side;
                let fz = z + dz * along + dx * side;
                self.clump(
                    if j != 0 { &FERN_TALL } else { &FERN },
                    fx,
                    fz,
                    4,
                    1.9,
                    0.87,
                );
                if j < 2 {
                    self.clump(
                        if c.y > 65. {
                            &MODELS[YOUNG]
                        } else {
                            &MODELS[SAPLING]
                        },
                        fx,
                        fz,
                        3,
                        2.5,
                        if c.y > 65. { 0.85 } else { 2.1 },
                    );
                }
                let yaw = self.angle();
                self.soil(
                    if j % 2 != 0 { &BRANCH } else { &BOUGH },
                    fx,
                    fz,
                    yaw,
                    0.56,
                    0.17,
                );
            }
            n += 1;
        }
    }
    pub(super) fn forest_floor(&mut self) {
        for i in 0..self.l.objects.len() {
            let o = self.l.objects[i];
            let (x, z) = (o.foot.x, o.foot.z);
            if o.kind != Kind::Tree || x.abs().max(z.abs()) > WALL as f32 {
                continue;
            }
            let c = *self.l.cell(grid(x), grid(z));
            let near = c.trail < 62.;
            let a = self.angle();
            let d = self.rng.roll(2.3, 5.4);
            let (u, v) = (x + d * cos(a), z - d * sin(a));
            let soil = *self.l.cell(grid(u), grid(v));
            if soil.bank < 3. || soil.blocked || soil.reserved || soil.slope > 0.77 {
                continue;
            }
            if self.rng.chance(if near { 68 } else { 29 }) {
                let s = self.rng.roll(0.28, 0.72);
                self.soil(
                    if c.wet > 0.5 { &BRANCH } else { &SNAPPED },
                    u,
                    v,
                    a,
                    s,
                    0.13,
                );
                let scale = self.rng.roll(0.22, 0.52);
                let yaw = self.angle();
                let z = v + self.rng.roll(-1., 1.);
                let x = u + self.rng.roll(-1., 1.);
                self.soil(&BOUGH, x, z, yaw, scale, 0.19);
            }
            if self.rng.chance(if near { 30 } else { 11 }) {
                let evergreen = o.model >= 3;
                let n = self.rng.range(2, 5);
                self.clump(
                    if evergreen {
                        &MODELS[YOUNG]
                    } else {
                        &MODELS[SAPLING]
                    },
                    u,
                    v,
                    n,
                    2.,
                    if evergreen { 0.67 } else { 1.85 },
                );
            }
            if self.rng.chance(if near { 23 } else { 9 }) {
                if self.rng.chance(45) {
                    let s = self.rng.roll(0.17, 0.34);
                    let yaw = self.angle();
                    self.put(
                        if c.ledge { &SNAG } else { &STUMP_ROT },
                        u,
                        v,
                        yaw,
                        s,
                        0.15,
                        0.83,
                        0.1,
                        Soil,
                    );
                    self.clump(&FERN, u, v, 3, 1.4, 0.71);
                } else if soil.slope < 0.4 && soil.bank > 6. {
                    let m = if self.rng.chance(18) {
                        &REDWOOD
                    } else if c.wet > 0.53 {
                        &LOG_SMALL
                    } else {
                        &LOG_BROKEN
                    };
                    let s = self.rng.roll(0.4, 0.72);
                    self.soil(m, u, v, a + 1.57, s, 0.21);
                }
            }
            if self.rng.chance(if near { 74 } else { 34 }) {
                let damp = soil.wet > 0.62 || self.l.height(u, v + 3.) < soil.y - 0.6;
                let m = if damp {
                    &FERN_TALL
                } else if soil.forest < 0.58 {
                    &HONEY
                } else if self.rng.chance(55) {
                    &GROUND
                } else {
                    &FERN
                };
                let n = self.rng.range(3, 6);
                self.clump(m, u, v, n, 2.3, 0.93);
                let m = if self.rng.chance(50) { &WEED } else { &HERBS };
                self.clump(m, u + 1., v, 2, 1.5, 1.);
            }
        }
    }
    pub(super) fn scree(&mut self, faces: &[Face]) {
        self.limit = self.limit.saturating_sub(
            self.l
                .objects
                .iter()
                .filter(|o| o.kind == Kind::Shrub)
                .count(),
        );
        let stop = self.l.props.len() + 2550;
        for f in faces {
            if self.l.props.len() >= stop {
                break;
            }
            if f.x.abs().max(f.z.abs()) > WALL as f32 || !self.rng.chance(66) {
                continue;
            }
            let mut run = 0.39 * f.depth;
            let along = self.rng.roll(-0.32, 0.32) * f.width;
            let (x, z) = (f.x - along * f.nz, f.z + along * f.nx);
            while run < 0.67 * f.depth + 16. {
                let c = self.l.cell(grid(x + run * f.nx), grid(z + run * f.nz));
                if c.rock < 0.1 && c.slope < 0.84 {
                    break;
                }
                run += 1.5;
            }
            let mut size = self.rng.roll(1.2, 2.7);
            for j in 0..9 {
                let side = self.rng.roll(-1., 1.) * (0.83 + 0.41 * j as f32);
                let u = x + run * f.nx - side * f.nz;
                let v = z + run * f.nz + side * f.nx;
                let c = *self.l.cell(grid(u), grid(v));
                if c.bank < 2. || c.brook < 2. || c.reserved || c.slope > 1.1 {
                    break;
                }
                let m = match j {
                    0 => {
                        if self.rng.chance(65) {
                            &MODELS[BOULDER + 1]
                        } else {
                            &CRAGLET
                        }
                    }
                    1 | 2 => &FLAT,
                    3..=5 => {
                        if c.wet > 0.58 {
                            &DARK_RUBBLE
                        } else {
                            &RUBBLE
                        }
                    }
                    _ => &PEBBLE,
                };
                let yaw = self.angle();
                self.put(
                    m,
                    u,
                    v,
                    yaw,
                    size / m.depth.max(m.width),
                    0.29,
                    1.,
                    0.74,
                    Soil,
                );
                if j == 1 {
                    self.clump(
                        if c.wet > 0.57 { &FERN } else { &HONEY },
                        u,
                        v,
                        3,
                        1.3,
                        0.73,
                    );
                }
                run += size * 0.84;
                size *= self.rng.roll(0.67, 0.87);
            }
        }
        let mut n = 0;
        for _ in 0..6000 {
            if n >= 115 || self.l.props.len() >= stop + 1050 {
                break;
            }
            let x = self.rng.range(-366, 366);
            let z = self.rng.range(-366, 366);
            let c = *self.l.cell(x, z);
            if c.reserved
                || c.bank < 18.
                || c.brook < 5.
                || c.slope > 0.72
                || c.trail < 11.
                || c.rock > 0.
            {
                continue;
            }
            if c.ledge {
                self.clump(
                    if c.wet > 0.49 { &FERN_TALL } else { &GROUND },
                    x as f32,
                    z as f32,
                    5,
                    2.3,
                    0.75,
                );
                continue;
            }
            let ridge = 4. * c.y
                - self.l.cell(x + 13, z).y
                - self.l.cell(x - 13, z).y
                - self.l.cell(x, z + 13).y
                - self.l.cell(x, z - 13).y;
            if ridge < 5. || c.forest > 0.6 {
                continue;
            }
            let (x, z) = (x as f32, z as f32);
            let a = self.angle();
            if !self.put(&CRAGLET, x, z, a, 0.42, 0.3, 0.69, 1., Soil) {
                continue;
            }
            n += 1;
            for j in 1..=4 {
                self.soil(
                    &FLAT,
                    x + j as f32 * cos(a),
                    z - j as f32 * sin(a),
                    a,
                    1.25 - j as f32 * 0.22,
                    0.3,
                );
            }
            self.clump(&WEED, x - 1., z + 1., 4, 1.5, 0.88);
        }
    }
}

impl Details<'_> {
    pub(super) fn path(&mut self) {
        let n = self.l.route.path.len();
        let key = self.l.key;
        let from_ford = |l: &Land, i: usize| {
            l.route
                .fords
                .iter()
                .fold(1000f32, |d, f| d.min(i.abs_diff(f.at) as f32 - f.half))
        };
        let mut prev = self.l.route.path[0];
        for i in 0..n {
            let distance = from_ford(self.l, i);
            let offset = smooth(2., 16., distance)
                * (1.15 * noise(i as f32, 0., 10., key.wrapping_add(62))
                    + 0.31 * noise(i as f32, 0., 4., key.wrapping_add(63)));
            let p = self.l.beside(i, offset);
            let mut width = 0.8 + 0.2 * noise(p.x, p.z, 13., key.wrapping_add(64));
            width += 0.56 * (1. - smooth(-4., 5., self.l.cell(grid(p.x), grid(p.z)).opening));
            for j in 1..=4 {
                let t = j as f32 * 0.25;
                track(self.l, mix(prev.x, p.x, t), mix(prev.z, p.z, t), width, 1.);
            }
            prev = p;
            if self.rng.chance(18) && distance > 10. {
                let side = if self.rng.chance(50) { 1. } else { -1. };
                let q = self.l.beside(i, side * self.rng.roll(3.2, 4.9));
                let m = if self.rng.chance(49) { &WEED } else { &STRAW };
                self.clump(m, q.x, q.z, 4, 1.5, 1.2);
                if self.rng.chance(42) {
                    let s = self.rng.roll(0.19, 0.37);
                    let yaw = self.angle();
                    self.soil(&RUBBLE, q.x, q.z, yaw, s, 0.27);
                }
            }
        }
        // Fainter animal tracks leading away from the trail.
        for i in 0..10 {
            let from = 20 + i * (n - 60) / 10 + self.rng.range(0, 30) as usize;
            if from_ford(self.l, from) < 28. {
                continue;
            }
            let (p, dir) = (self.l.route.path[from], self.l.heading(from));
            let side = if self.rng.chance(50) { 1. } else { -1. };
            let lean = self.rng.roll(-1., 1.);
            for j in 0..152 {
                let d = j as f32 * 0.5;
                let w = d * lean
                    + 5. * noise(d, from as f32, 18., key.wrapping_add(65)) * smooth(0., 13., d);
                let u = p.x - dir.z * side * d + dir.x * w;
                let v = p.z + dir.x * side * d + dir.z * w;
                if u.abs().max(v.abs()) > WALL as f32 {
                    break;
                }
                let c = self.l.cell(grid(u), grid(v));
                if c.slope > 0.68 || c.bank < 1. || c.rock > 0. {
                    break;
                }
                track(self.l, u, v, 0.51, 0.64 * (1. - smooth(28., 76., d)));
            }
        }
        for j in 0..self.l.route.fords.len() {
            let f = self.l.route.fords[j];
            let count = grid(f.half / 0.97).max(1);
            for i in -count..=count {
                let t = f.at as f32 + i as f32 * f.half / count as f32;
                let a = (t as usize).min(n - 2);
                let (p, q, dir) = (
                    self.l.route.path[a],
                    self.l.route.path[a + 1],
                    self.l.heading(a),
                );
                let off = self.rng.roll(-0.18, 0.18);
                let x = mix(p.x, q.x, t - a as f32) - dir.z * off;
                let z = mix(p.z, q.z, t - a as f32) + dir.x * off;
                let c = self.l.cell(grid(x), grid(z));
                if c.bank > 1. {
                    continue;
                }
                let size = self.rng.roll(0.39, 0.47);
                let h = (c.water + self.rng.roll(0.085, 0.13) - self.l.height(x, z)) / 0.78;
                if h < 0.1 {
                    continue;
                }
                let yaw = self.rng.roll(-0.39, 0.39);
                self.put(
                    &FLAT,
                    x,
                    z,
                    yaw,
                    size,
                    0.22,
                    h / (size * FLAT.height),
                    0.,
                    Tread,
                );
            }
        }
        // Set stones around the outside of sharp bends.
        for i in (20..n - 90).step_by(100) {
            let mut best = 0.;
            let mut site = Point::default();
            let mut dir = Point::default();
            for j in i..i + 68 {
                let (a, b) = (self.l.route.path[j - 12], self.l.route.path[j + 12]);
                let mut p = self.l.route.path[j];
                let (tx, tz) = (a.x + b.x - 2. * p.x, a.z + b.z - 2. * p.z);
                let turn = len(tx, tz);
                if turn < 0.5 {
                    continue;
                }
                p.x -= 4.8 * tx / turn;
                p.z -= 4.8 * tz / turn;
                let c = self.l.cell(grid(p.x), grid(p.z));
                if c.opening > 2.
                    && c.bank > 4.
                    && turn > best
                    && self.l.distance_to_path(p.x, p.z) > 3.9
                {
                    best = turn;
                    site = p;
                    dir = self.l.heading(j);
                }
            }
            if best < 0.7 {
                continue;
            }
            for j in -1..=1 {
                let yaw = self.angle();
                let x = site.x + j as f32 * 0.52 * dir.x;
                let z = site.z + j as f32 * 0.52 * dir.z + self.rng.roll(-0.17, 0.17);
                self.put(
                    &PEBBLE,
                    x,
                    z,
                    yaw,
                    if j != 0 { 0.57 } else { 1.03 },
                    0.28,
                    if j != 0 { 1. } else { 1.6 },
                    1.,
                    Soil,
                );
            }
        }
    }
    pub(super) fn banks(&mut self) {
        for k in 0..self.l.brooks.len() {
            let mut crossed = false;
            for i in 1..self.l.brooks[k].bed.len() {
                let b = &self.l.brooks[k];
                let (a, p) = (b.bed[i - 1], b.bed[i]);
                let (before, after) = (b.half[i - 1], b.half[i]);
                let (dx, dz) = (p.x - a.x, p.z - a.z);
                let yaw = atan2(-dx, dz);
                let (nx, nz) = (cos(yaw), -sin(yaw));
                let (x, z) = (0.5 * (a.x + p.x), 0.5 * (a.z + p.z));
                if !crossed && i > 2 && i <= b.wet && after < 1. && before < 1. {
                    crossed = self.put(&LOG_SMALL, x, z, yaw, 0.58, 0.2, 0.66, 1., Span);
                    if crossed {
                        self.soil(&ROOT_ROT, x - 3. * nx, z - 3. * nz, yaw - 1.57, 0.42, 0.24);
                    }
                }
                let side = if self.rng.chance(50) { 1. } else { -1. };
                for j in 0..8 {
                    let t = self.rng.unit();
                    let d = mix(before, after, t);
                    let off =
                        (if j % 2 != 0 { side } else { -side }) * (d + self.rng.roll(-0.22, 0.8));
                    let (u, v) = (a.x + dx * t + nx * off, a.z + dz * t + nz * off);
                    let (m, size, depth) = match j {
                        0 => (&DARK_RUBBLE, self.rng.roll(0.23, 0.47), 0.27),
                        1 => (&FLAT, self.rng.roll(0.33, 0.74), 0.3),
                        _ => (&PEBBLE, self.rng.roll(0.25, 0.78), 0.25),
                    };
                    let angle = self.angle();
                    self.soil(m, u, v, angle, size, depth);
                }
                let fall = (p.y - a.y) / len(dx, dz).max(0.1);
                if fall > 0.13 {
                    for j in 0..2 + (4. * fall.min(1.)) as i32 {
                        let t = self.rng.unit();
                        let w = mix(before, after, t);
                        let off = self.rng.roll(-1., 1.) * w;
                        let (m, s) = if j % 3 != 0 {
                            (&PEBBLE, self.rng.roll(0.35, 0.8))
                        } else {
                            (&FLAT, self.rng.roll(0.2, 0.42))
                        };
                        let angle = self.angle();
                        self.soil(
                            m,
                            a.x + dx * t + nx * off,
                            a.z + dz * t + nz * off,
                            angle,
                            s,
                            0.27,
                        );
                    }
                }
                let d = -side * (after + 1.15);
                let m = if self.rng.chance(45) {
                    &RUSH
                } else {
                    &FERN_TALL
                };
                self.clump(m, x + nx * d, z + nz * d, 6, 1.76, 0.98);
                if self.rng.chance(57) {
                    self.clump(&FERN, x - nx * d, z - nz * d, 3, 1.2, 0.76);
                }
            }
        }
        let mut edges = self.l.shoreline(365);
        for i in (1..edges.len()).rev() {
            edges.swap(i, self.rng.index(i + 1));
        }
        let mut near = vec![false; N / 8 * (N / 8)];
        let mut dressed = 0;
        for e in edges {
            let taken =
                &mut near[(grid(e.z) + H) as usize / 8 * (N / 8) + (grid(e.x) + H) as usize / 8];
            if *taken {
                continue;
            }
            *taken = true;
            dressed += 1;
            if dressed > 420 {
                break;
            }
            let (x, z) = (e.x + 1.7 * e.nx, e.z + 1.7 * e.nz);
            let tangent = atan2(-e.nx, -e.nz);
            let bar = self.l.cell(grid(x), grid(z)).bar;
            let inland =
                |d, side| Point::new(x + d * e.nx - side * e.nz, 0., z + d * e.nz + side * e.nx);
            if bar < -0.28 {
                self.soil(&ROOT, x, z, tangent + 1.57, 0.68, 0.27);
                let p = inland(-1., 0.);
                let m = if self.rng.chance(23) {
                    &DRIFT
                } else {
                    &DRIFT_SMALL
                };
                self.soil(m, p.x, p.z, tangent, 0.42, 0.22);
                for _ in 0..3 {
                    let p = inland(0., self.rng.roll(-3., 3.));
                    let angle = tangent + self.rng.roll(-0.5, 0.5);
                    self.soil(&TWIG, p.x, p.z, angle, 0.54, 0.14);
                }
            } else if bar > 0.27 || self.rng.chance((40. * self.l.look.beach) as i32) {
                let p = inland(1., 0.);
                self.soil(&RUBBLE, p.x, p.z, tangent, 0.83, 0.22);
                for _ in 0..7 {
                    let side = self.rng.roll(-3., 3.);
                    let p = inland(self.rng.roll(0., 5.), side);
                    let s = self.rng.roll(0.17, 0.57);
                    let angle = self.angle();
                    self.soil(&FLAT, p.x, p.z, angle, s, 0.23);
                }
                if self.rng.chance(22) {
                    let p = inland(3., 0.);
                    let s = self.rng.roll(0.3, 0.55);
                    let a = tangent + self.rng.roll(-0.3, 0.3);
                    self.soil(&DRIFT_SMALL, p.x, p.z, a, s, 0.2);
                }
            }
            for j in 0..1 + (3. * self.l.look.reeds) as i32 {
                let p = inland(2., if j != 0 { self.rng.roll(-4., 4.) } else { 0. });
                let m = if self.rng.chance(50) { &STRAW } else { &RUSH };
                self.clump(m, p.x, p.z, 5, 2., 1.24);
            }
            if self.rng.chance((34. * self.l.look.shore_rocks) as i32) {
                let p = inland(-1.7 - self.rng.roll(3., 7.), 0.);
                let c = self.l.cell(grid(p.x), grid(p.z));
                if c.bank < 0. && c.y > c.water - 0.9 {
                    let s = self.rng.roll(0.36, 0.83);
                    let yaw = self.angle();
                    self.put(
                        &MODELS[BOULDER + 1],
                        p.x,
                        p.z,
                        yaw,
                        s,
                        0.28,
                        0.91,
                        0.37,
                        Soil,
                    );
                    let yaw = self.angle();
                    self.soil(&FLAT, p.x + e.nx, p.z + e.nz - 1.3, yaw, 1.1, 0.25);
                }
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Site {
    Camp,
    Field,
    Grave,
    Bones,
    Statue,
    Ring,
    Elder,
}
impl Site {
    fn room(self) -> f32 {
        match self {
            Site::Field => 10.,
            Site::Elder => 13.,
            Site::Ring => 8.,
            Site::Bones => 3.,
            _ => 5.,
        }
    }
    fn name(self) -> &'static str {
        match self {
            Site::Camp => "Camp",
            Site::Field => "Field",
            Site::Grave => "Grave",
            Site::Bones => "Bones",
            Site::Statue => "Statue",
            Site::Ring => "Stone circle",
            Site::Elder => "Old elm",
        }
    }
}

impl Details<'_> {
    fn find_site(&mut self, site: Site) -> Option<Point> {
        use Site::*;
        let room = site.room();
        let mut score = -1e6;
        let mut best = None;
        let l = &self.l;
        'samples: for _ in 0..1800 {
            let from = self.rng.range(17, l.route.path.len() as i32 - 18) as usize;
            let offset = self
                .rng
                .roll(room + 5., if site == Bones { 112. } else { 43. })
                * if self.rng.chance(50) { 1. } else { -1. };
            let p = l.beside(from, offset);
            if p.x.abs().max(p.z.abs()) > (WALL - 10) as f32 {
                continue;
            }
            let (x, z) = (grid(p.x), grid(p.z));
            let c = l.cell(x, z);
            if c.reserved
                || c.blocked
                || c.opening < room
                || c.bank < room + 3.
                || c.brook < room
                || c.slope > if site == Bones { 0.54 } else { 0.19 }
            {
                continue;
            }
            let d = l.distance_to_path(p.x, p.z);
            if d < room + 3. || l.landmarks.iter().any(|m| p.distance(m.site) < 82.) {
                continue;
            }
            let r = room as i32;
            for u in (-r..=r).step_by(2) {
                for v in (-r..=r).step_by(2) {
                    let soil = l.cell(x + u, z + v);
                    if soil.blocked || soil.reserved || (site != Bones && soil.slope > 0.29) {
                        continue 'samples;
                    }
                }
            }
            let mut fit = self.rng.unit() - 0.055 * d - 3. * c.slope;
            match site {
                Camp => fit -= 0.07 * c.bank,
                Field | Ring => fit -= c.forest + 0.04 * c.opening,
                Elder => fit -= 0.14 * c.opening,
                Statue => fit += 0.43 * (c.y - p.y) + 0.11 * c.y,
                Grave => fit += c.forest,
                Bones => {
                    let mut relief = 0f32;
                    for a in (-20..=20).step_by(4) {
                        for b in (-20..=20).step_by(4) {
                            relief = relief.max(l.cell(x + a, z + b).rock);
                        }
                    }
                    if relief < 6. {
                        continue;
                    }
                    fit += 0.25 * relief;
                }
            }
            if fit > score {
                best = Some(Point::new(p.x, l.height(p.x, p.z), p.z));
                score = fit;
            }
        }
        best
    }
    pub(super) fn landmarks(&mut self) {
        use Site::*;
        let mut order = [Camp, Field, Grave, Bones, Statue, Ring, Elder];
        let count = self.rng.range(3, 6) as usize;
        for k in (1..=6).rev() {
            order.swap(k, self.rng.index(k + 1));
        }
        for site in order {
            if self.l.landmarks.len() == count {
                break;
            }
            let Some(mut best) = self.find_site(site) else {
                continue;
            };
            let (x, z, yaw) = (best.x, best.z, self.angle());
            self.reserve(x, z, site.room());
            self.l.landmarks.push(Landmark {
                name: site.name(),
                site: best,
            });
            match site {
                Camp => {
                    track(self.l, x, z, 2.2, 0.84);
                    self.soil(&PIT, x, z, yaw, 1.55, 0.19);
                    self.soil(&ASH, x, z, yaw, 1.46, 0.19);
                    self.soil(&FIREWOOD, x, z, yaw, 1.3, 0.19);
                    self.soil(&TRIPOD, x, z, yaw, 1.74, 0.1);
                    self.soil(&BASKET, x + 1.38, z + 0.62, yaw, 1.25, 0.19);
                    self.soil(&WOODPILE, x - 1.94, z + 1.64, 0.25, 2.3, 0.19);
                    self.soil(&STAKE, x - 2.32, z + 1.37, yaw, 0.9, 0.19);
                    self.soil(&STICK, x - 2.28, z + 1.81, yaw, 0.74, 0.19);
                    self.soil(&LOG_SMALL, x, z - 2.38, 0.09, 0.39, 0.19);
                    self.soil(&LOG_BROKEN, x + 2.72, z, 1.41, 0.34, 0.18);
                }
                Field => {
                    for side in 0..4 {
                        let a = 1.570796 * side as f32;
                        let (dx, dz) = (cos(a), -sin(a));
                        for j in 0..5 {
                            let t = (j - 2) as f32 * 2.4;
                            let (u, v) = (x + dx * t - dz * 6., z + dz * t + dx * 6.);
                            if self.rng.chance(34) || (side == 0 && j == 2) {
                                self.soil(&POST, u + 1.14 * dx, v + 1.14 * dz, a, 0.97, 0.17);
                            } else {
                                let m = if self.rng.chance(63) {
                                    &RAIL
                                } else {
                                    &HALF_RAIL
                                };
                                self.soil(m, u, v, a, 1., 0.16);
                            }
                            self.clump(
                                if j % 2 != 0 { &STRAW } else { &HONEY },
                                u,
                                v,
                                4,
                                1.8,
                                1.23,
                            );
                        }
                    }
                    self.soil(&GATE, x - 1.7, z + 6.31, -0.62, 0.68, 0.22);
                    for _ in 0..7 {
                        let z = z + self.rng.roll(-4., 4.);
                        let x = x + self.rng.roll(-4., 4.);
                        self.clump(&STRAW, x, z, 8, 2.4, 1.51);
                    }
                }
                Grave => {
                    self.soil(&GRAVE_BASE, x, z, yaw, 1.25, 0.19);
                    self.put(&GRAVE_POST, x, z, yaw, 1., 0.2, 1., 0., Soil);
                    if self.put(&PLAQUE, x, z, yaw, 1.6, 0.1, 1., 0., Mounted) {
                        self.l.props.last_mut().unwrap().centre =
                            Point::new(x + 0.104 * sin(yaw), best.y + 1.47, z + 0.104 * cos(yaw));
                    }
                    for i in 1..=5 {
                        self.put(
                            &FLAT,
                            x + 0.4 * i as f32 * sin(yaw),
                            z + 0.4 * i as f32 * cos(yaw),
                            yaw,
                            0.49,
                            0.29,
                            0.6,
                            1.,
                            Soil,
                        );
                    }
                    self.clump(&FERN, x + 0.64, z, 4, 1.3, 0.75);
                }
                Bones => {
                    track(self.l, x, z, 1.31, 0.74);
                    self.soil(&SKULL, x, z, yaw, 2., 0.19);
                    for i in 1..=5 {
                        self.soil(&SPINE, x + i as f32 * 0.17, z, yaw, 1.74, 0.19);
                        let a = self.angle();
                        self.soil(
                            if i % 2 != 0 { &LEG } else { &ARM },
                            x + i as f32 * 0.21,
                            z + if i % 2 != 0 { -0.42 } else { 0.34 },
                            a,
                            1.85,
                            0.19,
                        );
                    }
                }
                Statue => {
                    let p = self.l.route.path[self.l.cell(grid(x), grid(z)).step];
                    self.put(
                        &STATUE,
                        x,
                        z,
                        atan2(p.x - x, p.z - z),
                        0.57,
                        0.12,
                        1.,
                        0.,
                        Soil,
                    );
                    self.clump(&GROUND, x + 1., z, 7, 2.2, 1.);
                }
                Ring => {
                    for i in 0..10 {
                        let a = yaw + i as f32 * 0.62832;
                        let scale = self.rng.roll(0.29, 0.44);
                        self.put(
                            &MODELS[PILLAR + usize::from(i % 3 == 0)],
                            x + 5. * cos(a),
                            z - 5. * sin(a),
                            a,
                            scale,
                            0.26,
                            if i == 4 { 0.49 } else { 1.32 },
                            0.13,
                            Soil,
                        );
                        let (u, v) = (x + 5.64 * cos(a + 0.14), z - 5.64 * sin(a + 0.14));
                        if i % 3 != 0 {
                            self.clump(
                                if i % 2 != 0 { &STRAW } else { &HONEY },
                                u,
                                v,
                                6,
                                1.3,
                                1.12,
                            );
                        }
                        if i % 2 != 0 {
                            self.soil(&RUBBLE, u, v, a, 0.67, 0.23);
                        }
                    }
                }
                Elder => {
                    best.y -= 0.21;
                    self.l.objects.push(Object {
                        kind: Kind::Tree,
                        model: 1,
                        foot: best,
                        scale: 0.83,
                        radius: TREES[1].crown * 0.83,
                        height: TREES[1].height * 0.83,
                        qy: 0.,
                        qw: 1.,
                        tint: 1.,
                        distant: false,
                        sx: 1.,
                        sz: 1.,
                        mirrored: false,
                    });
                    self.l.cells[at(grid(x), grid(z))].trunk = true;
                    for i in 0..5 {
                        let a = i as f32 * 1.2566;
                        self.soil(&ROOT, x + 1.8 * sin(a), z + 1.8 * cos(a), a, 0.87, 0.26);
                    }
                }
            }
        }
    }
}
