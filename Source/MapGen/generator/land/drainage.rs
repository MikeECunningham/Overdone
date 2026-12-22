//! Drainage and erosion. Derived from land_terrain.cpp in Overgrowth Online 0.52.
// SPDX-License-Identifier: Apache-2.0
use super::*;

pub(super) fn outlets(l: &mut Land) {
    if matches!(l.form, 0 | 1 | 7) || l.sea {
        return;
    }
    let mut low = Vec::new();
    for z in -382..=382 {
        for x in -382..=382 {
            let i = at(x, z);
            let c = l.cells[i];
            if c.bank >= 45.
                && c.trail >= 24.
                && [i - 1, i + 1, i - N, i + N]
                    .iter()
                    .all(|&j| c.y < l.cells[j].y)
            {
                low.push(i);
            }
        }
    }
    low.sort_by(|&a, &b| l.cells[a].y.partial_cmp(&l.cells[b].y).unwrap());
    for i in low {
        let (x, z) = coords(i);
        if !l.sinks.iter().any(|&j| {
            let (u, v) = coords(j);
            sq((x - u) as f32) + sq((z - v) as f32) < sq(117.)
        }) {
            l.sinks.push(i);
            if l.sinks.len() == 16 {
                break;
            }
        }
    }
    if l.sinks.is_empty() {
        l.sinks.push(at(0, 0));
    }
}

const UNVISITED: u32 = u32::MAX;
struct Flood {
    to: Vec<u32>,
    next: Vec<u32>,
    head: Vec<u32>,
    bed: Vec<f32>,
}
impl Flood {
    fn insert(&mut self, i: usize, parent: usize, spill: usize, y: f32) {
        let level = spill.max((y * 160. + 22400.5) as usize).min(65535);
        self.bed[i] = (level as f32 - 22400.) / 160.;
        self.next[i] = self.head[level];
        self.head[level] = i as u32;
        self.to[i] = parent as u32;
    }
}
/// The buckets represent exact heights in the saved 16-bit terrain. A bucket
/// is a stack, so tied elevations have the same upstream order on all targets.
/// Coarse passes produce erosion. Full resolution also sets runoff and beds.
pub(super) fn drainage<const STEP: usize>(l: &mut Land) -> (Vec<u32>, Vec<f32>) {
    let n = N / STEP;
    let mut f = Flood {
        to: vec![UNVISITED; n * n],
        next: vec![0; n * n],
        head: vec![UNVISITED; 65536],
        bed: vec![0.; n * n],
    };
    let index = |i: usize| (N - 1 - i / n * STEP) * N + i % n * STEP;
    let mut order = Vec::with_capacity(n * n);
    for i in 0..n * n {
        let c = &l.cells[index(i)];
        if c.bank <= 0. {
            f.insert(i, i, 0, c.y);
        }
    }
    for &j in &l.sinks {
        let i = (N - 1 - j / N) / STEP * n + j % N / STEP;
        if f.to[i] == UNVISITED {
            f.insert(i, i, 0, l.cells[index(i)].y);
        }
    }
    for h in 0..65536 {
        while f.head[h] != UNVISITED {
            let i = f.head[h] as usize;
            f.head[h] = f.next[i];
            order.push(i as u32);
            let (u, v) = (i % n, i / n);
            for b in v.saturating_sub(1)..=(v + 1).min(n - 1) {
                for a in u.saturating_sub(1)..=(u + 1).min(n - 1) {
                    let j = b * n + a;
                    if f.to[j] == UNVISITED {
                        f.insert(j, i, h, l.cells[index(j)].y);
                    }
                }
            }
        }
    }
    let mut cut = if STEP == 1 {
        Vec::new()
    } else {
        vec![0.; n * n]
    };
    let mut area = vec![1f32; n * n];
    for i in order.into_iter().rev() {
        let i = i as usize;
        let j = f.to[i] as usize;
        if i != j {
            area[j] += area[i];
        }
        if STEP == 1 {
            let c = &mut l.cells[index(i)];
            c.y = f.bed[i];
            c.runoff = sat((area[i].sqrt() - 2.) * 0.065);
        } else if i != j {
            let bed = &f.bed;
            let slope = (bed[i] - bed[j]) / STEP as f32;
            let mut creep = 0.;
            if i % n > 0 && i % n < n - 1 && i >= n && i < n * (n - 1) {
                creep = bed[i] - 0.25 * (bed[i + 1] + bed[i - 1] + bed[i + n] + bed[i - n]);
            }
            cut[i] = 1.35f32.min(slope * 0.42 * area[i].sqrt()) + 0.32 * creep;
        }
    }
    (f.to, cut)
}

pub(super) fn erode(l: &mut Land) {
    const S: usize = N / 4;
    for _ in 0..3 {
        let (_, mut cut) = drainage::<4>(l);
        // This smoothing pass depends on the previous cell in scan order.
        for i in S + 1..S * (S - 1) - 1 {
            cut[i] = 0.4 * cut[i] + 0.15 * (cut[i - 1] + cut[i + 1] + cut[i - S] + cut[i + S]);
        }
        output::rows(&mut l.cells, N, |row, cells| {
            let z = N - 1 - row;
            for (x, c) in cells.iter_mut().enumerate() {
                let i = (z / 4).min(S - 2) * S + (x / 4).min(S - 2);
                let (a, b) = ((x % 4) as f32 * 0.25, (z % 4) as f32 * 0.25);
                c.y -= smooth(6., 35., c.bank)
                    * mix(
                        mix(cut[i], cut[i + 1], a),
                        mix(cut[i + S], cut[i + S + 1], a),
                        b,
                    );
            }
        });
    }
}
