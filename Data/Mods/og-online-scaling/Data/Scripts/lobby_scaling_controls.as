// Host controls for the Difficulty Scaling mod. Apache-2.0.
bool LobbyScalingDifficulty() { return ModSessionFeature("scaling") && GetConfigValueBool("difficulty_scaling"); }

bool LobbyDynamicArchetype() {
    return LobbyScalingDifficulty() && LobbyGetModeSetting("challenge_dynamic_archetype") != 0;
}

void DrawLobbyArchetype() {
    if(!LobbyScalingDifficulty()) return;
    bool dynamic = LobbyDynamicArchetype();
    if(ImGui_Checkbox("Dynamic archetype##challenge_dynamic_archetype", dynamic) &&
       !LobbySetModeSetting("challenge_dynamic_archetype", dynamic ? 1 : 0))
        notice = "That mode setting could not be changed.";
    LobbyHint("Each enemy starts on Casual with 80% movement and attack speed. Promotions can reach the selected difficulty. Players and the world stay at normal speed.");
    if(dynamic) ImGui_TextWrapped("Casual start. The Director can promote each enemy up to " + GetConfigValueString("difficulty_preset") + ".");
}

void DrawLobbyDifficultyMode() {
    ImGui_TextColored(kLobbyDim, "Difficulty mode");
    int mode = LobbyScalingDifficulty() ? 1 : 0;
    array<string> modes = {"Traditional", "Scaling"};
    ImGui_BeginDisabled(!LobbyIsHost() || LobbyMigrationBusy());
    ImGui_PushItemWidth(-1.0f);
    if(MPCombo("##difficulty_mode", mode, modes)) {
        SetConfigValueBool("difficulty_scaling", mode == 1);
        SaveConfig();
    }
    ImGui_PopItemWidth();
    ImGui_EndDisabled();
    LobbyHint("Traditional uses the selected preset. Scaling lets the Director spend extra credits on enemies. Survival always has a basic wave budget.");
}

// Compact versions of the colored difficulty cards. The normal ImGui button
// retains controller focus and the stock menu sound/hover treatment.
float DirectorRowHeight() { return max(36.0f*mp_window_scale,ImGui_GetFrameHeight()+4.0f); }

// Compact rows leave the category and its price explanation visible together.
// At split-screen widths the label moves above the choices.
void DirectorLabel(const string &in label, const string &in hint) {
    float width = ImGui_GetContentRegionAvailWidth();
    if(width >= 610.0f*mp_window_scale) {
        float left = floor(min(224.0f*mp_window_scale,width*.27f));
        vec2 a = ImGui_GetCursorScreenPos();
        ImGui_Dummy(vec2(left,DirectorRowHeight()));
        LobbyCaption(label, a+vec2(8,0), a+vec2(left,DirectorRowHeight()),vec4(1));
        LobbyHint(hint);
        ImGui_SameLine(0,lobby_gap);
    } else {
        ImGui_TextColored(kLobbyDim,label);
        LobbyHint(hint);
    }
}

void DirectorHeading(const string &in title, const string &in text) {
    ImGui_Spacing();
    vec2 a = ImGui_GetCursorScreenPos();
    ImGui_Dummy(vec2(ImGui_GetContentRegionAvailWidth(),max(30.0f*mp_window_scale,ImGui_GetFrameHeight())));
    vec2 b = ImGui_GetItemRectMax();
    ImDrawList_AddRectFilled(a,b,ImGui_GetColorU32(vec4(.07f,.20f,.28f,.9f)));
    ImDrawList_AddRectFilled(a,vec2(a.x+3,b.y),ImGui_GetColorU32(kLobbyTitle));
    LobbyCaption(title,a+vec2(10,0),b,kLobbyTitle,true);
    ImGui_TextWrapped(text);
}

int DifficultyRateButtons(const string &in key, int current, const string &in hint, bool prices) {
    array<string> names = {"Off", "Gentle", "Standard", "Brisk", "Nightmare"};
    array<vec4> colors = {vec4(0.45f,0.45f,0.45f,1), HexColor("#49EA86"),
                          HexColor("#FFD53D"), HexColor("#C00000"), HexColor("#944AE8")};
    array<string> income = {"No contribution.", "Half the standard amount.", "Standard contribution.", "1.5 times the standard amount.", "Twice the standard amount."};
    array<string> premium = {"No purchases in this category.", "Costs rise fastest.", "Standard prices.", "Costs rise more slowly.", "Lowest premium for higher tiers."};
    float width = max(1.0f,(ImGui_GetContentRegionAvailWidth()-24.0f)/5.0f);
    int result = -1;
    ImGui_PushID(key);
    ImGui_PushMenuFont(true);
    for(int i=0;i<5;++i) {
        if(i != 0) ImGui_SameLine(0.0f,6.0f);
        ImGui_SetWindowFontScale(mp_window_scale*kMPTextScale);
        float text_width = ImGui_CalcTextSize(names[i]).x;
        ImGui_SetWindowFontScale(mp_window_scale*kMPTextScale*min(1.0f,(width-12.0f)/max(1.0f,text_width)));
        ImGui_PushStyleColor(ImGuiCol_Button, current == i ? colors[i] : vec4(0.10f,0.10f,0.10f,1));
        ImGui_PushStyleColor(ImGuiCol_ButtonHovered, colors[i]);
        ImGui_PushStyleColor(ImGuiCol_Text, current == i && i < 3 ? vec4(0.07f,0.07f,0.07f,1) : vec4(1));
        if(ImGui_Button(names[i],vec2(width,DirectorRowHeight()))) {
            result = i; PlaySoundGroup("Data/Sounds/hit/hit_hard.xml");
        }
        LobbyHint(hint + "  " + names[i] + " - " + (prices ? premium[i] : income[i]));
        ImGui_PopStyleColor(3);
    }
    ImGui_SetWindowFontScale(mp_window_scale*kMPTextScale);
    ImGui_PopFont();
    ImGui_PopID();
    return result;
}

