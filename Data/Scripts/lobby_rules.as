// Rules share one navigation stack. A slash in an option path creates a submenu.
// License: Apache-2.0.
bool LobbyHasDifficulty() {
    return LobbyModeIsCampaign() || LobbyModeIsArena() || LobbyGetMode() == "survival" || LobbyGetMode() == "wolfire_survivors";
}

// A script-driven campaign owns its map choice but can still use the
// lobby's team rules, difficulty and any options registered for its ID.
bool LobbyHasRules() {
    return !LobbyGetBuildMode() && (LobbySelectedMode() >= 0 ||
        (!single_player && selected_launcher !is null && selected_launcher.campaign_id != ""));
}

void LobbyEditOption(const string &in key, int value) {
    if(LobbySetModeSetting(key,value)) {
        lobby_options_revision = lobby_revision-1;
        notice = "";
    } else notice = "That option could not be changed.";
}

// SetKeyboardFocusHere() skips buttons to find a text input. In Survival it
// used to jump past Difficulty and start editing the seed on page entry.
bool lobby_focus_rule = false;
void LobbyFocusRule() {
    if(!lobby_focus_rule) return;
    ImGui_SetKeyboardFocusHere(-1);
    ImGui_SetItemDefaultFocus();
    lobby_focus_rule = false;
}

bool LobbyOptionRow(const string &in id, const string &in label, const string &in value,
                    const string &in description) {
    float width = ImGui_GetContentRegionAvailWidth();
    bool picked = ImGui_Button("##"+id,vec2(-1, max(37.0f*mp_window_scale,ImGui_GetFrameHeight())));
    LobbyFocusRule();
    bool active = mp_pointer_active ? ImGui_IsItemHovered() : ImGui_IsItemFocused();
    vec2 a = ImGui_GetItemRectMin(), b = ImGui_GetItemRectMax();
    if(active) {
        mp_frame_hover = ImGui_GetID("##"+id);
        ImDrawList_AddRectFilled(a,vec2(a.x+3,b.y),ImGui_GetColorU32(kLobbyTitle));
    }
    float split = b.x - (value == ">" ? 36*mp_window_scale : width*.33f);
    LobbyCaption(label, a + vec2(12,0), vec2(split-10,b.y), active ? vec4(1) : kLobbyTitle);
    LobbyCaption(value,vec2(split,a.y),b-vec2(8,0),vec4(1));
    LobbyHint(description);
    if(picked) PlaySoundGroup("Data/Sounds/hit/hit_hard.xml");
    return picked;
}

void LobbyOptionControl(const LobbyOption &in option) {
    if(option.key == "progression_timer" && LobbyGetModeSetting("progression_shop_anytime") != 0) return;
    if(option.key == "progression_shared_xp" && LobbyGetModeSetting("progression_shared_choices") != 0) return;
    bool stream = LobbyGetMode() == "wolfire_survivors";
    array<string>@ choices = option.Choices();
    int value = LobbyGetModeSetting(option.key);
    string help = option.description == "" ? option.label : option.description;
    string caption = option.label;
    if(option.key == "og-online-survival.boss_frequency")
        caption = stream ? "Boss interval (minutes)" : "Boss interval (batteries)";
    ImGui_PushID(option.key);
    if(choices.length() == 2 && choices[0] == "Off" && choices[1] == "On") {
        if(LobbyOptionRow("toggle", caption, value != 0 ? "On" : "Off",help))
            LobbyEditOption(option.key, value == 0 ? 1 : 0);
    } else {
        float width = ImGui_GetContentRegionAvailWidth();
        float left = floor(width * (choices.length() == 0 ? .32f : .53f));
        float line = ImGui_GetFrameHeight()+4.0f;
        vec2 a = ImGui_GetCursorScreenPos();
        ImGui_Dummy(vec2(left,line));
        LobbyCaption(caption, a+vec2(12,0), a+vec2(left,line),kLobbyTitle);
        LobbyHint(help);
        ImGui_SameLine(0,lobby_gap);
        if(choices.length() == 0) {
            float button = min(width*.30f,ImGui_CalcTextSize("Randomize seed").x + 24);
            ImGui_PushItemWidth(max(48.0f,ImGui_GetContentRegionAvailWidth()-button-lobby_gap));
            if(ImGui_InputInt("##seed",value,0,0)) LobbyEditOption(option.key,max(0,value));
            ImGui_PopItemWidth();
            LobbyHint(help);
            ImGui_SameLine(0,lobby_gap);
            if(ImGui_Button("Randomize seed", vec2(button,0))) LobbyEditOption(option.key,LobbyNewSeed(value));
            LobbyHint("Choose another random seed.");
        } else {
            ImGui_PushItemWidth(-1);
            if(MPCombo("##choice",value,choices)) LobbyEditOption(option.key,value);
            LobbyFocusRule();
            ImGui_PopItemWidth();
            LobbyHint(help);
        }
    }
    ImGui_PopID();
}

