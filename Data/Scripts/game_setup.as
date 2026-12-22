// The offline game picker and multiplayer lobby share cards and rules.
// License: Apache-2.0.
#include "menu_common.as"
#include "multiplayer_menu_style.as"
#include "music_load.as"
#include "multiplayer_lobby_modes.as"
#include "lobby_difficulty.as"
#include "lobby_profiles.as"
#include "lobby_cards.as"
#include "lobby_rules.as"

MusicLoad ml("Data/Music/menu.xml");
IMGUI@ imGUI;
const vec4 kLobbyTitle = vec4(0.38f, 0.84f, 0.98f, 1.0f);
const vec4 kLobbyDim = vec4(0.67f, 0.77f, 0.81f, 1.0f);
const vec4 kLobbyWarn = vec4(1.0f, 0.65f, 0.4f, 1.0f);
array<LobbyPlayer> lobby_players;
uint lobby_revision = 0;
string lobby_displayed_mode;
string map_filter;
string notice;
bool leave_denied = false;
int editing_name = -1;
string name_buffer;
bool name_keyboard_open = false;
bool focus_lobby_form = true;
int lobby_leader_input = -1;
string lobby_visible_hint;
bool lobby_add_as_bot = true;

bool HasFocus() { return false; }

bool CanGoBack() {
    if(HasPopup()) {
        RemovePopup();
        return false;
    }
    if(new_profile_seat >= 0) { new_profile_seat = -1; return false; }
    if(editing_name >= 0) {
        editing_name = -1;
        return false;
    }
    if(LobbyBack()) return false;
    if(single_player || LobbyTryLeave()) return true;
    notice = "Use the lobby host's or local leader's controller to leave.";
    leave_denied = true;
    return false;
}

void Initialize() {
    ClearControllerItems();
    @imGUI = CreateIMGUI();
    imGUI.setup();
    // Returning from an offline level or a standalone mod menu recreates
    // the private party here. A live lobby already owns its roster.
    if(!single_player && !Online_IsActive() && !LobbyMigrationBusy() && !LobbyBeginHost(true)) {
        this_ui.SendCallback("back_to_main_menu");
        return;
    }
    if(single_player && !BeginSinglePlayerSetup()) {
        // An existing network session owns its selections until it closes.
        this_ui.SendCallback("back");
        return;
    }
    lobby_leader_input = LobbyGetLocalLeaderInputID();
    SetControllerPlayer(lobby_leader_input);
    setBackGround();
    PlaySong("overgrowth_main");
    LobbyReadModes();
    LobbyRoot(0);
    if(!single_player) lobby_players = LobbyPlayers();
    lobby_revision = LobbySnapshotRevision();
    lobby_displayed_mode = LobbyGetMode();
    focus_lobby_form = true;
}

void Dispose() {
    if(single_player) CancelSinglePlayerSetup();
    ClearControllerItems();
    imGUI.clear();
    lobby_modes.resize(0);
    profile_rows.resize(0);
    lobby_images.resize(0);
    @lobby_options = null;
    @lobby_variants = null;
}

void Update() {
    if(!single_player) LobbyUpdate();
    if(lobby_leader_input != LobbyGetLocalLeaderInputID()) {
        lobby_leader_input = LobbyGetLocalLeaderInputID();
        SetControllerPlayer(lobby_leader_input);
        focus_lobby_form = true;
        editing_name = -1;
    }
    // Native Dear ImGui records whichever local controller actually acted.
    // Keep legacy popup/back handling on that same physical input too.
    int current_input = LobbyGetCurrentInputID();
    if(current_input >= 0 && controller_player != current_input) SetControllerPlayer(current_input);
    if(leave_denied && LobbyCanLeave()) {
        notice = "";
        leave_denied = false;
    }
    if(HasPopup()) {
        if(!single_player) LobbySetJoinInputEnabled(false);
        UpdateController();
        imGUI.update();
        return;
    }
    if(!single_player && !Online_IsActive() && !LobbyMigrationBusy()) {
        this_ui.SendCallback("back_to_main_menu");
        return;
    }
    UpdateKeyboardMouse();
    imGUI.update();
    if(GetInputPressed(controller_player, "menu_cancel")) {
        if(new_profile_seat >= 0) new_profile_seat = -1;
        else if(editing_name >= 0) editing_name = -1;
        else if(!ImGui_IsAnyPopupOpen()) this_ui.SendCallback("back");
    }
    uint revision = LobbySnapshotRevision();
    if(single_player) {
        lobby_revision = revision;
        return;
    }
    if(revision != lobby_revision || lobby_players.length() == 0) {
        bool restored_mode = LobbyGetSaveSlot() >= 0 && LobbySelectedMode() < 0;
        bool rebuild = !LobbyMigrationBusy() && (lobby_maps_from_host != Online_IsHosting() || restored_mode);
        if(rebuild) LobbyReadModes();
        lobby_players = LobbyPlayers();
        lobby_revision = revision;
        string mode = LobbyGetMode();
        if(rebuild || mode != lobby_displayed_mode) {
            // Host migration can replace the map catalog, invalidating a pending selection.
            LobbyRoot(lobby_page == lp_root && LobbySelectedMode() >= 0 ? lobby_focus_card : 0);
            lobby_displayed_mode = mode;
        }
    }
    LobbySetJoinInputEnabled(!LobbyMigrationBusy() && editing_name < 0 && new_profile_seat < 0 && !ImGui_IsAnyItemActive() && !ImGui_IsAnyPopupOpen());
}

void Resize() { imGUI.doScreenResize(); setBackGround(); }
void ScriptReloaded() { Dispose(); Initialize(); }
void Draw() {}
void Init(string str) {}

