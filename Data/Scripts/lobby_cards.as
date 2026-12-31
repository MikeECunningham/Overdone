// Lobby browsing. Only the last selection in a row commits a map or ruleset.
// License: Apache-2.0.
enum LobbyPage {
    lp_root, lp_games, lp_maps, lp_modes, lp_options, lp_host, lp_teams,
    lp_difficulty, lp_save, lp_players, lp_last_match
}
int lobby_page = lp_root;
int lobby_archetype = -1;
int lobby_builtin_count = 0;
bool lobby_reset_row = false;
int lobby_restore_card = -1;
string lobby_path, lobby_rules_name, lobby_rules_description;
bool lobby_overwrite = false, lobby_typing_description = false;
bool lobby_compact = false;
float lobby_gap;
enum LobbyCardPosition { card_game, card_mode, card_options, card_map, card_start }
int lobby_focus_card = -1;
bool lobby_focus_choices = false;
array<string>@ lobby_variants;
array<LobbyOption>@ lobby_options;
uint lobby_options_revision;

void LobbyOpen(int page) {
    @variant_removal = null;
    lobby_page = page;
    lobby_archetype = -1;
    lobby_reset_row = true;
    lobby_restore_card = -1;
    lobby_path = map_filter = notice = "";
    lobby_overwrite = false;
    @lobby_variants = null;
    @lobby_options = null;
    lobby_focus_choices = page == lp_games || page == lp_maps || page == lp_modes;
    focus_lobby_form = true;
}

void LobbyRoot(int focus) {
    LobbyOpen(lp_root);
    lobby_focus_card = focus;
}

bool LobbyBack() {
    if(lobby_page == lp_root) return false;
    if(lobby_page == lp_options && lobby_path != "") {
        int slash = lobby_path.findLast("/");
        lobby_path = slash < 0 ? "" : lobby_path.substr(0, slash);
        focus_lobby_form = true;
    } else if(lobby_page == lp_difficulty || lobby_page == lp_teams || lobby_page == lp_save) {
        LobbyOpen(lp_options);
    } else if(lobby_archetype >= 0) {
        lobby_restore_card = lobby_archetype;
        lobby_archetype = -1;
        lobby_focus_choices = true;
    } else {
        LobbyRoot(lobby_page == lp_maps ? card_map : lobby_page == lp_modes ? card_mode :
                  lobby_page == lp_options ? card_options : card_game);
    }
    return true;
}

bool LobbyEditing() { return LobbyIsHost() && !LobbyMigrationBusy(); }

class LobbyArtwork {
    string path;
    TextureAssetRef texture;
    uint used;
}
uint lobby_frame = 0;
array<LobbyArtwork@> lobby_images;

// Limit loaded thumbnails to visible cards. Keep the previous view for one
// more frame so the renderer never sees a released image during a transition.
void LobbyArtworkFrame() {
    ++lobby_frame;
    for(int i = int(lobby_images.length()) - 1; i >= 0; --i)
        if(lobby_images[i].used + 1 < lobby_frame) lobby_images.removeAt(i);
}

void LobbyImage(const string &in path, vec2 a, vec2 b, float brightness) {
    if(path == "") return;
    LobbyArtwork@ image;
    for(uint i = 0; i < lobby_images.length(); ++i) {
        if(lobby_images[i].path == path) { @image = lobby_images[i]; break; }
    }
    if(image is null) {
        @image = LobbyArtwork();
        image.path = path;
        image.texture = LoadTexture(path, kMPTextureFlags);
        lobby_images.insertLast(image);
    }
    image.used = lobby_frame;
    if(!image.texture.IsValid()) return;
    // Preserve a 16:9 preview rather than stretching it into a thin strip.
    float ratio = (b.x-a.x) * 0.5625f / max(1.0f, b.y-a.y);
    vec2 trim = vec2(max(0.0f, 1.0f-ratio), max(0.0f, 1.0f-1.0f/ratio)) * 0.5f;
    ImDrawList_AddImage(image.texture, a, b, trim, vec2(1)-trim, ImGui_GetColorU32(vec4(vec3(brightness),1)));
}

void LobbyCaption(const string &in label, vec2 a, vec2 b, vec4 color, bool heading = false, bool wrap = false) {
    if(label == "" || b.x <= a.x || b.y <= a.y) return;
    if(heading) ImGui_PushMenuFont(true);
    string text = wrap ? MPWrapLabel(label, b.x-a.x) : label;
    vec2 measured = ImGui_CalcTextSize(text);
    float fit = min((b.x-a.x)/max(1.0f,measured.x), (b.y-a.y)/max(1.0f,measured.y));
    if(fit < 1) {
        ImGui_SetWindowFontScale(mp_window_scale*kMPTextScale*fit);
        measured = ImGui_CalcTextSize(text);
    }
    ImDrawList_AddText(a+vec2(0,(b.y-a.y-measured.y)*0.5f), ImGui_GetColorU32(color), text);
    if(fit < 1) MPWindowScale(mp_window_scale);
    if(heading) ImGui_PopFont();
}

