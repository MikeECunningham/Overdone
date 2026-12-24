//! Place the player at the trailhead, bracket the walkable route with a
//! navigation volume, and export the surveyed path for tools.
//! Derived from land_level.cpp, Overgrowth Online 0.52.
// SPDX-License-Identifier: Apache-2.0
use super::super::forest::{Detail, Forest};
use super::*;
use output::{Generated, Level, Sky, IDENTITY, TURNER, WHITE};
use std::fmt::Write;

fn itinerary(l: &Land) -> Vec<u8> {
    let point = |p: Point| format!("[{:.3},{:.3},{:.3}]", p.x, p.y, p.z);
    let r = &l.route;
    let mut s=format!("{{\n \"seed\":\"{}\", \"landform\":\"{}\", \"length_m\":{:.2}, \"max_grade\":{:.4},\n \"start\":{}",
        l.seed,FORMS[usize::from(l.form)],r.length,r.grade,point(r.path[0]));
    if let Some(ford) = r.fords.first() {
        write!(s, ", \"ford\":{}", point(r.path[ford.at])).unwrap();
    }
    write!(
        s,
        ", \"high_point\":{}, \"forest_edge\":{},\n \"clearings\":[",
        point(r.path[r.high]),
        point(r.path[r.edge])
    )
    .unwrap();
    for (i, a) in r.clearings.iter().enumerate() {
        if i > 0 {
            s.push(',');
        }
        write!(
            s,
            "\n  {{\"centre\":{},\"radius_m\":{:.1}}}",
            point(a.centre),
            a.radius
        )
        .unwrap();
    }
    s.push_str("],\n \"landmarks\":[");
    for (i, m) in l.landmarks.iter().enumerate() {
        if i > 0 {
            s.push(',');
        }
        write!(
            s,
            "\n  {{\"name\":\"{}\",\"centre\":{}}}",
            m.name,
            point(m.site)
        )
        .unwrap();
    }
    s.push_str("],\n \"brook_mouths\":[");
    for (i, b) in l.brooks.iter().enumerate() {
        if i > 0 {
            s.push(',');
        }
        s.push_str(&point(b.bed[0]));
    }
    s.push_str("],\n \"route_xyz\":[");
    for (i, &p) in r.path.iter().enumerate() {
        if i > 0 {
            s.push(',');
        }
        if i % 8 == 0 {
            s.push_str("\n  ");
        }
        s.push_str(&point(p));
    }
    s.push_str("]\n}\n");
    s.into_bytes()
}

fn player(level: &mut Level, l: &Land) {
    let path = &l.route.path;
    let start = path[0];
    let (o, size) = bounds(path);
    let extent = Point::new(size.x + 60., size.y + 50., size.z + 60.);
    level.object(
        "NavmeshRegionObject",
        "",
        o.vec(),
        extent.vec(),
        IDENTITY,
        WHITE,
        "",
    );
    level.object(
        "CameraObject",
        "",
        Point::new(start.x - 4., start.y + 3., start.z).vec(),
        WHITE,
        [
            0.,
            -std::f64::consts::FRAC_1_SQRT_2,
            0.,
            std::f64::consts::FRAC_1_SQRT_2,
        ],
        WHITE,
        "",
    );

    let mut dx = path[12].x - start.x;
    let mut dz = path[12].z - start.z;
    let (x, z) = (grid(start.x), grid(start.z));
    if l.cell(x, z).bank < 130. {
        let nx = l.cell(x - 8, z).bank - l.cell(x + 8, z).bank;
        let nz = l.cell(x, z - 8).bank - l.cell(x, z + 8).bank;
        let d = len(nx, nz).max(0.1);
        let a = len(dx, dz).max(0.1);
        dx = dx / a + 1.6 * nx / d;
        dz = dz / a + 1.6 * nz / d;
    }
    let facing = 0.5 * atan2(dx, dz);
    level.object(
        "ActorObject",
        TURNER,
        Point::new(start.x, start.y + 1.15, start.z).vec(),
        WHITE,
        [0., sin(facing).into(), 0., cos(facing).into()],
        WHITE,
        "",
    );
    let edge = f64::from(WALL);
    for side in [-edge, edge] {
        level.fixed_env(
            output::WALL,
            [side, 100., 0.],
            [1., 131., edge + 2.],
            IDENTITY,
            WHITE,
        );
        level.fixed_env(
            output::WALL,
            [0., 100., side],
            [edge + 2., 131., 1.],
            IDENTITY,
            WHITE,
        );
    }
}

