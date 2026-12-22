//! Trace the most persistent stream in each drainage basin. The bank,
//! collision surface and water ribbon all sample the same channel.
//! Derived from land_terrain.cpp, Overgrowth Online 0.52.
// SPDX-License-Identifier: Apache-2.0
use super::*;

fn catchment(l: &Land, parents: &[u32], sector: usize) -> Brook {
    let mut best = Vec::new();
    let mut line = Vec::new();
    let mut highest = 0.;
    for z in (-350..=350).step_by(6) {
        for x in (-350..=350).step_by(6) {
            if l.cell(x, z).bank < 53. {
                continue;
            }
            if l.form == 0 && usize::from(x > 0) + 2 * usize::from(z > 0) != sector {
                continue;
            }
            let mut i = (z + H) as usize * N + (x + H) as usize;
            line.clear();
            let mut score = 0.;
            for j in 0..340 {
                let (u, v) = ((i % N) as i32 - H, (i / N) as i32 - H);
                let c = l.cell(u, v);
                if v.abs() > 360
                    || u.abs() > 360
                    || c.opening < 14.
                    || c.trail < 16.
                    || c.brook < 25.
                {
                    break;
                }
                line.push(Point::new(u as f32, c.y, v as f32));
                if c.bank <= 0. {
                    if j > 46 && score > highest {
                        best.clone_from(&line);
                        highest = score;
                    }
                    break;
                }
                score += 0.27 + c.runoff - if j > 185 { 1.2 } else { 0. };
                if parents[i] as usize == i {
                    break;
                }
                i = parents[i] as usize;
            }
        }
    }
    let mut b = Brook::default();
    if best.is_empty() {
        return b;
    }
    best.reverse();
    for i in (0..best.len()).step_by(4) {
        let mut p = best[i];
        if i != 0 && i + 3 < best.len() {
            p.x = 0.;
            p.z = 0.;
            for q in &best[i - 3..=i + 3] {
                p.x += q.x / 7.;
                p.z += q.z / 7.;
            }
        }
        let water = l.cell(grid(p.x), grid(p.z)).water;
        p.y = if let Some(q) = b.bed.last() {
            let d = p.distance(*q);
            if d < 2.7 {
                continue;
            }
            (q.y + 0.003 * d).max((water + 0.11).max(l.height(p.x, p.z) - 0.22))
        } else {
            water
        };
        b.bed.push(p);
    }
    b.wet = b.bed.len() - 1;
    for (i, p) in b.bed.iter().enumerate() {
        b.half.push(
            mix(1.02, 0.5, smooth(0., 1., i as f32 / b.wet.max(1) as f32))
                * (1. + 0.3 * noise(p.x, p.z, 9., l.key.wrapping_add(121))),
        );
    }
    for i in (4..b.bed.len().saturating_sub(8)).step_by(10) {
        let mut best = i;
        let fall = |j: usize| {
            let (a, c) = (b.bed[j - 1], b.bed[j + 1]);
            (c.y - a.y) / c.distance(a)
        };
        for j in i..i + 6 {
            if fall(j) < fall(best) {
                best = j;
            }
        }
        b.pool.get_or_insert(best);
        if fall(best) > 0.12 {
            continue;
        }
        b.half[best - 1] += 0.35;
        b.half[best] += 0.9;
        b.half[best + 1] += 0.35;
    }
    b
}

fn trace(key: u32, b: &mut Brook) {
    let n = b.bed.len();
    let mut along = 0.;
    let mut add = |x, y, z, half| {
        if let Some(last) = b.line.last() {
            along += len(x - last.x, z - last.z);
        }
        b.line.push(Step {
            x,
            y,
            z,
            half,
            along,
        });
    };
    // Extend the mouth a few metres under the river.
    let (a, c) = (b.bed[0], b.bed[1]);
    let d = a.distance(c);
    let (dx, dz) = ((a.x - c.x) / d, (a.z - c.z) / d);
    for i in (1..=6).rev() {
        let t = i as f32 * 0.5;
        add(
            a.x + dx * t,
            a.y - 0.022 * t,
            a.z + dz * t,
            b.half[0] + 0.12 * t,
        );
    }
    for i in 0..n - 1 {
        let (p, a, c, q) = (
            b.bed[i.saturating_sub(1)],
            b.bed[i],
            b.bed[i + 1],
            b.bed[(i + 2).min(n - 1)],
        );
        let steps = 2.max((c.distance(a) * 2.).ceil() as usize);
        for k in 0..steps + usize::from(i + 2 == n) {
            let t = k as f32 / steps as f32;
            let t2 = t * t;
            let t3 = t2 * t;
            let curve = |p0, p1, p2, p3| {
                0.5 * (2. * p1
                    + (p2 - p0) * t
                    + (2. * p0 - 5. * p1 + 4. * p2 - p3) * t2
                    + (3. * p1 - p0 - 3. * p2 + p3) * t3)
            };
            let x = curve(p.x, a.x, c.x, q.x);
            let z = curve(p.z, a.z, c.z, q.z);
            let wander = 0.34
                * noise(x, z, 4.3, key.wrapping_add(122))
                * smooth(0., 3., i.min(n - 2 - i) as f32);
            let d = c.distance(a).max(0.01);
            add(
                x - wander * (c.z - a.z) / d,
                mix(a.y, c.y, mix(t, smooth(0.28, 0.72, t), 0.62)),
                z + wander * (c.x - a.x) / d,
                mix(b.half[i], b.half[i + 1], smooth(0., 1., t)),
            );
        }
    }
}

