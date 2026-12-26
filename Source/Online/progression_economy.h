// Coin prices also set the rarity weights for level choices.
#pragma once
#include <Online/armor_protection.h>
#include <Online/wallet.h>
#include <algorithm>
#include <cmath>

namespace FriendlyProgression {
inline double Bound(double x, double low, double high) { return std::max(low, std::min(high, x)); }
constexpr int kMaxRank = 50;
// Only apply to new rewards, never to penalties, transfers or shop sales.
constexpr double kEarnedXP = 1.25;
// Quote and credit whole coins, even for custom price families.
inline double HeldSalePrice(int price) { return std::ceil(price / 4.0); }
inline double FloorSalePrice(double total) { return std::ceil(total / 10.0); }
constexpr int FreeRewardChoices(int luck) {
    return 1 + (luck >= 6) + (luck >= 20) + (luck >= 40);
}
// One roll in basis points. Five and three are disjoint outcomes.
// At starting Luck the chest odds are 1% and 7.5% respectively.
inline int BossChestSize(int luck, unsigned roll) {
    const unsigned bonus = std::max(0, std::min(kMaxRank, luck) - 6);
    if (roll < 100 + 6 * bonus) return 5;
    if (roll < 850 + 31 * bonus) return 3;
    return 1;
}
constexpr int WeaponRarity(int price) {
    return price >= 3000 ? 4 : price >= 1900 ? 3 : price >= 1000 ? 2 : price >= 800 ? 1 : 0;
}
constexpr int kMinimumGainRank = 20;
struct RankGains {
    double first, minimum;

    double Next(int owned) const {
        const int remaining = std::max(0, kMinimumGainRank - 1 - std::max(0, owned));
        return minimum + (first - minimum) * remaining / (kMinimumGainRank - 1);
    }
    double Total(int rank) const {
        rank = std::max(0, rank);
        const int taper_ranks = std::min(rank, kMinimumGainRank);
        const double average_gain = (first + Next(taper_ranks - 1)) * 0.5;
        return taper_ranks * average_gain + (rank - taper_ranks) * minimum;
    }
};
constexpr RankGains kDurabilityGain{.16, .04}, kDamageGain{.12, .03}, kSpeedGain{.06, .015};
constexpr RankGains kThrowDistanceGain{.035, .01}, kThrowSpeedGain{.025, .0075};
constexpr RankGains kStealthGain{.07, .0025}, kLuckGain{.04, .01};
constexpr RankGains kPassiveStealthGain{kStealthGain.first * .5, kStealthGain.minimum * .5};

inline float DurabilityMultiplier(int rank) { return static_cast<float>(1.0 + kDurabilityGain.Total(rank)); }
inline float DamageMultiplier(int rank) { return static_cast<float>(1.0 + kDamageGain.Total(rank)); }
inline float FallDamageMultiplier(int rank) { return 1.0f / DamageMultiplier(rank); }
inline float ThrowDistanceMultiplier(int rank) { return static_cast<float>(1.0 + kThrowDistanceGain.Total(rank)); }
inline float ThrowSpeedMultiplier(int rank) { return static_cast<float>(1.0 + kThrowSpeedGain.Total(rank)); }
inline float SpeedMultiplier(int rank) { return static_cast<float>(1.0 + kSpeedGain.Total(rank)); }
inline float StealthRangeMultiplier(int rank) { return static_cast<float>(std::max(0.0, 1.0 - kStealthGain.Total(rank))); }
inline int StatPrice(int rank, double base, double linear, double quadratic) {
    return static_cast<int>(std::round(base + linear * rank + quadratic * rank * rank));
}
inline int ArmorPrice(unsigned region, int material) {
    const int base[] = {300, 245, 215, 80, 80, 125, 125, 100, 100};
    static constexpr int multiplier[] = {0, 1, 2, 3, 5};
    return base[region] * multiplier[std::min(int(ArmorProtection::Grey), std::max(0, material))];
}
inline int RecruitPrice(int bought, double base, double growth) {
    return static_cast<int>(std::min(50000000.0, std::round(base * std::pow(growth, std::min(bought, 15)))));
}
// The director pays for a rabbit with two points. Keep it worth its
// authored bounty, then scale linearly with spending, including equipment.
inline double EncounterBounty(double rabbit, int spent, bool boss) {
    return rabbit * spent * (boss ? 1. : .5);
}
inline double ClearReward(double base, int spent) {
    return spent > 0 ? base * (1. + .1 * spent) : base;
}
// Luck widens the price gap tolerated between neighboring reward tiers.
inline double FreeRewardBudget(int luck, double first_recruit_price) {
    constexpr double starting_budget = 100.0;
    const double progress = kLuckGain.Total(std::min(luck, kMaxRank)) / kLuckGain.Total(20);
    return starting_budget + std::max(0.0, first_recruit_price - starting_budget) * progress;
}
// Each higher price tier gets at most half the preceding tier's total weight.
// A gap of half the Luck budget halves that weight again.
inline double FreeRewardTierRatio(double gap, double budget) {
    return std::exp2(-1.0 - 2.0 * gap / budget);
}
inline double Reward(double bounty, double difficulty, double equipment,
                     double durability, double damage, double pressure) {
    double xp = bounty * (0.85 + 0.30 * Bound(difficulty, 0.0, 1.0));
    xp *= 1.0 + Bound(equipment, 0.0, 2.5);
    xp *= std::sqrt(Bound(durability * damage, 0.35, 12.0)) * (1.0 + 0.20 * Bound(pressure, -0.25, 1.5));
    return std::round(xp);
}
using Currency::Wallet;
}
