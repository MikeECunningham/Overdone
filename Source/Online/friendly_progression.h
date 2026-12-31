// Session progression for campaign chapters and Arena rounds. Apache-2.0.
#pragma once
#include <JSON/json.h>
#include <Online/stat_modifiers.h>
#include <array>
#include <cstdint>
#include <string>
#include <vector>

class MovementObject;
namespace FriendlyProgression {
using StatRanks = SessionStats::Ranks;
struct AssignedWeapon {
    std::string category;
    uint32_t purchase = UINT32_MAX; // seat that contributed this copy to the equipment pool
};
struct Build : StatRanks {
    std::array<int, 9> armor{}; // front, back, head, forearms, shoulders, thighs
    std::array<AssignedWeapon, 4> weapons; // left/right hand, then left/right belt
    int ai = 0;                            // Casual, Hardcore, Expert, Insane, Scaling
    bool recruited = false, trained = false;
    uint32_t owner = UINT32_MAX;
};
struct UpgradeDefinition {
    std::string id, label, artwork, prerequisite;
    int rarity;
};
std::vector<UpgradeDefinition> UpgradeCatalog();
void CaptureMapUpgrades();
Build GetBuild(uint32_t player);
int EarnedLevels(uint32_t player);
float AttackMultiplier(int attacker, bool flesh);
bool ApplyRace(uint32_t player, bool bot, MovementObject& avatar);
int SurvivalShopSeconds();
bool Enabled();
bool HasHandicap(uint32_t player);
bool CanSetHandicap(uint32_t actor, uint32_t player);
bool SetHandicap(uint32_t actor, uint32_t player, bool enabled);
void Checkpoint(int checkpoint = 0, int source = -1);
void ArenaWin(const std::vector<int>& winners, bool match, const std::vector<int>* participants = nullptr);
void CompetitiveDeath(uint32_t player);
void CompetitiveRespawn(int avatar);
void CompetitiveRound(const std::vector<int>& winners, bool final, const std::vector<int>& match_winners);
void BeginCompetitiveRoundShop();
bool CompetitiveIntermissionOpen();
void SurvivalClear(int battery, int wave, const std::vector<int>& winners, int spent = 0);
void SurvivalBossChest(int team, int milestone);
bool RecycleSurvivalWeapon(int item, int team, int holder);
void CloseSurvivalUpgrades();
void FinishSurvivalUpgrades();
void ResetAttempt();
void CampaignComplete();
bool BeginShop(bool campaign_final = false);
bool ShopOpen();
bool CanBrowseShop(uint32_t actor);
bool ShopHealingEnabled();
bool LoopChosen();
Json::Value View(uint32_t actor, uint32_t target, bool browsing = false);
bool Act(uint32_t actor, uint32_t target, const std::string& action, const std::string& key,
         unsigned expected_reward_generation = 0);

// Session, network and character hooks.
void NewSession(bool keep_slot_handicaps = false);
void SetSavedProfileRun(const std::string& run_id);
void NewWorld();
void ForgetPlayer(uint32_t player);
void Update();
void ReportRecovery(int victim);
void ReportHit(int victim, int attacker, float damage, bool defeat);
bool ReceiveEvent(uint8_t peer, const Json::Value& message);
bool ReceiveAction(uint32_t actor, const Json::Value& message);
Json::Value Snapshot(bool include_purchase_notice = false);
bool Restore(const Json::Value& snapshot, bool validate_only = false);
}