void DrawDirectorRate(const string &in key, const string &in label, const string &in hint, bool prices = false) {
    DirectorLabel(label,hint);
    int selected = DifficultyRateButtons(key, LobbyGetModeSetting(key), hint, prices);
    if(selected >= 0 && !LobbySetModeSetting(key,selected)) notice = "That mode setting could not be changed.";
}

void DrawLobbyPerformanceScaling() {
    string hint = "On win and On loss add credits after the selected result. Forced-50 adds credits for wins and deducts them on retries. A loss requires every human on the team to fall.";
    DirectorLabel("Performance",hint);
    int choice = max(0, min(3, LobbyGetModeSetting("challenge_performance")));
    array<string> choices = {"Off", "On win", "On loss", "Forced-50"};
    ImGui_PushItemWidth(-1.0f);
    if(MPCombo("##challenge_performance", choice, choices) && !LobbySetModeSetting("challenge_performance", choice))
        notice = "That mode setting could not be changed.";
    LobbyHint(hint);
    ImGui_PopItemWidth();
    if(choice != 0)
        DrawDirectorRate("challenge_performance_rate", "Performance rate",
            choice == 1 ? "Each win adds 0.4 credits at Standard." :
            choice == 2 ? "Each party wipe adds 0.5 credits at Standard." :
            "At Standard, wins add 0.8 credits. Each wipe removes 0.25 on retries of this encounter, up to 2.5.");
}

void DrawLobbyScalingControls() {
    bool survival = LobbyGetMode() == "survival" || LobbyGetMode() == "wolfire_survivors";
    bool stream = survival && LobbyGetModeSetting("og-online-survival.continuous") != 0;
    if(!LobbyScalingDifficulty()) {
        ImGui_TextWrapped(stream ? "The Director spends more as the clock runs. It can buy a faster arrival or a tougher enemy. The boss clock is set separately under Spawns." :
                          survival ? "The Director builds waves from battery and wave number alone. Choose Scaling to adjust its budget and prices." :
                                    "Choose Scaling to let the Director buy upgrades for enemies on top of the starting preset.");
        return;
    }
    DirectorHeading("Budget growth", "Higher rates add more credits to the shared enemy budget.");
    DrawDirectorRate("challenge_party", "Party size",
        "Each extra human adds credits. Companion bots contribute less. The Director can spend those credits on any enabled purchase.");
    DrawDirectorRate("challenge_time", "Active time", "Every five minutes of active play add 0.5 credits at Standard.");
    if(survival || LobbyModeIsArena() || LobbyModeIsCampaign())
        DrawDirectorRate("challenge_round", stream ? "Bosses defeated" : survival ? "Batteries cleared" : LobbyModeIsArena() ? "Matches completed" : "Levels completed",
            stream ? "Each boss milestone adds 0.8 credits at Standard. Teams reaching the same milestone count once." :
                     "Each completion adds 0.8 credits at Standard. Fractional credits add up before rounding.");
    DrawLobbyPerformanceScaling();
    DirectorHeading("Purchase costs", "Higher rates slow price increases. Off blocks spending in that category.");
    if(LobbyDynamicArchetype())
        DrawDirectorRate("challenge_archetype", "Archetype promotions",
            "Standard totals are 2 credits for Hardcore, 5 for Expert and 9 for Insane. Off keeps everyone on Casual.", true);
    DrawDirectorRate("challenge_ai", "AI training", "All enemies can train. Only fighters on Insane can learn tactical drills such as aerial attacks.", true);
    DrawDirectorRate("challenge_stats", "Combat stats", "Health, damage, throw speed and throw range share a rising cost per fighter.", true);
    DrawDirectorRate("challenge_armor", "Armor", "Additional armor pieces get more expensive. Existing gear stays in place.", true);
    DrawDirectorRate("challenge_weapons", "Weapons", stream ?
        "Set the premium for stronger weapons above a dagger. More weapons become available over time." : survival ?
        "Set the premium for stronger weapons above a dagger. Wave weapons unlock at battery 4." :
        "Set the premium for stronger weapons above a dagger. Authored weapons stay in place.", true);
    if(survival || LobbyModeIsCampaign())
        DrawDirectorRate("challenge_count", stream ? "Faster arrivals" : "Extra enemies", stream ?
            "Set the price of shortening the next delay in half-second steps. Spawns sets the base delay and maximum reduction. Bosses stay on their own clock." : survival ?
            "Each additional fighter raises the cost of the next. The first fighter is always available." :
            "Each reinforcement costs more than the last. Story enemies are always present.", true);
    if(survival)
        DrawDirectorRate("challenge_species", "Species", "Set the premium for stronger species. Mice are always available.", true);
    ImGui_Spacing();
    ImGui_TextWrapped("Changes apply to future plans. Current enemies keep their upgrades.");
}
