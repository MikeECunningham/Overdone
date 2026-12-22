//! The farmyard, five centrepieces and the smaller plots behind the fence.
//! Adapted from Overgrowth Online's field_plan.cpp. Reserve space for the
//! spawn ring and for routes to the gates before placing cover.
// SPDX-License-Identifier: Apache-2.0
use super::{pieces::*, *};

const WHITE: [f64; 3] = [1.; 3];
const ORIGIN: Point = Point { x: 0., z: 0. };
const HALF: f64 = PI * 0.5;

impl Point {
    fn offset(self, x: f64, z: f64) -> Self {
        Self::new(self.x + x, self.z + z)
    }
    fn polar(self, dist: f64, angle: f64) -> Self {
        self.offset(dist * cos(angle), dist * sin(angle))
    }
    fn local(self, yaw: f64, u: f64, v: f64) -> Self {
        Self::new(
            self.x + u * cos(yaw) + v * sin(yaw),
            self.z - u * sin(yaw) + v * cos(yaw),
        )
    }
}

impl Field {
    fn level(&mut self, p: Point, yaw: f64, w: f64, d: f64, what: i32) {
        self.plots.push(Plot {
            footprint: Footprint::new(p.x, p.z, yaw, w, d),
            level: self.raw(p.x, p.z),
            what,
        });
    }
    fn solid(&mut self, p: Point, yaw: f64, w: f64, d: f64) {
        let degrees = (yaw * 180. / PI).round().rem_euclid(360.);
        self.solids.push(Footprint::new(
            (p.x * 100.).round() / 100.,
            (p.z * 100.).round() / 100.,
            degrees * PI / 180.,
            (w * 100.).trunc() / 100.,
            (d * 100.).trunc() / 100.,
        ));
    }
    fn put(&mut self, piece: Piece, p: Point, yaw: f64, scale: f64, sink: f64) {
        self.place(piece, p, yaw, scale, sink, [0., 0.], WHITE);
    }
    #[allow(clippy::too_many_arguments)]
    fn place(
        &mut self,
        piece: Piece,
        p: Point,
        yaw: f64,
        scale: f64,
        sink: f64,
        angles: [f64; 2],
        tint: [f64; 3],
    ) {
        let [pitch, lean] = angles;
        let (y0, w0) = (sin(yaw / 2.), cos(yaw / 2.));
        let (z1, w1) = (sin(pitch / 2.), cos(pitch / 2.));
        let (x2, w2) = (sin(lean / 2.), cos(lean / 2.));
        let (ax, ay, az, aw) = (y0 * z1, y0 * w1, w0 * z1, w0 * w1);
        let half = 0.5
            * scale
            * ((cos(pitch) * cos(lean)).abs() * piece.h
                + sin(pitch).abs() * piece.w
                + sin(lean).abs() * piece.d);
        self.props.push(Prop {
            file: Some(piece.file),
            x: p.x,
            y: half - sink,
            z: p.z,
            q: [
                ax * w2 + aw * x2,
                ay * w2 + az * x2,
                az * w2 - ay * x2,
                aw * w2 - ax * x2,
            ],
            scale,
            tint,
        });
    }
    fn clear(&self, p: Point, margin: f64, start: f64) -> bool {
        self.inside(p.x, p.z) > margin && self.starts_away(p.x, p.z) > start
    }
    fn stones(&mut self, r: &mut Random, p: Point, spread: f64, n: usize) {
        for i in 0..n {
            let t = r.turn();
            let pos = p.polar(spread * r.uniform(0., 1.).sqrt(), t);
            let c = r.uniform(0.8, 1.);
            let (piece, sink) = if i % 3 == 0 {
                (STONE, 0.25)
            } else {
                (PEBBLE, 0.12)
            };
            let lean = r.uniform(-0.2, 0.2);
            let pitch = r.uniform(-0.2, 0.2);
            let scale = r.uniform(0.6, 1.15);
            self.place(piece, pos, r.turn(), scale, sink, [pitch, lean], [c; 3]);
        }
    }
    fn camp(&mut self, r: &mut Random, p: Point) {
        self.put(FIRE_PIT, p, r.turn(), 1., 0.04);
        self.put(ASH, p, r.turn(), 1., 0.05);
        self.put(TRIPOD, p, r.turn(), 1.15, 0.04);
        let a = r.turn();
        for t in [a, a + 1.1] {
            self.place(
                BED_ROLL,
                p.polar(1.9, t),
                r.turn(),
                1.5,
                0.03,
                [0.; 2],
                [0.75, 0.7, 0.62],
            );
        }
        self.put(WOOD_PILE, p.polar(1.8, a + 3.), r.turn(), 1.5, 0.03);
        self.put(BOWL, p.polar(1.3, a + 4.2), r.turn(), 1., 0.03);
    }
    fn farmhouse(&mut self, r: &mut Random, a: f64) {
        let house = Point::radial(11.2, a);
        let yaw = a + PI;
        let local = |u, v| house.local(yaw, u, v);
        self.level(house, yaw, 6., 6., 2);
        self.place(HUT_WALLS, house, yaw, 1., 0.3, [0.; 2], [0.9, 0.88, 0.82]);
        // Leave the doorway facing the yard unobstructed.
        for i in 1..14 {
            let t = HALF + f64::from(i) * 2. * PI / 14.;
            self.solid(local(5.25 * cos(t), 5. * sin(t)), yaw + HALF - t, 0.85, 1.1);
        }
        let hearth = local(0., -2.4);
        self.put(HEARTH, hearth, yaw, 1., 0.2);
        self.solid(hearth, yaw, 1.3, 1.3);
        for (piece, scale) in [
            (BASKET, 1.1),
            (TRAY, 1.1),
            (BED_ROLL, 1.5),
            (BOWL, 1.1),
            (WOOD_PILE, 1.5),
        ] {
            let v = r.uniform(-0.5, 2.2);
            self.put(piece, local(r.uniform(-3., 3.), v), r.turn(), scale, 0.03);
        }
        for _ in 0..9 {
            let v = r.uniform(-3., 7.5);
            let p = local(r.uniform(-3.6, 3.6), v);
            let scale = r.uniform(0.9, 1.2);
            self.place(BOARD, p, r.turn(), scale, 0.02, [0., 1.5], [0.85, 1., 1.1]);
        }
        for u in [-8.8, 8.8] {
            let p = local(u, r.uniform(1., 4.));
            if !self.clear(p, 3., 3.5) {
                continue;
            }
            let size = r.uniform(1., 1.35);
            self.place(HAY, p, r.turn(), size, 0.06, [0.; 2], [0.8, 0.74, 0.6]);
            self.solid(p, 0., 1.3, 1.3);
        }
    }
    fn old_tree(&mut self, r: &mut Random, a: f64) {
        let p = Point::radial(8.4, a);
        self.rounds.push(Round {
            x: p.x,
            z: p.z,
            inner: 1.5,
            outer: 9.,
            rise: 1.15,
        });
        self.solid(p, 0., 1.2, 1.2);
        let first = r.uniform(0., 2.);
        for i in 0..4 {
            let t = first + f64::from(i) * HALF + r.uniform(-0.3, 0.3);
            self.put(
                ROOTS,
                p.polar(2.7, t),
                HALF - t + if i % 2 == 1 { 0.2 } else { -0.2 },
                r.uniform(0.75, 0.95),
                0.62,
            );
        }
        let g = a + r.uniform(1.2, 1.8) * if r.chance(50) { 1. } else { -1. };
        let grave = p.offset(5. * sin(g), 5. * cos(g));
        self.place(GRAVE_POST, grave, r.turn(), 1., 0.7, [0.05, 0.06], WHITE);
        for i in 0..9 {
            let t = f64::from(i) * 0.7;
            let size = r.uniform(0.55, 0.8);
            self.place(
                PEBBLE,
                grave.offset(0.85 * cos(t), 0.6 + 1.2 * sin(t)),
                r.turn(),
                size,
                0.1,
                [0.; 2],
                [0.9, 0.9, 0.88],
            );
        }
        self.stones(r, p, 6., 5);
        self.props.push(Prop {
            file: None,
            x: p.x,
            y: -0.35,
            z: p.z,
            q: [0., 0., 0., 1.],
            scale: 0.62,
            tint: WHITE,
        });
    }
    fn ruin(&mut self, r: &mut Random, a: f64) {
        self.level(ORIGIN, a, 11.5, 8.6, 0);
        let local = |u, v| ORIGIN.local(a, u, v);
        let stand = |f: &mut Self, piece: Piece, u, v, turn: f64, blocks| {
            let p = local(u, v);
            if !f.clear(p, 3., 4.) {
                return;
            }
            f.place(piece, p, a + turn, 1., 0.25, [0.; 2], [0.82, 0.82, 0.779]);
            if blocks {
                f.solid(p, a + turn, piece.w * 0.47, piece.d * 0.425);
            }
        };
        let walls = [WALL, WALL_BASE, WALL_HALF, WALL_BASE];
        for sign in [-1., 1.] {
            let open = r.range(0, 2);
            for i in 0..3 {
                let u = f64::from(i - 1) * 6.6;
                let v = sign * 7.6;
                if i != open {
                    if r.chance(88) {
                        let turn = if r.chance(50) { 0. } else { PI };
                        stand(self, walls[r.index(4)], u, v, turn, true);
                    }
                } else if r.chance(65) && self.clear(local(u, v), 3., 4.) {
                    stand(self, ARCH, u, v, 0., false);
                    for dx in [-1.7, 1.7] {
                        self.solid(local(u + dx, v), a, 0.25, 0.45);
                    }
                }
            }
            if r.chance(75) {
                let v = r.uniform(-3.6, 3.6);
                stand(
                    self,
                    walls[r.range(1, 3) as usize],
                    sign * 10.5,
                    v,
                    HALF,
                    true,
                );
            }
            for z in [-7.6, 7.6] {
                if r.chance(80) {
                    stand(self, PILLAR, sign * 10.5, z, r.uniform(-0.1, 0.1), true);
                }
            }
        }
        for i in 0..5 {
            let v = if i % 3 == 0 { -1. } else { 1. } * r.uniform(2.5, 5.5);
            let u = if i % 2 == 0 { -1. } else { 1. } * r.uniform(3.6, 8.);
            let p = local(u, v);
            if self.solids_away(p.x, p.z) < 2.2 {
                continue;
            }
            let lean = r.uniform(-0.15, 0.15);
            let pitch = r.uniform(-0.15, 0.15);
            let sink = r.uniform(0.15, 0.5);
            let scale = r.uniform(0.85, 1.05);
            self.place(BLOCK, p, r.turn(), scale, sink, [pitch, lean], [0.82; 3]);
            self.solid(p, 0., 0.9, 0.9);
        }
        for _ in 0..14 {
            let v = r.uniform(-8., 8.);
            let p = local(r.uniform(-11., 11.), v);
            let lean = r.uniform(-0.3, 0.3);
            let pitch = r.uniform(-0.3, 0.3);
            let scale = r.uniform(0.8, 1.1);
            self.place(BRICK, p, r.turn(), scale, 0.12, [pitch, lean], [0.82; 3]);
        }
        self.place(PAVING, ORIGIN, a, 1., 1.69, [0.; 2], [0.738, 0.738, 0.697]);
    }
    fn dry_pond(&mut self, r: &mut Random, a: f64) {
        self.rounds.push(Round {
            x: 0.,
            z: 0.,
            inner: 3.5,
            outer: 12.5,
            rise: -1.25,
        });
        let p = Point::radial(5.4, a);
        let yaw = a + r.uniform(-0.2, 0.2);
        let bank = self.raw(p.x + 5. * cos(yaw), p.z - 5. * sin(yaw));
        self.put(
            if r.chance(50) { LOG } else { LOG_ROT },
            p,
            yaw,
            1.15,
            0.25 - (bank - self.raw(p.x, p.z)).max(0.05),
        );
        self.solid(p, yaw, 6., 0.55);
        for _ in 0..9 {
            let t = r.turn();
            let q = ORIGIN.polar(r.uniform(9., 13.), t);
            if self.path(q.x, q.z) > 2.2
                && self.solids_away(q.x, q.z) > 1.5
                && self.starts_away(q.x, q.z) > 3.
            {
                self.stones(r, q, 1.2, 3);
            }
        }
        for s in [-HALF, HALF] {
            let q = Point::radial(10.5, a + s + r.uniform(-0.4, 0.4));
            if self.path(q.x, q.z) < 3. || !self.clear(q, 4., 4.) {
                continue;
            }
            let size = r.uniform(0.75, 1.);
            self.put(BOULDER, q, r.turn(), size, 0.9);
            self.solid(q, 0., 1.2, 1.2);
        }
        self.level(ORIGIN, 0., 2.2, 2.2, 2);
    }
    fn fallen_giant(&mut self, r: &mut Random, a: f64) {
        let p = Point::radial(5.6, a);
        self.level(p, a, 14.5, 1.5, 0);
        self.put(GIANT, p, a, 0.92, 0.75);
        self.solid(p, a, 12.6, 0.95);
        self.camp(r, ORIGIN.local(a, 3.5, -1.2));
        for _ in 0..5 {
            let q = p.local(a, r.uniform(-11., 11.), r.uniform(-3.4, 8.5));
            if self.solids_away(q.x, q.z) > 0.6 && self.path(q.x, q.z) > 2. {
                let scale = r.uniform(0.7, 1.);
                self.put(BRANCH, q, r.turn(), scale, 0.15);
            }
        }
    }
    fn spot(&self, r: &mut Random, reach: f64) -> Option<Point> {
        for _ in 0..60 {
            let t = r.turn();
            let p = ORIGIN.polar(r.uniform(13., 46.), t);
            let Point { x, z } = p;
            if self.inside(x, z) < reach + 2.2
                || self.path(x, z) < reach + 2.2
                || self.solids_away(x, z) < reach + 2.4
                || self.starts_away(x, z) < reach + 3.4
                || self.plot(x, z, reach + 1.).is_some()
            {
                continue;
            }
            if self
                .terraces
                .iter()
                .all(|q| (x * cos(q.angle) + z * sin(q.angle) - q.at).abs() >= reach + 1.2)
            {
                return Some(p);
            }
        }
        None
    }
    fn furrows(&mut self, r: &mut Random) {
        let yaw = self
            .terraces
            .first()
            .map(|t| -t.angle)
            .unwrap_or_else(|| r.uniform(0., 3.));
        'plots: for attempt in 0..12 {
            let n = if attempt < 6 { 3 } else { 2 };
            let Some(p) = self.spot(r, 2.6 * f64::from(n)) else {
                continue;
            };
            for i in -2..=2 {
                for j in -2..=2 {
                    let q = p.local(
                        yaw,
                        f64::from(i) * (2. * f64::from(n) + 0.4),
                        f64::from(j) * 4.1,
                    );
                    if !self.clear(q, 1.6, 1.5)
                        || self.path(q.x, q.z) <= 1.8
                        || self.solids_away(q.x, q.z) <= 1.5
                        || self
                            .terraces
                            .iter()
                            .any(|t| (q.x * cos(t.angle) + q.z * sin(t.angle) - t.at).abs() <= 2.4)
                    {
                        continue 'plots;
                    }
                }
            }
            self.level(p, yaw, 4. * f64::from(n) - 0.6, 7.2, 1);
            for i in 0..n {
                let u = (f64::from(i) - f64::from(n - 1) / 2.) * 7.9;
                for v in [-3.75, 3.75] {
                    self.place(
                        FURROWS,
                        p.local(yaw, u, v),
                        yaw,
                        1.,
                        0.3,
                        [0.; 2],
                        [0.62, 0.6, 0.55],
                    );
                }
            }
            break;
        }
    }
    fn shed(&mut self, r: &mut Random, p: Point) {
        let yaw = r.turn();
        let grey = r.uniform(0.95, 1.15);
        let tint = |c| [c * 0.82, c, c * 1.12];
        let local = |u, v| p.local(yaw, u, v);
        self.level(p, yaw, 2.6, 2.2, 2);
        for side in [false, true] {
            let t = yaw + if side { HALF } else { 0. };
            for i in 0..if side { 4 } else { 5 } {
                if r.chance(16) {
                    continue;
                }
                let q = if side {
                    local(-2.3, (f64::from(i) - 1.5) * 0.92 + 0.5)
                } else {
                    local(f64::from(i - 2) * 0.92, -1.8)
                };
                let colour = tint(grey * r.uniform(0.88, 1.08));
                let lean = r.uniform(-0.08, 0.08);
                let pitch = r.uniform(-0.05, 0.05);
                self.place(
                    BOARD,
                    q,
                    t,
                    1.15,
                    r.uniform(0.05, 0.25),
                    [pitch, lean],
                    colour,
                );
            }
            if side {
                self.solid(local(-2.3, 0.5), t, 1.9, 0.15);
            } else {
                self.solid(local(0., -1.8), t, 2.3, 0.15);
            }
        }
        self.put(BASKET, p, r.turn(), 1.1, 0.03);
        self.place(
            HAY,
            local(0.9, 0.),
            r.turn(),
            0.62,
            0.04,
            [0.; 2],
            [0.7, 0.65, 0.52],
        );
        for _ in 0..3 {
            let angle = r.turn();
            let z = r.uniform(-2., 3.);
            self.place(
                BOARD,
                p.offset(r.uniform(-2.5, 3.), z),
                angle,
                1.1,
                0.02,
                [0., 1.5],
                tint(grey),
            );
        }
    }
    fn plots(&mut self, r: &mut Random, count: usize) {
        let mut order = [0, 1, 2, 3, 4, 5, 6];
        for i in (1..order.len()).rev() {
            order.swap(i, r.index(i + 1));
        }
        for i in 0..count {
            let id = order[i % 7];
            let Some(p) = self.spot(r, [3.2, 2.6, 2.6, 3.2, 2.6, 5.2, 2.4][id]) else {
                continue;
            };
            match id {
                0 => {
                    for k in 0..r.range(2, 4) {
                        let q =
                            p.polar(if k == 0 { 0. } else { 2.7 }, f64::from(k) * 2.2 + i as f64);
                        let c = r.uniform(0.72, 0.95);
                        let size = r.uniform(1., 1.5);
                        self.place(
                            HAY,
                            q,
                            r.turn(),
                            size,
                            0.08,
                            [0.; 2],
                            [c, c * 0.93, c * 0.76],
                        );
                        self.solid(q, 0., 1.3, 1.3);
                    }
                }
                1 => {
                    self.camp(r, p);
                    let q = p.offset(2.6, 0.);
                    self.put(LOG_ROT, q, HALF, 0.42, 0.1);
                    self.solid(q, HALF, 2.1, 0.25);
                }
                2 => {
                    let lean = r.uniform(1., 1.35);
                    let size = r.uniform(0.75, 0.95);
                    self.place(BOULDER, p, r.turn(), size, 0.75, [0., lean], WHITE);
                    self.solid(p, 0., 1.5, 1.5);
                    self.stones(r, p, 2.8, 10);
                }
                3 => self.shed(r, p),
                4 => {
                    let size = r.uniform(0.6, 0.8);
                    let angle = r.turn();
                    self.put(
                        if r.chance(50) { SNAG } else { SNAG_ROT },
                        p,
                        angle,
                        size,
                        0.35,
                    );
                    self.solid(p, 0., 0.9, 0.9);
                    self.put(BRANCH, p.offset(2., 1.4), r.turn(), 1., 0.15);
                }
                5 => {
                    let yaw = r.turn();
                    self.level(p, yaw, 5., 0.8, 0);
                    self.put(LOG, p, yaw, 1., 0.28);
                    self.solid(p, yaw, 4.9, 0.5);
                }
                _ => {
                    self.put(ROUND_HEARTH, p, r.turn(), 1., 0.25);
                    self.solid(p, 0., 1., 1.);
                    self.stones(r, p, 2.6, 7);
                }
            }
        }
    }
    fn regrowth(&mut self, r: &mut Random) {
        let mut count = 6 + self.grown * 34 / 100;
        for _ in 0..600 {
            if count == 0 {
                break;
            }
            let angle = r.turn();
            let p = ORIGIN.polar(r.uniform(10., 58.), angle);
            let Point { x, z } = p;
            let d = self.inside(x, z);
            if d < 0.8
                || d > 5. + f64::from(self.grown) * 0.14
                || self.path(x, z) < 2.4
                || self.solids_away(x, z) < 1.6
                || self.starts_away(x, z) < 3.
                || self.plot(x, z, 0.4).is_some()
            {
                continue;
            }
            let k = r.range(0, 9);
            let g = r.uniform(0.85, 1.05);
            let (piece, size, sink, tint) = match k {
                0..=2 => (YOUNG_FIR, r.uniform(0.5, 1.), 0.08, [g; 3]),
                3..=6 => (
                    if k < 5 { LOW_BUSH } else { BUSH },
                    r.uniform(0.35, 0.6),
                    0.08,
                    [0.78 * g, 0.91 * g, 0.71 * g],
                ),
                _ => (
                    SAPLING,
                    r.uniform(1., 1.8),
                    0.05,
                    [0.8 * g, 0.95 * g, 0.7 * g],
                ),
            };
            self.place(piece, p, r.turn(), size, sink, [0.; 2], tint);
            count -= 1;
        }
    }

    fn fence(&mut self, r: &mut Random, from: Point, to: Point, before: usize, outer: bool) {
        let length = to.distance(from);
        let count = (length / 2.37).round().max(1.) as i32;
        let (ux, uz) = ((to.x - from.x) / length, (to.z - from.z) / length);
        let step = length / f64::from(count);
        let yaw = atan2(-uz, ux);
        let broken = if outer { 14 } else { 16 };
        let mut post = true;
        for i in 0..count {
            let t = f64::from(i) + 0.5;
            let p = from.offset(ux * step * t, uz * step * t);
            let Point { x, z } = p;
            let clear = outer
                || (self.solids[..before].iter().all(|s| s.distance(x, z) > 1.4)
                    && self.starts_away(x, z) > 3.2
                    && len(x, z) > 7.5
                    && self.plot(x, z, -0.2).is_none());
            if !clear || self.path(x, z) < if outer { 1.7 } else { 2.9 } || r.chance(broken / 2) {
                post = true;
                continue;
            }
            let left = p.offset(-ux * step / 2., -uz * step / 2.);
            let slope =
                self.ground(x + ux * step / 2., z + uz * step / 2.) - self.ground(left.x, left.z);
            let pitch = atan2(slope, step);
            let lean = r.uniform(-0.07, 0.07);
            let sink = r.uniform(0.12, 0.2);
            let tint = [r.uniform(0.72, 0.95); 3];
            if post {
                let tip = r.uniform(-0.09, 0.09);
                self.place(
                    POST,
                    left,
                    yaw + r.uniform(-0.2, 0.2),
                    1.,
                    0.15,
                    [0., tip],
                    tint,
                );
            }
            post = r.chance(broken / 3);
            if post {
                let tip = if r.chance(50) { 1. } else { -1. } * r.uniform(1.35, 1.5);
                self.place(
                    RAIL_2,
                    p,
                    yaw + r.uniform(-0.15, 0.15),
                    1.,
                    0.02,
                    [pitch, tip],
                    tint,
                );
            } else {
                let pitch = pitch + r.uniform(-0.02, 0.02);
                let turn = yaw + r.uniform(-0.02, 0.02);
                self.place(
                    if r.chance(broken) { RAIL_1 } else { RAIL_2 },
                    p,
                    turn,
                    1.,
                    sink,
                    [pitch, lean],
                    tint,
                );
                self.props.last_mut().unwrap().y = 0.59 - sink;
                if !outer {
                    self.solid(p, yaw, step / 2., 0.1);
                }
            }
        }
    }
    fn across(&mut self, r: &mut Random, lines: &mut Random, before: usize, angle: f64, at: f64) {
        let (nx, nz) = (cos(angle), sin(angle));
        let on = |t| Point::new(nx * at - nz * t, nz * at + nx * t);
        let mut lo = 0.;
        let mut hi = 0.;
        while lo > -70. && self.inside(on(lo).x, on(lo).z) > 0. {
            lo -= 0.5;
        }
        while hi < 70. && self.inside(on(hi).x, on(hi).z) > 0. {
            hi += 0.5;
        }
        if hi - lo < 14. {
            return;
        }
        let gates = if hi - lo > 34. { 2 } else { 1 };
        let mut from = lo;
        for i in 0..=gates {
            let width = (hi - lo) / f64::from(gates);
            let to = if i == gates {
                hi
            } else {
                lo + width * (f64::from(i) + lines.uniform(0.25, 0.75))
            };
            if to - 2.6 - from > 3. {
                self.fence(
                    r,
                    on(from),
                    on(if i == gates { to } else { to - 2.6 }),
                    before,
                    false,
                );
            }
            from = to + 2.6;
        }
    }
    pub(super) fn dress(&mut self, s: Settings, attempt: u32, size: f64, a: f64) {
        let r = &mut s.random(random::DRESS, attempt);
        let lines = &mut s.random(random::HEIGHTS, attempt);
        match self.centre {
            0 => self.farmhouse(r, a),
            1 => self.old_tree(r, a),
            2 => self.ruin(r, a),
            3 => self.dry_pond(r, a),
            _ => self.fallen_giant(r, a),
        }
        if size > 26. {
            self.furrows(r);
        }
        self.plots(r, if s.duel { 2 } else { 2 + (size / 9.) as usize });
        let before = self.solids.len();
        for i in 0..self.terraces.len() {
            let t = &self.terraces[i];
            self.across(r, lines, before, t.angle, t.at - 1.3);
        }
        let base = self
            .terraces
            .first()
            .map(|t| t.angle + HALF)
            .unwrap_or_else(|| lines.uniform(0., 3.));
        for side in [-1., 1.] {
            if size > 30. || side > 0. {
                let offset = side * lines.uniform(12., (size * 0.5).min(20.));
                self.across(r, lines, before, base, offset);
            }
        }
        for i in 0..self.corners.len() {
            self.fence(
                r,
                self.corners[i],
                self.corners[(i + 1) % self.corners.len()],
                before,
                true,
            );
        }
        self.regrowth(r);
        for i in 0..self.props.len() {
            let p = &self.props[i];
            let ground = self.ground(p.x, p.z);
            self.props[i].y += ground;
        }
    }
}
