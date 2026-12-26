//! Assemble the arena or a free-roaming copy with the same cover, ground
//! and starting points. Derived from Overgrowth Online's field_level.cpp.
// SPDX-License-Identifier: Apache-2.0
use super::super::{
    forest::{Detail, Forest},
    output::{Generated, Level, Sky, IDENTITY, TURNER, WALL, WHITE},
};
use super::{layers::LAYERS, *};

fn turn(angle: f64) -> [f64; 4] {
    [0., sin(angle * 0.5), 0., cos(angle * 0.5)]
}
fn tree(
    level: &mut Level,
    forest: &Forest,
    id: usize,
    position: [f64; 3],
    angle: f64,
    size: f64,
    tint: f64,
    whole: bool,
) {
    let [x, y, z] = position;
    let (a, b) = (cos(angle), sin(angle));
    forest.parts(
        id,
        if whole { Detail::Whole } else { Detail::Normal },
        |file, [u, v, w], shade, _| {
            let pos = [
                x + size * (a * u + b * w),
                y + size * v,
                z + size * (a * w - b * u),
            ];
            level.fixed_env(file, pos, [size; 3], turn(angle), shade.map(|c| c * tint));
        },
    );
}

#[derive(Default)]
struct Stems {
    cells: Vec<Vec<(Point, f64)>>,
}
impl Stems {
    fn reserve(&mut self, p: Point, radius: f64, keep: f64) -> bool {
        let x = (p.x + 128.) as usize / 4;
        let z = (p.z + 128.) as usize / 4;
        for j in z.saturating_sub(2)..=(z + 2).min(63) {
            for i in x.saturating_sub(2)..=(x + 2).min(63) {
                for &(q, d) in &self.cells[j * 64 + i] {
                    let min = (d + radius) * 0.5;
                    let dx = q.x - p.x;
                    let dz = q.z - p.z;
                    if dx * dx + dz * dz < min * min {
                        return false;
                    }
                }
            }
        }
        self.cells[z * 64 + x].push((p, keep));
        true
    }
}

impl Field {
    fn extent(&self) -> f64 {
        self.corners
            .iter()
            .map(|p| p.x.abs().max(p.z.abs()))
            .fold(0., f64::max)
    }

    pub(super) fn objective_sites(&self) -> Vec<[f32; 3]> {
        // Stay inside the actual fence, including its concave sections.
        let mut sites = Vec::new();
        let span = self.extent().ceil() as i32;
        for i in (-span..=span).step_by(2) {
            for j in (-span..=span).step_by(2) {
                let (x, z) = (f64::from(i), f64::from(j));
                if self.inside(x, z) >= 4.0 && self.solids_away(x, z) >= 2.8 {
                    sites.push([x as f32, self.ground(x, z) as f32, z as f32]);
                }
            }
        }
        sites.sort_by_key(|&[x, _, z]| (x * x + z * z) as i32);
        sites
    }

