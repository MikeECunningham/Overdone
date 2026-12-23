// SPDX-License-Identifier: Apache-2.0
#include <Game/savefile.h>
#include <tut/tut.hpp>

namespace tut {
struct savefile_data {};
typedef test_group<savefile_data> savefile_group;
typedef savefile_group::object savefile_object;
savefile_group savefile_tests("campaign save handles");

template <>
template <>
void savefile_object::test<1>() {
    set_test_name("campaign and level handles survive subsequent save lookups");
    SaveFile file{};
    SavedLevel& campaign = file.GetSave("story", "linear_campaign", "");
    SavedLevel& intro = file.GetSave("story", "linear_campaign", "intro");
    for (int i = 0; i < 256; ++i) {
        file.GetSavedLevelDeprecated("zone" + std::to_string(i));
    }
    file.GetSave("", "global", "");
    ensure(&file.GetSaveIndex(0) == &campaign);
    ensure(&file.GetSaveIndex(1) == &intro);
    campaign.SetValue("last_level_played", "intro");
    intro.SetValue("level_played", "true");
    ensure_equals(file.GetSave("story", "linear_campaign", "").GetValue("last_level_played"), "intro");
    ensure_equals(file.GetSave("story", "linear_campaign", "intro").GetValue("level_played"), "true");
}
}  // namespace tut
