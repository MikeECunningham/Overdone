// Source numbers belong to this scan only. The engine persists the folders
// and mod preferences, so reordering a list never changes a mod's identity.
bool sources_open = false;
bool source_focus = false;
bool refresh_sources = false;
string source_path;
string source_error;
string source_notice;

string SourceName(int group) {
    if(group == 0) return "Local Mods";
    if(group == 1) return "Steam Workshop";
    string path = ModSourcePath(group);
    string leaf = path.substr(path.findLast("/") + 1);
    // Folder names often repeat on different drives. Keep the same
    // priority number in the list, the inspector and the Sources panel.
    return (group - 1) + ". " + (leaf == "" ? path : leaf);
}

string ShortModLabel(const string &in label, uint limit) {
    if(GetCodepointCount(label) <= limit) return label;
    return label.substr(0, GetLengthInBytesForNCodepoints(label, limit - 3)) + "...";
}

void SelectSource(int group) {
    search.filter = group;
    search.GetSearchResults(search.query);
    imGUI.receiveMessage(IMMessage("refresh_menu_by_id"));
}

void CloseModSources() {
    sources_open = false;
    imGUI.receiveMessage(IMMessage("refresh_menu_by_id"));
}

void AddSourceButton(IMDivider@ parent, string caption, float width, int group) {
    IMContainer button("source_" + group, width, 75);
    IMMessage action("mod_source", group);
    button.addLeftMouseClickBehavior(IMFixedMessageOnClick(action), "");
    button.addLeftMouseClickBehavior(button_press_sound, "");
    button.addMouseOverBehavior(button_hover_sound, "");
    button.sendMouseOverToChildren(true);
    AddControllerItem(button, action);

    IMImage frame(button_background_diamond_thin);
    frame.setSize(vec2(width, 75));
    frame.setClip(false);
    frame.addMouseOverBehavior(IMMouseOverScale(move_time, 10.0f, inQuartTween), "");
    bool selected = group == search.filter || (group == -2 && search.filter >= 2);
    if(selected) frame.setColor(vec4(4, 3.5f, 2.5f, 1));
    button.addFloatingElement(frame, "source_border", vec2(0));
    IMText text(caption, button_font_small);
    text.setZOrdering(3);
    if(selected) text.setColor(HexColor("#FFD691"));
    text.addMouseOverBehavior(text_color_mouse_over, "");
    button.setElement(text);
    parent.appendSpacer(20);
    parent.append(button);
}

void AddSourceHeader(IMDivider@ parent, int group) {
    IMContainer row(650, mod_header_height);
    row.setAlignment(CALeft, CACenter);
    IMImage stripe(white_background);
    stripe.setSize(vec2(650, mod_header_height));
    stripe.setColor(vec4(0, 0, 0, 0.6f));
    row.addFloatingElement(stripe, "stripe", vec2(0));
    IMText text("  " + ShortModLabel(SourceName(group), 26) + "  (" + search.matches[group] + ")", button_font_extra_small);
    text.setColor(HexColor("#FFD691"));
    text.setZOrdering(3);
    row.setElement(text);
    parent.append(row);
}

void AddSourceDetails(IMDivider@ panel, ModID mod) {
    int group = ModGetSourceGroup(mod);
    panel.appendSpacer(80);
    IMText source(ShortModLabel(SourceName(group), 19), button_font_small);
    source.setColor(HexColor("#FFD691"));
    panel.append(source);
    panel.appendSpacer(15);
    string version = ModGetVersion(mod);
    if(version != "") {
        IMText version_text("Version " + ShortModLabel(version, 14), button_font_extra_small);
        panel.append(version_text);
    }
    IMText status(ModIsActive(mod) ? "Enabled" : "Disabled", button_font_extra_small);
    if(ModIsActive(mod)) status.setColor(HexColor("#9DD377"));
    panel.append(status);
    if(ModGetSupportsOnline(mod)) {
        IMText online("Multiplayer supported", button_font_extra_small);
        panel.append(online);
    }
}

// File scans can invalidate the IDs being rendered. Apply them before the
// next menu update, after the current ImGui frame has finished.
void ChangeSource(int group) {
    source_error = ChangeModSource(group, group == -1 ? source_path : "");
    if(source_error != "") return;
    if(group == -1) source_path = "";
    source_notice = group == -1 ? "Folder added." : "Folder removed.";
    search.filter = -1;
    refresh_sources = true;
}

