//! Seeded vegetation and light, independent of the terrain stream.
//! Derived from land_look.cpp in Overgrowth Online 0.52.
// SPDX-License-Identifier: Apache-2.0
use super::*;

const WOODS: [Look; 6] = [
    Look {
        wood: "mixed wood",
        fir: 0.,
        pine: 0.32,
        dead: 0.,
        old: 0.24,
        thick: 0.,
        flowers: 1.,
        ferns: 1.,
        dry: 0.,
        meadow: Point::new(1., 1., 1.),
        leaf: Point::new(1., 1., 1.),
        needle: Point::new(1., 1., 1.),
        hour: "",
        beach: 0.5,
        reeds: 0.3,
        shore_rocks: 1.,
        rims: false,
        sun: Point::new(0., 0., 0.),
        fog: 0.,
    },
    Look {
        wood: "fir wood",
        fir: 0.85,
        pine: 0.12,
        dead: 0.03,
        old: 0.3,
        thick: 0.13,
        flowers: 0.45,
        ferns: 1.5,
        dry: 0.,
        meadow: Point::new(0.92, 0.97, 1.),
        leaf: Point::new(0.95, 1., 0.95),
        needle: Point::new(0.92, 0.97, 0.96),
        hour: "",
        beach: 0.5,
        reeds: 0.3,
        shore_rocks: 1.,
        rims: false,
        sun: Point::new(0., 0., 0.),
        fog: 0.,
    },
    Look {
        wood: "broadleaf wood",
        fir: -0.9,
        pine: 0.3,
        dead: 0.,
        old: 0.3,
        thick: 0.03,
        flowers: 1.5,
        ferns: 1.2,
        dry: 0.,
        meadow: Point::new(1.02, 1.04, 0.95),
        leaf: Point::new(1.06, 1.07, 0.9),
        needle: Point::new(1., 1., 1.),
        hour: "",
        beach: 0.5,
        reeds: 0.3,
        shore_rocks: 1.,
        rims: false,
        sun: Point::new(0., 0., 0.),
        fog: 0.,
    },
    Look {
        wood: "pine heath",
        fir: 0.9,
        pine: 0.86,
        dead: 0.04,
        old: 0.15,
        thick: -0.16,
        flowers: 0.6,
        ferns: 0.5,
        dry: 0.55,
        meadow: Point::new(1.2, 1.02, 0.95),
        leaf: Point::new(1.05, 1., 0.85),
        needle: Point::new(1.04, 1.02, 0.95),
        hour: "",
        beach: 0.5,
        reeds: 0.3,
        shore_rocks: 1.,
        rims: false,
        sun: Point::new(0., 0., 0.),
        fog: 0.,
    },
    Look {
        wood: "autumn wood",
        fir: -0.35,
        pine: 0.35,
        dead: 0.01,
        old: 0.27,
        thick: 0.,
        flowers: 0.35,
        ferns: 0.7,
        dry: 0.5,
        meadow: Point::new(1.25, 1.02, 0.85),
        leaf: Point::new(1.75, 1.02, 0.42),
        needle: Point::new(1., 0.98, 0.9),
        hour: "",
        beach: 0.5,
        reeds: 0.3,
        shore_rocks: 1.,
        rims: false,
        sun: Point::new(0., 0., 0.),
        fog: 0.,
    },
    Look {
        wood: "old wood",
        fir: 0.2,
        pine: 0.3,
        dead: 0.22,
        old: 0.42,
        thick: 0.08,
        flowers: 0.5,
        ferns: 1.6,
        dry: 0.1,
        meadow: Point::new(0.95, 0.98, 1.),
        leaf: Point::new(0.92, 0.97, 0.9),
        needle: Point::new(0.92, 0.95, 0.92),
        hour: "",
        beach: 0.5,
        reeds: 0.3,
        shore_rocks: 1.,
        rims: false,
        sun: Point::new(0., 0., 0.),
        fog: 0.,
    },
];
pub(super) fn dress(l: &mut Land) {
    let mut r = l.stream_rng(random::LOOK);
    let odds = match l.form {
        7 => [20, 18, 4, 24, 16, 26],
        8 | 4 => [20, 8, 18, 34, 16, 14],
        2 => [20, 18, 26, 14, 24, 14],
        _ => [20, 18, 18, 14, 16, 14],
    };
    let mut roll = r.range(0, odds.iter().sum::<i32>() - 1);
    let mut pick = 0;
    while roll >= odds[pick] {
        roll -= odds[pick];
        pick += 1;
    }
    let mut o = WOODS[pick];
    if l.form == 7 {
        o.dead += 0.08;
    }
    o.old *= r.roll(0.7, 1.3);
    o.thick = o.thick
        + r.roll(-0.07, 0.07)
        + match l.form {
            2 => 0.34,
            3 | 6 => 0.12,
            7 | 8 => -0.04,
            _ => 0.,
        };
    o.flowers *= r.roll(0.6, 1.4);
    o.ferns *= r.roll(0.8, 1.2);
    if matches!(l.form, 4 | 8) {
        o.dry += 0.25;
        o.rims = true;
    }
    let tone = r.roll(0.95, 1.05);
    let warm = r.roll(-0.05, 0.05);
    o.meadow = Point::new(
        o.meadow.x * tone * (1. + warm),
        o.meadow.y * tone,
        o.meadow.z * tone * (1. - warm),
    );
    if pick == 4 {
        let red = r.unit();
        o.leaf = Point::new(
            mix(1.65, 1.85, red),
            mix(1.15, 0.78, red),
            mix(0.42, 0.4, red),
        );
    }
    match l.form {
        7 => {
            o.beach = 0.05;
            o.reeds = 1.;
            o.shore_rocks = 0.05;
        }
        8 => {
            o.beach = r.roll(0.6, 1.);
            o.reeds = 0.;
        }
        1 => {
            o.beach = r.roll(0.15, 0.6);
            o.reeds = r.roll(0.4, 0.9);
            o.shore_rocks = r.roll(0.3, 0.8);
        }
        _ => {}
    }
    let (hour, elevation, fog) = match r.range(0, 99) {
        0..=27 => ("morning", 0.85, 0.95),
        28..=51 => ("noon", 1.9, 0.78),
        52..=79 => ("afternoon", 1.1, 0.84),
        _ => ("low sun", 0.58, 1.08),
    };
    let turn = r.roll(0., TAU);
    let up = elevation * r.roll(0.9, 1.1);
    let all = (1. + up * up).sqrt();
    o.hour = hour;
    o.sun = Point::new(cos(turn) / all, up / all, sin(turn) / all);
    o.fog = fog
        + match l.form {
            7 => 0.22,
            5 | 8 => -0.08,
            _ => 0.,
        };
    l.look = o;
}
