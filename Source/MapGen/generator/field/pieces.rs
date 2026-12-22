//! Bounding boxes used by the farm planner. Only references to installed
//! objects, adapted from Overgrowth Online's field_plan.cpp.
// SPDX-License-Identifier: Apache-2.0

#[derive(Clone, Copy)]
pub(super) struct Piece {
    pub file: &'static str,
    pub w: f64,
    pub h: f64,
    pub d: f64,
}

pub(super) const RAIL_2: Piece = Piece {
    file: "Data/Objects/Environment/Farm/FenceSystem_Corner_01.xml",
    w: 2.62,
    h: 1.18,
    d: 0.21,
};
pub(super) const RAIL_1: Piece = Piece {
    file: "Data/Objects/Environment/Farm/FenceSystem_Corner_02.xml",
    w: 2.58,
    h: 1.18,
    d: 0.21,
};
pub(super) const POST: Piece = Piece {
    file: "Data/Objects/Environment/Farm/FenceSystem_Post_01.xml",
    w: 0.16,
    h: 1.18,
    d: 0.16,
};
pub(super) const FURROWS: Piece = Piece {
    file: "Data/Objects/Environment/Farm/FarmRows.xml",
    w: 8.0,
    h: 0.4,
    d: 8.0,
};
pub(super) const HAY: Piece = Piece {
    file: "Data/Objects/Environment/Farm/HayStack_01.xml",
    w: 2.83,
    h: 0.85,
    d: 2.81,
};
pub(super) const BOARD: Piece = Piece {
    file: "Data/Objects/Buildings/Fence1.xml",
    w: 0.93,
    h: 1.85,
    d: 0.06,
};
pub(super) const HUT_WALLS: Piece = Piece {
    file: "Data/Objects/Buildings/rabbit_village/rabbit_hut_walls.xml",
    w: 14.1,
    h: 2.71,
    d: 12.58,
};
pub(super) const HEARTH: Piece = Piece {
    file: "Data/Objects/Buildings/rabbit_village/rabbit_hut_square_hearth.xml",
    w: 2.83,
    h: 6.76,
    d: 2.89,
};
pub(super) const ROUND_HEARTH: Piece = Piece {
    file: "Data/Objects/Buildings/rabbit_village/rabbit_hut_round_hearth.xml",
    w: 2.12,
    h: 6.74,
    d: 1.84,
};
pub(super) const WOOD_PILE: Piece = Piece {
    file: "Data/Objects/Environment/camp/wood_pile.xml",
    w: 0.31,
    h: 0.18,
    d: 0.61,
};
pub(super) const BED_ROLL: Piece = Piece {
    file: "Data/Objects/Environment/camp/bed_roll.xml",
    w: 0.71,
    h: 0.24,
    d: 0.29,
};
pub(super) const TRIPOD: Piece = Piece {
    file: "Data/Objects/Environment/camp/cook_tripod.xml",
    w: 0.64,
    h: 1.08,
    d: 0.69,
};
pub(super) const FIRE_PIT: Piece = Piece {
    file: "Data/Objects/Environment/camp/fire_pit.xml",
    w: 1.02,
    h: 0.2,
    d: 1.05,
};
pub(super) const ASH: Piece = Piece {
    file: "Data/Objects/Environment/camp/fire_ash.xml",
    w: 0.6,
    h: 0.15,
    d: 0.72,
};
pub(super) const BASKET: Piece = Piece {
    file: "Data/Objects/Environment/baskets/basket_tall_dirty.xml",
    w: 0.57,
    h: 0.61,
    d: 0.54,
};
pub(super) const TRAY: Piece = Piece {
    file: "Data/Objects/Environment/baskets/basket_tray_dirty.xml",
    w: 0.62,
    h: 0.17,
    d: 0.58,
};
pub(super) const BOWL: Piece = Piece {
    file: "Data/Objects/Environment/baskets/basket_bowl.xml",
    w: 0.53,
    h: 0.35,
    d: 0.5,
};
pub(super) const LOG: Piece = Piece {
    file: "Data/Objects/Plants/Trees/temperate/small_evergreen_log_mossy.xml",
    w: 10.57,
    h: 2.43,
    d: 1.22,
};
pub(super) const LOG_ROT: Piece = Piece {
    file: "Data/Objects/Plants/Trees/temperate/small_evergreen_log_rotting.xml",
    w: 10.57,
    h: 2.43,
    d: 1.22,
};
pub(super) const GIANT: Piece = Piece {
    file: "Data/Objects/Plants/Trees/temperate/evergreen_log_mossy.xml",
    w: 28.65,
    h: 4.08,
    d: 6.0,
};
pub(super) const SNAG: Piece = Piece {
    file: "Data/Objects/Plants/Trees/temperate/evergreen_stump_mossy.xml",
    w: 4.4,
    h: 8.6,
    d: 4.09,
};
pub(super) const SNAG_ROT: Piece = Piece {
    file: "Data/Objects/Plants/Trees/temperate/evergreen_stump_rotting.xml",
    w: 4.4,
    h: 8.6,
    d: 4.09,
};
pub(super) const ROOTS: Piece = Piece {
    file: "Data/Objects/Plants/Trees/temperate/evergreen_roots_mossy.xml",
    w: 3.11,
    h: 1.52,
    d: 5.18,
};
pub(super) const BRANCH: Piece = Piece {
    file: "Data/Objects/Plants/Trees/temperate/broken_branch_mossy.xml",
    w: 3.38,
    h: 1.4,
    d: 0.62,
};
pub(super) const BUSH: Piece = Piece {
    file: "Data/Objects/Plants/Trees/temperate/thick_bush.xml",
    w: 4.05,
    h: 4.59,
    d: 4.05,
};
pub(super) const LOW_BUSH: Piece = Piece {
    file: "Data/Objects/Plants/Trees/temperate/short_bush.xml",
    w: 5.06,
    h: 3.78,
    d: 4.65,
};
pub(super) const YOUNG_FIR: Piece = Piece {
    file: "Data/Objects/Plants/Trees/temperate/young_evergreen.xml",
    w: 2.32,
    h: 3.77,
    d: 2.26,
};
pub(super) const SAPLING: Piece = Piece {
    file: "Data/Objects/Plants/Trees/temperate/deciduous_sapling.xml",
    w: 1.09,
    h: 1.06,
    d: 0.8,
};
pub(super) const BOULDER: Piece = Piece {
    file: "Data/Objects/Environment/Rocks/strata_rocks/strata_rock_boulder_mossy.xml",
    w: 3.21,
    h: 3.79,
    d: 2.63,
};
pub(super) const STONE: Piece = Piece {
    file: "Data/Objects/Environment/Rocks/medium_lichen_rock.xml",
    w: 2.12,
    h: 1.0,
    d: 1.39,
};
pub(super) const PEBBLE: Piece = Piece {
    file: "Data/Objects/Environment/Rocks/lichen_rock_e.xml",
    w: 0.66,
    h: 0.51,
    d: 0.63,
};
pub(super) const WALL: Piece = Piece {
    file: "Data/Objects/Buildings/Ruins/mysterious/ruin_wall.xml",
    w: 5.99,
    h: 6.0,
    d: 1.87,
};
pub(super) const WALL_BASE: Piece = Piece {
    file: "Data/Objects/Buildings/Ruins/mysterious/ruin_wall_base.xml",
    w: 4.88,
    h: 3.73,
    d: 1.87,
};
pub(super) const WALL_HALF: Piece = Piece {
    file: "Data/Objects/Buildings/Ruins/mysterious/ruin_wall_half.xml",
    w: 4.73,
    h: 6.0,
    d: 1.87,
};
pub(super) const ARCH: Piece = Piece {
    file: "Data/Objects/Buildings/Ruins/mysterious/ruin_arch.xml",
    w: 3.94,
    h: 4.6,
    d: 1.1,
};
pub(super) const PILLAR: Piece = Piece {
    file: "Data/Objects/Buildings/Ruins/mysterious/ruin_pillar_base.xml",
    w: 1.63,
    h: 3.69,
    d: 2.25,
};
pub(super) const BLOCK: Piece = Piece {
    file: "Data/Objects/Buildings/Ruins/mysterious/ruin_block.xml",
    w: 1.83,
    h: 1.48,
    d: 1.44,
};
pub(super) const BRICK: Piece = Piece {
    file: "Data/Objects/Buildings/Ruins/mysterious/ruin_brick.xml",
    w: 0.64,
    h: 0.5,
    d: 0.5,
};
pub(super) const PAVING: Piece = Piece {
    file: "Data/Objects/Buildings/Ruins/mysterious/ruin_floor.xml",
    w: 8.39,
    h: 1.75,
    d: 7.91,
};
pub(super) const GRAVE_POST: Piece = Piece {
    file: "Data/Objects/Environment/DogGrave/DogGravePost.xml",
    w: 0.2,
    h: 2.34,
    d: 0.2,
};
