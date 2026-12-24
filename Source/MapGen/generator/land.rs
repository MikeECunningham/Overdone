//! Landscape generation in metres, Y up, sampled at one metre intervals.
//! Derived from the landscape generator in Overgrowth Online 0.52 by crxhvrd.
// SPDX-License-Identifier: Apache-2.0

use super::math::{atan2f as atan2, cosf as cos, powf as pow, sinf as sin};
use super::output::{self, N};
use super::random::{self, Random};
use std::f32::consts::{PI, TAU};

mod brooks;
mod check;
mod cliffs;
mod cover;
mod details;
mod drainage;
mod forms;
mod layers;
mod level;
mod look;
mod paint;
mod stock;
mod surface;
mod survey;
mod terrain;
mod water;
use stock::{Model, MODELS, TREES};

const H: i32 = N as i32 / 2;
const WALL: i32 = 374;
const DRY: f32 = 1000.;
const FORMS: [&str; 9] = [
    "River valley",
    "Lake basin",
    "Rolling woods",
    "Lone mountain",
    "Dry canyons",
    "Long ridge",
    "Joined bowls",
    "Fen",
    "Coast",
];

fn at(x: i32, z: i32) -> usize {
    ((511 - z) * 1024 + x + H) as usize
}
fn coords(i: usize) -> (i32, i32) {
    ((i % N) as i32 - H, 511 - (i / N) as i32)
}
fn grid(f: f32) -> i32 {
    (f + 512.5) as i32 - 512
}
fn sq(x: f32) -> f32 {
    x * x
}
fn len(x: f32, z: f32) -> f32 {
    (x * x + z * z).sqrt()
}
fn sat(x: f32) -> f32 {
    x.clamp(0., 1.)
}
fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}
fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = sat((x - a) / (b - a));
    t * t * (3. - 2. * t)
}

fn lattice(x: u32, z: u32, k: u32) -> f32 {
    let h = k
        .wrapping_add(x.wrapping_mul(0x8da6b343))
        .wrapping_add(z.wrapping_mul(0xd8163841));
    let h = (h ^ (h >> 16)).wrapping_mul(0x7feb352d);
    let h = (h ^ (h >> 15)).wrapping_mul(0x846ca68b);
    (h >> 8) as f32 * (2. / 16777216.) - 1.
}
fn noise(x: f32, z: f32, size: f32, key: u32) -> f32 {
    let u = (0.8 * x + 0.6 * z) / size + 1024.;
    let v = (0.8 * z - 0.6 * x) / size + 1024.;
    let (i, j) = (u as u32, v as u32);
    let a = smooth(0., 1., u - i as f32);
    let b = smooth(0., 1., v - j as f32);
    mix(
        mix(lattice(i, j, key), lattice(i + 1, j, key), a),
        mix(lattice(i, j + 1, key), lattice(i + 1, j + 1, key), a),
        b,
    )
}

#[derive(Clone, Copy, Debug, Default)]
struct Point {
    x: f32,
    y: f32,
    z: f32,
}
impl Point {
    const fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }
    fn vec(self) -> [f64; 3] {
        [self.x.into(), self.y.into(), self.z.into()]
    }
    fn distance(self, p: Self) -> f32 {
        len(self.x - p.x, self.z - p.z)
    }
}
struct Clearing {
    centre: Point,
    radius: f32,
}
#[derive(Clone, Copy)]
struct Ford {
    at: usize,
    half: f32,
}
struct Landmark {
    name: &'static str,
    site: Point,
}