int LocalPlayers() {
    int count = 0;
    for(uint i = 0; i < lobby_players.length(); ++i) {
        if(lobby_players[i].local && !lobby_players[i].bot) {
            ++count;
        }
    }
    return count;
}

string LobbyShortName(const string &in name) {
    if(name.length() <= 16) return name;
    uint end = 13;
    while(end > 0 && (name[end] & 0xC0) == 0x80) --end;
    return name.substr(0, end) + "...";
}

string LobbyRoleSummary() {
    string actor = "Player " + (LobbyCurrentLocalPlayerIndex() + 1);
    string host = "unassigned";
    string leader = "unassigned";
    uint current = LobbyCurrentPlayerID();
    for(uint i = 0; i < lobby_players.length(); ++i) {
        LobbyPlayer player = lobby_players[i];
        if(player.id == current) actor = LobbyShortName(player.name);
        if(player.host) host = LobbyShortName(player.name);
        if(player.local && player.leader) leader = LobbyShortName(player.name);
    }
    return "Menu: " + actor + "  /  Host: " + host + "  /  Local leader: " + leader;
}

void LobbyForm(const string &in title, const vec2 &in position, const vec2 &in size, float scale) {
    ImGui_SetNextWindowPos(position, ImGuiSetCond_Always);
    ImGui_SetNextWindowSize(size, ImGuiSetCond_Always);
    int flags = ImGuiWindowFlags_NoResize | ImGuiWindowFlags_NoMove |
        ImGuiWindowFlags_NoCollapse | ImGuiWindowFlags_NoSavedSettings |
        ImGuiWindowFlags_NoFocusOnAppearing | ImGuiWindowFlags_NoTitleBar;
    if(editing_name < 0) flags |= ImGuiWindowFlags_LinkNavigation;
    ImGui_Begin(title, flags);
    MPWindowScale(scale);
    vec2 origin = ImGui_GetWindowPos();
    ImDrawList_AddRectFilled(origin, origin+ImGui_GetWindowSize(),
        ImGui_GetColorU32(vec4(0.018f,0.043f,0.066f,0.91f)));
    ImGui_PushTextWrapPos(0.0f);
}

void LobbyEndForm() {
    ImGui_PopTextWrapPos();
    ImGui_End();
}

bool LobbyHintTarget() {
    // Disabled controls still explain their permissions. Use window-aware
    // item bounds because IsItemHovered deliberately excludes disabled items.
    vec2 a = ImGui_GetItemRectMin();
    vec2 b = ImGui_GetItemRectMax();
    return mp_pointer_active ? (ImGui_IsWindowHovered() && ImGui_IsMouseHoveringRect(a, b, true))
                             : ImGui_IsItemFocused();
}

void LobbyHint(const string &in description) {
    if(LobbyHintTarget()) lobby_visible_hint = description;
}

// A single fixed footer serves the cards, settings and roster. Draw it last
// so a highlight in any panel can change the explanation this frame.
void DrawLobbyHint(vec2 a, vec2 size, float scale) {
    string description = lobby_visible_hint;
    if(description == "") {
        if(lobby_page == lp_maps || lobby_page == lp_modes)
            description = "Scroll a row with the mouse wheel, drag its scrollbar or move left and right.";
        else if(lobby_page == lp_save || lobby_page == lp_delete)
            description = "Saved rulesets appear after the built-in variants under Mode.";
        else if(!LobbyEditing()) description = "The host controls the match settings.";
        else if(lobby_page == lp_root || lobby_page == lp_games)
            description = "Choose a game, mode and map. Customize the rules in Options.";
        else description = "Highlight an option to see its description.";
    }
    ImGui_SetNextWindowPos(a,ImGuiSetCond_Always);
    ImGui_SetNextWindowSize(size,ImGuiSetCond_Always);
    ImGui_Begin("##lobby_help", ImGuiWindowFlags_NoInputs | ImGuiWindowFlags_NoResize | ImGuiWindowFlags_NoScrollbar |
                ImGuiWindowFlags_NoSavedSettings | ImGuiWindowFlags_NoFocusOnAppearing | ImGuiWindowFlags_NoTitleBar);
    MPWindowScale(scale);
    ImDrawList_AddRectFilled(a,a+size,ImGui_GetColorU32(vec4(.01f,.03f,.05f,.92f)));
    ImDrawList_AddRect(a,a+size,ImGui_GetColorU32(vec4(.3f,.65f,.75f,.55f)));
    // Measure as plain text. Authored descriptions can contain "##", line
    // breaks and long words, none of which are ImGui widget identifiers.
    float width = size.x-24;
    float text_h = ImGui_CalcTextSize(description,false,width).y;
    for(int i = 0; text_h > size.y-8 && i < 10; ++i) {
        MPWindowScale(mp_window_scale*.9f);
        text_h = ImGui_CalcTextSize(description,false,width).y;
    }
    ImGui_SetCursorPos(vec2(12,max(0.0f,(size.y-text_h)*.5f)));
    ImGui_PushTextWrapPos(12+width);
    ImGui_TextColored(vec4(.86f,.93f,.96f,1),description);
    ImGui_PopTextWrapPos();
    ImGui_End();
}

string LobbyInitialForm() {
    return lobby_page == lp_players || (!LobbyIsHost() && lobby_page == lp_root) ? "Players" : "##lobby_cards";
}

