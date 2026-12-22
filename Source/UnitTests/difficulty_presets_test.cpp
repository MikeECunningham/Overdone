#include <Online/difficulty_director.h>
#include <Internal/insane_controls.h>
#include <Internal/config.h>
#include <tut/tut.hpp>

namespace tut {
struct difficulty_presets_data {};
typedef test_group<difficulty_presets_data> difficulty_presets_group;
difficulty_presets_group difficulty_presets_tests("DifficultyPresets");
typedef difficulty_presets_group::object difficulty_test;

template<> template<> void difficulty_test::test<1>() {
    set_test_name("four presets remain separate from optional scaling");
    Config settings;
    const auto names = settings.GetDifficultyPresets();
    ensure_equals(names.size(), size_t(4));
    ensure_equals(names[3], std::string("Insane"));
    settings.SetDifficultyPreset("Insane");
    ensure(settings["insane_ai"].toBool());
    ensure_equals(settings.GetDifficultyPreset(), std::string("Insane"));
    ensure_equals(settings.GetClosestDifficulty(), std::string("Insane"));
    settings.GetRef("global_time_scale_mult") = 0.9f;
    ensure_equals(settings.GetClosestDifficulty(), std::string("Casual"));
    ensure_equals(names[2], std::string("Expert"));
    settings.SetDifficultyPreset("Nightmare");
    ensure_equals(settings["game_difficulty"].toNumber<float>(), 1.0f);
    ensure_equals(settings["global_time_scale_mult"].toNumber<float>(), 1.0f);
    ensure_equals(settings.GetDifficultyPreset(), std::string("Expert"));
    ensure_equals(settings.GetClosestDifficulty(), std::string("Expert"));
    ensure("legacy Nightmare selects scaling", settings["difficulty_scaling"].toBool());
    ensure("legacy Nightmare retains its AI choice", settings["campaign_ai_scaling"].toBool());
    settings.SetDifficultyPreset("Expert");
    ensure("base preset selection preserves independent AI settings", settings["campaign_ai_scaling"].toBool());
    ensure_equals(settings.GetDifficultyPreset(), std::string("Expert"));
    ensure_equals(settings.GetClosestDifficulty(), std::string("Expert"));
}

template<> template<> void difficulty_test::test<2>() {
    set_test_name("base settings preserve original preset classification");
    Config settings;
    settings.SetDifficultyPreset("Nightmare");
    settings.SetDifficultyPreset("Casual");
    ensure("Casual defaults to manual ledge grab", !settings["auto_ledge_grab"].toBool());
    ensure_equals(settings["game_difficulty"].toNumber<float>(), 0.0f);
    ensure_equals(settings["global_time_scale_mult"].toNumber<float>(), 0.8f);
    ensure_equals(settings.GetDifficultyPreset(), std::string("Casual"));
    settings.SetDifficultyPreset("Hardcore");
    ensure("Hardcore defaults to manual ledge grab", !settings["auto_ledge_grab"].toBool());
    ensure_equals(settings["game_difficulty"].toNumber<float>(), 0.5f);
    ensure_equals(settings.GetDifficultyPreset(), std::string("Hardcore"));
    settings.GetRef("auto_ledge_grab") = true;
    settings.SetDifficultyPreset("Expert", false);
    ensure("match presets preserve local assist", settings["auto_ledge_grab"].toBool());
    ensure_equals(settings.GetDifficultyPreset(false), std::string("Expert"));
    for (const char* key : {"tutorials", "auto_ledge_grab"}) {
        settings.SetDifficultyPreset("Nightmare");
        settings.GetRef(key) = true;
        ensure_equals(settings.GetDifficultyPreset(), std::string("Custom"));
        ensure_equals(settings.GetClosestDifficulty(), std::string("Expert"));
    }
    settings.SetDifficultyPreset("Nightmare");
    settings.GetRef("game_difficulty") = 0.75f;
    ensure_equals(settings.GetClosestDifficulty(), std::string("Hardcore"));
}

template<> template<> void difficulty_test::test<3>() {
    set_test_name("stat and reinforcement preferences remain independent of AI scaling");
    Config settings;
    settings.GetRef("campaign_mp_scaling") = false;
    settings.SetDifficultyPreset("Nightmare");
    ensure("choosing AI does not opt in to stat scaling", !settings["campaign_mp_scaling"].toBool());
    ensure_equals(settings.GetDifficultyPreset(), std::string("Expert"));
    settings.GetRef("campaign_mp_scaling") = true;
    settings.SetDifficultyPreset("Expert");
    ensure("choosing Expert retains stat scaling", settings["campaign_mp_scaling"].toBool());
}

template <>
template <>
void difficulty_test::test<4>() {
    set_test_name("AI drills are independent capped purchases, saved alongside ordinary upgrades");
    using namespace DifficultyDirector;
    CampaignDifficulty::Sample sample;
    sample.stats = sample.weapons = sample.armor = true;
    const int classic = Options(sample);
    sample.ai = true;
    const int all = Options(sample);
    const int training = all & ~classic;
    ensure_equals(training, (1 << Training) | (31 << Judgment));
    for (int i = Judgment; i < OptionCount; ++i) {
        for (int credits = 0; credits <= 8; ++credits) {
            const auto plan = Buy(credits, 1 << i, 5);
            ensure_equals(Rank(plan, Option(i)), std::min(credits, DrillLimit));
            ensure_equals(Cost(plan), std::min(credits, DrillLimit));
            ensure(ValidDrills(Drills(plan)));
            ensure_equals(FromWords(0, Drills(plan)), plan);
        }
        ensure(!ValidDrills(6 << (3 * (i - Judgment))));
    }
    ensure(!ValidDrills(32768));
    ensure_equals(Cost(Buy(40, 31 << Judgment, 5)), 25);
    for (int seed = 0; seed < 512; ++seed) {
        int budget = seed % 61;
        auto plan = Buy(budget, all, seed);
        ensure(plan >= 0 && Cost(plan) <= budget);
        ensure_equals(Drills(Buy(budget, classic, seed)), uint16_t(0));
        for (int i = 0; i < OptionCount; ++i) ensure(Rank(plan, Option(i)) <= limits[i]);
    }
    ensure(InsaneControls::Contains("insane_ai") && InsaneControls::IsScale("aio_feints"));
    ensure(!InsaneControls::Contains("aio_debug_log") && !InsaneControls::Contains("aio_test_aware"));
}
}