#[derive(Default)]
struct Route {
    length: f32,
    grade: f32,
    path: Vec<Point>,
    closed: bool,
    clearings: Vec<Clearing>,
    fords: Vec<Ford>,
    high: usize,
    edge: usize,
}
#[derive(Clone, Copy, Debug)]
struct Step {
    x: f32,
    y: f32,
    z: f32,
    half: f32,
    along: f32,
}
#[derive(Default)]
struct Brook {
    // Surveyed from the mouth uphill. Line samples (about half a metre
    // apart) share one centre, width and water level for the banks and mesh.
    bed: Vec<Point>,
    half: Vec<f32>,
    line: Vec<Step>,
    wet: usize,
    pool: Option<usize>,
}
#[derive(Clone, Copy, Default)]
struct Cell {
    y: f32,
    runoff: f32,
    slope: f32,
    forest: f32,
    stone: f32,
    wet: f32,
    low: f32,
    water: f32,
    bank: f32,
    trail: f32,
    opening: f32,
    step: usize,
    rock: f32,
    wear: f32,
    brook: f32,
    bar: f32,
    blocked: bool,
    ledge: bool,
    reserved: bool,
    trunk: bool,
}
#[derive(Clone, Copy, Default)]
struct Look {
    wood: &'static str,
    hour: &'static str,
    beach: f32,
    reeds: f32,
    shore_rocks: f32,
    fir: f32,
    pine: f32,
    dead: f32,
    old: f32,
    rims: bool,
    thick: f32,
    flowers: f32,
    ferns: f32,
    dry: f32,
    meadow: Point,
    leaf: Point,
    needle: Point,
    sun: Point,
    fog: f32,
}
#[derive(Default)]
struct Land {
    seed: u64,
    key: u32,
    form: u8,
    open: f32,
    dip: f32,
    sea: bool,
    look: Look,
    route: Route,
    sinks: Vec<usize>,
    brooks: Vec<Brook>,
    course: Vec<i32>,
    landmarks: Vec<Landmark>,
    cells: Vec<Cell>,
    props: Vec<Prop>,
    objects: Vec<Object>,
    vertices: Vec<[f32; 3]>,
    faces: Vec<[u32; 3]>,
    surface: Vec<f32>,
}
impl Land {
    fn cell(&self, x: i32, z: i32) -> &Cell {
        &self.cells[at(x, z)]
    }
    fn height(&self, x: f32, z: f32) -> f32 {
        let pixel = |a: f32| ((a + 512.) as i32 - 512).clamp(-512, 510);
        let (i, j) = (pixel(x), pixel(z));
        let a = sat(x - i as f32);
        let b = sat(z - j as f32);
        mix(
            mix(self.cell(i, j).y, self.cell(i + 1, j).y, a),
            mix(self.cell(i, j + 1).y, self.cell(i + 1, j + 1).y, a),
            b,
        )
    }
    fn stream_rng(&self, stream: u32) -> Random {
        Random::for_arena(self.seed, stream, self.form as u32 + 1, 8, 0, false)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Tree,
    Shrub,
    Stone,
    Crag,
}
#[derive(Clone, Copy, Debug)]
struct Object {
    kind: Kind,
    model: usize,
    foot: Point,
    scale: f32,
    radius: f32,
    height: f32,
    qy: f32,
    qw: f32,
    tint: f32,
    distant: bool,
    sx: f32,
    sz: f32,
    mirrored: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Support {
    Soil,
    Tread,
    Span,
    Mounted,
}
#[derive(Clone, Copy, Debug)]
struct Prop {
    mesh: &'static Model,
    centre: Point,
    scale: Point,
    qx: f32,
    qy: f32,
    qz: f32,
    qw: f32,
    tint: f32,
    radius: f32,
    support: Support,
}
impl Prop {
    fn local(&self, x: f32, y: f32, z: f32) -> Point {
        let x = x * (self.mesh.depth * self.scale.x);
        let y = y * (self.mesh.height * self.scale.y);
        let z = z * (self.mesh.width * self.scale.z);
        let u = 2. * (self.qy * z - self.qz * y);
        let v = 2. * (self.qz * x - self.qx * z);
        let w = 2. * (self.qx * y - self.qy * x);
        Point::new(
            self.centre.x + x + self.qw * u + self.qy * w - self.qz * v,
            self.centre.y + y + self.qw * v + self.qz * u - self.qx * w,
            self.centre.z + z + self.qw * w + self.qx * v - self.qy * u,
        )
    }
}

fn bounds(points: &[Point]) -> (Point, Point) {
    let mut lo = points[0];
    let mut hi = lo;
    for &p in points {
        lo = Point::new(lo.x.min(p.x), lo.y.min(p.y), lo.z.min(p.z));
        hi = Point::new(hi.x.max(p.x), hi.y.max(p.y), hi.z.max(p.z));
    }
    (
        Point::new(
            (lo.x + hi.x) * 0.5,
            (lo.y + hi.y) * 0.5,
            (lo.z + hi.z) * 0.5,
        ),
        Point::new(hi.x - lo.x, hi.y - lo.y, hi.z - lo.z),
    )
}

pub(super) fn generate(
    seed: u64,
    form: u8,
    base: &str,
    forest: &super::forest::Forest,
) -> Result<output::Generated, String> {
    let mut l = terrain::terrain(seed, form);
    cover::populate(&mut l);
    surface::settle(&mut l)?;
    check::check(&mut l)?;
    level::emit(&l, base, forest)
}