void DrawPlayersForm(const vec2 &in position, const vec2 &in size, float scale) {
    bool compact_players = size.y < 400.0f;
    float footer_height = 76.0f*scale + 30;
    bool fixed_footer = size.y >= footer_height + 120.0f * scale;
    float roster_height = fixed_footer ? size.y - footer_height : size.y;
    LobbyForm("Players", position, vec2(size.x, roster_height), scale);
    ImGui_PushMenuFont(true);
    ImGui_TextColored(kLobbyTitle,"PLAYERS    /    " + lobby_players.length() + (lobby_players.length() == 1 ? " slot" : " slots"));
    ImGui_PopFont();
    ImGui_TextColored(kLobbyDim, compact_players ? "Controllers: press any button. Keyboard: Enter." :
        "Unassigned controllers: press any button. Keyboard: press Enter to join.");
    LobbyHint("Press any button on an unassigned controller to join. Keyboard users press Enter.");
    ImGui_Spacing();
    int locals = LocalPlayers();
    bool show_handicaps = LobbyHasProgression() && LobbyGetModeSetting("progression") != 0;
    if(fixed_footer) ImGui_BeginChild("player_list", vec2(0), true, ImGuiWindowFlags_NavFlattened);
    MPWindowScale(1.0f);
    ImGui_PushStyleVar(ImGuiStyleVar_ItemSpacing, vec2(10.0f, 5.0f));
    if(focus_lobby_form && LobbyInitialForm() == "Players") {
        ImGui_SetWindowFocus();
    }
    float width = ImGui_GetContentRegionAvailWidth();
    ImGui_Columns(3, false);
    float team_width = min(width * 0.26f, 120.0f * scale);
    float screen_width = min(width * 0.25f, 110.0f * scale);
    ImGui_SetColumnWidth(0, width - team_width - screen_width);
    ImGui_SetColumnWidth(1, team_width);
    ImGui_TextColored(kLobbyDim, "Slot / Player");
    ImGui_NextColumn();
    ImGui_TextColored(kLobbyDim, "Team");
    ImGui_NextColumn();
    ImGui_TextColored(kLobbyDim, "Screen");
    ImGui_NextColumn();
    ImGui_Separator();
    array<string> teams;
    int team_choices = int(lobby_players.length());
    for(uint i = 0; i < lobby_players.length(); ++i) team_choices = max(team_choices, lobby_players[i].team);
    for(int i = 0; i < team_choices; ++i) {
        teams.insertLast("" + (i + 1));
    }
    array<string> screens;
    for(int i = 0; i < locals; ++i) {
        screens.insertLast("" + (i + 1));
    }
    for(uint i = 0; i < lobby_players.length(); ++i) {
        LobbyPlayer player = lobby_players[i];
        ImGui_PushID(int(player.id));
        vec2 row_top = ImGui_GetCursorScreenPos();
        vec3 team_color = LobbyTeamColor(player.team);
        vec4 accent(team_color * (player.bot ? 0.42f : 0.8f) + vec3(player.bot ? 0.28f : 0.2f), 1.0f);
        ImDrawList_AddRectFilled(row_top-vec2(3,2), row_top+vec2(ImGui_GetContentRegionAvailWidth()+3, ImGui_GetTextLineHeight()+2),
                                 ImGui_GetColorU32(vec4(accent.x, accent.y, accent.z, player.bot ? 0.10f : 0.20f)));
        ImGui_PushTextWrapPos(0.0f);
        ImGui_TextColored(accent, player.slot_index + " / " + player.name);
        ImGui_PopTextWrapPos();
        LobbyHint(player.placeholder ? "Available player slot." : player.bot ? "Computer-controlled teammate." : "Connected player.");
        string association = player.placeholder ? "Available player slot" : player.bot ? "Bot" : (player.local ? "Couch P" : "Remote P") + (player.local_index + 1);
        if(player.host || player.leader) {
            association += "\n" + (player.host && player.leader ? "Host / Leader" : player.host ? "Host" : "Local leader");
        }
        if(!player.bot && !player.placeholder && !player.connected) {
            association += "\nDisconnected";
        }
        if(!player.bot && !player.placeholder) {
            ImGui_TextColored(accent, association);
            LobbyHint("The host controls the match. The local leader manages this computer’s players and screens.");
        }
        float selector_y = ImGui_GetCursorScreenPos().y;
        LobbyProfileRow@ profile;
        if(!player.bot && !player.placeholder && player.connected) {
            @profile = LobbyProfile(player.id);
            DrawProfileSelector(profile, scale);
        } else {
            array<string> slot_types = {"Bot", "Open slot"};
            int slot_type = player.bot ? 0 : 1;
            ImGui_BeginDisabled(!LobbyIsHost() || LobbyMigrationBusy() || (!player.bot && !player.placeholder));
            ImGui_PushItemWidth(-1.0f);
            if(MPCombo("##slot_type", slot_type, slot_types)) LobbySetSlotPlayer(player.id, slot_type == 1);
            ImGui_PopItemWidth();
            ImGui_EndDisabled();
            LobbyHint("A player placeholder waits for a joining human. The slot keeps its unit and upgrades.");
        }
        ImGui_NextColumn();
        // Align the Team and Screen selectors so Left/Right stays on this row.
        ImGui_Dummy(vec2(0.0f, max(0.0f, selector_y - ImGui_GetCursorScreenPos().y - 5.0f)));
        int team = min(int(teams.length()) - 1, max(0, player.team - 1));
        ImGui_BeginDisabled(LobbyMigrationBusy() || !LobbyCanSetPlayerTeam(player.id));
        ImGui_PushItemWidth(-1.0f);
        if(MPTeamCombo(team, int(teams.length()))) {
            LobbySetPlayerTeam(player.id, team + 1);
        }
        LobbyHint("Choose a team and its color. Host permissions determine who can edit.");
        ImGui_PopItemWidth();
        ImGui_EndDisabled();
        ImGui_NextColumn();
        ImGui_Dummy(vec2(0.0f, max(0.0f, selector_y - ImGui_GetCursorScreenPos().y - 5.0f)));
        if(player.bot || player.placeholder) {
            ImGui_TextColored(kLobbyDim, "None");
            LobbyHint("Bots do not need screens.");
        } else if(player.local) {
            int screen = min(locals - 1, max(0, player.screen - 1));
            ImGui_BeginDisabled(LobbyMigrationBusy() || !LobbyCanManageLocal());
            ImGui_PushItemWidth(-1.0f);
            if(MPCombo("##screen", screen, screens)) {
                LobbySetPlayerScreen(player.id, screen + 1);
            }
            LobbyHint("Choose a screen; occupied positions swap players. Local leader only.");
            ImGui_PopItemWidth();
            ImGui_EndDisabled();
        } else {
            array<string> remote_screen = {"None"};
            int none = 0;
            ImGui_BeginDisabled(true);
            ImGui_PushItemWidth(-1.0f);
            MPCombo("##screen", none, remote_screen);
            LobbyHint("This player's local leader assigns screens on their computer.");
            ImGui_PopItemWidth();
            ImGui_EndDisabled();
        }
        ImGui_NextColumn();
        ImGui_Columns(1);
        if(player.bot) {
            float row_width = ImGui_GetContentRegionAvailWidth();
            float label_width = ImGui_CalcTextSize("Skill").x + ImGui_CalcTextSize("AI").x;
            float skill_width = floor((row_width - label_width - 16) * .56f);
            ImGui_AlignTextToFramePadding();
            ImGui_TextColored(kLobbyDim, "Skill");
            ImGui_SameLine(0,4);
            array<string> presets = {"Lobby", "Mode", "Casual", "Hardcore", "Expert", "Insane"};
            int choice = player.bot_difficulty;
            ImGui_BeginDisabled(!LobbyIsHost() || LobbyMigrationBusy());
            ImGui_PushItemWidth(skill_width);
            if(MPCombo("##bot_difficulty", choice, presets)) LobbySetBotDifficulty(player.id, choice);
            ImGui_PopItemWidth();
            ImGui_EndDisabled();
            LobbyHint("Bot difficulty. Lobby follows the base difficulty. Mode uses the mode's starting difficulty (Casual in Survival).");
            ImGui_SameLine(0,8);
            ImGui_AlignTextToFramePadding();
            ImGui_TextColored(kLobbyDim, "AI");
            ImGui_SameLine(0,4);
            array<string> styles = {"Lobby", "Mode", "PvE", "PvP"};
            int style = player.bot_ai;
            ImGui_BeginDisabled(!LobbyIsHost() || LobbyMigrationBusy());
            ImGui_PushItemWidth(-1.0f);
            if(MPCombo("##bot_ai", style, styles)) LobbySetBotAIStyle(player.id, style);
            ImGui_PopItemWidth();
            ImGui_EndDisabled();
            LobbyHint("Bot AI style. Lobby uses the host selection. Mode uses the game mode's AI style.");
        }
        if(profile !is null) {
            DrawLobbyCosmetics(profile, scale);
            if(profile.problem != "") ImGui_TextColored(kLobbyWarn, profile.problem);
            vec2 bottom = ImGui_GetCursorScreenPos();
            DrawProfileReveal(profile, row_top, vec2(row_top.x + width, bottom.y), scale);
        }
        array<string> assign_names = {"Assign player"};
        array<uint> assign_ids;
        for(uint who = 0; who < lobby_players.length(); ++who) {
            if(!lobby_players[who].bot && !lobby_players[who].placeholder && lobby_players[who].id != player.id) {
                assign_names.insertLast(lobby_players[who].name + " / slot " + lobby_players[who].slot_index);
                assign_ids.insertLast(lobby_players[who].id);
            }
        }
        if(show_handicaps && !player.bot) {
            bool handicap = LobbyGetPlayerHandicap(player.id);
            ImGui_BeginDisabled(!LobbyCanSetPlayerHandicap(player.id));
            if(MPCheckbox("XP handicap", handicap)) LobbySetPlayerHandicap(player.id, handicap);
            ImGui_EndDisabled();
            LobbyHint("Defeat awards committed XP to " + LobbyShortName(player.name) + " (slot " + player.slot_index + "). Shared upgrades credit their team's wallet.");
        }
        // Size the actions as a single row, reclaiming space for unavailable actions.
        bool can_assign = assign_ids.length() > 0;
        bool rename_slot = player.bot || player.placeholder;
        bool remove_slot = !LobbyMigrationBusy() && LobbyCanRemovePlayer(player.id);
        float actions = ImGui_GetContentRegionAvailWidth();
        float gap = 4;
        float height = ImGui_GetFrameHeight();
        float unit = (actions - gap * max(0, (can_assign ? 1 : 0) + (rename_slot ? 1 : 0) + (remove_slot ? 1 : 0) - 1)) /
                     max(1.0f, (can_assign ? 1.55f : 0) + (rename_slot ? .85f : 0) + (remove_slot ? 1.25f : 0));
        if(can_assign) {
            int assignment = 0;
            ImGui_BeginDisabled(!LobbyIsHost() || LobbyMigrationBusy());
            ImGui_PushItemWidth(floor(unit * 1.55f));
            if(MPCombo("##slot_player", assignment, assign_names) && assignment > 0) LobbySwapSlots(assign_ids[assignment - 1], player.id);
            ImGui_PopItemWidth();
            ImGui_EndDisabled();
            LobbyHint("Assign a player to this slot. Occupants swap and upgrades stay with their slots.");
        }
        if(rename_slot) {
            if(can_assign) ImGui_SameLine(0,gap);
            ImGui_BeginDisabled(!LobbyCanRenamePlayer(player.id) || LobbyMigrationBusy());
            if(MPButton("Rename", vec2(remove_slot ? floor(unit * .85f) : -1, height))) {
                editing_name = int(player.id);
                name_buffer = player.name;
                name_keyboard_open = LobbyCurrentLocalPlayerIndex() != GetLocalKeyboardPlayerIndex();
            }
            ImGui_EndDisabled();
            LobbyHint("Rename this slot.");
        }
        if(remove_slot) {
            if(can_assign || rename_slot) ImGui_SameLine(0,gap);
            string label = !rename_slot && !player.local && player.leader ? "Kick client" : "Remove";
            if(MPButton(label, vec2(-1, height))) LobbyRemovePlayer(player.id);
            if(rename_slot) LobbyHint("Remove this slot from the lobby.");
        }
        if(!player.bot && !LobbyMigrationBusy() && LobbyCanPromoteHost(player.id)) {
            if(MPButton("Make host", vec2(-1.0f, 30.0f * scale))) LobbyPromoteHost(player.id);
            LobbyHint("Transfer match control to this player. Choosing a remote player also transfers network hosting.");
        }
        if(!player.bot && !LobbyMigrationBusy() && LobbyCanPromoteLeader(player.id)) {
            if(MPButton("Make local leader", vec2(-1.0f, 30.0f * scale))) LobbyPromoteLeader(player.id);
            LobbyHint("Let this player manage this computer's screens, names, and local players.");
        }
        vec2 row_end = ImGui_GetCursorScreenPos();
        ImDrawList_AddRectFilled(vec2(row_top.x-4, row_top.y-2), vec2(row_top.x-2, row_end.y),
                                 ImGui_GetColorU32(accent));
        ImGui_Separator();
        ImGui_PopID();
        if(i + 1 < lobby_players.length()) {
            ImGui_Columns(3, false);
            ImGui_SetColumnWidth(0, width - team_width - screen_width);
            ImGui_SetColumnWidth(1, team_width);
        }
    }
    ImGui_Columns(1);
    ImGui_PopStyleVar();
    if(fixed_footer) {
        ImGui_EndChild();
        LobbyEndForm();
        // Keep actions visible while the roster scrolls and independently
        // accessible to the gamepad/keyboard window switcher.
        LobbyForm("Session actions", position + vec2(0.0f, roster_height),
                  vec2(size.x, footer_height), scale);
    } else {
        // Short viewports use one scrollable panel for players and actions.
        MPWindowScale(scale);
        ImGui_Spacing();
    }
    DrawLobbySessionActions();
    LobbyEndForm();
}

