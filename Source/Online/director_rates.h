// Deterministic Director policy. Apache-2.0.
#pragma once
#include <algorithm>
#include <cstdint>
#include <limits>

namespace DirectorRates {
// The first six fields travel as the shop quote. Party is stored alongside
// them in the encounter snapshot but only read when awarding credits.
enum Field { AI,
             Stats,
             Armor,
             Weapons,
             Count,
             Species,
             Party };
constexpr int Standard = 2;
constexpr int QuoteMask = (1 << (3 * Party)) - 1;
constexpr int Pack(int ai, int stats, int armor, int weapons, int count, int species, int party = 0) {
    return ai | stats << 3 | armor << 6 | weapons << 9 | count << 12 | species << 15 | party << 18;
}
constexpr int Get(int rates, Field field) {
    return rates == -1 ? Standard : ((rates >> (3 * field)) & 7);
}
template <class Lobby>
int FromLobby(const Lobby& host) {
    return Pack(host.ModeSetting("challenge_ai"), host.ModeSetting("challenge_stats"),
                host.ModeSetting("challenge_armor"), host.ModeSetting("challenge_weapons"),
                host.ModeSetting("challenge_count"), host.ModeSetting("challenge_species"),
                host.ModeSetting("challenge_party"));
}
inline bool Valid(int rates) {
    if (rates < 0 || rates >= (1 << 21)) return false;
    for (int i = 0; i <= Party; ++i)
        if (Get(rates, Field(i)) > 4) return false;
    return true;
}
// Rates change the premium above the cheapest purchase. A mouse or a
// dagger still costs one credit. Round up so no tier becomes free.
inline int Tier(int base, int rate) {
    return rate < 1 || rate > 4 ? -1 : 1 + (2 * (base - 1) + rate - 1) / rate;
}
// Cumulative surcharge on repeated purchases in one category for one
// fighter. Counting the category as a whole makes cost independent of
// training order, including when a mod quotes a prebuilt loadout.
inline int Premium(int ranks, int rate) {
    constexpr int span[] = {1, 2, 6, 12, 24};
    return ranks * (ranks - 1) / span[rate];
}

// Interpolate between powers of two. Saturate before shifting so
// the product fits even at the largest supported price. The first unit is free of
// crowding. The caller must still pay for the actual fighter.
inline int Crowding(int planned, int rate, int battery) {
    const int limit = std::numeric_limits<int>::max();
    if (planned <= 0) return 0;
    if (rate < 1 || rate > 4) return limit;
    int width = (23 + 3 * (std::min(34, std::max(11, battery)) - 11)) * rate;
    int64_t exponent = int64_t(planned) * 46;
    if (exponent / width >= 31) return limit;
    int64_t power = int64_t(1) << (exponent / width);
    int rest = int(exponent % width);
    return int(std::min<int64_t>(limit, power - 1 + (power * rest + width - 1) / width));
}
}  // namespace DirectorRates
