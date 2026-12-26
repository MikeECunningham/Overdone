// Seeded encounter shop. Inputs are prices and policy, never actors, timers or
// online state. A mode owns deployment and can ask for a plan without spawning.
// SPDX-License-Identifier: Apache-2.0
#pragma once
#include <Online/difficulty_director.h>
#include <climits>
#include <vector>

namespace DifficultyDirector {
using CampaignEquipment::Mix;
constexpr int EscortPrice = 2;

inline bool Valid(Plan plan, int allowed) {
    if (plan < 0 || plan != FromWords(int(plan & BaseMask), Drills(plan))) return false;
    for (int i = 0; i < OptionCount; ++i) {
        int n = Rank(plan, Option(i));
        if (n > limits[i] || (n && !(allowed & (1 << i)))) return false;
    }
    return true;
}
inline int GetRank(Plan plan, int option) {
    return option >= 0 && option < OptionCount ? Rank(plan, Option(option)) : 0;
}
inline Plan WithRank(Plan plan, int option, int rank) {
    if (option < 0 || option >= OptionCount || rank < 0 || rank > limits[option] || !Valid(plan, AllOptions)) return -1;
    return plan + (rank - Rank(plan, Option(option))) * (Plan(1) << Shift(Option(option)));
}
inline int Waves(int battery) {
    int count = 1;
    for (int threshold = 2; count < 7 && battery >= threshold; threshold *= 2) ++count;
    return count;
}
inline int Points(int64_t n) { return int(std::max<int64_t>(1, std::min<int64_t>(INT_MAX, n))); }

// The mode's base grant. Party size, performance and time can add to this
// grant through a budget hook. None of them are shop or random-seed inputs.
inline int Budget(int battery, int wave, int total = 0) {
    int base = std::max(1, battery);
    int step = 1 + std::min(3, (base - 1) / 10);
    int extra = (total > 0 ? total : Waves(battery)) - 1;
    return Points(base + int64_t(4) * std::max(0, base - 11) - extra + (int64_t(wave) - 1) * step);
}
using DirectorRates::Crowding;
inline uint32_t WaveSeed(int seed, int battery, int wave) {
    return Mix(Mix(Mix(uint32_t(seed)) + uint32_t(battery)) + uint32_t(wave));
}
inline int UnitPrice(int kind, int weapon, int prices = -1) {
    constexpr int species[] = {2, 1, 2, 5, 11, 22};
    constexpr int weapons[] = {1, 3, 5, 9};
    if (kind < 0 || kind >= 6 || weapon < -1 || weapon >= 4 || (kind == 5 && weapon >= 0)) return -1;
    int unit = kind == 1 ? 1 : DirectorRates::Tier(species[kind], DirectorRates::Get(prices, DirectorRates::Species));
    int item = weapon < 0 ? 0 : DirectorRates::Tier(weapons[weapon], DirectorRates::Get(prices, DirectorRates::Weapons));
    return unit < 0 || item < 0 ? -1 : unit + item;
}
struct Unit {
    int kind, weapon;
    Plan upgrades;
    int squad;
};
struct Offer {
    Unit unit;
    int price, weight;
};

inline std::vector<Offer> Stock(int battery, int budget, int options, uint32_t state, int prices, int ceiling = Fixed) {
    std::vector<Offer> stock;
    // If extra bodies are disabled the one eligible fighter can spend
    // the whole budget. Keep the normal multi-unit price table compact.
    const int allowances[] = {1, 2, 4, 7, DirectorRates::Get(prices, DirectorRates::Count) ? 12 : budget};
    for (int kind = 0; kind < 6; ++kind) {
        if (kind == 2 || (kind == 3 && battery < 4) || (kind == 4 && battery < 8) || (kind == 5 && battery < 16)) continue;
        for (int item = -1; item < 4; ++item) {
            if (item >= 0 && (battery < 4 || kind == 5)) break;
            const int base = UnitPrice(kind, item, prices);
            if (base < 0 || base > budget) continue;
            stock.push_back({{kind, item, 0, -1}, base, item < 0 ? 6 : 1});
            int mask = options;
            if (item >= 0 || kind == 5 || battery < 4) mask &= ~(1 << Armament);
            if (!mask || base == budget) continue;
            Plan seen[5] = {};
            for (int i = 0; i < 5; ++i) {
                const int points = std::min(budget - base, allowances[i]);
                const Plan plan = Buy(points, mask, Mix(state + uint32_t(kind * 31 + item + 1 + i)), prices, ceiling);
                if (std::find(seen, seen + 5, plan) == seen + 5) {
                    seen[i] = plan;
                    stock.push_back({{kind, item, plan, -1}, base + Cost(plan, prices), item < 0 ? 3 : 1});
                }
                if (points == budget - base) break;
            }
            // A full promotion must be a real alternative to several stat
            // purchases. Random baskets rarely buy three ranks in a row,
            // and a Gentle Insane promotion exceeds the normal sample cap.
            if (mask & (1 << Archetype)) {
                for (int rank = Hardcore; rank <= std::min(ceiling, Insane); ++rank) {
                    const Plan plan = Plan(rank) << Shift(Archetype);
                    const int cost = Cost(plan, prices);
                    if (cost < 0 || cost > budget - base) break;
                    if (std::find(seen, seen + 5, plan) == seen + 5)
                        stock.push_back({{kind, item, plan, -1}, base + cost, item < 0 ? 2 : 1});
                }
            }
        }
    }
    return stock;
}

// Maximize spending, then draw among equally affordable choices in stock
// order. Table size is bounded by offer prices and the crowding curve, even
// for the largest possible input budget.
inline std::vector<Unit> Shop(int seed, int battery, int wave, int budget, int options, int quote = -1, int ceiling = Fixed) {
    if (budget < 1 || (quote != -1 && !DirectorRates::Valid(quote))) return {};
    const int count_rate = DirectorRates::Get(quote, DirectorRates::Count);
    uint32_t state = WaveSeed(seed, battery, wave) + 1u;
    auto next = [&] { state += 0x9e3779b9u; return Mix(state); };
    const auto stock = Stock(battery, budget, options, state, quote, ceiling);
    std::vector<int> prices, extra;
    for (const auto& item : stock) prices.push_back(item.price);
    std::sort(prices.begin(), prices.end());
    prices.erase(std::unique(prices.begin(), prices.end()), prices.end());
    for (int left = budget; left > 0;) {
        int charge = Crowding(int(extra.size()), count_rate, battery);
        if (charge >= left) break;
        extra.push_back(charge);
        left -= 1 + charge;
    }
    std::vector<std::vector<int>> payable{{0}};
    for (int n = 1; n <= int(extra.size()); ++n) {
        const auto& prev = payable.back();
        int limit = std::min(budget, prices.back() * n);
        std::vector<int> row(limit + 1);
        for (int points = n; points <= limit; ++points) {
            for (int price : prices) {
                if (price > points - n + 1) break;
                row[points] = std::max(row[points], price + prev[std::min(int(prev.size()) - 1, points - price)]);
                if (row[points] == points) break;
            }
        }
        payable.emplace_back(std::move(row));
    }
    auto spend = [&](int first, int points) {
        int best = 0, charges = 0;
        for (int i = first; i < int(extra.size()); ++i) {
            int n = i - first + 1;
            if (extra[i] > points - charges - n) break;
            charges += extra[i];
            const auto& row = payable[n];
            best = std::max(best, charges + row[std::min(points - charges, int(row.size()) - 1)]);
            if (best == points) break;
        }
        return best;
    };
    std::vector<Unit> result;
    std::vector<bool> eligible(prices.back() + 1);
    for (int i = 0; i < int(extra.size()); ++i) {
        int target = spend(i, budget);
        if (!target) break;
        int join = -1;
        if (battery >= 6 && i && budget > EscortPrice) {
            int after = spend(i, budget - EscortPrice);
            if (after > 0 && after + EscortPrice >= target && next() % 3 == 0) {
                join = result.back().squad < 0 ? i - 1 : result.back().squad;
                budget -= EscortPrice;
                target = after;
            }
        }
        for (int price : prices) {
            const int left = budget - extra[i] - price;
            eligible[price] = left >= 0 && budget - left + spend(i + 1, left) == target;
        }
        int weight = 0;
        for (const auto& offer : stock)
            if (eligible[offer.price]) weight += offer.weight;
        if (!weight) break;
        int draw = int(next() % weight);
        for (const auto& offer : stock) {
            if (!eligible[offer.price] || (draw -= offer.weight) >= 0) continue;
            auto unit = offer.unit;
            if (unit.kind == 0 && (next() & 1)) unit.kind = 2;
            if (join >= 0) result.back().squad = unit.squad = join;
            result.push_back(unit);
            budget -= offer.price + extra[i];
            break;
        }
    }
    return result;
}
}  // namespace DifficultyDirector
