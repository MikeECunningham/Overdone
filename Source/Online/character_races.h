// Playable bodies shared by progression and competitive traits. Apache-2.0.
#pragma once

namespace CharacterRaces {
// Indices are stored in progression saves and in PvP rulesets.
enum Tier { Mouse, Rabbit, Cat, Dog, Wolf, Count };
struct Race {
    const char* name;
    const char* species;
    const char* character;
};
constexpr Race races[] = {
    {"Mouse", "rat", "Data/Characters/rat.xml"},
    {"Rabbit", "rabbit", "Data/Characters/turner.xml"},
    {"Cat", "cat", "Data/Characters/male_cat.xml"},
    {"Dog", "dog", "Data/Characters/dog_soldier.xml"},
    {"Wolf", "wolf", "Data/Characters/male_wolf.xml"}
};
static_assert(sizeof(races) / sizeof(races[0]) == Count, "Missing race definition");
}  // namespace CharacterRaces