// Small silhouettes stay legible even when the card has a bright photo.
// The rabbit marks a stock template. The crossed tools mark a mod recipe.
void LobbySourceBadge(vec2 high, float size, bool modded) {
    float u = size/20;
    vec2 c = high + vec2(-size*.5f,size*.5f);
    uint ink = ImGui_GetColorU32(modded ? vec4(1,.76f,.34f,1) : vec4(.76f,.94f,.86f,1));
    uint shade = ImGui_GetColorU32(vec4(.035f,.075f,.08f,.97f));
    ImDrawList_AddCircleFilled(c,10*u,shade);
    if(modded) {
        for(int side=-1;side<=1;side+=2) {
            ImDrawList_AddLine(c+vec2(4.7f*side,5.2f)*u,c-vec2(4*side,4)*u,ink,1.9f*u);
            ImDrawList_AddLine(c-vec2(6*side,1.8f)*u,c-vec2(1.8f*side,6)*u,ink,3.1f*u);
        }
    } else {
        for(int side=-1;side<=1;side+=2) {
            vec2 tip = c + vec2(side*3.4f,-6.4f)*u;
            ImDrawList_AddLine(c+vec2(side*1.5f,1)*u,tip,ink,2.7f*u);
            ImDrawList_AddCircleFilled(tip,1.33f*u,ink);
        }
        ImDrawList_AddCircleFilled(c+vec2(0,2.1f)*u,4.8f*u,ink);
        for(int side=-1;side<=1;side+=2)
            ImDrawList_AddCircleFilled(c+vec2(side*2.2f,1.9f)*u,.85f*u,shade);
        ImDrawList_AddCircleFilled(c+vec2(0,4.4f)*u,.9f*u,shade);
    }
}

// One native hit target for both artwork and label. ImGui handles directional
// navigation, activation and scroll-to-focus for mouse, keyboard and gamepad.
bool LobbyCard(const string &in id, const string &in title, const string &in caption,
               const string &in image, vec2 size, bool current, bool enabled, bool focus = false, bool built_in = false, bool modded = false) {
    ImGui_BeginDisabled(!enabled);
    bool picked = ImGui_Button("##" + id, size);
    if(enabled && focus) {
        ImGui_SetWindowFocus();
        ImGui_SetKeyboardFocusHere(-1);
        ImGui_SetItemDefaultFocus();
        focus_lobby_form = false;
        lobby_focus_choices = false;
    }
    // Submit every button for navigation, but only load and draw visible art.
    if(!ImGui_IsItemVisible()) {
        ImGui_EndDisabled();
        return picked;
    }
    vec2 a = ImGui_GetItemRectMin(), b = ImGui_GetItemRectMax();
    bool hot = enabled && (mp_pointer_active ? ImGui_IsItemHovered() : ImGui_IsItemFocused());
    if(hot) mp_frame_hover = ImGui_GetID("##" + id);
    if(picked) PlaySoundGroup("Data/Sounds/hit/hit_hard.xml");
    float pad = min(11.0f * mp_window_scale, size.x*0.075f);
    bool start = id == "start";
    bool options = id == "options";
    vec4 base = start && enabled ? vec4(0.05f,0.29f,0.34f,1) : vec4(0.06f,0.12f,0.17f,1);
    ImDrawList_AddRectFilled(a,b,ImGui_GetColorU32(base));
    LobbyImage(image, a,b, hot ? 1.0f : enabled ? 0.78f : 0.52f);
    uint top = ImGui_GetColorU32(vec4(0.01f,0.02f,0.04f,hot ? 0.01f : 0.1f));
    uint bottom = ImGui_GetColorU32(vec4(0.01f,0.016f,0.025f,0.95f));
    ImDrawList_AddRectFilledMultiColor(a,b,top,top,bottom,bottom);
    uint color = ImGui_GetColorU32(hot ? vec4(.81f,.95f,1,1) : kLobbyTitle);
    if(start || options) {
        float r = min(size.y*.18f,size.x*.19f);
        vec2 c = a + vec2(size.x*.5f, size.y*.36f);
        float u = r / 20;
        if(start) {
            // A hare at full stretch, with swept ears and trailing legs.
            ImDrawList_AddCircleFilled(c+vec2(-10,1)*u,9*u,color);
            ImDrawList_AddCircleFilled(c+vec2(-19,-3)*u,3*u,color);
            ImDrawList_AddTriangleFilled(c+vec2(-12,-8)*u,c+vec2(17,-10)*u,c+vec2(-9,10)*u,color);
            ImDrawList_AddTriangleFilled(c+vec2(-9,10)*u,c+vec2(17,-10)*u,c+vec2(9,3)*u,color);
            ImDrawList_AddCircleFilled(c+vec2(15,-8)*u,6*u,color);
            ImDrawList_AddTriangleFilled(c+vec2(14,-14)*u,c+vec2(24,-6)*u,c+vec2(12,-3)*u,color);
            ImDrawList_AddTriangleFilled(c+vec2(16,-11)*u,c+vec2(-6,-23)*u,c+vec2(10,-9)*u,color);
            ImDrawList_AddTriangleFilled(c+vec2(14,-9)*u,c+vec2(-10,-15)*u,c+vec2(10,-6)*u,color);
            ImDrawList_AddCircleFilled(c+vec2(17,-9)*u,1.35f*u,ImGui_GetColorU32(base));
            for(int i=0; i<2; ++i) {
                ImDrawList_AddTriangleFilled(c+vec2(-15,2)*u,c+vec2(-29+i*10,15+i*4)*u,c+vec2(-5,6)*u,color);
                ImDrawList_AddTriangleFilled(c+vec2(2,2)*u,c+vec2(30-i*6,-1+i*7)*u,c+vec2(9,-3)*u,color);
            }
        } else {
            // Rolled rules parchment with a paw-print seal.
            ImDrawList_AddRectFilled(c+vec2(-15,-16)*u,c+vec2(15,16)*u,color);
            uint ink = ImGui_GetColorU32(base);
            for(int side=-1; side<=1; side+=2) {
                vec2 mid = c+vec2(0,side*17)*u;
                ImDrawList_AddLine(mid-vec2(19,0)*u,mid+vec2(19,0)*u,ink,8*u);
                ImDrawList_AddLine(mid-vec2(19,0)*u,mid+vec2(19,0)*u,color,5*u);
            }
            ImDrawList_AddCircleFilled(c+vec2(0,4)*u,5*u,ink);
            for(int side=-1; side<=1; side+=2) {
                ImDrawList_AddCircleFilled(c+vec2(3*side,-6)*u,2.4f*u,ink);
                ImDrawList_AddCircleFilled(c+vec2(8*side,-2)*u,2*u,ink);
            }
        }
    }
    if(hot || current) ImDrawList_AddRectFilled(vec2(a.x,b.y-4), b, color);
    ImDrawList_AddRect(a+vec2(1),b-vec2(1),hot || current ? color : ImGui_GetColorU32(vec4(.26f,.48f,.6f,.64f)),
                       0,0xF,hot ? 2.0f : 1.0f);
    vec2 end = b-vec2(pad, max(6.0f,pad*0.6f));
    float text_h = min(size.y*0.44f, 46.0f*mp_window_scale);
    vec2 text_at(a.x+pad,end.y-text_h);
    if(options || start) {
        text_at.y = b.y-size.y*.36f;
    } else if(title != "") {
        float title_h = min(size.y*0.32f, 28.0f*mp_window_scale);
        LobbyCaption(title, text_at-vec2(0,title_h), vec2(end.x,text_at.y), kLobbyTitle,true);
    } else text_at.y = max(a.y+pad, end.y - min(size.y*.7f,58.0f*mp_window_scale));
    if(built_in) {
        float badge = min(size.y*.28f,27*mp_window_scale);
        LobbySourceBadge(vec2(b.x-5,a.y+5),badge,modded);
        text_at.y = max(text_at.y,a.y+5+badge);
    }
    LobbyCaption((options || start) ? title : caption, text_at, end,
                 hot || current ? vec4(1) : vec4(.85f,.93f,.95f,1), title=="" || start || options, true);
    ImGui_EndDisabled();
    return picked;
}

