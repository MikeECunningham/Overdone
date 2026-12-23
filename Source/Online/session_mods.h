// Host-owned mod state travels with a lobby or a host-local save. Apache-2.0.
#pragma once

#include <JSON/json.h>
#include <cstdint>
#include <string>

namespace SessionStats {
struct Ranks;
}
namespace SessionMods {
enum class Scope { Network, Save, Handoff };  // Handoff includes private save-only data for the new host.
Json::Value Snapshot(Scope scope);
bool Validate(const Json::Value& mods, Scope scope, std::string& error);
void Restore(const Json::Value& mods, Scope scope);
void RestoreGameplay(const Json::Value& save);
bool ReceiveUpdate(const Json::Value& mods);
void PublishFeature(const std::string& feature);
void Clear();
bool NeedsLocalRoster(const std::string& mode);
std::string GetData(const std::string& id);
bool SetData(const std::string& id, const std::string& json);
bool SetStatModifier(const std::string& id, uint32_t player, const std::string& stat, int ranks);
int StatModifier(const std::string& id, uint32_t player, const std::string& stat);
int StatRank(uint32_t player, const std::string& stat);
bool ApplyStatModifiers(uint32_t player, SessionStats::Ranks& ranks);
double WalletBalance(const std::string& id, const std::string& currency, const std::string& account, bool pending);
bool WalletCredit(const std::string& id, const std::string& currency, const std::string& account, double amount, bool pending);
bool WalletSpend(const std::string& id, const std::string& currency, const std::string& account, double amount);
bool WalletLose(const std::string& id, const std::string& currency, const std::string& account, double amount, bool use_held);
bool WalletCommit(const std::string& id, const std::string& currency, const std::string& account);
bool WalletDiscard(const std::string& id, const std::string& currency, const std::string& account);
void MigrateSave(Json::Value& save);
void KeepLobbyEdits(Json::Value& saved_mods);
void CloseLegacyRoundShop(Json::Value& saved_mods);
}
