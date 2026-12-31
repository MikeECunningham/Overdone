// Data behind the lobby's mode cards and map selector. Picking never starts
// hosting or loads a world. Start owns that transition.
// License: Apache-2.0.
#include "campaign_entry.as"

class LobbyMapChoice {
    string path;
    string title;
    string thumbnail;
    string parent;
    string save_name;
    bool unlocked = true;
    // The file and layout are separate so a variant never becomes a path.
    string builtin = "Original";
    int layout = 0;
    LobbyMapChoice(const string &in p, const string &in t, const string &in image) {
        path = p;
        title = t;
        thumbnail = image;
    }
}

// The game still starts an exact map path (including a saved build). The
// browser groups these paths by their original level, never by display name.
class LobbyMapFamily {
    string path;
    string title;
    string thumbnail;
    array<int> variants;
}

class LobbyModeChoice {
    string id;
    string campaign;
    string title;
    string thumbnail;
    bool build = false;
    array<LobbyMapChoice@> maps;
    array<LobbyMapFamily@> families;
    array<int> family_of;

    void GroupMaps() {
        if(family_of.length() == maps.length()) return;
        // Also tolerate a mod refreshing its map list after grouping.
        for(int i = int(maps.length()) - 1; i >= 0; --i)
            if(maps[i].layout != 0) maps.removeAt(i);
        @filtered = null;
        family_of.resize(maps.length());
        families.resize(0);
        array<string> roots;
        // Originals first, then their saved builds. Old standalone saves
        // and unavailable parents remain playable as separate entries.
        for(int pass = 0; pass < 2; ++pass) {
            for(uint i = 0; i < maps.length(); ++i) {
                LobbyMapChoice@ map = maps[i];
                if((map.save_name == "") != (pass == 0)) continue;
                string root = map.parent != "" ? map.parent : map.path;
                int family = roots.find(root);
                if(family < 0) {
                    family = int(families.length());
                    roots.insertLast(root);
                    LobbyMapFamily group;
                    group.path = root;
                    group.title = map.parent != "" ? LobbyLevelTitle(root) : map.title;
                    group.thumbnail = map.thumbnail;
                    families.insertLast(group);
                }
                family_of[i] = family;
                families[family].variants.insertLast(int(i));
            }
        }

        // Story triggers and Arena scripts belong to the authored levels.
        if(single_player && campaign != "" && campaign != kLobbySandboxCampaign) return;
        // Resolve providers once per catalogue. Never shift layout IDs when
        // a mod is unavailable. Builds saved by the host follow the templates.
        array<string> names = {"Original", "Bare", "PVP", "PVP Weapons"};
        array<int> layouts = {1};
        for(int id = 2; id <= 3; ++id)
            if(LobbyLayoutAvailable(id)) layouts.insertLast(id);
        for(uint family = 0; family < families.length(); ++family) {
            LobbyMapFamily@ group = families[family];
            LobbyMapChoice@ source = maps[group.variants[0]];
            // A landscape uses its own variant row for terrain forms.
            // Generated arenas depend on their fight markers and script.
            if(source.path == "@generate:land" || source.path == "@generate:arena") continue;
            int before = source.save_name == "" ? 1 : 0;
            for(uint option = 0; option < layouts.length(); ++option) {
                int layout = layouts[option];
                LobbyMapChoice@ variant = LobbyMapChoice(source.path, source.title, source.thumbnail);
                variant.builtin = names[layout];
                variant.layout = layout;
                group.variants.insertAt(before++, int(maps.length()));
                family_of.insertLast(int(family));
                maps.insertLast(variant);
            }
        }
    }

    string last_filter;
    array<int>@ filtered;
    array<int>@ MatchingMaps(const string &in filter) {
        if(filtered !is null && last_filter == filter) return filtered;
        last_filter = filter;
        @filtered = array<int>();
        string query = ToLowerCase(filter);
        for(uint i = 0; i < maps.length(); ++i) {
            // Random selection samples files once, never derived layouts.
            if(maps[i].layout != 0 || !maps[i].unlocked) continue;
            // Picking "Random map" should keep the usual pool and odds.
            bool generated = maps[i].path.findFirst("@generate:") == 0;
            if(query == "" && generated) continue;
            if(query == "" || (generated && ToLowerCase(maps[i].builtin).findFirst(query) >= 0) ||
               ToLowerCase(maps[i].title).findFirst(query) >= 0 ||
               (maps[i].parent != "" && ToLowerCase(LobbyLevelTitle(maps[i].parent)).findFirst(query) >= 0)) {
                filtered.insertLast(int(i));
            }
        }
        return filtered;
    }
}

