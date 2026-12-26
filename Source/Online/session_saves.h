// Host-local save cards and restoration at gameplay boundaries. Apache-2.0.
#pragma once
#include <limits>
#include <string>

namespace SessionSaves {
// Zero is always Continue. Manual IDs are sparse positive integers.
inline int ManualSlot(const std::string& name) {
    // Only canonical names can refer to a manifest. Ignore staging files,
    // slot0, aliases such as slot01 and values outside the script integer.
    if (name.size() < 10 || name.size() > 19 || name.compare(0, 4, "slot") ||
        name.compare(name.size() - 5, 5, ".json") || name[4] == '0') return -1;
    int result = 0;
    for (size_t i = 4; i < name.size() - 5; ++i) {
        const int digit = name[i] - '0';
        if (digit < 0 || digit > 9 || result > (std::numeric_limits<int>::max() - digit) / 10) return -1;
        result = 10 * result + digit;
    }
    return result;
}
std::string List();
int SaveNew();
bool Exists(int slot);
std::string Card(int slot, const std::string& field);
bool CanWrite();
bool Save(int slot);
bool Delete(int slot, const std::string& expected_image);
bool Load(int slot);
std::string Status();
bool Loading();
bool HasSoloRoster();
void RestoreSoloRoster();
bool ResumingGameplay();
void SetCampaignTransition(bool pending, const std::string& destination);
bool CampaignTransition(std::string& destination);
void Autosave();
void FinishSurvivalRun();
bool EndSurvivalRun();
bool RetrySurvivalRun();
void OnReturnToLobby();
void SceneLoaded();
void SceneClosed();
void Update();
void CaptureFrame();
int LobbySlot(const std::string& mode, const std::string& campaign, const std::string& map, bool build);
bool ResumeLobby(const std::string& mode, const std::string& campaign, const std::string& map, bool build);
void LeaveLobby();
int ArenaRound(int round);
void ArenaArmed();
int ArenaPoints(int avatar, int points);
void ArenaState(const std::string& state);
std::string ArenaRestore();
}  // namespace SessionSaves
