// Last match is a detached, read-only snapshot. No live score or avatar IDs.
// License: Apache-2.0.
JSONValue last_match;
string last_title, last_art, last_result;
bool have_last_match = false;

void ReadLastMatch() {
    have_last_match = false;
    string data = LobbyLastMatch();
    if(data == "") return;
    JSON json;
    json.parseString(data);
    last_match = json.getRoot();
    string map = last_match["map"].asString();
    if(map == "") return;
    string mode = last_match["mode"].asString();
    string label = LobbyLevelTitle(map);
    last_art = "";
    for(uint i = 0; i < lobby_modes.length(); ++i) {
        LobbyModeChoice@ choice = lobby_modes[i];
        if(choice.id != mode) continue;
        mode = choice.title;
        last_art = choice.thumbnail;
        for(uint j = 0; j < choice.maps.length(); ++j) {
            LobbyMapChoice@ place = choice.maps[j];
            if(place.path != map) continue;
            label = place.title;
            if(place.thumbnail != "") last_art = place.thumbnail;
            break;
        }
        break;
    }
    last_title = mode == "" ? label : mode + "   /   " + label;
    last_result = last_match["summary"].asString();
    if(last_result == "") last_result = last_match["players"].asInt() + " participants";
    have_last_match = true;
}

void LastMatchCard(vec2 area) {
    float h = min(area.y * .38f, 90 * mp_window_scale);
    vec2 size(min(area.x*.72f, max(320 * mp_window_scale, area.x*.46f)), h);
    if(LobbyCard("last_match","Last match",last_result,last_art,size,false,true)) LobbyOpen(lp_last_match);
    LobbyHint(last_title + "   /   " + last_result + ". View results and set up a rematch.");
}

void QueueLastMatch() {
    if(!LobbyQueueRematch()) {
        notice = "The previous match could not be set up.";
        return;
    }
    @selected_launcher = null;
    LobbyRoot(card_start);
}

void MatchRecapRow(JSONValue &in row, bool heading, float width, float line) {
    vec2 at = ImGui_GetCursorScreenPos();
    vec4 color = heading ? kLobbyTitle : vec4(1);
    if(!heading) {
        vec3 team = LobbyTeamColor(row[1].asInt());
        ImDrawList_AddRectFilled(at,at+vec2(width,line),ImGui_GetColorU32(vec4(team*.43f,.64f)));
        ImDrawList_AddRectFilled(at,at+vec2(4,line),ImGui_GetColorU32(vec4(team,1)));
    }
    array<string> labels = {"Player","Team","Kills","Deaths","Assists","Points"};
    for(int i=0; i<6; ++i) {
        float x = i == 0 ? 0 : (.34f+float(i-1)*.132f)*width;
        float end = x + width * (i == 0 ? .34f : .132f);
        string value = heading ? labels[i] : i == 0 ? row[0].asString() : ""+row[i].asInt();
        LobbyCaption(value,at+vec2(x+(i==0 ? 10 : 2),0),at+vec2(end-3,line),color);
    }
    ImGui_Dummy(vec2(width,line));
}

void LastMatchPage(float scale) {
    if(!have_last_match) { LobbyRoot(card_game); return; }
    ImGui_TextColored(kLobbyTitle,last_title);
    ImGui_TextWrapped(last_result);
    float height = max(32.0f,42*scale);
    if(MPButton("Back",vec2(92*scale,height))) LobbyRoot(card_game);
    if(focus_lobby_form) {
        ImGui_SetWindowFocus();
        ImGui_SetKeyboardFocusHere(-1);
        focus_lobby_form = false;
    }
    if(LobbyEditing()) {
        ImGui_SameLine(0,lobby_gap);
        if(MPButton("Queue rematch",vec2(174*scale,height))) QueueLastMatch();
        LobbyHint("Restore this map and rules for the current party. Use Start or Ready to play.");
        LobbyReplayAction(height,scale);
    }
    JSONValue rows = last_match["rows"];
    if(rows.size() == 0) return;
    ImGui_BeginChild("##recap_players",vec2(0),false,ImGuiWindowFlags_NavFlattened);
    float width = ImGui_GetContentRegionAvailWidth();
    float line = max(ImGui_GetTextLineHeight()*1.55f,28*scale);
    MatchRecapRow(rows[0],true,width,line);
    for(uint i=0; i<rows.size(); ++i) MatchRecapRow(rows[i],false,width,line);
    if(int(rows.size()) < last_match["players"].asInt()) ImGui_Text("Showing the first " + rows.size() + " players.");
    ImGui_EndChild();
}
