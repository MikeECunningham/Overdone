// Host-owned per-mode settings declared by active mods. Apache-2.0.
#include <Online/online.h>
#include <Online/pvp_settings.h>
#include <Internal/modloading.h>
#include <Internal/config.h>
#include <JSON/json.h>
#include <random>

namespace {
// Levels work in every play mode. Scaling and shop intermissions need co-op rules.
bool BlockCoopSetting(const Online& net, const std::string& key) {
    if (net.IsCampaignPlayMode() || net.IsSurvivalMode() || net.LobbyMode() == "com-wolfire-arena") return false;
    if (key.find('.') != std::string::npos)
        return key.find("og-online-scaling.") == 0 || key.find("og-online-progression.") == 0;
    return key == "progression_shop" || key == "progression_shared" || key == "progression_timer" ||
           key.find("progression_shop_") == 0 || key.find("challenge_") == 0;
}
const ModInstance::LobbySetting* FindModeSetting(const std::string& stored_key, int* team_id = nullptr) {
    if (stored_key.compare(0,4,"pvp.") == 0) return PvPRules::Find(stored_key);
    const size_t separator = stored_key.find('@');
    int team = 0;
    if (separator != std::string::npos) {
        const std::string suffix = stored_key.substr(separator + 1);
        if (suffix.empty() || suffix.size() > 4 || suffix[0] == '0' ||
            suffix.find_first_not_of("0123456789") != std::string::npos) return nullptr;
        team = std::stoi(suffix);
        if (team > static_cast<int>(LobbyAuthority::kMaxSlots)) return nullptr;
    }
    if (team_id) *team_id = team;
    // Built-in rules use the same host validation, snapshots and saves as
    // mode settings and are available even without a mod provider.
    static const ModInstance::LobbySetting builtins[] = {
        {"teammate_revival", "Teammate revival", "", "", "", "", {"Mode default", "Manual", "Auto after combat", "Off"}, 4, 0},
        {"shared_vision", "Shared vision", "", "", "", "", {"Off", "On"}, 2, 1},
        {"unseen_chokeholds", "Unseen player chokeholds", "", "", "", "", {"Off", "On"}, 2, 0}};
    for (const auto& rule : builtins)
        if (stored_key == rule.key) return &rule;
    for (const auto* mod : ModLoading::Instance().GetMods()) {
        if (!mod->IsActive()) continue;
        for (const auto& option : mod->session.lobby_settings)
            if (stored_key.compare(0, separator, option.key) == 0 && (option.placement == "team") == (team != 0)) return &option;
    }
    return nullptr;
}
// Original preferences provide initial values only. Once edited, a rate
// belongs to the mode and travels with the host's variant and save.
int InitialChoice(const std::string& key, int fallback) {
    if (key == "challenge_party" && !config["campaign_mp_scaling"].toBool()) return 0;
    if (key == "challenge_armor" && !config["campaign_armor_scaling"].toBool()) return 0;
    if (key == "challenge_weapons" && !config["campaign_weapon_scaling"].toBool()) return 0;
    if (key == "challenge_ai") return config["campaign_ai_scaling"].toBool() ? std::max(0, std::min(4, config["campaign_ai_scaling_rate"].toNumber<int>())) : 0;
    return fallback;
}
bool ValidChoice(const ModInstance::LobbySetting* setting, int value, const std::string& mode) {
    return setting && value >= 0 && (setting->IsSeed() || static_cast<size_t>(value) < setting->ChoiceCount(Online::IsSurvival(mode)));
}
}

int Online::NewLobbySeed(int previous) {
    static std::mt19937 generator(std::random_device{}());
    const int seed = std::uniform_int_distribution<int>()(generator);
    return seed == previous ? seed ^ 1 : seed;
}

bool Online::RollSurvivalSeed() {
    if (!IsHosting() || !IsSurvivalMode() || !ModeSetting(kRerollWaves)) return false;
    mode_settings_[ModeSettingsKey()]["survival_seed"] = NewLobbySeed(ModeSetting("survival_seed"));
    return true;
}

void Online::InitializeLobbySeeds() {
    for (const auto* mod : ModLoading::Instance().GetMods()) {
        if (!mod->IsActive()) continue;
        for (const auto& option : mod->session.lobby_settings) {
            if (!option.IsSeed() || !ModeSettingAvailable(option.modes)) continue;
            auto& settings = mode_settings_[ModeSettingsKey()];
            if (!settings.count(option.key)) settings.emplace(option.key, NewLobbySeed(-1));
        }
    }
}

bool Online::IsCampaignPlayMode() const {
    return !LobbyCampaign().empty() && LobbyMode() != "com-wolfire-arena" &&
        LobbyMode() != "sandbox" && LobbyCampaign() != "com-wolfire-sandbox-levels" && !LobbyBuild();
}