array<LobbyModeChoice@> lobby_modes;
array<LevelInfo@> lobby_launchers;
LevelInfo@ selected_launcher;

bool LobbyCanLaunchMod() {
    return single_player || (LobbyIsHost() && !LobbyMigrationBusy());
}

// Advertise the choice, never execute a path received from another peer.
// Each machine resolves the name against its own installed menu items.
const string kLauncherPrefix = "@launcher:";
void LobbySyncLauncher() {
    if(single_player) return;
    string path = LobbyGetMap();
    @selected_launcher = null;
    if(path.findFirst(kLauncherPrefix) != 0) return;
    for(uint i=0; i<lobby_launchers.length(); ++i) {
        LevelInfo@ entry = lobby_launchers[i];
        if(entry.campaign_id == LobbyGetCampaign() && kLauncherPrefix + entry.file == path) {
            @selected_launcher = entry;
            return;
        }
    }
}

void LobbyQueueMod(LevelInfo@ menu) {
    if(!LobbyCanLaunchMod()) return;
    if(!single_player && !LobbySetSelection(menu.campaign_id == "" ? "freeplay" : menu.campaign_id,
                                            menu.campaign_id, kLauncherPrefix + menu.file, false)) return;
    @selected_launcher = menu;
    LobbyRoot(card_start);
}

bool lobby_maps_from_host = false;
const array<string> kLandscapeForms = {"River valley", "Lake basin", "Rolling woods", "Lone mountain", "Dry canyons",
                                        "Long ridge", "Joined bowls", "Fen", "Coast"};
const string kLobbyDefaultThumbnail = "Data/Textures/ui/menus/main/custom_level_thumbnail.jpg";
const string kLobbySandboxCampaign = "com-wolfire-sandbox-levels";
const string kLobbyArt = "Data/UI/mainmenu/images/";

string LobbyGame(LobbyModeChoice@ mode) {
    if(mode.id == "com-wolfire-arena") return "Arena";
    if(mode.id == "survival" || mode.id == "wolfire_survivors") return "Survival";
    if(mode.id == "freeplay" || mode.id == "sandbox" || mode.build) return "Workshop";
    if(mode.campaign != "") return "Campaign";
    return "PvP";
}

string LobbyTexturePath(const string &in path) {
    if(path == "") {
        return kLobbyDefaultThumbnail;
    }
    if(path.findFirst("Data/") == 0 || path.findFirst("/") == 0 || path.findFirst(":") == 1) {
        return path;
    }
    return "Data/" + path;
}

string LobbyLevelTitle(const string &in path) {
    if(path.findFirst("Data/Levels/_gen/v1_a") == 0) return "Generated arena";
    if(path.findFirst("Data/Levels/_gen/v1_f") == 0) return "Abandoned field";
    if(path.findFirst("Data/Levels/_gen/v1_l") == 0) {
        for(uint i = 0; i < kLandscapeForms.length(); ++i)
            if(path.findFirst("Data/Levels/_gen/v1_l" + i + "_") == 0) return kLandscapeForms[i];
        return "Generated landscape";
    }
    int slash = path.findLast("/");
    string name = slash >= 0 ? path.substr(slash + 1) : path;
    int dot = name.findLast(".");
    return dot > 0 ? name.substr(0, dot) : name;
}

string LobbyLevelPath(const string &in path) {
    if(path == "" || path.findFirst("@generate:") == 0 || path.findFirst("Data/") == 0 || path.findFirst("/") == 0 || path.findFirst(":") == 1) {
        return path;
    }
    return "Data/Levels/" + path;
}

