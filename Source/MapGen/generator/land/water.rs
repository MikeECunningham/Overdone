//! Transparent water meshes for the river, sea, lake and smaller streams.
//! Derived from land_level.cpp, Overgrowth Online 0.52.
// SPDX-License-Identifier: Apache-2.0
use super::*;
use std::fmt::Write;

fn emit(level: &mut output::Level, suffix: &str, centre: Point, mesh: String, brook: bool) {
    let name = format!("{}_{}", level.stem, suffix);
    let model = format!("Data/Models/_gen/{name}.obj");
    let object = format!("Data/Objects/_gen/{name}.xml");
    let flow = if brook { " #BROOK" } else { "" };
    let xml = format!(
        r#"<?xml version="1.0" ?>
<Object>
    <flags no_collision = "true" transparent = "true" double_sided = "true" dynamic = "true"/>
    <Model>{model}</Model>
    <ColorMap>Data/Textures/ps_clouds_nocompress.tga</ColorMap>
    <NormalMap>Data/Textures/water_foam.jpg</NormalMap>
    <ShaderName>envobject #TANGENT #WATER{flow}</ShaderName>
</Object>
"#
    );
    level.fixed_env(
        &object,
        centre.vec(),
        output::WHITE,
        output::IDENTITY,
        [0.22, 0.39, 0.62],
    );
    level.files.push((model, mesh.into_bytes()));
    level.files.push((object, xml.into_bytes()));
}

// Each row's texture coordinates measure metres across and along the
// stream. Flow follows the bends, even where branches meet the main river.
fn stream(level: &mut output::Level, b: &Brook, id: usize) {
    let n = b.line.len();
    if n < 2 {
        return;
    }
    const WIDTH: usize = 7;
    let mut vertices = Vec::with_capacity(WIDTH * n);
    let mut normals = Vec::with_capacity(WIDTH * n);
    let mut texture = Vec::with_capacity(WIDTH * n);
    for (i, p) in b.line.iter().enumerate() {
        let (a, c) = (b.line[i.saturating_sub(2)], b.line[(i + 2).min(n - 1)]);
        let run = len(c.x - a.x, c.z - a.z).max(0.1);
        let (dx, dz, rise) = ((c.x - a.x) / run, (c.z - a.z) / run, (c.y - a.y) / run);
        let up = 1. / (1. + rise * rise).sqrt();
        let y = p.y - 0.4 * smooth(1.3, 0., b.line[n - 1].along - p.along);
        for k in 0..WIDTH {
            let off = (2. * k as f32 / (WIDTH - 1) as f32 - 1.) * (p.half + 0.5);
            vertices.push(Point::new(p.x - dz * off, y, p.z + dx * off));
            normals.push(Point::new(-rise * dx * up, up, -rise * dz * up));
            texture.push((off, p.along));
        }
    }
    let (o, _) = bounds(&vertices);
    let mut mesh = String::with_capacity(n * WIDTH * 120);
    for p in &vertices {
        writeln!(mesh, "v {:.4} {:.4} {:.4}", p.x - o.x, p.y - o.y, p.z - o.z).unwrap();
    }
    for (u, v) in texture {
        writeln!(mesh, "vt {u:.4} {v:.4}").unwrap();
    }
    for p in normals {
        writeln!(mesh, "vn {:.4} {:.4} {:.4}", p.x, p.y, p.z).unwrap();
    }
    let mut face = |a: usize, b: usize, c: usize| {
        let (p, q, r) = (vertices[a], vertices[b], vertices[c]);
        let (b, c) = if (q.z - p.z) * (r.x - p.x) < (q.x - p.x) * (r.z - p.z) {
            (c, b)
        } else {
            (b, c)
        };
        let (a, b, c) = (a + 1, b + 1, c + 1);
        writeln!(mesh, "f {a}/{a}/{a} {b}/{b}/{b} {c}/{c}/{c}").unwrap();
    };
    for i in 0..n - 1 {
        for j in 0..WIDTH - 1 {
            let a = i * WIDTH + j;
            face(a, a + 1, a + WIDTH + 1);
            face(a, a + WIDTH + 1, a + WIDTH);
        }
    }
    emit(level, &format!("brook{id}"), o, mesh, true);
}

