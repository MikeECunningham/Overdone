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
inline DirectorRates::Field Category(Option option) {
    if (option == Armament) return DirectorRates::Weapons;
    if (option == Protection) return DirectorRates::Armor;
    if (option == Training || option >= Judgment) return DirectorRates::AI;
    return DirectorRates::Stats;
}
constexpr int WeaponCost(int rank) { return rank == 0 ? 0 : 1 + 4 * (rank - 1); }

inline int Marginal(Option option, int rank, int previous, int prices) {
    if (prices == -1) return RankPrice(option, rank);
    const int rate = DirectorRates::Get(prices, Category(option));
    if (rate == 0 || rate > 4) return -1;
    if (option == Armament)
        return DirectorRates::Tier(WeaponCost(rank), rate) - (rank == 1 ? 0 : DirectorRates::Tier(WeaponCost(rank - 1), rate));
    return RankPrice(option, rank) + DirectorRates::Premium(previous + 1, rate) - DirectorRates::Premium(previous, rate);
}

inline int Cost(Plan plan, int prices = -1) {
    int total = 0, counts[4] = {};
    for (int i = 0; i < OptionCount; ++i) {
        const Option option = Option(i);
        for (int rank = 1; rank <= Rank(plan, option); ++rank) {
            const int price = Marginal(option, rank, counts[Category(option)]++, prices);
            if (price < 0) return -1;
            total += price;
        }
    }
    return total;
}
inline int Options(const CampaignDifficulty::Sample& s) {
    int mask = s.stats ? (1 << Endurance) | (1 << Power) | (1 << ThrowDistance) | (1 << ThrowSpeed) : 0;
    if (s.ai) {
        mask |= 1 << Training;
        for (int i = Judgment; i < OptionCount; ++i) mask |= 1 << i;
    }
    if (s.armor) mask |= 1 << Protection;
    if (s.weapons) mask |= 1 << Armament;
    return mask;
}
inline int Credits(const CampaignDifficulty::Sample& s) {
    const float party = DirectorRates::Get(s.rates, DirectorRates::Party) *
                        CampaignDifficulty::ExtraPlayersForParty(s.humans, s.bots);
    return std::max(-4, std::min(60, int(std::lround(s.pressure * 10.f + party))));
}
// Authored fights spend from the same pool as individual loadouts.
// Leave the original characters intact. Story and boss limits protect
// authored events and do not depend on party size.
struct Recruitment {
    int recruits, remaining;
};
inline Recruitment Recruit(const CampaignDifficulty::Sample& sample, int originals, bool boss, int rank,
                           uint32_t seed, int spawned) {
    const int rate = sample.Rate(DirectorRates::Count);
    const int cap = !rate || rate > 4 || originals <= 0 ? 0 : !boss                            ? CampaignDifficulty::kRegularExtraCap
                                                          : rank >= CampaignDifficulty::BigDog ? 1
                                                                                               : CampaignDifficulty::kBossExtraCap;
    const int funds = int(std::min<int64_t>(std::numeric_limits<int>::max(),
                                            int64_t(std::max(0, Credits(sample))) * std::max(0, originals)));
    int pool = funds, spent = 0, recruits = 0;
    const int base = 3 + std::max(0, std::min(rank, int(CampaignDifficulty::Wolf)));
    const bool other_choices = Options(sample) != 0;
    for (int offer = 0; offer < cap; ++offer) {
        const int price = base + DirectorRates::Crowding(recruits, rate, 1);
        if (price > pool) break;
        pool -= price;
        seed = CampaignEquipment::Mix(seed + 1);
        if (other_choices && seed % 3 == 0) continue;
        spent += price;
        ++recruits;
    }
    // Turning recruitment off stops new hires. Price any guards still
    // present at Standard so they neither become free nor absorb the whole pool.
    if (spawned > CampaignDifficulty::kRegularExtraCap) return {spawned, 0};
    const int retained = rate >= 1 && rate <= 4 ? rate : DirectorRates::Standard;
    while (recruits < spawned) spent += base + DirectorRates::Crowding(recruits++, retained, 1);
    return {recruits, std::max(0, funds - spent)};
}

inline Plan Buy(int credits, int options, uint32_t seed, int prices = -1) {
    Plan plan = 0;
    int counts[4] = {};
    while (credits > 0) {
        int choices[OptionCount], n = 0, costs[OptionCount];
        for (int i = 0; i < OptionCount; ++i) {
            const Option option = Option(i);
            const int next = Rank(plan, option) + 1;
            if (!(options & (1 << i)) || next > limits[i]) continue;
            costs[i] = Marginal(option, next, counts[Category(option)], prices);
            if (costs[i] > 0 && costs[i] <= credits) choices[n++] = i;
        }
        if (!n) break;
        seed = CampaignEquipment::Mix(seed + 1);
        const Option choice = Option(choices[seed % n]);
        plan += Plan(1) << Shift(choice);
        ++counts[Category(choice)];
        credits -= costs[choice];
    }
    return plan;
}
// A rank is worth the same in every economy. Relief reduces the money
// available at the next decision, never a fighter's authored attributes.
inline CampaignDifficulty::Factors Factors(Plan plan) {
    CampaignDifficulty::Factors out;
    out.vitality = 1.f + .22f * Rank(plan, Endurance);
    out.damage = 1.f + .025f * Rank(plan, Power);
    out.ai = std::min(.06f, .012f * Rank(plan, Training));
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
