//! Nine landscape forms. Draw a survey first, then sample the relief
//! independently in each row. Only the survey and initial parameters draw RNG.
//! Derived from land_forms.cpp, Overgrowth Online 0.52.
// SPDX-License-Identifier: Apache-2.0
use super::*;

struct Frame {
    c: f32,
    s: f32,
}
impl Frame {
    fn point(&self, p: Point) -> Point {
        Point::new(
            self.c * p.x - self.s * p.z,
            p.y,
            self.s * p.x + self.c * p.z,
        )
    }
    fn walk(&self, route: &mut Route, closed: bool, curve: impl Fn(f32) -> Point) {
        route.closed = closed;
        let path = &mut route.path;
        let mut a = curve(0.);
        path.push(self.point(a));
        let mut d = 0.;
        for j in 1..=4096 {
            let p = curve(j as f32 / 4096.);
            let h = p.distance(a);
            while d + h >= 1. {
                let t = (1. - d) / h;
                path.push(self.point(Point::new(
                    mix(a.x, p.x, t),
                    mix(a.y, p.y, t),
                    mix(a.z, p.z, t),
                )));
                d -= 1.;
            }
            d += h;
            a = p;
        }
        if closed && d < 0.7 {
            path.pop();
            if d > 0.5 {
                let q = path[0];
                let p = path.last_mut().unwrap();
                p.x = mix(p.x, q.x, 0.2);
                p.z = mix(p.z, q.z, 0.2);
            }
        }
    }
    fn field(&self, l: &mut Land, sample: impl Fn(&mut Cell, f32, f32, f32, f32, f32) + Sync) {
        let k = l.key;
        output::rows(&mut l.cells, N, |row, cells| {
            let z = 511. - row as f32;
            for (i, p) in cells.iter_mut().enumerate() {
                let x = i as f32 - 512.;
                let u = x * self.c + z * self.s;
                let v = z * self.c - x * self.s;
                sample(
                    p,
                    u,
                    v,
                    noise(u, v, 144., k.wrapping_add(11)),
                    noise(u, v, 64., k.wrapping_add(12)),
                    noise(u, v, 26., k.wrapping_add(16)),
                );
            }
        });
    }
}
fn hump(a: f32) -> f32 {
    (1. - sq(a)).max(0.)
}
pub(super) fn shape(l: &mut Land, r: &mut Random) {
    let turn = r.roll(0., TAU);
    let frame = Frame {
        c: cos(turn),
        s: sin(turn),
    };
    let phase = r.roll(0., TAU);
    let (a, b, c, d) = (r.unit(), r.unit(), r.unit(), r.unit());
    l.dip = r.roll(0.021, 0.065) * if r.chance(50) { 1. } else { -1. };
    let k = l.key;
    let stray = |at, size, salt| noise(at, 31., size, k.wrapping_add(salt));
    match l.form {
        // valley
        0 => {
            l.open = 0.38 + 0.35 * d;
            let basin = 102. + 157. * a;
            let swing = 36. + 44. * b;
            let reach = 55. + 33. * c;
            let grade = 0.007 + 0.011 * d;
            let centre = |v: f32| {
                smooth(8., 118., f32::abs(v))
                    * swing
                    * (sin(v / reach + phase) + 0.17 * sin(v / 32. + phase))
            };
            frame.walk(&mut l.route, false, |t| {
                let u = 646. * t - 323.;
                let m = smooth(26., 144., f32::abs(u));
                Point::new(
                    u,
                    1.32 + f32::max(0., f32::abs(u) - 31.) * (0.106 + 0.035 * d),
                    m * (52. * sin(u / 83. + phase) + 19. * sin(u / 39.)),
                )
            });
            frame.field(l, |p, u, v, w, f, g| {
                let x = centre(v);
                let off = u - x;
                let t = f32::abs(v);
                let width = 5. + 4. * d + smooth(16., 70., t) * (2.5 * f + 1.1 * g);
                p.bank = len(off, f32::max(0., t - 360.)) - width;
                p.water = v * grade;
                p.low = p.water;
                let bend = 0.5 * (centre(v - 42.) + centre(v + 42.)) - x;
                p.bar = f32::clamp((if off > 0. { bend } else { -bend }) / 13., -1., 1.);
                let inland = mix(
                    f32::abs(off),
                    f32::abs(u - 0.22 * x),
                    smooth(34., 210., f32::abs(off)),
                );
                let hollow = smooth(
                    0.62,
                    0.,
                    f32::abs(noise(u, v + 42. * w, 108., k.wrapping_add(14)) + 0.21 * f),
                );
                let rise = smooth(12. + 38. * a, basin + 65., inland + 40. * w + 9. * f);
                let heel = smooth(8., 65., p.bank);
                let hill = rise * (104. - 30. * a + 34. * w + 13. * f - 31. * hollow);
                let cliff = smooth(16., 36., p.bank + 5. * f)
                    * smooth(111., 53., p.bank)
                    * smooth(-0.08, -0.9, p.bar);
                let prow = f32::max(
                    0.,
                    147. - 46. * a
                        - 0.51 * len(u - 245., v + 174.)
                        - f32::min(32., f32::abs(v + 174. + 0.46 * (u - 245.) + 17. * f))
                        - 15. * hollow,
                );
                p.y = p.low
                    + 1.32
                    + f32::max(
                        prow,
                        hill + heel * (7. + 4. * w + 3. * f + 1.4 * g) + (31. - 9. * a) * cliff,
                    );
            });
        }
        // lake
        1 => {
            l.open = 0.33 + 0.32 * a;
            let rx = 76. + 25. * a;
            let rz = rx * (1.42 + 0.38 * b);
            let prom = 0.3 + 0.17 * c;
            let cape = PI + r.roll(-0.22, 0.22);
            let mut bays = [(0., 0.); 3];
            for (i, t) in [1.05, 2.2, 4.3].into_iter().enumerate() {
                bays[i] = (
                    t + r.roll(-0.2, 0.2),
                    if i == 1 && d < 0.4 {
                        0.
                    } else {
                        r.roll(0.2, 0.4)
                    },
                );
            }
            let radius = |t: f32| {
                let mut q = 1. + 0.08 * sin(3. * t + phase) + 0.05 * cos(5. * t - 2. * phase)
                    - prom * sq(hump((t - cape) / 0.34));
                for &(bay, depth) in &bays {
                    q += depth * sq(hump((t - bay) / 0.36));
                }
                q
            };
            frame.walk(&mut l.route, false, |t| {
                let q = 0.69 + (2. * PI - 1.38) * t;
                let mut shore = 0.;
                for i in -8..=8 {
                    shore += pow(radius(q + i as f32 * 0.035), 12.) / 17.;
                }
                shore = pow(shore, 1. / 12.);
                let away = 56. + 34. * stray(900. * t, 105., 71) + 5. * stray(900. * t, 40., 72);
                Point::new(
                    (rx * shore + away) * cos(q),
                    3.4 + 4. * sq(1. - t) + 1.2 * sin(3. * q + phase),
                    (rz * shore + away) * sin(q),
                )
            });
            frame.field(l, |p, u, v, w, f, g| {
                let mut t = atan2(v / rz, u / rx);
                if t < 0. {
                    t += 2. * PI;
                }
                p.water = 0.;
                p.bank = (len(u / rx, v / rz) - radius(t)) * rx * 1.15 + 8. * f + 4. * g;
                let mut rock = 19. + 9. * d - len(u + rx * 0.24 + 4. * g, (v - rz * 0.33) * 1.27);
                if c > 0.34 {
                    rock = f32::max(
                        rock,
                        13. + 9. * b - len((u - rx * 0.32) * 1.37, v + rz * 0.31 + 3. * g),
                    );
                }
                p.bank = f32::max(p.bank, rock);
                p.bar = f32::clamp(-cos(3. * t + phase) + 0.6 * f, -1., 1.);
                let back = smooth(rx + 18., rx + 176., u + 31. * w + 19. * f)
                    * smooth(368., 81., f32::abs(v + 72. * c));
                let hills = 2.2 * smooth(3., 40., p.bank)
                    + (14. + 10. * w + 6. * f + 2. * g) * smooth(48., 170., p.bank);
                p.y = 2.
                    + hills
                    + back
                        * (65. + 25. * d + 19. * w + 11. * f - 8. * smooth(0.47, 0., f32::abs(f)))
                    + f32::max(0., rock * 0.41);
            });
        }
        // woods
        2 => {
            l.open = 0.17 + 0.26 * a;
            let height = 24. + 17. * b;
            let scale = 66. + 52. * c;
            frame.walk(&mut l.route, true, |t| {
                let q = 2. * PI * t;
                let x = cos(q);
                let z = sin(q);
                let off = 1.
                    + 0.42 * noise(170. * x, 170. * z, 112., k.wrapping_add(73))
                    + 0.09 * noise(170. * x, 170. * z, 52., k.wrapping_add(74));
                Point::new((168. + 22. * a) * off * x, -1., (112. + 46. * d) * off * z)
            });
            frame.field(l, |p, u, v, w, f, g| {
                let roll = noise(u + 28. * w, v * 0.83 + 22. * f, scale, k.wrapping_add(33));
                let hill = 0.55 + 0.27 * roll + 0.19 * w + 0.097 * f;
                p.y = 2. + height * hill + 1.1 * g + 3.3 * sin((v + 31. * w) / 56.);
            });
        }
        // mountain
        3 => {
            l.open = 0.43 + 0.23 * d;
            let x0 = -54. - 26. * c;
            let z0 = 25. + 29. * a;
            let height = 113. + 42. * a;
            let span = 207. + 50. * b;
            let spin = 3.55 + 0.74 * d;
            frame.walk(&mut l.route, false, |t| {
                let radius = 262. - 157. * t
                    + 40. * stray(700. * t, 125., 75) * smooth(0., 0.12, t) * smooth(1., 0.85, t)
                    + 4. * stray(700. * t, 46., 76);
                let angle = -1.14
                    + spin
                        * (t + 0.028
                            * stray(700. * t, 160., 77)
                            * smooth(0., 0.1, t)
                            * smooth(1., 0.9, t));
                Point::new(
                    x0 + radius * cos(angle),
                    9. + (58. + 19. * b) * t,
                    z0 + radius * 0.81 * sin(angle),
                )
            });
            frame.field(l, |p, u, v, w, f, g| {
                let x = u - x0;
                let z = (v - z0) * 1.11;
                let r = len(x, z);
                let q = atan2(z, x);
                let fan =
                    sin((5. + (3. * c).trunc()) * q + phase + w) + 0.5 * sin(11. * q + 3. * f);
                let ribs = (22. * fan + 29. * w + 16. * f + 5. * g) * smooth(0., 105., r);
                let mass = height * pow(sat(1. - (r + ribs) / span), 1.16);
                let crag = 16.
                    * smooth(145., 115., r + 19. * f)
                    * smooth(39., 89., r)
                    * smooth(-0.75, 0.3, fan);
                let saddle = height * 0.64 - 0.49 * len(x + 115., z - 72.) - 11. * f32::abs(f);
                let toe = height * 0.43 - 0.36 * len(x - 149., z + 29. + 42. * w);
                let s = -0.57 * x - 0.82 * z;
                let across = 0.82 * x - 0.57 * z + 27. * sin(s / 61. + phase) + 9. * f;
                let spine = height * (0.87 + 0.05 * g) - 0.37 * s - 26. * sq(hump((s - 92.) / 48.))
                    + 15. * sq(hump((s - 158.) / 52.))
                    - (0.92 + 0.3 * a) * f32::abs(across);
                let spine = if s > 0. { spine } else { 0. };
                let plain = 9. + 6. * w + 4. * f + 1.6 * g;
                p.y = (mass + crag).max(saddle).max(toe).max(plain).max(spine);
            });
        }
        // canyons
        4 => {
            l.open = 0.61 + 0.23 * a;
            let height = 37. + 12. * c;
            let bend = |u: f32| (34. + 19. * d) * sin(u / 78. + phase) + 16. * sin(u / 39. - phase);
            let floor = |u: f32| 8. + 0.009 * u;
            frame.walk(&mut l.route, false, |t| {
                let u = 620. * t - 310.;
                let offset = 79. * (smooth(-95., -267., u) - smooth(85., 263., u));
                Point::new(
                    u,
                    floor(u) + height * smooth(79., 284., f32::abs(u)),
                    bend(u) + offset,
                )
            });
            frame.field(l, |p, u, v, w, f, g| {
                let y = v - bend(u);
                let width = 9. + 8. * b + 5. * f;
                let dist = f32::abs(y) - width;
                let mut fork = 10000.;
                for sign in [-1., 1.] {
                    let t = y * sign;
                    let arm = u + sign * (102. + 43. * a) - t * 0.5 + 33. * w + 13. * f;
                    fork = f32::min(fork, len(arm, f32::max(0., -t)) - 11. - 5. * b);
                    let branch = arm + 0.94 * (t - 147.) + 24. * f;
                    fork = f32::min(fork, len(branch, f32::max(0., 115. - t)) - 8.);
                }
                let bank = f32::min(dist, fork);
                let extent = smooth(415., 284., f32::abs(u));
                let top = height + 6. * w + 4. * f + 2. * g;
                let rise = height * 0.48 * smooth(0., 18., bank)
                    + height * 0.52 * smooth(24., 45., bank + 6. * f);
                let channel = rise + smooth(35., 61., bank) * (top - height);
                let mesa = len((u - 151.) * 0.81, v - 158. + 13. * w);
                let stack = len((u - 58. + 9. * f) * 0.82, v - 179. + 12. * g);
                let table = 18. * smooth(74., 55., mesa + 4. * f) + 11. * smooth(48., 35., mesa);
                let mut flats = f32::max(channel, top * (1. - extent));
                let spur = smooth(64., 40., stack + 12. * w + 6. * f);
                flats = mix(flats, 1. + height * smooth(25., 6., stack + 2. * g), spur);
                p.y = floor(u) + flats + table + 0.72 * g;
            });
        }
        // ridge
        5 => {
            l.open = 0.49 + 0.31 * c;
            let height = 62. + 34. * b;
            let back = 201. + 108. * d;
            let axis = |u: f32| (26. + 27. * c) * sin(u / 124. + phase) + 11. * sin(u / 51.);
            frame.walk(&mut l.route, false, |t| {
                let v = 585. * t - 286.;
                let u = 97. * sin(v / 124.) + 26. * sin(v / 61. + phase);
                Point::new(
                    u,
                    8. + 26. * smooth(-248., 0., v) * smooth(302., 47., v),
                    v + axis(u),
                )
            });
            frame.field(l, |p, u, v, w, f, g| {
                let y = v - axis(u) + 16. * f + 5. * g;
                let breach = smooth(16., 106., f32::abs(u + 20. * w));
                let lift = mix(25., height + 13. * w + 8. * f, breach);
                let face = 0.44 * smooth(-69., -38., y) + 0.56 * smooth(-29., -3., y);
                let dip = smooth(back, 0., y + 21. * w);
                let spur = 15. * sq(hump((y + 86. + 22. * w) / 71.)) * smooth(-0.01, 0.85, f);
                p.y = 9. + 5. * w + 3. * f + 1.3 * g + lift * face * dip + breach * spur;
            });
        }
        // bowls
        6 => {
            l.open = 0.29 + 0.32 * b;
            let count = 3 + (2.99 * c) as usize;
            let last = (count - 1) as f32;
            let spacing = 536. / last;
            let track = |u| 59. * sin(u / 97. + phase) + 23. * sin(u / 53.);
            #[derive(Clone, Copy)]
            struct Dell {
                x: f32,
                z: f32,
                r: f32,
                base: f32,
            }
            let lake = count / 2;
            let dell: Vec<Dell> = (0..count)
                .map(|i| {
                    let x = -268. + i as f32 * spacing;
                    let off = if i == lake {
                        88.
                    } else {
                        (if i % 2 != 0 { 1. } else { -1. }) * (41. + 28. * cos(phase + i as f32))
                    };
                    Dell {
                        x,
                        z: track(x) + off,
                        r: spacing * 0.22 + 74. + 21. * sin(phase + 3. * i as f32),
                        base: if i == lake {
                            0.
                        } else {
                            12. + 7. * i as f32 + 6. * sin(phase + 2. * i as f32)
                        },
                    }
                })
                .collect();
            frame.walk(&mut l.route, false, |t| {
                let u = 612. * t - 306.;
                let pos = f32::clamp((u + 268.) / spacing, 0., last);
                let i = (count - 2).min(pos as usize);
                let y = mix(
                    dell[i].base,
                    dell[i + 1].base,
                    smooth(0., 1., pos - i as f32),
                );
                Point::new(
                    u,
                    7. + y + 16. * sq(sin(PI * pos)),
                    track(u) - 19. * sq(hump((u - dell[lake].x) / 147.)),
                )
            });
            frame.field(l, |p, u, v, w, f, g| {
                let tarn = dell[lake];
                p.water = 0.;
                p.bank = len((u - tarn.x) * 0.79, v - tarn.z) + 4. * f + 2. * g - (22. + 7. * d);
                let mut floor = 200.;
                let outside = 19. + 13. * w + 7. * f + 2. * g;
                let mut rim = 0.;
                for q in &dell {
                    let dist = len(u - q.x + 16. * f, (v - q.z + 23. * w) * 0.87) / q.r;
                    let rise = smooth(0.21, 1.26, dist);
                    floor = f32::min(floor, q.base + 4. + (50. + 14. * a) * rise);
                    rim = f32::max(rim, smooth(2.13, 1.17, dist));
                }
                p.y = mix(outside, floor + 6. * w + 6. * f + 1.6 * g, rim);
            });
        }
        // fen
        7 => {
            l.open = 0.54 + 0.28 * c;
            let track =
                |u: f32| (34. + 17. * b) * sin(u / 66. + phase) + 19. * sin(u / 33. - phase);
            frame.walk(&mut l.route, false, |t| {
                let u = 610. * t - 305.;
                Point::new(u, 1.34 + 1.3 * smooth(-231., -292., u), track(u))
            });
            frame.field(l, |p, u, v, w, f, g| {
                let y = v - track(u);
                let dy = f32::abs(y);
                let lace = noise(u + 32. * f, v + 36. * w, 86. + 39. * d, k.wrapping_add(84));
                let pools = 24. * (0.19 + 0.18 * b + w + 0.65 * f + 0.19 * g);
                let channel = 84. * f32::abs(lace) - 5. - 2. * c;
                let mut water = f32::max(
                    f32::min(pools, channel),
                    (24. + 3. * f)
                        * f32::sqrt(
                            1. + sq((34. + 17. * b) / 66. * cos(u / 66. + phase)
                                + 19. / 33. * cos(u / 33. - phase)),
                        )
                        - dy,
                );
                for j in [-158., 0., 158.] {
                    let off = u - j - (24. * w + 13. * f) * smooth(13., 94., dy);
                    water = f32::min(
                        water,
                        f32::abs(off) - 3. - 2. * a + f32::max(0., dy - 106. - 36. * f),
                    );
                }
                p.bank = f32::max(water, len(u, v) - 372. - 23. * w - 12. * f);
                p.water = 0.;
                p.bar = f;
                p.y = 1.15
                    + smooth(2., 47., p.bank) * (2.65 + 1.28 * f + 1.02 * w + 0.65 * g)
                    + 0.34 * g;
            });
        }
        // coast
        8 => {
            l.sea = true;
            l.open = 0.51 + 0.23 * d;
            let amp = 42. + 24. * c;
            let reach = 83. + 26. * b;
            let head = |v: f32| -65. + amp * sin(v / reach + phase) + 28. * sin(v / 41. - phase);
            let cliff = |v: f32| smooth(0.74, -0.44, sin(v / reach + phase));
            frame.walk(&mut l.route, false, |t| {
                let v = 572. * t - 286.;
                Point::new(
                    head(v) + 63. + 10. * cos(v / 72.),
                    10. + 26. * cliff(v) + 11. * smooth(-123., -275., v),
                    v,
                )
            });
            let cape = {
                let p = -PI / 2. - phase;
                (p - (p / (2. * PI)).round() * (2. * PI)) * reach
            };
            frame.field(l, |p, u, v, w, f, g| {
                let bank = u - head(v) + 10. * w + 7. * f + 3. * g;
                let mut rock = 17. - len(u - head(cape) + 52., v - cape + 2. * g);
                if a > 0.33 {
                    rock = f32::max(
                        rock,
                        12. - len(u - head(cape) + 72., v - cape - 43. + 3. * g),
                    );
                }
                p.water = 0.;
                p.bank = f32::max(bank, rock);
                p.bar = 1. - 2. * cliff(v);
                let bluff = (26. + 16. * a) * cliff(v) * smooth(4., 30., bank + 4. * f);
                let moor = 18. + 10. * w + 6. * f + 2. * g + 9. * smooth(84., 217., bank);
                p.y = mix(2.6 + bluff, moor, smooth(27., 128., bank));
                p.y = mix(
                    p.y,
                    2. + 12. * smooth(0., 58., bank),
                    smooth(-206., -282., v) * smooth(132., 48., bank),
                );
                if rock > 0. {
                    p.y = 1.6 + 1.38 * rock;
                }
            });
        }
        _ => unreachable!(),
    }
    l.open = (l.open + r.roll(-0.2, 0.2)).clamp(0.1, 0.9);
}
