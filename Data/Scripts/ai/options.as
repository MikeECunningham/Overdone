// Insane AI controls shared by the lobby and the in-game settings. Apache-2.0.
// Variation runs from identical full skill (0%) to the original distribution (100%).
const array<string> kInsaneScales = {
    "aio_skill_spread",
    "aio_jump_kicks",
    "aio_air_combat",
    "aio_throwing",
    "aio_feints"
};
const array<string> kInsaneScaleNames = {
    "Skill variation",
    "Jump kicks",
    "Air combat",
    "Weapon throws",
    "Feints"
};
const array<string> kInsaneToggles = {
    "aio_personality",
    "aio_adapt",
    "aio_tempo",
    "aio_breath",
    "aio_momentum",
    "aio_footwork",
    "aio_combat_sense",
    "aio_bind_attack",
    "aio_judge_exchange",
    "aio_weapon_sense",
    "aio_weapon_judgment",
    "aio_exit_judgment",
    "aio_learn_habits",
    "aio_condition",
    "aio_standing_kicks",
    "aio_air_judgment",
    "aio_chaser_kick",
    "aio_bait",
    "aio_hop_pursuit",
    "aio_rolls",
    "aio_fast_getup",
    "aio_escape_jumps",
    "aio_terrain",
    "aio_crouch",
    "aio_wall_moves",
    "aio_ledges",
    "aio_group_tactics",
    "aio_team",
    "aio_team_roles",
    "aio_cohesion",
    "aio_morale",
    "aio_ally_cries"
};
const array<string> kInsaneToggleNames = {
    "Fighting styles",
    "Adapt after a block or counter",
    "Vary attack rhythm",
    "Recover between exchanges",
    "Press an advantage",
    "Combat footwork",
    "Read openings",
    "Track attacks through contact",
    "Weigh attacks and counters",
    "Look for weapons",
    "Judge blade matchups",
    "Check dodge destinations",
    "Learn repeated habits (experimental)",
    "Condition opponents",
    "Close jump kicks",
    "Read airborne targets",
    "Pursuit kicks",
    "Bait with fake retreats",
    "Hop when chasing",
    "Dodge rolls",
    "Quick recovery rolls",
    "Jump out of a surround",
    "Use high ground",
    "Duck under attacks",
    "Use walls",
    "Use ledges",
    "Coordinate turns and flanks",
    "Team tactics",
    "Assign combat roles",
    "Stay together",
    "Group morale",
    "React to falling allies"
};

// The optional 0.41-era package replaces both character controllers. Leave
// the user's mod selection intact, including their Large Battles setup.
bool LegacyOverhaulActive() {
    array<ModID>@ mods = GetActiveModSids();
    for(uint i = 0; i < mods.length(); ++i) {
        if(ModGetID(mods[i]) == "crxhvrd-overhaul") return true;
    }
    return false;
}
