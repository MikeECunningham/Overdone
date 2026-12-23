// Frozen encounter policy and party income. Apache-2.0, like the rest of the engine.
#pragma once

#include <Online/director_rates.h>
#include <algorithm>
#include <cmath>
#include <cstdint>
#include <limits>

namespace CampaignDifficulty {
// Sampled by the host at a level, checkpoint or Arena match boundary.
struct Sample {
    int humans = 0, bots = 0; // zero humans means the level has not sampled yet
    float pressure = 0, base = -1; // -1 uses the ordinary live base preset
    bool stats = false, ai = false, armor = false, weapons = false;
    int rates = 0;  // frozen party income and purchase curves

    int Rate(DirectorRates::Field field) const { return DirectorRates::Get(rates, field); }
    void SetRates(int value) {
        rates = value;
        stats = Rate(DirectorRates::Stats) != 0;
        ai = Rate(DirectorRates::AI) != 0;
        armor = Rate(DirectorRates::Armor) != 0;
        weapons = Rate(DirectorRates::Weapons) != 0;
    }
};

enum Strength { Rat = 0, Rabbit = 1, CatOrDog = 2, BigDog = 3, Wolf = 4 };

constexpr int kRegularExtraCap = 6;
constexpr int kBossExtraCap = 2;
constexpr int kConcurrentExtraCap = 8;
constexpr int kActorCap = 32;
struct Factors {
    float vitality = 1.0f;
    float damage = 1.0f;
    float armor = 1.0f;
    float ai = 0.0f;
};

// Fixed twentieths keep mixed-party credit weights exact. The main
// human is the unchanged baseline; each additional human weighs four bots.
inline int PartyAllyUnits(int humans, int bots) {
    const int human_allies = std::max(1, std::min(64, humans)) - 1;
    const int bot_allies = std::max(0, std::min(64, bots));
    return std::min(63 * 20, human_allies * 28 + bot_allies * 7);
}

inline float EffectivePartySize(int humans, int bots) {
    return 1.0f + float(PartyAllyUnits(humans, bots)) / 20.0f;
}

inline float ExtraPlayersForParty(int humans, int bots) {
    const float allies = float(PartyAllyUnits(humans, bots)) / 20.0f;
    return allies <= 3.0f ? allies : 3.0f + std::sqrt(allies - 3.0f);
}
}  // namespace CampaignDifficulty