string LobbyGameArt(const string &in game) {
    if(game == "Campaign") return kLobbyArt + "forest_level.png";
    if(game == "Arena") return kLobbyArt + "magma_arena.png";
    if(game == "Survival") return "Data/Images/og-online-survival.jpg";
    if(game == "PvP") return kLobbyArt + "stucco_arena.png";
    return kLobbyArt + "scrubby_hills_fall.png";
}

string LobbyModeSummary(const string &in id) {
    if(id == "wolfire_survivors") return "Fight a continuous stream of enemies. Choose upgrades on the move and survive timed bosses.";
    if(single_player) {
        if(id == "survival") return "Survive waves of enemies and regroup between batteries.";
        if(id == "build") return "Open the level in the editor. Save your build as a map variant.";
        if(id == "freeplay" || id == "sandbox") return "Explore the selected level.";
        if(id != "com-wolfire-arena") return "Start the campaign from an unlocked chapter.";
    }
    if(id == "deathmatch") return "Outscore your opponents in open combat.";
    if(id == "ctf") return "Take the enemy flag to your capture point.";
    if(id == "blade") return "Hold the Heavenly Blade to score over time.";
    if(id == "hill") return "Control the hill and deny your opponents time inside it.";
    if(id == "juggernaut") return "Defeat the Big Bad Wolf to become the next one.";
    if(id == "infection") return "Survive the outbreak or convert your opponents.";
    if(id == "vip") return "Protect your VIP and take down the opposition.";
    if(id == "territories") return "Capture the marked zones and defend your territory.";
    if(id == "assault") return "Plant a blade at an enemy base and defend it until detonation.";
    if(id == "survival") return "Survive successive waves of enemies with your team.";
    if(id == "build") return "Edit the level together. Save your build to add it to the map browser.";
    if(id == "freeplay" || id == "sandbox") return "Explore the map with your party.";
    if(id == "com-wolfire-arena") return "Fight through a series of arena matches.";
    return "Play the campaign together, starting from the selected level.";
}

int LobbyDefaultMode(const string &in game) {
    int selected = LobbySelectedMode();
    if(selected >= 0 && LobbyGame(lobby_modes[selected]) == game) return selected;
    for(uint i = 0; i < lobby_modes.length(); ++i)
        if(LobbyGame(lobby_modes[i]) == game) return int(i);
    return -1;
}

string LobbyMapLabel(LobbyModeChoice@ mode) {
    if(LobbyGetMap().findFirst(kRandomMapPrefix) == 0) return "Random map";
    int index = LobbySelectedMap(mode);
    if(index < 0) return LobbyLevelTitle(LobbyGetMap());
    LobbyMapChoice@ map = mode.maps[index];
    if(map.builtin != "" && map.builtin != "Original") return map.title + " / " + map.builtin;
    return map.save_name != "" ? map.save_name : map.title;
}

string LobbyMapArt(LobbyModeChoice@ mode) {
    int index = LobbySelectedMap(mode);
    if(index < 0) return mode.thumbnail;
    mode.GroupMaps();
    return mode.families[mode.family_of[index]].thumbnail;
}