    fn woodland(&self, level: &mut Level, forest: &Forest, mut r: Random) {
        let mut grid = Stems {
            cells: vec![Vec::new(); 64 * 64],
        };
        let mix = [
            [46, 5, 5, 20, 8, 3, 13],
            [72, 9, 6, 6, 2, 1, 4],
            [16, 2, 2, 38, 14, 8, 20],
        ][self.forest as usize];
        for _ in 0..9000 {
            let x = r.uniform(-122., 122.);
            let z = r.uniform(-122., 122.);
            let d = self.inside(x, z);
            if !(-66.0..=-2.6).contains(&d) || self.path(x, z) < 1.6 {
                continue;
            }
            let mut roll = r.range(0, 99);
            let mut id = 0;
            while id < 6 && roll >= mix[id] {
                roll -= mix[id];
                id += 1;
            }
            if id == 1 && d > -7. {
                id = 0;
            }
            let size = r.uniform(0.78, 1.18)
                * if id == 1 { 0.62 } else { 1. }
                * (0.68 + 0.32 * smooth(-3., -20., d));
            let room = if id == 1 {
                8.
            } else {
                3.7 + 1.2 * smooth(-8., -30., d)
            };
            if !grid.reserve(Point::new(x, z), room, room) {
                continue;
            }
            let mut low = self.ground(x, z);
            for i in 0..4 {
                let angle = f64::from(i) * PI / 2.;
                low = low.min(self.ground(x + 0.7 * cos(angle), z + 0.7 * sin(angle)));
            }
            let shade = r.uniform(0.84, 1.06);
            tree(
                level,
                forest,
                id,
                [x, low - 0.18, z],
                r.turn(),
                size,
                shade,
                d > -42.,
            );
        }
        // Keep a thick understory around the fence, then thin it quickly.
        let plants = [
            (pieces::BUSH.file, 4.59, 0.5, 0.95, [0.78, 0.91, 0.71]),
            (pieces::LOW_BUSH.file, 3.78, 0.45, 0.85, [0.78, 0.91, 0.71]),
            (pieces::YOUNG_FIR.file, 3.77, 0.6, 1.15, WHITE),
            (
                "Data/Objects/Plants/Trees/temperate/tall_fern_green.xml",
                1.54,
                0.6,
                1.,
                [0.85, 0.95, 0.8],
            ),
            (pieces::ROOTS.file, 1.52, 0.6, 0.9, WHITE),
            (pieces::STONE.file, 1., 0.7, 1.3, [0.85, 0.88, 0.82]),
        ];
        let mut planted = 0;
        for _ in 0..7000 {
            if planted >= 620 {
                break;
            }
            let x = r.uniform(-100., 100.);
            let z = r.uniform(-100., 100.);
            let d = self.inside(x, z);
            if !(-36.0..=-0.9).contains(&d)
                || (d < -7. && !r.chance(22))
                || self.path(x, z) < 1.8
                || !grid.reserve(Point::new(x, z), 1.2, 0.9)
            {
                continue;
            }
            let k = match r.range(0, 99) {
                0..=35 => 0,
                36..=55 => 1,
                56..=73 => 2,
                74..=91 => 3,
                92..=95 => 4,
                _ => 5,
            };
            let (file, h, lo, hi, colour) = plants[k];
            let size = r.uniform(lo, hi);
            let shade = r.uniform(0.82, 1.04);
            let y = self.ground(x, z) + h * size * 0.5 - if k >= 4 { 0.35 } else { 0.1 };
            level.fixed_env(
                file,
                [x, y, z],
                [size; 3],
                turn(r.turn()),
                colour.map(|c| c * shade),
            );
            planted += 1;
        }
    }

