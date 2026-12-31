// The offline game picker and multiplayer lobby share cards and rules.
// License: Apache-2.0.
#include "menu_common.as"
#include "multiplayer_menu_style.as"
#include "music_load.as"
#include "multiplayer_lobby_modes.as"
#include "lobby_difficulty.as"
#include "lobby_profiles.as"
#include "lobby_party.as"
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
int seat_options = -1;
string seat_options_uid;
bool open_seat_options = false;
bool close_seat_options = false;
bool focus_name = false;
string name_buffer;
bool name_keyboard_open = false;
bool focus_lobby_form = true;
int lobby_leader_input = -1;
string lobby_visible_hint;
bool lobby_add_as_bot = true;
JSONValue lobby_party;
bool lobby_voting = false, auto_start_tried = false;
bool lobby_unconfirmed_mods = false;

#include "lobby_recap.as"

// Lichenthrope supplies a local recording action here.
void LobbyReplayAction(float height, float scale) {}

void UpdatePartyReady() {
    lobby_party = PartySnapshot();
    lobby_voting = lobby_party["voting"].asBool();
    if(!lobby_voting || lobby_party["remaining"].asInt() != 0) {
        auto_start_tried = false;
        return;
    }
    if(!auto_start_tried && Online_IsHosting() && LobbyCanStart()) {
        auto_start_tried = true;
        if(!StartSelectedLobbyMap()) {
            notice = "Could not start. Check the selected map, then ready up again.";
            LobbyPartyAction("ready",0,0);
        }
    }
}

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
    if(seat_options >= 0) { close_seat_options = true; return false; }
    if(variant_removal !is null) { variant_removal.cancel = true; return false; }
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
    lobby_unconfirmed_mods = !single_player && Online_HasActiveIncompatibleMods();
    LobbyReadModes();
    LobbyRoot(0);
    if(!single_player) { lobby_players = LobbyPlayers(); lobby_party = PartySnapshot(); ReadLastMatch(); }
    // Backing out of the mod's menu must not immediately start it again.
    if(selected_launcher !is null && Online_IsHosting() && lobby_party["mine"].asBool())
        LobbyPartyAction("ready",0,0);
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
        if(variant_removal !is null) variant_removal.cancel = true;
        else if(new_profile_seat >= 0) new_profile_seat = -1;
        else if(editing_name >= 0) editing_name = -1;
        else if(seat_options >= 0) close_seat_options = true;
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
        else LobbySyncLauncher();
        lobby_players = LobbyPlayers();
        lobby_revision = revision;
        ReadLastMatch();
        string mode = LobbyGetMode();
        if(rebuild || mode != lobby_displayed_mode) {
            // Host migration can replace the map catalog, invalidating a pending selection.
            LobbyRoot(lobby_page == lp_root && LobbySelectedMode() >= 0 ? lobby_focus_card : 0);
            lobby_displayed_mode = mode;
        }
    }
    UpdatePartyReady();
    LobbySetJoinInputEnabled(!LobbyMigrationBusy() && seat_options < 0 && editing_name < 0 && new_profile_seat < 0 && !ImGui_IsAnyItemActive() && !ImGui_IsAnyPopupOpen());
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
        else if(lobby_page == lp_save)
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
    return lobby_page == lp_players || (!LobbyIsHost() && lobby_page == lp_root && (!lobby_voting || lobby_compact)) ? "Players" : "##lobby_cards";
}

string LobbySeatRole(const LobbyPlayer &in player) {
    if(PartyContains(lobby_party["watching"],player.id)) return "Spectator";
    if(player.placeholder) return "Available player slot";
    if(player.bot) return "Computer-controlled player";
    string label = (player.local ? "Couch P" : "Remote P") + (player.local_index+1);
    if(player.host) label += "   /   Host";
    if(player.leader) label += "   /   Local leader";
    if(!player.connected) label += "   /   Disconnected";
    return label;
}

void LobbySeatOpen(uint id) {
    for(uint i=0; i<lobby_players.length(); ++i) {
        if(lobby_players[i].id != id) continue;
        seat_options = int(id);
        seat_options_uid = lobby_players[i].slot_uid;
        open_seat_options = true;
        close_seat_options = false;
        return;
    }
}