bool LobbyModeIsArena() {
    return LobbyGetMode() == "com-wolfire-arena" || LobbyGetCampaign() == "com-wolfire-arena";
}

bool LobbyModeIsCampaign() {
    return !LobbyModeIsArena() && !LobbyGetBuildMode() && LobbyGetCampaign() != "" &&
           LobbyGetCampaign() != "com-wolfire-sandbox-levels" && LobbyGetMode() != "sandbox";
}

void DrawLobbySessionActions() {
    ImGui_BeginDisabled(!LobbyEditing());
    float width = ImGui_GetContentRegionAvailWidth();
    if(ImGui_Button("Add slot", vec2(floor(width*.45f),0))) {
        if(!(lobby_add_as_bot ? LobbyAddBot() : LobbyAddSlot())) notice = "Could not add a slot.";
        else notice = "";
    }
    LobbyHint(lobby_add_as_bot ? "Add a bot. Its slot can be opened to a joining player later." :
                                "Reserve a slot for a joining player. Choose its team in the roster.");
    ImGui_SameLine(0,lobby_gap);
    ImGui_Checkbox("Add as bot",lobby_add_as_bot);
    LobbyHint("When checked, Add slot creates a bot. Uncheck to reserve an open player slot.");
    int admission = LobbyGetAutoAdmission() ? 0 : 1;
    array<string> choices = {"Auto add slots", "Designated slots"};
    ImGui_PushItemWidth(-1);
    if(MPCombo("##slot_admission",admission,choices)) LobbySetAutoAdmission(admission == 0);
    ImGui_PopItemWidth();
    LobbyHint("Auto adds seats as players join. Designated requires an open slot for each network or split-screen player.");
    ImGui_EndDisabled();
}

