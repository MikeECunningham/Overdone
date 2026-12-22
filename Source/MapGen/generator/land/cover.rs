//! Vegetation and ground cover. Derived from land_cover.cpp, Overgrowth Online 0.52.
// SPDX-License-Identifier: Apache-2.0
use super::*;

impl Land {
    pub(super) fn heading(&self, i: usize) -> Point {
        let path = &self.route.path;
        let (a, b) = (path[i.saturating_sub(2)], path[(i + 2).min(path.len() - 1)]);
        let d = b.distance(a).max(0.01);
        Point::new((b.x - a.x) / d, 0., (b.z - a.z) / d)
    }
    pub(super) fn beside(&self, i: usize, off: f32) -> Point {
        let p = self.route.path[i];
        let d = self.heading(i);
        Point::new(p.x - d.z * off, p.y, p.z + d.x * off)
    }
    pub(super) fn distance_to_path(&self, x: f32, z: f32) -> f32 {
        let mut d = 1e9f32;
        let mut last = -100;
        let p = &self.route.path;
        for v in -1..=1 {
            for u in -1..=1 {
                let step = self
                    .cell(
                        (grid(x) + u).clamp(-H, H - 1),
                        (grid(z) + v).clamp(-H, H - 1),
                    )
                    .step;
                if (step as i32 - last).abs() < 3 {
                    continue;
                }
                last = step as i32;
                for q in &p[step.saturating_sub(6)..=(step + 6).min(p.len() - 1)] {
                    d = d.min(sq(q.x - x) + sq(q.z - z));
                }
            }
        }
        d.sqrt()
    }
    pub(super) fn shoreline(&self, reach: i32) -> Vec<Edge> {
        let mut edges = Vec::new();
        for z in -reach..=reach {
            for x in -reach..=reach {
                let c = self.cell(x, z);
                if c.bank <= 0. || c.bank > 1. {
                    continue;
                }
                let nx = self.cell(x + 3, z).bank - self.cell(x - 3, z).bank;
                let nz = self.cell(x, z + 3).bank - self.cell(x, z - 3).bank;
                let d = len(nx, nz);
                if d < 1. {
                    continue;
                }
                edges.push(Edge {
                    x: x as f32 - nx / d * c.bank,
                    z: z as f32 - nz / d * c.bank,
                    nx: nx / d,
                    nz: nz / d,
                });
            }
        }
        edges
    }
}

#[derive(Clone, Copy)]
pub(super) struct Edge {
    pub x: f32,
    pub z: f32,
    pub nx: f32,
    pub nz: f32,
}

