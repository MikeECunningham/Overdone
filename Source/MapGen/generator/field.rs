//! Abandoned fields. Plan the fence and gates before shaping terraces,
//! place starts by arc length and reject any disconnected layout.
//! Derived from Overgrowth Online 0.52 field_plan.cpp and field.h.
// SPDX-License-Identifier: Apache-2.0

mod dressing;
mod layers;
mod level;
mod pieces;
pub(super) use level::generate;
mod surface;

use super::math::{atan2, cos, sin};
use super::random::{self, Random};
use std::collections::VecDeque;
use std::f64::consts::PI;

const FINE: f64 = 72.;
const CENTRES: [&str; 5] = ["farmhouse", "old tree", "ruin", "dry pond", "fallen giant"];

#[derive(Clone, Copy)]
pub(super) struct Settings {
    pub seed: u64,
    pub fighters: u8,
    pub sides: u8,
    pub duel: bool,
}

impl Settings {
    fn random(&self, stream: u32, attempt: u32) -> Random {
        Random::for_arena(
            self.seed,
            stream,
            attempt,
            self.fighters,
            self.sides,
            self.duel,
        )
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct Point {
    x: f64,
    z: f64,
}

impl Point {
    fn new(x: f64, z: f64) -> Self {
        Self { x, z }
    }
    fn radial(r: f64, angle: f64) -> Self {
        Self::new(r * sin(angle), r * cos(angle))
    }
    fn distance(self, other: Self) -> f64 {
        len(self.x - other.x, self.z - other.z)
    }
    fn segment(self, a: Self, b: Self) -> f64 {
        let (dx, dz) = (b.x - a.x, b.z - a.z);
        let t = (((self.x - a.x) * dx + (self.z - a.z) * dz) / (dx * dx + dz * dz).max(1e-9))
            .clamp(0., 1.);
        len(self.x - a.x - t * dx, self.z - a.z - t * dz)
    }
}
fn len(x: f64, z: f64) -> f64 {
    (x * x + z * z).sqrt()
}
fn smooth(a: f64, b: f64, x: f64) -> f64 {
    let t = ((x - a) / (b - a)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}
fn noise(key: u64, x: f64, z: f64, cell: f64) -> f64 {
    fn corner(key: u64, i: u64, j: u64) -> f64 {
        let h = key ^ i.wrapping_mul(0x9E3779B97F4A7C15) ^ j.wrapping_mul(0xC2B2AE3D27D4EB4F);
        let h = (h ^ (h >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
        let h = (h ^ (h >> 27)).wrapping_mul(0x94D049BB133111EB);
        ((h ^ (h >> 31)) & 65535) as f64 / 32767.5 - 1.
    }
    let key = key ^ (((cell * 16.) as u64) << 40);
    let (u, v) = (x / cell + 4096., z / cell + 4096.);
    let (i, j) = (u as u64, v as u64);
    let (a, b) = (smooth(0., 1., u - i as f64), smooth(0., 1., v - j as f64));
    (corner(key, i, j) * (1. - a) + corner(key, i + 1, j) * a) * (1. - b)
        + (corner(key, i, j + 1) * (1. - a) + corner(key, i + 1, j + 1) * a) * b
}
#[derive(Clone, Copy)]
struct Footprint {
    x: f64,
    z: f64,
    sin: f64,
    cos: f64,
    w: f64,
    d: f64,
}
impl Footprint {
    fn new(x: f64, z: f64, yaw: f64, w: f64, d: f64) -> Self {
        Self {
            x,
            z,
            sin: sin(yaw),
            cos: cos(yaw),
            w,
            d,
        }
    }
    fn local(&self, x: f64, z: f64) -> (f64, f64) {
        let (dx, dz) = (x - self.x, z - self.z);
        (dx * self.cos - dz * self.sin, dx * self.sin + dz * self.cos)
    }
    fn distance(&self, x: f64, z: f64) -> f64 {
        let (u, v) = self.local(x, z);
        len((u.abs() - self.w).max(0.), (v.abs() - self.d).max(0.))
    }
}
struct Plot {
    footprint: Footprint,
    level: f64,
    what: i32,
}

struct Round {
    x: f64,
    z: f64,
    inner: f64,
    outer: f64,
    rise: f64,
}
struct Terrace {
    angle: f64,
    at: f64,
    drop: f64,
}
#[derive(Clone, Copy)]
struct Prop {
    file: Option<&'static str>,
    x: f64,
    y: f64,
    z: f64,
    q: [f64; 4],
    scale: f64,
    tint: [f64; 3],
}

#[derive(Default)]
struct Field {
    key: u64,
    corners: Vec<Point>,
    paths: Vec<[Point; 4]>,
    terraces: Vec<Terrace>,
    rounds: Vec<Round>,
    plots: Vec<Plot>,
    props: Vec<Prop>,
    solids: Vec<Footprint>,
    starts: Vec<Point>,
    duel: [Point; 2],
    centre: usize,
    forest: i32,
    mood: usize,
    grown: i32,
}

impl Field {
    fn inside(&self, x: f64, z: f64) -> f64 {
        let p = Point::new(x, z);
        let mut prev = self.corners[self.corners.len() - 1];
        let mut dist = 1e9_f64;
        let mut within = false;
        for &a in &self.corners {
            dist = dist.min(p.segment(a, prev));
            if (a.z > z) != (prev.z > z) && x < (prev.x - a.x) * (z - a.z) / (prev.z - a.z) + a.x {
                within = !within;
            }
            prev = a;
        }
        if within {
            dist
        } else {
            -dist
        }
    }
    fn path(&self, x: f64, z: f64) -> f64 {
        let p = Point::new(x, z);
        self.paths
            .iter()
            .flat_map(|a| a.windows(2))
            .map(|ab| p.segment(ab[0], ab[1]))
            .fold(1e9, f64::min)
    }
    fn plot(&self, x: f64, z: f64, margin: f64) -> Option<&Plot> {
        self.plots.iter().find(|p| {
            let f = &p.footprint;
            let (u, v) = f.local(x, z);
            u.abs() <= f.w + margin && v.abs() <= f.d + margin
        })
    }
    fn raw(&self, x: f64, z: f64) -> f64 {
        let key = self.key;
        let outside = -self.inside(x, z);
        let mut y = 0.45 * noise(key, x, z, 34.) + 0.12 * noise(key.wrapping_add(1), x, z, 13.);
        if !self.terraces.is_empty() {
            let width = 0.6 + 2.6 * smooth(4.5, 2., self.path(x, z));
            for t in &self.terraces {
                let u = x * cos(t.angle) + z * sin(t.angle) - t.at;
                y -= t.drop * smooth(-width, width, u);
            }
        }
        for r in &self.rounds {
            y += r.rise * smooth(r.outer, r.inner, len(x - r.x, z - r.z));
        }
        if outside > 0. {
            y += 0.5 * smooth(2., 14., outside) * noise(key.wrapping_add(2), x, z, 7.)
                + smooth(3., 62., outside) * (15. + 4. * noise(key.wrapping_add(3), x, z, 60.))
                + smooth(45., 200., outside) * (26. + 12. * noise(key.wrapping_add(4), x, z, 130.));
        }
        y
    }
    fn height(&self, x: f64, z: f64) -> f64 {
        let mut y = self.raw(x, z);
        for p in &self.plots {
            y += (p.level - y) * smooth(3.5, 0.3, p.footprint.distance(x, z));
        }
        y
    }
    // Interpolate on the same diagonal used by collision and rendering.
    fn ground(&self, x: f64, z: f64) -> f64 {
        let step = if x.abs() < FINE && z.abs() < FINE {
            1.
        } else {
            8.
        };
        let (i, j) = ((x / step).floor() * step, (z / step).floor() * step);
        let (u, v) = ((x - i) / step, (z - j) / step);
        let a = self.height(i, j);
        let d = self.height(i + step, j + step);
        if v >= u {
            let b = self.height(i, j + step);
            a + (b - a) * v + (d - b) * u
        } else {
            let b = self.height(i + step, j);
            a + (b - a) * u + (d - b) * v
        }
    }
    fn edge(&self, a: f64) -> f64 {
        let (s, c) = (sin(a), cos(a));
        let mut r = 5.;
        while self.inside(r * s, r * c) > 0. {
            r += 0.25;
        }
        r
    }
    fn solids_away(&self, x: f64, z: f64) -> f64 {
        self.solids
            .iter()
            .map(|b| b.distance(x, z))
            .fold(1e9, f64::min)
    }
    fn starts_away(&self, x: f64, z: f64) -> f64 {
        let p = Point::new(x, z);
        self.starts
            .iter()
            .map(|&q| q.distance(p))
            .fold(1e9, f64::min)
    }
    fn choose_starts(&mut self, rng: &mut Random, duel: bool) {
        let mut line = Vec::with_capacity(721);
        for i in 0..720 {
            let a = f64::from(i) * PI / 360.;
            let mut r = self.edge(a);
            while r > 3. && self.inside(r * sin(a), r * cos(a)) < 4.4 {
                r -= 0.1;
            }
            line.push(Point::radial(r, a));
        }
        line.push(line[0]);
        let length: f64 = line.windows(2).map(|ab| ab[0].distance(ab[1])).sum();
        let n = if length > 150. && !duel { 10 } else { 8 };
        let mut next = rng.uniform(0., length / n as f64);
        let mut run = 0.;
        for edge in line.windows(2) {
            if run >= next {
                self.starts.push(edge[0]);
                if self.starts.len() == n {
                    break;
                }
                next += length / n as f64;
            }
            run += edge[0].distance(edge[1]);
        }
        self.starts.resize(n, line[719]);
    }
    fn choose_duel(&mut self) {
        let mut best = 1e9;
        for i in 0..90 {
            let Point { x, z } = Point::radial(8., f64::from(i) * PI / 90.);
            let clear = self.solids_away(x, z).min(self.solids_away(-x, -z));
            let tilt = (self.ground(x, z) - self.ground(-x, -z)).abs();
            let cost = 4. * (1.6 - clear).max(0.) + 2. * tilt;
            if cost < best {
                best = cost;
                self.duel = [Point::new(x, z), Point::new(-x, -z)];
            }
        }
    }

    fn layout(s: Settings, attempt: u32) -> Self {
        let mut shape = s.random(random::SHAPE, attempt);
        let mut ways = s.random(random::PATHS, attempt);
        let mut land = s.random(random::LAND, attempt);
        let mut f = Self::default();
        f.key = u64::from(land.next()) << 32 | u64::from(land.next());
        let size = if s.duel {
            23. + f64::from(shape.range(0, 2))
        } else {
            25. + 2.1 * f64::from(s.fighters.clamp(2, 8)) + f64::from(shape.range(-1, 2))
        };
        let count = shape.range(4, 7);
        let turn = shape.turn();
        let along = shape.uniform(1., 1.22);
        for i in 0..count {
            let a = (f64::from(i) + shape.uniform(-0.16, 0.16)) * 2. * PI / f64::from(count);
            let r = size * shape.uniform(0.93, 1.13) * if count == 4 { 1.16 } else { 1.04 };
            let (u, v) = (r * cos(a) * along, r * sin(a) / along);
            let k = (57. / len(u, v).max(1.)).min(1.);
            f.corners.push(Point::new(
                k * (u * cos(turn) - v * sin(turn)),
                k * (u * sin(turn) + v * cos(turn)),
            ));
        }
        f.centre = shape.index(CENTRES.len());
        f.forest = shape.range(0, 2);
        f.mood = shape.index(4);
        f.grown = shape.range(0, 100);
        let first = ways.turn();
        let gates = ways.range(2, 3);
        let mut middle = 0.;
        for i in 0..gates {
            let a = first + f64::from(i) * 2. * PI / f64::from(gates) + ways.uniform(-0.35, 0.35);
            if i == 0 {
                middle = a;
            }
            let r = f.edge(a);
            let bend = ways.uniform(-0.3, 0.3);
            f.paths.push([
                Point::radial(1.06 * r, a),
                Point::radial(0.62 * r, a + bend * 0.5),
                Point::radial(0.3 * r, a + bend),
                Point::default(),
            ]);
        }
        middle += PI / f64::from(gates) + ways.uniform(-0.2, 0.2);
        if size > 26. {
            let n = land.range(1, if size > 34. { 2 } else { 1 });
            let angle = land.turn();
            for i in 0..n {
                f.terraces.push(Terrace {
                    angle: angle + f64::from(i) * PI + land.uniform(-0.15, 0.15),
                    at: land.uniform(15., (size * 0.55).min(22.)),
                    drop: if i == 0 { 1. } else { -1. } * land.uniform(0.55, 0.85),
                });
            }
        }
        f.choose_starts(&mut s.random(random::STARTS, attempt), s.duel);
        f.dress(s, attempt, size, middle);
        f.choose_duel();
        f
    }

    /// Reject steep ground, narrow diagonals and isolated starts on the
    /// walkable one metre grid. Flood filling suffices for accessibility.
    fn connected(&self) -> bool {
        const N: usize = 129;
        let at = |x: i32, z: i32| ((z + 64) as usize) * N + (x + 64) as usize;
        let mut open = vec![false; N * N];
        let mut heights = vec![0; N * N];
        for z in -64..=64 {
            for x in -64..=64 {
                let i = at(x, z);
                let (x, z) = (f64::from(x), f64::from(z));
                heights[i] = (self.height(x, z) * 100.).round() as i32;
                open[i] = self.inside(x, z) > 0.8 && self.solids_away(x, z) > 0.45;
            }
        }
        for z in 0..N - 1 {
            for x in 0..N - 1 {
                let i = x + z * N;
                let (a, b, c, d) = (
                    heights[i],
                    heights[i + 1],
                    heights[i + N],
                    heights[i + N + 1],
                );
                let dx = (a - b).abs().max((c - d).abs());
                let dz = (a - c).abs().max((b - d).abs());
                if dx * dx + dz * dz > 6400 {
                    for j in [i, i + 1, i + N, i + N + 1] {
                        open[j] = false;
                    }
                }
            }
        }
        let middle = at(0, 0);
        if !open[middle] {
            return false;
        }
        let free = open.iter().filter(|&&a| a).count();
        let mut queue = VecDeque::from([middle]);
        let mut seen = vec![false; N * N];
        seen[middle] = true;
        let mut reached = 0;
        while let Some(i) = queue.pop_front() {
            reached += 1;
            // Four-neighbour flood reaches the same set as a diagonal-aware
            // flood that disallows cutting blocked corners.
            for j in [i - 1, i + 1, i - N, i + N] {
                if open[j] && !seen[j] {
                    seen[j] = true;
                    queue.push_back(j);
                }
            }
        }
        if reached < free * 97 / 100 {
            return false;
        }
        let centimetres = |v: f64| (v * 100.).round() / 100.;
        let valid = |p: &Point| {
            let (x, z) = (centimetres(p.x), centimetres(p.z));
            seen[at(x.round() as i32, z.round() as i32)] && self.solids_away(x, z) >= 0.9
        };
        let height = |p: Point| centimetres(self.ground(p.x, p.z));
        self.starts.iter().chain(&self.duel).all(valid)
            && self.starts.iter().enumerate().all(|(i, p)| {
                self.starts[..i].iter().all(|q| {
                    len(
                        centimetres(p.x) - centimetres(q.x),
                        centimetres(p.z) - centimetres(q.z),
                    ) >= 11.5
                })
            })
            && (height(self.duel[0]) - height(self.duel[1])).abs() <= 0.60001
    }

    fn checked(s: Settings) -> Option<(Self, u32)> {
        (0..8).find_map(|attempt| {
            let f = Self::layout(s, attempt);
            if f.connected() {
                Some((f, attempt))
            } else {
                None
            }
        })
    }
}
pub(super) fn select(mut s: Settings, previous: Option<usize>) -> Result<(u64, usize), String> {
    let mut fallback = None;
    for _ in 0..12 {
        if let Some((f, _)) = Field::checked(s) {
            if Some(f.centre) != previous {
                return Ok((s.seed, f.centre));
            }
            fallback = Some((s.seed, f.centre));
        }
        s.seed = s.seed.wrapping_add(1);
    }
    fallback.ok_or_else(|| "Could not find a connected field".into())
}
impl Random {
    fn uniform(&mut self, lo: f64, hi: f64) -> f64 {
        lo + (hi - lo) * f64::from(self.range(0, 10000)) / 10000.
    }
    fn turn(&mut self) -> f64 {
        self.uniform(0., 2. * PI)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fields_have_accessible_starts() {
        let mut centres = [false; 5];
        for seed in 1..=48 {
            let s = Settings {
                seed,
                fighters: if seed % 3 == 0 { 2 } else { 8 },
                sides: if seed % 2 == 0 { 2 } else { 0 },
                duel: seed % 3 == 0,
            };
            let (f, _) = Field::checked(s).expect("could not plan an arena");
            centres[f.centre] = true;
            assert!(matches!(f.starts.len(), 8 | 10));
            assert!(f.props.len() > 20);
            let sites = f.objective_sites();
            assert!(sites.len() >= 12);
            for [x, y, z] in sites {
                let (x, z) = (f64::from(x), f64::from(z));
                assert!(f.inside(x, z) >= 4. && f.solids_away(x, z) >= 2.8);
                assert_eq!(y, f.ground(x, z) as f32);
            }
        }
        assert_eq!(centres, [true; 5]);
    }
}