void LobbyArmorOptions() {
    int armor_rule = GetConfigValueInt("armor_localized");
    int choice = armor_rule == 2 ? 1 : armor_rule == 1 ? 2 : 0;
    array<string> armor_rules = {"Legacy", "Weighted", "Localized"};
    ImGui_TextColored(kLobbyDim, "Armor protection");
    ImGui_PushItemWidth(-1.0f);
    if(MPCombo("##armor_model", choice, armor_rules)) {
        SetConfigValueInt("armor_localized", choice == 1 ? 2 : choice == 2 ? 1 : 0);
        SaveConfig();
    }
    ImGui_PopItemWidth();
    LobbyHint("Legacy uses whole-body metal armor. Weighted adds protection by material and body region. Localized checks the point of impact.");
    ImGui_Spacing();
}

void LobbyHostingItems(float scale, bool show_mode_settings) {
    ImGui_PushTextWrapPos(0.0f);
    ImGui_BeginDisabled(!LobbyEditing());
    if(show_mode_settings) {
        array<string> styles = {"Mode", "PvE", "PvP"};
        int style = LobbyGetAIStyle() - 1;
        ImGui_TextColored(kLobbyDim, "Lobby bot AI style");
        ImGui_PushItemWidth(-1.0f);
        if(MPCombo("##lobby_ai", style, styles)) LobbySetAIStyle(style + 1);
        ImGui_PopItemWidth();
        LobbyHint("PvE bots use individual guard awareness. PvP bots share sightings and coordinate nearby fights.");
        LobbyArmorOptions();
    }
    bool honour = LobbyGetHonourMode();
    if(MPCheckbox("Honour mode", honour)) LobbySetHonourMode(honour);
    LobbyHint("Disable manual saves and autosaves for this session.");
    bool late = LobbyGetAllowLatecomers();
    if(MPCheckbox("Allow latecomers", late)) LobbySetAllowLatecomers(late);
    LobbyHint("Allow new network players and split-screen controllers to join after the game starts.");
    bool all_pause = LobbyGetAllowAllPause();
    if(MPCheckbox("Everyone may pause", all_pause)) {
        LobbySetAllowAllPause(all_pause);
    }
    LobbyHint("Allow every player to pause. Off: only the host can pause.");
    ImGui_TextColored(kLobbyDim, "Otherwise only the lobby host may pause.");
    ImGui_Spacing();
    if(!show_mode_settings || LobbyGame(lobby_modes[LobbySelectedMode()]) != "PvP") {
        bool host_controls_teams = LobbyGetHostControlsTeams();
        if(MPCheckbox("Host controls teams", host_controls_teams)) LobbySetHostControlsTeams(host_controls_teams);
        LobbyHint("Allow only the host to change teams, or let each local leader choose teams for their players.");
        ImGui_Spacing();
    }
    if(show_mode_settings) {
        bool force_teams = LobbyGetForceTeams();
        if(MPCheckbox("Force lobby teams", force_teams)) LobbySetForceTeams(force_teams);
        LobbyHint("Use lobby teams in Campaign and Arena. Sandbox, Freeplay and Survival always use lobby teams.");
        string team_hint = "This mode uses lobby teams.";
        if(LobbyGetMode() == "survival")
            team_hint = "Each team faces its own enemy waves.";
        else if(LobbyModeIsCampaign())
            team_hint = force_teams ? "Campaign teams ally with NPC factions; extras are hostile." : "The campaign keeps players allied.";
        else if(LobbyModeIsArena())
            team_hint = force_teams ? "Lobby teams override the mode's teams." : "Arena chooses team/FFA lineups each match.";
        ImGui_TextColored(kLobbyDim, team_hint);
        ImGui_Spacing();
    }
    LobbyVisibility(scale);
    ImGui_EndDisabled();
    ImGui_PopTextWrapPos();
}