void LobbyTopCards(vec2 position, vec2 size, float scale) {
    LobbyForm("##lobby_cards", position, size, scale);
    int selected = LobbySelectedMode();
    bool ready = selected >= 0;
    bool launcher = selected_launcher !is null;
    LobbyModeChoice@ mode;
    if(ready) @mode = lobby_modes[selected];
    string game = ready ? LobbyGame(mode) : "";
    string variant = ready ? LobbyVariant() : "";
    string subtitle = !ready ? "Select game" : variant == "" || variant == "Standard" || variant == "Default" ? mode.title : variant;
    if(ready && variant == "Custom") subtitle = mode.title + "  /  Custom";
    bool editing = LobbyEditing();
    bool continuing = LobbyGetSaveSlot() >= 0;
    vec2 avail = ImGui_GetContentRegionAvail();
    vec2 card(floor((avail.x-4*lobby_gap)/5.0f),floor(avail.y));
    bool focus = focus_lobby_form && lobby_page == lp_root && (editing || lobby_voting);
    if(LobbyCard("game","Game",launcher ? selected_launcher.name : ready ? game : "Choose game",
                 launcher ? selected_launcher.image : LobbyGameArt(game), card,
                 lobby_page == lp_games || (!ready && !launcher), editing, focus && lobby_focus_card <= card_game))
        LobbyOpen(lp_games);
    LobbyHint("Choose a game or open a level in the editor.");
    ImGui_SameLine(0,lobby_gap);
    if(LobbyCard("mode","Mode",launcher ? "Mod menu" : subtitle, ready ? mode.thumbnail : kLobbyArt+"cave_arena.png",
                 card,lobby_page == lp_modes, ready && editing,focus && lobby_focus_card == card_mode))
        LobbyOpen(lp_modes);
    if(LobbyHintTarget()) {
        string summary = ready ? LobbyVariantDescription(mode.id,variant) : "";
        lobby_visible_hint = summary == "" ? "Select a mode and one of its rulesets." : subtitle + "  /  " + summary;
    }
    ImGui_SameLine(0,lobby_gap);
    if(LobbyCard("options","Options","","",
                 card,lobby_page >= lp_options && lobby_page < lp_players, true,focus && lobby_focus_card == card_options))
        LobbyOpen(lp_options);
    LobbyHint(single_player ? "Choose difficulty, game rules and save settings." :
                             "Inspect match rules, team roles and hosting permissions.");
    ImGui_SameLine(0,lobby_gap);
    // Keep the layout in the heading. Putting both names into one wrapped
    // caption can shrink the map name to four tiny lines on a 720p screen.
    string heading = "Map";
    string map_name = ready ? LobbyMapLabel(mode) : "Select game";
    string map_hint = "Choose a map, then a stock, mod or saved build.";
    int map_index = ready ? LobbySelectedMap(mode) : -1;
    if(map_index >= 0) {
        LobbyMapChoice@ choice = mode.maps[map_index];
        if(choice.layout != 0) {
            heading += " / " + choice.builtin;
            map_name = choice.title;
        }
        map_hint = map_name + "  /  " + LobbyLayoutDescription(choice);
    }
    if(LobbyCard("map",heading,launcher ? "Chosen by mod" : map_name,ready ? LobbyMapArt(mode) : kLobbyArt+"hills.png",
                 card,lobby_page == lp_maps, ready && editing,focus && lobby_focus_card == card_map))
        LobbyOpen(lp_maps);
    LobbyHint(map_hint);
    ImGui_SameLine(0,lobby_gap);
    if(lobby_voting) {
        bool mine = lobby_party["mine"].asBool();
        bool eligible = lobby_party["eligible"].asBool();
        bool vote = eligible && LobbyCanManageLocal() && !LobbyMigrationBusy() && LobbyGetMap() != "";
        if(LobbyCard("start",!eligible ? "Watching" : mine ? "Unready" : "Ready","","",card,mine,
                     vote,focus && (!editing || lobby_focus_card == card_start)))
            LobbyPartyAction("ready",0,mine ? 0 : 1);
        LobbyHint(!eligible ? "Spectators can watch without voting." :
                  !LobbyCanManageLocal() ? "Your local leader readies everyone on this computer." :
                  mine ? "Withdraw your party's vote and stop the countdown." :
                         "Ready everyone on this computer. The game starts five seconds after the last party is ready.");
    } else {
        bool start = LobbyCard("start",continuing ? "Continue Game" : "Start Game","","",card,false,
                               editing && (launcher ? LobbyCanLaunchMod() : LobbyCanStart()),focus && lobby_focus_card == card_start);
        // Starting a mod consumes the selection. Finish drawing its hint first.
        LobbyHint(launcher ? "Open " + selected_launcher.name + "." : single_player ? "Start the selected game on this computer." :
                  continuing ? "Resume the selected save with this roster." : "Start the selected mode and map with this roster.");
        if(start) {
            if(!StartSelectedLobbyMap()) notice = single_player ? "Could not open the selected level." :
                                                                 "Could not start. Check the selection and connected players.";
        }
    }
    LobbyEndForm();
}