void LobbyOfferMap(LobbyModeChoice@ mode, const string &in path, const string &in title, const string &in thumbnail, bool unlocked = true) {
    string level_path = LobbyLevelPath(path);
    for(uint i = 0; i < mode.maps.length(); ++i) {
        if(mode.maps[i].path == level_path) {
            return;
        }
    }
    LobbyMapChoice@ map = LobbyMapChoice(level_path, title, LobbyTexturePath(thumbnail));
    map.unlocked = unlocked;
    mode.maps.insertLast(map);
    @mode.filtered = null;
}

// EnterCampaign normally unlocks the first chapter when its menu opens.
// Before Start, read that same rule without entering or updating a campaign.
bool SoloChapterAvailable(Campaign &in camp, ModLevel &in level, uint index) {
    string script = camp.GetMenuScript();
    if(script != "standard_campaign_menu.as" && script != "therium_campaign_menu.as") return true;
    if(script == "standard_campaign_menu.as" && index == 0) return true;
    string id = level.GetID();
    if(script == "therium_campaign_menu.as") {
        Parameter initial = camp.GetParameter()["unlocked"];
        for(uint i=0; i<initial.size(); ++i)
            if(initial[i].asString() == id) return true;
    }
    SavedLevel@ save = GetCampaignSave(camp.GetID());
    for(uint i=0; i<save.GetArraySize("unlocked_levels"); ++i)
        if(save.GetArrayValue("unlocked_levels",i) == id) return true;
    return false;
}

// Prefer open ground for unconfigured skirmishes. Keep campaign order,
// explicitly chosen maps, saved builds and random selection intact.
void LobbyPreferOpenGround(LobbyModeChoice@ mode) {
    int chosen = -1;
    for(uint i = 0; i < mode.maps.length(); ++i) {
        LobbyMapChoice@ map = mode.maps[i];
        if(!map.unlocked || map.save_name != "" || map.layout != 0) continue;
        string path = ToLowerCase(map.path);
        if(path == "data/levels/project60/4_red_hills.xml") { chosen = int(i); break; }
        if(chosen < 0 && path.findFirst("scrubby_hills") < 0) chosen = int(i);
    }
    if(chosen <= 0) return;
    LobbyMapChoice@ preferred = mode.maps[chosen];
    mode.maps.removeAt(chosen);
    mode.maps.insertAt(0,preferred);
    @mode.filtered = null;
}

// The engine chooses a seed at Start, after the roster is final. A save
// or replay names the exact result, never the placeholder used by this UI.
void LobbyGeneratedMaps(LobbyModeChoice@ mode, bool arena = false) {
    LobbyMapChoice@ field = LobbyMapChoice(arena ? "@generate:arena" : "@generate:field",
        arena ? "Generated arena" : "Abandoned field", kLobbyArt+"forest_level.png");
    field.builtin = "New field";
    int at = mode.maps.isEmpty() ? 0 : 1;
    mode.maps.insertAt(at++,field);
    @mode.filtered = null;
    if(arena) return;
    for(int i = -1; i < int(kLandscapeForms.length()); ++i) {
        string path = "@generate:land";
        LobbyMapChoice@ landscape = LobbyMapChoice(i < 0 ? path : path+i, "Generated landscape", kLobbyArt+"impressivemountains.png");
        if(i >= 0) landscape.parent = path;
        landscape.builtin = i < 0 ? "Any landscape" : kLandscapeForms[i];
        mode.maps.insertAt(at++,landscape);
    }
}