void DrawSeatControls(const LobbyPlayer &in player, float scale) {
    int locals = LocalPlayers();
    bool show_handicaps = LobbyHasRules() && LobbyGetModeSetting("progression") != 0;
    float width = ImGui_GetContentRegionAvailWidth();
    vec2 row_top = ImGui_GetCursorScreenPos();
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
    if(!player.host && !player.bot && !player.placeholder) {
        bool watching = PartyContains(lobby_party["watching"],player.id);
        ImGui_BeginDisabled(LobbyMigrationBusy() || !(LobbyIsHost() || (player.local && LobbyCanManageLocal())));
        if(MPCheckbox("Spectate",watching)) LobbyPartyAction("admit",player.id,watching ? 2 : 0);
        ImGui_EndDisabled();
        LobbyHint("Watch from this screen without joining the fight. The host can bring you in from Players.");
    }
    if(player.local && !player.bot && locals > 1) {
        array<string> screens;
        for(int i=1; i<=locals; ++i) screens.insertLast("Screen " + i);
        int screen = min(locals - 1, max(0, player.screen - 1));
        ImGui_BeginDisabled(LobbyMigrationBusy() || !LobbyCanManageLocal());
        ImGui_PushItemWidth(-1);
        if(MPCombo("##screen", screen, screens)) LobbySetPlayerScreen(player.id, screen + 1);
        ImGui_PopItemWidth();
        ImGui_EndDisabled();
        LobbyHint("Choose a split screen. Occupants swap places.");
    }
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
        if(MPCheckbox("Defeat handicap", handicap)) LobbySetPlayerHandicap(player.id, handicap);
        ImGui_EndDisabled();
        LobbyHint("Defeat grants level XP and banked coins to " + LobbyShortName(player.name) + " for each enabled system. Shared balances credit their team.");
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
            focus_name = true;
            name_buffer = player.name;
            name_keyboard_open = LobbyCurrentLocalPlayerIndex() != GetLocalKeyboardPlayerIndex();
        }
        ImGui_EndDisabled();
        LobbyHint("Rename this slot.");
    }
    if(remove_slot) {
        if(can_assign || rename_slot) ImGui_SameLine(0,gap);
        string label = !rename_slot && !player.local && player.leader ? "Kick client" : "Remove";
        if(MPButton(label, vec2(-1, height)) && LobbyRemovePlayer(player.id)) close_seat_options = true;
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
    if(profile !is null) {
        vec2 bottom = ImGui_GetCursorScreenPos();
        DrawProfileReveal(profile, row_top, vec2(row_top.x + width, bottom.y), scale);
    }
}

// The modal belongs to the parent form, outside the scrolling child. It
// follows a slot by identity and closes if its occupant or slot disappears.
void DrawSeatModal(float scale) {
    if(seat_options < 0) return;
    int index = -1;
    for(uint i=0; i<lobby_players.length(); ++i) {
        if(lobby_players[i].id == uint(seat_options) && lobby_players[i].slot_uid == seat_options_uid) index = i;
    }
    if(open_seat_options) {
        ImGui_OpenPopup("Player options");
        open_seat_options = false;
    }
    vec2 screen = ImGui_GetDisplaySize();
    bool keyboard = (editing_name >= 0 && name_keyboard_open) || (new_profile_seat >= 0 && profile_keyboard);
    float height = keyboard ? 650 : index >= 0 && (lobby_players[index].bot || lobby_players[index].placeholder) ? 338 : 520;
    vec2 size(min(screen.x-30, max(455.0f,620*scale)),min(screen.y-30,height*scale));
    ImGui_SetNextWindowPos((screen-size)*.5f,ImGuiSetCond_Always);
    ImGui_SetNextWindowSize(size,ImGuiSetCond_Always);
    if(ImGui_BeginPopupModal("Player options", ImGuiWindowFlags_NoMove | ImGuiWindowFlags_NoTitleBar |
                            ImGuiWindowFlags_NoResize | ImGuiWindowFlags_NoSavedSettings)) {
        MPWindowScale(scale);
        MPPanelBackground();
        bool nested = ImGui_IsAnyPopupOpen();
        if(index >= 0) {
            LobbyPlayer player = lobby_players[index];
            ImGui_PushID(seat_options);
            ImGui_PushMenuFont(true);
            ImGui_TextColored(vec4(LobbyTeamColor(player.team)*.7f+vec3(.3f),1),player.name);
            ImGui_PopFont();
            ImGui_TextColored(kLobbyDim,"Slot " + player.slot_index + "   /   " + LobbySeatRole(player));
            ImGui_Separator();
            if(editing_name >= 0) DrawNameForm(scale);
            else {
                DrawSeatControls(player,scale);
                if(MPButton("Done",vec2(-1,38*scale))) close_seat_options = true;
                LobbyHint("Return to the roster.");
            }
            ImGui_PopID();
            if(lobby_visible_hint != "") ImGui_TextWrapped(lobby_visible_hint);
        }
        if(index < 0 || (close_seat_options && !nested)) ImGui_CloseCurrentPopup();
        ImGui_EndPopup();
    }
    close_seat_options = false;
    if(!ImGui_IsPopupOpen("Player options")) {
        seat_options = editing_name = new_profile_seat = -1;
        seat_options_uid = "";
    }
}