fn ecology(l: &mut Land) {
    let k = l.key;
    let steps = l.route.path.len();
    // Open the tree line at the start, view point and fords.
    let mut view = Vec::with_capacity(steps);
    for i in 0..steps {
        let mut v = smooth(
            -0.12,
            0.3,
            noise(i as f32, 17., 160., k.wrapping_add(36)) + 0.5 * l.open - 0.22,
        );
        v = v.max(1. - smooth(25., 70., i as f32));
        v = v.max(1. - smooth(30., 85., i.abs_diff(l.route.high) as f32));
        for f in &l.route.fords {
            v = v.max(1. - smooth(25., 75., i.abs_diff(f.at) as f32));
        }
        view.push(v);
    }
    let mut tongue = steps / 2;
    for i in steps / 4..steps * 3 / 4 {
        if view[i] < view[tongue] - 0.02 {
            tongue = i;
        }
    }
    let wood = l.beside(tongue, if k % 2 != 0 { 36. } else { -36. });
    let along = l.heading(tongue);
    let heights: Vec<_> = l.cells.iter().map(|c| c.y).collect();
    output::rows(&mut l.cells, N, |row, line| {
        let z = 511 - row as i32;
        for (j, c) in line.iter_mut().enumerate() {
            let x = j as i32 - H;
            let dx = (heights[at((x + 3).min(511), z)] - heights[at((x - 3).max(-512), z)]) / 6.;
            let dz = (heights[at(x, (z + 3).min(511))] - heights[at(x, (z - 3).max(-512))]) / 6.;
            c.slope = len(dx, dz);
            let (x, z) = (x as f32, z as f32);
            let north = (0.5 * dx + 0.8 * dz) / (0.24 + c.slope);
            let h = c.y - c.low;
            let g = noise(x, z, 39., k.wrapping_add(34));
            let small = noise(x, z, 13., k.wrapping_add(35));
            c.wet = sat(0.46
                + 0.2 * north
                + 0.23 * g
                + 0.34 * c.runoff
                + 0.54 * (1. - smooth(0., 18., c.bank.min(c.brook)))
                - h * 0.003);
            c.stone = smooth(1.03, 1.65, c.slope + 0.34 * g + 0.19 * small);
            let warp = noise(x, z, 85., k.wrapping_add(31));
            let grove = noise(x + 32. * warp, z + 26. * g, 117., k.wrapping_add(32))
                + 0.36 * g
                + 0.14 * small;
            let mut score =
                grove + 0.35 * c.wet + 0.19 * north + 0.28 * smooth(0.12, 0.54, c.slope);
            score += 0.22 * smooth(15., 68., h) - 0.18 - 0.42 * l.open + l.look.thick;
            score += 0.42 * noise(x, z, 290., k.wrapping_add(37));
            let broad = noise(x, z, 210., k.wrapping_add(38));
            let radius = x.abs().max(z.abs());
            score += 1.25
                * smooth(
                    352.,
                    452.,
                    mix(len(x, z) * 0.84, radius, smooth(400., 470., radius))
                        + 48. * warp
                        + 62. * broad,
                );
            score -= 1.65 * (1. - smooth(14., 77., c.trail)) * view[c.step];
            let u = (x - wood.x) * along.x + (z - wood.z) * along.z;
            let v = (z - wood.z) * along.x - (x - wood.x) * along.z;
            score = score.max(1.2 - len(u / 68., v / 54.) + 0.12 * small);
            c.forest = smooth(-0.12, 0.10, score)
                * (1. - c.stone)
                * smooth(1., 6., c.bank)
                * smooth(-2., 6., c.opening)
                * smooth(2., 7., c.trail);
        }
    });
}

fn plant(l: &mut Land, r: &mut Random, mut o: Object) {
    loop {
        let (u, v) = (r.roll(-1., 1.), r.roll(-1., 1.));
        if (0.001..=1.).contains(&(u * u + v * v)) {
            let mag = len(u, v);
            o.qy = u / mag;
            o.qw = v / mag;
            break;
        }
    }
    o.foot.y = l.height(o.foot.x, o.foot.z) - if o.kind == Kind::Tree { 0.21 } else { 0.10 };
    l.objects.push(o);
}