void LobbyVisibility(float scale) {
    if(LobbyIsHost()) {
        if(LobbyIsLocalOnly()) {
            ImGui_TextWrapped("Local party. Online hosting is off.");
            if(MPButton("Open to online players", vec2(-1.0f, 36.0f * scale))) {
                if(Online_HasActiveIncompatibleMods()) notice = "Disable online-incompatible mods first. " + Online_GetActiveIncompatibleModsString();
                else if(!LobbyOpenToNetwork()) notice = "Could not enable online hosting.";
            }
            LobbyHint("Allow online players to join this party.");
        } else {
            bool is_public = !ConfigHasKey("oo_public_game") || GetConfigValueBool("oo_public_game");
            if(MPCheckbox("Public game", is_public)) {
                SetConfigValueBool("oo_public_game", is_public);
                SaveConfig();
            }
            LobbyHint("Show this lobby in the Steam browser. Off: friends only. IP connections still work.");
        }
        ImGui_Separator();
        ImGui_TextWrapped("Players use team colors. The host uses brown fur.");
        if(!LobbyIsLocalOnly() && Online_HasFriendInviteOverlay() && MPButton("Invite friends", vec2(-1.0f, 36.0f * scale))) {
            Online_ActivateInviteDialog();
        }
        if(!LobbyIsLocalOnly() && Online_HasFriendInviteOverlay()) LobbyHint("Open Steam friend invitations.");
    } else {
        ImGui_TextWrapped("The host chooses visibility and session permissions.");
        ImGui_Spacing();
        ImGui_TextWrapped("Players use team colors. The host uses brown fur.");
    }
}

void LobbyTeamItems() {
    array<int> teams;
    bool competitive = LobbySelectedMode() >= 0 && LobbyGame(lobby_modes[LobbySelectedMode()]) == "PvP";
    int division = competitive ? PvPRule("teams") : 0;
    bool ffa = division == 1 || LobbyGetMode() == "juggernaut" ||
               (LobbyGetMode() == "deathmatch" && LobbyGetModeSetting("og-online-deathmatch.ffa") != 0);
    bool auto_teams = competitive && (division > 1 || !LobbyGetForceTeams());
    if(!ffa) {
        if(auto_teams) {
            for(int i=1; i<=max(2,division); ++i) teams.insertLast(i);
        }
        for(uint i = 0; i < lobby_players.length(); ++i) {
            int team = lobby_players[i].team;
            if(team > 0 && (division == 0 || team <= division) && teams.find(team) < 0) teams.insertLast(team);
        }
    }
    if(teams.length() == 0) {
        ImGui_TextColored(kLobbyDim, "Free for all. Each player competes alone.");
        return;
    }
    teams.sortAsc();
    array<LobbyOption>@ options = LobbyTeamOptions();
    for(uint i = 0; i < teams.length(); ++i) {
        int team = teams[i];
        ImGui_PushID(team);
        ImGui_PushStyleColor(ImGuiCol_Header, vec4(LobbyTeamColor(team) * 0.48f, 0.8f));
        bool expanded = ImGui_CollapsingHeader("Team " + team, ImGuiTreeNodeFlags_DefaultOpen);
        ImGui_PopStyleColor();
        if(expanded) {
            string members;
            for(uint j = 0; j < lobby_players.length(); ++j) {
                if(lobby_players[j].team != team || (auto_teams && !lobby_players[j].team_reserved)) continue;
                if(members != "") members += ", ";
                members += lobby_players[j].placeholder ? "Open slot" : lobby_players[j].name;
            }
            ImGui_BeginDisabled(!LobbyIsHost() || LobbyMigrationBusy());
            for(uint j = 0; j < options.length(); ++j) {
                const LobbyOption option = options[j];
                int value = LobbyGetTeamSetting(option.key, team);
                ImGui_TextColored(kLobbyDim, option.label);
                ImGui_PushItemWidth(-1.0f);
                if(MPCombo("##" + option.key, value, option.Choices())) LobbySetTeamSetting(option.key, team, value);
                ImGui_PopItemWidth();
                if(option.description != "") LobbyHint(option.description);
            }
            ImGui_EndDisabled();
            ImGui_TextWrapped(members == "" && auto_teams ? "Assigned at match start" : members);
        }
        ImGui_PopID();
    }
}