void LobbyGames(float height) {
    array<string> games = {"Campaign", "Arena", "Survival"};
    if(!single_player) games.insertLast("PvP");
    bool can_edit = LobbyEditing();
    int selected = LobbySelectedMode();
    ImGui_TextColored(kLobbyTitle, can_edit ? "Choose a game" : "Waiting for the host to choose a game");
    float width = ImGui_GetContentRegionAvailWidth();
    bool mod_row = lobby_launchers.length() > 0;
    int rows = mod_row ? 3 : 2;
    float card_h = min(width*0.205f, max(58.0f,(height-rows*(ImGui_GetTextLineHeight()+2*lobby_gap))/rows));
    float game_width = floor((width-(games.length()-1)*lobby_gap)/games.length());
    for(uint i = 0; i < games.length(); ++i) {
        if(i != 0) ImGui_SameLine(0,lobby_gap);
        int index = LobbyDefaultMode(games[i]);
        bool active = index >= 0 && index == selected;
        if(LobbyCard("family"+i, "", games[i], index >= 0 ? LobbyGameArt(games[i]) : "",
                     vec2(game_width,card_h), active,can_edit && index >= 0,lobby_focus_choices)) {
            if(active || LobbyChooseMode(index)) LobbyRoot(0);
        }
        LobbyHint(index >= 0 ? "Play " + games[i] + ". Choose a mode and map from the top row." : "The required content is disabled.");
    }
    ImGui_TextColored(kLobbyTitle, "Free play and editing");
    int count = 0;
    for(uint i = 0; i < lobby_modes.length(); ++i) {
        LobbyModeChoice@ mode = lobby_modes[i];
        if(LobbyGame(mode) != "Workshop") continue;
        if(count++ != 0) ImGui_SameLine(0,lobby_gap);
        if(LobbyCard("tool"+i,"", mode.title,mode.thumbnail,vec2(floor((width-2*lobby_gap)/3.0f),card_h),
                     int(i) == selected,can_edit,lobby_focus_choices) && LobbyChooseMode(i)) LobbyRoot(0);
        LobbyHint(LobbyModeSummary(mode.id));
    }
    if(mod_row) {
        ImGui_TextColored(kLobbyTitle, "More from mods");
        float w = floor((width-2*lobby_gap)/3);
        float bar = floor(max(13.0f,16*mp_window_scale));
        LobbyRowBegin("mod_menus",max(52.0f,card_h-bar),w+lobby_gap,bar,lobby_reset_row);
        lobby_reset_row = false;
        for(uint i=0; i<lobby_launchers.length(); ++i) {
            LevelInfo@ menu = lobby_launchers[i];
            if(i > 0) ImGui_SameLine(0,lobby_gap);
            if(LobbyCard("mod_menu"+i,"",menu.name,menu.image,vec2(w,max(52.0f,card_h-bar)),
                         selected_launcher is menu,can_edit)) LobbyQueueMod(menu);
            LobbyHint("Choose " + menu.name + ". Start Game opens its menu on the host. The party joins when the map loads. Some mods assume a single player.");
        }
        LobbyRowEnd();
    }
}

void LobbyModPreview(vec2 size) {
    vec2 a = ImGui_GetCursorScreenPos(), b = a + size;
    LobbyImage(selected_launcher.image,a,b,0.66f);
    vec2 pad(14*mp_window_scale);
    float h = min(size.y*.42f, ImGui_GetTextLineHeight()*1.4f);
    uint clear = ImGui_GetColorU32(vec4(0));
    uint shade = ImGui_GetColorU32(vec4(.014f,.016f,.022f,.97f));
    ImDrawList_AddRectFilledMultiColor(a,b,clear,clear,shade,shade);
    LobbyCaption(selected_launcher.name,vec2(a.x+pad.x,b.y-pad.y-2*h),b-pad-vec2(0,h),vec4(1),true);
    LobbyCaption(LobbyCanLaunchMod() ? "Start Game opens the mod's menu." : "Waiting for the host to choose a map.",
                 vec2(a.x+pad.x,b.y-pad.y-h),b-pad,kLobbyTitle);
    ImGui_Dummy(size);
}

void LobbyPreview(LobbyModeChoice@ mode, vec2 size) {
    vec2 a = ImGui_GetCursorScreenPos(), b = a + size;
    LobbyImage(LobbyMapArt(mode),a,b,0.96f);
    uint clear = ImGui_GetColorU32(vec4(0));
    uint shade = ImGui_GetColorU32(vec4(.014f,.016f,.022f,.97f));
    ImDrawList_AddRectFilledMultiColor(a,b,clear,clear,shade,shade);
    float pad = 17*mp_window_scale;
    float line = min(size.y*.16f, ImGui_GetTextLineHeight()*1.3f);
    vec2 end = b-vec2(pad);
    vec2 start(a.x+pad,end.y-line*3.8f);
    LobbyCaption(LobbyMapLabel(mode), start, vec2(end.x,start.y+line*1.55f),vec4(1),true);
    string variant = LobbyVariant();
    LobbyCaption(mode.title + (variant != "" && variant != "Standard" && variant != "Default" && variant != mode.title ? "  /  " + variant : ""),
                 start+vec2(0,line*1.55f),vec2(end.x,start.y+line*2.7f),kLobbyTitle,true);
    LobbyCaption(LobbyModeSummary(mode.id),start+vec2(0,line*2.7f),end,vec4(0.9f,0.91f,0.92f,1));
    if(have_last_match) LastMatchCard(size);
    else ImGui_Dummy(size);
}