void DrawPlayersForm(const vec2 &in position, const vec2 &in size, float scale) {

    // ImGui snaps the next window's position to a pixel boundary.
    bool offer_online = LobbyIsHost() && LobbyIsLocalOnly();
    float open_height = offer_online ? ceil(42.0f * scale) : 0.0f;
    float footer_height = ceil(76.0f*scale) + 30 + (offer_online ? open_height + lobby_gap : 0.0f);
    bool fixed_footer = size.y >= footer_height + 120.0f * scale;
    float roster_height = fixed_footer ? size.y - footer_height : size.y;
    LobbyForm("Players", position, vec2(size.x, roster_height), scale);
    ImGui_PushMenuFont(true);
    ImGui_TextColored(kLobbyTitle,"PLAYERS    /    " + lobby_players.length() + (lobby_players.length() == 1 ? " slot" : " slots"));
    ImGui_PopFont();
    if(lobby_voting) {
        int remaining = lobby_party["remaining"].asInt();
        string summary = lobby_party["ready"].size() + " / " + lobby_party["parties"].size() + " parties ready";
        ImGui_TextColored(kLobbyTitle, summary + (remaining < 0 ? "" : "   /   Starting in " + ((remaining+999)/1000) + "s"));
        LobbyHint("Each local leader readies their party. Choose Unready during the countdown to stop it.");
    }
    ImGui_TextColored(kLobbyDim, "Join with Enter or a controller button.");
    LobbyHint("Press any button on an unassigned controller to join. Keyboard users press Enter.");
    ImGui_Spacing();
    if(fixed_footer) ImGui_BeginChild("player_list", vec2(0), true, ImGuiWindowFlags_NavFlattened);
    MPWindowScale(min(1.25f, max(.8f,scale)));
    ImGui_PushStyleVar(ImGuiStyleVar_ItemSpacing, vec2(5.0f, 3.0f));
    bool focus = focus_lobby_form && LobbyInitialForm() == "Players";
    if(focus) ImGui_SetWindowFocus();
    // Sort only the display indices. Slots, screens and input ownership
    // must keep their order when a player changes team.
    array<uint> rows;
    int teams = int(lobby_players.length());
    for(uint i = 0; i < lobby_players.length(); ++i) {
        int team = lobby_players[i].team;
        teams = max(teams, team);
        uint pos = rows.length();
        while(pos > 0 && lobby_players[rows[pos-1]].team > team) --pos;
        rows.insertAt(pos,i);
    }
    float width = ImGui_GetContentRegionAvailWidth();
    ImGui_PushMenuFont(true);
    float h = ImGui_GetFrameHeight();
    ImGui_PopFont();
    float more = max(38.0f,h*1.25f);
    float team_width = min(width*.34f,max(87.0f,mp_window_scale*100));
    float label = width-team_width-more-10;
    float role = min(label*.46f, ImGui_CalcTextSize("Player").x+24);
    for(uint i = 0; i < rows.length(); ++i) {
        LobbyPlayer player = lobby_players[rows[i]];
        ImGui_PushID(int(player.id));
        vec3 color = LobbyTeamColor(player.team);
        vec4 accent(color * (player.bot ? .40f : .70f) + vec3(player.bot ? .49f : .30f),1);
        vec2 a = ImGui_GetCursorScreenPos();
        ImDrawList_AddRectFilled(a,a+vec2(width,h),ImGui_GetColorU32(vec4(color,player.bot ? .09f : .18f)));
        bool next = i+1 < rows.length() && lobby_players[rows[i+1]].team == player.team;
        ImDrawList_AddRectFilled(a,a+vec2(4,h+(next ? 3 : 0)),ImGui_GetColorU32(vec4(color,1)));
        if(player.host || player.leader)
            ImDrawList_AddCircleFilled(a+vec2(11,h*.5f),3.6f,
                ImGui_GetColorU32(player.host ? vec4(1,.77f,.3f,1) : kLobbyTitle));
        bool watching = PartyContains(lobby_party["watching"],player.id);
        bool ready = lobby_voting && PartyContains(lobby_party["ready_players"],player.id);
        string status = player.bot ? "Bot" : player.placeholder ? "Open" : watching ? "Watch" : "Player";
        if(ready) ImDrawList_AddRectFilled(a+vec2(role+5,h-3),a+vec2(label,h-1),ImGui_GetColorU32(vec4(.47f,1,.63f,1)));
        LobbyCaption(status,a+vec2(18,0),a+vec2(role,h),player.connected || player.bot ? accent : kLobbyDim);
        LobbyCaption(player.name,a+vec2(role+6,0),a+vec2(label,h),player.bot || player.placeholder ? accent : vec4(1));
        ImGui_Dummy(vec2(label,h));
        LobbyHint("Slot " + player.slot_index + "   /   " + player.name + "   /   " + LobbySeatRole(player));
        ImGui_SameLine(0,5);
        int team = min(teams-1,max(0,player.team-1));
        ImGui_BeginDisabled(LobbyMigrationBusy() || !LobbyCanSetPlayerTeam(player.id));
        ImGui_PushItemWidth(team_width);
        if(MPTeamCombo(team,teams)) LobbySetPlayerTeam(player.id, team+1);
        ImGui_PopItemWidth();
        ImGui_EndDisabled();
        LobbyHint("Change team for " + player.name + ". Slots and upgrades stay together.");
        ImGui_SameLine(0,5);
        if(ImGui_Button("...",vec2(more,h))) LobbySeatOpen(player.id);
        if(focus && i == 0) {
            ImGui_SetItemDefaultFocus();
            ImGui_SetKeyboardFocusHere(-1);
            focus_lobby_form = false;
        }
        LobbyHint("Manage slot " + player.slot_index + "   /   " + player.name);
        ImGui_PopID();
    }
    ImGui_PopStyleVar();
    if(fixed_footer) ImGui_EndChild();
    DrawSeatModal(scale);
    if(fixed_footer) {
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
    DrawLobbySessionActions(open_height);
    LobbyEndForm();
}

bool LobbyModeIsArena() {
    return LobbyGetMode() == "com-wolfire-arena" || LobbyGetCampaign() == "com-wolfire-arena";
}

bool LobbyModeIsCampaign() {
    return !LobbyModeIsArena() && !LobbyGetBuildMode() && LobbyGetCampaign() != "" &&
           LobbyGetCampaign() != "com-wolfire-sandbox-levels" && LobbyGetMode() != "sandbox";
}

void DrawLobbySessionActions(float open_height) {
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
    if(open_height > 0.0f) {
        if(MPButton("Open to online players", vec2(-1.0f,open_height),true)) {
            notice = LobbyOpenToNetwork() ? "" : "Could not enable online hosting.";
        }
        LobbyHint("Start hosting online. Joining players follow the slot rule above.");
    }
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
        if(!LobbyGetBuildMode()) {
            array<string> revival = {"Mode default", "Manual", "Auto after combat", "Off"};
            int choice = LobbyGetModeSetting("teammate_revival");
            ImGui_TextColored(kLobbyDim, "Teammate revival");
            ImGui_PushItemWidth(-1.0f);
            if(MPCombo("##party_revive", choice, revival)) LobbySetModeSetting("teammate_revival", choice);
            ImGui_PopItemWidth();
            LobbyHint("Manual requires dragging a downed ally for 3 seconds. Auto revives after 6 seconds out of combat. Normal round, lives and respawn rules still apply.");
            ImGui_Spacing();
        }
    }
    bool honour = LobbyGetHonourMode();
    if(MPCheckbox("Honour mode", honour)) LobbySetHonourMode(honour);
    LobbyHint("Disable manual saves and autosaves for this session.");
    bool check = lobby_party["check"].asBool();
    if(MPCheckbox("Ready check",check)) LobbyPartyAction("check",0,check ? 1 : 0);
    LobbyHint("One vote per connection. Local leaders ready their whole party. A solo party can always start immediately.");
    bool late = LobbyGetAllowLatecomers();
    if(MPCheckbox("Allow latecomers", late)) LobbySetAllowLatecomers(late);
    LobbyHint("Allow new network players and split-screen controllers to join after the game starts.");
    if(late) {
        int choice = lobby_party["arrivals"].asInt();
        array<string> policies = {"Join immediately","Join next round","Spectate until admitted"};
        ImGui_TextColored(kLobbyDim,"Late arrivals");
        ImGui_PushItemWidth(-1);
        if(MPCombo("##arrival", choice, policies)) LobbyPartyAction("arrivals",0,choice);
        ImGui_PopItemWidth();
        LobbyHint("Wait for a new round, battery, checkpoint or map. The host can bring people in sooner from Players.");
        ImGui_Spacing();
    }
    bool all_pause = LobbyGetAllowAllPause();
    if(MPCheckbox("Everyone may pause", all_pause)) {
        LobbySetAllowAllPause(all_pause);
    }
    LobbyHint("Allow every player to pause. Off: only the host can pause.");
    ImGui_TextColored(kLobbyDim, "Otherwise only the lobby host may pause.");
    ImGui_Spacing();
    if(!show_mode_settings || selected_launcher !is null || LobbyGame(lobby_modes[LobbySelectedMode()]) != "PvP") {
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
        else if(LobbyGetMode() == "wolfire_survivors")
            team_hint = "Each team faces a continuous stream of enemies.";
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
    if(lobby_unconfirmed_mods) {
        ImGui_TextWrapped("Some mods have no declared multiplayer support. Use matching mods on each computer. Scripts may assume a single player.");
    }
    if(LobbyIsHost()) {
        if(LobbyIsLocalOnly()) {
            ImGui_TextWrapped("Local party. Online hosting is off.");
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
    ImGui_TextColored(kLobbyTitle, "Edit slot name");
    ImGui_BeginDisabled(LobbyMigrationBusy() || !LobbyCanRenamePlayer(uint(editing_name)));
    ImGui_PushItemWidth(-1.0f);
    bool appearing = focus_name;
    focus_name = false;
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
    if(lobby_page == lp_difficulty && (!LobbyHasDifficulty() || !LobbyHasRules())) LobbyRoot(0);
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
        // Available content grows with the scroll offset. Size the cards
        // from the actual viewport, less the space taken by any notice.
        float top = ImGui_GetCursorScreenPos().y - ImGui_GetWindowPos().y + ImGui_GetScrollY();
        area.y = max(70.0f,floor(ImGui_GetWindowSize().y - pad - top));
        if(lobby_page == lp_last_match) LastMatchPage(scale);
        else if(selected_launcher !is null && lobby_page == lp_root) LobbyModPreview(area);
        else if(lobby_page == lp_games || (selected < 0 && lobby_page == lp_root)) LobbyGames(area.y);
        else if(lobby_page == lp_root) LobbyPreview(lobby_modes[selected],area);
        else if(lobby_page == lp_maps || lobby_page == lp_modes) LobbyBrowse(selected,area);
        else LobbyRulesScreen(scale);
        DrawVariantRemoval(scale);
        LobbyEndForm();
    }
    if(!single_player) {
        if(lobby_compact) {
            if(lobby_page == lp_players) DrawPlayersForm(vec2(margin,y),vec2(width,browser_end-y),scale);
        } else {
            DrawPlayersForm(vec2(margin+width+lobby_gap,margin),vec2(roster,height),scale);
        }
    }
    DrawLobbyHint(vec2(margin,browser_end+lobby_gap),vec2(width,help_h),scale);
    ImGui_PopStyleColor(6);
    ImGui_PopStyleVar(2);
    MPStyleEnd();
}