fn decorate(level: &mut Level, l: &Land, forest: &Forest) {
    let (s, c) = (sin(l.dip * 0.5), cos(l.dip * 0.5));
    for o in &l.objects {
        let yaw = [0., f64::from(o.qy), 0., f64::from(o.qw)];
        let mut part = |file: &str, offset: Point, tint: Point| {
            let (a, b) = (1. - 2. * o.qy * o.qy, 2. * o.qy * o.qw);
            let p = Point::new(
                o.foot.x + o.scale * (a * offset.x + b * offset.z),
                o.foot.y + o.scale * offset.y,
                o.foot.z + o.scale * (a * offset.z - b * offset.x),
            );
            let colour = [tint.x, tint.y, tint.z].map(|t| f64::from(t * o.tint));
            level.fixed_env(file, p.vec(), [o.scale.into(); 3], yaw, colour);
        };
        match o.kind {
            Kind::Tree => {
                let detail = if o.distant {
                    Detail::Distant
                } else {
                    Detail::Normal
                };
                forest.parts(o.model, detail, |file, offset, tint, bark| {
                    let season = if bark {
                        Point::new(1., 1., 1.)
                    } else if o.model >= 3 {
                        l.look.needle
                    } else {
                        l.look.leaf
                    };
                    let [x, y, z] = offset.map(|v| v as f32);
                    let [r, g, b] = tint.map(|v| v as f32);
                    part(
                        file,
                        Point::new(x, y, z),
                        Point::new(r * season.x, g * season.y, b * season.z),
                    );
                });
            }
            Kind::Shrub => {
                let m = &MODELS[o.model];
                part(
                    &format!("Data/Objects/{}", m.file),
                    Point::new(m.dx, m.height * 0.5, m.dz),
                    Point::new(0.78, 0.91, 0.71),
                );
            }
            Kind::Stone | Kind::Crag => {
                let p = Point::new(o.foot.x, o.foot.y + o.height * 0.5, o.foot.z);
                let scale = Point::new(o.sx, o.scale, if o.mirrored { -o.sz } else { o.sz });
                let q = [-s * o.qy, c * o.qy, s * o.qw, c * o.qw].map(f64::from);
                level.fixed_env(
                    &format!("Data/Objects/{}", MODELS[o.model].file),
                    p.vec(),
                    scale.vec(),
                    q,
                    [o.tint, o.tint, 0.97 * o.tint].map(f64::from),
                );
            }
        }
    }
    for p in &l.props {
        level.fixed_env(
            &format!("Data/Objects/{}", p.mesh.file),
            p.centre.vec(),
            p.scale.vec(),
            [p.qx, p.qy, p.qz, p.qw].map(f64::from),
            [f64::from(p.tint); 3],
        );
    }
}

pub(super) fn emit(l: &Land, base: &str, forest: &Forest) -> Result<Generated, String> {
    let sky = Sky {
        dome: "BlueClouds.tga",
        sun: l.look.sun.vec(),
        angle: 322.925,
        fog: l.look.fog.into(),
    };
    let title = format!(
        "{} — {}, {} ({})",
        FORMS[usize::from(l.form)],
        l.look.wood,
        l.look.hour,
        l.seed
    );
    let mut level = Level::new(base, &title, false, false, sky, &layers::LAYERS);
    player(&mut level, l);
    water::add(&mut level, l);
    decorate(&mut level, l, forest);
    if level.object_count() > 70_000 {
        return Err("Landscape has too many objects".into());
    }
    level.ground(&l.vertices, &l.faces);
    paint::textures(l, &mut level)?;
    level
        .files
        .push((format!("Data/Levels/_gen/{base}.json"), itinerary(l)));
    Ok(level.finish())
}
