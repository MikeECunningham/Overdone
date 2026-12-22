// Shared currency for wave composition, authored encounters and AI loadouts. Apache-2.0.
#pragma once
#include <Online/campaign_difficulty.h>
#include <Online/campaign_equipment.h>

namespace DifficultyDirector {
// Keep the seven ordinary rank nibbles in the low word, including the
// old save format's three one-off purchases. Each tactical skill now has
// a separate three-bit rank in the high word. Both words fit script ints.
using Plan = int64_t;
enum Option { Endurance,
              Power,
              Training,
              Protection,
              Armament,
              ThrowDistance,
              ThrowSpeed,
              Judgment,
              Feints,
              JumpKicks,
              Aerial,
              Throws,
              OptionCount };
constexpr int DrillLimit = 5;
constexpr int limits[] = {12, 8, 6, 9, 3, 6, 6, DrillLimit, DrillLimit, DrillLimit, DrillLimit, DrillLimit};
constexpr int Shift(Option option) { return option < Judgment ? 4 * option : 32 + 3 * (option - Judgment); }
inline int Rank(Plan plan, Option option) { return (plan >> Shift(option)) & (option < Judgment ? 15 : 7); }
inline uint16_t Drills(Plan plan) { return uint16_t(plan >> 32); }
inline bool ValidDrills(int drills) {
    if (drills < 0 || drills >= (1 << (3 * (OptionCount - Judgment)))) return false;
    for (int rank = drills; rank; rank >>= 3)
        if ((rank & 7) > DrillLimit) return false;
    return true;
}
inline Plan FromWords(int base, int drills) {
    return (base & 0x0fffffff) | (Plan(ValidDrills(drills) ? drills : 0) << 32);
}
// A dagger costs one point. Replacing it with a sword, then a spear,
// costs four more points at each step.
constexpr int RankPrice(Option option, int rank) {
    if (option == Armament) return rank == 1 ? 1 : 4;
    return option == Training || option == Protection ? 2 : 1;
}
inline int Cost(Plan plan) {
    int total = 0;
    for (int i = 0; i < OptionCount; ++i) {
        const Option option = Option(i);
        for (int rank = Rank(plan, option); rank > 0; --rank) total += RankPrice(option, rank);
    }
    return total;
}
inline int Options(const CampaignDifficulty::Sample& s) {
    int mask = (s.stats || s.pressure > 0) ? (1 << Endurance) | (1 << Power) | (1 << ThrowDistance) | (1 << ThrowSpeed) : 0;
    if (s.ai) {
        mask |= 1 << Training;
        for (int i = Judgment; i < OptionCount; ++i) mask |= 1 << i;
    }
    if (s.armor) mask |= 1 << Protection;
    if (s.weapons) mask |= 1 << Armament;
    return mask;
}
inline int Credits(const CampaignDifficulty::Sample& s) {
    float party = s.stats ? 2.f * CampaignDifficulty::ExtraPlayersForParty(s.humans, s.bots) : 0.f;
    // AI scaling has its own party thresholds even when party stat scaling is off.
    if (s.ai) party = std::max(party, 200.f * CampaignDifficulty::HumanAIAmount(s.humans));
    return std::max(-4, std::min(60, int(std::lround(s.pressure * 10.f + party))));
}
inline Plan Buy(int credits, int options, uint32_t seed) {
    Plan plan = 0;
    while (credits > 0) {
        int choices[OptionCount], n = 0;
        for (int i = 0; i < OptionCount; ++i) {
            const Option option = Option(i);
            const int next = Rank(plan, option) + 1;
            if ((options & (1 << i)) && next <= limits[i] && RankPrice(option, next) <= credits) choices[n++] = i;
        }
        if (!n) break;
        seed = CampaignEquipment::Mix(seed + 1);
        const Option choice = Option(choices[seed % n]);
        plan += Plan(1) << Shift(choice);
        credits -= RankPrice(choice, Rank(plan, choice));
    }
    return plan;
}
inline CampaignDifficulty::Factors Factors(Plan plan, float pressure, int ai_rate) {
    CampaignDifficulty::Factors out;
    const float relief = std::min(0.f, pressure);
    out.vitality = std::max(.75f, 1.f + relief + .22f * Rank(plan, Endurance));
    out.damage = std::max(.9625f, 1.f + .15f * relief + .025f * Rank(plan, Power));
    out.ai = std::min(.06f, .006f * ai_rate * Rank(plan, Training));
    return out;
}
inline CampaignEquipment::Plan Equipment(Plan plan, uint32_t seed, int reserved) {
    CampaignEquipment::Plan out;
    int pieces = Rank(plan, Protection);
    unsigned slot = CampaignEquipment::Mix(seed) % 9;
    for (int n = 0; n < 9 && pieces; ++n, slot = (slot + 5) % 9) {
        if (reserved & (1 << slot)) continue;
        out.armor_regions |= 1 << slot;
        --pieces;
    }
    const CampaignEquipment::Weapon weapons[] = {CampaignEquipment::Unarmed, CampaignEquipment::Dagger, CampaignEquipment::Sword, CampaignEquipment::Spear};
    out.weapon = weapons[std::min(3, Rank(plan, Armament))];
    return out;
}
}
