// Temporary rank adjustments. Player purchases and the mod contributions
// are kept separate. Sum the signed adjustments before clamping once.
// SPDX-License-Identifier: Apache-2.0
#pragma once
#include <JSON/json.h>
#include <algorithm>
#include <cstdint>
#include <string>

namespace SessionStats {
struct Ranks {
    int bone_health = 0, flesh_health = 0, damage = 0, speed = 0, fall_resistance = 0;
    int throw_distance = 0, throw_speed = 0;
    int stealth_passive = 0, stealth_active = 0, luck = 0;
};
constexpr int Limit = 50;
using Field = int Ranks::*;
struct Stat {
    const char* key;
    Field rank;
};
constexpr Stat fields[] = {
    {"bone_health", &Ranks::bone_health},
    {"flesh_health", &Ranks::flesh_health},
    {"damage", &Ranks::damage},
    {"speed", &Ranks::speed},
    {"fall_resistance", &Ranks::fall_resistance},
    {"throw_distance", &Ranks::throw_distance},
    {"throw_speed", &Ranks::throw_speed},
    {"stealth_passive", &Ranks::stealth_passive},
    {"stealth_active", &Ranks::stealth_active},
    {"luck", &Ranks::luck},
};
inline Field Find(const std::string& stat) {
    for (const auto& field : fields)
        if (stat == field.key) return field.rank;
    return nullptr;
}

inline bool Valid(const Json::Value& rows) {
    if (!rows.isObject()) return false;
    for (const auto& id : rows.getMemberNames()) {
        if (id.empty() || id.size() > 10 || (id.size() > 1 && id.front() == '0') ||
            id.find_first_not_of("0123456789") != std::string::npos ||
            (id.size() == 10 && id >= "4294967295")) return false;
        const auto& ranks = rows[id];
        if (!ranks.isObject() || ranks.empty()) return false;
        for (const auto& key : ranks.getMemberNames()) {
            const auto& rank = ranks[key];
            if (!Find(key) || !rank.isInt() || !rank.asInt() ||
                rank.asInt() < -Limit || rank.asInt() > Limit) return false;
        }
    }
    return true;
}

inline void Apply(Ranks& base, const Ranks& sum) {
    for (const auto& field : fields) {
        auto& value = base.*field.rank;
        const int delta = sum.*field.rank;
        if (delta) value = std::max(0, std::min(Limit, value + delta));
    }
}
}  // namespace SessionStats