// A column is an earning event. The built-in destinations and any mod
// wallets for that event use ordinary lobby settings, so each checkbox
// travels with the host's ruleset and saved variants.
const string currency_path = "Currency rewards";
const array<string> reward_events = {"damage","kill","sale","checkpoint","round","match"};

string RewardHeading(uint index) {
    bool survival = LobbyGetMode()=="survival";
    if(index==0) return "Damage dealt";
    if(index==1) return "Kills";
    if(index==2) return "Weapon sales";
    if(index==3) return "Checkpoints";
    if(index==4) return survival ? "Waves cleared" : "Round wins";
    return survival ? "Batteries cleared" : "Match wins";
}

bool RewardSetting(const LobbyOption &in option, const string &in source) {
    if(option.path != currency_path) return false;
    string base = "progression_gain_" + source;
    return option.key == base || option.key == base + "_coins" ||
           option.key.findFirst(".income." + source + ".") > 0;
}

void LobbyCurrencies() {
    float line = ImGui_GetFrameHeight() + 6*mp_window_scale;
    float gap = max(8.0f,lobby_gap);
    float column = max(174.0f*mp_window_scale,ImGui_CalcTextSize("Batteries cleared").x+gap*3);
    int rows = 1;
    array<array<uint>> columns(reward_events.length());
    for(uint i=0; i<reward_events.length(); ++i) {
        string base = "progression_gain_" + reward_events[i];
        uint builtins = 0;
        for(uint j=0; j<lobby_options.length(); ++j) {
            LobbyOption option = lobby_options[j];
            if(!RewardSetting(option,reward_events[i])) continue;
            // Keep coins and XP aligned even when a mod that loads first
            // supplies a wallet for only one source.
            if(option.key == base+"_coins") {
                columns[i].insertAt(0,j);
                ++builtins;
            } else if(option.key == base) columns[i].insertAt(builtins++,j);
            else columns[i].insertLast(j);
            column = max(column,ImGui_CalcTextSize(option.label).x + gap*3 + line);
        }
        rows = max(rows,int(columns[i].length()));
    }
    ImGui_TextWrapped("Check every wallet that should receive each reward.");
    ImGui_Spacing();
    LobbyRowBegin("currency_sources",line*(rows+2),column+gap,max(11.0f,14*mp_window_scale),lobby_focus_rule);
    ImGui_PushStyleColor(ImGuiCol_FrameBg,vec4(.13f,.19f,.24f,.95f));
    ImGui_PushStyleColor(ImGuiCol_FrameBgHovered,vec4(.23f,.39f,.47f,1));
    ImGui_PushStyleColor(ImGuiCol_FrameBgActive,vec4(.17f,.47f,.58f,1));
    int visible = 0;
    for(uint i=0; i<columns.length(); ++i) {
        if(columns[i].length()==0) continue;
        if(visible++>0) ImGui_SameLine(0,gap);
        ImGui_BeginGroup();
        vec2 a=ImGui_GetCursorScreenPos();
        ImGui_Dummy(vec2(column,line));
        ImDrawList_AddRectFilled(a,a+vec2(column,line),ImGui_GetColorU32(vec4(.10f,.20f,.23f,.89f)));
        LobbyCaption(RewardHeading(i),a+vec2(gap,0),a+vec2(column-gap,line),kLobbyTitle);
        string base = "progression_gain_" + reward_events[i];
        for(uint j=0; j<columns[i].length(); ++j) {
            LobbyOption option = lobby_options[columns[i][j]];
            ImGui_PushID(option.key);
            bool on = LobbyGetModeSetting(option.key)!=0;
            bool active = (option.key!=base || LobbyGetModeSetting("progression_levels")!=0) &&
                          (option.key!=base+"_coins" || LobbyGetModeSetting("progression_shop")!=0);
            if(ImGui_Checkbox(option.label,on)) LobbyEditOption(option.key,on?1:0);
            LobbyFocusRule();
            LobbyHint(option.description + (active ? "" : " This wallet is disabled. Your selection will apply when enabled."));
            ImGui_PopID();
        }
        ImGui_EndGroup();
    }
    ImGui_PopStyleColor(3);
    LobbyRowEnd();
}