void LobbyReadModes() {
    lobby_modes.resize(0);
    @selected_launcher = null;
    lobby_launchers.resize(0);
    lobby_maps_from_host = Online_IsHosting();
    LobbyModeChoice@ freeplay = LobbyModeChoice();
    freeplay.id = "freeplay";
    freeplay.title = "Freeplay";
    freeplay.thumbnail = "Data/UI/mainmenu/images/scrubby_hills_fall.png";
    LobbyOfferMap(freeplay, "starters/scrubby_hills_fall.xml", "Scrubby Hills (starter)", freeplay.thumbnail);
    array<Campaign>@ campaigns = GetCampaigns();
    for(uint i = 0; i < campaigns.length(); ++i) {
        Campaign camp = campaigns[i];
        bool arena = camp.GetID() == "com-wolfire-arena";
        bool sandbox = camp.GetID() == kLobbySandboxCampaign;
        bool saved_mode = LobbyGetSaveSlot() >= 0 && LobbyGetMode() == camp.GetID();
        if(single_player && (camp.GetRequiresOnline() || camp.GetID() == "com-wolfire-versus")) continue;
        if(!saved_mode) {
            // A mod can choose its own entry map for the whole party.
            string menu = camp.GetMenuScript();
            if(CampaignHasCustomEntry(menu)) {
                lobby_launchers.insertLast(LevelInfo(menu, camp.GetTitle(), LobbyTexturePath(camp.GetThumbnail()),
                                                  camp.GetID(), 0, false, true, false, -1, -1));
                continue;
            }
        }
        LobbyModeChoice@ mode = LobbyModeChoice();
        mode.id = sandbox ? "sandbox" : camp.GetID();
        mode.campaign = camp.GetID();
        mode.title = arena ? "Arena" : camp.GetTitle();
        mode.thumbnail = LobbyTexturePath(camp.GetThumbnail());
        array<ModLevel>@ levels = camp.GetLevels();
        for(uint j = 0; j < levels.length(); ++j) {
            if(single_player && levels[j].GetRequiresOnline()) continue;
            // Stock 1.4 does not mark its arena maps online; this fork supplies
            // their PvP rules, just as it supplies the campaigns' co-op rules.
            LobbyOfferMap(mode, levels[j].GetPath(), levels[j].GetTitle(), levels[j].GetThumbnail(),
                          !single_player || SoloChapterAvailable(camp,levels[j],j));
            if(sandbox) {
                LobbyOfferMap(freeplay, levels[j].GetPath(), levels[j].GetTitle(), levels[j].GetThumbnail());
            }
        }
        if(sandbox) LobbyPreferOpenGround(mode);
        if(arena || sandbox) LobbyGeneratedMaps(mode,arena);
        if(mode.maps.length() > 0) {
            if(single_player && mode.id == "com-wolfire-overgrowth-campaign") lobby_modes.insertAt(0,mode);
            else lobby_modes.insertLast(mode);
        }
    }

    LobbyModeChoice@ build = LobbyModeChoice();
    build.id = "build";
    build.title = "Build a level";
    build.build = true;
    build.thumbnail = kLobbyDefaultThumbnail;
    LobbyOfferMap(build, "Data/Levels/nothing.xml", "Empty level", kLobbyDefaultThumbnail);
    if(lobby_maps_from_host || single_player) {
        array<string>@ saved = Online_SavedLevels();
        for(uint i = 0; i < saved.length(); ++i) {
            string suffix = saved[i].findFirst("/autosave/") >= 0 ? " (autosave)" : single_player ? "" : " (host save)";
            string name = LobbyMapName(saved[i]);
            if(name == "") name = LobbyLevelTitle(saved[i]);
            LobbyMapChoice@ save = LobbyMapChoice(saved[i], name + suffix, kLobbyDefaultThumbnail);
            save.save_name = name;
            save.builtin = "";
            save.parent = LobbyLevelPath(LobbyMapParent(saved[i]));
            if(save.parent == save.path) save.parent = "";
            build.maps.insertLast(save);
            freeplay.maps.insertLast(save);
        }
    }
    array<ModID>@ active_sids = GetActiveModSids();
    for(uint i = 0; i < active_sids.length(); ++i) {
        array<MenuItem>@ menu = ModGetMenuItems(active_sids[i]);
        for(uint k=0; k<menu.length(); ++k) {
            if(menu[k].GetCategory() != "play") continue;
            string image = menu[k].GetThumbnail();
            if(image == "") image = ModGetThumbnail(active_sids[i]);
            lobby_launchers.insertLast(LevelInfo(menu[k].GetPath(),menu[k].GetTitle(),LobbyTexturePath(image),true,false));
        }
        array<ModLevel>@ levels = ModGetSingleLevels(active_sids[i]);
        for(uint j = 0; j < levels.length(); ++j) {
            if(single_player && levels[j].GetRequiresOnline()) continue;
            if(single_player || levels[j].GetPath().findFirst("overhaul_battles/") < 0) {
                LobbyOfferMap(build, levels[j].GetPath(), levels[j].GetTitle(), levels[j].GetThumbnail());
                LobbyOfferMap(freeplay, levels[j].GetPath(), levels[j].GetTitle(), levels[j].GetThumbnail());
            }
        }
    }
    for(uint i = 0; i < campaigns.length(); ++i) {
        if(single_player && campaigns[i].GetRequiresOnline()) continue;
        if(campaigns[i].GetMenuScript().findFirst("aio_battle") >= 0) {
            continue;
        }
        array<ModLevel>@ levels = campaigns[i].GetLevels();
        for(uint j = 0; j < levels.length(); ++j) {
            if(single_player && levels[j].GetRequiresOnline()) continue;
            if(levels[j].GetPath().findFirst("overhaul_battles/") < 0) {
                LobbyOfferMap(build, levels[j].GetPath(), campaigns[i].GetTitle() + ": " + levels[j].GetTitle(),
                              levels[j].GetThumbnail());
            }
        }
    }
    LobbyPreferOpenGround(freeplay);
    LobbyGeneratedMaps(freeplay);
    LobbyGeneratedMaps(build);
    if(!freeplay.maps.isEmpty()) freeplay.thumbnail = freeplay.maps[0].thumbnail;
    if(ModSessionFeature("survival")) {
        LobbyModeChoice@ survival = LobbyModeChoice();
        survival.id = "survival";
        survival.title = "Survival";
        survival.thumbnail = "Data/Images/og-online-survival.jpg";
        survival.maps = freeplay.maps;
        lobby_modes.insertLast(survival);

        LobbyModeChoice@ survivors = LobbyModeChoice();
        survivors.id = "wolfire_survivors";
        survivors.title = "Wolfire Survivors";
        survivors.thumbnail = kLobbyArt + "dusk.png";
        survivors.maps = freeplay.maps;
        lobby_modes.insertLast(survivors);
    }
    array<string> ids = {"deathmatch", "ctf", "blade", "hill", "juggernaut", "infection", "vip", "territories", "assault"};
    array<string> labels = {"Deathmatch", "Capture the Flag", "Heavenly Blade", "King of the Hill",
                            "Big Bad Wolf", "Infection", "VIP", "Territories", "Assault"};
    array<string> images = {"Data/Images/deathmatch.jpg", "Data/Images/ctf.jpg", kLobbyArt+"waterfall_arena.png",
                            kLobbyArt+"impressivemountains.png", kLobbyArt+"magma_arena.png", kLobbyArt+"dusk.png",
                            kLobbyArt+"shielded_stands.png", kLobbyArt+"eroded_plateau.png", kLobbyArt+"desertbridge.png"};
    for(uint i = 0; !single_player && i < ids.length(); ++i) {
        if(!ModSessionFeature(ids[i] == "ctf" ? "ctf" : "deathmatch")) continue;
        LobbyModeChoice@ mode = LobbyModeChoice();
        mode.id = ids[i];
        mode.title = labels[i];
        mode.thumbnail = images[i];
        mode.maps = freeplay.maps;
        lobby_modes.insertLast(mode);
    }
    lobby_modes.insertLast(freeplay);
    lobby_modes.insertLast(build);
    LobbySyncLauncher();
}

