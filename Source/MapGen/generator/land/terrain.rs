//! Relief, paths, erosion and vistas. Derived from land_terrain.cpp in
//! Overgrowth Online 0.52.
// SPDX-License-Identifier: Apache-2.0
use super::drainage::{drainage, erode, outlets};
use super::*;

fn each(cells: &mut [Cell], apply: impl Fn(&mut Cell, f32, f32) + Sync) {
    output::rows(cells, N, |row, line| {
        let z = 511. - row as f32;
        for (i, c) in line.iter_mut().enumerate() {
            apply(c, i as f32 - 512., z);
        }
    });
}

fn swells(l: &mut Land) {
    if l.form == 0 {
        return;
    }
    let key = l.key;
    // Both axes have the same samples, reflected at zero.
    let powers: Vec<_> = (0..=512).map(|i| pow(i as f32, 5.)).collect();
    each(&mut l.cells, |c, x, z| {
        if c.bank <= 0. {
            return;
        }
        let e = pow(powers[x.abs() as usize] + powers[z.abs() as usize], 0.2);
        if e < 285. {
            return;
        }
        let foot = 374.
            + 85. * noise(x, z, 190., key.wrapping_add(194))
            + 30. * noise(x, z, 76., key.wrapping_add(195));
        let high = 13.
            + 26. * sat(0.5 + 0.9 * noise(x, z, 340., key.wrapping_add(196)))
            + 6. * noise(x, z, 58., key.wrapping_add(197));
        let strength = if l.form == 7 { 0.6 } else { 1. };
        let shore = if l.sea {
            smooth(50., 150., c.bank)
        } else {
            smooth(6., 60., c.bank)
        };
        c.y += high * smooth(foot, foot + 105., e) * strength * shore * smooth(24., 80., c.trail);
    });
}

fn road(l: &mut Land) {
    let route = &l.route;
    let path = &route.path;
    let n = path.len();
    each(&mut l.cells, |c, x, z| {
        let i = c.step;
        let p = path[i];
        let width = (19. + (p.y - c.y).abs() * 1.18).clamp(24., 77.);
        if c.trail < width || c.opening < 24. {
            let a = path[if i > 0 {
                i - 1
            } else if route.closed {
                n - 1
            } else {
                0
            }];
            let b = path[if i + 1 < n {
                i + 1
            } else if route.closed {
                0
            } else {
                n - 1
            }];
            let t = ((x - p.x) * (b.x - a.x) + (z - p.z) * (b.z - a.z))
                / (sq(b.x - a.x) + sq(b.z - a.z)).max(0.1);
            let h = p.y + t.clamp(-0.5, 0.5) * (b.y - a.y);
            c.y = mix(c.y, h, smooth(width, 5., c.trail));
            if c.opening < 24. {
                for clearing in &route.clearings {
                    let q = clearing.centre;
                    let d = len(q.x - x, q.z - z) - clearing.radius;
                    c.y = mix(
                        c.y,
                        q.y,
                        smooth(24., 2., d) * smooth(3., 6., c.trail).max(smooth(3., 2., d)),
                    );
                }
            }
        }
        if c.bank == DRY {
            return;
        }
        let d = c.bank;
        let near = smooth(15., 4., c.trail.min(c.opening));
        if d <= 0. {
            let depth = (-d * 0.194).min(0.28);
            let deep = match l.form {
                7 => 0.48,
                0 => 0.94,
                _ => 3.65,
            };
            c.y = c.water - depth - (1. - near) * (deep - 0.28) * smooth(1.4, deep * 2. + 3., -d);
        } else {
            let h = (c.y - c.water).max(0.09);
            let sand = mix(1.15 - 0.29 * c.bar, 1.33, near);
            let shore = if c.opening < 2. && d >= 7.5 {
                h
            } else {
                sand.min(d * 0.148)
            };
            let reach = mix(17., 10., near);
            c.y = c.water + mix(shore, h.min(1.3 * d), smooth(4., reach, d));
        }
    });
}

