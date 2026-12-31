#include <Online/session_mods.h>
#include <Internal/modloading.h>
#include <Internal/settings_changes.h>
#include <Main/engine.h>
#include <Online/Message/lobby_control.h>
#include <Online/friendly_progression.h>
#include <Online/online.h>
#include <Online/wallet_json.h>

#include <map>
#include <utility>

namespace SessionMods {
namespace {
constexpr size_t kMaxScriptBytes = 64 * 1024;
constexpr size_t kMaxTotalScriptBytes = 256 * 1024;
size_t DataBytes(const Json::Value& value) {
    return value.empty() ? 0 : Json::FastWriter().write(value).size();
}

// Updating one wallet should not serialize every other mod's data just to
// check the shared storage limit. Replace a part and its byte count together.
struct Part {
    Json::Value value{Json::objectValue};
    size_t bytes = 0;
    Part() = default;
    explicit Part(Json::Value next) : value(std::move(next)), bytes(DataBytes(value)) {}
};
struct Publication {
    Part data, wallets, modifiers;
    size_t Size() const { return data.bytes + wallets.bytes + modifiers.bytes; }
};
std::map<std::string, Publication> publications;

const Publication& Current(const std::string& id) {
    static const Publication empty;
    auto it = publications.find(id);
    return it == publications.end() ? empty : it->second;
}

bool CanWrite() {
    auto* online = Online::Instance();
    return online->IsHosting() || (online->CanAdoptLocalSession() && Engine::Instance()->IsLevelLoaded());
}

size_t Retained(const std::string& except) {
    size_t bytes = 0;
    for (const auto& entry : publications)
        if (entry.first != except) bytes += entry.second.Size();
    return bytes;
}

ModInstance* ActiveMod(const std::string& id) {
    for (auto* mod : ModLoading::Instance().GetMods())
        if (mod->IsActive() && mod->id.str() == id) return mod;
    return nullptr;
}
const std::string& Version(const ModInstance& mod, Scope scope) {
    if (scope == Scope::Handoff && !mod.SessionVersion(true).empty()) {
        static const std::string omitted;
        return omitted;  // Already carried in the ordinary network snapshot.
    }
    return mod.SessionVersion(scope == Scope::Network);
}
Json::Value Section(const ModInstance& mod, Scope scope) {
    Json::Value section;
    section["version"] = Version(mod, scope);
    const auto& state = Current(mod.id.str());
    section["data"] = state.data.value;
    if (!state.wallets.value.empty()) section["wallets"] = state.wallets.value;
    if (!state.modifiers.value.empty()) section["modifiers"] = state.modifiers.value;
    if (mod.session.feature == "progression") section["runtime"] = FriendlyProgression::Snapshot(scope == Scope::Network);
    if (mod.session.feature == "scaling")
        Json::Reader().parse(Online::Instance()->ModeChallengePayload(), section["runtime"], false);
    return section;
}

bool Runtime(const ModInstance& mod, const Json::Value& section, bool validate_only) {
    if (mod.session.feature == "scaling")
        return Online::Instance()->ReceiveModeChallenge(Json::FastWriter().write(section["runtime"]), validate_only);
    if (mod.session.feature == "progression")
        return FriendlyProgression::Restore(section["runtime"], validate_only);
    return !section.isMember("runtime");
}

bool Check(const Json::Value& mods, Scope scope, bool partial, std::string& error) {
    if (!mods.isObject()) {
        error = "The session mod list is invalid.";
        return false;
    }
    size_t data_bytes = 0;
    for (const auto& id : mods.getMemberNames()) {
        const auto& section = mods[id];
        const auto* mod = ActiveMod(id);
        if (!mod || Version(*mod, scope).empty()) {
            error = "Enable the required mod " + id + " to load this session.";
            return false;
        }
        if (!section.isObject() || !section["version"].isString() || section["version"].asString() != Version(*mod, scope)) {
            error = "Incompatible " + std::string(scope == Scope::Network ? "network" : "save") + " version for mod " + id + ".";
            return false;
        }
        const auto& data = section["data"];
        if (partial) data_bytes = Retained(id);
        const size_t bytes = DataBytes(data) + DataBytes(section["wallets"]) + DataBytes(section["modifiers"]);
        data_bytes += bytes;
        if (!data.isObject() || bytes > kMaxScriptBytes || data_bytes > kMaxTotalScriptBytes ||
            (section.isMember("wallets") && !Currency::ValidBook(section["wallets"])) ||
            (section.isMember("modifiers") && (mod->session.network_version.empty() || !SessionStats::Valid(section["modifiers"]))) ||
            !Runtime(*mod, section, true)) {
            error = "Invalid session data for mod " + id + ".";
            return false;
        }
    }
    if (scope == Scope::Network && !partial) {
        for (const auto* mod : ModLoading::Instance().GetMods())
            if (mod->IsActive() && !Version(*mod, scope).empty() && !mods.isMember(mod->id.str())) {
                error = "The host is missing mod " + mod->id.str() + ".";
                return false;
            }
    }
    return true;
}
void Apply(const Json::Value& mods) {
    for (const auto& id : mods.getMemberNames()) {
        const auto& section = mods[id];
        if (const auto* mod = ActiveMod(id)) {
            auto& state = publications[id];
            state.data = Part(section["data"]);
            state.wallets = Part(section.get("wallets", Json::Value(Json::objectValue)));
            state.modifiers = Part(section.get("modifiers", Json::Value(Json::objectValue)));
            Runtime(*mod, section, false);
        }
    }
}
void Publish(const ModInstance& mod) {
    if (!Online::Instance()->IsHosting() || mod.session.network_version.empty()) return;
    Json::Value message;
    message["action"] = "mod_state";
    message["session_mods"][mod.id.str()] = Section(mod, Scope::Network);
    Online::Instance()->Send<OnlineMessages::LobbyControl>(Json::FastWriter().write(message));
}
bool Store(const ModInstance& mod, Part Publication::*field, Json::Value next) {
    const auto& id = mod.id.str();
    const auto& current = Current(id);
    Part replacement(std::move(next));
    const size_t bytes = current.Size() - (current.*field).bytes + replacement.bytes;
    if (bytes > kMaxScriptBytes || bytes + Retained(id) > kMaxTotalScriptBytes) return false;
    publications[id].*field = std::move(replacement);
    Publish(mod);
    return true;
}
}

Json::Value Snapshot(Scope scope) {
    Json::Value mods(Json::objectValue);
    for (const auto* mod : ModLoading::Instance().GetMods())
        if (mod->IsActive() && !Version(*mod, scope).empty() &&
            (scope != Scope::Save || mod->session.feature != "survival" || Online::Instance()->IsSurvivalMode()) &&
            (scope != Scope::Save || mod->session.feature != "ctf" || Online::Instance()->IsCTF()))
            mods[mod->id.str()] = Section(*mod, scope);
    return mods;
}
bool Validate(const Json::Value& mods, Scope scope, std::string& error) {
    return Check(mods, scope, false, error);
}
void Restore(const Json::Value& mods, Scope scope) {
    if (scope == Scope::Save) {
        // Extra installed mods start fresh when opening a card made without them.
        Clear();
        for (const auto* mod : ModLoading::Instance().GetMods()) {
            if (!mod->IsActive() || mods.isMember(mod->id.str())) continue;
            if (mod->session.feature == "progression") FriendlyProgression::NewSession();
            if (mod->session.feature == "scaling") Online::Instance()->ResetModeChallenge();
        }
    }
    Apply(mods);
}
// Character deployment resets native XP attempts and freezes enemy stats.
// Scripts already received their saved JSON before level initialization. Keep
// any changes their lobby or level hooks have made since.
void RestoreGameplay(const Json::Value& save) {
    const auto& mods = save["session_mods"];
    if (!mods.isMember("og-online-progression"))
        FriendlyProgression::SetSavedProfileRun("save-" + save["image_id"].asString());
    for (const auto& id : mods.getMemberNames())
        if (const auto* mod = ActiveMod(id)) Runtime(*mod, mods[id], false);
}
bool ReceiveUpdate(const Json::Value& mods) {
    std::string error;
    if (!mods.isObject() || mods.size() != 1 || !Check(mods, Scope::Network, true, error)) return false;
    Apply(mods);
    return true;
}
void PublishFeature(const std::string& feature) {
    for (const auto* mod : ModLoading::Instance().GetMods())
        if (mod->IsActive() && mod->session.feature == feature) Publish(*mod);
}
void Clear() { publications.clear(); }

// Keep local slots for a mod that needs the authority and actor mapping of
// a host in solo play. This never makes the lobby visible to the network.
bool NeedsLocalRoster(const std::string& mode) {
    const std::string key = "local_roster." + mode;
    for (const auto* mod : ModLoading::Instance().GetMods()) {
        if (mod->IsActive() && (mod->session.Rule("local_roster") == 1 ||
                                mod->session.Rule(key) == 1)) return true;
    }
    return false;
}

std::string GetData(const std::string& id) {
    auto* mod = ActiveMod(id);
    if (!mod || (mod->session.network_version.empty() && mod->session.save_version.empty())) return "";
    std::string json = Json::FastWriter().write(Current(id).data.value);
    json.pop_back();  // FastWriter terminates its document with a newline.
    return json;
}
bool SetData(const std::string& id, const std::string& json) {
    if (!CanWrite()) return false;
    const auto* mod = ActiveMod(id);
    if (!mod || (mod->session.network_version.empty() && mod->session.save_version.empty()) || json.size() > kMaxScriptBytes) return false;
    Json::Value data;
    if (!Json::Reader().parse(json, data, false) || !data.isObject()) return false;
    if (Current(id).data.value == data) return true;
    return Store(*mod, &Publication::data, std::move(data));
}

bool SetStatModifier(const std::string& id, uint32_t player, const std::string& stat, int ranks) {
    if (!CanWrite() || player == UINT32_MAX || !SessionStats::Find(stat) ||
        ranks < -SessionStats::Limit || ranks > SessionStats::Limit) return false;
    const auto* mod = ActiveMod(id);
    if (!mod || mod->session.network_version.empty()) return false;
    const auto& current = Current(id).modifiers.value;
    const auto slot = std::to_string(player);
    if (current[slot].get(stat, 0).asInt() == ranks) return true;
    auto next = current;
    if (ranks == 0) {
        next[slot].removeMember(stat);
        if (next[slot].empty()) next.removeMember(slot);
    } else
        next[slot][stat] = ranks;
    return Store(*mod, &Publication::modifiers, std::move(next));
}

int StatModifier(const std::string& id, uint32_t player, const std::string& stat) {
    return Current(id).modifiers.value[std::to_string(player)].get(stat, 0).asInt();
}

bool ApplyStatModifiers(uint32_t player, SessionStats::Ranks& ranks) {
    const auto slot = std::to_string(player);
    SessionStats::Ranks sum;
    bool active = false;
    for (const auto& mod : publications) {
        if (mod.second.modifiers.value.empty()) continue;
        const auto& row = mod.second.modifiers.value[slot];
        if (!row.isObject()) continue;
        active = true;
        for (const auto& field : SessionStats::fields)
            sum.*field.rank += row.get(field.key, 0).asInt();
    }
    if (active) SessionStats::Apply(ranks, sum);
    return active;
}

int StatRank(uint32_t player, const std::string& stat) {
    const auto field = SessionStats::Find(stat);
    if (player == UINT32_MAX || !field) return -1;
    auto ranks = FriendlyProgression::Enabled() ? FriendlyProgression::GetBuild(player) : FriendlyProgression::Build{};
    ApplyStatModifiers(player, ranks);
    return ranks.*field;
}

namespace {
const ModInstance* LookupWallet(const std::string& id, const std::string& currency, const std::string& account, Currency::Wallet& w) {
    if (!Currency::ValidKey(currency) || !Currency::ValidKey(account)) return nullptr;
    const auto* mod = ActiveMod(id);
    if (!mod || (mod->session.network_version.empty() && mod->session.save_version.empty())) return nullptr;
    const auto& row = Current(id).wallets.value[currency][account];
    return row.isNull() || Currency::ReadWallet(row, w) ? mod : nullptr;
}

template <typename Change>
bool Transact(const std::string& id, const std::string& currency, const std::string& account, Change change) {
    if (!CanWrite()) return false;
    Currency::Wallet w;
    auto* mod = LookupWallet(id, currency, account, w);
    if (!mod) return false;
    const auto old = w;
    if (!change(w)) return false;
    if (old.held == w.held && old.pooled == w.pooled && old.commit_serial == w.commit_serial) return true;
    auto next = Current(id).wallets.value;
    next[currency][account] = Currency::WriteWallet(w);
    return Store(*mod, &Publication::wallets, std::move(next));
}
}  // namespace

double WalletBalance(const std::string& id, const std::string& currency, const std::string& account, bool pending) {
    Currency::Wallet w;
    if (!LookupWallet(id, currency, account, w)) return -1;
    return pending ? w.pooled : w.held;
}
bool WalletCredit(const std::string& id, const std::string& currency, const std::string& account, double amount, bool pending) {
    return Transact(id, currency, account, [&](Currency::Wallet& w) { return w.Credit(amount, !pending); });
}
bool WalletSpend(const std::string& id, const std::string& currency, const std::string& account, double amount) {
    return Transact(id, currency, account, [&](Currency::Wallet& w) { return w.Spend(amount); });
}
bool WalletLose(const std::string& id, const std::string& currency, const std::string& account, double amount, bool use_held) {
    return Currency::Wallet::Valid(amount) && Transact(id, currency, account, [&](Currency::Wallet& w) {
               w.Lose(amount, use_held);
               return true;
           });
}
bool WalletCommit(const std::string& id, const std::string& currency, const std::string& account) {
    return Transact(id, currency, account, [](Currency::Wallet& w) { w.Commit(); return true; });
}
bool WalletDiscard(const std::string& id, const std::string& currency, const std::string& account) {
    return Transact(id, currency, account, [](Currency::Wallet& w) { w.Discard(); return true; });
}

// Version 1 predated mod descriptors. Its two built-in providers used these
// fixed keys and schema 1; using the installed schema here would hide incompatibility.
static void MigrateLegacySave(Json::Value& save) {
    auto& mods = save["session_mods"] = Json::Value(Json::objectValue);
    auto& rules = save["rules"];
    Json::Value challenge = rules.removeMember("challenge");
    rules["mode_settings"] = challenge.removeMember("modes");
    auto import = [&](const char* id, const Json::Value& runtime) {
        auto& section = mods[id];
        section["version"] = "1";
        section["data"] = Json::Value(Json::objectValue);
        section["runtime"] = runtime;
    };
    Json::Value ledger = save.removeMember("progression");
    bool scaling_used = !Online::Instance()->ReceiveModeChallenge(Json::FastWriter().write(challenge), true);
    if (!scaling_used && challenge.isMember("pressure")) {
        const auto& enemy = challenge["enemy_difficulty"];
        scaling_used = challenge["pressure"].asDouble() != 0 || challenge["seconds"].asDouble() != 0 ||
                       (challenge["loop"].isUInt() && challenge["loop"].asUInt() != 0) ||
                       !challenge["completions"].empty() || !challenge["encounters"].empty() ||
                       !challenge["wipes"].empty() || !challenge["foes"].empty() ||
                       (enemy.isObject() && (enemy["stats"].asBool() || enemy["ai"].asBool() ||
                                             enemy["armor"].asBool() || enemy["weapons"].asBool()));
    }
    bool progression_used = !FriendlyProgression::Restore(ledger, true) || !ledger["players"].empty() ||
                            !ledger["teams"].empty() || ledger["open"] != false || ledger["loop"] != false ||
                            ledger["final"] != false || ledger["shop"].asUInt() != 0;
    const bool have_scaling = ActiveMod("og-online-scaling") != nullptr;
    const bool have_progression = ActiveMod("og-online-progression") != nullptr;
    // Older cards always wrote both modules, including their pristine defaults
    // in offline games. Only require a missing module when the card used it.
    auto& settings = rules["mode_settings"];
    if (settings.isObject()) for (const auto& mode : settings.getMemberNames()) {
        auto& prefs = settings[mode];
        if (!prefs.isObject()) continue;
        for (const auto& key : prefs.getMemberNames()) {
            const bool scaling = key.compare(0, 10, "challenge_") == 0;
            const bool progression = key.compare(0, 11, "progression") == 0;
            const int inherited = scaling && key != "challenge_performance" ? 2 : 0;
            if (prefs[key] != inherited) {
                scaling_used |= scaling;
                progression_used |= progression;
            } else if ((scaling && !have_scaling) || (progression && !have_progression)) prefs.removeMember(key);
        }
    }
    auto& match = rules["match"];
    if (match.isObject()) for (const auto& key : match.getMemberNames()) {
        if (!SettingsChanges::ScalingMatchSetting(key)) continue;
        const auto& v = match[key];
        const bool inherited = key == "difficulty_scaling" ? (v == "0" || v == "false") :
                               key == "campaign_ai_scaling_rate" ? v == "2" : (v == "1" || v == "true");
        if (!inherited) scaling_used = true;
        else if (!have_scaling) match.removeMember(key);
    }
    if (have_scaling || scaling_used) import("og-online-scaling", challenge);
    if (have_progression || progression_used) import("og-online-progression", ledger);
    save["version"] = 2;
}

void MigrateSave(Json::Value& save) {
    if (save["version"] == 1) MigrateLegacySave(save);
    auto& mode_options = save["rules"]["mode_settings"];
    // Old lobby snapshots also include choices from modes that were not
    // started. Retire the switch in all snapshots, but only rename the
    // match itself if these were its active rules.
    if (mode_options.isObject() && mode_options.isMember("survival") && mode_options["survival"].isObject()) {
        auto& rules = mode_options["survival"];
        if (rules.removeMember("og-online-survival.continuous") == 1) {
            if (rules.get("@variant", "") == "Wolfire Survivors") rules["@variant"] = "Standard";
            if (!mode_options.isMember("wolfire_survivors"))
                mode_options["wolfire_survivors"] = mode_options.removeMember("survival");
            if (save["mode"] == "survival") {
                save["mode"] = "wolfire_survivors";
                save["mode_name"] = "Wolfire Survivors";
            }
        }
    }
    if ((save["mode"] == "team_deathmatch" || save["mode"] == "deathmatch") && (mode_options.isObject() || mode_options.isNull()) &&
        (mode_options["deathmatch"].isObject() || mode_options["deathmatch"].isNull())) {
        if (save["mode"] == "team_deathmatch") {
            if (mode_options["team_deathmatch"].isObject()) mode_options["deathmatch"] = mode_options["team_deathmatch"];
            mode_options.removeMember("team_deathmatch");
            save["rules"]["force_teams"] = true;
            save["mode"] = "deathmatch";
            mode_options["deathmatch"]["og-online-deathmatch.ffa"] = 0;
        } else if (!mode_options["deathmatch"].isMember("og-online-deathmatch.ffa")) {
            // Older cards used the bare mode ID exclusively for free-for-all.
            mode_options["deathmatch"]["og-online-deathmatch.ffa"] = 1;
        }
    }
    const char* id = "og-online-progression";
    auto& mods = save["session_mods"];
    if (!mods.isObject()) return;
    // Existing Survival cards always describe a wave battery. Its reader
    // can reconstruct an older order without a recorded unit price.
    const char* waves = "og-online-survival";
    if (mods.isMember(waves) && mods[waves].isObject() && mods[waves]["version"] == "1")
        mods[waves]["version"] = "2";
    if (!mods.isMember(id) || !mods[id].isObject()) return;
    auto& runtime = mods[id]["runtime"];
    if (runtime.isObject()) {
        const auto& old = static_cast<const Json::Value&>(runtime);
        const bool missing = !old.isMember("profile_run") && !old.isMember("profile_event") && !old.isMember("profile_completion");
        const bool empty = old["profile_run"] == "" && old["profile_event"] == "" &&
                           old["profile_completion"].isUInt() && old["profile_completion"].asUInt() == 0;
        if (missing || empty) {
            // Pre-profile cards have no run identity. Reopening the same card
            // must reproduce its receipts, including before its first milestone.
            runtime["profile_run"] = "save-" + save["image_id"].asString();
            runtime["profile_event"] = "";
            runtime["profile_completion"] = 0u;
        }
    }
    const auto& version = mods[id]["version"];
    if (!version.isString()) return;
    const std::string previous = version.asString();
    const bool old_defaults = previous.size() == 1 && previous[0] >= '1' && previous[0] <= '9';
    if (!old_defaults && previous != "10" && previous != "11") return;
    if (mode_options.isObject()) for (const auto& mode : mode_options.getMemberNames()) {
        auto& prefs = mode_options[mode];
        if (!prefs.isObject()) continue;
        if (previous == "1" && prefs.isMember("progression_combat")) {
            const auto& combat = prefs["progression_combat"];
            // Leave malformed values for the normal save validator to reject.
            if (!combat.isInt() || (combat.asInt() != 0 && combat.asInt() != 1)) continue;
            if (mode == "com-wolfire-arena") {
                prefs["progression_gain_kill"] = 1 - combat.asInt();
                prefs["progression_gain_damage"] = combat.asInt();
                prefs["progression_loss_damage"] = combat.asInt();
            }
            prefs.removeMember("progression_combat");
        }
        // Old lobbies stored only explicit choices. Preserve the wallet and
        // earning rules a running progression game used when its card was saved.
        if (old_defaults && prefs.get("progression", 0) == 1) {
            for (const char* key : {"progression_shared", "progression_gain_damage", "progression_gain_round", "progression_gain_match"})
                if (!prefs.isMember(key)) prefs[key] = 0;
        }
        // The old wallet becomes coins. Free draws opt into levels and
        // retain their old choice ownership, including any outstanding hand.
        if (prefs.isMember("progression_free_buffs")) {
            const auto enabled = prefs.removeMember("progression_free_buffs");
            if (!prefs.isMember("progression_levels")) prefs["progression_levels"] = enabled;
            if (enabled == 1 && !prefs.isMember("progression_shared_choices"))
                prefs["progression_shared_choices"] = prefs.get("progression_shared", 1);
        }
    }
    mods[id]["version"] = "12";
}

void KeepLobbyEdits(Json::Value& mods) {
    for (const auto& id : mods.getMemberNames()) {
        const auto* mod = ActiveMod(id);
        if (!mod) continue;
        // Roster edits can remove a slot or transfer its team while the host
        // is preparing to resume. Preserve the remaining shop timer and state.
        if (mod->session.feature == "progression") {
            auto& runtime = mods[id]["runtime"];
            const auto saved_timer = runtime["ms_left"];
            runtime = FriendlyProgression::Snapshot();
            runtime["ms_left"] = saved_timer;
        }
    }
}
void CloseLegacyRoundShop(Json::Value& mods) {
    for (const auto& id : mods.getMemberNames()) {
        const auto* mod = ActiveMod(id);
        if (mod && mod->session.feature == "progression") {
            auto& ledger = mods[id]["runtime"];
            ledger["open"] = false;
            ledger["ms_left"] = -1.0;
            ledger["ready"] = Json::Value(Json::arrayValue);
        }
    }
}
}