void LobbyRulesList() {
    bool root = lobby_path == "";
    bool mode = LobbyHasRules();
    if(root && mode && LobbyHasDifficulty()) {
        if(LobbyOptionRow("difficulty","Difficulty",LobbyScalingDifficulty() ? "Scaling" : GetConfigValueString("difficulty_preset"),
                          "Select a difficulty preset and configure optional enemy scaling.")) {
            LobbyOpen(lp_difficulty);
            return;
        }
    }
    if(mode) {
        // Lobby settings change with the selected mode and with dependent
        // toggles. Avoid rebuilding all trait choices on every draw.
        if(lobby_options is null || lobby_options_revision != lobby_revision) {
            @lobby_options = LobbyModOptions();
            lobby_options_revision = lobby_revision;
        }
        string prefix = root ? "" : lobby_path + "/";
        array<string> folders;
        for(uint i=0; i<lobby_options.length(); ++i) {
            string path = lobby_options[i].path;
            if(path.length() <= prefix.length() || path.findFirst(prefix) != 0) continue;
            string child = path.substr(prefix.length());
            int slash = child.findFirst("/");
            if(slash >= 0) child = child.substr(0,slash);
            if(child == "" || folders.find(child) >= 0) continue;
            folders.insertLast(child);
            if(child == currency_path && LobbyGetModeSetting("progression")==0) continue;
            string hint = child == currency_path ? "Choose which events grant XP, coins and other currencies." : "Configure " + child + ".";
            if(ToLowerCase(child).findFirst("traits") >= 0 && ToLowerCase(child) != "player traits")
                hint = "Choose overrides for " + child + ". Unchanged values inherit from the previous layer.";
            if(LobbyOptionRow("sub/"+child,child,">",hint)) {
                lobby_path = prefix+child;
                focus_lobby_form = true;
                return;
            }
        }
        ImGui_BeginDisabled(!LobbyEditing());
        if(lobby_path == currency_path) LobbyCurrencies();
        else for(uint i=0; i<lobby_options.length(); ++i) {
            if(lobby_options[i].path == lobby_path) LobbyOptionControl(lobby_options[i]);
        }
        if(root && LobbyModeIsArena() && (!single_player || LobbyGetModeSetting("progression") != 0)) {
            bool random = ConfigHasKey("oo_arena_random") && GetConfigValueBool("oo_arena_random");
            if(LobbyOptionRow("arena_random","Arena randomizer",random ? "On" : "Off",
                              "Randomize Arena fighters' species, appearance and equipment.")) {
                SetConfigValueBool("oo_arena_random",!random);
                SaveConfig();
            }
        }
        ImGui_EndDisabled();
    }
    if(root) {
        if(single_player) {
            if(mode) LobbyArmorOptions();
            bool honour = LobbyGetHonourMode();
            if(LobbyOptionRow("honour","Honour mode",honour ? "On" : "Off",
                              "Disable manual saves and autosaves for this game.")) LobbySetHonourMode(!honour);
        }
        if(!single_player && mode && LobbyOptionRow("teams","Team roles and rosters",">","Review team rosters and configure per-team roles.")) {
            LobbyOpen(lp_teams);
            return;
        }
        if(!single_player && LobbyOptionRow("session","Hosting options",">","Manage session permissions, bots, invites and teams.")) {
            LobbyOpen(lp_host);
            return;
        }
        if(mode && selected_launcher is null && LobbyEditing() && LobbyVariantIsCustom(LobbyVariant()) &&
           LobbyOptionRow("delete","Delete current variant",">","Delete this ruleset from your saved variants.")) {
            @variant_removal = VariantRemoval(LobbyGetMode(),LobbyVariant());
            return;
        }
    }
    if(LobbyOptionRow("accept",root ? "Accept options" : "Done",">","Return with the current settings.")) LobbyBack();
}