impl Land {
    /// Signed distance to the wet edge and bed height at a point.
    pub(super) fn stream(&self, x: f32, z: f32) -> Option<(f32, f32)> {
        if self.course.is_empty() || x.abs() > 500. || z.abs() > 500. {
            return None;
        }
        let (i, j) = (grid(x), grid(z));
        let mut last = -1;
        let mut best = 1e9;
        let mut bed = 0.;
        for v in -1..=1 {
            for u in -1..=1 {
                let id = self.course[at(i + u, j + v)];
                if id < 0 || id == last {
                    continue;
                }
                last = id;
                let line = &self.brooks[(id >> 16) as usize].line;
                let part = (id & 65535) as usize;
                for k in part.saturating_sub(3).max(1)..=(part + 3).min(line.len() - 1) {
                    let (a, c) = (line[k - 1], line[k]);
                    let (dx, dz) = (c.x - a.x, c.z - a.z);
                    let t = sat(((x - a.x) * dx + (z - a.z) * dz) / (dx * dx + dz * dz).max(1e-6));
                    let d = len(x - a.x - t * dx, z - a.z - t * dz);
                    let half = mix(a.half, c.half, t);
                    if d - half >= best {
                        continue;
                    }
                    best = d - half;
                    let deep = sat(half - 0.74);
                    let top = line.last()?.along - mix(a.along, c.along, t);
                    bed = mix(a.y, c.y, t)
                        - 0.24
                        - 0.12 * deep
                        - 0.16 * smooth(0.4, 1.6, (c.y - a.y) / (c.along - a.along).max(0.1))
                        + 0.34 * smooth(1.1, 0.2, top)
                        + smooth(-0.68, 0.69, best) * (0.51 + 0.12 * deep);
                }
            }
        }
        (best < 1e8).then_some((best, bed))
    }
}

pub(super) fn tributaries(l: &mut Land, parents: &[u32]) {
    let count = match l.form {
        0 => 4,
        1 => 2,
        _ => return,
    };
    let mut distance = vec![1e5; N * N];
    l.course = vec![-1; N * N];
    for sector in 0..count {
        let mut b = catchment(l, parents, sector);
        if b.wet < 3 {
            continue;
        }
        trace(l.key, &mut b);
        let brook = l.brooks.len();
        for i in 1..b.line.len() {
            let (a, p) = (b.line[i - 1], b.line[i]);
            let (dx, dz) = (p.x - a.x, p.z - a.z);
            for z in grid(p.z.min(a.z)) - 6..=grid(p.z.max(a.z)) + 6 {
                for x in grid(p.x.min(a.x)) - 6..=grid(p.x.max(a.x)) + 6 {
                    let j = at(x, z);
                    let (x, z) = (x as f32, z as f32);
                    let t = sat(((x - a.x) * dx + (z - a.z) * dz) / (dx * dx + dz * dz));
                    let d = len(x - a.x - t * dx, z - a.z - t * dz) - mix(a.half, p.half, t);
                    if d >= distance[j] {
                        continue;
                    }
                    distance[j] = d;
                    l.course[j] = ((brook << 16) | i) as i32;
                    if l.cells[j].bank > 0. {
                        l.cells[j].brook = d;
                    }
                }
            }
        }
        l.brooks.push(b);
    }
    for j in 0..N * N {
        let c = &l.cells[j];
        if c.brook < 3.5 {
            let (x, z) = coords(j);
            if let Some((_, bed)) = l.stream(x as f32, z as f32) {
                l.cells[j].y = mix((c.water + 0.075).max(bed), c.y, smooth(0.57, 3.5, c.brook));
            }
        }
    }
}