    fn write(
        &self,
        seed: Settings,
        attempt: u32,
        stem: &str,
        arena: bool,
        forest: &Forest,
    ) -> Generated {
        let (up, fog) = [(1.25, 0.86), (2.1, 0.8), (1.05, 0.9), (1.4, 1.15)][self.mood];
        let angle = f64::from(seed.random(random::COLOUR + 1, attempt).range(0, 628)) / 100.;
        let d = len(1., up);
        let sky = Sky {
            dome: "BlueClouds.tga",
            angle: 322.925,
            sun: [cos(angle) / d, up / d, sin(angle) / d],
            fog,
        };
        let title = format!("Abandoned field — {}", CENTRES[self.centre]);
        let mut level = Level::new(stem, &title, true, arena, sky, &LAYERS);
        self.surface(&mut level);
        let far = self.extent();
        level.object(
            "CameraObject",
            "",
            [0., self.ground(0., 0.) + 22., -far * 0.8],
            WHITE,
            [0., 1., 0., 0.],
            WHITE,
            "",
        );
        level.object(
            "NavmeshRegionObject",
            "",
            [0., 6., 0.],
            [2. * far + 4., 40., 2. * far + 4.],
            IDENTITY,
            WHITE,
            "",
        );
        for (i, p) in self.starts.iter().chain(&self.duel).enumerate() {
            let yaw = (atan2(-p.x, -p.z) * 180. / PI).round().rem_euclid(360.) * PI / 180.;
            let pos = [p.x, self.ground(p.x, p.z) + 1., p.z].map(|v| (v * 100.).round() / 100.);
            let params = format!(
                r#"<parameter name="Name" type="string" val="arena_spawn" /><parameter name="LocName" type="string" val="gen_{i:02}" />"#
            );
            level.object(
                "PlaceholderObject",
                "Data/Objects/IGF_Characters/IGF_Guard.xml",
                pos,
                WHITE,
                turn(yaw),
                WHITE,
                &params,
            );
            if i == 0 && !arena {
                level.object("ActorObject", TURNER, pos, WHITE, turn(yaw), WHITE, "");
            }
        }
        if arena {
            // The original offline Arena script requires a battle list, even
            // when all spawn markers are present. The online script reads the
            // same templates and scales them to its roster.
            let params = battles(self.starts.len());
            level.object(
                "PlaceholderObject",
                "",
                [0., self.ground(0., 0.) + 8., 0.],
                WHITE,
                IDENTITY,
                WHITE,
                &params,
            );
        }
        for p in &self.props {
            if let Some(file) = p.file {
                level.fixed_env(file, [p.x, p.y, p.z], [p.scale; 3], p.q, p.tint);
            } else {
                tree(
                    &mut level,
                    forest,
                    1,
                    [p.x, p.y, p.z],
                    0.,
                    p.scale,
                    1.,
                    true,
                );
            }
        }
        for i in 0..self.corners.len() {
            let a = self.corners[i];
            let b = self.corners[(i + 1) % self.corners.len()];
            let (dx, dz) = (b.x - a.x, b.z - a.z);
            let (mx, mz) = ((a.x + b.x) * 0.5, (a.z + b.z) * 0.5);
            let run = len(dx, dz);
            let (nx, nz) = (dz / run, -dx / run);
            let outside = if self.inside(mx + nx * 0.5, mz + nz * 0.5) > 0. {
                -1.5
            } else {
                1.5
            };
            level.fixed_env(
                WALL,
                [mx + nx * outside, 18., mz + nz * outside],
                [0.5, 40., run * 0.5 + 2.5],
                turn(atan2(dx, dz)),
                WHITE,
            );
        }
        self.woodland(&mut level, forest, seed.random(random::COLOUR, attempt));
        let mut map = level.finish();
        if !arena {
            map.sites = self.objective_sites();
        }
        map
    }
}

pub(in super::super) fn generate(
    s: Settings,
    stem: &str,
    arena: bool,
    forest: &Forest,
) -> Result<Generated, String> {
    let (field, attempt) =
        Field::checked(s).ok_or("Could not connect all arena starts to the yard")?;
    Ok(field.write(s, attempt, stem, arena, forest))
}

/// Opposite sides of the ring, or the generator's two level duel starts.
/// Use the normal battle schema so no game script needs to special-case
/// generated enemies, gear, scoring or spectators.
fn battles(ring: usize) -> String {
    let mut battles = Vec::new();
    let mut next = 0;
    let mut id = || {
        next += 1;
        next
    };
    let pair = vec![vec![ring], vec![ring + 1]];
    let teams = vec![vec![0, 1], vec![ring / 2, ring / 2 + 1]];
    let corners = (0..4).map(|i| vec![i * ring / 4]).collect();
    for (name, formation, weapon) in [
        ("Under the trees", &pair, ""),
        ("Drawing steel", &pair, "sword"),
        ("Hold your ground", &teams, ""),
        ("Field of knives", &teams, "knife"),
        ("Four corners", &corners, ""),
    ] {
        let mut sides = Vec::new();
        for group in formation {
            let actors:Vec<_>=group.iter().map(|loc|format!(
                r#"{{"id":{},"player":"maybe","location":"gen_{loc:02}","weapon":"{weapon}"}}"#,id()
            )).collect();
            sides.push(format!(
                r#"{{"id":{},"members":[{}]}}"#,
                id(),
                actors.join(",")
            ));
        }
        battles.push(format!(
            r#"{{"id":{},"name":"{name}","attributes":{{"intro":"{name}","gamemode":"normal"}},"teams":[{}],"items":[]}}"#,id(),sides.join(",")
        ));
    }
    let json = format!(
        r#"{{"data":{{"idCounter":{},"battles":[{}]}}}}"#,
        id(),
        battles.join(",")
    );
    format!(
        r#"<parameter name="Name" type="string" val="arena_battle" /><parameter name="Battles" type="json" val="{}" />"#,
        json.replace('"', "&quot;")
    )
}
