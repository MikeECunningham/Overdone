// Difficulty configuration uses the lobby's native navigation and Settings artwork.
// License: Apache-2.0.

#include "lobby_scaling_controls.as"
#include "ai/options.as"

void DrawInsaneControls() {
    if(LegacyOverhaulActive()) {
        ImGui_TextWrapped("The Overhaul mod replaces the built-in AI. Disable it in Mods to use Insane and bot training.");
    }
    bool allow_insane = GetConfigValueBool("insane_ai");
    string title = allow_insane ? "Insane AI" : "Insane AI (lobby bots only)";
    bool expanded = ImGui_CollapsingHeader(title+"###insane_settings", 0);
    LobbyHint(allow_insane ? "These controls affect enemies and lobby bots that reach Insane."
                          : "Only lobby bots set or trained to Insane use these tactics. The Director cannot give them to enemies.");
    if(!expanded) return;
    for(uint i = 0; i < kInsaneScales.length(); ++i) {
        string key = kInsaneScales[i];
        array<string> values = {"0%", "25%", "50%", "75%", "100%"};
        if(i != 0) {
            values.insertLast("125%"); values.insertLast("150%");
            values.insertLast("175%"); values.insertLast("200%");
        }
        int current = min(int(values.length())-1, max(0, int(GetConfigValueFloat(key)*4.0f+0.5f)));
        ImGui_Text(kInsaneScaleNames[i]);
        ImGui_PushItemWidth(-1.0f);
        if(MPCombo("##"+key, current, values)) {
            SetConfigValueFloat(key, float(current)*0.25f);
            SaveConfig();
        }
        ImGui_PopItemWidth();
        if(i == 0) LobbyHint("At zero everyone fights at full skill. At 100% beginners fight alongside veterans.");
    }
    for(uint i = 0; i < kInsaneToggles.length(); ++i) {
        string key = kInsaneToggles[i];
        bool on = GetConfigValueBool(key);
        if(ImGui_Checkbox(kInsaneToggleNames[i]+"##"+key, on)) {
            SetConfigValueBool(key, on);
            SaveConfig();
        }
    }
}

void DrawLobbyBaseDifficulty() {
    ImGui_TextColored(kLobbyTitle, LobbyDynamicArchetype() ? "Maximum difficulty" : "Starting difficulty");
    array<string> presets = GetConfigValueOptions("difficulty_preset");
    string current = GetConfigValueString("difficulty_preset");
    ImGui_PushItemWidth(-1.0f);
    if(MPBeginCombo("##base_difficulty", current)) {
        for(uint i = 0; i < presets.length(); ++i) {
            bool selected = current == presets[i];
            if(MPComboOption(presets[i], selected)) {
                SetConfigValueString("difficulty_preset", presets[i]);
                SetConfigValueInt("difficulty_preset_value", int(i) + 1);
                SaveConfig();
            }
            if(selected) ImGui_SetItemDefaultFocus();
        }
        MPEndCombo();
    }
    ImGui_PopItemWidth();
    LobbyHint("Insane unlocks advanced tactics. Dynamic archetype uses this selection as the highest difficulty enemies can reach.");
    DrawLobbyArchetype();
    DrawInsaneControls();
}