// Open water can use large squares on the flat parts. Use smaller quads
// along sloping rivers and banks. Shared corners keep their exact heights.
fn sheet(level: &mut output::Level, l: &Land) {
    let mut vertices = Vec::new();
    let mut quads = Vec::new();
    let mut known = vec![0; (N + 1) * (N + 1)];
    let sample = |x: i32, z: i32| l.cell(x.min(H - 1), z.min(H - 1));
    let mut quad = |x, z, size| {
        let indices = [(x, z), (x, z + size), (x + size, z + size), (x + size, z)].map(|(a, b)| {
            let index = &mut known[(b + H) as usize * (N + 1) + (a + H) as usize];
            if *index == 0 {
                vertices.push(Point::new(a as f32, sample(a, b).water, b as f32));
                *index = vertices.len();
            }
            *index
        });
        quads.push(indices);
    };
    let patch = |x, z, size| {
        let (mut least, mut most, mut low, mut high) = (DRY, -DRY, 1e9f32, -1e9f32);
        for i in 0..=size {
            for j in 0..=size {
                let cell = sample(x + j, z + i);
                least = least.min(cell.bank);
                most = most.max(cell.bank);
                low = low.min(cell.water);
                high = high.max(cell.water);
            }
        }
        (least, most, high - low)
    };
    const BIG: i32 = 16;
    const SMALL: i32 = 2;
    for z in (-H..H).step_by(BIG as usize) {
        for x in (-H..H).step_by(BIG as usize) {
            let (least, most, range) = patch(x, z, BIG);
            if least > 1. {
                continue;
            }
            if most < 0. && range < 0.002 {
                quad(x, z, BIG);
                continue;
            }
            for j in (z..z + BIG).step_by(SMALL as usize) {
                for i in (x..x + BIG).step_by(SMALL as usize) {
                    let (least, _, range) = patch(i, j, SMALL);
                    if least < 1. && range < 0.6 {
                        quad(i, j, SMALL);
                    }
                }
            }
        }
    }
    if quads.is_empty() {
        return;
    }
    if l.sea {
        let mut sea = f32::INFINITY;
        for (i, c) in l.cells.iter().enumerate() {
            if c.bank < -2. && (i % N < 2 || i % N > N - 3 || i / N < 2 || i / N > N - 3) {
                sea = sea.min(c.water);
            }
        }
        if sea.is_finite() {
            const TILE: i32 = 256;
            for z in (-3072..3072).step_by(TILE as usize) {
                for x in (-3072..3072).step_by(TILE as usize) {
                    if (-H..H).contains(&x) && (-H..H).contains(&z) {
                        continue;
                    }
                    let n = vertices.len();
                    for (a, b) in [(x, z), (x, z + TILE), (x + TILE, z + TILE), (x + TILE, z)] {
                        vertices.push(Point::new(a as f32, sea, b as f32));
                    }
                    quads.push([n + 1, n + 2, n + 3, n + 4]);
                }
            }
        }
    }
    let (o, _) = bounds(&vertices);
    let mut mesh = String::with_capacity(vertices.len() * 60);
    for p in &vertices {
        writeln!(mesh, "v {:.3} {:.4} {:.3}", p.x - o.x, p.y - o.y, p.z - o.z).unwrap();
    }
    for p in vertices {
        writeln!(mesh, "vt {:.4} {:.4}", p.x * 0.1, -p.z * 0.1).unwrap();
    }
    mesh.push_str("vn 0 1 0\n");
    for [a, b, c, d] in quads {
        writeln!(
            mesh,
            "f {a}/{a}/1 {b}/{b}/1 {c}/{c}/1\nf {a}/{a}/1 {c}/{c}/1 {d}/{d}/1"
        )
        .unwrap();
    }
    emit(level, "water", o, mesh, false);
}

pub(super) fn add(level: &mut output::Level, l: &Land) {
    sheet(level, l);
    for (i, b) in l.brooks.iter().enumerate() {
        stream(level, b, i);
    }
}