fn terraces(l: &mut Land) {
    // Read slopes from an unmodified snapshot to keep a shelf from
    // propagating downhill in iteration order.
    let period = 32. + (l.key % 6) as f32;
    let mut bed = vec![0.; N * N];
    output::rows(&mut bed, N, |row, line| {
        let z = 511. - row as f32;
        for (i, out) in line.iter_mut().enumerate() {
            let x = i as f32 - 512.;
            let c = &l.cells[row * N + i];
            let dx = l.height(x + 11., z) - l.height(x - 11., z);
            let dz = l.height(x, z + 11.) - l.height(x, z - 11.);
            let slope = len(dx, dz) / 22.;
            let strength = smooth(0.67, 1.17, slope)
                * smooth(13., 37., c.trail)
                * smooth(5., 23., c.opening)
                * smooth(12., 26., c.bank);
            let mut y = c.y;
            if strength > 0. {
                let datum = x * l.dip + 6. * noise(x, z, 112., l.key.wrapping_add(27));
                let phase = (y - datum) / period;
                let phase = phase - phase.floor();
                y += strength * 0.49 * period * (smooth(0.41, 0.71, phase) - phase);
                let notch = noise(x, z, 76., l.key.wrapping_add(104)).abs();
                let gully = smooth(0.19, 0.01, notch);
                y = mix(y, c.y - 5. * gully, strength * gully).clamp(c.low + 0.5, c.low + 178.);
            }
            *out = y;
        }
    });
    for (c, h) in l.cells.iter_mut().zip(bed) {
        c.y = h;
    }
}
fn slopes(l: &mut Land) {
    for z in -H..H {
        for x in -H..H {
            let dx = l.cell((x + 3).min(511), z).y - l.cell((x - 3).max(-512), z).y;
            let dz = l.cell(x, (z + 3).min(511)).y - l.cell(x, (z - 3).max(-512)).y;
            l.cells[at(x, z)].slope = len(dx, dz) / 6.;
        }
    }
}
fn microrelief(l: &mut Land) {
    each(&mut l.cells, |c, x, z| {
        let allow = smooth(4., 13., c.trail)
            * smooth(2., 9., c.opening)
            * smooth(6., 21., c.bank)
            * smooth(4., 10., c.brook);
        if allow == 0. {
            return;
        }
        let s = c.slope;
        let patch = noise(x, z, 21., l.key.wrapping_add(105));
        let small = noise(x, z, 5., l.key.wrapping_add(106));
        let hill = smooth(0.09, 0.49, s);
        let damp = sat(0.53 + patch + 0.41 * c.runoff - 0.004 * (c.y - c.low));
        let hummock = 0.54 * damp * smooth(-0.34, 0.81, small);
        let slump = 0.53 * small * smooth(0.04, 0.74, patch);
        let ripple = 0.23 * sin(1.49 * c.y + patch * 3.) * smooth(0.46, -0.22, patch);
        let change = mix(hummock, slump + ripple, hill) - 0.45 * c.runoff * hill;
        c.y += allow * smooth(1.03, 0.72, s) * change.clamp(-0.78, 0.78);
    });
}
fn margin(l: &mut Land) {
    const R: i32 = 390;
    const SIDE: i32 = 2 * R;
    const COUNT: usize = 4 * SIDE as usize;
    let edge = |x: i32, z: i32| {
        if z == -R {
            x + R
        } else if x == R {
            SIDE + z + R
        } else if z == R {
            2 * SIDE + R - x
        } else {
            3 * SIDE + R - z
        }
    };
    let mut profile = vec![0.; COUNT];
    let mut crest = vec![0.; COUNT];
    let mut mean = vec![0.; COUNT];
    for (i, height) in profile.iter_mut().enumerate() {
        let t = i as i32 % SIDE - R;
        let (x, z) = match i as i32 / SIDE {
            0 => (t, -R),
            1 => (R, t),
            2 => (-t, R),
            _ => (-R, -t),
        };
        *height = l
            .cell(x, z)
            .y
            .max(l.cell(x.clamp(-WALL, WALL), z.clamp(-WALL, WALL)).y);
    }
    for i in 0..COUNT {
        crest[i] = profile[i];
        for j in -72..=72i32 {
            let y = profile[(i as i32 + j + COUNT as i32) as usize % COUNT];
            crest[i] = crest[i].max(y - 0.18 * j.abs() as f32);
            mean[i] += y / 145.;
        }
    }
    each(&mut l.cells, |c, x, z| {
        let r = x.abs().max(z.abs());
        if r <= R as f32 || (l.sea && c.bank <= 0.) {
            return;
        }
        let a = noise(x, z, 184., l.key.wrapping_add(191));
        let b = noise(x, z, 69., l.key.wrapping_add(192));
        let rise = 27. + 6. * a + 3. * b + 5. * sin(x * 0.006 + z * 0.01);
        let i = edge((x as i32).clamp(-R, R), (z as i32).clamp(-R, R)) as usize;
        let target = (crest[i] + if l.form == 0 { 26. } else { 19. } + 3. * b).max(mean[i] + rise);
        let weight = smooth(
            391. + 18. * sat(0.5 + 0.8 * a + 0.4 * b),
            484. + 15. * b + 9. * a,
            r,
        ) * smooth(1., 29., c.bank);
        c.y = mix(c.y, target.max(c.y * 0.19 + target * 0.81), weight);
    });
}