fn place(l: &mut Land) {
    use stock::{BUSH, SAPLING, SHORT};
    let mut r = Random::new(l.seed, random::DRESS);
    let mut buckets = vec![Vec::<usize>::new(); 128 * 128];
    let mut parts = 0;
    let mut placed = 0;
    // Resolve overlapping crowns in proposal order. Distances come from
    // nearby eight metre cells, independent of the chosen detail levels.
    'tree: for _ in 0..118000 {
        if placed >= 13700 || parts >= 39800 {
            break;
        }
        let (x, z) = (r.roll(-506., 506.), r.roll(-506., 506.));
        let c = l.cell(grid(x), grid(z));
        if c.blocked
            || c.reserved
            || c.wear > 0.2
            || c.slope > 0.83
            || c.bank < 4.
            || c.brook < 2.
            || c.opening < 2.
            || c.trail < 4.
        {
            continue;
        }
        let lone = c.forest < 0.35;
        if r.unit() > c.forest * 0.97 + 0.0016 + 0.016 * (1. - smooth(5., 15., c.bank)) {
            continue;
        }
        let a = (x + 512.) as usize / 8;
        let b = (z + 512.) as usize / 8;
        let large = !c.ledge && !lone && r.unit() < l.look.old;
        let young = !large && r.chance(23);
        let spacing = if large {
            9.3
        } else if young {
            4.6
        } else {
            r.roll(5.8, 7.7)
        };
        for j in b.saturating_sub(2)..=(b + 2).min(127) {
            for k in a.saturating_sub(2)..=(a + 2).min(127) {
                for &n in &buckets[j * 128 + k] {
                    let o = &l.objects[n];
                    let room = if o.height > 20. {
                        9.
                    } else if o.height > 13. {
                        6.4
                    } else {
                        4.8
                    };
                    if sq(o.foot.x - x) + sq(o.foot.z - z) < sq(spacing.max(room)) {
                        continue 'tree;
                    }
                }
            }
        }
        if l.distance_to_path(x, z) < 4.8 {
            continue;
        }
        let distant = x.abs().max(z.abs()) > (WALL + 60) as f32;
        let crest = 4. * c.y
            - l.height(x + 16., z)
            - l.height(x - 16., z)
            - l.height(x, z + 16.)
            - l.height(x, z - 16.);
        let cold = smooth(35., 99., c.y - c.low + 23. * smooth(3., 19., crest));
        let fir = r.unit()
            < sat(cold + l.look.fir)
                * (0.42
                    + 0.52 * smooth(-0.15, 0.68, noise(x, z, 84., l.key.wrapping_add(48)))
                    + 0.5 * l.look.fir.max(0.));
        let mut model = 3 * usize::from(fir) + usize::from(large);
        if fir && r.unit() < l.look.pine {
            model = 6;
        }
        if !distant
            && !lone
            && r.chance(if c.ledge {
                28
            } else {
                2 + (60. * l.look.dead) as i32
            })
        {
            model = if fir { 5 } else { 2 };
        }
        let mut scale = match model {
            1 => r.roll(0.35, 0.49),
            4 => r.roll(0.63, 0.89),
            _ => r.roll(0.72, 1.24),
        };
        if model >= 5 {
            scale = if large { 0.72 } else { r.roll(0.44, 0.64) };
        }
        if c.ledge || lone || young {
            scale *= 0.64;
        }
        let (height, radius) = (TREES[model].height * scale, TREES[model].crown * scale);
        buckets[b * 128 + a].push(l.objects.len());
        let tint = r.roll(0.83, 1.08);
        plant(
            l,
            &mut r,
            Object {
                kind: Kind::Tree,
                model,
                foot: Point::new(x, 0., z),
                scale,
                radius,
                height,
                qy: 0.,
                qw: 1.,
                tint,
                distant,
                sx: 1.,
                sz: 1.,
                mirrored: false,
            },
        );
        parts += if distant { 2 } else { TREES[model].parts };
        l.cells[at(grid(x), grid(z))].trunk = true;
        placed += 1;
    }
    for _ in 0..48000 {
        let (x, z) = (r.roll(-380., 380.), r.roll(-380., 380.));
        let c = l.cell(grid(x), grid(z));
        if c.blocked
            || c.reserved
            || c.trunk
            || c.wear > 0.2
            || c.opening < 3.
            || c.trail < 5.
            || c.bank < 1.5
            || c.slope > 0.65
        {
            continue;
        }
        let sun = l.cell(grid(x + 5.), grid(z + 5.)).forest;
        let edge = sat(l.cell(grid(x - 5.), grid(z - 5.)).forest - sun)
            * smooth(-0.53, 0.24, noise(x, z, 16., l.key.wrapping_add(88)));
        let pocket = if c.ledge { 0.45 } else { 0.17 * c.runoff };
        if r.unit()
            > 0.85 * edge
                + 0.006 * c.forest
                + 0.19 * (1. - smooth(6., 15., c.bank))
                + pocket
                + 0.002
        {
            continue;
        }
        let model = if r.chance(25) {
            SAPLING
        } else if r.chance(60) {
            BUSH
        } else {
            SHORT
        };
        let scale = if model == SAPLING {
            r.roll(0.8, 2.3)
        } else {
            r.roll(0.29, 0.75)
        };
        let radius = MODELS[model].width * scale * 0.5;
        if c.bank < radius + 1. || c.brook < radius || l.distance_to_path(x, z) < radius + 3.2 {
            continue;
        }
        let tint = r.roll(0.68, 0.96);
        plant(
            l,
            &mut r,
            Object {
                kind: Kind::Shrub,
                model,
                foot: Point::new(x, 0., z),
                scale,
                radius,
                height: MODELS[model].height * scale,
                qy: 0.,
                qw: 1.,
                tint,
                distant: false,
                sx: 1.,
                sz: 1.,
                mirrored: false,
            },
        );
    }
}

