//! Reject inaccessible, implausible or overly expensive candidates before
//! handing anything to the engine. Derived from land_check.cpp and
//! land_level.cpp in Overgrowth Online 0.52.
// SPDX-License-Identifier: Apache-2.0
use super::*;

fn require(test: bool, reason: &str) -> Result<(), String> {
    if test {
        Ok(())
    } else {
        Err(reason.into())
    }
}

pub(super) fn check(l: &mut Land) -> Result<(), String> {
    let mut peak = 0f32;
    for (i, c) in l.cells.iter().enumerate() {
        peak = peak.max(c.y - c.low);
        if c.bank > 1. && c.bank <= 6. && c.y < c.water - 0.01 {
            let (x, z) = coords(i);
            require(x.abs().max(z.abs()) >= 500, "Unexpected flooding")?;
        }
    }
    require((4.0..=195.).contains(&peak), "Terrain relief out of range")?;
    let r = &l.route;
    let mut length = 0.;
    let mut grade = 0f32;
    let mut edge = r.edge;
    for pair in r.path.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        let d = b.distance(a);
        length += d;
        grade = grade.max((b.y - a.y).abs() / d);
        let under = l.cell(grid(b.x), grid(b.z));
        require(under.bank > 1. || b.y >= under.water - 0.36, "Deep ford")?;
    }
    require(
        (400.0..=1300.).contains(&length) && grade <= 0.27,
        "Trail too steep or wrong length",
    )?;
    require(
        (6..=10).contains(&r.clearings.len()),
        "Wrong number of clearings",
    )?;
    for a in &r.clearings {
        let p = a.centre;
        require((7.5..=15.).contains(&a.radius), "Wrong clearing size")?;
        for z in -15..=15 {
            for x in -15..=15 {
                if len(x as f32, z as f32) <= a.radius {
                    require(
                        (l.height(p.x + x as f32, p.z + z as f32) - p.y).abs() < 0.025,
                        "Uneven clearing",
                    )?;
                }
            }
        }
    }
    let mut nearest = 1e6;
    let mut pieces = 0;
    let mut rock_tris = 0;
    let mut small = l.props.len();
    let mut trees = 0;
    let mut triangles = 48;
    let mut load = vec![60; r.path.len()];
    let mut add = |p: Point, tris: usize| {
        triangles += tris;
        for (q, sum) in r.path.iter().zip(&mut load) {
            if sq(q.x - p.x) + sq(q.z - p.z) <= 22500. {
                *sum += tris;
            }
        }
    };
    for o in &l.objects {
        let p = o.foot;
        let pad = if o.kind == Kind::Tree { 0.9 } else { o.radius };
        match o.kind {
            Kind::Tree => {
                let embed = l.ground(p.x, p.z) - p.y;
                require(embed > 0.2 && embed < 0.97, "Tree root off ground")?;
                for i in (40..r.path.len() - 40).step_by(2) {
                    let d = p.distance(r.path[i]);
                    if d < nearest {
                        nearest = d;
                        edge = i;
                    }
                }
                trees += 1;
                let tree = &TREES[o.model];
                add(
                    p,
                    if o.distant {
                        tree.far_tris
                    } else {
                        tree.near_tris
                    },
                );
            }
            Kind::Stone | Kind::Crag => {
                pieces += 1;
                let tris = MODELS[o.model].triangles;
                rock_tris += tris;
                add(p, tris);
                let middle = p.y + 0.5 * o.height;
                require(
                    middle - l.ground(p.x, p.z) <= 0.5 * o.height,
                    "Floating rock",
                )?;
            }
            Kind::Shrub => {
                small += 1;
                add(p, MODELS[o.model].triangles);
            }
        }
        require(l.cell(grid(p.x), grid(p.z)).bank > -0.5, "Object in water")?;
        require(
            r.clearings
                .iter()
                .all(|a| a.centre.distance(p) > pad + a.radius),
            "Blocked clearing",
        )?;
        require(
            r.path
                .iter()
                .all(|a| sq(a.x - p.x) + sq(a.z - p.z) > sq(pad + 2.5)),
            "Blocked trail",
        )?;
    }
    require(nearest < 20., "Missing forest edge")?;
    let mut steps = 0;
    for (i, o) in l.props.iter().enumerate() {
        let p = o.centre;
        let h = o.scale.y * o.mesh.height;
        add(p, o.mesh.triangles);
        require(
            (sq(o.qx) + sq(o.qy) + sq(o.qz) + sq(o.qw) - 1.).abs() < 0.0001
                && (p.x + p.y + p.z).is_finite()
                && h > 0.,
            "Invalid prop transform",
        )?;
        let bottom = o.local(0., -0.5, 0.);
        let (x, z) = (bottom.x, bottom.z);
        match o.support {
            Support::Span => {
                for t in [-0.41, 0.41] {
                    let foot = o.local(t, -0.5, 0.);
                    require(l.ground(foot.x, foot.z) > foot.y, "Unsupported log end")?;
                }
            }
            Support::Mounted => {
                require(i > 0, "Orphaned plaque")?;
                let post = l.props[i - 1].centre;
                require(
                    post.distance(p) < 0.12 && (p.y - post.y).abs() < 0.8,
                    "Detached plaque",
                )?;
            }
            _ => {
                let v = o.local(o.mesh.contact_x, -0.5, o.mesh.contact_z);
                let seated = if o.support == Support::Tread {
                    l.height(v.x, v.z) > v.y
                } else {
                    l.ground(v.x, v.z) > v.y && l.ground(x, z) - bottom.y < 0.45 + 1.2 * h
                };
                if !seated {
                    return Err(format!("Unsupported prop {}", o.mesh.file));
                }
            }
        }
        require(
            r.clearings
                .iter()
                .all(|a| a.centre.distance(bottom) > o.radius + a.radius),
            "Prop in clearing",
        )?;
        let under = l.cell(grid(x), grid(z));
        if o.support == Support::Tread {
            let above = p.y + 0.5 * h - under.water;
            require(
                under.trail < 1.5 && under.bank < 2. && above < 0.17 && above > 0.04,
                "Unsafe ford tread",
            )?;
            steps += 1;
        } else if under.trail < o.radius + 5. {
            require(
                r.path.iter().all(|q| q.distance(bottom) > o.radius + 2.5),
                "Prop blocks trail",
            )?;
        }
    }
    require(steps >= 3 * r.fords.len(), "Missing ford stones")?;
    require(l.brooks.len() <= 6, "Too many brooks")?;
    let (mut below, mut other) = (0., 0.);
    for b in &l.brooks {
        require(b.wet >= 3 && b.wet < b.bed.len(), "Broken brook")?;
        for j in 8..b.line.len().saturating_sub(8) {
            let (a, p, q) = (b.line[j - 1], b.line[j], b.line[j + 1]);
            require(a.y < p.y, "Reversed brook")?;
            let (dx, dz) = (p.x - a.x, p.z - a.z);
            let d = len(dx, dz).max(0.01);
            let [u, v] = [-3., 3.].map(|k| p.y - l.ground(p.x - dz / d * k, p.z + dx / d * k));
            if l.cell(grid(p.x), grid(p.z)).bank > 6. && u.max(v) > below {
                below = u.max(v);
                other = u.min(v);
            }
            let fall = (q.y - a.y) / (q.along - a.along);
            require(
                l.ground(p.x, p.z) < p.y + if fall > 1.1 { 0.4 + 0.12 * fall } else { -0.04 },
                "Dry brook",
            )?;
        }
    }
    require(below < 3.5 && other < 1., "Brook above its banks")?;
    require((1..=6).contains(&l.landmarks.len()), "Missing landmarks")?;
    require(
        pieces <= 4000 && rock_tris <= 1_500_000,
        "Rock budget exceeded",
    )?;
    require(
        small <= 25000
            && trees <= 14000
            && triangles <= 60_000_000
            && load.iter().all(|&t| t <= 8_000_000),
        "Placement budget exceeded",
    )?;
    l.route.edge = edge;
    l.route.length = length;
    l.route.grade = grade;
    Ok(())
}