fn weather(l: &mut Land) {
    let grade = match l.form {
        2 | 7 => 0.74,
        1 | 6 => 0.91,
        _ => 1.98,
    };
    for forward in [true, false] {
        let index = |j| if forward { j } else { N * N - 1 - j };
        for j in 0..N * N {
            let i = index(j);
            let mut y = l.cells[i].y;
            let at = |j| l.cells[index(j)].y;
            let left = j % N > 0;
            let right = j % N < N - 1;
            if left {
                y = y.min(at(j - 1) + grade);
            }
            if j >= N {
                y = y.min(at(j - N) + grade);
                if left {
                    y = y.min(at(j - N - 1) + grade * 1.33);
                }
                if right {
                    y = y.min(at(j - N + 1) + grade * 1.33);
                }
            }
            l.cells[i].y = y;
        }
    }
}

fn settle_brooks(l: &mut Land) {
    let mut brooks = std::mem::take(&mut l.brooks);
    for b in &mut brooks {
        let mut previous = None;
        for p in b.line.iter_mut().rev() {
            let mut y = l.height(p.x, p.z);
            for k in 0..8 {
                let turn = k as f32 * 0.785398;
                y = y.min(l.height(
                    p.x + (p.half + 0.8) * cos(turn),
                    p.z + (p.half + 0.8) * sin(turn),
                ));
            }
            if l.cell(grid(p.x), grid(p.z)).bank > 2. {
                p.y = p.y.min(y + 0.1);
            }
            if let Some(upstream) = previous {
                p.y = p.y.min(upstream - 0.0015);
            }
            previous = Some(p.y);
        }
        for q in &mut b.bed {
            let mut best = 1e9;
            for p in &b.line {
                let d = sq(p.x - q.x) + sq(p.z - q.z);
                if d < best {
                    best = d;
                    q.y = p.y;
                }
            }
        }
    }
    l.brooks = brooks;
    for j in 0..N * N {
        let c = &l.cells[j];
        if c.brook < 3.5 {
            let (x, z) = coords(j);
            if let Some((_, bed)) = l.stream(x as f32, z as f32) {
                let floor = if c.bank < 8. { c.water + 0.00625 } else { -1e9 };
                l.cells[j].y =
                    c.y.min(mix(floor.max(bed), c.y, smooth(0.57, 3.5, c.brook)));
            }
        }
    }
    drainage::<1>(l);
}
fn vistas(l: &mut Land) {
    let mut route = std::mem::take(&mut l.route);
    for a in &mut route.clearings {
        a.centre.y = l.height(a.centre.x, a.centre.z);
    }
    let mut best = -1.;
    for (i, p) in route.path.iter_mut().enumerate() {
        p.y = l.height(p.x, p.z);
        if i % 5 != 0 {
            continue;
        }
        let mut view = 0.;
        for j in 0..24 {
            let theta = j as f32 * 0.2617994;
            let (x, z) = (cos(theta), sin(theta));
            let mut angle = -10.;
            for d in (6..=336).step_by(6) {
                let d = d as f32;
                let (u, v) = (p.x + d * x, p.z + d * z);
                if u.abs().max(v.abs()) > 460. {
                    break;
                }
                let c = l.cell(grid(u), grid(v));
                let h = (c.y.max(c.water) - p.y - 1.7) / d;
                if h >= angle {
                    view += 1. + d * 0.005;
                }
                angle = h.max(angle);
            }
        }
        if view > best {
            best = view;
            route.high = i;
        }
    }
    route.edge = route.path.len() / 4;
    l.route = route;
}

pub(super) fn terrain(seed: u64, form: u8) -> Land {
    let mut r = Random::new(seed, random::LAND);
    let cell = Cell {
        water: -90.,
        bank: DRY,
        brook: 100.,
        ..Cell::default()
    };
    let mut l = Land {
        seed,
        key: r.next(),
        form,
        cells: vec![cell; N * N],
        ..Land::default()
    };
    forms::shape(&mut l, &mut r);
    survey::banks(&mut l);
    survey::survey(&mut l, &mut r);
    swells(&mut l);
    outlets(&mut l);
    erode(&mut l);
    road(&mut l);
    if !matches!(form, 1 | 2 | 6 | 7) {
        terraces(&mut l);
    }
    let (parents, _) = drainage::<1>(&mut l);
    brooks::tributaries(&mut l, &parents);
    slopes(&mut l);
    microrelief(&mut l);
    weather(&mut l);
    for _ in 0..2 {
        margin(&mut l);
        weather(&mut l);
        drainage::<1>(&mut l);
    }
    settle_brooks(&mut l);
    slopes(&mut l);
    vistas(&mut l);
    l
}