fn root_mounds(l: &mut Land) {
    let mut occupied = vec![false; N * N];
    for o in &l.props {
        let r = (o.radius + 2.) as i32;
        for z in grid(o.centre.z) - r..=grid(o.centre.z) + r {
            for x in grid(o.centre.x) - r..=grid(o.centre.x) + r {
                occupied[at(x, z)] = true;
            }
        }
    }
    for o in &l.objects {
        if o.kind != Kind::Tree || o.height < 18. || o.distant {
            continue;
        }
        let (x, z) = (grid(o.foot.x), grid(o.foot.z));
        let c = l.cell(x, z);
        if c.slope < 0.12 || c.bank < 10. || c.brook < 8. || c.opening < 7. || c.trail < 11. {
            continue;
        }
        // Undo the entire mound if any cell it touches cannot drain.
        let mut old = [(0, 0.); 81];
        let mut ok = true;
        for j in -4..=4 {
            for i in -4..=4 {
                let k = at(x + i, z + j);
                let soil = &mut l.cells[k];
                if soil.blocked || occupied[k] {
                    ok = false;
                }
                old[((j + 4) * 9 + i + 4) as usize] = (k, soil.y);
                let rise = (o.height * 0.017).min(0.54) * smooth(3.8, 0.5, len(i as f32, j as f32));
                soil.y += (rise * 160.).floor() / 160.;
            }
        }
        if !ok
            || old.iter().any(|&(i, _)| {
                let y = l.cells[i].y;
                [
                    i - N - 1,
                    i - N,
                    i - N + 1,
                    i - 1,
                    i + 1,
                    i + N - 1,
                    i + N,
                    i + N + 1,
                ]
                .iter()
                .all(|&j| l.cells[j].y >= y)
            })
        {
            for (k, v) in old {
                l.cells[k].y = v;
            }
        }
    }
    for i in 0..l.objects.len() {
        let o = &l.objects[i];
        if matches!(o.kind, Kind::Tree | Kind::Shrub) {
            l.objects[i].foot.y =
                l.height(o.foot.x, o.foot.z) - if o.kind == Kind::Tree { 0.21 } else { 0.10 };
        }
    }
}

pub(super) fn populate(l: &mut Land) {
    look::dress(l);
    ecology(l);
    let faces = cliffs::place(l);
    for c in &mut l.cells {
        if c.blocked || c.slope > 0.83 {
            c.forest = 0.;
        } else if c.ledge {
            c.forest = c.forest.max(0.72);
        } else if c.bank > 8. && c.trail > 15. {
            c.forest = c.forest.max(0.31 * c.runoff);
        }
    }
    let mut details = details::Details::new(l);
    details.path();
    details.banks();
    details.landmarks();
    details.windfalls();
    place(details.l);
    root_mounds(details.l);
    details.scree(&faces);
    details.forest_floor();
}
