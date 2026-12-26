//! Objective layout shared by both engines. The host checks the current
//! collision world and navigation, including edits made after generation.
//! A solid bottom in a river is not enough evidence of playable ground.
// SPDX-License-Identifier: Apache-2.0
use super::{
    math::{cosf, sinf},
    storage,
};
use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, TAU};

pub type Point = [f32; 3];

pub struct Request<'a> {
    pub level: &'a str,
    /// Root archetype named by a saved build's VariantOf metadata.
    pub parent: &'a str,
    pub terrain: &'a str,
    pub catalog: &'a str,
    pub entry: Point,
    pub occupied: &'a [Point],
    pub bases: bool,
    pub count: usize,
}

#[derive(Default)]
struct Layout {
    bases: Vec<Point>,
    zones: Vec<Point>,
    islands: bool,
}

impl Layout {
    fn hints(&self, bases: bool) -> &[Point] {
        if bases {
            &self.bases
        } else {
            &self.zones
        }
    }

    fn read(catalog: &str, level: &str) -> Self {
        let mut layout = Self::default();
        let mut selected = false;
        for line in catalog.lines() {
            let mut fields = line
                .split('#')
                .next()
                .unwrap_or_default()
                .split_whitespace();
            match fields.next() {
                Some("map") => selected = fields.any(|path| path.eq_ignore_ascii_case(level)),
                Some("islands") if selected => layout.islands = true,
                Some(kind @ ("base" | "zone")) if selected => {
                    let mut next = || fields.next()?.parse::<f32>().ok().filter(|n| n.is_finite());
                    if let (Some(x), Some(y), Some(z)) = (next(), next(), next()) {
                        let points = if kind == "base" {
                            &mut layout.bases
                        } else {
                            &mut layout.zones
                        };
                        if points.len() < 32 {
                            points.push([x, y, z]);
                        }
                    }
                }
                _ => {}
            }
        }
        layout
    }
}

fn gap(a: Point, b: Point) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

pub trait World {
    fn hit(&self, from: Point, to: Point) -> Option<Point>;
    /// Gameplay volumes are usually absent from the raycast collision mask.
    fn hazardous(&self, ground: Point) -> bool;
    /// Includes snapping to a walkable polygon and complete paths both ways.
    /// Maps without navigation rely on physical support instead.
    fn reachable(&self, from: Point, to: Point) -> bool;
    fn perimeter(&self, from: Point) -> (Point, Point, Vec<Point>);
}

fn project(world: &impl World, [x, y, z]: Point) -> Option<Point> {
    // Starter maps may have no actors. Their initial avatar can be on the
    // world's safety floor, a long way below the actual heightmap.
    for range in [4., 512.] {
        if let Some(p) = world.hit([x, y + range, z], [x, y - range, z]) {
            if world.reachable(p, p) {
                return Some(p);
            }
        }
    }
    None
}

/// A small navigation island is a bad proxy for an entire map. Try the
/// nearest alternative components before sampling the perimeter. Take the
/// whole match to a single component, never one component per objective.
fn play_area(world: &impl World, entry: Point) -> (Point, Point, Point, Vec<Point>) {
    let seed = project(world, entry);
    let mut origin = seed.unwrap_or(entry);
    let mut area = world.perimeter(origin);
    let size = |extent: Point| extent[0].min(36.) + extent[2].min(36.);
    if (seed.is_none() || !area.2.is_empty()) && size(area.1) < 36. {
        // Don't test a missing spawn against a pathfinder that accepts
        // every pair on maps without navigation. The first patch of solid
        // ground is then the origin of the radial survey.
        let mut examined: Vec<_> = seed.into_iter().collect();
        for radius in [24., 56., 100.] {
            for i in 0..8 {
                let a = i as f32 * FRAC_PI_4;
                let at = [
                    entry[0] + cosf(a) * radius,
                    entry[1],
                    entry[2] + sinf(a) * radius,
                ];
                let Some(q) = project(world, at) else {
                    continue;
                };
                if examined.iter().any(|&p| world.reachable(p, q)) {
                    continue;
                }
                examined.push(q);
                let other = world.perimeter(q);
                if seed.is_none() && examined.len() == 1 || size(other.1) > size(area.1) {
                    area = other;
                    origin = q;
                    if area.2.is_empty() || size(area.1) >= 60. {
                        return (origin, area.0, area.1, area.2);
                    }
                }
            }
        }
    }
    (origin, area.0, area.1, area.2)
}