void LobbyVariantEditor() {
    ImGui_BeginDisabled(!LobbyEditing());
    if(lobby_overwrite) {
        ImGui_TextWrapped("Replace " + lobby_rules_name + "?");
        ImGui_TextColored(kLobbyWarn, "This changes the saved ruleset.");
        if(ImGui_Button("Cancel")) {
            lobby_overwrite = false;
            ImGui_EndDisabled();
            return;
        }
        ImGui_SameLine();
        if(ImGui_Button("Replace")) {
            if(LobbySaveVariant(lobby_rules_name,lobby_rules_description)) LobbyBack();
            else notice = "Could not change this variant.";
        }
    } else {
        ImGui_TextColored(kLobbyTitle,"Ruleset name");
        ImGui_PushItemWidth(-1);
        bool next = ImGui_InputText("##variant_name",lobby_rules_name,64,ImGuiInputTextFlags_EnterReturnsTrue);
        LobbyHint("Choose a name for this ruleset. Built-in variants cannot be replaced.");
        ImGui_TextColored(kLobbyTitle,"Description (optional)");
        if(next) ImGui_SetKeyboardFocusHere();
        ImGui_InputTextMultiline("##variant_description",lobby_rules_description,513,
                                 vec2(-1,ImGui_GetTextLineHeight()*3+14));
        LobbyHint("Describe how to play this variant. This text appears when browsing the mode's rulesets.");
        ImGui_PopItemWidth();
        if(LobbyCurrentLocalPlayerIndex() != GetLocalKeyboardPlayerIndex()) {
            if(ImGui_Button(lobby_typing_description ? "Editing description  /  Switch to name" :
                                                       "Editing name  /  Switch to description",vec2(-1,0)))
                lobby_typing_description = !lobby_typing_description;
            string draft = lobby_typing_description ? lobby_rules_description : lobby_rules_name;
            uint limit = lobby_typing_description ? 512 : 63;
            string keys = "ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";
            float unit = floor((ImGui_GetContentRegionAvailWidth()-8*lobby_gap)/9);
            for(uint i=0; i<keys.length(); ++i) {
                if(i%9 != 0) ImGui_SameLine(0,lobby_gap);
                if(ImGui_Button(keys.substr(i,1),vec2(unit,0)) && draft.length()<limit)
                    draft += keys.substr(i,1);
            }
            if(ImGui_Button("Space") && draft.length()<limit) draft += " ";
            ImGui_SameLine();
            if(ImGui_Button("Erase") && draft != "") {
                uint end = draft.length()-1;
                while(end>0 && (draft[end] & 0xC0)==0x80) --end;
                draft.resize(end);
            }
            if(lobby_typing_description) lobby_rules_description = draft;
            else lobby_rules_name = draft;
        }
        if(ImGui_Button("Save variant",vec2(-1,40*mp_window_scale))) {
            if(lobby_rules_name == "") notice = "Enter a variant name.";
            else if(LobbyVariantIsCustom(lobby_rules_name)) lobby_overwrite = true;
            else if(LobbySaveVariant(lobby_rules_name,lobby_rules_description)) LobbyBack();
            else notice = "Use a different name for this ruleset.";
        }
    }
    ImGui_EndDisabled();
}