void DrawNameForm(float scale) {
    if(editing_name < 0) {
        return;
    }
    vec2 display = ImGui_GetDisplaySize();
    float width = min(440.0f * scale, display.x - 48.0f);
    ImGui_SetNextWindowPos(vec2((display.x - width) * 0.5f, display.y * 0.30f), ImGuiSetCond_Always);
    ImGui_SetNextWindowSize(vec2(width, 0.0f), ImGuiSetCond_Always);
    string heading = "Edit slot name";
    for(uint i = 0; i < lobby_players.length(); ++i) if(lobby_players[i].id == uint(editing_name) && lobby_players[i].bot) heading = "Edit bot name";
    ImGui_Begin("Edit player name", ImGuiWindowFlags_NoResize | ImGuiWindowFlags_NoMove |
        ImGuiWindowFlags_NoCollapse | ImGuiWindowFlags_NoSavedSettings | ImGuiWindowFlags_NoTitleBar);
    MPWindowScale(scale);
    MPPanelBackground();
    MPHeading(heading, 44.0f);
    ImGui_BeginDisabled(LobbyMigrationBusy() || !LobbyCanRenamePlayer(uint(editing_name)));
    ImGui_PushItemWidth(-1.0f);
    bool appearing = ImGui_IsWindowAppearing();
    if(appearing && !name_keyboard_open) {
        ImGui_SetKeyboardFocusHere();
    }
    bool enter = ImGui_InputText("##player_name", name_buffer, 64, ImGuiInputTextFlags_EnterReturnsTrue);
    LobbyHint("Edit the player's display name. Enter saves.");
    ImGui_PopItemWidth();
    if(MPButton(name_keyboard_open ? "Hide keyboard" : "On-screen keyboard", vec2(-1.0f, 30.0f * scale))) name_keyboard_open = !name_keyboard_open;
    LobbyHint("Show a keyboard for controller typing.");
    if(name_keyboard_open) {
        const string keys = "ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789_-";
        float key_width = (ImGui_GetContentRegionAvailWidth() - 7.0f * 6.0f) / 8.0f;
        for(uint i = 0; i < keys.length(); ++i) {
            if(i % 8 != 0) ImGui_SameLine(0.0f, 6.0f);
            if(MPButton(keys.substr(i, 1), vec2(key_width, 27.0f * scale)) && name_buffer.length() < 64) name_buffer += keys.substr(i, 1);
            if(i == 0 && appearing) { ImGui_SetItemDefaultFocus(); ImGui_SetKeyboardFocusHere(-1); }
        }
        float half = (ImGui_GetContentRegionAvailWidth() - 6.0f) * 0.5f;
        if(MPButton("Space", vec2(half, 30.0f * scale)) && name_buffer.length() < 64) name_buffer += " ";
        LobbyHint("Add a space.");
        ImGui_SameLine(0.0f, 6.0f);
        if(MPButton("Erase", vec2(half, 30.0f * scale)) && name_buffer.length() > 0) name_buffer.resize(name_buffer.length() - 1);
        LobbyHint("Erase the last character.");
    }
    if(MPButton("Save", vec2(130.0f * scale, 34.0f * scale)) || enter) {
        if(LobbyCanRenamePlayer(uint(editing_name)) && LobbySetPlayerName(uint(editing_name), name_buffer)) {
            editing_name = -1;
            notice = "";
        } else {
            notice = "Only the host can name slots. Use 3–24 letters, digits or spaces.";
        }
    }
    LobbyHint("Save this name.");
    ImGui_EndDisabled();
    ImGui_SameLine();
    if(MPButton("Cancel", vec2(130.0f * scale, 34.0f * scale))) {
        editing_name = -1;
    }
    LobbyHint("Discard this name edit.");
    if(notice != "") {
        ImGui_TextWrapped(notice);
    }
    ImGui_End();
}

