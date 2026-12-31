// Shared currency for wave composition, authored encounters and AI loadouts. Apache-2.0.
#pragma once
#include <Online/campaign_difficulty.h>
#include <Online/campaign_equipment.h>

namespace DifficultyDirector {
// The low word holds seven ordinary rank nibbles and a two-bit promotion.
// The high word holds five three-bit drill ranks. Both fit signed script ints.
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
              Archetype,
              OptionCount };
// The first seven options include regular AI training. Only the Insane
// archetype permits the five tactical drills in the high word of a plan.
constexpr int AllowedOptions(bool insane) { return (1 << (insane ? Archetype : Judgment)) - 1; }
constexpr int AllOptions = (1 << OptionCount) - 1;
constexpr int BaseMask = 0x3fffffff;
constexpr int Fixed = -1, Casual = 0, Hardcore = 1, Expert = 2, Insane = 3;
int SessionCeiling();
int SessionOptions();
Plan SessionPlan(Plan plan);
float WorldSpeed(float configured);
constexpr int DrillLimit = 5;
constexpr int limits[] = {12, 8, 6, 9, 3, 6, 6, DrillLimit, DrillLimit, DrillLimit, DrillLimit, DrillLimit, 3};
constexpr int Shift(Option option) { return option == Archetype ? 28 : option < Judgment ? 4 * option
                                                                                         : 32 + 3 * (option - Judgment); }
inline int Rank(Plan plan, Option option) { return (plan >> Shift(option)) & (option == Archetype ? 3 : option < Judgment ? 15
                                                                                                                          : 7); }
inline uint16_t Drills(Plan plan) { return uint16_t(plan >> 32); }
inline bool ValidDrills(int drills) {
    if (drills < 0 || drills >= (1 << (3 * (Archetype - Judgment)))) return false;
    for (int rank = drills; rank; rank >>= 3)
        if ((rank & 7) > DrillLimit) return false;
    return true;
}
inline Plan FromWords(int base, int drills) {
    return (base & BaseMask) | (Plan(ValidDrills(drills) ? drills : 0) << 32);
}
// Fixed presets keep their original base number. Dynamic fighters must
// actually buy the Insane promotion before spending a point on drills.
inline Plan Constrain(Plan plan, int ceiling, bool insane) {
    int rank = ceiling < Casual ? 0 : std::min(ceiling, Rank(plan, Archetype));
    if (!insane || (ceiling != Fixed && rank != Insane)) plan &= BaseMask;
    return (plan & ~(Plan(3) << 28)) | (Plan(rank) << 28);
}
inline float BaseFor(float original, int rank) {
    return rank == Fixed ? original : std::min(1.f, .5f * rank);
}
// Keep mod budgets and bounties in credits. A loadout is priced in
// 120ths so all four rates and repeated-rank premiums divide exactly.
// Round once per fighter, never at each step of a promotion.
constexpr int Credit = 120;
constexpr int PromotionTotal(int rank) {
    // 3.5, 12.5 and 36 credits at Standard, cumulative from Casual.
    return rank == Hardcore ? 7 * Credit / 2 : rank == Expert ? 25 * Credit / 2
                                           : rank == Insane   ? 36 * Credit
                                                              : 0;
}
constexpr int RankPrice(Option option, int rank) {
    if (option == Archetype) return PromotionTotal(rank) - PromotionTotal(rank - 1);
    if (option == Armament) return (rank == 1 ? 1 : 4) * Credit;
    return (option == Training || option == Protection ? 2 : 1) * Credit;
}
inline DirectorRates::Field Category(Option option) {
    if (option == Archetype) return DirectorRates::Archetype;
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
    if (option == Archetype) return RankPrice(option, rank) * DirectorRates::Standard / rate;
    if (option == Armament)
        return Credit * (DirectorRates::Tier(WeaponCost(rank), rate) - (rank == 1 ? 0 : DirectorRates::Tier(WeaponCost(rank - 1), rate)));
    return RankPrice(option, rank) + DirectorRates::Premium(previous + 1, rate, Credit) - DirectorRates::Premium(previous, rate, Credit);
}

inline int Cost(Plan plan, int prices = -1) {
    int total = 0, counts[DirectorRates::Archetype + 1] = {};
    for (int i = 0; i < OptionCount; ++i) {
        const Option option = Option(i);
        for (int rank = 1; rank <= Rank(plan, option); ++rank) {
            const int price = Marginal(option, rank, counts[Category(option)]++, prices);
            if (price < 0) return -1;
            total += price;
        }
    }
    return (total + Credit - 1) / Credit;
}
inline int Options(const CampaignDifficulty::Sample& s) {
    int mask = s.stats ? (1 << Endurance) | (1 << Power) | (1 << ThrowDistance) | (1 << ThrowSpeed) : 0;
    if (s.ai) {
        mask |= 1 << Training;
        for (int i = Judgment; i < Archetype; ++i) mask |= 1 << i;
    }
    if (s.Rate(DirectorRates::Archetype)) mask |= 1 << Archetype;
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

inline Plan Buy(int credits, int options, uint32_t seed, int prices = -1, int ceiling = Fixed) {
    Plan plan = 0;
    int counts[DirectorRates::Archetype + 1] = {};
    int64_t remaining = int64_t(credits) * Credit;
    while (remaining > 0) {
        int choices[OptionCount], n = 0, costs[OptionCount];
        for (int i = 0; i < OptionCount; ++i) {
            const Option option = Option(i);
            const int next = Rank(plan, option) + 1;
            if (!(options & (1 << i)) || next > limits[i]) continue;
            if (option == Archetype && next > ceiling) continue;
            if (option >= Judgment && option < Archetype && ceiling != Fixed && Rank(plan, Archetype) != Insane) continue;
            costs[i] = Marginal(option, next, counts[Category(option)], prices);
            if (costs[i] > 0 && costs[i] <= remaining) choices[n++] = i;
        }
        if (!n) break;
        seed = CampaignEquipment::Mix(seed + 1);
        const Option choice = Option(choices[seed % n]);
        plan += Plan(1) << Shift(choice);
        ++counts[Category(choice)];
        remaining -= costs[choice];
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
