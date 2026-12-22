// Host-controlled Overhaul AI options. Apache-2.0.
#pragma once
#include <initializer_list>
#include <string>
#include <vector>

namespace InsaneControls {
constexpr const char* flags[] = {
    "insane_ai", "aio_personality", "aio_adapt", "aio_tempo",
    "aio_breath", "aio_momentum", "aio_footwork", "aio_combat_sense",
    "aio_bind_attack", "aio_judge_exchange", "aio_weapon_sense", "aio_weapon_judgment",
    "aio_exit_judgment", "aio_learn_habits", "aio_condition", "aio_standing_kicks",
    "aio_air_judgment", "aio_chaser_kick", "aio_bait", "aio_hop_pursuit",
    "aio_rolls", "aio_fast_getup", "aio_escape_jumps", "aio_terrain",
    "aio_crouch", "aio_wall_moves", "aio_ledges", "aio_group_tactics",
    "aio_team", "aio_team_roles", "aio_cohesion", "aio_morale",
    "aio_ally_cries"};
constexpr const char* scales[] = {
    "aio_skill_spread", "aio_jump_kicks", "aio_air_combat", "aio_throwing",
    "aio_feints"};

inline bool IsScale(const std::string& key) {
    for (const char* k : scales)
        if (key == k) return true;
    return false;
}
inline bool Contains(const std::string& key) {
    if (key == "insane_ai") return true;
    if (key.compare(0, 4, "aio_") != 0) return false;
    for (const char* k : flags)
        if (key == k) return true;
    return IsScale(key);
}
inline std::vector<const char*> WithControls(std::initializer_list<const char*> standard) {
    std::vector<const char*> keys(standard);
    for (const char* k : flags) keys.push_back(k);
    for (const char* k : scales) keys.push_back(k);
    return keys;
}
}  // namespace InsaneControls