std::string Online::ModeSettingsKey() const { return lobby_build_ ? "build" : lobby_mode_; }
bool Online::ModeSettingAvailable(const std::string& modes) const {
    if (lobby_build_ || lobby_mode_.empty()) return false;
    if (modes.empty()) return true;
    if (IsCompetitive()) {
        const auto list = "," + modes + ",";
        return list.find(",pvp,") != std::string::npos || list.find("," + lobby_mode_ + ",") != std::string::npos;
    }
    if (IsSurvivalMode()) {
        const auto list = "," + modes + ",";
        return list.find(",survival,") != std::string::npos ||
               list.find(lobby_mode_ == "survival" ? ",survival_waves," : ",wolfire_survivors,") != std::string::npos;
    }
    const char* type = IsCTF() ? "ctf" : IsDeathmatch()                   ? "deathmatch"
                                     : lobby_mode_ == "com-wolfire-arena" ? "arena"
                                     : IsCampaignPlayMode()               ? "campaign"
                                                                          : "sandbox";
    // Compare whole comma-separated tokens, also for custom campaign IDs.
    return ("," + modes + ",").find("," + std::string(type) + ",") != std::string::npos;
}
Json::Value Online::LobbyModeSettings() const {
    Json::Value modes(Json::objectValue);
    for (const auto& mode : mode_settings_)
        for (const auto& entry : mode.second)
            if (ValidChoice(FindModeSetting(entry.first), entry.second, mode.first)) modes[mode.first][entry.first] = entry.second;
    for (const auto& entry : lobby_variants_) {
        if (entry.second.name.empty()) continue;
        modes[entry.first]["@variant"] = entry.second.name;
        if (!entry.second.description.empty()) modes[entry.first]["@description"] = entry.second.description;
    }
    return modes;
}
bool Online::ReceiveLobbyModeSettings(const Json::Value& modes, bool validate_only) {
    if (!modes.isObject() || modes.size() > 128) return false;
    decltype(mode_settings_) incoming;
    decltype(lobby_variants_) variants;
    for (const auto& mode : modes.getMemberNames()) {
        const auto& prefs = modes[mode];
        if (mode.empty() || mode.size() > 256 || !prefs.isObject() || prefs.size() > 1024) return false;
        for (const auto& key : prefs.getMemberNames()) {
            if (key == "@variant") {
                if (!prefs[key].isString() || prefs[key].asString().size() > 64) return false;
                variants[mode].name = prefs[key].asString();
                continue;
            }
            if (key == "@description") {
                if (!prefs.isMember("@variant") || !prefs[key].isString() || prefs[key].asString().size() > 512 ||
                    prefs[key].asString().find(char(0)) != std::string::npos) return false;
                variants[mode].description = prefs[key].asString();
                continue;
            }
            const auto* option = FindModeSetting(key);
            if (key.compare(0,4,"pvp.")==0 && (!option || option->modes != mode)) return false;
            const auto& value = prefs[key];
            if (!value.isInt() || !ValidChoice(option, value.asInt(), mode)) return false;
            incoming[mode][key] = value.asInt();
        }
    }
    if (!validate_only) { mode_settings_.swap(incoming); lobby_variants_.swap(variants); }
    return true;
}
int Online::ModeSetting(const std::string& key) const {
    // Derived for scripts. A variant cannot turn a wave match into a stream.
    if (key == "og-online-survival.continuous") return lobby_mode_ == "wolfire_survivors";
    if (BlockCoopSetting(*this, key)) return 0;
    int team = 0;
    const auto* option = FindModeSetting(key, &team);
    if (!option) return 0;
    if (key == "progression" && (lobby_mode_.empty() || lobby_build_)) return 0;
    if (key == "progression_shop_anytime" && lobby_mode_ == "wolfire_survivors") return 1;
    const bool optional = key == "progression" && !IsCampaignPlayMode() && !IsSurvivalMode() && lobby_mode_ != "com-wolfire-arena";
    const int fallback = optional ? 0 : team && !(team % 2) && option->even_team_default >= 0 ? option->even_team_default
                                                                                              : InitialChoice(key, option->default_value);
    const auto mode = mode_settings_.find(ModeSettingsKey());
    if (mode == mode_settings_.end()) return fallback;
    const auto setting = mode->second.find(key);
    if (setting == mode->second.end() || !ValidChoice(option, setting->second, mode->first)) return fallback;
    return setting->second;
}
bool Online::SetModeSetting(const std::string& key, int value, PlayerID actor) {
    if (BlockCoopSetting(*this, key)) return false;
    actor = ResolveLobbyActor(actor);
    const auto* option = FindModeSetting(key);
    if ((!IsActive() && !SinglePlayerSetup()) || LobbyMigrationBusy() || !IsLobbyHost(actor) || !ValidChoice(option, value, ModeSettingsKey()) ||
        !ModeSettingAvailable(option->modes) || (!LobbyWaiting() && !SinglePlayerSetup() && !option->live)) return false;
    if (IsClient()) {
        Json::Value request; request["action"] = "mode_setting"; request["actor"] = actor;
        request["key"] = key; request["value"] = value;
        SubmitLobbyRequest(Json::FastWriter().write(request)); return true;
    }
    if (ModeSetting(key) == value && key != "og-online-deathmatch.ffa" && key != "pvp.deathmatch.teams") return true;
    if (option->placement == "difficulty") BeforeChallengeRateChange();
    auto& settings = mode_settings_[ModeSettingsKey()];
    if (key=="pvp.deathmatch.teams") settings.erase("og-online-deathmatch.ffa");
    if (key=="og-online-deathmatch.ffa") settings.erase("pvp.deathmatch.teams");
    settings[key] = value;
    lobby_variants_[ModeSettingsKey()] = {"Custom", ""};
    BroadcastLobby(); return true;
}
