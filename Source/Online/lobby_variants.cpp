// Local, host-authored variants. A session carries the chosen values and name,
// never a path into another machine's variant library.
#include <Online/pvp_settings.h>
#include <Online/online.h>
#include <Online/weapon_categories.h>
#include <Compat/fileio.h>
#include <Internal/filesystem.h>
#include <JSON/json.h>
#include <tinyxml.h>
#include <algorithm>
#include <cstdio>
#include <cctype>
#ifdef _WIN32
#include <Windows.h>
#else
#include <sys/stat.h>
#endif

namespace PvPRules {
namespace {
using std::string;
struct Preset {
    string name;
    string description;
    Options settings;
};
using Presets = std::vector<Preset>;
Online* Net() { return Online::Instance(); }
string Mode() { return Net()->ModeSettingsKey(); }
bool Editable() { return (Net()->SinglePlayerSetup() || (Net()->IsHosting() && Net()->LobbyWaiting())) && !Net()->LobbyMigrationBusy() &&
                         Net()->IsLobbyHost(Net()->LocalLobbyLeaderPlayerID()) && !Mode().empty(); }
bool ValidName(const string& name) {
    return !name.empty() && name != "Custom" && name.size() <= 64 && name.front() != ' ' && name.back() != ' ' &&
           std::none_of(name.begin(), name.end(), [](unsigned char c) { return c < 32 || c == 127; });
}
int Category(const string& id) {
    int i = 0;
    for (const auto& c : WeaponCategories::Catalog()) {
        ++i;
        if (c.id == id) return i;
    }
    return 0;
}
Presets Defaults(const string& mode) {
    static const std::map<string, string> summaries = {
        {"deathmatch", "Score for your team by defeating enemies. Reach the score limit to win."},
        {"team_deathmatch", "Work together to reach the team kill limit."},
        {"ctf", "Defend your flag and bring enemy flags back to your base. Your flag can be away when you score."},
        {"blade", "Pick up the Heavenly Blade and keep it in your hands to earn points over time."},
        {"hill", "Hold the hill without enemies inside to score. Follow the hill as it moves."},
        {"juggernaut", "Defeat the Big Bad Wolf to become the next one. Score by hunting the other players."},
        {"infection", "Survive the outbreak or join the infected. Each human the infected kill changes sides."},
        {"vip", "Protect your team's VIP while hunting the enemy VIP."},
        {"territories", "Stand in a zone to claim it. Keep enemy teams out and hold territories to earn points."},
        {"assault", "Carry your team's blade to an enemy pedestal, plant it and defend it until it detonates."},
        {"wolfire_survivors", "Survive continuous arrivals and timed bosses while upgrading on the move."},
        {"survival", "Fight off waves of enemies with a break between batteries."},
        {"build", "Edit the chosen map and save a new build under its original map."},
        {"freeplay", "Explore the level together without a competitive objective."},
        {"sandbox", "Play the selected sandbox level with its usual rules."},
        {"com-wolfire-arena", "Fight through arena matches using the standard arena rules."}};
    auto summary = summaries.find(mode);
    Presets result{{Title(mode), summary == summaries.end() ? "Play this campaign with its standard rules." : summary->second, {}}};
    auto offer = [&](string name, string description, Options values) {
        Options raw;
        for (const auto& pair : values) {
            if (pair.first.find("og-online-") == 0)
                raw[pair.first] = pair.second;
            else {
                const int i = Index(mode, pair.first, pair.second);
                if (i >= 0) raw["pvp." + mode + "." + pair.first] = i;
            }
        }
        result.push_back({name, description, std::move(raw)});
    };
    if (mode == "deathmatch") {
        offer("Free for all", "Everyone fights alone. The first player to reach the score limit wins.", {{"teams", 1}});
        offer("Blades only", "Everyone starts with a sword. Weapon pickups are disabled.", {{"base.weapon1", Category("sword")}, {"base.pickup", 0}});
        offer("Last life", "One life per round with extra bone health. Make it count.", {{"og-online-deathmatch.lives", 1}, {"og-online-deathmatch.rounds", 1}, {"base.bone", 150}});
        offer("Shadow deathmatch", "Move under light camouflage. Recognition takes two seconds and assassinations earn a three-point bonus.", {{"base.camo", 1}, {"assassination_kill", 3}, {"base.recognition", 2000}});
    } else if (mode == "ctf") {
        result.front().name = "Multi-flag";
        offer("One flag", "Take turns attacking and defending a single flag.", {{"og-online-ctf.asymmetric", 1}, {"og-online-ctf.rounds", 1}});
        offer("Tank", "Flag carriers have triple health and move at 70% speed. Give them an escort.", {{"carrier.bone", 300}, {"carrier.bleed", 300}, {"carrier.speed", 70}});
        offer("Attrition", "Respawns take 30 seconds. Capture a flag to bring your teammates back early.", {{"respawn", 30}, {"respawn_cap", 1}});
        offer("Hardcore", "Your flag must be home to score. Enemy flag carriers have no automatic marker.", {{"home_to_score", 1}, {"og-online-ctf.enemy_marker", 0}});
    } else if (mode == "blade") {
        offer("Lone swordsman", "Fight alone for possession of the blade. Every second in your hands counts.", {{"teams", 1}});
        offer("Weakest link", "Your lowest-scoring teammate sets your team score. Pass the blade around.", {{"scoring", 1}});
        offer("Fleet of foot", "The blade gives its bearer 50% more speed and a stronger jump.", {{"carrier.speed", 150}, {"carrier.jump", 125}});
    } else if (mode == "hill") {
        offer("Open hill", "Every player in the hill earns points, even when the hill is contested. No teams.", {{"teams", 1}, {"hill_points", 1}, {"uncontested", 0}, {"scoring", 0}});
        offer("Fortress", "The hill stays put. Occupants have twice their normal health.", {{"move_time", 0}, {"hill.bone", 200}, {"hill.bleed", 200}});
        offer("Roaming hill", "The hill moves to a random location every 30 seconds.", {{"move_time", 30}, {"random_order", 1}});
    } else if (mode == "juggernaut") {
        offer("Mad Dash", "As the Big Bad Wolf, race to goal zones for three points each.", {{"goals", 1}, {"arrival", 3}, {"carrier_kill", 0}, {"juggernaut.speed", 125}});
        offer("Night Wolf", "The Big Bad Wolf trades durability for speed, camouflage and a hidden location.", {{"juggernaut.speed", 175}, {"juggernaut.bone", 100}, {"juggernaut.camo", 2}, {"juggernaut.waypoint", 0}, {"markers_enemy_role", 0}});
    } else if (mode == "infection") {
        offer("Defection", "All teams convert defeated enemies. The last member of each team cannot be converted.", {{"symmetric", 1}, {"base.convert", 1}, {"last.convertible", 0}});
        offer("Flu d'etat", "Convert every opposing player to win. Even the last member can switch sides. No kill score or time limit.", {{"symmetric", 1}, {"base.convert", 1}, {"last.convertible", 1}, {"conversion_win", 1}, {"human_kill", 0}, {"zombie_kill", 0}, {"last_bonus", 0}, {"suicide", 0}, {"betrayal", 0}, {"time", 0}});
        offer("Tug of Gore", "Two teams fight to convert each other. Kills bring allies back and the last member holds the line.", {{"symmetric", 1}, {"base.convert", 1}, {"last.convertible", 0}, {"teams", 2}, {"assist", 1}, {"respawn_kill", 1}});
        offer("Alpha zombie", "The original infected are faster, hit harder and have extra bone health.", {{"alpha.bone", 250}, {"alpha.damage", 150}, {"alpha.speed", 140}});
        offer("Hide and seek", "Camouflaged humans are harder to spot. Infected players remain visible.", {{"base.camo", 2}, {"zombie.camo", 0}, {"base.recognition_mult", 175}});
        offer("Last knife", "Humans start with a throwing knife. Nobody can pick up replacements.", {{"base.weapon0", Category("throwing_knife")}, {"base.pickup", 0}, {"zombie.weapon0", 0}});
    } else if (mode == "vip") {
        offer("One VIP", "One team escorts a VIP while the other hunts them. Switch sides next round.", {{"asymmetric", 1}, {"rounds", 2}});
        offer("Escort", "Guide your VIP to each destination for two points. The goal moves on arrival.", {{"goals", 1}, {"arrival", 2}, {"move_time", -1}});
        offer("Honor guard", "Stay within eight metres of your VIP for extra speed and damage.", {{"influence", 8}, {"proximity.damage", 150}, {"proximity.speed", 125}});
    } else if (mode == "territories") {
        offer("Siege", "Attackers have five minutes to take the defended territories. Captures lock for the round.", {{"asymmetric", 1}, {"rounds", 2}, {"time", 300}, {"hold_points", 0}, {"lock", 1}, {"limit", 3}});
        offer("Land grab", "Race to claim three territories. Each capture locks the zone for the rest of the round.", {{"lock", 1}, {"hold_points", 0}, {"limit", 3}});
        offer("Domination", "Earn two points per tick for each territory you control. Reach 250 to win.", {{"hold_points", 2}, {"limit", 250}});
    } else if (mode == "assault") {
        offer("Neutral blade", "All teams compete for one blade. Plant it at an enemy base and protect it.", {{"bomb_mode", 2}});
        offer("One-sided assault", "One team defends while attackers carry their blades to its base. Swap roles next round.", {{"bomb_mode", 1}, {"rounds", 2}, {"time", 300}});
        offer("Flash point", "Plant in one second. Defenders have a five-second fuse and need two seconds to disarm.", {{"arm_time", 1}, {"fuse", 5}, {"disarm_time", 2}});
    }
    return result;
}

// Older session saves and scripts identify built-ins by their display name.
string PresetName(const string& mode, const string& name) {
    if ((mode == "deathmatch" && name == "Slayer") ||
        (mode == "team_deathmatch" && name == "Team Slayer") ||
        (mode == "juggernaut" && name == "Juggernaut")) return Title(mode);
    if (mode == "deathmatch" && name == "Shadow slayer") return "Shadow deathmatch";
    if (mode == "juggernaut" && name == "Ninjanaut") return "Night Wolf";
    return name;
}

bool Reserved(const Presets& presets, const string& name) {
    auto same = [&](const string& candidate) {
        return candidate.size() == name.size() && std::equal(candidate.begin(), candidate.end(), name.begin(),
                                                             [](unsigned char a, unsigned char b) { return std::tolower(a) == std::tolower(b); });
    };
    return same("Custom") || std::any_of(presets.begin(), presets.end(), [&](const Preset& p) { return same(p.name); });
}

string File() { return GetWritePath(CoreGameModID) + "Data/rulesets.json"; }
Json::Value library(Json::objectValue);
bool loaded = false, writable = true;
void Load() {
    if (loaded) return;
    loaded = true;
    FILE* f = my_fopen(File().c_str(), "rb");
    if (!f) return;
    string data;
    char buf[8192];
    size_t n;
    while ((n = fread(buf, 1, sizeof(buf), f)) > 0) data.append(buf, n);
    bool ok = !ferror(f);
    fclose(f);
    Json::Value value;
    if (!ok || !Json::Reader().parse(data, value, false) || !value.isObject()) {
        writable = false;
        return;
    }
    for (const auto& group : value)
        if (!group.isObject()) {
            writable = false;
            return;
        }
    // Preserve custom continuous presets, including descriptions, seed
    // policy and difficulty. Do not write the library until the user edits it.
    if (value.isMember("survival")) {
        auto& waves = value["survival"];
        for (const auto& name : waves.getMemberNames()) {
            if (!waves[name].isObject() || waves[name].removeMember("og-online-survival.continuous") != 1) continue;
            auto& stream = value["wolfire_survivors"];
            auto dest = name;
            for (int n = 1; stream.isMember(dest) || Reserved(Defaults("wolfire_survivors"), dest); ++n) {
                dest = name + " (import " + std::to_string(n) + ")";
                if (dest.size() > 64) dest = "Imported Survivors " + std::to_string(n);
            }
            stream[dest] = waves.removeMember(name);
        }
    }
    // A user preset could already have one of the new built-in names.
    for (const auto* mode : {"deathmatch", "team_deathmatch", "juggernaut"}) {
        if (!value.isMember(mode)) continue;
        auto& group = value[mode];
        const auto presets = Defaults(mode);
        for (const auto& name : group.getMemberNames()) {
            if (!ValidName(name) || !Reserved(presets, name)) continue;
            string renamed = name + " (custom)";
            for (int n = 2; group.isMember(renamed); ++n) renamed = name + " (custom " + std::to_string(n) + ")";
            group[renamed] = group.removeMember(name);
        }
    }
    library.swap(value);
}
bool Store(Json::Value value) {
    string path = File(), tmp = path + ".tmp", data = Json::FastWriter().write(value);
    if (!writable) return false;
    CreateParentDirs(path);
    FILE* f = my_fopen(tmp.c_str(), "wb");
    if (!f) return false;
    bool ok = fwrite(data.data(), 1, data.size(), f) == data.size();
    if (fclose(f) != 0 || !ok || movefile(tmp.c_str(), path.c_str()) != 0) {
        deletefile(tmp.c_str());
        return false;
    }
    library.swap(value);
    return true;
}
void Select(const string& name) {
    // Only the active custom description travels to other peers or a
    // session save. Never copy the host's variant library to a guest.
    Net()->lobby_variants_[Mode()] = {name, IsCustom(name) ? Description(Mode(), name) : ""};
    Net()->BroadcastLobby();
}
}  // namespace

int BuiltinCount(const string& id) {
    return int(Defaults(id.empty() ? Mode() : id).size());
}

std::vector<string> Variants(const string& id) {
    string mode = id.empty() ? Mode() : id;
    std::vector<string> names;
    const auto presets = Defaults(mode);
    for (const auto& entry : presets) names.push_back(entry.name);
    if (Net()->IsHosting() || Net()->SinglePlayerSetup()) {
        Load();
        if (library.isMember(mode))
            for (auto name : library[mode].getMemberNames())
                if (ValidName(name) && !Reserved(presets, name)) names.push_back(name);
    }
    return names;
}
string Description(const string& id, const string& requested) {
    const string mode = id.empty() ? Mode() : id;
    const string name = PresetName(mode, requested);
    for (const auto& preset : Defaults(mode))
        if (preset.name == name) return preset.description;
    if (Net()->IsHosting() || Net()->SinglePlayerSetup()) {
        Load();
        if (library.isMember(mode) && library[mode].isMember(name)) {
            const auto& saved = library[mode][name];
            if (saved.isObject() && saved["@description"].isString()) {
                const auto text = saved["@description"].asString();
                if (text.size() <= 512 && text.find(char(0)) == string::npos) return text;
            }
            return "";
        }
    }
    const auto& variants = Net()->lobby_variants_;
    auto selected = variants.find(mode);
    return selected != variants.end() && selected->second.name == name ? selected->second.description : "";
}
string Selected() {
    auto& chosen = Net()->lobby_variants_;
    auto it = chosen.find(Mode());
    if (it != chosen.end()) return PresetName(Mode(), it->second.name);
    return Mode() == "ctf" ? "Multi-flag" : Title(Mode());
}
bool IsCustom(const string& name) {
    Load();
    return library.isMember(Mode()) && library[Mode()].isMember(name) && ValidName(name) && !Reserved(Defaults(Mode()), name);
}
bool Apply(const string& requested) {
    if (!Editable()) return false;
    const auto mode = Mode();
    const string name = PresetName(mode, requested);
    if (IsCustom(name)) {
        Json::Value group;
        auto settings = library[mode][name];
        if (!settings.isObject() || settings.isMember("@variant")) return false;
        Json::Value match(Json::objectValue);
        if (settings.isMember("@match")) match = settings.removeMember("@match");
        settings.removeMember("@description");
        group[mode] = settings;
        if (!Net()->ReceiveLobbyModeSettings(group, true)) return false;
        Options next;
        for (auto key : settings.getMemberNames()) next[key] = settings[key].asInt();
        if (!IsMode(mode) && !RestoreMatchOptions(match)) return false;
        Net()->mode_settings_[mode].swap(next);
    } else {
        const auto presets = Defaults(mode);
        auto preset = std::find_if(presets.begin(), presets.end(), [&](const auto& e) { return e.name == name; });
        if (preset == presets.end()) return false;
        Net()->mode_settings_[mode] = preset->settings;
    }
    Net()->InitializeLobbySeeds();
    Select(name);
    return true;
}
bool Save(const string& name) {
    return SaveWithDescription(name, Description(Mode(), name));
}
bool SaveWithDescription(const string& name, const string& description) {
    if (!Editable() || !ValidName(name) || PresetName(Mode(), name) != name || Reserved(Defaults(Mode()), name) ||
        description.size() > 512 || description.find(char(0)) != string::npos) return false;
    Load();
    auto next = library;
    Json::Value options(Json::objectValue);
    for (const auto& setting : Net()->mode_settings_[Mode()]) options[setting.first] = setting.second;
    if (Net()->IsSurvivalMode()) options[Online::kRerollWaves] = Net()->ModeSetting(Online::kRerollWaves);
    if (!IsMode(Mode())) options["@match"] = CaptureMatchOptions();
    if (!description.empty()) options["@description"] = description;
    next[Mode()][name] = options;
    if (!Store(std::move(next))) return false;
    Select(name);
    return true;
}
bool Delete(const string& name) {
    return DeleteModeVariant(Mode(), name);
}

bool DeleteModeVariant(const string& mode, const string& name) {
    if (!Editable() || !ValidName(name) || Reserved(Defaults(mode), name)) return false;
    Load();
    if (!library.isMember(mode) || !library[mode].isMember(name)) return false;
    auto next = library;
    next[mode].removeMember(name);
    if (!Store(std::move(next))) return false;
    // Browsing a different mode must not apply it or reset its options.
    auto& variants = Net()->lobby_variants_;
    auto it = variants.find(mode);
    if (it != variants.end() && it->second.name == name) {
        it->second = {"Custom", ""};
        Net()->BroadcastLobby();
    }
    return true;
}

bool DeleteMapVariant(const string& path) {
    if (!Editable() || path.compare(0, 12, "Data/Levels/") || MapName(path).empty() ||
        path.find_first_of("\\:") != string::npos || path.find(char(0)) != string::npos) return false;
    const auto root = GetWritePath(CoreGameModID);
    if (root.empty()) return false;
    // Never resolve a game/mod search path, follow a linked folder, or
    // remove anything outside the host's local saved-level catalogue.
    for (size_t start = 0; start < path.size();) {
        const auto end = path.find('/', start);
        const auto part = path.substr(start, end - start);
        if (part.empty() || part == "." || part == "..") return false;
        const auto file = root + path.substr(0, end);
#ifdef _WIN32
        const auto attrs = GetFileAttributesW(UTF16fromUTF8(file).c_str());
        if (attrs == INVALID_FILE_ATTRIBUTES || (attrs & FILE_ATTRIBUTE_REPARSE_POINT) ||
            bool(attrs & FILE_ATTRIBUTE_DIRECTORY) != (end != string::npos)) return false;
#else
        struct stat info;
        if (lstat(file.c_str(), &info) != 0 || (end == string::npos ? !S_ISREG(info.st_mode) : !S_ISDIR(info.st_mode))) return false;
#endif
        if (end == string::npos) break;
        start = end + 1;
    }
    const auto levels = Online::SavedLevels();
    if (!std::binary_search(levels.begin(), levels.end(), path) || deletefile((root + path).c_str()) != 0) return false;
    ClearFileLookups();
    return true;
}

string MapName(const string& path) {
    const auto first = path.find_last_of("/\\") + 1;
    if (path.size() < first + 5 || path.substr(path.size() - 4) != ".xml") return "";
    return path.substr(first, path.size() - first - 4);
}
string MapParent(const string& path) {
    if (path.compare(0, 12, "Data/Levels/") || path.find("..") != string::npos || MapName(path).empty()) return "";
    return MapParentFile(GetWritePath(CoreGameModID) + path);
}
// The running level may have been mounted from a mod or a host transfer.
// Only the library lookup above is restricted to local, editable builds.
string MapParentFile(const string& file) {
    if (file.empty()) return "";
    FILE* f = my_fopen(file.c_str(), "rb");
    if (!f) return "";
    char buffer[8193];
    size_t n = fread(buffer, 1, sizeof(buffer) - 1, f);
    fclose(f);
    buffer[n] = 0;
    string data(buffer);
    auto start = data.find("<VariantOf>");
    if (start == string::npos) return "";
    auto end = data.find("</VariantOf>", start);
    if (end == string::npos) return "";
    TiXmlDocument doc;
    doc.Parse(data.substr(start, end + 12 - start).c_str());
    auto* element = doc.FirstChildElement("VariantOf");
    const string parent = element && element->GetText() ? element->GetText() : "";
    return parent.compare(0, 12, "Data/Levels/") == 0 && parent.find("..") == string::npos ? parent : "";
}
}  // namespace PvPRules
