// Difficulty configuration uses the lobby's native navigation and Settings artwork.
// License: Apache-2.0.

#include "lobby_scaling_controls.as"

void DrawLobbyBaseDifficulty() {
    ImGui_TextColored(kLobbyTitle, "Starting difficulty");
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
    LobbyHint("Casual, Hardcore and Expert retain their original combat behavior, speed and assistance settings.");
}