string LobbyLayoutDescription(LobbyMapChoice@ map) {
    if(map.path == "@generate:arena") return "Fight in a new fenced clearing with forest, cover and arena starting positions.";
    if(map.path == "@generate:field" && map.layout == 0) return "A new clearing centred on a farmhouse, old tree, ruin, dry pond or fallen giant.";
    if(map.path.findFirst("@generate:land") == 0)
        return "Generate a square kilometre of terrain with trails and clearings at Start. Saves keep the same landscape.";
    if(map.builtin == "Original") return "The original map with its existing objects and pickups.";
    if(map.builtin == "Bare") return "Start a new build from the terrain alone.";
    if(map.builtin == "PVP") return "Play without level exits or loose weapons.";
    if(map.builtin == "PVP Weapons") return "Play without level exits. Look for a few weapon spawns, including rare finds up high.";
    return map.title;
}

// Keep each row in its own scrolling child. Native horizontal scrolling
// follows directional focus and gives a draggable thumb. Vertical wheel
// ticks over the row move it by one card instead of scrolling the page.
void LobbyRowBegin(const string &in id, float height, float step, float bar, bool reset) {
    ImGui_PushStyleVar(ImGuiStyleVar_WindowPadding,vec2(0));
    ImGui_PushStyleVar(ImGuiStyleVar_ScrollbarSize,bar);
    ImGui_PushStyleColor(ImGuiCol_ScrollbarGrab,vec4(.19f,.45f,.55f,1));
    ImGui_PushStyleColor(ImGuiCol_ScrollbarGrabHovered,kLobbyTitle);
    ImGui_PushStyleColor(ImGuiCol_ScrollbarGrabActive,vec4(.76f,.95f,1,1));
    ImGui_BeginChild("##"+id,vec2(0,height+bar),false,
                     ImGuiWindowFlags_NavFlattened | ImGuiWindowFlags_HorizontalScrollbar);
    if(reset) ImGui_SetScrollX(0);
    else if(ImGui_IsWindowHovered() && ImGui_GetMouseWheel() != 0)
        ImGui_SetScrollX(max(0.0f,min(ImGui_GetScrollMaxX(),ImGui_GetScrollX()-ImGui_GetMouseWheel()*step)));
}

void LobbyRowEnd() {
    ImGui_EndChild();
    ImGui_PopStyleColor(3);
    ImGui_PopStyleVar(2);
}

// Keep the target stable across scrolling and confirmation. A lobby rebuild
// (including host migration) cancels the request in LobbyOpen.
class VariantRemoval {
    string mode, title, path, detail;
    bool opening = true;
    bool cancel = false;
    VariantRemoval(const string &in id, const string &in name, const string &in file = "") {
        mode = id;
        title = name;
        path = file;
        if(file != "") detail = "Map build  /  " + file.substr(12);
        else {
            detail = "Ruleset  /  " + id;
            for(uint i=0; i<lobby_modes.length(); ++i)
                if(lobby_modes[i].id == id) detail = "Ruleset  /  " + lobby_modes[i].title;
        }
    }
}
VariantRemoval@ variant_removal;

// Separate native buttons keep click and controller activation unambiguous.
bool LobbyTrash(int index, vec2 size) {
    ImGui_SameLine(0,2);
    ImGui_PushStyleColor(ImGuiCol_Button,vec4(.20f,.09f,.08f,.96f));
    ImGui_PushStyleColor(ImGuiCol_ButtonHovered,vec4(.51f,.17f,.12f,1));
    ImGui_PushStyleColor(ImGuiCol_ButtonActive,vec4(.69f,.23f,.15f,1));
    bool pressed = ImGui_Button("##trash_variant"+index,size);
    ImGui_PopStyleColor(3);
    if(ImGui_IsItemVisible()) {
        vec2 c = ImGui_GetItemRectMin()+size*.5f;
        float u = min(size.x,size.y)/32.0f;
        uint ink = ImGui_GetColorU32(LobbyHintTarget() ? vec4(1) : vec4(1,.78f,.69f,1));
        ImDrawList_AddLine(c+vec2(-8,-6)*u,c+vec2(8,-6)*u,ink,2*u);
        ImDrawList_AddLine(c+vec2(-3,-9)*u,c+vec2(3,-9)*u,ink,2*u);
        for(int s=-1; s<=1; s+=2) {
            ImDrawList_AddLine(c+vec2(6*s,-4)*u,c+vec2(5*s,8)*u,ink,2*u);
            ImDrawList_AddLine(c+vec2(2*s,-2)*u,c+vec2(2*s,5)*u,ink,1.4f*u);
        }
        ImDrawList_AddLine(c+vec2(-6,8)*u,c+vec2(6,8)*u,ink,2*u);
    }
    return pressed;
}

bool RemoveLobbyVariant(VariantRemoval@ target) {
    if(!LobbyEditing()) return false;
    if(target.path == "") {
        if(!LobbyDeleteModeVariant(target.mode,target.title)) return false;
        if(lobby_page == lp_modes) @lobby_variants = LobbyVariants(target.mode);
        return true;
    }
    int selected = LobbySelectedMode();
    if(selected < 0 || lobby_modes[selected].id != target.mode || lobby_archetype < 0) return false;
    LobbyModeChoice@ mode = lobby_modes[selected];
    // The path may back several competitive modes. Rebuild all catalogues
    // and move an affected selection to its parent (or an available map).
    bool active = LobbyLevelPath(LobbyGetMap()) == target.path;
    string parent = mode.families[lobby_archetype].path;
    if(!LobbyDeleteMapVariant(target.path)) return false;
    LobbyReadModes();
    @mode = lobby_modes[selected];
    mode.GroupMaps();
    lobby_archetype = -1;
    for(uint i=0; i<mode.families.length(); ++i)
        if(mode.families[i].path == parent) lobby_archetype = int(i);
    if(active) {
        if(lobby_archetype < 0 || !LobbyChooseMap(selected,mode.families[lobby_archetype].variants[0]))
            LobbyChooseMode(selected);
    }
    map_filter = "";
    lobby_focus_choices = true;
    return true;
}

