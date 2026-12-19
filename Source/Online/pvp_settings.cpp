// One declaration drives option menus, network validation and gameplay values.
#include <Online/character_races.h>
#include <Online/pvp_settings.h>
#include <Online/online.h>
#include <Online/weapon_categories.h>
#include <algorithm>
#include <limits>
#include <numeric>

namespace PvPRules {
namespace {
using std::string;
using Values = std::vector<int>;
using Labels = std::vector<string>;
const std::map<string, string> names = {
    {"deathmatch", "Deathmatch"}, {"team_deathmatch", "Team Deathmatch"}, {"ctf", "Capture the Flag"}, {"blade", "Heavenly Blade"}, {"hill", "King of the Hill"}, {"juggernaut", "Big Bad Wolf"}, {"infection", "Infection"}, {"vip", "VIP"}, {"territories", "Territories"}, {"assault", "Assault"}};
const int inherit = std::numeric_limits<int>::min();
const Values percentages{0, 10, 25, 50, 60, 70, 75, 80, 85, 90, 95, 100, 105, 110, 115, 120, 125, 130, 140, 150, 175, 200, 250, 300, 400, 500, 1000};
const Values seconds{0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 12, 15, 20, 25, 30, 45, 60, 90, 120, 180, 300};
const Values points{-25, -10, -5, -4, -3, -2, -1, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 15, 20, 25, 50, 100};
const Values boolean{0, 1};
const Labels yesno{"No", "Yes"};
struct Schema {
    std::vector<Option> fields;
    std::map<string, size_t> index;
    std::map<string, Values> cooked;
    string mode;
    void Add(string key, string label, string path, Values values, int normal,
             Labels labels = {}, string help = "", string unit = "") {
        if (labels.empty())
            for (int v : values) labels.push_back(std::to_string(v) + unit);
        Option opt;
        opt.key = "pvp." + mode + "." + key;
        opt.label = label;
        opt.path = path;
        if (help.empty()) {
            static const std::map<string, string> hints = {
                {"time", "Set the length of each round. Objectives in progress can trigger sudden death."},
                {"rounds", "Play this many rounds before deciding the match."},
                {"respawn", "Wait this long after a defeat before returning to play."},
                {"growth", "Add this delay for every previous death in the current round."},
                {"respawn_kill", "Bring fallen teammates back when your team kills an opponent."},
                {"spawn_duration", "Apply respawn traits for this long after each deployment."},
                {"friendly_fire", "Let teammates injure each other. Betrayals use the mode’s scoring rules."},
                {"home_to_score", "Your team's flag must be at its base before an enemy flag scores."},
                {"return_time", "Time for one defender to recover a dropped flag. More defenders speed up recovery."},
                {"reset_time", "Return a loose objective to its starting point after this delay."},
                {"sudden_death", "Extend the clock while an objective is contested or in progress."},
                {"scoring", "Combine individual scores by sum, lowest member or highest member. Team control pays once per occupied hill."},
                {"limit", "Reach this score to win the round."},
                {"move_time", "Change the active destination on a timer or the selected event."},
                {"lock", "A captured territory cannot change hands again this round."},
                {"next_delay", "Wait this long before giving the next Big Bad Wolf their powers."},
                {"allies", "Everyone except the current Big Bad Wolf fights on the same side."},
                {"team_change", "Choose who can move players between teams and when."},
                {"influence", "Nearby teammates receive the VIP proximity traits within this distance."},
                {"bomb_mode", "Choose personal team blades, one defending team, or one shared blade."},
                {"reset_disarm", "Return a disarmed blade to its spawn instead of dropping it on the pedestal."},
                {"arm_time", "Stay on an enemy pedestal with the blade until it is planted."},
                {"fuse", "Defenders have this much time to disarm a planted blade."}};
            const auto hint = hints.find(key);
            if (hint != hints.end()) help = hint->second;
        }
        opt.description = help.empty() ? label + " for this ruleset." : help;
        opt.modes = mode;
        auto found = std::find(values.begin(), values.end(), normal);
        opt.default_value = found == values.end() ? 0 : int(found - values.begin());
        opt.choices = std::move(labels);
        opt.all_mode_choices = opt.choices.size();
        cooked[key] = std::move(values);
        index[key] = fields.size();
        fields.push_back(std::move(opt));
    }
    void Toggle(string key, string label, string path, int normal, string help = "") {
        Add(key, label, path, boolean, normal, yesno, help);
    }
    void Time(string key, string label, string path, int normal, string zero = "Instant", string help = "") {
        Add(key, label, path, seconds, normal, {}, help, " s");
        fields.back().choices.front() = zero;
    }
    void Traits(string layer, string group, Options defaults = {}) {
        const bool base = layer == "base";
        auto field = [&](string section, string key, string label, Values values, int normal, Labels labels = {}, string help = "", string unit = "%") {
            if (labels.empty())
                for (int v : values) labels.push_back(std::to_string(v) + unit);
            if (!base) {
                values.insert(values.begin(), inherit);
                labels.insert(labels.begin(), "Unchanged");
                normal = defaults.count(key) ? defaults[key] : inherit;
            }
            if (help.empty()) help = base ? "Starting value for every player." : "Unchanged keeps the value from the previous trait layer.";
            Add(layer + "." + key, label, group + "/" + section, std::move(values), normal, std::move(labels), help);
        };
        const string h = "Shields and health", w = "Weapons and damage", m = "Movement", v = "Vision", a = "Appearance";
        Values health(percentages.begin() + 1, percentages.end());
        const Values regen{0, 1, 2, 3, 5, 10, 15, 20, 25, 50, 100};
        field(h, "bone", "Bone health", health, 100, {}, "Higher values absorb more blunt damage. Changing roles preserves the fraction of health remaining.");
        field(h, "bone_regen", "Bone healing per second", regen, 0);
        field(h, "bleed", "Bleed health", health, 100, {}, "Higher values let a fighter sustain more blood loss.");
        field(h, "bleed_regen", "Bleed healing per second", regen, 0);
        field(h, "vampirism", "Vampirism", percentages, 0, {}, "Recover a share of the damage dealt to opponents.");
        field(h, "chokeable", "Can be chokeheld", {0, 1, 2}, 1, {"Never", "By unseen enemies", "Always"}, "By unseen enemies allows a rear grab only until you or a teammate sharing vision recognizes the attacker.");
        field(h, "assassinate", "Can be assassinated", boolean, 1, yesno, "Disable to allow a hold without a finishing attack.");
        field(h, "assassination", "Assassination vulnerability", percentages, 0);
        fields.back().choices[base ? 0 : 1] = "Instant kill";
        field(h, "convertible", "Can be converted", boolean, 1, yesno, "Allow an opponent to recruit this player on defeat in Infection.");
        field(h, "convert", "Can convert", boolean, 0, yesno, "In Infection, recruit defeated opponents who can be converted.");
        field(w, "damage", "Damage", percentages, 100);
        field(w, "choke_damage", "Unarmed choke damage", percentages, 100);
        field(w, "can_choke", "Can start chokeholds", boolean, 1, yesno);
        Labels slots{"Left hand", "Right hand", "Left belt", "Right belt"};
        for (int i = 0; i < 4; ++i) {
            Values ids{0};
            Labels labels{"None"};
            const auto& categories = WeaponCategories::Catalog();
            for (size_t j = 0; j < categories.size(); ++j) {
                const auto& c = categories[j];
                if (!c.shop || c.skins.empty() || (i >= 2 && !c.can_sheathe)) continue;
                labels.push_back(c.label);
                ids.push_back(int(j) + 1);
            }
            field(w, "weapon" + std::to_string(i), slots[i], ids, 0, labels, "Equip this slot when the layer becomes active. Two-handed equipment uses both hands.");
        }
        field(w, "pickup", "Weapon pickup", boolean, 1, yesno);
        field(w, "throw_speed", "Throw speed", percentages, 100);
        field(w, "throw_distance", "Throw targeting distance", percentages, 100);
        field(w, "regenerate", "Replace dropped weapons", boolean, 0, yesno, "Refill a free assigned slot 1.5 seconds after its weapon leaves your inventory.");
        field(m, "speed", "Movement speed", percentages, 100);
        field(m, "carry_speed", "Speed while holding an opponent", percentages, 100);
        field(m, "gravity", "Gravity", percentages, 100);
        field(m, "jump", "Jump strength", percentages, 100);
        field(m, "incline", "Uphill resistance", percentages, 100);
        field(m, "decline", "Downhill acceleration", percentages, 100);
        field(v, "see_all", "See all enemies", boolean, 0, yesno, "Track enemies even outside the normal field of view. Enable Mark seen enemies to show them.");
        field(v, "markers", "Mark seen enemies", boolean, 0, yesno,
              "Show waypoints over enemies you or your team have recognized. Sightings still count for chokeholds when this is off.");
        Values times{0, 100, 250, 500, 750, 1000, 1500, 2000, 3000, 5000, 10000, 15000, 30000};
        Labels durations{"Instant", "0.1 s", "0.25 s", "0.5 s", "0.75 s", "1 s", "1.5 s", "2 s", "3 s", "5 s", "10 s", "15 s", "30 s"};
        field(v, "recognition", "Recognition delay", times, 1500, durations, "Continuous sight required before an enemy is recognized.");
        times.push_back(-1);
        durations.push_back("Never");
        field(v, "memory", "Lost vision delay", times, 3000, durations, "How long an enemy stays recognized after leaving view.");
        field(v, "share", "Share sightings", boolean, 1, yesno, "Report confirmed enemies to teammates.");
        Values race_ids;
        Labels race_names;
        for (int i = 0; i < CharacterRaces::Count; ++i) {
            race_ids.push_back(i);
            race_names.push_back(CharacterRaces::races[i].name);
        }
        field(a, "race", "Race", race_ids, CharacterRaces::Rabbit, race_names,
              base ? "Choose the starting race for players and bots. Wolves cannot carry weapons."
                   : "Unchanged keeps the previous race. Wolves cannot carry weapons.");
        field(a, "camo", "Camouflage", {0, 1, 2}, 0, {"None", "Translucent", "Nearly invisible"});
        Values mult = percentages;
        mult.push_back(-1);
        Labels labels;
        for (int i : mult) labels.push_back(i < 0 ? "Never" : !i ? "Instant"
                                                                 : std::to_string(i) + "%");
        field(a, "recognition_mult", "Time to be recognized", mult, 100, labels, "Multiply an observer's recognition delay for this player.");
        field(a, "memory_mult", "Time to be forgotten", mult, 100, labels, "Multiply how long an observer remembers this player.");
        field(a, "waypoint", "Waypoint", {0, 1, 2}, 0, {"None", "When seen", "Always"},
              "Show this player to enemies even when they have Mark seen enemies off. Objective waypoints have separate settings.");
        field(a, "color", "Forced color", {0, 1, 2, 3, 4, 5, 6, 7, 8}, 0, {"None", "Blue", "Red", "Green", "Gold", "Purple", "Cyan", "Orange", "Pink"});
        for (const auto* mod : ModLoading::Instance().GetMods()) {
            if (!mod->IsActive()) continue;
            for (const auto& opt : mod->session.lobby_settings) {
                if (!opt.trait || opt.IsSeed()) continue;
                const auto list = "," + opt.modes + ",";
                if (!opt.modes.empty() && list.find(",pvp,") == string::npos && list.find("," + mode + ",") == string::npos) continue;
                Values choices(opt.all_mode_choices);
                std::iota(choices.begin(), choices.end(), 0);
                field(opt.path.empty() ? "Mods" : opt.path, opt.key, opt.label, choices, opt.default_value,
                      Labels(opt.choices.begin(), opt.choices.begin() + opt.all_mode_choices), opt.description);
            }
        }
    }
    void Build(const string& id);
};
std::map<string, Schema> schemas;
Schema& Form(const string& mode) {
    auto& form = schemas[mode];
    if (form.mode.empty() && names.count(mode)) form.Build(mode);
    return form;
}
void Schema::Build(const string& id) {
    mode = id;
    const bool deathmatch = mode == "deathmatch" || mode == "team_deathmatch";
    const string general = "General settings", respawn = general + "/Respawn settings";
    const string advanced = respawn + "/Advanced respawn", mods = advanced + "/Modifiers";
    const string weapons = "Weapons and powerups", custom = Title(mode) + " settings", scoring = custom + "/Scoring";
    if (mode != "ctf" && !deathmatch) Add("rounds", "Rounds", general, {1, 2, 3, 4, 5, 7, 9, 10, 15}, 1);
    Add("time", "Time limit", general, {0, 60, 120, 180, 300, 480, 600, 720, 900, 1200, 1800, 2700, 3600}, mode == "infection" ? 300 : 0,
        {"Unlimited", "1 min", "2 min", "3 min", "5 min", "8 min", "10 min", "12 min", "15 min", "20 min", "30 min", "45 min", "60 min"});
    Traits("base", general + "/Player traits");
    auto markers = [&](const string& key, const string& label) {
        const string path = general + "/Objective waypoints";
        Toggle("markers_friendly_" + key, "Friendly " + label, path, 1,
               "Mark friendly and neutral " + label + " on each player's screen.");
        Toggle("markers_enemy_" + key, "Enemy " + label, path, 1,
               "Mark opposing " + label + " on each player's screen.");
    };
    if (mode == "ctf" || mode == "hill" || mode == "territories" || mode == "assault" || mode == "vip" || mode == "juggernaut")
        markers("zone", "zones");
    if (mode == "ctf" || mode == "assault") markers("base", "bases");
    if (mode == "ctf") markers("flag", "flags");
    if (mode == "blade" || mode == "assault") markers("blade", "objective blades");
    if (mode == "vip" || mode == "juggernaut") markers("role", mode == "vip" ? "VIPs" : "Big Bad Wolves");
    Time("respawn", "Respawn time", respawn, 3);
    Time("suicide_delay", "Suicide penalty", respawn, 0);
    Time("betrayal_delay", "Betrayal penalty", respawn, 0);
    if (!deathmatch) Add("lives", "Lives per round", respawn, {0, 1, 2, 3, 4, 5, 10, 15, 20, 25, 50}, 0, {"Unlimited", "1", "2", "3", "4", "5", "10", "15", "20", "25", "50"});
    Toggle("sync_respawn", "Synchronize team respawns", mods, 0, "Respawn waiting teammates together when the first timer ends.");
    Time("growth", "Extra time per death", mods, 0, "Off");
    Toggle("respawn_kill", "Respawn on team kill", mods, 0);
    Time("spawn_duration", "Duration", advanced + "/Respawn traits", 0, "Off");
    Traits("respawn", advanced + "/Respawn traits");
    Toggle("friendly_fire", "Friendly fire", general, 0);
    Toggle("boot", "Betrayal booting", general, 0, "Disconnect a remote player after three friendly kills in a match.");
    Values filter{0, 1};
    Labels types{"Map default", "Random"};
    int index = 0;
    for (const auto& cat : WeaponCategories::Catalog()) {
        ++index;
        if (!cat.shop || cat.skins.empty()) continue;
        filter.push_back(1 + index);
        types.push_back("Only " + cat.label);
        filter.push_back(-index);
        types.push_back("Exclude " + cat.label);
    }
    Add("map_weapons", "Map weapons", weapons, filter, 0, types, "Replace or filter loose weapons at map load.");
    for (const string type : {"custom", "haste", "guard"}) {
        string title = type == "custom" ? "Custom" : type == "haste" ? "Haste"
                                                                     : "Guard";
        const string group = weapons + "/Powerup traits/" + title;
        Time(type + "_duration", "Duration", group, 30, "Off");
        Traits(type, group, type == "haste" ? Options{{"speed", 150}} : type == "guard" ? Options{{"bone", 200}, {"bleed", 200}}
                                                                                        : Options{});
    }
    auto score = [&](string k, string label, int n = 0) { Add(k, label, scoring, points, n, {}, "Points awarded for this event. Negative values deduct points."); };
    auto sudden = [&]() { Add("sudden_death", "Sudden death", custom, {-1, 0, 5, 10, 15, 30, 60, 120, 180, 300}, 30, {"Unlimited", "Off", "5 s", "10 s", "15 s", "30 s", "1 min", "2 min", "3 min", "5 min"}); };
    auto goals = [&]() {
        if (mode != "hill") Toggle("goals", "Goal zones", custom, 0);
        Values move{0, 10, 15, 30, 45, 60, 90, 120, 180, 300};
        Labels text{"Fixed", "10 s", "15 s", "30 s", "45 s", "1 min", "90 s", "2 min", "3 min", "5 min"};
        if (mode != "hill") {
            move.push_back(-1);
            move.push_back(-2);
            text.push_back("On arrival");
            text.push_back("On role change");
        }
        Add("move_time", "Zone movement", custom, move, mode == "hill" ? 60 : -1, text);
        Add("random_order", "Movement order", custom, boolean, 0, {"Sequence", "Random"});
    };
    if (deathmatch || mode == "blade" || mode == "hill") {
        Labels aggregation{"Sum of team", "Lowest member", "Highest member"};
        Values choices{0, 1, 2};
        if (mode == "hill") {
            choices.push_back(3);
            aggregation.push_back("Team control");
        }
        Add("scoring", "Team scoring", scoring, choices, mode == "hill" ? 3 : 0, aggregation);
    }
    if (deathmatch || mode == "juggernaut" || mode == "infection" || mode == "vip") {
        score("suicide", "Suicide", -1);
        score("betrayal", "Betrayal", -1);
    }
    if (deathmatch || mode == "hill" || mode == "blade" || mode == "juggernaut" || mode == "vip")
        score("kill", "Kill", deathmatch ? 1 : 0);
    if (deathmatch) {
        score("assist", "Assist");
        score("leader_kill", "Leader kill bonus");
        score("weapon_kill", "Weapon bonus");
        score("melee_kill", "Unarmed bonus");
        score("throw_kill", "Thrown weapon bonus");
        score("fall_kill", "Fall bonus");
        score("spree", "Killing spree bonus");
        score("assassination_kill", "Assassination bonus");
        score("elimination", "Elimination bonus");
        Traits("leader", custom + "/Leader traits");
    } else if (mode == "ctf") {
        sudden();
        Toggle("home_to_score", "Require home flag", custom, 0);
        Add("return_time", "Flag return time", custom, {-1, 0, 1, 2, 3, 5, 10, 15, 30}, 3, {"Disabled", "Instant", "1 s", "2 s", "3 s", "5 s", "10 s", "15 s", "30 s"});
        Time("reset_time", "Unattended reset", custom, 30, "Off");
        Toggle("respawn_cap", "Respawn on capture", mods, 0);
        Traits("carrier", custom + "/Flag carrier traits", {{"speed", 80}, {"jump", 85}});
    } else if (mode == "blade") {
        score("carry_points", "Holding the blade per second", 1);
        score("carrier_kill", "Kill as carrier");
        score("takedown", "Kill the carrier");
        Traits("carrier", custom + "/Carrier traits");
    } else if (mode == "hill") {
        score("hill_points", "On hill per second");
        score("uncontested", "Uncontested per second", 1);
        score("off_hill", "Off hill per second");
        goals();
        Traits("hill", custom + "/On hill traits");
    } else if (mode == "juggernaut") {
        score("takedown", "Kill the Big Bad Wolf", 1);
        score("carrier_kill", "Kill as the Big Bad Wolf", 1);
        score("arrival", "Goal arrival");
        Add("first", "First Big Bad Wolf", custom, {0, 1, 2}, 0, {"Random", "First kill", "First death"});
        Add("next", "Next Big Bad Wolf", custom, {0, 1, 2, 3}, 0, {"Killer", "Victim", "Unchanged", "Random"});
        Time("next_delay", "Succession delay", custom, 3);
        Toggle("allies", "Allied against the Big Bad Wolf", custom, 1);
        Toggle("revive", "Respawn on Big Bad Wolf death", custom, 0);
        goals();
        Traits("juggernaut", custom + "/Big Bad Wolf traits", {{"race", CharacterRaces::Wolf}, {"bone", 250}, {"bleed", 250}, {"speed", 80}, {"damage", 150}});
    } else if (mode == "infection") {
        score("assist", "Assist");
        score("human_kill", "Kill as human", 1);
        score("zombie_kill", "Kill as zombie", 1);
        score("last_bonus", "Last survivor bonus", 2);
        Toggle("symmetric", "Symmetric conversion", custom, 0, "Teams recruit enemies on kills. The base traits apply to every team.");
        Toggle("conversion_win", "Win by conversion", custom, 0, "End the round when only one faction remains.");
        Add("next", "Next starting zombie", custom, {0, 1, 2, 3}, 3, {"Winner", "First infected", "Unchanged", "Random"});
        Add("zombies", "Initial zombies", "", {1, 2, 3, 4, 5, 6, 8, -10, -20, -25, -33, -50, -75}, 1, {"1", "2", "3", "4", "5", "6", "8", "10%", "20%", "25%", "33%", "50%", "75%"});
        Traits("zombie", custom + "/Zombie traits", {{"convert", 1}, {"convertible", 0}, {"speed", 120}, {"color", 3}});
        Traits("alpha", custom + "/Alpha zombie traits");
        Traits("last", custom + "/Last survivor traits");
    } else if (mode == "vip") {
        score("takedown", "Kill a VIP", 1);
        score("vip_death", "VIP death");
        score("vip_betrayal", "VIP betrayal");
        score("carrier_kill", "Kill as VIP");
        score("arrival", "Goal arrival");
        Add("next", "Next VIP", custom, {0, 1, 2}, 2, {"Next death", "Unchanged", "Random"});
        Toggle("end_on_death", "VIP death ends round", custom, 0);
        Toggle("asymmetric", "One-sided VIP", "", 0);
        goals();
        Add("influence", "Influence radius", custom + "/Proximity traits", {0, 2, 3, 4, 5, 8, 10, 12, 15, 25, 50}, 0, {"Off", "2 m", "3 m", "4 m", "5 m", "8 m", "10 m", "12 m", "15 m", "25 m", "50 m"});
        Traits("vip_team", custom + "/VIP team traits");
        Traits("proximity", custom + "/Proximity traits");
        Traits("vip", custom + "/VIP traits");
    } else if (mode == "territories") {
        Toggle("lock", "Lock after capture", custom, 0);
        sudden();
        Toggle("asymmetric", "One-sided territories", "", 0);
        Time("capture_time", "Capture time", "", 5);
        score("hold_points", "Holding a territory per second", 1);
        Traits("attacker", custom + "/Attacker traits");
        Traits("defender", custom + "/Defender traits");
    } else if (mode == "assault") {
        Toggle("reset_disarm", "Reset on disarm", custom, 1);
        Time("arm_time", "Arming time", custom, 3);
        Time("disarm_time", "Disarming time", custom, 5);
        Time("fuse", "Fuse", custom, 15);
        Time("reset_time", "Blade reset", custom, 30);
        sudden();
        Traits("carrier", custom + "/Bomb carrier traits");
        Add("bomb_mode", "Blade distribution", "", {0, 1, 2}, 0, {"One per team", "One defending team", "Neutral blade"});
    }
    if (mode != "juggernaut") {
        Values teams{0, 2, 3, 4, 6, 8};
        Labels labels{"Lobby teams", "2 teams", "3 teams", "4 teams", "6 teams", "8 teams"};
        if (deathmatch || mode == "hill" || mode == "blade") {
            teams.push_back(1);
            labels.push_back("Free for all");
        }
        Add("teams", "Teams", "", teams, 0, labels, "Use lobby assignments or divide the roster evenly.");
    }
    if (!deathmatch && mode != "ctf") {
        int limit = mode == "assault" ? 3 : mode == "vip"      ? 5
                                        : mode == "juggernaut" ? 10
                                        : mode == "infection"  ? 25
                                                               : 100;
        Add("limit", mode == "assault" ? "Detonations to win" : "Score to win", "", {1, 2, 3, 4, 5, 10, 15, 20, 25, 30, 50, 60, 75, 90, 100, 120, 150, 180, 200, 250, 300, 500, 1000}, limit);
    }
    Add("team_change", "Team changing", "", {0, 1, 2}, 2, {"Leader only", "Pre-game only", "Always"});
}
}  // namespace
bool IsMode(const string& id) { return names.count(id); }
bool Active() {
    auto* net = Online::Instance();
    return net->IsActive() && net->IsCompetitive() && !net->LobbyBuild();
}
string Title(const string& id) {
    auto it = names.find(id);
    return it == names.end() ? "Standard" : it->second;
}
void Invalidate() { schemas.clear(); }
const std::vector<Option>& Fields(const string& mode) { return Form(mode).fields; }
const Option* Find(const string& key) {
    if (key.compare(0, 4, "pvp.") != 0) return nullptr;
    auto end = key.find('.', 4);
    if (end == string::npos || !IsMode(key.substr(4, end - 4))) return nullptr;
    auto& form = Form(key.substr(4, end - 4));
    auto it = form.index.find(key.substr(end + 1));
    return it == form.index.end() ? nullptr : &form.fields[it->second];
}
int Index(const string& mode, const string& key, int value) {
    const auto& fields = Form(mode).cooked;
    auto it = fields.find(key);
    if (it == fields.end()) return -1;
    auto choice = std::find(it->second.begin(), it->second.end(), value);
    return choice == it->second.end() ? -1 : int(choice - it->second.begin());
}
int Rule(const string& key) {
    auto* net = Online::Instance();
    const string& mode = net->LobbyMode();
    if (!IsMode(mode)) return 0;
    if (net->IsDeathmatch() || net->IsCTF()) {
        const string prefix = net->IsCTF() ? "og-online-ctf." : "og-online-deathmatch.";
        if (key == "rounds") return Values{1, 3, 5, 7}.at(net->ModeSetting(prefix + key));
        if (key == "limit") return (net->IsCTF() ? Values{1, 3, 5, 10} : Values{5, 10, 25, 50, 100}).at(net->ModeSetting(prefix + key));
        if (key == "lives" && net->IsDeathmatch()) return Values{0, 1, 2, 3, 5, 10}.at(net->ModeSetting(prefix + key));
    }
    const auto& form = Form(mode);
    auto it = form.index.find(key);
    if (it == form.index.end()) return 0;
    const auto& field = form.fields[it->second];
    int index = field.default_value;
    auto settings = net->mode_settings_.find(mode);
    if (settings != net->mode_settings_.end()) {
        auto selection = settings->second.find(field.key);
        if (selection != settings->second.end()) index = selection->second;
    }
    const auto& values = form.cooked.at(key);
    return index >= 0 && size_t(index) < values.size() ? values[index] : values[field.default_value];
}
string Weapon(int index) {
    const auto& cats = WeaponCategories::Catalog();
    if (index < 1 || size_t(index) > cats.size() || cats[index - 1].skins.empty()) return "";
    return cats[index - 1].skins[0].path;
}
}  // namespace PvPRules

bool Online::IsCompetitive() const { return PvPRules::IsMode(LobbyMode()); }
bool Online::IsFreeForAll() const {
    return LobbyMode() == "juggernaut" || (IsCompetitive() && PvPRules::Rule("teams") == 1) ||
           (IsDeathmatch() && ModeSetting("og-online-deathmatch.ffa") != 0);
}