// Connected nav polygons first, with several bands of projected interior
// points. If there is no mesh, walk out from the entry until the ground
// disappears. A distant hit across a deep hole is not evidence of a route.
fn survey(
    world: &impl World,
    entry: Point,
    fixed: Option<Point>,
    samples: &mut Vec<Point>,
) -> (Point, Point, Point) {
    // Once a site is in play we must stay on its connected component, even
    // when a much larger area is visible beyond an arena wall.
    let (origin, mid, extent, edge) = if let Some(p) = fixed {
        let (mid, extent, edge) = world.perimeter(p);
        (p, mid, extent, edge)
    } else {
        play_area(world, entry)
    };
    samples.push(origin);
    let connected = !edge.is_empty();
    // A kilometre-wide baked heightmap can have its perimeter far beyond
    // the pathfinder's search limit. Use the walkable patch at the start.
    if connected && extent[0].max(extent[2]) <= 135. {
        for p in edge {
            samples.push(p);
            for t in [0.8, 0.60, 0.4, 0.2, 0.1] {
                let x = mid[0] + (p[0] - mid[0]) * t;
                let z = mid[2] + (p[2] - mid[2]) * t;
                if let Some(q) = world.hit(
                    [x, mid[1] + extent[1] + 4., z],
                    [x, mid[1] - extent[1] - 4., z],
                ) {
                    samples.push(q);
                }
            }
        }
        if let Some(p) = world.hit(
            [mid[0], mid[1] + extent[1] + 4., mid[2]],
            [mid[0], mid[1] - extent[1] - 4., mid[2]],
        ) {
            samples.push(p);
        }
        return (origin, mid, extent);
    }
    let mut extent = [0f32; 3];
    for i in 0..32 {
        let angle = i as f32 * TAU / 32.;
        let (dx, dz) = (cosf(angle), sinf(angle));
        let mut y = origin[1];
        for step in 1..=36 {
            let r = step as f32 * 2.5;
            let x = origin[0] + dx * r;
            let z = origin[2] + dz * r;
            let Some(p) = world.hit([x, y + 2., z], [x, y - 2., z]) else {
                // A building or ravine may interrupt a spoke on a mapped
                // level. The route test still has to find a way around it.
                if !connected {
                    break;
                }
                if let Some(q) = project(world, [x, y, z]) {
                    y = q[1];
                    samples.push(q);
                }
                continue;
            };
            y = p[1];
            samples.push(p);
            extent[0] = extent[0].max((x - origin[0]).abs());
            extent[2] = extent[2].max((z - origin[2]).abs());
        }
    }
    (origin, origin, extent)
}

fn ground(world: &impl World, [x, y, z]: Point, islands: bool) -> Option<Point> {
    // On isolated spires start above the tallest outcrop. A local ray alone
    // can hit a hidden shelf inside another piece of scenery.
    let top = if islands { 360. } else { 3.2 };
    let p = world.hit([x, y + top, z], [x, y - 2., z])?;
    let h = p[1];
    if (y - h).abs() > 1.5 || !p.iter().all(|v| v.is_finite()) || world.hazardous(p) {
        return None;
    }
    for i in 0..8 {
        let a = i as f32 * FRAC_PI_4;
        let (u, v) = (cosf(a), sinf(a));
        // Check the body as well as the floor. A single eye-height probe can
        // miss a thin pillar or the underside of a neighbouring platform.
        let ledge = world.hit(
            [x + 2.6 * u, h + 1.65, z + 2.6 * v],
            [x + 2.6 * u, h - 1.4, z + 2.6 * v],
        )?;
        if (ledge[1] - h).abs() > 1.35
            || world.hazardous(ledge)
            || world
                .hit([x, h + 1., z], [x + 1.35 * u, h + 1., z + 1.35 * v])
                .is_some()
            || world
                .hit(
                    [x + 0.6 * u, h + 2.35, z + 0.6 * v],
                    [x + 0.6 * u, h + 0.43, z + 0.6 * v],
                )
                .is_some()
        {
            return None;
        }
    }
    Some(p)
}