int LobbySelectedMode() {
    if(selected_launcher !is null) return -1;
    string current = LobbyGetMode();
    if(current == "team_deathmatch") current = "deathmatch";
    // Older saves of a local standalone game with multiple players have this id.
    if(current == "local" && LobbyGetCampaign() == "") current = "freeplay";
    for(uint i = 0; i < lobby_modes.length(); ++i) {
        if(lobby_modes[i].id == current ||
           (lobby_modes[i].campaign != "" && (lobby_modes[i].campaign == current ||
            (current == "" && lobby_modes[i].campaign == LobbyGetCampaign())))) {
            return int(i);
        }
    }
    return -1;
}

int LobbySelectedMap(LobbyModeChoice@ mode) {
    mode.GroupMaps();
    string current = LobbyLevelPath(LobbyGetMap());
    int layout = LobbyGetLayout();
    for(uint i = 0; i < mode.maps.length(); ++i) {
        if(mode.maps[i].path == current && mode.maps[i].layout == layout) {
            return int(i);
        }
    }
    return -1;
}

bool LobbyChooseMode(int index) {
    if(index < 0 || index >= int(lobby_modes.length()) || lobby_modes[index].maps.length() == 0) {
        return false;
    }
    LobbyModeChoice@ mode = lobby_modes[index];
    int existing = LobbySelectedMap(mode);
    if(existing >= 0 && !mode.maps[existing].unlocked) existing = -1;
    array<int>@ available = mode.MatchingMaps("");
    if(available.length() == 0) return false;
    string path = existing >= 0 ? mode.maps[existing].path : mode.maps[available[0]].path;
    string current = LobbyGetMap();
    if(current.findFirst(kRandomMapPrefix) == 0 &&
       mode.MatchingMaps(current.substr(kRandomMapPrefix.length())).length() > 0) path = current;
    int layout = existing >= 0 || (path == current && LobbyLayoutAvailable(LobbyGetLayout())) ? LobbyGetLayout() : (LobbyGame(mode) == "PvP" && LobbyLayoutAvailable(2) ? 2 : 0);
    if(path.findFirst("@generate:land") == 0 || path == "@generate:arena") layout = 0;
    if(!LobbySetSelection(mode.id, mode.campaign, path, mode.build, layout)) return false;
    @selected_launcher = null;
    return true;
}