void LobbyRulesScreen(float scale) {
    bool saving = lobby_page == lp_save;
    bool save = lobby_page == lp_options && LobbyEditing() && LobbySelectedMode() >= 0 && !LobbyGetBuildMode();
    string title = lobby_page == lp_difficulty ? "Difficulty" : lobby_page == lp_host ? "Hosting options" :
                   lobby_page == lp_teams ? "Teams" : saving ? "Saved rulesets" :
                   lobby_path == "" ? "Options" : lobby_path;
    if(ImGui_Button("Back")) { LobbyBack(); return; }
    ImGui_SameLine(0,lobby_gap);
    float w = ImGui_GetContentRegionAvailWidth() - (save ? ImGui_CalcTextSize("Save variant").x+20+lobby_gap : 0);
    vec2 a = ImGui_GetCursorScreenPos();
    ImGui_Dummy(vec2(w,ImGui_GetFrameHeight()));
    LobbyCaption(title,a,a+vec2(w,ImGui_GetFrameHeight()),vec4(1),true);
    if(save) {
        ImGui_SameLine(0,lobby_gap);
        if(ImGui_Button("Save variant")) {
            lobby_rules_name = LobbyVariantIsCustom(LobbyVariant()) ? LobbyVariant() : "";
            lobby_rules_description = lobby_rules_name == "" ? "" : LobbyVariantDescription(LobbyGetMode(),lobby_rules_name);
            lobby_typing_description = false;
            LobbyOpen(lp_save);
            return;
        }
        LobbyHint("Save the current rules and a description under this mode.");
    }
    ImGui_PushStyleVar(ImGuiStyleVar_ItemSpacing,vec2(lobby_gap,4*scale));
    string panel = lobby_page == lp_host ? "hosting" : lobby_page == lp_teams ? "teams" :
                   lobby_page == lp_difficulty ? "difficulty" : saving ? "saved" : "options";
    ImGui_BeginChild("##rules/"+panel+"/"+lobby_path,vec2(0),false,ImGuiWindowFlags_NavFlattened);
    MPWindowScale(1);
    if(focus_lobby_form) {
        ImGui_SetWindowFocus();
        ImGui_SetScrollY(0);
        lobby_focus_rule = lobby_page == lp_options && !mp_pointer_active;
        if(lobby_page == lp_save && LobbyCurrentLocalPlayerIndex() == GetLocalKeyboardPlayerIndex())
            ImGui_SetKeyboardFocusHere();
        focus_lobby_form = false;
    }
    if(lobby_page == lp_host) LobbyHostingItems(scale,LobbySelectedMode() >= 0 || LobbyHasRules());
    else if(lobby_page == lp_teams) LobbyTeamItems();
    else if(lobby_page == lp_difficulty) {
        ImGui_BeginDisabled(!LobbyEditing());
        DrawLobbyDifficultyMode();
        DrawLobbyBaseDifficulty();
        DrawLobbyScalingControls();
        ImGui_EndDisabled();
    } else if(saving) LobbyVariantEditor();
    else LobbyRulesList();
    lobby_focus_rule = false;
    ImGui_EndChild();
    ImGui_PopStyleVar();
    MPWindowScale(scale);
}