/// Keep a blocked variant point in its own part of the map. For instance,
/// a tree added beside a flag should not move that flag past the centreline.
fn near_hint(
    world: &impl World,
    hint: Point,
    anchor: Point,
    occupied: &[Point],
    islands: bool,
) -> Option<Point> {
    for radius in [0., 1.5, 3., 5., 8.] {
        let spokes = if radius == 0. { 1 } else { 12 };
        for step in 0..spokes {
            let a = step as f32 * TAU / spokes as f32;
            let q = [
                hint[0] + radius * cosf(a),
                hint[1],
                hint[2] + radius * sinf(a),
            ];
            // Compact hand-placed layouts can fit opposing 3 m zones with a
            // metre in between. Keep more room when repairing a position.
            let minimum = if radius == 0. { 7. } else { 8. };
            if occupied.iter().any(|&p| gap(p, q) < minimum) {
                continue;
            }
            if let Some(p) =
                ground(world, q, islands).filter(|&p| islands || world.reachable(anchor, p))
            {
                return Some(p);
            }
        }
    }
    None
}

impl Request<'_> {
    pub fn plan(&self, world: &impl World) -> Vec<Point> {
        let generated =
            storage::objective_sites(self.level).or_else(|| storage::objective_sites(self.terrain));
        // A child can override either list. Only use parent coordinates as
        // hints. Walls, water, and even entire platforms may have changed.
        let mut layout = Layout::read(self.catalog, self.level);
        if !self.parent.is_empty() && layout.hints(self.bases).is_empty() {
            layout = Layout::read(self.catalog, self.parent);
        }
        self.place(world, layout, generated.as_deref())
    }

    fn place(&self, world: &impl World, layout: Layout, dry: Option<&[Point]>) -> Vec<Point> {
        let wanted = self.count.min(32);
        if wanted == 0 {
            return Vec::new();
        }
        let mut result = Vec::with_capacity(wanted);
        let mut taken = self.occupied.to_vec();
        let mut anchor = self.entry;
        let mid;
        let mut extent: Point;
        let islands = layout.islands && dry.is_none();
        let mut samples = Vec::new();
        if let Some(bank) = dry {
            // Never supplement the dry bank with unclassified perimeter
            // probes. The latter can include the bottom of a lake or points
            // beyond the walls of an enclosed field.
            // A landscape can stretch hundreds of metres beyond the
            // entry's path-search range. Teams deploy to this local patch
            // together, so their common route anchor belongs here too.
            let Some(center) = bank.iter().find_map(|&p| {
                let q = ground(world, p, false)?;
                world.reachable(q, q).then_some(q)
            }) else {
                return result;
            };
            anchor = center;
            mid = center;
            extent = [0.; 3];
            for &p in bank {
                for i in [0, 2] {
                    extent[i] = extent[i].max((p[i] - mid[i]).abs().min(85.));
                }
            }
            samples.extend_from_slice(bank);
        } else {
            if !islands {
                if let Some(p) = layout.zones.first().and_then(|&p| ground(world, p, false)) {
                    if !world.reachable(self.entry, p) {
                        anchor = p;
                    }
                }
            }
            // Explicit editor markers have already claimed their space.
            // A moved wall can invalidate one stock site without invalidating
            // the other points, or the order in which they are offered.
            for &hint in layout.hints(self.bases) {
                if result.len() == wanted {
                    return result;
                }
                if taken.iter().any(|&p| gap(p, hint) < 4.) {
                    continue;
                }
                if let Some(point) = near_hint(world, hint, anchor, &taken, islands) {
                    result.push(point);
                    taken.push(point);
                }
            }
            if result.len() == wanted {
                return result;
            }
            if islands {
                // The entry polygon only covers one landing on parkour maps.
                // Keep the entire search on the authored band of spires.
                mid = layout.zones.first().copied().unwrap_or(self.entry);
                extent = [80., 0., 80.];
                samples.extend(layout.bases.iter().chain(&layout.zones).copied());
            } else {
                let fixed = result
                    .first()
                    .copied()
                    .or_else(|| self.occupied.iter().find_map(|&p| project(world, p)));
                (anchor, mid, extent) = survey(world, anchor, fixed, &mut samples);
            }
        }
        let mut angle = if extent[0] >= extent[2] {
            0.
        } else {
            FRAC_PI_2
        };
        if self.bases && self.occupied.len() >= 3 {
            angle += if self.occupied.len() == 3 {
                FRAC_PI_2
            } else {
                FRAC_PI_4
            };
        }
        // Order by distance to evenly spaced targets. Penalise large height
        // changes and require physical separation, even across stacked floors.
        let span = extent[0].max(extent[2]);
        let spacing = (span * 0.5).clamp(10., 32.);
        let supplement = self.bases && (!result.is_empty() || (wanted == 1 && !taken.is_empty()));
        let mut tested = vec![None; samples.len()];
        let mut ranked = Vec::with_capacity(samples.len());
        for n in result.len()..wanted {
            let center = !self.bases && n == 0;
            let ring = if self.bases { wanted } else { wanted - 1 };
            let k = if self.bases { n } else { n.saturating_sub(1) };
            let heading = angle + k as f32 * TAU / ring.max(1) as f32;
            let size = if center {
                0.
            } else if self.bases {
                0.86
            } else {
                0.63
            };
            let along = |a| {
                [
                    mid[0] + cosf(a) * extent[0] * size,
                    mid[1],
                    mid[2] + sinf(a) * extent[2] * size,
                ]
            };
            let mut target = along(heading);
            if supplement {
                // Authored bases and late arrivals have no fixed compass
                // order. Aim for the largest gap in the existing layout.
                let clearance = |p| {
                    taken
                        .iter()
                        .map(|&q| gap(p, q))
                        .fold(f32::INFINITY, f32::min)
                };
                let mut best = clearance(target);
                for i in 0..32 {
                    let q = along(i as f32 * TAU / 32.);
                    let free = clearance(q);
                    if free > best {
                        target = q;
                        best = free;
                    }
                }
            }
            let height = result.first().map_or(mid[1], |p| p[1]);
            ranked.clear();
            for (i, &p) in samples.iter().enumerate() {
                if !p.iter().all(|v| v.is_finite()) || tested[i] == Some(None) {
                    continue;
                }
                let clearance = taken
                    .iter()
                    .map(|&q| gap(p, q))
                    .fold(f32::INFINITY, f32::min);
                if clearance < 8. || (islands && (p[1] - mid[1]).abs() > 13.) {
                    continue;
                }
                // A hillside should play across the slope. Reserve the
                // steep penalty for a true valley-to-summit mismatch.
                let excess = ((p[1] - height).abs() - 12.).max(0.);
                let cost = gap(p, target)
                    + excess * (1. + 0.04 * excess)
                    + 5. * (spacing - clearance).max(0.);
                ranked.push((cost, i, clearance));
            }
            ranked.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
            let mut selected = None;
            for &(_, i, clearance) in &ranked {
                let Some(p) = *tested[i].get_or_insert_with(|| {
                    let p = ground(world, samples[i], islands)?;
                    (islands || world.reachable(anchor, p)).then_some(p)
                }) else {
                    continue;
                };
                // Only squeeze into a smaller area when a full layout cannot
                // fit. A close point is never allowed to displace a safe one.
                if clearance >= spacing {
                    selected = Some(p);
                    break;
                }
                if selected.is_none() {
                    selected = Some(p);
                }
            }
            if let Some(p) = selected {
                result.push(p);
                taken.push(p);
            }
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // The whole plain has physical support, including the bottom of the
    // river. Only the survey distinguishes that water from playable terrain.
    struct Plain;
    impl World for Plain {
        fn hazardous(&self, _: Point) -> bool {
            false
        }
        fn hit(&self, [x, y, z]: Point, to: Point) -> Option<Point> {
            (y > 0. && to[1] <= 0.).then_some([x, 0., z])
        }
        fn reachable(&self, _: Point, p: Point) -> bool {
            // Cut off one of the nominal goal locations.
            p[0] < 70.
        }
        fn perimeter(&self, _: Point) -> (Point, Point, Vec<Point>) {
            ([0.; 3], [0.; 3], vec![])
        }
    }

    fn request(bases: bool, count: usize) -> Request<'static> {
        Request {
            level: "foo.xml",
            parent: "",
            terrain: "",
            catalog: "",
            entry: [0.; 3],
            occupied: &[],
            bases,
            count,
        }
    }

    fn separated(points: &[Point], min: f32) -> bool {
        points
            .iter()
            .enumerate()
            .all(|(i, &p)| points[..i].iter().all(|&q| gap(p, q) >= min))
    }

    #[test]
    fn dangerous_gameplay_volumes_exclude_the_whole_approach() {
        struct Flood;
        impl World for Flood {
            fn hit(&self, a: Point, b: Point) -> Option<Point> {
                Plain.hit(a, b)
            }
            fn hazardous(&self, p: Point) -> bool {
                p[0].abs() < 2.0
            }
            fn reachable(&self, a: Point, b: Point) -> bool {
                Plain.reachable(a, b)
            }
            fn perimeter(&self, p: Point) -> (Point, Point, Vec<Point>) {
                Plain.perimeter(p)
            }
        }
        assert_eq!(ground(&Flood, [0.; 3], false), None);
        assert_eq!(ground(&Flood, [4., 0., 0.], false), None);
        let mut req = request(false, 3);
        req.catalog = "map foo.xml\nzone 0 0 0\nzone -42 0 0\nzone 40 0 0";
        let zones = req.plan(&Flood);
        assert_eq!(zones.len(), 3);
        assert!(zones.iter().all(|p| p[0].abs() >= 4.6));
    }

    #[test]
    fn landscape_never_supplements_dry_points_with_riverbed() {
        let req = request(true, 4);
        let dry = [
            [0., 0., -10.],
            [74., 0., -10.],
            [55., 0., -10.],
            [-68., 0., -10.],
            [0., 0., 65.],
            [0., 0., -75.],
        ];
        let sites = req.place(&Plain, Layout::default(), Some(&dry));
        assert_eq!(sites.len(), 4);
        assert!(sites.iter().all(|p| dry.contains(p) && *p != dry[1]));
        assert!(separated(&sites, 60.));
        assert_eq!(sites, req.place(&Plain, Layout::default(), Some(&dry)));
        assert_eq!(
            req.place(&Plain, Layout::default(), Some(&dry[..2])),
            [dry[0]]
        );
        assert!(req.place(&Plain, Layout::default(), Some(&[])).is_empty());
    }

    #[test]
    fn a_moderate_climb_is_better_than_bunching_up_downhill() {
        struct Hill(f32);
        impl World for Hill {
            fn hazardous(&self, _: Point) -> bool {
                false
            }
            fn hit(&self, [x, y, z]: Point, to: Point) -> Option<Point> {
                let h = if x > 45. { self.0 } else { 0. };
                (y > h && to[1] <= h).then_some([x, h, z])
            }
            fn reachable(&self, _: Point, _: Point) -> bool {
                true
            }
            fn perimeter(&self, _: Point) -> (Point, Point, Vec<Point>) {
                unreachable!()
            }
        }
        for (rise, expected) in [(20., 62.), (70., 35.)] {
            let dry = [[0.; 3], [62., rise, 0.], [35., 0., 0.], [-72., 0., 0.]];
            let bases = request(true, 2).place(&Hill(rise), Layout::default(), Some(&dry));
            assert_eq!(bases.len(), 2);
            assert_eq!(bases[0][0], expected);
            assert_eq!(bases[1], dry[3]);
        }
    }

    #[test]
    fn custom_level_uses_opposing_approaches_clear_of_goals() {
        let zones = request(false, 3).plan(&Plain);
        assert_eq!(zones.len(), 3);
        assert!(separated(&zones, 48.));
        let bases = Request {
            occupied: &zones,
            ..request(true, 2)
        }
        .plan(&Plain);
        assert_eq!(bases.len(), 2);
        assert!(gap(bases[0], bases[1]) > 130.);
        assert!(separated(&[bases, zones].concat(), 30.));
    }

    #[test]
    fn editor_entry_over_void_does_not_anchor_an_unmapped_level() {
        struct Cliff;
        impl World for Cliff {
            fn hazardous(&self, _: Point) -> bool {
                false
            }
            fn hit(&self, a: Point, b: Point) -> Option<Point> {
                (a[0] > 10.).then(|| Plain.hit(a, b)).flatten()
            }
            fn reachable(&self, _: Point, _: Point) -> bool {
                true
            }
            fn perimeter(&self, p: Point) -> (Point, Point, Vec<Point>) {
                (p, [0.; 3], vec![])
            }
        }
        let points = request(true, 2).plan(&Cliff);
        assert_eq!(points.len(), 2);
        assert!(separated(&points, 55.));
        assert!(points.iter().all(|p| p[0] > 12.5));
    }

    #[test]
    fn extra_teams_stay_inside_the_authored_arena() {
        struct Arena;
        impl World for Arena {
            fn hazardous(&self, _: Point) -> bool {
                false
            }
            fn hit(&self, from: Point, to: Point) -> Option<Point> {
                Plain.hit(from, to)
            }
            fn reachable(&self, from: Point, to: Point) -> bool {
                (from[0] < 14.) == (to[0] < 14.)
            }
            fn perimeter(&self, from: Point) -> (Point, Point, Vec<Point>) {
                if from[0] < 14. {
                    ([0.; 3], [11., 0., 10.], vec![[-11., 0., 0.], [11., 0., 0.]])
                } else {
                    ([60., 0., 0.], [40., 0., 40.], vec![[100., 0., 0.]])
                }
            }
        }
        let sites = Request {
            catalog: "map foo.xml\nbase -10 0 0",
            ..request(true, 2)
        }
        .plan(&Arena);
        assert_eq!(sites.len(), 2);
        assert!(sites[1][0] < 14. && separated(&sites, 12.));
    }

    #[test]
    fn saved_build_can_replace_zones_while_inheriting_bases() {
        let child = Request {
            parent: "parent.xml",
            catalog: "map parent.xml\nbase -32 0 -16\nbase 32 0 16\nzone 0 0 0\n\
                      map foo.xml\nzone 9 0 -3",
            ..request(true, 2)
        };
        assert_eq!(child.plan(&Plain), [[-32., 0., -16.], [32., 0., 16.]]);
        assert_eq!(
            Request {
                bases: false,
                count: 1,
                ..child
            }
            .plan(&Plain),
            [[9., 0., -3.]]
        );
    }

    #[test]
    fn authored_sites_honour_editor_and_late_join_reservations() {
        let req = Request {
            catalog: "map other.xml\nbase 0 0 0\nmap Foo.xml alias.xml\n\
                      base NaN 0 0\nbase -40 0 1\nbase 42 0 4\nbase 0 0 -42\n\
                      zone 9 0 1\nmap unused.xml\nbase -1 0 7",
            ..request(true, 2)
        };
        let sites = req.plan(&Plain);
        assert_eq!(sites, [[-40., 0., 1.], [42., 0., 4.]]);
        assert_eq!(
            Request {
                occupied: &sites,
                count: 1,
                ..req
            }
            .plan(&Plain),
            [[0., 0., -42.]]
        );
        assert_eq!(
            Request {
                bases: false,
                count: 1,
                level: "alias.xml",
                ..req
            }
            .plan(&Plain),
            [[9., 0., 1.]]
        );
        assert!(request(true, 0).plan(&Plain).is_empty());
    }

    struct Spires;
    impl World for Spires {
        fn hazardous(&self, _: Point) -> bool {
            false
        }
        fn hit(&self, [x, y, z]: Point, to: Point) -> Option<Point> {
            // A high slab covers the shelf at 145 m. A different platform
            // is too narrow, and the low floor is not an acceptable backup.
            let h = if x.abs() < 14. {
                180.
            } else if (x - 30.).abs() < 1. {
                145.
            } else if (x.abs() - 70.).abs() < 12. {
                145.
            } else {
                0.
            };
            (y >= h && to[1] <= h).then_some([x, h, z])
        }
        fn reachable(&self, _: Point, _: Point) -> bool {
            false
        }
        fn perimeter(&self, _: Point) -> (Point, Point, Vec<Point>) {
            panic!("stay on the spires")
        }
    }

    #[test]
    fn islands_reject_buried_shelves_edges_and_ground_below() {
        let req = Request {
            catalog: "map foo.xml\nislands\nbase 0 145 0\nbase 30 145 0\n\
                      base 70 145 0\nbase -70 145 0\nzone 70 145 0",
            entry: [70., 145., 0.],
            ..request(true, 3)
        };
        assert_eq!(req.plan(&Spires), [[70., 145., 0.], [-70., 145., 0.]]);
    }
}
