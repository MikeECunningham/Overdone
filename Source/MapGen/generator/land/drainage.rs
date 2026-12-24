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
    fn insert(&mut self, i: usize, parent: usize, spill: usize) {
        let y = self.bed[i];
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
        // Keep the heights in flood order so a visit need not reach into
        // the full terrain record. Once enqueued a cell can never move.
        f.bed[i] = c.y;
        if c.bank <= 0. {
            f.insert(i, i, 0);
        }
    }
    for &j in &l.sinks {
        let i = (N - 1 - j / N) / STEP * n + j % N / STEP;
        if f.to[i] == UNVISITED {
            f.insert(i, i, 0);
        }
    }
    for h in 0..65536 {
        while f.head[h] != UNVISITED {
            let i = f.head[h] as usize;
            f.head[h] = f.next[i];
            order.push(i as u32);
            let (u, v) = (i % n, i / n);
            let mut visit = |j: usize| {
                if f.to[j] == UNVISITED {
                    f.insert(j, i, h);
                }
            };
            if u > 0 && u + 1 < n && v > 0 && v + 1 < n {
                // Keep scan order. The bucket stack breaks ties in reverse.
                for j in [
                    i - n - 1,
                    i - n,
                    i - n + 1,
                    i - 1,
                    i + 1,
                    i + n - 1,
                    i + n,
                    i + n + 1,
                ] {
                    visit(j);
                }
            } else {
                for b in v.saturating_sub(1)..=(v + 1).min(n - 1) {
                    for a in u.saturating_sub(1)..=(u + 1).min(n - 1) {
                        visit(b * n + a);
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
        if STEP != 1 && i != j {
            let bed = &f.bed;
            let slope = (bed[i] - bed[j]) / STEP as f32;
            let mut creep = 0.;
            if i % n > 0 && i % n < n - 1 && i >= n && i < n * (n - 1) {
                creep = bed[i] - 0.25 * (bed[i + 1] + bed[i - 1] + bed[i + n] + bed[i - n]);
            }
            cut[i] = 1.35f32.min(slope * 0.42 * area[i].sqrt()) + 0.32 * creep;
        }
    }
    if STEP == 1 {
        // Apply the final values by contiguous rows, after the ordered sum.
        output::rows(&mut l.cells, N, |row, cells| {
            let start = (N - 1 - row) * N;
            for (col, c) in cells.iter_mut().enumerate() {
                let i = start + col;
                if f.to[i] != UNVISITED {
                    c.y = f.bed[i];
                    c.runoff = sat((area[i].sqrt() - 2.) * 0.065);
                }
            }
        });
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
