//! Sub-metre shore distances, trail stations and clearings.
//! Derived from land_terrain.cpp in Overgrowth Online 0.52.
// SPDX-License-Identifier: Apache-2.0
use super::*;

struct Site {
    x: f32,
    cost: f32,
    begin: f32,
    id: usize,
}
/// Lower envelope of squared distances to sites in increasing x order.
/// A fractional site retains the actual bank crossing between grid points.
#[derive(Default)]
struct Envelope {
    line: Vec<Site>,
    cursor: usize,
}
impl Envelope {
    fn clear(&mut self) {
        self.line.clear();
        self.cursor = 0;
    }
    fn add(&mut self, x: f32, cost: f32, id: usize) {
        let cost = cost + x * x;
        let mut begin = f32::NEG_INFINITY;
        while let Some(a) = self.line.last() {
            if a.x == x {
                if a.cost <= cost {
                    return;
                }
            } else {
                let intersection = (cost - a.cost) / ((x - a.x) * 2.);
                if intersection > a.begin {
                    begin = intersection;
                    break;
                }
            }
            self.line.pop();
        }
        self.line.push(Site { x, cost, begin, id });
    }
    fn nearest(&mut self, x: f32) -> &Site {
        while self.cursor + 1 < self.line.len() && self.line[self.cursor + 1].begin <= x {
            self.cursor += 1;
        }
        &self.line[self.cursor]
    }
}

pub(super) fn banks(l: &mut Land) {
    if !l.cells.iter().any(|c| c.bank <= 0.) {
        return;
    }
    let mut cost = vec![0.; N * N];
    let mut distance = vec![1e9f32; N * N];
    let mut e = Envelope::default();
    for flip in [false, true] {
        let addr = |x, y| if flip { x * N + y } else { y * N + x };
        for y in 0..N {
            e.clear();
            for x in 1..N {
                let a = l.cells[addr(x - 1, y)].bank;
                let b = l.cells[addr(x, y)].bank;
                if (a <= 0.) != (b <= 0.) {
                    e.add((x - 1) as f32 + a / (a - b), 0., 0);
                }
            }
            for x in 0..N {
                cost[x * N + y] = if e.line.is_empty() {
                    1e9
                } else {
                    sq(x as f32 - e.nearest(x as f32).x)
                };
            }
        }
        for x in 0..N {
            e.clear();
            for y in 0..N {
                if cost[x * N + y] < 1e9 {
                    e.add(y as f32, cost[x * N + y], y);
                }
            }
            if e.line.is_empty() {
                continue;
            }
            for y in 0..N {
                let p = e.nearest(y as f32);
                let d = &mut distance[addr(x, y)];
                *d = d.min(cost[x * N + p.id] + sq(y as f32 - p.x));
            }
        }
    }
    for (c, d) in l.cells.iter_mut().zip(distance) {
        c.bank = if c.bank <= 0. { -d.sqrt() } else { d.sqrt() };
    }
}
pub(super) fn survey(l: &mut Land, r: &mut Random) {
    let mut route = std::mem::take(&mut l.route);
    let p = &mut route.path;
    let n = p.len();
    let mut order: Vec<_> = (0..n).collect();
    order.sort_by(|a, b| p[*a].x.partial_cmp(&p[*b].x).unwrap());
    output::rows(&mut l.cells, N, |row, cells| {
        let z = 511. - row as f32;
        let mut e = Envelope::default();
        for &i in &order {
            e.add(p[i].x, sq(z - p[i].z), i);
        }
        for (j, c) in cells.iter_mut().enumerate() {
            let x = j as f32 - 512.;
            c.step = e.nearest(x).id;
            let a = p[c.step];
            c.trail = len(x - a.x, z - a.z);
            c.opening = 2000.;
        }
    });
    let bank = |q: Point| l.cell(grid(q.x), grid(q.z)).bank;
    let mut i = 0;
    while i < n {
        if bank(p[i]) > 0. {
            i += 1;
            continue;
        }
        let first = i;
        while i < n && bank(p[i]) <= 0. {
            i += 1;
        }
        route.fords.push(Ford {
            at: (i + first - 1) / 2,
            half: (i - first) as f32 * 0.5,
        });
    }
    if l.form == 1 {
        for q in p.iter_mut() {
            q.y = q.y.min(1.4 + 0.55 * (bank(*q) - 5.).max(0.));
        }
    }
    let count = (n / 94).clamp(7, 10);
    let mut stations = Vec::new();
    for j in 0..count {
        let centre = j * (n - 1) / (count - 1 + usize::from(route.closed));
        let radius = r.range(8, 11) as f32;
        for delta in 0..=80i32 {
            let i = (centre as i32
                + if delta % 2 == 1 {
                    (delta + 1) / 2
                } else {
                    -delta / 2
                }) as usize;
            let Some(q) = p.get_mut(i) else {
                continue;
            };
            let room = bank(*q) - radius;
            if room < if l.form == 7 { 10. } else { 17. } {
                continue;
            }
            if route.clearings.iter().any(|a| q.distance(a.centre) < 48.) {
                continue;
            }
            if l.sea || matches!(l.form, 1 | 6) {
                q.y = q.y.min(
                    (room - 4.)
                        * if l.sea {
                            1.37
                        } else if l.form == 1 {
                            0.55
                        } else {
                            0.77
                        },
                );
            }
            route.clearings.push(Clearing { centre: *q, radius });
            stations.push(i);
            break;
        }
    }
    for q in p.iter_mut() {
        if q.y < 0. {
            q.y = l.height(q.x, q.z);
        }
    }
    // Propagate the slope limit both ways around a loop. Treat an entire
    // clearing as one station so its edges stay level.
    let wrap = |i: i32| {
        if route.closed {
            i.rem_euclid(n as i32) as usize
        } else {
            i.clamp(0, n as i32 - 1) as usize
        }
    };
    let mut limit = vec![0.173; n];
    for (&i, c) in stations.iter().zip(&route.clearings) {
        let width = c.radius as i32 + 4;
        for j in -width..=width {
            let index = wrap(i as i32 + j);
            p[index].y = p[i].y;
            if j < width {
                limit[index] = 0.;
            }
        }
    }
    for j in 0..2 * n {
        let i = j % n;
        let next = wrap(i as i32 + 1);
        p[next].y = p[next].y.min(p[i].y + limit[i]);
    }
    for j in (0..2 * n).rev() {
        let i = j % n;
        p[i].y = p[i].y.min(p[wrap(i as i32 + 1)].y + limit[i]);
    }
    for (&i, c) in stations.iter().zip(&mut route.clearings) {
        c.centre = p[i];
    }
    output::rows(&mut l.cells, N, |row, cells| {
        let z = 511. - row as f32;
        for (i, c) in cells.iter_mut().enumerate() {
            let x = i as f32 - 512.;
            for a in &route.clearings {
                c.opening = c
                    .opening
                    .min(len(x - a.centre.x, z - a.centre.z) - a.radius);
            }
        }
    });
    l.route = route;
}