void DrawVariantRemoval(float scale) {
    if(variant_removal is null) return;
    VariantRemoval@ target = variant_removal;
    string popup = "Delete variant?";
    if(target.opening) ImGui_OpenPopup(popup);
    vec2 screen = ImGui_GetDisplaySize();
    vec2 size(min(screen.x-24,max(400.0f,560*scale)),min(screen.y-24,max(178.0f,218*scale)));
    ImGui_SetNextWindowPos((screen-size)*.5f,ImGuiSetCond_Always);
    ImGui_SetNextWindowSize(size,ImGuiSetCond_Always);
    if(ImGui_BeginPopupModal(popup,ImGuiWindowFlags_NoMove | ImGuiWindowFlags_NoResize | ImGuiWindowFlags_NoSavedSettings)) {
        MPWindowScale(scale);
        MPPanelBackground();
        float width = ImGui_GetContentRegionAvailWidth();
        vec2 a = ImGui_GetCursorScreenPos();
        vec2 label(width,58*scale);
        LobbyCaption(target.title,a,a+label,vec4(1),true,true);
        ImGui_Dummy(label);
        a = ImGui_GetCursorScreenPos();
        vec2 info(width,ImGui_GetTextLineHeight());
        LobbyCaption(target.detail,a,a+info,kLobbyDim);
        ImGui_Dummy(info);
        ImGui_TextColored(kLobbyWarn,"This cannot be undone.");
        ImGui_Separator();
        vec2 button((width-lobby_gap)*.5f,38*scale);
        bool cancel = ImGui_Button("Cancel",button);
        if(target.opening) {
            ImGui_SetItemDefaultFocus();
            ImGui_SetKeyboardFocusHere(-1);
            target.opening = false;
        }
        ImGui_SameLine(0,lobby_gap);
        ImGui_PushStyleColor(ImGuiCol_Button,vec4(.52f,.15f,.11f,1));
        bool confirm = ImGui_Button("Delete",button);
        ImGui_PopStyleColor();
        bool dismissed = cancel || target.cancel || !LobbyEditing() ||
                         ImGui_IsKeyPressed(ImGui_GetKeyIndex(ImGuiKey_Escape),false);
        if(dismissed || confirm) {
            if(!dismissed)
                notice = RemoveLobbyVariant(target) ? "" : "Could not delete this variant.";
            ImGui_CloseCurrentPopup();
            @variant_removal = null;
        }
        ImGui_EndPopup();
    }
}