bool LobbyChooseMap(int mode_index, int map_index) {
    if(mode_index < 0 || mode_index >= int(lobby_modes.length())) {
        return false;
    }
    LobbyModeChoice@ mode = lobby_modes[mode_index];
    if(map_index < 0 || map_index >= int(mode.maps.length()) || !mode.maps[map_index].unlocked) {
        return false;
    }
    return LobbySetSelection(mode.id, mode.campaign, mode.maps[map_index].path, mode.build, mode.maps[map_index].layout);
}

const string kRandomMapPrefix = "@random:";

bool LobbyChooseRandomMap(int mode_index, const string &in filter) {
    if(mode_index < 0 || mode_index >= int(lobby_modes.length())) return false;
    LobbyModeChoice@ mode = lobby_modes[mode_index];
    if(mode.MatchingMaps(filter).length() == 0) return false;
    return LobbySetSelection(mode.id, mode.campaign, kRandomMapPrefix + filter, mode.build, LobbyGame(mode) == "PvP" && LobbyLayoutAvailable(2) ? 2 : 0);
}

bool StartSelectedLobbyMap(bool keep_party = false) {
    // Only the host runs setup. A party stays in the lobby until the mod
    // supplies a map. A lone offline player can use the original launcher.
    if(selected_launcher !is null) {
        if(!LobbyCanLaunchMod()) return false;
        LevelInfo@ menu = selected_launcher;
        if(single_player) CancelSinglePlayerSetup();
        else if(!keep_party && LobbyIsLocalOnly() && LobbyPlayers().length() == 1 && !LobbyTryLeave()) return false;
        @selected_launcher = null;
        if(menu.campaign_id != "") SetCampaignID(menu.campaign_id);
        this_ui.SendCallback(menu.file);
        return true;
    }
    if(GetConfigValueInt("difficulty_preset_value") == 0) {
        array<string> presets = GetConfigValueOptions("difficulty_preset");
        int preset = presets.find(GetConfigValueString("difficulty_preset"));
        if(preset >= 0) {
            SetConfigValueInt("difficulty_preset_value",preset+1);
            SaveConfig();
        }
    }
    string selection = LobbyGetMap();
    if(selection.findFirst(kRandomMapPrefix) != 0) return LobbyStart();
    int index = LobbySelectedMode();
    if(index < 0 || !LobbyCanStart()) return false;
    LobbyModeChoice@ mode = lobby_modes[index];
    array<int>@ matches = mode.MatchingMaps(selection.substr(kRandomMapPrefix.length()));
    if(matches.length() == 0) return false;
    return LobbyStartRandomMap(mode.maps[matches[rand() % matches.length()]].path);
}