void DrawLobbyHeader(vec2 position, vec2 size, float scale) {
    LobbyForm(single_player ? "Single Player" : "Lobby",position,size,scale);
    vec2 area = ImGui_GetContentRegionAvail();
    float action = min(ImGui_CalcTextSize("Close lobby").x + 24,area.x*.24f);
    int buttons = (LobbyIsHost() ? 2 : 1) + (lobby_compact && !single_player ? 1 : 0);
    float title = area.x - buttons * (action + lobby_gap);
    int save_slot = LobbyGetSaveSlot();
    string save = save_slot < 0 ? "New game" : save_slot == 0 ? "Autosave" : "Save slot " + save_slot;
    vec2 a = ImGui_GetCursorScreenPos();
    float h = floor(area.y);
    ImGui_Dummy(vec2(title,h));
    LobbyCaption(single_player ? "SINGLE PLAYER" : LobbyIsLocalOnly() ? "PLAY   /   LOCAL" : Online_IsHosting() ? "PLAY   /   HOST" : "PLAY   /   JOINED",
                 a,a+vec2(title,h*.40f),kLobbyTitle);
    string subtitle = LobbySelectedMode() >= 0 ? LobbyGame(lobby_modes[LobbySelectedMode()]) : single_player ? "New game" : "Lobby";
    LobbyCaption(single_player ? subtitle : save + "   /   " + subtitle,
                 a+vec2(0,h*.40f),a+vec2(title,h),vec4(1),true);
    if(!single_player) LobbyHint(LobbyRoleSummary());
    if(lobby_compact && !single_player) {
        ImGui_SameLine(0,lobby_gap);
        if(ImGui_Button(lobby_page == lp_players ? "Back" : "Players",vec2(action,h))) {
            if(lobby_page == lp_players) LobbyRoot(0);
            else LobbyOpen(lp_players);
        }
        if(!LobbyIsHost() && lobby_page == lp_root && focus_lobby_form) {
            ImGui_SetWindowFocus();
            ImGui_SetKeyboardFocusHere(-1);
            focus_lobby_form = false;
        }
        LobbyHint("Manage profiles, teams, slots and local screens.");
    }
    if(LobbyIsHost()) {
        ImGui_SameLine(0,lobby_gap);
        ImGui_BeginDisabled(LobbyMigrationBusy());
        if(ImGui_Button("Load game",vec2(action,h))) this_ui.SendCallback("session_load_menu.as");
        ImGui_EndDisabled();
        LobbyHint("Open a save from this computer.");
    }
    ImGui_SameLine(0,lobby_gap);
    ImGui_BeginDisabled(!LobbyCanLeave());
    if(ImGui_Button(single_player ? "Back" : Online_IsHosting() ? "Close lobby" : "Leave lobby",vec2(action,h))) {
        if(single_player || LobbyTryLeave()) this_ui.SendCallback("back");
        else notice = "Use the host or local leader to leave.";
    }
    ImGui_EndDisabled();
    LobbyHint(single_player ? "Return to the previous screen." :
              Online_IsHosting() ? "Close the lobby for everyone. Transfer host to keep the party together." :
                                   "Disconnect this computer and its local players.");
    LobbyEndForm();
}

void DrawGUI() {
    imGUI.render();
    if(HasPopup()) return;
    lobby_visible_hint = "";
    LobbyArtworkFrame();
    MPStyleBegin();
    vec2 display = ImGui_GetDisplaySize();
    lobby_compact = single_player || display.x < 1030.0f;
    float scale = max(.70f,min(1.60f,min(display.x/1230.0f,display.y/740.0f)));
    float margin = floor(min(display.x*.023f,display.y*.028f));
    lobby_gap = floor(max(4.0f,8.0f*scale));
    float pad = floor(10.0f*scale);
    float height = display.y-2*margin;
    float roster = lobby_compact ? 0 : floor(max(display.x*.32f,399*scale));
    float width = display.x-2*margin-(lobby_compact ? 0 : roster+lobby_gap);
    float help_h = floor(min(height*.15f,80*scale));
    float browser_end = display.y-margin-help_h-lobby_gap;
    float header_h = floor(min(80*scale,max(48.0f,height*.118f)));
    float cards_h = floor(max(58.0f,min(height*.217f,width*.178f)));
    int selected = LobbySelectedMode();
    if(lobby_page == lp_difficulty && (!LobbyHasProgression() || selected < 0)) LobbyRoot(0);
    if((!lobby_compact && lobby_page == lp_players) ||
       (single_player && (lobby_page == lp_players || lobby_page == lp_host || lobby_page == lp_teams))) LobbyRoot(0);
    if(selected < 0 && (lobby_page == lp_maps || lobby_page == lp_modes)) LobbyRoot(0);
    ImGui_PushStyleVar(ImGuiStyleVar_WindowPadding,vec2(pad));
    ImGui_PushStyleVar(ImGuiStyleVar_ItemSpacing,vec2(lobby_gap));
    ImGui_PushStyleColor(ImGuiCol_Button,vec4(.043f,.106f,.145f,.92f));
    ImGui_PushStyleColor(ImGuiCol_ButtonHovered,vec4(.093f,.28f,.405f,.98f));
    ImGui_PushStyleColor(ImGuiCol_ButtonActive,vec4(.14f,.42f,.54f,1));
    ImGui_PushStyleColor(ImGuiCol_NavHighlight,kLobbyTitle);
    ImGui_PushStyleColor(ImGuiCol_Header,vec4(.07f,.23f,.32f,.84f));
    ImGui_PushStyleColor(ImGuiCol_HeaderHovered,vec4(.10f,.34f,.44f,.94f));
    DrawLobbyHeader(vec2(margin),vec2(width,header_h),scale);
    float y = margin+header_h+lobby_gap;
    if(lobby_page != lp_players) {
        LobbyTopCards(vec2(margin,y),vec2(width,cards_h),scale);
        y += cards_h+lobby_gap;
        LobbyForm("##lobby_browser",vec2(margin,y),vec2(width,browser_end-y),scale);
        string status = LobbyGetMigrationStatus();
        if(status != "" || notice != "") ImGui_TextColored(kLobbyWarn,status != "" ? status : notice);
        vec2 area = ImGui_GetContentRegionAvail();
        area.y = max(70.0f,floor(area.y));
        if(lobby_page == lp_games || (selected < 0 && lobby_page == lp_root)) LobbyGames(area.y);
        else if(lobby_page == lp_root) LobbyPreview(lobby_modes[selected],area);
        else if(lobby_page == lp_maps || lobby_page == lp_modes) LobbyBrowse(selected,area);
        else LobbyRulesScreen(scale);
        LobbyEndForm();
    }
    if(!single_player) {
        if(lobby_compact) {
            if(lobby_page == lp_players) DrawPlayersForm(vec2(margin,y),vec2(width,browser_end-y),scale);
        } else {
            DrawPlayersForm(vec2(margin+width+lobby_gap,margin),vec2(roster,height),scale);
        }
        DrawNameForm(scale);
    }
    DrawLobbyHint(vec2(margin,browser_end+lobby_gap),vec2(width,help_h),scale);
    ImGui_PopStyleColor(6);
    ImGui_PopStyleVar(2);
    MPStyleEnd();
}