void DrawModSources() {
    vec2 display = ImGui_GetDisplaySize();
    float scale = max(0.7f, min(1.6f, min(display.x / 1280.0f, display.y / 820.0f)));
    vec2 size(min(display.x - 32, 1020 * scale), min(display.y - 32, 710 * scale));
    float gap = 10 * scale;
    float button_height = 46 * scale;
    float action_width = 168 * scale;
    MPStyleBegin();
    ImGui_SetNextWindowPos((display - size) * 0.5f, ImGuiSetCond_Always);
    ImGui_SetNextWindowSize(size, ImGuiSetCond_Always);
    ImGui_PushStyleVar(ImGuiStyleVar_WindowPadding, vec2(26, 20) * scale);
    ImGui_PushStyleVar(ImGuiStyleVar_ItemSpacing, vec2(gap));
    if(source_focus) ImGui_SetNextWindowFocus();
    ImGui_Begin("Mod sources", ImGuiWindowFlags_NoTitleBar | ImGuiWindowFlags_NoSavedSettings |
                ImGuiWindowFlags_NoMove | ImGuiWindowFlags_NoResize | ImGuiWindowFlags_NoCollapse);
    MPWindowScale(scale);
    MPPanelBackground();
    MPHeading("Mod sources", 54);
    ImGui_TextWrapped("The first copy of each mod takes priority. Subscribe in Steam, then rescan here when the download finishes.");

    float reserve = 2 * button_height + 6 * gap + 2 * ImGui_GetTextLineHeightWithSpacing();
    ImGui_BeginChild("Mod folders", vec2(0, max(80.0f, ImGui_GetContentRegionAvail().y - reserve)), true);
    MPWindowScale(scale);
    for(int group = 0; group < ModSourceCount(); ++group) {
        if(group > 0) ImGui_Separator();
        float right = ImGui_GetContentRegionAvailWidth() - action_width;
        string name = ShortModLabel(SourceName(group), 28) + " (" + search.counts[group] + ")";
        if(group == 1 && !IsWorkshopAvailable()) {
            bool enabled = GetConfigValueBool("steam_workshop_mods");
            if(MPCheckbox(name, enabled)) {
                SetConfigValueBool("steam_workshop_mods", enabled);
                source_error = "";
                source_notice = enabled ? "Workshop enabled." : "Workshop disabled.";
                refresh_sources = true;
            }
        } else {
            ImGui_TextColored(vec4(1, 0.84f, 0.57f, 1), name);
        }
        if(group >= 2) {
            ImGui_SameLine(right - action_width - gap);
            if(MPButton("Remove##" + group, vec2(action_width, button_height))) ChangeSource(group);
        }
        ImGui_SameLine(right);
        if(MPButton("View##" + group, vec2(action_width, button_height))) {
            sources_open = false;
            search.ResetSearch();
            search.cursor_offset = 0;
            SelectSource(group);
        }
        string path = ModSourcePath(group);
        if(group == 0) ImGui_TextWrapped("Bundled mods and your local Mods folder");
        ImGui_TextWrapped(path == "" ? "No installed Workshop folder found for Overgrowth." : path);
        ImGui_Spacing();
    }
    ImGui_EndChild();

    ImGui_TextWrapped("Full path to a mod or a folder of mods. Removing a source keeps its files.");
    ImGui_PushItemWidth(ImGui_GetContentRegionAvailWidth() - action_width - gap);
    ImGui_PushStyleColor(ImGuiCol_FrameBg, vec4(0.14f, 0.14f, 0.14f, 1));
    ImGui_PushStyleVar(ImGuiStyleVar_FramePadding, vec2(gap, max(2.0f, (button_height - ImGui_GetTextLineHeight()) * 0.5f)));
    bool add = ImGui_InputText("##mod_folder_path", source_path, 1024, ImGuiInputTextFlags_EnterReturnsTrue);
    ImGui_PopStyleVar();
    ImGui_PopStyleColor();
    ImGui_PopItemWidth();
    ImGui_SameLine();
    if(MPButton("Add folder", vec2(action_width, button_height)) || add) ChangeSource(-1);
    if(source_error != "") ImGui_TextColored(vec4(1, 0.55f, 0.45f, 1), source_error);
    else if(source_notice != "" && !refresh_sources) {
        ImGui_TextColored(vec4(0.65f, 0.85f, 0.5f, 1), source_notice + " " + search.entries.size() + " mods available.");
    } else ImGui_Text("New Workshop and folder mods start disabled.");
    if(source_focus) {
        ImGui_SetKeyboardFocusHere();
        source_focus = false;
    }
    if(MPButton("Rescan", vec2(action_width, button_height))) {
        source_error = "";
        source_notice = "Rescan complete.";
        refresh_sources = true;
    }
    ImGui_SameLine(ImGui_GetContentRegionAvailWidth() - action_width);
    if(MPButton("Done", vec2(action_width, button_height), true)) CloseModSources();
    ImGui_End();
    ImGui_PopStyleVar(2);
    MPStyleEnd();
}