void LobbyBrowse(int selected, vec2 area) {
    LobbyModeChoice@ mode = lobby_modes[selected];
    bool maps = lobby_page == lp_maps;
    array<int> entries;
    int count = max(3,min(6,int((area.x+lobby_gap)/(160.0f*mp_window_scale))));
    if(maps) {
        mode.GroupMaps();
        if(mode.MatchingMaps(map_filter).length() != 0) entries.insertLast(-2);
        for(uint i = 0; i < mode.families.length(); ++i) {
            LobbyMapFamily@ group = mode.families[i];
            bool match = map_filter == "" || ToLowerCase(group.title).findFirst(ToLowerCase(map_filter)) >= 0;
            for(uint j = 0; !match && j < group.variants.length(); ++j)
                match = ToLowerCase(mode.maps[group.variants[j]].title).findFirst(ToLowerCase(map_filter)) >= 0;
            if(match) entries.insertLast(int(i));
        }
    } else {
        for(uint i=0; i<lobby_modes.length(); ++i)
            if(LobbyGame(lobby_modes[i]) == LobbyGame(mode)) entries.insertLast(int(i));
    }

    if(ImGui_Button("Back")) { LobbyBack(); return; }
    ImGui_SameLine();
    ImGui_TextColored(kLobbyTitle, maps ? "Maps" : "Modes");
    if(maps) {
        ImGui_SameLine();
        if(ImGui_GetContentRegionAvailWidth() > 260*mp_window_scale) {
            ImGui_TextColored(kLobbyDim, "Filter");
            ImGui_SameLine();
        }
        ImGui_PushItemWidth(-1);
        bool filtered = ImGui_InputText("##map_search",map_filter,128);
        ImGui_PopItemWidth();
        LobbyHint("Filter maps and saved builds by name.");
        if(filtered) {
            lobby_archetype = -1;
            lobby_reset_row = true;
            return;
        }
    }
    if(entries.length() == 0) { ImGui_TextColored(kLobbyDim,"No matching maps"); return; }
    float width = floor((area.x-(count-1)*lobby_gap)/count);
    float bar = floor(max(13.0f,16*mp_window_scale));
    float height = max(42.0f,min(width*.94f,floor((area.y-2*ImGui_GetFrameHeight()-4*lobby_gap)*.5f)-bar));
    int chosen = -1;
    int current_map = maps ? LobbySelectedMap(mode) : -1;
    LobbyRowBegin("archetypes",height,width+lobby_gap,bar,lobby_reset_row);
    lobby_reset_row = false;
    for(uint i = 0; i < entries.length(); ++i) {
        if(i != 0) ImGui_SameLine(0,lobby_gap);
        int id = entries[i];
        string title, art, hint;
        bool active = false;
        bool unlocked = true;
        if(id == -2) {
            title = "Random map";
            art = kLobbyArt+"hills.png";
            active = LobbyGetMap().findFirst(kRandomMapPrefix) == 0;
            hint = "Draw from the filtered maps when the game starts.";
        } else if(maps) {
            LobbyMapFamily@ group = mode.families[id];
            title = group.title;
            art = group.thumbnail;
            active = group.variants.find(current_map) >= 0;
            unlocked = mode.maps[group.variants[0]].unlocked;
            hint = title + "  /  " + group.variants.length() + (group.variants.length() == 1 ? " layout" : " layouts");
            if(group.path.findFirst("@generate:") == 0) hint = LobbyLayoutDescription(mode.maps[group.variants[0]]);
            if(!unlocked) {
                title = "Locked  /  " + title;
                hint = "Advance through the campaign to unlock this chapter.";
            }
        } else {
            title = lobby_modes[id].title;
            art = lobby_modes[id].thumbnail;
            active = selected == id;
            hint = LobbyModeSummary(lobby_modes[id].id);
        }
        if(LobbyCard("archetype"+id,"",title,art,vec2(width,height),
                     lobby_archetype >= 0 ? id == lobby_archetype : active,LobbyEditing() && unlocked,
                     lobby_focus_choices && lobby_archetype < 0 &&
                     (lobby_restore_card < 0 || lobby_restore_card == id))) chosen = id;
        LobbyHint(hint);
    }
    LobbyRowEnd();
    if(chosen == -2) {
        if(LobbyChooseRandomMap(selected,map_filter)) LobbyRoot(card_map);
        return;
    }
    if(chosen >= 0) {
        lobby_archetype = chosen;
        lobby_restore_card = -1;
        lobby_focus_choices = true;
        @lobby_variants = maps ? null : LobbyVariants(lobby_modes[chosen].id);
        lobby_builtin_count = maps ? 0 : LobbyBuiltinVariantCount(lobby_modes[chosen].id);
    }
    if(lobby_archetype < 0) {
        ImGui_TextColored(kLobbyDim, maps ? "Select a map to see its layouts." : "Select a mode to see its rulesets.");
        return;
    }
    LobbyMapFamily@ group;
    if(maps) @group = mode.families[lobby_archetype];
    int n = maps ? int(group.variants.length()) : int(lobby_variants.length());
    ImGui_AlignTextToFramePadding();
    ImGui_TextColored(kLobbyTitle,maps ? "Map variants" : "Mode variants");
    if(n == 0) { ImGui_TextColored(kLobbyDim,"No variants available."); return; }
    string variant = maps ? "" : LobbyVariant();
    LobbyRowBegin("variants",height,width+lobby_gap,bar,chosen >= 0);
    for(int i = 0; i < n; ++i) {
        if(i != 0) ImGui_SameLine(0,lobby_gap);
        string title, art;
        bool active = false;
        if(maps) {
            LobbyMapChoice@ map = mode.maps[group.variants[i]];
            title = map.builtin != "" ? map.builtin : map.save_name;
            art = group.thumbnail;
            active = group.variants[i] == current_map;
        } else {
            title = lobby_variants[i];
            art = lobby_modes[lobby_archetype].thumbnail;
            active = selected == lobby_archetype && title == variant;
        }
        bool built_in = maps ? mode.maps[group.variants[i]].builtin != "" : i < lobby_builtin_count;
        bool modded = maps && mode.maps[group.variants[i]].layout >= 2;
        bool removable = LobbyEditing() && !built_in && (!maps || mode.maps[group.variants[i]].save_name != "");
        float trash = removable ? min(width*.27f,max(27.0f,36*mp_window_scale)) : 0;
        float card = removable ? width-trash-2 : width;
        if(LobbyCard("variant"+i,"",title,art,vec2(card,height),active,LobbyEditing(),lobby_focus_choices,built_in,modded)) {
            LobbyRowEnd();
            bool applied = maps ? LobbyChooseMap(selected,group.variants[i]) :
                ((selected == lobby_archetype || LobbyChooseMode(lobby_archetype)) && LobbyApplyVariant(title));
            if(applied) LobbyRoot(maps ? card_map : card_mode);
            else notice = "That variant is unavailable.";
            return;
        }
        if(LobbyHintTarget()) {
            string hint = maps ? LobbyLayoutDescription(mode.maps[group.variants[i]]) :
                                 LobbyVariantDescription(lobby_modes[lobby_archetype].id,title);
            if(hint == "") hint = LobbyModeSummary(lobby_modes[lobby_archetype].id);
            lobby_visible_hint = (modded ? "Mod · Competitive modes" : built_in ? "Built-in" : single_player ? "Saved" : "Host save") + "  /  " + title + "   /   " + hint;
        }
        if(removable) {
            if(LobbyTrash(i,vec2(trash,height))) {
                string file = maps ? mode.maps[group.variants[i]].path : "";
                @variant_removal = VariantRemoval(maps ? mode.id : lobby_modes[lobby_archetype].id,title,file);
            }
            LobbyHint("Delete " + title + " from your saved variants.");
        }
    }
    LobbyRowEnd();
}
