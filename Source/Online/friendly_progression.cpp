// Friendly progression is owned by the host. Combat peers report outcomes only
// for victims they simulate, and shops transact against the host's wallet.
#include <Online/character_races.h>
#include <Online/local_profiles.h>
#include <Online/friendly_progression.h>
#include <Online/weapon_categories.h>
#include <Online/weapon_inventory.h>
#include <Online/session_mods.h>
#include <Online/armor_protection.h>
#include <Online/progression_economy.h>
#include <Online/level_progress.h>
#include <Online/wallet_json.h>
#include <Online/campaign_difficulty.h>
#include <Online/online.h>
#include <Online/online_utility.h>
#include <Asset/Asset/actorfile.h>
#include <Asset/Asset/character.h>
#include <Main/engine.h>
#include <Main/scenegraph.h>
#include <Editors/map_editor.h>
#include <Objects/movementobject.h>
#include <Objects/itemobject.h>
#include <Internal/config.h>
#include <Internal/modloading.h>
#include <algorithm>
#include <cmath>
#include <map>
#include <random>
#include <set>
#include <sstream>
#include <tuple>

namespace FriendlyProgression {

namespace {
using ID = uint32_t;
constexpr ID invalid = UINT32_MAX;
const char* const regions[] = {"Chest", "Back", "Head", "Left forearm", "Right forearm", "Left shoulder", "Right shoulder", "Left thigh", "Right thigh"};
const char* const training_names[] = {"Hardcore AI", "Expert AI", "Insane AI", "Scaling AI"};
constexpr int kScalingRank = 4;
static_assert(sizeof(training_names) / sizeof(training_names[0]) == kScalingRank, "one card per promotion");
const int timers[] = {0, 10, 15, 30, 60, 120};
using CharacterRaces::races;
constexpr double recruit_price_multiplier[CharacterRaces::Count] = {0.25, 0.5, 1.0, 4.0, 16.0};
struct RewardHand {
    std::vector<std::string> order;
    int team = 0; // A shared hand follows the winning team even if its roller leaves.
    int choices = 4;
};
struct Account {
    Wallet wallet;
    LevelProgress levels;
    Build build;
    int race = -1;           // Highest owned index, including the starting body.
    int first_race = -1;     // Starting tier when this unit first upgraded.
    int equipped_race = -1;  // Explicit selection, or -1 to wear the highest.
    int unlocked_races = 0;  // A set per character. Zero is the original/legacy format.
    std::set<std::string> weapons;
    bool handicap = false;
    // Checkpoints may arrive while this player is choosing an earlier hand.
    std::map<unsigned, RewardHand> reward_hands;
};
struct Team : StatRanks {
    Wallet wallet;
    LevelProgress levels;
    ID last_level_recipient = invalid;
    int battery_cost = 0;
    int last_boss = 0;
    ID last_chest_recipient = invalid;
    // Only the receipt travels with live updates. Saving the awards and the
    // milestone is enough to restore the run without replaying the animation.
    Json::Value chest;
    double chest_until = 0;
    ID last_recipient = invalid;
    int recruits = 0;
};
struct Run {
    bool restrict_upgrades = false;
    std::set<std::string> map_upgrades;
    // The cursor is saved with the run. Profile claims stay on the host even
    // when an older match save is loaded again.
    std::string profile_run_id, profile_event;
    unsigned profile_completion = 0;
    std::map<ID, Account> players;
    std::map<int, Team> teams;
    unsigned shop_generation = 0, reward_generation = 0, attempt = 0;
    unsigned purchase_serial = 0;
    std::string purchase_key, purchase_label;
    unsigned completed_rounds = 0;
    std::map<int, int> checkpoints;
    bool open = false, final = false, loop = false;
    bool round_completed = false, match_completed = false;
    int survival_battery = 0, arena_spend = 0;
    std::set<std::pair<int, int>> survival_clears; // (team, wave), with (0, 0) for the final clear
    double deadline_ms = 0;
    std::set<ID> ready;
    std::map<ID, Json::Value> xp_scales;
    std::map<int, std::string> sold_authored;

    void CompleteRound() {
        if (completed_rounds < UINT32_MAX) ++completed_rounds;
    }
};
Run run;
Json::Value campaign_anchor;
bool restore_sales = false;
// A remote owner may already be down or disconnected by the time its heal
// arrives. Reserve the price or hand until that specific body confirms it.
struct PendingRestore {
    ID buyer;
    int team_wallet, object;
    double cost;
    unsigned hand;
    bool phase, rotate;
};
std::map<ID, PendingRestore> pending_restores;
std::map<ID, unsigned> last_action;
unsigned next_action = 0;
bool dirty = false;
double next_send = 0, next_sample = 0;
std::map<ID, std::pair<double, Json::Value>> stats_cache;

struct Spawn {
    MovementObject* actor = nullptr;
    double equipment = 0, sample_until = 0;
    bool engaged = false, defeated = false;
};
std::map<int, Spawn> spawns;
Online* Net() { return Online::Instance(); }
bool Arena() { return Net()->LobbyMode() == "com-wolfire-arena" || Net()->LobbyCampaign() == "com-wolfire-arena"; }
bool BossChests() {
    return Net()->IsSurvivalMode() && Net()->ModeSetting("og-online-survival.boss_frequency") &&
           Net()->ModeSetting("progression_boss_chests");
}
bool Levels() { return Net()->ModeSetting("progression_levels") != 0; }
bool ContinuousSurvival() {
    return Net()->IsSurvivalMode() && Net()->ModeSetting("og-online-survival.continuous");
}
LevelPace CurrentLevelPace() {
    return ContinuousSurvival() ? LevelPace::Continuous : LevelPace::Standard;
}
bool SharedChoices() { return Levels() && Net()->ModeSetting("progression_shared_choices") != 0; }
bool SharedXP() { return SharedChoices() || Net()->ModeSetting("progression_shared_xp") != 0; }
bool Campaign() { return Net()->IsCampaignPlayMode() && !Net()->IsSurvivalMode() && !Arena() && !Net()->IsCompetitive(); }

bool ShopMode() { return Campaign() || Arena() || Net()->IsSurvivalMode(); }
bool PaidShop() { return Enabled() && ShopMode() && Net()->ModeSetting("progression_shop") != 0; }
bool Anytime() { return PaidShop() && Net()->ModeSetting("progression_shop_anytime"); }
// The wallet's owner survives temporarily disabling the coin shop.
bool Shared() { return Net()->ModeSetting("progression_shared") != 0; }

const PlayerState* Seat(ID id) {
    if (!Net()->online_session) return nullptr;
    const auto& players = Net()->online_session->player_states;
    auto it = players.find(id);
    return it == players.end() ? nullptr : &it->second;
}
MovementObject* Actor(int id) {
    SceneGraph* graph = Engine::Instance()->GetSceneGraph();
    Object* obj = graph && id >= 0 ? graph->GetObjectFromID(id) : nullptr;
    return obj && obj->GetType() == _movement_object ? static_cast<MovementObject*>(obj) : nullptr;
}
int NaturalRace(MovementObject& actor) {
    if (!actor.as_context || !actor.ASHasVar("species")) return -1;
    const int species = actor.ASGetIntVar("species");
    constexpr int order[] = {1, 4, 3, 0, 2};  // rabbit, wolf, dog, rat, cat in aschar
    return species >= 0 && species < 5 ? order[species] : -1;
}
int StartingRace(bool bot) {
    if (bot && (Enabled() || Net()->IsSurvivalMode())) return 1;
    if (Net()->IsSurvivalMode()) return std::min(4, std::max(0, Net()->ModeSetting("survival_starting_race")));
    return -1;
}
int HighestRace(const PlayerState& seat) {
    const auto found = run.players.find(seat.player_id);
    if (found != run.players.end() && found->second.race >= 0) return found->second.race;
    const int start = StartingRace(seat.is_bot);
    if (start >= 0) return start;
    auto* actor = Actor(seat.object_id);
    return actor ? NaturalRace(*actor) : -1;
}
int OwnedRaces(const PlayerState& seat) {
    const int highest = HighestRace(seat);
    if (highest < 0) return 0;
    const auto it = run.players.find(seat.player_id);
    if (it == run.players.end()) return 1 << highest;
    const auto& account = it->second;
    if (account.unlocked_races) return account.unlocked_races;
    // Saves from the old ladder own the whole interval. A fresh character
    // owns only the body it started in, even if it's a dog or a wolf.
    const int first = account.first_race < 0 ? highest : account.first_race;
    return (2 << highest) - (1 << first);
}
bool CanUnlockRace(int owned, int race) {
    if (!owned || (owned & (1 << race))) return false;
    constexpr int others = (1 << CharacterRaces::Wolf) - 1;
    return race != CharacterRaces::Wolf || (owned & others) == others;
}
bool CanCarryShopWeapons(const PlayerState& seat) {
    const auto account = run.players.find(seat.player_id);
    const int selected = account != run.players.end() ? account->second.equipped_race : -1;
    // Both stock controllers drop weapons as wolves. Use the selected race
    // immediately, including the interval before the new rig is installed.
    return (selected >= 0 ? selected : HighestRace(seat)) != CharacterRaces::Wolf;
}
// The original actor resource survives rig swaps, including on an older
// save that recorded only the highest purchased tier.
int AuthoredRace(MovementObject& avatar, std::string* path = nullptr) {
    if (avatar.obj_file.empty()) return -1;
    auto* assets = Engine::Instance()->GetAssetManager();
    auto actor = assets->LoadSync<ActorFile>(avatar.obj_file);
    if (!actor.valid() || actor->character.empty()) return -1;
    auto character = assets->LoadSync<Character>(actor->character);
    if (!character.valid()) return -1;
    if (path) *path = actor->character;
    const auto& species = character->GetTag("species");
    for (int tier = 0; tier < 5; ++tier) if (species == races[tier].species) return tier;
    return -1;
}
int LegacyFirstRace(bool bot, int highest, MovementObject& avatar) {
    int start = StartingRace(bot);
    if (start < 0) start = AuthoredRace(avatar);
    // A recorded purchase necessarily started below its final tier.
    return std::min(start < 0 ? 1 : start, std::max(0, highest - 1));
}
int ShopTeam(const PlayerState& seat) {
    if (Net()->IsFreeForAll()) {
        const auto* slot = Net()->GetLobbySlot(seat.player_id);
        if (slot) return int(slot->order);
    }
    if (Net()->IsCompetitive()) {
        const int assigned = Net()->AssignedModeTeam(seat.object_id);
        return assigned > 0 ? assigned : seat.team;
    }
    if (!Arena() && !Net()->IsSurvivalMode() && !Net()->LobbyForceTeams()) return 1;
    return seat.team;
}
// Watchers have a connected seat and a provisional team, but participate
// in the economy only after the host admits them to play.
bool Participating(const PlayerState* seat) {
    return seat && (seat->is_bot || seat->connected) && !Net()->IsWatcher(seat->player_id);
}
std::vector<ID> Members(int team, bool include_bots = false) {
    std::vector<ID> result;
    for (const auto& row : Net()->online_session->player_states) {
        const auto& p = row.second;
        if (Participating(&p) && (include_bots || !p.is_bot) && ShopTeam(p) == team) result.push_back(row.first);
    }
    std::sort(result.begin(), result.end());
    return result;
}
bool Alive(const PlayerState& p) {
    auto* actor = Actor(p.object_id);
    return actor && actor->enabled_ && actor->as_context && actor->ASHasVar("knocked_out") && actor->ASGetIntVar("knocked_out") == 0;
}
Wallet& Balance(const PlayerState& p) {
    return Shared() ? run.teams[ShopTeam(p)].wallet : run.players[p.player_id].wallet;
}
double Spendable(const PlayerState& buyer) {
    const int team = Shared() ? ShopTeam(buyer) : 0;
    double xp = Balance(buyer).held;
    for (const auto& entry : pending_restores) {
        const auto& restore = entry.second;
        if (restore.team_wallet == team && (team || restore.buyer == buyer.player_id)) xp -= restore.cost;
    }
    return xp;
}
void Publish() {
    if (!Net()->IsHosting()) return;
    SessionMods::PublishFeature("progression");
    dirty = false;
    next_send = OnlineClockMs() + 150;
}
double SpawnEquipment(MovementObject* actor) {
    if (!actor->rigged_object()) return 0;
    double value = Net()->WornArmorRating(actor->GetID());
    std::set<int> held;
    for (const auto& attachment : actor->rigged_object()->attached_items.items) {
        const auto* item = attachment.item.GetAttached();
        if (!item || !held.insert(item->GetID()).second) continue;
        const auto& asset = item->item_ref();
        if (asset->GetItemType() == _weapon) value += asset->GetLabel() == "knife" ? .18 : .38;
    }
    return value;
}
Spawn& Observe(MovementObject* actor) {
    auto& spawn = spawns[actor->GetID()];
    if (spawn.actor != actor) {
        spawn = Spawn{};
        spawn.actor = actor;
        spawn.sample_until = OnlineClockMs() + 1800;
        spawn.equipment = SpawnEquipment(actor);
    } else if (!spawn.engaged && OnlineClockMs() <= spawn.sample_until) {
        // Allow authored attachment messages and the director's spawn queue to
        // settle. Disarming the opponent during a fight never lowers its award.
        spawn.equipment = std::max(spawn.equipment, SpawnEquipment(actor));
    }
    return spawn;
}
double Rule(const std::string& key) {
    const auto* provider = ModLoading::Instance().GetSessionFeature("progression");
    return provider ? provider->Rule(key) : 0;
}
int UpgradePrice(int rank) {
    return StatPrice(rank, Rule("stat_base"), Rule("stat_linear"), Rule("stat_quadratic"));
}
double BaseBounty(int species, bool large_dog) {
    const char* const keys[] = {"bounty_rabbit", "bounty_wolf", "bounty_dog", "bounty_rat", "bounty_cat"};
    return Rule(large_dog ? "bounty_large_dog" : keys[std::max(0, std::min(4, species))]);
}
int DirectorSpend(MovementObject* actor) {
    if (!actor) return 0;
    auto* params = actor->GetScriptParams();
    const char* key = params->HasParam("Director Spend") ? "Director Spend" : "Director Upgrade Spend";
    return params->HasParam(key) ? std::max(0, params->ASGetInt(key)) : 0;
}
double Bounty(MovementObject* victim, double gear) {
    auto* params = victim->GetScriptParams();
    if (params->HasParam("Director Spend")) {
        int spent = params->ASGetInt("Director Spend");
        if (spent > 0)
            return EncounterBounty(Rule("bounty_rabbit"), spent, params->HasParam("Survival Boss"));
    }
    const int species = victim->ASHasVar("species") ? victim->ASGetIntVar("species") : 0;
    const bool large = species == 2 && victim->character_path.find("dog_big") != std::string::npos;
    const auto sample = Net()->EnemyDifficultyFor(victim->GetID());
    auto factor = [&](const char* name) { return victim->ASHasVar(name) ? victim->ASGetFloatVar(name) : 1.f; };
    return EncounterBounty(Rule("bounty_rabbit"), DirectorSpend(victim), false) +
           Reward(BaseBounty(species, large), sample.base >= 0 ? sample.base : config["game_difficulty"].toNumber<double>(), gear,
                  factor("campaign_vitality_mult"), factor("campaign_damage_mult"), sample.pressure);
}
void SampleXPScales(SceneGraph* graph) {
    if (!PaidShop()) return;
    const int kills = Net()->ModeSetting("progression_gain_kill_coins");
    const int damage = Net()->ModeSetting("progression_gain_damage_coins");
    const bool survival = Net()->IsSurvivalMode();
    const auto sample = Net()->EnemyDifficulty();
    for (const auto& row : Net()->online_session->player_states) {
        const auto& player = row.second;
        if (player.is_bot || !player.connected) continue;
        MovementObject* hero = Actor(player.object_id);
        if (!hero || !hero->as_context) continue;
        double world = 0, encounter = 0;
        auto enemy = [&](MovementObject* actor) {
            if (!actor || actor == hero || !actor->as_context || !actor->ASHasVar("species") || !actor->ASHasVar("knocked_out")) return false;
            if (survival) {
                auto* params = actor->GetScriptParams();
                return actor->enabled_ && params->HasParam("Survival Team") && params->ASGetInt("Survival Team") == player.team;
            }
            return !hero->ASOnSameTeam(actor);
        };
        for (Object* object : graph->movement_objects_) {
            auto* actor = static_cast<MovementObject*>(object);
            if (!enemy(actor) || actor->ASGetIntVar("knocked_out") != 0) continue;
            auto& spawn = Observe(actor);
            if (!spawn.defeated) {
                double remaining = 1.0;
                for (const char* key : {"temp_health", "blood_health"})
                    if (actor->ASHasVar(key)) remaining = std::min(remaining, double(actor->ASGetFloatVar(key)));
                world += Bounty(actor, spawn.equipment) * (kills + damage * std::max(0.0, remaining));
            }
        }
        const auto scope = Net()->ProgressionEncounterScope(hero->GetID());
        std::set<int> counted;
        for (const auto& id : scope["actors"]) {
            MovementObject* actor = Actor(id.asInt());
            if (enemy(actor) && counted.insert(actor->GetID()).second)
                encounter += Bounty(actor, Observe(actor).equipment);
        }
        for (const auto& pending : scope["pending"]) {
            MovementObject* source = Actor(pending["source"].asInt());
            if (!enemy(source)) continue;
            const int species = source->ASGetIntVar("species");
            const bool large = species == 2 && source->character_path.find("dog_big") != std::string::npos;
            encounter += Reward(BaseBounty(species, large), sample.base >= 0 ? sample.base :
                config["game_difficulty"].toNumber<double>(), pending["equipment"].asDouble(),
                pending["vitality"].asDouble(), pending["damage"].asDouble(), sample.pressure);
        }
        Json::Value scale;
        scale["world_remaining"] = kEarnedXP * world;
        scale["encounter_expected"] = kEarnedXP * encounter * (kills + damage);
        scale["encounter_label"] = scope.get("label", "Current encounter").asString();
        if (run.xp_scales[player.player_id] != scale) {
            run.xp_scales[player.player_id] = scale;
            dirty = true;
        }
    }
}
// Catalog and training prices always use the purchased ranks in GetBuild.
Build EffectiveBuild(ID id) {
    auto build = GetBuild(id);
    SessionMods::ApplyStatModifiers(id, build);
    return build;
}
int ChoiceLuck(const PlayerState& seat) {
    int luck = kStartingLuck;
    if (SharedChoices()) {
        for (ID id : Members(ShopTeam(seat), true)) luck += EffectiveBuild(id).luck;
    } else {
        luck += EffectiveBuild(seat.player_id).luck;
    }
    return std::min(kMaxRank, luck);
}
int Participants(int team) {
    return SharedXP() && !SharedChoices() ? std::max(1, int(Members(team, true).size())) : 1;
}
// Credit a team just once for each event. Individual choices with a shared
// bar fan out only when the team pays the full party-sized threshold.
void CreditLevel(const PlayerState& seat, double amount, bool kill = false) {
    if (!Levels()) return;
    if (!SharedXP()) {
        run.players[seat.player_id].levels.Add(amount, 1, CurrentLevelPace(), kill);
    } else {
        const int team = ShopTeam(seat);
        auto& pool = run.teams[team].levels;
        const int earned = pool.Add(amount, Participants(team), CurrentLevelPace(), kill);
        if (earned && !SharedChoices()) {
            pool.pending = 0;
            for (ID id : Members(team, true)) {
                auto& personal = run.players[id].levels;
                personal.level = pool.level;
                personal.pending = std::min(personal.level, personal.pending + earned);
            }
        }
    }
    dirty = true;
}
Json::Value PlayerStats(const PlayerState& player) {
    auto& cache = stats_cache[player.player_id];
    const double now = OnlineClockMs();
    if (now < cache.first && !cache.second.isNull()) return cache.second;
    cache.first = now + 200;
    Json::Value stats;
    const auto build = EffectiveBuild(player.player_id);
    const double growth = 1.0 + kLevelGain * EarnedLevels(player.player_id);
    stats["player"] = player.player_id;
    stats["name"] = player.playername;
    stats["damage_rank"] = build.damage; stats["speed_rank"] = build.speed;
    stats["bone_health_rank"] = build.bone_health; stats["flesh_health_rank"] = build.flesh_health;
    stats["fall_resistance_rank"] = build.fall_resistance;
    stats["fall_resistance"] = 1.0 - FallDamageMultiplier(build.fall_resistance) / growth;
    stats["stealth_passive_rank"] = build.stealth_passive; stats["stealth_active_rank"] = build.stealth_active;
    if (Levels() || BossChests()) {
        stats["luck_rank"] = ChoiceLuck(player);
        if (Levels()) stats["level_choices"] = FreeRewardChoices(ChoiceLuck(player));
    }
    stats["passive_range"] = (1.0 - kPassiveStealthGain.Total(build.stealth_passive)) / growth;
    stats["active_range"] = StealthRangeMultiplier(build.stealth_active) / growth;
    MovementObject* actor = Actor(player.object_id);
    auto value = [&](const char* key, double fallback) {
        return actor && actor->ASHasVar(key) ? double(actor->ASGetFloatVar(key)) : fallback;
    };
    stats["durability"] = 1.0 / std::max(.00001, value("p_damage_multiplier", 1));
    stats["damage"] = value("p_attack_damage_mult", 1);
    stats["bone_health"] = stats["durability"].asDouble() * DurabilityMultiplier(build.bone_health);
    stats["flesh_health"] = stats["durability"].asDouble() * DurabilityMultiplier(build.flesh_health);
    stats["throw_distance_rank"] = build.throw_distance; stats["throw_speed_rank"] = build.throw_speed;
    stats["throw_distance"] = value("scaling_throw_distance", 1) * growth * ThrowDistanceMultiplier(build.throw_distance);
    stats["throw_speed"] = value("scaling_throw_speed", 1) * growth * ThrowSpeedMultiplier(build.throw_speed);
    stats["movement"] = value("p_speed_mult", 1) * growth * SpeedMultiplier(build.speed);
    auto armor = Net()->WornArmorCoverage(player.object_id);
    if (run.open) for (unsigned region = 0; region < armor.size(); ++region)
        if (build.armor[region]) armor[region] = build.armor[region];
    stats["armor_rating"] = run.open && std::any_of(armor.begin(), armor.end(), [](int tier) { return tier > 0; }) ?
        ArmorProtection::Rating(armor) : Net()->WornArmorRating(player.object_id);
    stats["armor_reduction"] = 1.0 - 1.0 / (1.0 + stats["armor_rating"].asDouble());
    const bool regional_rules = actor && actor->HasFunction("float ArmorImpactFactor()");
    const bool metal = actor && actor->ASHasVar("g_wearing_metal_armor") && actor->ASGetBoolVar("g_wearing_metal_armor");
    const int mode = regional_rules ? config["armor_localized"].toNumber<int>() : 0;
    stats["armor_mode"] = mode;
    int authored = regional_rules ? Net()->AuthoredArmorRegions(player.object_id) : 0;
    int generated = 0;
    if (regional_rules) {
        for (const char* key : {"campaign_armor_regions","progression_armor_regions"})
            if (actor->ASHasVar(key)) generated |= actor->ASGetIntVar(key);
        if (run.open) for (unsigned i = 0; i < build.armor.size(); ++i)
            if (build.armor[i]) generated |= 1 << i;
    }
    stats["armor_whole_body"] = mode == 0 ? metal || generated != 0 : mode == 1 && metal && !authored;
    stats["armor_regions"] = mode == 1 ? authored | generated : 0;
    stats["armor"] = Json::Value(Json::arrayValue);
    for (int tier : armor) stats["armor"].append(tier);
    cache.second = stats;
    return stats;
}
bool BankCombatCoinsImmediately() {
    // Live shops have no guaranteed checkpoint for cashing in earnings.
    if (Anytime()) return true;
    return (Arena() || Net()->IsSurvivalMode() || Net()->IsCompetitive()) &&
           !Net()->ModeSetting("progression_loss_damage") && !Net()->ModeSetting("progression_loss_death");
}
void CommitPooledCoins() {
    for (auto& entry : run.players) entry.second.wallet.Commit();
    for (auto& entry : run.teams) entry.second.wallet.Commit();
    dirty = true;
}
// Scaling bots keep a training wallet even when their team shares coins.
Wallet* PersonalCoinWallet(const PlayerState& seat) {
    if (seat.is_bot ? run.players[seat.player_id].build.ai != kScalingRank : Shared()) return nullptr;
    return &run.players[seat.player_id].wallet;
}
template <typename Action>
void ForEachSeatWallet(const PlayerState& seat, Action apply) {
    if (Shared()) apply(run.teams[ShopTeam(seat)].wallet);
    if (Wallet* wallet = PersonalCoinWallet(seat)) apply(*wallet);
}
// One earning event, independent destinations. Mods declare opt-in routes
// in their own lobby namespace. They own and persist those personal wallets
// through SessionMods, never through Progression's private account format.
struct Income {
    bool xp, coins, kill;
    std::vector<std::pair<std::string, std::string>> extra;

    explicit Income(const std::string& source) {
        const auto base = "progression_gain_" + source;
        xp = Levels() && Net()->ModeSetting(base);
        coins = PaidShop() && Net()->ModeSetting(base + "_coins");
        kill = source == "kill";
        const auto marker = ".income." + source + ".";
        for (const auto* mod : ModLoading::Instance().GetMods()) {
            if (!mod->IsActive()) continue;
            for (const auto& option : mod->session.lobby_settings) {
                const auto pos = option.key.find(marker);
                if (pos == std::string::npos || option.path != "Currency rewards" ||
                    option.key.substr(0, pos) != mod->id.str() || !Net()->ModeSettingAvailable(option.modes) ||
                    !Net()->ModeSetting(option.key)) continue;
                const auto currency = option.key.substr(pos + marker.size());
                if (Currency::ValidKey(currency)) extra.emplace_back(mod->id.str(), currency);
            }
        }
    }
    bool active() const { return coins || xp || !extra.empty(); }
    void credit(ID id, double amount) const {
        for (const auto& wallet : extra)
            SessionMods::WalletCredit(wallet.first, wallet.second, std::to_string(id), amount, false);
    }
};

void RewardRecipients(const std::vector<const PlayerState*>& recipients, double reward, bool bank, const char* source) {
    const Income grant(source);
    if (!grant.active()) return;
    reward *= kEarnedXP;
    std::set<int> paid_teams;
    for (const auto* seat : recipients) {
        if (!Participating(seat)) continue;
        const int team = ShopTeam(*seat);
        const bool first = paid_teams.insert(team).second;
        if (grant.xp && (first || !SharedXP())) CreditLevel(*seat, reward, grant.kill);
        grant.credit(seat->player_id, reward);
        if (!grant.coins) continue;
        if (Shared() && first) run.teams[team].wallet.Earn(reward, bank);
        if (Wallet* wallet = PersonalCoinWallet(*seat)) wallet->Earn(reward, bank);
    }
    dirty = true;
}

// Divide the quoted price once. Summing shares in a pooled wallet gives
// the same total as distributing them independently, even for odd prices.
void PaySale(const Income& grant, const std::vector<ID>& ids, double value) {
    for (size_t i = 0; i < ids.size() && value > 0; ++i) {
        const double part = std::min(value, std::ceil(value / (ids.size() - i)));
        const auto* recipient = Seat(ids[i]);
        if (!Participating(recipient)) continue;
        if (grant.coins) Balance(*recipient).Earn(part, true);
        if (grant.xp) CreditLevel(*recipient, part);
        grant.credit(ids[i], part);
        value -= part;
    }
    dirty = true;
}
void RewardKill(const PlayerState& killer, MovementObject* fighter, double reward) {
    std::vector<const PlayerState*> recipients;
    for (ID id : Members(ShopTeam(killer), true)) {
        const auto* p = Seat(id);
        if (Alive(*p) && Actor(p->object_id)->ASOnSameTeam(fighter)) recipients.push_back(p);
    }
    RewardRecipients(recipients, reward, BankCombatCoinsImmediately(), "kill");
}

void ApplyHit(MovementObject* victim, MovementObject* attacker, float damage, bool defeat) {
    if (!victim || !victim->as_context) return;
    auto& spawn = Observe(victim);
    if (spawn.defeated) return;
    spawn.engaged = true;
    spawn.defeated = defeat;
    const bool hostile = attacker && attacker->as_context && attacker != victim && !victim->ASOnSameTeam(attacker);
    PlayerState seat;
    if (hostile && Net()->TryGetPlayerState(seat, attacker->GetID())) {
        if (defeat) {
            RewardKill(seat, attacker, Bounty(victim, spawn.equipment));
        } else {
            RewardRecipients({&seat}, Bounty(victim, spawn.equipment) * damage, BankCombatCoinsImmediately(), "damage");
        }
    }
    if (Net()->TryGetPlayerState(seat, victim->GetID())) {
        const bool handicap = defeat && !seat.is_bot && HasHandicap(seat.player_id);
        if (handicap || Net()->ModeSetting(defeat ? "progression_loss_death" : "progression_loss_damage")) {
            // Use the opponent's threat for combat and the victim's own bounty
            // for unattributed damage, including a fall with no last attacker.
            const double bounty = hostile ? Bounty(attacker, Observe(attacker).equipment) : Bounty(victim, spawn.equipment);
            const double amount = bounty * (defeat ? Rule("death_loss_factor") : Rule("damage_loss_factor") * damage);
            CreditLevel(seat, handicap ? kEarnedXP * amount : -amount);
            if (PaidShop()) ForEachSeatWallet(seat, [&](Wallet& wallet) {
                if (handicap)
                    wallet.Earn(kEarnedXP * amount, true);
                else
                    wallet.Lose(amount, defeat);
            });
        }
    }
    dirty = true;
}
struct Offer {
    std::string id, label, description;
    double cost = 0;
    int rarity = 0;
    ID recipient = invalid;
    int armor_material = 0;
    int full_cost = 0;
    int heal_quote = 0;
    int next_race = -1;
    std::vector<ID> stat_recipients;
    int tier_owned = 0, tier_total = 0;
};
// Count the same fighters that determine the next tier. A zero next tier
// means this fighter has completed the track and already owns every tier.
struct TeamTier {
    int next = 0, missing = 0, total = 0;
    ID recipient = invalid;
    void Add(ID id, int next_tier) {
        ++total;
        if (!next_tier) return;
        if (!next || next_tier < next) {
            next = next_tier;
            recipient = id;
            missing = 0;
        }
        if (next_tier == next) ++missing;
    }
};
std::string TierKey(const std::string& id, int tier) {
    return id + ":" + std::to_string(tier);
}
// Existing profiles bought the top tier as ai:4. Preserve it, including
// its prerequisites, and use a distinct key for the new intermediate tier.
std::string TrainingKey(int tier) {
    return tier == 4 ? "ai:insane" : TierKey("ai", std::min(4, tier));
}
// The tier belongs to the purchase even when the same shop card advances
// to another material, race or level of training.
std::string RewardKey(const Offer& offer) {
    // Preserve profile unlocks and pending free choices from the old ladder.
    if (offer.next_race >= 0) return TierKey("race_upgrade", offer.next_race);
    if (offer.id == "ai") return TrainingKey(offer.rarity);
    if (offer.armor_material) return TierKey(offer.id, offer.rarity);
    return offer.id;
}
int WeaponPrice(const WeaponCategories::Category& weapon) {
    return static_cast<int>(std::ceil(Rule(std::string("weapon_") + weapon.price_family)));
}
bool ShopIssued(ItemObject& item) {
    const auto* params = item.GetScriptParams();
    return params->HasParam("Progression Issued Weapon") || params->HasParam("Progression Issued To Slot");
}
void RemoveSoldWeapon(ItemObject& item, const WeaponCategories::Skin& skin) {
    const int id = item.GetID();
    if (!item.exclude_from_save) {
        // Authored weapons return with the same ID on a cold load.
        run.sold_authored[Net()->GetOriginalID(id)] = WeaponCategories::OldItemPath(skin.id) == item.obj_file
            ? skin.id : item.obj_file;
    }
    Engine::Instance()->GetSceneGraph()->map_editor->DeleteID(id);
}
// An inventory action names the item as well as its socket, so a stale click
// cannot sell a replacement after a throw, pickup, or a second sale.
struct CarriedWeapon {
    ItemObject* item = nullptr;
    const WeaponCategories::Category* catalog = nullptr;
    const WeaponCategories::Skin* skin = nullptr;
    std::string key;
};
CarriedWeapon Carried(const PlayerState& player, const WeaponInventory& inventory, int slot) {
    auto* item = inventory.slots[slot];
    if (!item) return {};
    CarriedWeapon result;
    result.item = item;
    result.catalog = WeaponCategories::ForItem(item->obj_file, &result.skin);
    if (result.catalog && !ShopIssued(*item) && item->HeldByWhom() == player.object_id)
        result.key = "sell_" + std::to_string(slot) + "_" + std::to_string(Net()->GetOriginalID(item->GetID())) + "_" + result.catalog->id;
    return result;
}
// A drop operates on the physical object, never the purchased assignment.
// Recheck the item ID as well as the socket on the host, including the second
// grip of a two-handed weapon. A delayed click must not drop its replacement.
bool DropCarried(const PlayerState& subject, const std::string& key) {
    if (key.size() < 3 || key[0] < '0' || key[0] > '3' || key[1] != ':') return false;
    auto* actor = Actor(subject.object_id);
    if (!actor) return false;
    const WeaponInventory inventory(Engine::Instance()->GetSceneGraph(), actor);
    const int slot = key[0] - '0';
    auto* item = inventory.slots[slot] ? inventory.slots[slot] : inventory.SupportingGrip(slot);
    if (!item || item->HeldByWhom() != subject.object_id) return false;
    const int id = item->GetID();
    if (key.substr(2) != std::to_string(Net()->GetOriginalID(id))) return false;
    actor->NetworkDetachItem(id);
    actor->Execute("NotifyItemDetach(" + std::to_string(id) + ");");
    item->SetParent(nullptr);
    Net()->Send<OnlineMessages::AttachToMessage>(actor->GetID(), id, 0, false, false, nullptr, vec3(1), 0, true);
    return true;
}
bool Sell(const PlayerState& buyer, const PlayerState& subject, const std::string& key) {
    const Income grant("sale");
    if (!grant.active() || key.empty()) return false;
    auto* actor = Actor(subject.object_id);
    const WeaponInventory inventory(Engine::Instance()->GetSceneGraph(), actor);
    for (int slot = 0; slot < 4; ++slot) {
        const auto held = Carried(subject, inventory, slot);
        if (held.key != key) continue;
        const int id = held.item->GetID();
        actor->NetworkDetachItem(id);
        actor->Execute("NotifyItemDetach(" + std::to_string(id) + ");");
        Net()->Send<OnlineMessages::AttachToMessage>(actor->GetID(), id, 0, false, false, nullptr, vec3(1), 0, true);
        RemoveSoldWeapon(*held.item, *held.skin);
        PaySale(grant, {buyer.player_id}, HeldSalePrice(WeaponPrice(*held.catalog)));
        return true;
    }
    return false;
}
const AssignedWeapon* FirstCategory(const Build& build, bool dagger) {
    for (const auto& assignment : build.weapons) {
        const auto* weapon = WeaponCategories::Find(assignment.category);
        if (weapon && weapon->offhand == dagger) return &assignment;
    }
    return nullptr;
}

bool AssignmentFits(const Build& build, int slot, const WeaponCategories::Category& weapon) {
    if (slot >= 2) return weapon.can_sheathe;
    const auto* other = WeaponCategories::Find(build.weapons[1-slot].category);
    return !other || (other->grip_hands == 1 && weapon.grip_hands == 1);
}

int AutomaticSocket(const PlayerState& seat, const Build& build, const WeaponCategories::Category& weapon) {
    auto* actor = Actor(seat.object_id);
    const WeaponInventory inventory(Engine::Instance()->GetSceneGraph(), actor);
    const std::array<int,4> order = weapon.offhand ? std::array<int,4>{3,2,0,1} : std::array<int,4>{2,3,1,0};
    for (bool require_empty : {true, false}) {
        for (int slot : order) {
            if (!build.weapons[slot].category.empty() || !AssignmentFits(build, slot, weapon)) continue;
            if (require_empty && (inventory.slots[slot] || (slot < 2 && inventory.FreeHands() < weapon.grip_hands))) continue;
            return slot;
        }
    }
    return -1;
}

std::map<std::string, ID> AvailableWeapons(const PlayerState& seat) {
    const auto members = Shared() ? Members(ShopTeam(seat), true) : std::vector<ID>{seat.player_id};
    std::set<std::pair<ID, std::string>> assigned;
    for (const auto& account : run.players)
        for (const auto& slot : account.second.build.weapons)
            if (!slot.category.empty()) assigned.emplace(slot.purchase, slot.category);
    std::map<std::string, ID> available;
    for (ID id : members)
        for (const auto& category : run.players[id].weapons)
            if (!assigned.count({id, category})) available.emplace(category, id);
    return available;
}

ID AvailableCopy(const PlayerState& seat, const std::string& category) {
    const auto available = AvailableWeapons(seat);
    const auto found = available.find(category);
    return found == available.end() ? invalid : found->second;
}

void AssignWeapon(ID target, int slot, const std::string& category, ID purchase = invalid) {
    Net()->ProgressionWeaponChanged(target, slot);
    run.players[target].build.weapons[slot] = {category, purchase};
}
struct WeaponRecipient {
    ID id;
    bool present, main, dagger, free_belt;
    int free_hands;

    auto Priority(const WeaponCategories::Category& weapon) const {
        const bool fits = free_hands >= weapon.grip_hands || (free_belt && weapon.can_sheathe);
        return std::make_tuple(!present, !fits, main || dagger, weapon.offhand ? dagger : main, -free_hands);
    }
};
struct FloorSale {
    int count = 0;
    double price = 0;
};
const WeaponCategories::Category* FloorWeapon(ItemObject& item, const WeaponCategories::Skin** skin = nullptr) {
    if (!item.enabled_ || !item.item_ref().valid() || item.item_ref()->GetItemType() != _weapon ||
        item.IsHeld() || item.StuckInWhom() >= 0 || item.IsInFlight() || ShopIssued(item)) return nullptr;
    return WeaponCategories::ForItem(item.obj_file, skin);
}
FloorSale FloorTrash(bool sell = false) {
    FloorSale sale;
    auto* scene = Engine::Instance()->GetSceneGraph();
    if (!scene || !scene->map_editor) return sale;
    std::vector<ObjectID> items;
    for (auto* object : scene->item_objects_) {
        auto& item = *static_cast<ItemObject*>(object);
        if (sell) {
            items.push_back(item.GetID());
        } else if (const auto* category = FloorWeapon(item)) {
            ++sale.count;
            sale.price += WeaponPrice(*category);
        }
    }
    // Deletion mutates item_objects_. Resolve each candidate again before paying for it.
    for (ObjectID id : items) {
        auto* obj = scene->DoesObjectWithIdExist(id) ? scene->GetObjectFromID(id) : nullptr;
        if (!obj || obj->GetType() != _item_object) continue;
        auto& item = *static_cast<ItemObject*>(obj);
        const WeaponCategories::Skin* skin = nullptr;
        if (const auto* category = FloorWeapon(item, &skin)) {
            ++sale.count;
            sale.price += WeaponPrice(*category);
            RemoveSoldWeapon(item, *skin);
        }
    }
    sale.price = FloorSalePrice(sale.price);
    return sale;
}
bool SellFloorTrash(const PlayerState& host) {
    const Income grant("sale");
    if (!grant.active()) return false;
    const auto sale = FloorTrash(true);
    if (!sale.count) return false;
    std::vector<ID> recipients;
    for (const auto& entry : Net()->online_session->player_states) {
        if (!entry.second.is_bot && Participating(&entry.second)) recipients.push_back(entry.first);
    }
    if (recipients.empty()) recipients.push_back(host.player_id);
    std::sort(recipients.begin(), recipients.end());
    PaySale(grant, recipients, sale.price);
    return true;
}
struct ShopStat {
    const char* key;
    const char* label;
    RankGains gains;
    const char* prefix;
    const char* benefit;
    int StatRanks::*rank;
};
constexpr ShopStat shop_stats[] = {
    {"bone_health", "Bone health", kDurabilityGain, "+", "% resilience to blunt damage", &StatRanks::bone_health},
    {"flesh_health", "Flesh health", kDurabilityGain, "+", "% resilience to blood loss", &StatRanks::flesh_health},
    {"damage", "Damage", kDamageGain, "+", "% attack damage", &StatRanks::damage},
    {"speed", "Movement speed", kSpeedGain, "+", "% of base movement speed", &StatRanks::speed},
    {"throw_distance", "Throw distance", kThrowDistanceGain, "+", "% of base throwing range", &StatRanks::throw_distance},
    {"throw_speed", "Throw speed", kThrowSpeedGain, "+", "% of base launch speed", &StatRanks::throw_speed},
    {"fall_resistance", "Fall resistance", kDamageGain, "Hard landings deal ", "% less damage", &StatRanks::fall_resistance},
    {"stealth_passive", "Passive stealth", kPassiveStealthGain, "-", "% sight and sound range", &StatRanks::stealth_passive},
    {"stealth_active", "Active stealth", kStealthGain, "-", "% sight and sound range", &StatRanks::stealth_active},
    {"luck", "Luck", kLuckGain, "+", " luck. Better rolls and extra cards at 20 and 40", &StatRanks::luck},
};
const ShopStat* Stat(const std::string& key) {
    for (const auto& stat : shop_stats)
        if (key == stat.key) return &stat;
    return nullptr;
}
bool CanTarget(const PlayerState& buyer, const PlayerState* subject) {
    if (!Participating(subject)) return false;
    if (Shared() && Net()->IsLobbyHost(buyer.player_id)) return true;
    return ShopTeam(buyer) == ShopTeam(*subject) && (subject->is_bot || buyer.player_id == subject->player_id);
}
std::vector<ID> Rotation(int team) {
    auto list = Members(team, true);
    const auto start = std::upper_bound(list.begin(), list.end(), run.teams[team].last_recipient);
    std::rotate(list.begin(), start, list.end());
    std::stable_partition(list.begin(),list.end(),[](ID id){ return !Seat(id)->is_bot; });
    return list;
}
int HealCeiling(unsigned rounds) {
    return static_cast<int>(Bound(std::round(Rule("restore_base") + Rule("restore_per_round") * rounds), 1., 50000000.));
}
int InjuryPrice(const MovementObject::HealthRestoreState& injury, int ceiling) {
    return injury.Injured() ? std::max(1, static_cast<int>(std::lround(ceiling * static_cast<double>(injury.damage)))) : 0;
}
int HealPrice(ID id, int ceiling) {
    const auto* seat = Seat(id);
    auto* actor = seat ? Actor(seat->object_id) : nullptr;
    return actor && !pending_restores.count(id) ? InjuryPrice(actor->GetHealthRestoreState(), ceiling) : 0;
}
std::vector<ID> HealingTeam(const PlayerState& payer) {
    std::vector<ID> members;
    auto* self = Actor(payer.object_id);
    if (!self) return members;
    members.push_back(payer.player_id);
    for (const auto& entry : Net()->online_session->player_states) {
        const auto& seat = entry.second;
        if (entry.first == payer.player_id || (!seat.connected && !seat.is_bot)) continue;
        auto* ally = Actor(seat.object_id);
        if (ally && self->ASOnSameTeam(ally)) members.push_back(entry.first);
    }
    std::sort(members.begin()+1, members.end());
    return members;
}
std::vector<Offer> Catalog(const PlayerState& buyer, const PlayerState& target, bool free_choice = false) {
    std::vector<Offer> offers;
    if (run.restrict_upgrades && run.map_upgrades.empty()) return offers;
    int team_id = ShopTeam(buyer);
    auto& team = run.teams[team_id];
    const bool shared = !free_choice && Shared();
    const std::vector<ID> choices = shared ? Rotation(team_id) : std::vector<ID>{target.player_id};
    auto offer = [&](std::string id, std::string label, std::string desc, double cost, int rarity, ID recipient,
                     int owned = 0, int total = 0) {
        offers.push_back({id, label, desc, cost, rarity, recipient});
        if (shared && total > 1) {
            offers.back().tier_owned = owned;
            offers.back().tier_total = total;
        }
    };
    for (const auto& stat : shop_stats) {
        if (stat.rank == &StatRanks::luck && ((!Levels() && !BossChests()) || (SharedChoices() && ChoiceLuck(buyer) >= kMaxRank))) continue;
        std::vector<ID> eligible;
        int low = kMaxRank, high = 0;
        double cost = 0;
        for (ID id : choices) {
            const int rank = GetBuild(id).*stat.rank;
            if (rank >= kMaxRank || (stat.rank == &StatRanks::luck && rank + kStartingLuck >= kMaxRank)) continue;
            low = std::min(low, rank);
            high = std::max(high, rank);
            eligible.push_back(id);
            cost += UpgradePrice(rank);
        }
        if (eligible.empty()) continue;
        auto percent = [&](int rank) {
            const double benefit = stat.rank == &StatRanks::fall_resistance ?
                1.0 - FallDamageMultiplier(rank + 1) : stat.gains.Next(rank);
            return std::round(benefit * 10000) / 100;
        };
        const auto first = percent(low), last = percent(high);
        std::ostringstream detail;
        if (stat.rank == &StatRanks::luck && !Levels())
            detail << "+1 Luck. Better boss chests";
        else if (stat.rank == &StatRanks::luck)
            detail << (free_choice ? "+1 Luck. More cards at 20 and 40" : "+1 Luck. Better draws. Extra cards at 20 and 40");
        else
            detail << stat.prefix << std::min(first, last);
        if (stat.rank != &StatRanks::luck) {
            if (first != last) detail << "–" << std::max(first, last);
            detail << stat.benefit;
        }
        if (shared) detail << " for " << eligible.size() << (eligible.size() == 1 ? " teammate" : " teammates");
        detail << ".";
        offer(stat.key, stat.label, detail.str(), free_choice ? cost / eligible.size() : cost, 0, eligible.front());
        offers.back().stat_recipients = std::move(eligible);
    }
    // Prefer the first injured teammate in rotation. A healthy player can
    // still see the round's price ceiling in the paid shop.
    const unsigned rounds = free_choice ? 0 : run.completed_rounds;
    const int full_cost = HealCeiling(rounds);
    const PlayerState* heal_recipient = nullptr;
    int heal_cost = 0;
    for (ID id : choices) {
        if (pending_restores.count(id)) continue;
        const auto* seat = Seat(id);
        auto* character = seat ? Actor(seat->object_id) : nullptr;
        if (!character) continue;
        const auto state = character->GetHealthRestoreState();
        if (!state.available) continue;
        if (state.Injured()) {
            heal_recipient = seat;
            heal_cost = InjuryPrice(state,full_cost);
            break;
        }
        if (!free_choice && !heal_recipient) heal_recipient = seat;
    }
    if (heal_recipient && (free_choice || Net()->ModeSetting("progression_shop_heal"))) {
        // Free draws use the item's base value for weighting. Only purchases are priced by injury.
        offer("restore_health", "Restore health", "Heal all injuries and stop bleeding for " + heal_recipient->playername + ".",
              free_choice ? full_cost : heal_cost, 0, heal_recipient->player_id);
        if (!free_choice) {
            auto& heal = offers.back();
            heal.full_cost = full_cost;
            heal.heal_quote = heal_cost;
            heal.cost = std::min<double>(heal_cost, std::max(0.0, Spendable(buyer)));
            if (heal.cost < heal_cost)
                heal.description = "Spend your remaining coins to heal " + heal_recipient->playername +
                                   " for " + std::to_string(static_cast<int>(std::round(100.0 * heal.cost / heal_cost))) +
                                   "% of their injuries.";
        }
    }
    // Each card has its own recipients. A teammate missing Mouse cannot
    // block another teammate's Wolf, nor satisfy its prerequisites for them.
    for (int race = 0; race < CharacterRaces::Count; ++race) {
        ID recipient = invalid;
        int owned = 0, total = 0;
        for (ID id : choices) {
            const int mask = OwnedRaces(*Seat(id));
            if (!mask) continue;
            ++total;
            if (mask & (1 << race)) ++owned;
            else if (recipient == invalid && CanUnlockRace(mask, race)) recipient = id;
        }
        if (owned == total || (free_choice && recipient == invalid)) continue;
        const auto& body = races[race];
        const bool locked = recipient == invalid;
        offer(std::string("race_") + body.species,
              locked ? "Wolf (locked)" : std::string("Unlock ") + body.name,
              locked ? "Unlock Mouse, Rabbit, Cat and Dog on the same character first." :
                  std::string("Unlock and equip ") + body.name + " for " + Seat(recipient)->playername + ".",
              std::round(Rule("recruit_base") * recruit_price_multiplier[race]), race, recipient, owned, total);
        offers.back().next_race = race;
    }
    for (unsigned i : {3u, 4u, 7u, 8u, 5u, 6u, 2u, 1u, 0u}) {
        TeamTier armor;
        for (ID id : choices) armor.Add(id, ArmorProtection::NextShopMaterial(i, run.players[id].build.armor[i]));
        if (!armor.next) continue;
        const std::string material = ArmorProtection::MaterialName(armor.next);
        offer("armor_" + std::to_string(i), material + " / " + regions[i], material + " for " + Seat(armor.recipient)->playername,
              ArmorPrice(i, armor.next), armor.next, armor.recipient, armor.total - armor.missing, armor.total);
        offers.back().armor_material = armor.next;
    }
    std::vector<WeaponRecipient> recipients;
    for (ID id : choices) {
        if (!CanCarryShopWeapons(*Seat(id))) continue;
        const auto& build = run.players[id].build;
        auto* character = Actor(Seat(id)->object_id);
        const WeaponInventory inventory(Engine::Instance()->GetSceneGraph(), character);
        WeaponRecipient recipient{id, character && character->enabled_, FirstCategory(build, false) != nullptr,
                                  FirstCategory(build, true) != nullptr, !inventory.slots[2] || !inventory.slots[3], inventory.FreeHands()};
        for (auto* item : inventory.slots) {
            if (!item || item->item_ref()->GetItemType() != _weapon) continue;
            const auto* category = WeaponCategories::ForItem(item->obj_file);
            const bool dagger = category ? category->offhand : item->item_ref()->GetLabel() == "knife";
            (dagger ? recipient.dagger : recipient.main) = true;
        }
        recipients.push_back(recipient);
    }
    // Without an equipment screen, a permanently unassignable category
    // would consume a level for nothing. A temporarily occupied hand is
    // fine. Its assignment takes effect when the current weapon is dropped.
    const bool auto_equip_only = free_choice && !PaidShop();
    std::array<int, 4> sockets = {-1, -1, -1, -1};
    for (const auto& weapon : WeaponCategories::Catalog()) {
        if (!weapon.shop) continue;
        const WeaponRecipient* next = nullptr;
        int owned = 0;
        for (const auto& recipient : recipients) {
            if (run.players[recipient.id].weapons.count(weapon.id)) ++owned;
            else if (!next || recipient.Priority(weapon) < next->Priority(weapon)) next = &recipient;
        }
        if (next) {
            if (auto_equip_only) {
                int& fits = sockets[(weapon.grip_hands > 1 ? 2 : 0) + int(weapon.can_sheathe)];
                if (fits < 0) fits = AutomaticSocket(target, run.players[next->id].build, weapon) >= 0;
                if (!fits) continue;
            }
            const int price = WeaponPrice(weapon);
            offer(weapon.id, weapon.label, "Unlock for " + Seat(next->id)->playername,
                  price, WeaponRarity(price), next->id, owned, static_cast<int>(recipients.size()));
        }
    }
    TeamTier bots;
    for (ID id : choices) {
        if (!Seat(id)->is_bot) continue;
        const int rank = GetBuild(id).ai;
        bots.Add(id, rank < kScalingRank ? rank + 1 : 0);
    }
    if (bots.next) {
        const int training = bots.next - 1;
        static const char* const prices[] = {"ai_hardcore", "ai_expert", "ai_insane", "ai_nightmare"};
        offer("ai", training_names[training], "Train " + Seat(bots.recipient)->playername + (training == 3 ? " to train its own stats." : training == 2 ? " in Overhaul combat tactics."
                                                                                                                                                        : "."),
              Rule(prices[training]), training + 2, bots.recipient,
              bots.total - bots.missing, bots.total);
    }
    if ((shared || !target.is_bot) && !choices.empty() && Net()->HasSpaceForLobbySlot()) {
        offer("recruit","Recruit an ally","A new ally with Casual AI.", RecruitPrice(team.recruits, Rule("recruit_base"), Rule("recruit_growth")), 4, choices.front());
    }
    if (run.restrict_upgrades) {
        offers.erase(std::remove_if(offers.begin(), offers.end(), [](const Offer& candidate) {
            return !run.map_upgrades.count(RewardKey(candidate));
        }), offers.end());
    }
    return offers;
}
void ConsumeReward(ID owner, unsigned generation) {
    run.players[owner].reward_hands.erase(generation);
}
void CommitRestore(ID recipient, const PendingRestore& restore) {
    if (restore.hand) {
        ConsumeReward(restore.buyer, restore.hand);
    } else {
        Wallet& wallet = restore.team_wallet ? run.teams[restore.team_wallet].wallet : run.players[restore.buyer].wallet;
        wallet.Spend(std::min(wallet.held, restore.cost));
        if (restore.team_wallet) {
            ++run.purchase_serial;
            run.purchase_key = "restore_health";
            run.purchase_label = "Restore health";
        }
        if (restore.rotate) run.teams[restore.team_wallet].last_recipient = recipient;
    }
}

bool GrantRestore(const PlayerState& buyer, const PlayerState& target, const Offer& offer, unsigned hand, ID hand_owner = invalid) {
    const auto* seat = Seat(offer.recipient);
    auto* character = seat ? Actor(seat->object_id) : nullptr;
    if (!character) return false;
    const PendingRestore receipt = {hand_owner == invalid ? buyer.player_id : hand_owner, Shared() ? ShopTeam(buyer) : 0, seat->object_id,
                                    hand ? 0 : offer.cost, hand, !character->net_restore_phase, Shared() && !target.is_bot};
    const float fraction = hand ? 1.0f : static_cast<float>(offer.cost / offer.heal_quote);
    if (!Net()->ProgressionRestoreHealth(offer.recipient, fraction)) return false;
    if (character->net_restore_pending) {
        pending_restores.emplace(offer.recipient, receipt);
    } else if (character->net_restore_succeeded) {
        CommitRestore(offer.recipient, receipt);
    } else return false;
    return true;
}

// Find the highest common health level the balance can reach. Quoted prices
// are rounded per fighter, so the same health gain can have a different cost.
bool HealMembers(const PlayerState& payer, const std::vector<ID>& team, ID target) {
    struct Injury { Offer heal; double missing; };
    std::vector<Injury> injuries;
    const int ceiling = HealCeiling(run.completed_rounds);
    double total = 0;
    for (ID id : team) {
        if ((target != invalid && target != id) || pending_restores.count(id)) continue;
        auto* character = Actor(Seat(id)->object_id);
        if (!character) continue;
        const auto state = character->GetHealthRestoreState();
        if (!state.Injured()) continue;
        Offer heal;
        heal.recipient = id;
        heal.heal_quote = InjuryPrice(state,ceiling);
        total += heal.heal_quote;
        injuries.push_back({heal,state.damage});
    }
    double funds = std::min(total,Spendable(payer));
    if (funds <= 0) return false;
    std::sort(injuries.begin(),injuries.end(),[](const Injury& a,const Injury& b){ return a.missing > b.missing; });
    double level = injuries.front().missing;
    double rate = 0;
    double wound_cost = 0;
    for (size_t i = 0; i < injuries.size(); ++i) {
        const auto& injury = injuries[i];
        if (injury.missing == 0) { wound_cost += injury.heal.heal_quote; continue; }
        rate += injury.heal.heal_quote / injury.missing;
        const double next = i+1 < injuries.size() ? injuries[i+1].missing : 0;
        const double step = (level-next)*rate;
        if (funds < step) { level -= funds/rate; funds = 0; break; }
        funds -= step;
        level = next;
    }
    bool healed = false;
    for (auto& injury : injuries) {
        const double fraction = injury.missing > 0 ? std::max(0.,1.-level/injury.missing)
                                                   : wound_cost > 0 ? std::min(1.,funds/wound_cost) : 0.;
        auto& heal = injury.heal;
        heal.cost = std::min(Spendable(payer),heal.heal_quote*fraction);
        if (heal.cost > 0 && GrantRestore(payer,*Seat(heal.recipient),heal,0)) healed = true;
    }
    return healed;
}

void FinishRemoteRestores() {
    for (auto it = pending_restores.begin(); it != pending_restores.end();) {
        const PendingRestore& restore = it->second;
        const auto* seat = Seat(it->first);
        auto* character = seat && seat->object_id == restore.object && (seat->is_bot || seat->connected) ? Actor(restore.object) : nullptr;
        if (character && character->net_restore_pending) {
            ++it;
            continue;
        }
        if (character && character->net_restore_phase == restore.phase && character->net_restore_succeeded) {
            CommitRestore(it->first, restore);
        }
        it = pending_restores.erase(it);
        dirty = true;
    }
}

bool GrantOffer(const PlayerState& buyer, const Offer& offer) {
    if (offer.recipient == invalid) return false;
    const auto& key = offer.id;
    const int team_id = ShopTeam(buyer);
    auto& team = run.teams[team_id];
    auto& account = run.players[offer.recipient];
    const auto* stat = Stat(key);
    if (stat) {
        for (ID id : offer.stat_recipients) ++(run.players[id].build.*stat->rank);
        stats_cache.clear();
        return true;
    }
    if (offer.next_race >= 0) {
        const auto* seat = Seat(offer.recipient);
        if (!seat) return false;
        const int owned = OwnedRaces(*seat);
        if (!CanUnlockRace(owned, offer.next_race)) return false;
        const int highest = HighestRace(*seat);
        if (account.first_race < 0) account.first_race = highest;
        account.unlocked_races = owned | (1 << offer.next_race);
        account.race = std::max(highest, offer.next_race);
        account.equipped_race = offer.next_race == account.race ? -1 : offer.next_race;
    } else if (key == "recruit") {
        ID bot = Net()->AddLobbyBot("", Net()->LobbyHostPlayerID(), Net()->IsSurvivalMode() ? BotDifficulty::Mode : BotDifficulty::Casual);
        if (bot == invalid) return false;
        // The recruit belongs to the recipient's lobby team, including when
        // mode-managed teams temporarily share the same campaign party.
        Net()->SetLobbyTeam(bot, Seat(offer.recipient)->team, Net()->LobbyHostPlayerID());
        auto& build = run.players[bot].build;
        build.owner = offer.recipient;
        build.recruited = build.trained = true;
        ++team.recruits;
    } else if (key == "ai") {
        account.build.ai = GetBuild(offer.recipient).ai + 1;
        account.build.trained = true;
    } else if (const auto* weapon = WeaponCategories::Find(key)) {
        account.weapons.insert(weapon->id);
        const int slot = AutomaticSocket(*Seat(offer.recipient), account.build, *weapon);
        if (slot >= 0) AssignWeapon(offer.recipient, slot, weapon->id, offer.recipient);
    } else {
        const unsigned region = static_cast<unsigned>(key.back() - '0'); // key came from the catalog
        account.build.armor[region] = offer.armor_material;
    }
    stats_cache.clear();
    return true;
}
bool Buy(const PlayerState& buyer, const PlayerState& target, const std::string& key) {
    const auto offers = Catalog(buyer, target);
    const auto it = std::find_if(offers.begin(), offers.end(), [&](const Offer& offer) { return offer.id == key; });
    if (it == offers.end() || !Wallet::Valid(it->cost) || Spendable(buyer) < it->cost) return false;
    if (key == "restore_health") return it->cost > 0 && GrantRestore(buyer, target, *it, 0);
    if (!GrantOffer(buyer, *it)) return false;
    if (Shared()) {
        run.teams[ShopTeam(buyer)].last_recipient = it->recipient;
        ++run.purchase_serial;
        run.purchase_key = key;
        run.purchase_label = it->label;
    }
    return Balance(buyer).Spend(it->cost);
}

std::vector<Offer> RewardPool(const PlayerState& roller) {
    return Catalog(roller, roller, true);
}

// The host assigns a bot to one teammate. Store the choice in its build so
// clients, save restores and replacement hosts never need to infer a local AI goal.
ID ResolveChooser(const PlayerState& subject) {
    if (!subject.is_bot) return subject.player_id;
    const int team = ShopTeam(subject);
    auto& build = run.players[subject.player_id].build;
    const auto* owner = Seat(build.owner);
    if (Participating(owner) && !owner->is_bot && ShopTeam(*owner) == team) return build.owner;
    const auto humans = Members(team);
    ID id = invalid;
    if (!humans.empty()) {
        auto* actor = Actor(subject.object_id);
        const int escort = actor && actor->as_context && actor->ASHasVar("lobby_escort_player_id")
                               ? actor->ASGetIntVar("lobby_escort_player_id")
                               : -1;
        for (ID human : humans) {
            if (escort >= 0 && Seat(human)->object_id == escort) id = human;
        }
        if (id == invalid) {
            size_t index = 0;
            for (ID ally : Members(team, true))
                if (ally < subject.player_id && Seat(ally)->is_bot) ++index;
            id = humans[index % humans.size()];
        }
    }
    if (build.owner != id) {
        build.owner = id;
        dirty = true;
    }
    return id;
}

bool HandlesChoice(ID buyer, ID subject, const Account& account) {
    if (buyer == subject) return true;
    const auto* bot = Seat(subject);
    const auto* player = Seat(buyer);
    return account.build.owner == buyer && Participating(bot) && bot->is_bot &&
           Participating(player) && !player->is_bot && ShopTeam(*player) == ShopTeam(*bot);
}

std::mt19937& RewardRandom() {
    static std::mt19937 rng(std::random_device{}());
    return rng;
}

// Level hands keep an ordered reserve in case the visible inventory changes.
// A chest draws just the first item, then rebuilds eligibility after granting it.
std::vector<size_t> RewardOrder(const std::vector<Offer>& pool, int luck, bool first_only) {
    auto& random = RewardRandom();
    const double budget = FreeRewardBudget(luck, Rule("recruit_base"));
    std::map<double, std::vector<size_t>> tiers;
    for (size_t i = 0; i < pool.size(); ++i) tiers[pool[i].cost].push_back(i);
    std::vector<size_t> order;
    // Rebase on the cheapest remaining tier each draw. Even an extreme price
    // gap cannot underflow the entire pool when building the fallback order.
    while (!tiers.empty()) {
        std::vector<double> weights;
        double weight = 1.0;
        double previous = tiers.begin()->first;
        for (const auto& tier : tiers) {
            if (!weights.empty()) weight *= FreeRewardTierRatio(tier.first - previous, budget);
            weights.push_back(weight);
            previous = tier.first;
        }
        auto tier = tiers.begin();
        std::advance(tier, std::discrete_distribution<size_t>(weights.begin(), weights.end())(random));
        auto& cards = tier->second;
        const size_t selected = std::uniform_int_distribution<size_t>(0, cards.size() - 1)(random);
        order.push_back(cards[selected]);
        if (first_only) break;
        std::swap(cards[selected], cards.back());
        cards.pop_back();
        if (cards.empty()) tiers.erase(tier);
    }
    return order;
}

bool DealReward(const PlayerState& roller, bool automatic = false) {
    const int luck = ChoiceLuck(roller);
    auto pool = RewardPool(roller);
    if (automatic) {
        pool.erase(std::remove_if(pool.begin(), pool.end(), [](const Offer& o) { return !Stat(o.id); }), pool.end());
    }
    const auto order = RewardOrder(pool, luck, automatic);
    if (order.empty()) return false;
    if (automatic) return GrantOffer(roller, pool[order.front()]);
    auto& hand = run.players[roller.player_id].reward_hands[++run.reward_generation];
    hand.choices = FreeRewardChoices(luck);
    if (SharedChoices()) hand.team = ShopTeam(roller);
    for (auto index : order) hand.order.push_back(RewardKey(pool[index]));
    return true;
}

// A chest or a purchase can exhaust the *entire* saved order, for
// example when the only unlock was the first tier of an armor slot.
// Preserve a hand with any valid reserve. Return a spent one to the XP
// queue without drawing or changing its generation during UI queries.
void RequeueExhaustedHands() {
    if (!Levels()) return;
    for (auto& row : run.players) {
        auto& account = row.second;
        if (account.reward_hands.empty()) continue;
        const auto* seat = Seat(row.first);
        if (!Participating(seat)) continue;
        std::set<std::string> available;
        for (const auto& offer : RewardPool(*seat)) available.insert(RewardKey(offer));
        auto& hands = account.reward_hands;
        for (auto it = hands.begin(); it != hands.end();) {
            const auto& hand = it->second;
            if (std::any_of(hand.order.begin(), hand.order.end(),
                            [&](const std::string& key) { return available.count(key) != 0; })) {
                ++it;
                continue;
            }
            auto& bar = hand.team ? run.teams[hand.team].levels : account.levels;
            bar.pending = std::min(bar.level, bar.pending + 1);
            it = hands.erase(it);
            dirty = true;
        }
    }
}

void PresentLevels() {
    if (!Levels() || run.open || run.reward_generation == UINT32_MAX ||
        (run.restrict_upgrades && run.map_upgrades.empty())) return;
    const bool shared = SharedChoices();
    if (shared) {
        // A seat can switch teams without leaving the lobby. Do not let
        // its old team's hand block every other team's queue.
        bool outstanding = false;
        for (auto& entry : run.players) {
            auto& hands = entry.second.reward_hands;
            if (hands.empty()) continue;
            const auto* seat = Seat(entry.first);
            for (auto it = hands.begin(); it != hands.end();) {
                const int team = it->second.team;
                if (Participating(seat) && (!team || team == ShopTeam(*seat))) {
                    outstanding = true;
                    ++it;
                    continue;
                }
                if (team > 0) {
                    auto& bar = run.teams[team].levels;
                    bar.pending = std::min(bar.level, bar.pending + 1);
                }
                it = hands.erase(it);
                dirty = true;
            }
        }
        if (outstanding) return;
    }
    if (shared) {
        for (auto& row : run.teams) {
            auto& team = row.second;
            if (!team.levels.pending) continue;
            auto group = Members(row.first, true);
            auto start = std::upper_bound(group.begin(), group.end(), team.last_level_recipient);
            std::rotate(group.begin(), start, group.end());
            for (ID id : group) {
                if (DealReward(*Seat(id))) {
                    --team.levels.pending;
                    team.last_level_recipient = id;
                    dirty = true;
                    return;
                }
            }
        }
    } else {
        // Deal one hand per controller, even when several companions level
        // together. Drain the longest queue first, breaking ties in favour of
        // the human, then by seat ID. No hidden draws consume Luck or RNG.
        using Turn = std::tuple<int, bool, ID, ID>;
        std::vector<Turn> turns;
        std::set<ID> busy;
        for (auto& row : run.players) {
            auto& a = row.second;
            if (!a.levels.pending && a.reward_hands.empty()) continue;
            const auto* seat = Seat(row.first);
            if (!Participating(seat)) continue;
            const ID chooser = ResolveChooser(*seat);
            if (!a.reward_hands.empty()) {
                if (chooser != invalid) {
                    busy.insert(chooser);
                    continue;
                }
                // If the last human on a team left, let the bot proceed.
                a.levels.pending = std::min(a.levels.level, a.levels.pending + int(a.reward_hands.size()));
                a.reward_hands.clear();
                dirty = true;
            }
            if (a.levels.pending) turns.emplace_back(-a.levels.pending, seat->is_bot, row.first, chooser);
        }
        std::sort(turns.begin(), turns.end());
        for (const auto& turn : turns) {
            const ID id = std::get<2>(turn), chooser = std::get<3>(turn);
            if (busy.count(chooser) || run.reward_generation == UINT32_MAX) continue;
            if (DealReward(*Seat(id), chooser == invalid)) {
                --run.players[id].levels.pending;
                if (chooser != invalid) busy.insert(chooser);
                dirty = true;
            }
        }
    }
}

std::vector<Offer> RewardCards(const PlayerState& buyer, unsigned& generation, ID* hand_owner = nullptr) {
    generation = 0;
    std::vector<Offer> cards;
    const bool shared = SharedChoices();
    if (!Levels() || (shared && !Net()->IsLobbyHost(buyer.player_id))) return cards;
    auto consider = [&](ID owner, const Account& account) {
        for (const auto& entry : account.reward_hands) {
            if (generation && entry.first >= generation) break;
            const auto& hand = entry.second;
            const PlayerState* subject = Seat(owner);
            if (!Participating(subject)) continue;
            if (hand.team && (!shared || ShopTeam(*subject) != hand.team)) continue;
            const auto pool = RewardPool(*subject);
            std::vector<Offer> available;
            for (const auto& key : hand.order) {
                const auto item = std::find_if(pool.begin(), pool.end(), [&](const Offer& o) { return RewardKey(o) == key; });
                if (item != pool.end()) available.push_back(*item);
                if (available.size() == static_cast<size_t>(hand.choices)) break;
            }
            if (!available.empty()) {
                cards = std::move(available);
                generation = entry.first;
                if (hand_owner) *hand_owner = owner;
                break;
            }
        }
    };
    for (const auto& row : run.players) {
        if (!row.second.reward_hands.empty() && (shared || HandlesChoice(buyer.player_id, row.first, row.second)))
            consider(row.first, row.second);
    }
    return cards;
}
bool ClaimReward(const PlayerState& buyer, const Offer& offer, unsigned generation, ID owner) {
    for (const auto& pending : pending_restores)
        if (pending.second.buyer == owner && pending.second.hand == generation) return false;
    const auto* recipient = Seat(offer.recipient);
    if (!recipient) return false;
    const auto& payer = SharedChoices() ? *recipient : buyer;
    if (offer.id == "restore_health") return GrantRestore(payer, *recipient, offer, generation, owner);
    if (!GrantOffer(payer, offer)) return false;
    ConsumeReward(owner, generation);
    return true;
}
void TrainBots() {
    for (auto& entry : run.players) {
        auto& account = entry.second;
        auto& build = account.build;
        const auto* seat = Seat(entry.first);
        if (!seat || !seat->is_bot || build.ai != kScalingRank) continue;
        for (;;) {
            int* lowest = nullptr;
            for (const auto& stat : shop_stats) {
                if ((stat.rank == &StatRanks::luck && !Levels() && !BossChests()) || (run.restrict_upgrades && !run.map_upgrades.count(stat.key))) continue;
                int& rank = build.*stat.rank;
                if (!lowest || rank < *lowest) lowest = &rank;
            }
            if (!lowest || *lowest >= kMaxRank || !account.wallet.Spend(UpgradePrice(*lowest))) break;
            ++*lowest;
        }
    }
}
int SecondsLeft() {
    return run.deadline_ms <= 0 ? -1 : int(std::max(0.0, std::ceil((run.deadline_ms - OnlineClockMs()) / 1000.0)));
}
}

std::vector<UpgradeDefinition> UpgradeCatalog() {
    std::vector<UpgradeDefinition> result;
    for (const auto& stat : shop_stats)
        result.push_back({stat.key, stat.label, "", "", 0});
    result.push_back({"restore_health", "Restore health", "", "", 1});
    const std::string thumbs = "Data/UI/spawner/thumbs/";
    const char* const dog_armor[] = {"dog_armor_breastplate", "dog_armor_backplate", "dog_armor_helmet", "dog_armor_lower_arm",
                                     "dog_armor_lower_arm", "dog_armor_shoulder_b", "dog_armor_shoulder_b", "dog_armor_hip_plate", "dog_armor_hip_plate"};
    for (unsigned region = 0; region < 9; ++region) {
        const auto slot = "armor_" + std::to_string(region);
        std::string prerequisite;
        for (int tier = ArmorProtection::NextShopMaterial(region, 0); tier; tier = ArmorProtection::NextShopMaterial(region, tier)) {
            auto id = TierKey(slot, tier);
            std::string artwork;
            if (tier == ArmorProtection::Wood) artwork = thumbs + "O2/large_wood_plate.png";
            if (tier == ArmorProtection::Dog) artwork = thumbs + "Object/" + dog_armor[region] + ".png";
            result.push_back({id, std::string(ArmorProtection::MaterialName(tier)) + " / " + regions[region], artwork, prerequisite, tier});
            prerequisite = id;
        }
    }
    for (const auto& weapon : WeaponCategories::Catalog()) {
        if (weapon.shop) result.push_back({weapon.id, weapon.label, weapon.skins.front().artwork, "", std::max(1, weapon.rarity)});
    }
    const char* const race_art[] = {"rat_actor", "turner", "male_cat_actor", "dog", "male_wolf_actor"};
    for (int tier = 0; tier < CharacterRaces::Count; ++tier)
        result.push_back({TierKey("race_upgrade", tier), std::string("Unlock ") + races[tier].name,
                          thumbs + "Character/" + race_art[tier] + ".png", "", std::max(1, tier)});
    result.push_back({"recruit", "Recruit an ally", thumbs + "Character/turner.png", "", 4});
    for (int tier = 2; tier <= kScalingRank + 1; ++tier)
        result.push_back({TrainingKey(tier), training_names[tier - 2], thumbs + "Character/rabbitguard.png",
                          tier == 2 ? "" : TrainingKey(tier - 1), std::min(4, tier)});
    return result;
}
void CaptureMapUpgrades() {
    if (!Net()->IsHosting() || Net()->LobbyWaiting()) return;
    const auto owned = LocalProfiles::UpgradePool(run.restrict_upgrades);
    run.map_upgrades.clear();
    // Keep inactive mod entries in the profile so they work again on reinstall.
    // Only installed upgrade definitions belong to this map's shared catalog.
    if (!owned.empty()) {
        for (const auto& upgrade : UpgradeCatalog())
            if (owned.count(upgrade.id)) run.map_upgrades.insert(upgrade.id);
    }
    dirty = true;
}
bool Enabled() {
    return Net()->IsActive() && !Net()->LobbyBuild() && ModLoading::Instance().HasSessionFeature("progression") &&
           Net()->ModeSetting("progression") && (Levels() || Net()->IsSurvivalMode() || Campaign() || Arena());
}
bool HasHandicap(ID id) {
    const auto account = run.players.find(id);
    return account != run.players.end() && account->second.handicap;
}
bool CanSetHandicap(ID actor, ID id) {
    if (!Net()->LobbyWaiting() || Net()->LobbyMigrationBusy() || !Enabled()) return false;
    const auto* target = Seat(id);
    const auto* slot = Net()->GetLobbySlot(id);
    if (!slot || slot->is_bot) return false;
    if (Net()->IsLobbyHost(actor)) {
        // Hosts can prepare a human placeholder before a controller or peer joins.
        return true;
    }
    const auto* owner = Seat(actor);
    return target && owner && owner->peer_id == target->peer_id &&
           Net()->IsLobbyLeader(actor) && Net()->ModeSetting("progression_local_handicaps");
}
bool SetHandicap(ID actor, ID id, bool enabled) {
    if (!CanSetHandicap(actor, id)) return false;
    if (Net()->IsClient()) {
        Json::Value request;
        request["action"] = "progress_handicap"; request["actor"] = actor;
        request["id"] = id; request["enabled"] = enabled;
        Net()->Send<OnlineMessages::LobbyControl>(Json::FastWriter().write(request));
    } else if (HasHandicap(id) != enabled) {
        run.players[id].handicap = enabled;
        Publish();
    }
    return true;
}
bool ShopHealingEnabled() {
    return PaidShop() && Net()->ModeSetting("progression_shop_heal") &&
           (!run.restrict_upgrades || run.map_upgrades.count("restore_health"));
}
bool ShopOpen() { return run.open && Enabled(); }
// Personal browsing never changes the match-wide intermission flag. Only
// authorized transactions are replicated, just as they are at a break.
bool CanBrowseShop(ID actor) {
    return !run.open && Anytime() && !Net()->LobbyWaiting() &&
           (!Shared() || Net()->IsLobbyHost(actor)) && Participating(Seat(actor));
}
bool ApplyRace(ID id, bool bot, MovementObject& avatar) {
    if (!avatar.as_context || !avatar.rigged_object()) return false;
    int race = StartingRace(bot);
    const auto it = run.players.find(id);
    if (Enabled() && it != run.players.end() && it->second.race >= 0) {
        auto& account = it->second;
        if (account.first_race < 0 && Net()->IsHosting()) {
            account.first_race = LegacyFirstRace(bot, account.race, avatar);
            dirty = true;
        }
        race = account.equipped_race >= 0 ? account.equipped_race : account.race;
    }
    // Release incompatible purchases back into inventory, including loadouts
    // restored from older saves. Ordinary world pickups use the stock scripts.
    if (Net()->IsHosting() && it != run.players.end()) {
        const bool wolf = (race < 0 ? NaturalRace(avatar) : race) == CharacterRaces::Wolf;
        for (int slot = 0; slot < 4; ++slot) {
            const auto& assignment = it->second.build.weapons[slot];
            if (assignment.category.empty()) continue;
            const auto* category = WeaponCategories::Find(assignment.category);
            if (wolf || (category && !category->shop)) {
                AssignWeapon(id, slot, "");
                dirty = true;
            }
        }
    }
    if (race < 0) return Enabled() && Net()->IsCampaignPlayMode() && NaturalRace(avatar) >= 0;
    // The replicated Species parameter can arrive before the new skeleton.
    // Keep authored skins when the equipped body and its gameplay species agree.
    const auto& desired = races[race];
    if (avatar.rig_character_path != desired.character &&
        (NaturalRace(avatar) != race || avatar.character_script_getter.GetTag("species") != desired.species)) {
        std::string authored;
        const bool original = !bot && Net()->IsCampaignPlayMode() && it != run.players.end() &&
                              it->second.first_race == race && AuthoredRace(avatar, &authored) == race;
        avatar.ApplyNetworkCharacter(original ? authored : desired.character);
    }
    return true;
}
int SurvivalShopSeconds() {
    if (Anytime()) return 0;
    const int index = Net()->ModeSetting("progression_timer");
    if (index == 0) return -1;
    return index > 0 && index < 6 ? timers[index] : 0;
}
bool LoopChosen() { return run.final && run.loop && Enabled(); }
void CloseSurvivalUpgrades() {
    if (!Net()->IsHosting() || !Net()->IsSurvivalMode()) return;
    FinishRemoteRestores();
    run.open = false;
    RequeueExhaustedHands();
    run.deadline_ms = 0;
    run.ready.clear();
    Publish();
}
// Timed shop closure leaves hands intact. A wipe ends the whole run,
// including choices that would otherwise be dealt over the scoreboard.
void FinishSurvivalUpgrades() {
    if (!Net()->IsHosting() || !Net()->IsSurvivalMode()) return;
    for (auto& row : run.players) {
        row.second.reward_hands.clear();
        row.second.levels.pending = 0;
    }
    for (auto& row : run.teams) row.second.levels.pending = 0;
    CloseSurvivalUpgrades();
}
int EarnedLevels(ID id) {
    if (!Levels()) return 0;
    if (SharedXP()) {
        const auto* seat = Seat(id);
        if (!seat) return 0;
        const auto found = run.teams.find(ShopTeam(*seat));
        return found == run.teams.end() ? 0 : found->second.levels.level;
    }
    const auto found = run.players.find(id);
    return found == run.players.end() ? 0 : found->second.levels.level;
}
Build GetBuild(ID id) {
    const auto found = run.players.find(id);
    Build b = found == run.players.end() ? Build{} : found->second.build;
    const auto* player = Seat(id);
    if (player && player->is_bot) {
        b.ai = std::max(b.ai, Net()->LobbyBotStartingRank(id));
    } else if (player) {
        const auto team = run.teams.find(ShopTeam(*player));
        if (team != run.teams.end()) {
            for (const auto& stat : shop_stats) b.*stat.rank += team->second.*stat.rank;
            b.luck = std::min(b.luck, kMaxRank);
        }
    }
    return b;
}
float AttackMultiplier(int attacker, bool flesh) {
    if (attacker < 0) return 1.0f;
    PlayerState seat;
    if (!Net()->TryGetPlayerState(seat, attacker)) return 1.0f;
    return DamageMultiplier(SessionMods::StatRank(seat.player_id, "damage")) * float(1.0 + kLevelGain * EarnedLevels(seat.player_id));
}
void SetSavedProfileRun(const std::string& run_id) {
    run.profile_run_id = run_id;
}
void NewSession(bool keep_slot_handicaps) {
    campaign_anchor = Json::Value();
    Run fresh;
    fresh.profile_run_id = LocalProfiles::NewID();
    pending_restores.clear();
    if (keep_slot_handicaps) {
        for (const auto& entry : run.players)
            if (entry.second.handicap) fresh.players[entry.first].handicap = true;
    }
    run = std::move(fresh);
    restore_sales = false;
    spawns.clear();
    last_action.clear();
    next_action = 0;
    dirty = false;
    next_sample = next_send = 0;
    stats_cache.clear();
}
void ForgetPlayer(ID id) {
    if (!Net()->IsHosting() || Net()->LobbyMigrationBusy()) return;
    for (auto it = pending_restores.begin(); it != pending_restores.end();) {
        if (it->first == id || it->second.buyer == id) it = pending_restores.erase(it);
        else ++it;
    }
    for (auto& entry : run.players) for (int slot = 0; slot < 4; ++slot) {
        const auto& assignment = entry.second.build.weapons[slot];
        if (!assignment.category.empty() && (entry.first == id || assignment.purchase == id))
            AssignWeapon(entry.first, slot, "");
    }
    const auto lost = run.players.find(id);
    if (lost != run.players.end() && SharedChoices()) {
        for (const auto& hand : lost->second.reward_hands)
            if (hand.second.team) ++run.teams[hand.second.team].levels.pending;
    }
    run.players.erase(id);
    run.xp_scales.erase(id);
    stats_cache.erase(id);
    run.ready.erase(id);
    last_action.erase(id);
    for (auto& player : run.players)
        if (player.second.build.owner == id) player.second.build.owner = invalid;
    dirty = true;
}
void ResetAttempt() {
    run.profile_event.clear();
    if (!Net()->IsHosting() || !Enabled()) return;
    if (Campaign() && !campaign_anchor.isNull()) {
        const unsigned generation = run.reward_generation;
        Restore(campaign_anchor);
        run.reward_generation = std::max(generation, run.reward_generation);
        stats_cache.clear();
    } else if (Arena() && run.round_completed) {
        // The remote owner's last hit report can arrive during the winner camera.
        CommitPooledCoins();
    } else {
        for (auto& p : run.players) p.second.wallet.Discard();
        for (auto& t : run.teams) t.second.wallet.Discard();
    }
    spawns.clear();
    run.round_completed = run.match_completed = false;
    ++run.attempt;
    dirty = true;
}
void NewWorld() {
    campaign_anchor = Json::Value();
    pending_restores.clear();
    spawns.clear();
    stats_cache.clear();
    run.xp_scales.clear();
    next_sample = 0;
    if (!Net()->IsHosting()) return;
    run.open = run.final = run.loop = false;
    run.checkpoints.clear();
    run.sold_authored.clear();
    restore_sales = false;
    run.survival_clears.clear();
    run.survival_battery = run.arena_spend = 0;
    run.deadline_ms = 0;
    run.ready.clear();
    ResetAttempt();
    if (Enabled() && Campaign()) campaign_anchor = Snapshot();
}
void Checkpoint(int checkpoint, int source) {
    if (!Enabled() || !Net()->IsHosting()) return;
    if (checkpoint != 0) {
        if (!Net()->IsCampaignPlayMode() || checkpoint < 0 || checkpoint > 4096 || source < -1) return;
        auto& last = run.checkpoints[source];
        if (checkpoint <= last) return;
        last = checkpoint;
        {
            std::vector<const PlayerState*> recipients;
            for (const auto& row : Net()->online_session->player_states) {
                const auto& seat = row.second;
                if (seat.is_bot || seat.connected) recipients.push_back(&seat);
            }
            RewardRecipients(recipients, Rule("checkpoint_xp"), false, "checkpoint");
        }
    }
    CommitPooledCoins();
    if (Campaign()) campaign_anchor = Snapshot();
}
static void PayWin(const std::vector<int>& winners, bool match, int spent = 0) {
    std::set<int> winning_avatars(winners.begin(), winners.end());
    std::vector<const PlayerState*> recipients;
    for (const auto& row : Net()->online_session->player_states) {
        const auto& seat = row.second;
        if ((seat.is_bot || seat.connected) && winning_avatars.count(seat.object_id)) recipients.push_back(&seat);
    }
    RewardRecipients(recipients, ClearReward(Rule(match ? "match_win_xp" : "round_win_xp"), spent), true, match ? "match" : "round");
}
static void RecordProfileClear(LocalProfiles::ClearKind kind, const std::string& event, const std::vector<int>* winners) {
    if (event == run.profile_event || run.profile_completion == UINT32_MAX) return;
    if (run.profile_run_id.empty()) run.profile_run_id = LocalProfiles::NewID();
    run.profile_event = event;
    LocalProfiles::Award(kind, run.profile_run_id, ++run.profile_completion, winners);
    dirty = true;
}
void ArenaWin(const std::vector<int>& winners, bool match, const std::vector<int>* participants) {
    if (Net()->IsHosting() && Arena() && match && !winners.empty())
        RecordProfileClear(LocalProfiles::ClearKind::ArenaMatch, "arena_match", &winners);
    if (!Enabled() || !Net()->IsHosting() || !Arena()) return;
    bool& completed = match ? run.match_completed : run.round_completed;
    if (completed) return;
    completed = true;
    dirty = true;
    int spent = 0;
    if (match) {
        spent = run.arena_spend;
        run.arena_spend = 0;
    } else {
        run.CompleteRound();
        CommitPooledCoins();
        if (participants) {
            for (int id : *participants)
                spent += std::min(DirectorSpend(Actor(id)), INT_MAX - spent);
        }
        run.arena_spend += std::min(spent, INT_MAX - run.arena_spend);
    }
    PayWin(winners, match, spent);
}
void SurvivalClear(int battery, int wave, const std::vector<int>& winners, int spent) {
    if (Net()->IsHosting() && Net()->IsSurvivalMode() && battery > 0 && wave == 0 && !winners.empty())
        RecordProfileClear(LocalProfiles::ClearKind::SurvivalBattery, "battery_" + std::to_string(battery), &winners);
    if (!Enabled() || !Net()->IsHosting() || !Net()->IsSurvivalMode() || winners.empty() || battery < 1 ||
        battery < run.survival_battery || wave < 0 || wave > 8192) return;
    if (battery > run.survival_battery) {
        run.survival_clears.clear();
        run.survival_battery = battery;
        for (auto& row : run.teams) row.second.battery_cost = 0;
    }
    if (run.survival_clears.count({0, 0})) return;
    const bool match = wave == 0;
    // Each team reports independently, and waves can finish out of order.
    const bool new_wave = !match && std::none_of(run.survival_clears.begin(), run.survival_clears.end(),
                                                 [wave](const std::pair<int, int>& clear) { return clear.second == wave; });
    const std::set<int> winning(winners.begin(), winners.end());
    std::map<int, std::vector<const PlayerState*>> teams;
    for (const auto& entry : Net()->online_session->player_states) {
        const auto& seat = entry.second;
        if ((seat.connected || seat.is_bot) && winning.count(seat.object_id)) teams[ShopTeam(seat)].push_back(&seat);
    }
    bool paid = false;
    for (const auto& team : teams) {
        if (!run.survival_clears.insert({team.first, wave}).second) continue;
        auto& account = run.teams[team.first];
        if (!match) account.battery_cost += std::min(std::max(0, spent), INT_MAX - account.battery_cost);
        if (Shared()) account.wallet.Commit();
        for (const auto* seat : team.second)
            if (Wallet* wallet = PersonalCoinWallet(*seat)) wallet->Commit();
        const double base = Rule(match ? "match_win_xp" : "round_win_xp");
        RewardRecipients(team.second, ClearReward(base, match ? account.battery_cost : spent), true, match ? "match" : "round");
        paid = true;
    }
    if (!paid) return;
    if (new_wave) run.CompleteRound();
    if (match) run.survival_clears.insert({0, 0});
    dirty = true;
}

// The mode tracks elapsed simulation time and queues deletion. Settle each
// weapon once on the host, rechecking ownership at the point of expiration.
bool RecycleSurvivalWeapon(int id, int team, int holder) {
    if (!Net()->IsHosting() || !Net()->IsSurvivalMode()) return false;
    auto* scene = Engine::Instance()->GetSceneGraph();
    auto* obj = scene && scene->DoesObjectWithIdExist(id) ? scene->GetObjectFromID(id) : nullptr;
    if (!obj || obj->GetType() != _item_object) return false;
    auto& item = *static_cast<ItemObject*>(obj);
    auto* params = item.GetScriptParams();
    if (ShopIssued(item) || !params->HasParam("Survival Weapon") || params->HasParam("Survival Recycled") ||
        item.HeldByWhom() != holder) return false;
    PlayerState owner;
    if (holder >= 0 && !Net()->TryGetPlayerState(owner, holder)) return false;
    params->ASSetInt("Survival Recycled", 1);
    if (holder >= 0) {
        team = ShopTeam(owner);
        if (auto* actor = Actor(holder)) {
            actor->NetworkDetachItem(id);
            actor->Execute("NotifyItemDetach(" + std::to_string(id) + ");");
            item.SetParent(nullptr);
            Net()->Send<OnlineMessages::AttachToMessage>(holder, id, 0, false, false, nullptr, vec3(1), 0, true);
        }
    }
    const auto* category = WeaponCategories::ForItem(item.obj_file);
    if (!Enabled()) return true;
    const Income grant("sale");
    if (!grant.active()) return true;
    const double value = category ? HeldSalePrice(WeaponPrice(*category)) : Rule("bounty_rabbit");
    auto recipients = holder >= 0 && !owner.is_bot ? std::vector<ID>{owner.player_id} : Members(team);
    if (recipients.empty()) recipients = Members(team, true);
    PaySale(grant, recipients, value);
    return true;
}

// Called from Survival's confirmed elimination path, independent of who
// landed the killing blow and of the optional XP award for a kill.
void SurvivalBossChest(int team_id, int milestone) {
    if (!Net()->IsHosting() || !Enabled() || !BossChests() || team_id <= 0 || milestone <= 0) return;
    auto& team = run.teams[team_id];
    if (milestone <= team.last_boss) return;
    team.last_boss = milestone;
    team.chest = Json::Value(Json::arrayValue);
    dirty = true;

    // Freeze this chest's recipients before a recruit changes the roster.
    const auto roster = Members(team_id, true);
    const bool shared = SharedChoices();
    std::map<ID, int> counts;
    int largest = 0;
    auto award = [&](ID id) {
        const auto* seat = Seat(id);
        if (!Participating(seat)) return false;
        auto pool = RewardPool(*seat);
        // Chests grant upgrades. Healing is a separate, asynchronous action
        // requiring an injury and confirmation from the avatar's controller.
        pool.erase(std::remove_if(pool.begin(), pool.end(), [](const Offer& o) {
                       return o.id == "restore_health";
                   }),
                   pool.end());
        auto order = RewardOrder(pool, ChoiceLuck(*seat), true);
        if (order.empty()) return false;
        const auto& offer = pool[order.front()];
        const ID viewer = shared ? invalid : ResolveChooser(*seat);
        if (!GrantOffer(*seat, offer)) return false;
        Json::Value row;
        row["player"] = id;
        row["label"] = offer.label;
        row["rarity"] = std::min(4, offer.rarity);
        team.chest.append(row);
        largest = std::max(largest, ++counts[viewer]);
        return true;
    };
    for (ID id : roster) {
        const auto* seat = Seat(id);
        if (!Participating(seat)) continue;
        const int size = BossChestSize(ChoiceLuck(*seat), std::uniform_int_distribution<unsigned>(0, 9999)(RewardRandom()));
        for (int draw = 0; draw < size; ++draw) {
            if (!shared) {
                if (!award(id)) break;
                continue;
            }
            const auto next = std::upper_bound(roster.begin(), roster.end(), team.last_chest_recipient);
            bool granted = false;
            for (size_t k = 0; k < roster.size(); ++k) {
                ID target = roster[(next - roster.begin() + k) % roster.size()];
                if (award(target)) {
                    team.last_chest_recipient = target;
                    granted = true;
                    break;
                }
            }
            if (!granted) break;
        }
        if (shared) break;
    }
    RequeueExhaustedHands();
    team.chest_until = OnlineClockMs() + 6000. * ((largest + 4) / 5);
    stats_cache.clear();
}

static void ChestNotice(const PlayerState& buyer, Json::Value& view) {
    const auto found = run.teams.find(ShopTeam(buyer));
    if (found == run.teams.end() || found->second.chest.empty()) return;
    const auto& team = found->second;
    const double left = team.chest_until - OnlineClockMs();
    if (left <= 0) return;
    const bool shared = SharedChoices();
    Json::Value items(Json::arrayValue);
    for (const auto& row : team.chest) {
        const ID id = row["player"].asUInt();
        const auto actor = run.players.find(id);
        if (actor == run.players.end() || (!shared && !HandlesChoice(buyer.player_id, id, actor->second))) continue;
        Json::Value card = row;
        const auto* subject = Seat(id);
        if (subject && buyer.player_id != id) card["recipient"] = subject->playername;
        items.append(card);
    }
    if (items.empty()) return;
    int page = std::max(0, int((items.size() + 4) / 5) - int(std::ceil(left / 6000.)));
    for (unsigned i = page * 5; i < items.size() && i < unsigned(page + 1) * 5; ++i)
        view["boss_chest"].append(items[i]);
    view["boss_chest_count"] = items.size();
}

void CompetitiveDeath(ID) {
    // Level choices are made during play and never open an intermission.
}
void CompetitiveRespawn(int avatar) { spawns.erase(avatar); }
void CompetitiveRound(const std::vector<int>& winners, bool final, const std::vector<int>& match_winners) {
    if (!Enabled() || !Net()->IsHosting() || !Net()->IsCompetitive()) return;
    run.CompleteRound();
    CommitPooledCoins();
    PayWin(winners, false);
    if (final) PayWin(match_winners, true);
}
void BeginCompetitiveRoundShop() {}
bool CompetitiveIntermissionOpen() { return Net()->IsCompetitive() && ShopOpen(); }

void CampaignComplete() {
    if (Net()->IsHosting() && !Net()->LobbyWaiting() && Net()->IsCampaignPlayMode())
        RecordProfileClear(LocalProfiles::ClearKind::CampaignLevel, "campaign_level", nullptr);
}
bool BeginShop(bool final) {
    if (!Enabled() || !Net()->IsHosting() || Net()->LobbyWaiting()) return false;
    if (run.open) return true;
    if (!Arena() && !Net()->IsSurvivalMode() && Net()->IsCampaignPlayMode()) run.CompleteRound();
    if (!Net()->IsSurvivalMode() && !Net()->IsCompetitive()) Checkpoint();
    if (SceneGraph* graph = Engine::Instance()->GetSceneGraph()) SampleXPScales(graph);
    if (!Net()->IsCompetitive() && !Net()->ModeSetting("progression_shop_heal"))
        for (const auto& seat : Net()->GetPlayerStates()) Net()->ProgressionRestoreHealth(seat.player_id, 1.0f);
    if (PaidShop()) TrainBots();
    run.purchase_serial = 0;
    run.purchase_key.clear();
    run.purchase_label.clear();
    ++run.shop_generation;
    run.open = (PaidShop() && !Anytime()) || final;
    run.final = final;
    run.loop = false;
    run.ready.clear();
    last_action.clear();
    if (!run.open) {
        Publish();
        return false;
    }
    int humans = 0;
    for (const auto& entry : Net()->online_session->player_states) {
        if (!entry.second.is_bot && Participating(&entry.second)) {
            ++humans;
            if (!PaidShop() && !Net()->IsLobbyHost(entry.first)) run.ready.insert(entry.first);
        }
    }
    int index = Net()->ModeSetting("progression_timer");
    // Survival's director counts in gameplay time and closes the shop at deployment.
    int seconds = !Net()->IsSurvivalMode() && humans > 1 && index >= 0 && index < 6 ? timers[index] : 0;
    run.deadline_ms = seconds ? OnlineClockMs() + 1000.0 * seconds : 0;
    Publish();
    return true;
}
static void FinishShop() {
    run.open = false;
    RequeueExhaustedHands();
    run.deadline_ms = 0;
    if (!Net()->IsCompetitive()) spawns.clear(); // Arena reuses the same object IDs for the next match.
    ++run.attempt;
    Publish();
}
void Update() {
    if (!Net()->IsHosting() || !Net()->online_session || Net()->LobbyWaiting() || !Enabled()) return;
    FinishRemoteRestores();
    if (Net()->host_started_level && Engine::Instance()->IsLevelLoaded()) PresentLevels();
    if (restore_sales && Net()->host_started_level && Net()->SendingRemovePackages() && Engine::Instance()->IsLevelLoaded()) {
        SceneGraph* scene = Engine::Instance()->GetSceneGraph();
        for (const auto& sale : run.sold_authored) {
            const int id = Net()->GetObjectID(sale.first);
            const std::string expected = OnlineUtility::IsSafeAssetPath(sale.second) ? sale.second : WeaponCategories::OldItemPath(sale.second);
            auto* item = scene->DoesObjectWithIdExist(id) ? scene->GetObjectFromID(id) : nullptr;
            if (item && item->GetType() == _item_object && !item->exclude_from_save && item->obj_file == expected)
                scene->map_editor->DeleteID(id);
        }
        restore_sales = false;
    }
    const double now = OnlineClockMs();
    if (run.open) {
        bool waiting = false;
        const bool paid = PaidShop();
        const bool expired = !Net()->IsSurvivalMode() && run.deadline_ms > 0 && now >= run.deadline_ms;
        for (const auto& row : Net()->online_session->player_states) {
            const auto& seat = row.second;
            if (seat.is_bot || !Participating(&seat) || (Shared() && !Net()->IsLobbyHost(row.first))) continue;
            if (!Shared() && Net()->IsSurvivalMode() && !Alive(seat)) continue;
            if (!run.ready.count(row.first) && (paid || (run.final && Net()->IsLobbyHost(row.first)))) waiting = true;
        }
        if (!waiting || expired) FinishShop();
    } else if (now >= next_sample && Net()->host_started_level && Engine::Instance()->IsLevelLoaded()) {
        next_sample = now + 350;
        SceneGraph* graph = Engine::Instance()->GetSceneGraph();
        if (graph) {
            std::set<int> present;
            for (auto* object : graph->movement_objects_) {
                auto* actor = static_cast<MovementObject*>(object);
                if (actor->enabled_ && actor->as_context) {
                    Observe(actor);
                    present.insert(actor->GetID());
                }
            }
            for (auto it = spawns.begin(); it != spawns.end();) {
                if (!present.count(it->first)) it = spawns.erase(it); else ++it;
            }
            SampleXPScales(graph);
        }
    }
    if (dirty && now >= next_send) Publish();
}
void ReportHit(int victim, int attacker, float damage, bool defeat) {
    if (!Enabled() || run.open || !std::isfinite(damage) || !Net()->IsLocalAvatar(victim)) return;
    if (!defeat && (damage <= 0 || (!Net()->ModeSetting("progression_loss_damage") && !Income("damage").active()))) return;
    if (Net()->IsHosting()) {
        ApplyHit(Actor(victim), Actor(attacker), damage, defeat);
    } else if (Net()->IsClient()) {
        Json::Value message;
        message["action"] = "progress_hit";
        message["run"] = run.profile_run_id;
        message["attempt"] = run.attempt;
        message["victim"] = Net()->GetOriginalID(victim);
        message["attacker"] = Net()->GetOriginalID(attacker);
        message["damage"] = damage;
        message["defeat"] = defeat;
        Net()->Send<OnlineMessages::LobbyControl>(Json::FastWriter().write(message));
    }
}
void ReportRecovery(int victim) {
    PlayerState seat;
    if (!Enabled() || run.open || !Net()->IsLocalAvatar(victim) || !Net()->TryGetPlayerState(seat, victim)) return;
    if (Net()->IsHosting()) {
        spawns.erase(victim);
    } else if (Net()->IsClient()) {
        Json::Value message;
        message["action"] = "progress_recover";
        message["run"] = run.profile_run_id;
        message["attempt"] = run.attempt;
        message["victim"] = Net()->GetOriginalID(victim);
        Net()->Send<OnlineMessages::LobbyControl>(Json::FastWriter().write(message));
    }
}
bool ReceiveEvent(uint8_t peer, const Json::Value& m) {
    if (!Enabled() || !Net()->IsHosting() || Net()->LobbyWaiting() || run.open || !m["attempt"].isUInt() ||
        m["run"] != run.profile_run_id || m["attempt"].asUInt() != run.attempt || !m["victim"].isInt()) return false;
    const int victim = Net()->GetObjectID(m["victim"].asInt());
    if (Net()->GetAvatarOwner(victim) != peer) return false;
    if (m["action"].asString() == "progress_recover") {
        PlayerState seat;
        if (!Net()->TryGetPlayerState(seat, victim)) return false;
        spawns.erase(victim);
        return true;
    }
    if (!m["attacker"].isInt() || !m["damage"].isNumeric() || !m["defeat"].isBool()) return false;
    const float damage = m["damage"].asFloat();
    if (!std::isfinite(damage) || damage < 0 || damage > 1.001f) return false;
    ApplyHit(Actor(victim), Actor(Net()->GetObjectID(m["attacker"].asInt())), damage, m["defeat"].asBool());
    return true;
}
static void EquipmentView(Json::Value& v, const PlayerState* subject, bool editable) {
    const auto& account = run.players[subject->player_id];
    v["equip_target"] = subject->player_id;
    const int highest = HighestRace(*subject);
    const int owned = OwnedRaces(*subject);
    const int equipped = account.equipped_race < 0 ? highest : account.equipped_race;
    v["races"] = Json::Value(Json::arrayValue);
    for (int tier = 0; tier <= highest; ++tier) {
        if (!(owned & (1 << tier))) continue;
        Json::Value option;
        option["id"] = races[tier].species;
        option["name"] = races[tier].name;
        v["races"].append(option);
    }
    if (equipped >= 0) v["equipped_race"] = races[equipped].species;
    for (const auto& weapon : WeaponCategories::Catalog())
        v["owned_" + weapon.id] = account.weapons.count(weapon.id) != 0;
    const auto* main = FirstCategory(account.build, false);
    const auto* off = FirstCategory(account.build, true);
    v["main_category"] = main ? main->category : "";
    v["offhand_category"] = off ? off->category : "";
    v["dagger_variant"] = off ? std::max(0, WeaponCategories::ToLegacy(off->category)) : 0;
    v["big_weapon"] = main ? std::max(0, WeaponCategories::ToLegacy(main->category)) : 0;
    v["dagger"] = off != nullptr;
    v["can_equip"] = editable;
    static const char* const slots[] = {"Left hand", "Right hand", "Left belt", "Right belt"};
    const WeaponInventory inventory(Engine::Instance()->GetSceneGraph(), Actor(subject->object_id));
    v["inventory"] = Json::Value(Json::arrayValue);
    const auto available = editable && CanCarryShopWeapons(*subject) ? AvailableWeapons(*subject) : std::map<std::string, ID>{};
    for (int slot = 0; slot < 4; ++slot) {
        const auto held = Carried(*subject, inventory, slot);
        Json::Value row;
        row["slot"] = slots[slot];
        row["assigned"] = account.build.weapons[slot].category;
        row["choices"] = Json::Value(Json::arrayValue);
        for (const auto& entry : available) {
            const auto* category = WeaponCategories::Find(entry.first);
            if (category && category->shop && category->id != account.build.weapons[slot].category && AssignmentFits(account.build, slot, *category))
                row["choices"].append(category->id);
        }
        row["item"] = held.item ? static_cast<int>(Net()->GetOriginalID(held.item->GetID())) : -1;
        if (held.catalog) {
            row["label"] = held.skin->label;
            if (!held.key.empty()) {
                row["price"] = HeldSalePrice(WeaponPrice(*held.catalog));
                row["sell_key"] = held.key;
            } else if (ShopIssued(*held.item)) row["purchased"] = true;
        } else if (auto* grip = inventory.SupportingGrip(slot)) {
            const WeaponCategories::Skin* skin = nullptr;
            WeaponCategories::ForItem(grip->obj_file, &skin);
            row["support_item"] = Net()->GetOriginalID(grip->GetID());
            row["label"] = (skin ? skin->label : grip->item_ref()->GetLabel()) + " (supporting grip)";
        } else if (held.item) {
            const auto& path = held.item->obj_file;
            row["label"] = path.substr(path.find_last_of('/') + 1);
        }
        v["inventory"].append(row);
    }
}
Json::Value View(ID actor, ID target, bool browsing) {
    Json::Value v;
    const auto* buyer = Seat(actor);
    v["enabled"] = Enabled() && Participating(buyer) && !Net()->LobbyWaiting();
    if (!v["enabled"].asBool()) return v;
    const bool manual = browsing && CanBrowseShop(actor);
    const bool showing = manual || run.open;
    v["browsing"] = manual;
    v["shop_open"] = showing && (!Shared() || Net()->IsLobbyHost(actor));
    v["shop_enabled"] = PaidShop();
    if (Net()->IsSurvivalMode()) ChestNotice(*buyer, v);
    v["xp_enabled"] = Levels();
    if (Levels()) {
        const int team = ShopTeam(*buyer);
        const auto& party = run.teams[team];
        const auto& account = run.players[actor];
        const auto& bar = SharedXP() ? party.levels : account.levels;
        v["level"] = bar.level + 1;
        v["level_xp"] = bar.xp / 1000.;
        v["level_target"] = LevelProgress::Target(bar.level, Participants(team), CurrentLevelPace()) / 1000.;
        v["level_queue"] = SharedChoices() ? party.levels.pending : account.levels.pending;
        v["shared_choices"] = SharedChoices();
    }
    if (showing) {
        const Income sale("sale");
        v["sales_enabled"] = sale.active();
        v["sale_units"] = !sale.extra.empty() ? " reward" : sale.coins ? (sale.xp ? " coins + XP" : " coins")
                                                                       : " XP";
        v["ready"] = run.ready.count(actor) != 0;
        v["can_force_finish"] = run.open && Net()->IsLobbyHost(actor);
        v["can_sell_floor"] = sale.active() && PaidShop() && Net()->IsHosting() && Net()->IsLobbyHost(actor);
        if (v["can_sell_floor"].asBool()) {
            const auto sale = FloorTrash();
            v["floor_sale_price"] = sale.price;
            v["floor_sale_count"] = sale.count;
        }
        v["seconds_left"] = SecondsLeft();
        v["final"] = run.final;
        v["loop"] = run.loop;
        v["can_loop"] = run.final && Net()->IsLobbyHost(actor);
    }
    const auto* subject = showing ? Seat(target) : buyer;
    if (!CanTarget(*buyer,subject)) subject = buyer;
    const auto& payer = Shared() ? *subject : *buyer;
    auto& w = Balance(payer);
    v["held"] = w.held;
    v["pooled"] = w.pooled;
    v["commit_amount"] = w.commit_amount;
    v["commit_serial"] = w.commit_serial;
    const auto scale = run.xp_scales.find(actor);
    if (scale != run.xp_scales.end()) v["xp_scale"] = scale->second;
    v["stats"] = PlayerStats(*subject);
    auto card_view = [&](const Offer& offer, bool free) {
        Json::Value card;
        if (offer.armor_material) card["armor_material"] = offer.armor_material;
        card["id"] = offer.id; card["label"] = offer.label; card["description"] = offer.description;
        card["rarity"] = std::min(4, offer.rarity);
        card["cost"] = offer.cost;
        if (offer.tier_total) {
            card["tier_owned"] = offer.tier_owned;
            card["tier_total"] = offer.tier_total;
        }
        if (offer.full_cost) {
            card["full_cost"] = offer.full_cost;
            card["heal_quote"] = offer.heal_quote;
            card["heal_fraction"] = offer.heal_quote ? offer.cost / offer.heal_quote : 0.0;
        }
        card["available"] = free || (offer.recipient != invalid && (!offer.full_cost || offer.cost > 0) &&
                                     Spendable(payer) >= offer.cost);
        return card;
    };
    unsigned hand = 0;
    v["reward_cards"] = Json::Value(Json::arrayValue);
    ID recipient = invalid;
    for (const auto& offer : RewardCards(*buyer, hand, &recipient))
        v["reward_cards"].append(card_view(offer, true));
    if (hand) {
        const auto* recipient_seat = Seat(recipient);
        if (SharedChoices() || recipient != actor) v["level_recipient"] = recipient_seat->playername;
        v["level_recipient_id"] = recipient;
        if (SharedChoices())
            v["level_queue"] = run.teams[ShopTeam(*recipient_seat)].levels.pending;
        else {
            int queued = 0;
            for (const auto& row : run.players)
                if (HandlesChoice(actor, row.first, row.second)) queued += row.second.levels.pending;
            v["level_queue"] = queued;
        }
    }
    v["reward_pending"] = hand != 0;
    v["reward_generation"] = hand;
    if (!showing) return v;
    v["shared"] = Shared();
    v["purchase_serial"] = run.purchase_serial;
    v["purchase_key"] = run.purchase_key;
    v["purchase_label"] = run.purchase_label;
    v["can_buy"] = PaidShop() && (!Shared() || Net()->IsLobbyHost(actor));
    if (v["can_buy"].asBool() && ShopHealingEnabled()) {
        const int ceiling = HealCeiling(run.completed_rounds);
        double total = 0;
        for (ID id : HealingTeam(payer)) total += HealPrice(id, ceiling);
        v["heal_all_price"] = std::min(total, std::max(0., Spendable(payer)));
    }
    if (run.restrict_upgrades) v["map_unlock_count"] = static_cast<Json::UInt>(run.map_upgrades.size());
    v["targets"] = Json::Value(Json::arrayValue);
    for (const auto& entry : Net()->online_session->player_states) {
        const auto id = entry.first;
        const auto& p = entry.second;
        Json::Value row;
        row["id"] = id; row["name"] = p.playername; row["bot"] = p.is_bot;
        if (CanTarget(*buyer,&p)) v["targets"].append(row);
    }
    EquipmentView(v, subject, CanTarget(*buyer,subject));
    auto roster = HealingTeam(*buyer);
    if (Shared() && Net()->IsLobbyHost(actor)) {
        for (const auto& entry : Net()->online_session->player_states)
            if (CanTarget(*buyer,&entry.second) && std::find(roster.begin(),roster.end(),entry.first) == roster.end())
                roster.push_back(entry.first);
    }
    for (ID id : roster) {
        const auto* member = Seat(id);
        Json::Value equipment;
        EquipmentView(equipment, member, CanTarget(*buyer, member));
        if (Shared()) for (ID ally : Members(ShopTeam(*member),true))
            for (const auto& weapon : run.players[ally].weapons) equipment["owned_"+weapon] = true;
        equipment["name"] = member->playername + (member->is_bot ? " (bot)" : "");
        if (v.isMember("heal_all_price")) {
            equipment["heal_funds"] = Spendable(Shared() ? *member : *buyer);
            equipment["heal_quote"] = HealPrice(id, HealCeiling(run.completed_rounds));
            equipment["heal_max"] = HealCeiling(run.completed_rounds);
        }
        v["equipment"].append(equipment);
    }
    v["cards"] = Json::Value(Json::arrayValue);
    if (v["can_buy"].asBool()) for (const auto& offer : Catalog(payer,*subject))
        v["cards"].append(card_view(offer, false));
    if (Shared() && actor == target && v["can_buy"].asBool()) {
        std::set<int> shown_teams{ShopTeam(*buyer)};
        for (ID id : roster) {
            if (id == actor) continue;
            const auto& member = *Seat(id);
            const int team = ShopTeam(member);
            const bool team_catalog = (!member.is_bot || Members(team).empty()) && shown_teams.insert(team).second;
            if (!team_catalog) continue;
            for (const auto& offer : Catalog(member,member)) {
                if (offer.id == "restore_health") continue;
                auto card = card_view(offer,false);
                card["label"] = member.playername + " / " + offer.label;
                card["available"] = offer.recipient != invalid && Spendable(member) >= offer.cost;
                card["shop_target"] = id;
                v["cards"].append(card);
            }
        }
    }
    return v;
}
bool ReceiveAction(ID actor, const Json::Value& m) {
    const auto* buyer = Seat(actor);
    if (!Enabled() || Net()->LobbyWaiting() || !Net()->IsHosting() || !Participating(buyer) || buyer->is_bot ||
        m["run"] != run.profile_run_id || !m["generation"].isUInt() || !m["seq"].isUInt() ||
        !m["command"].isString() || !m["key"].isString() || !m["target"].isUInt()) return false;
    const auto action = m["command"].asString(), key = m["key"].asString();
    const ID target = m["target"].asUInt();
    if (action == "reward") {
        if (run.open || target != actor || (SharedChoices() && !Net()->IsLobbyHost(actor))) return false;
        unsigned hand;
        ID owner = invalid;
        const auto rewards = RewardCards(*buyer, hand, &owner);
        if (!hand || m["generation"].asUInt() != hand) return false;
        const auto offer = std::find_if(rewards.begin(), rewards.end(), [&](const Offer& o) { return o.id == key; });
        if (offer == rewards.end() || !ClaimReward(*buyer, *offer, hand, owner)) return false;
        if (PaidShop()) run.ready.erase(actor);
        PresentLevels();
        Publish();
        return true;
    }
    if (!run.open && (!CanBrowseShop(actor) || action == "ready" || action == "loop" || action == "force_finish")) return false;
    if (m["generation"].asUInt() != run.shop_generation || m["seq"].asUInt() <= last_action[actor]) return false;
    if (Shared() && !Net()->IsLobbyHost(actor)) return false;
    last_action[actor] = m["seq"].asUInt();
    if (action == "force_finish") {
        if (!Net()->IsLobbyHost(actor)) return false;
        FinishRemoteRestores();
        FinishShop();
        return true;
    }
    const auto* subject = Seat(target);
    const bool may_buy = !Shared() || Net()->IsLobbyHost(actor);
    if (action == "ready") {
        if (run.ready.count(actor)) run.ready.erase(actor); else run.ready.insert(actor);
    }
    else if (action == "loop" && run.final && Net()->IsLobbyHost(actor) && (key == "yes" || key == "no")) run.loop = key == "yes";
    else if (!PaidShop()) return false;
    else if (action == "heal_member" || (action == "buy" && key == "heal_all")) {
        const bool shared_member = Shared() && subject && CanTarget(*buyer,subject) && action == "heal_member";
        const auto& payer = shared_member ? *subject : *buyer;
        const auto team = HealingTeam(payer);
        if (!may_buy || !ShopHealingEnabled() ||
            std::find(team.begin(),team.end(),target) == team.end()) return false;
        if (!HealMembers(payer,team,action == "heal_member" ? target : invalid)) return false;
    }
    else if (!CanTarget(*buyer,subject)) return false;
    else if (action == "buy" && may_buy) {
        const auto& payer = Shared() ? *subject : *buyer;
        if (!Buy(payer,*subject,key)) return false;
    } else if (action == "drop" && may_buy) {
        if (!DropCarried(*subject, key)) return false;
    } else if (action == "sell" && may_buy) {
        if (!Sell(Shared() ? *subject : *buyer, *subject, key)) return false;
    } else if (action == "sell_floor") {
        if (!Net()->IsLobbyHost(actor) || !SellFloorTrash(*buyer)) return false;
    } else if (action == "equip_race" && (target == actor || ((subject->is_bot || Shared()) && may_buy))) {
        auto& account = run.players[target];
        const int highest = HighestRace(*subject);
        int tier = 0;
        while (tier <= highest && key != races[tier].species) ++tier;
        if (tier > highest || !(OwnedRaces(*subject) & (1 << tier))) return false;
        account.equipped_race = tier == highest ? -1 : tier;
    } else if (action == "equip_slot" && (target == actor || ((subject->is_bot || Shared()) && may_buy))) {
        if (key.size() < 3 || key[0] < '0' || key[0] > '3' || key[1] != ':') return false;
        const int slot = key[0] - '0';
        const std::string category = key.substr(2);
        auto& build = run.players[target].build;
        if (category == "none") AssignWeapon(target, slot, "");
        else {
            const auto* weapon = WeaponCategories::Find(category);
            if (!weapon || !weapon->shop || !CanCarryShopWeapons(*subject) || !AssignmentFits(build, slot, *weapon)) return false;
            if (build.weapons[slot].category == category) return true;
            const ID copy = AvailableCopy(*subject, category);
            if (copy == invalid) return false;
            AssignWeapon(target, slot, category, copy);
        }
    } else if (action == "equip" && (target == actor || ((subject->is_bot || Shared()) && may_buy))) {
        // Older callers select one main weapon and toggle one dagger. Collapse
        // that group only; the socket API can assign several categories at once.
        const auto& build = run.players[target].build;
        const auto* weapon = WeaponCategories::Find(key);
        if (key != "none" && (!weapon || !weapon->shop || !CanCarryShopWeapons(*subject))) return false;
        const bool offhand = weapon && weapon->offhand;
        Build remaining = build;
        std::vector<int> group;
        int previous = -1;
        for (int i = 0; i < 4; ++i) {
            const auto& slot = build.weapons[i];
            auto* selected = WeaponCategories::Find(slot.category);
            if (!selected || selected->offhand != offhand) continue;
            if (slot.category == key) previous = i;
            remaining.weapons[i] = {};
            group.push_back(i);
        }
        if (!weapon || (offhand && previous >= 0)) {
            for (int i : group) AssignWeapon(target, i, "");
        } else {
            const int slot = previous >= 0 ? previous : AutomaticSocket(*subject, remaining, *weapon);
            if (slot < 0) return false;
            ID copy = previous >= 0 ? build.weapons[previous].purchase : AvailableCopy(*subject, key);
            if (copy == invalid && Shared()) {
                for (ID member : Members(ShopTeam(*subject), true)) {
                    const auto& assignments = run.players[member].build.weapons;
                    for (int i = 0; i < 4; ++i) if (assignments[i].category == key) {
                        copy = assignments[i].purchase;
                        AssignWeapon(member, i, "");
                        break;
                    }
                    if (copy != invalid) break;
                }
            }
            if (copy == invalid) return false;
            for (int i : group) if (i != previous) AssignWeapon(target, i, "");
            if (previous < 0) AssignWeapon(target, slot, key, copy);
        }
    } else return false;
    if (action != "ready") run.ready.erase(actor);
    Publish();
    return true;
}
bool Act(ID actor, ID target, const std::string& action, const std::string& key, unsigned expected_reward_generation) {
    const auto* owner = Seat(actor);
    if (!Enabled() || Net()->LobbyWaiting() || !Participating(owner) || owner->peer_id != Net()->LocalPeerID() || owner->is_bot) return false;
    if ((action == "force_finish" || action == "sell_floor") && !Net()->IsLobbyHost(actor)) return false;
    unsigned generation = run.shop_generation;
    if (action == "reward") {
        if (run.open || target != actor || (SharedChoices() && !Net()->IsLobbyHost(actor))) return false;
        RewardCards(*owner, generation);
        if (!generation || (expected_reward_generation && generation != expected_reward_generation)) return false;
    } else if (run.open ? (Shared() && !Net()->IsLobbyHost(actor)) : (!CanBrowseShop(actor) || action == "ready" || action == "loop" || action == "force_finish"))
        return false;
    Json::Value m;
    m["action"] = "progress_action"; m["command"] = action; m["key"] = key;
    m["actor"] = actor; m["target"] = target; m["generation"] = generation;
    m["run"] = run.profile_run_id;
    m["seq"] = ++next_action;
    if (Net()->IsHosting()) return ReceiveAction(actor,m);
    Net()->Send<OnlineMessages::LobbyControl>(Json::FastWriter().write(m));
    return true;
}
namespace {
bool ReadInt(const Json::Value& v, int min, int max, int& result) {
    if (!v.isInt() || v.asInt() < min || v.asInt() > max) return false;
    result = v.asInt(); return true;
}
bool ReadRewardOrder(const Json::Value& order, std::vector<std::string>& keys) {
    // All weapons plus stats, recovery, armor, race, recruit and ally training.
    if (!order.isArray() || order.size() > 4096) return false;
    std::set<std::string> unique, categories;
    for (const auto& key : order) {
        if (!key.isString() || key.asString().empty() || key.asString().size() > 96 ||
            !unique.insert(key.asString()).second) return false;
        std::string category = WeaponCategories::OldPurchase(key.asString());
        if (category == "bone_damage" || category == "flesh_damage") category = "damage";
        if (category == "health") category = "bone_health";
        if (categories.insert(category).second) keys.push_back(category);
    }
    return true;
}
bool ReadCombatRanks(const Json::Value& row, StatRanks& ranks) {
    if (row.isMember("bone_health"))
        return ReadInt(row["bone_health"],0,kMaxRank,ranks.bone_health) && ReadInt(row["flesh_health"],0,kMaxRank,ranks.flesh_health) &&
               ReadInt(row["damage"],0,kMaxRank,ranks.damage);
    if (!ReadInt(row["health"],0,kMaxRank,ranks.bone_health)) return false;
    ranks.flesh_health = ranks.bone_health;
    if (!row.isMember("bone_damage")) return ReadInt(row["damage"],0,kMaxRank,ranks.damage);
    int bone, flesh;
    if (!ReadInt(row["bone_damage"],0,kMaxRank,bone) || !ReadInt(row["flesh_damage"],0,kMaxRank,flesh)) return false;
    ranks.damage = std::max(bone,flesh);
    return true;
}
}  // namespace
static void WriteLevels(Json::Value& row, const LevelProgress& bar) {
    row["earned_levels"] = bar.level;
    row["pending_levels"] = bar.pending;
    row["level_xp_milli"] = Json::Int64(bar.xp);
}
static bool ReadLevels(const Json::Value& row, LevelProgress& bar) {
    if (!ReadInt(row.get("earned_levels", 0), 0, kMaxLevel, bar.level) ||
        !ReadInt(row.get("pending_levels", 0), 0, bar.level, bar.pending)) return false;
    const auto xp = row.get("level_xp_milli", 0);
    if (!xp.isInt64()) return false;
    bar.xp = xp.asInt64();
    return bar.xp >= 0 && bar.xp < LevelProgress::Target(bar.level, LobbyAuthority::kMaxSlots);
}

Json::Value Snapshot(bool include_purchase_notice) {
    if (Net()->IsHosting()) FinishRemoteRestores();
    Json::Value j;
    j["checkpoints"] = Json::Value(Json::arrayValue);
    for (const auto& mark : run.checkpoints) {
        Json::Value row;
        row["source"] = mark.first;
        row["step"] = mark.second;
        j["checkpoints"].append(row);
    }
    for (const auto& sale : run.sold_authored) {
        Json::Value row;
        row["item"] = sale.first;
        row["weapon"] = sale.second;
        j["sold_map_weapons"].append(row);
    }
    j["v"] = 6;
    j["shop"] = run.shop_generation;
    j["attempt"] = run.attempt;
    j["profile_run"] = run.profile_run_id;
    j["profile_event"] = run.profile_event;
    j["profile_completion"] = run.profile_completion;
    if (run.restrict_upgrades) {
        j["map_upgrades"] = Json::Value(Json::arrayValue);
        for (const auto& key : run.map_upgrades) j["map_upgrades"].append(key);
    }
    if (include_purchase_notice && run.open && run.purchase_serial) {
        j["purchase_serial"] = run.purchase_serial;
        j["purchase_key"] = run.purchase_key;
        j["purchase_label"] = run.purchase_label;
    }
    j["completed_rounds"] = run.completed_rounds;
    j["reward_generation"] = run.reward_generation;
    j["round_completed"] = run.round_completed; j["match_completed"] = run.match_completed;
    if (run.arena_spend) j["arena_spend"] = run.arena_spend;
    if (run.survival_battery > 0) {
        j["survival_battery"] = run.survival_battery;
        j["survival_clears"] = Json::Value(Json::arrayValue);
        for (const auto& clear : run.survival_clears) {
            Json::Value row;
            row["team"] = clear.first; row["wave"] = clear.second;
            j["survival_clears"].append(row);
        }
    }
    j["open"] = run.open; j["final"] = run.final; j["loop"] = run.loop;
    j["ms_left"] = run.deadline_ms > 0 ? std::max(0., run.deadline_ms-OnlineClockMs()) : -1.;
    j["ready"] = Json::Value(Json::arrayValue);
    for (auto id : run.ready) j["ready"].append(id);
    j["xp_scales"] = Json::Value(Json::arrayValue);
    for (const auto& entry : run.xp_scales) {
        Json::Value row = entry.second;
        row["player"] = entry.first;
        j["xp_scales"].append(row);
    }
    j["players"] = Json::Value(Json::arrayValue);
    for (const auto& p : run.players) {
        const auto& a = p.second; const auto& b = a.build;
        Json::Value r;
        r["id"] = p.first; r["w"] = WriteWallet(a.wallet);
        WriteLevels(r, a.levels);
        if (a.handicap) r["handicap"] = true;
        if (a.race >= 0) r["race"] = a.race;
        if (a.unlocked_races) r["unlocked_races"] = a.unlocked_races;
        if (a.first_race >= 0) r["first_race"] = a.first_race;
        if (a.equipped_race >= 0) r["equipped_race"] = a.equipped_race;
        for (const auto& hand : a.reward_hands) {
            Json::Value saved;
            saved["generation"] = hand.first;
            saved["choices"] = hand.second.choices;
            if (hand.second.team) saved["team"] = hand.second.team;
            for (const auto& key : hand.second.order) saved["order"].append(key);
            r["reward_hands"].append(saved);
        }
        r["bone_health"] = b.bone_health; r["flesh_health"] = b.flesh_health; r["damage"] = b.damage; r["speed"] = b.speed;
        r["throw_distance"] = b.throw_distance; r["throw_speed"] = b.throw_speed;
        r["fall_resistance"] = b.fall_resistance;
        r["stealth_passive"] = b.stealth_passive; r["stealth_active"] = b.stealth_active;
        r["luck"] = b.luck;
        for (int tier : b.armor) r["armor"].append(tier);
        uint64_t mask = 0;
        for (const auto& category : a.weapons) {
            const int old = WeaponCategories::ToLegacy(category);
            if (old >= 0) mask |= uint64_t{1} << old;
            else r["extra_weapons"].append(category);
        }
        r["weapons"] = Json::UInt64(mask);
        const auto* main = FirstCategory(b, false);
        const auto* off = FirstCategory(b, true);
        r["big"] = main ? std::max(0, WeaponCategories::ToLegacy(main->category)) : 0;
        r["dagger_variant"] = off ? std::max(0, WeaponCategories::ToLegacy(off->category)) : 0;
        r["dagger"] = off != nullptr;
        for (const auto& slot : b.weapons) {
            Json::Value selection;
            if (!slot.category.empty()) {
                selection["category"] = slot.category;
                selection["purchase"] = slot.purchase;
            }
            r["assigned_weapons"].append(selection);
        }
        r["ai"] = b.ai; r["trained"] = b.trained; r["recruited"] = b.recruited; r["owner"] = b.owner;
        j["players"].append(r);
    }
    j["teams"] = Json::Value(Json::arrayValue);
    for (const auto& row : run.teams) {
        const auto& t = row.second;
        Json::Value r;
        r["team"] = row.first; r["w"] = WriteWallet(t.wallet);
        WriteLevels(r, t.levels);
        r["level_recipient"] = t.last_level_recipient;
        r["battery_cost"] = t.battery_cost;
        if (t.last_boss > 0) {
            r["last_boss"] = t.last_boss;
            r["chest_recipient"] = t.last_chest_recipient;
            if (include_purchase_notice && t.chest_until > OnlineClockMs()) {
                r["chest"] = t.chest;
                r["chest_ms"] = std::max(0., t.chest_until - OnlineClockMs());
            }
        }
        r["recipient"] = t.last_recipient; r["recruits"] = t.recruits;
        r["bone_health"] = t.bone_health; r["flesh_health"] = t.flesh_health; r["damage"] = t.damage; r["speed"] = t.speed;
        r["throw_distance"] = t.throw_distance; r["throw_speed"] = t.throw_speed;
        r["fall_resistance"] = t.fall_resistance;
        r["stealth_passive"] = t.stealth_passive; r["stealth_active"] = t.stealth_active;
        r["luck"] = t.luck;
        j["teams"].append(r);
    }
    return j;
}
bool Restore(const Json::Value& j, bool validate_only) {
    if (!j.isObject() || !j["v"].isInt() || j["v"].asInt() < 1 || j["v"].asInt() > 6 ||
        !j["players"].isArray() || j["players"].size() > 8192 || !j["teams"].isArray() || j["teams"].size() > 8192 ||
        !j["ready"].isArray() || j["ready"].size() > 8192 || !j["shop"].isUInt() || !j["attempt"].isUInt() ||
        !j["open"].isBool() || !j["final"].isBool() || !j["loop"].isBool() || !j["ms_left"].isNumeric()) return false;
    Run next;
    if (j.isMember("purchase_serial")) {
        if (!j["purchase_serial"].isUInt() || !j["purchase_key"].isString() || !j["purchase_label"].isString()) return false;
        next.purchase_serial = j["purchase_serial"].asUInt();
        next.purchase_key = j["purchase_key"].asString();
        next.purchase_label = j["purchase_label"].asString();
    }
    if (j.isMember("map_upgrades")) {
        const auto& keys = j["map_upgrades"];
        if (!keys.isArray() || keys.size() > 8192) return false;
        for (const auto& key : keys) {
            if (!key.isString()) return false;
            const auto id = key.asString();
            if (id.empty() || id.size() > 80 || id.find_first_not_of("abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789._-:") != std::string::npos ||
                !next.map_upgrades.insert(id).second) return false;
        }
        next.restrict_upgrades = true;
        if (next.map_upgrades.count("ai:4")) next.map_upgrades.insert("ai:insane");
        if (next.map_upgrades.erase("bone_damage")) next.map_upgrades.insert("damage");
        if (next.map_upgrades.erase("flesh_damage")) next.map_upgrades.insert("damage");
        if (next.map_upgrades.erase("health")) {
            next.map_upgrades.insert("bone_health");
            next.map_upgrades.insert("flesh_health");
        }
    }
    if (j.isMember("profile_run")) {
        if (!j["profile_run"].isString() || j["profile_run"].asString().size() > 96 ||
            !j["profile_event"].isString() || j["profile_event"].asString().size() > 96 || !j["profile_completion"].isUInt()) return false;
        next.profile_run_id = j["profile_run"].asString();
        next.profile_event = j["profile_event"].asString();
        next.profile_completion = j["profile_completion"].asUInt();
    }
    if (!ReadInt(j.get("arena_spend", 0), 0, INT_MAX, next.arena_spend)) return false;
    if (j.isMember("survival_battery") || j.isMember("survival_clears")) {
        const auto& waves = j["survival_clears"];
        if (!j["survival_battery"].isInt() || j["survival_battery"].asInt() < 1 || !waves.isArray() || waves.size() > 8193) return false;
        next.survival_battery = j["survival_battery"].asInt();
        for (const auto& clear : waves) {
            if (!clear.isObject() || !clear["team"].isInt() || clear["team"].asInt() < 0 ||
                !clear["wave"].isInt() || clear["wave"].asInt() < 0 || clear["wave"].asInt() > 8192 ||
                !next.survival_clears.emplace(clear["team"].asInt(), clear["wave"].asInt()).second) return false;
        }
    }
    if (j.isMember("checkpoints")) {
        const auto& marks = j["checkpoints"];
        if (!marks.isArray() || marks.size() > 8192) return false;
        for (const auto& mark : marks) {
            int step;
            if (!mark.isObject() || !mark["source"].isInt() || mark["source"].asInt() < -1 ||
                !ReadInt(mark["step"], 1, 4096, step) || !next.checkpoints.emplace(mark["source"].asInt(), step).second) return false;
        }
    }
    next.shop_generation = j["shop"].asUInt(); next.attempt = j["attempt"].asUInt();
    // Older saves counted completed levels/matches/batteries, but not individual rounds.
    if (j.isMember("completed_rounds") && !j["completed_rounds"].isUInt()) return false;
    next.completed_rounds = j.get("completed_rounds", next.shop_generation).asUInt();
    const bool legacy_rewards = j["v"].asInt() < 3;
    if (legacy_rewards) next.reward_generation = next.shop_generation;
    else {
        if (!j["reward_generation"].isUInt() || !j["round_completed"].isBool() || !j["match_completed"].isBool()) return false;
        next.reward_generation = j["reward_generation"].asUInt();
        next.round_completed = j["round_completed"].asBool();
        next.match_completed = j["match_completed"].asBool();
    }
    next.open = j["open"].asBool(); next.final = j["final"].asBool(); next.loop = j["loop"].asBool();
    if (j.isMember("rolls_only") && !j["rolls_only"].isBool()) return false;
    double left = j["ms_left"].asDouble();
    if (!std::isfinite(left) || left < -1 || left > 120001) return false;
    if (left >= 0) next.deadline_ms = OnlineClockMs() + left;
    for (const auto& seat : j["ready"]) { if (!seat.isUInt()) return false; next.ready.insert(seat.asUInt()); }
    if (j.isMember("xp_scales")) {
        const auto& scales = j["xp_scales"];
        if (!scales.isArray() || scales.size() > 8192) return false;
        for (const auto& row : scales) {
            if (!row.isObject() || !row["player"].isUInt() || row["player"].asUInt() == invalid ||
                !row["world_remaining"].isNumeric() || !row["encounter_expected"].isNumeric()) return false;
            const double world = row["world_remaining"].asDouble(), encounter = row["encounter_expected"].asDouble();
            if (!std::isfinite(world) || !std::isfinite(encounter) || world < 0 || encounter < 0 ||
                !row["encounter_label"].isString() ||
                row["encounter_label"].asString().size() > 128 || next.xp_scales.count(row["player"].asUInt())) return false;
            auto& scale = next.xp_scales[row["player"].asUInt()];
            scale = row;
            scale.removeMember("player");
        }
    }
    for (const auto& r : j["players"]) {
        if (!r.isObject() || !r["id"].isUInt() || !r["weapons"].isUInt64() || r["weapons"].asUInt64() >= (uint64_t{1} << WeaponCategories::kLegacyCount) ||
            !r["dagger"].isBool() || !r["trained"].isBool() || !r["recruited"].isBool() || !r["owner"].isUInt() ||
            !r["armor"].isArray() || r["armor"].size()!=9) return false;
        auto& a = next.players[r["id"].asUInt()]; auto& b = a.build;
        if (!ReadLevels(r, a.levels)) return false;
        if (r.isMember("handicap") && !r["handicap"].isBool()) return false;
        a.handicap = r.get("handicap", false).asBool();
        if (!ReadInt(r.get("race", -1), -1, 4, a.race)) return false;
        if (r.isMember("first_race") && !ReadInt(r["first_race"], 0, a.race, a.first_race)) return false;
        if (r.isMember("unlocked_races")) {
            if (a.first_race < 0 || !ReadInt(r["unlocked_races"], 1, (2 << a.race) - 1, a.unlocked_races) ||
                !(a.unlocked_races & (1 << a.first_race)) || !(a.unlocked_races & (1 << a.race))) return false;
        }
        if (r.isMember("equipped_race") && (a.first_race < 0 ||
            !ReadInt(r["equipped_race"], a.unlocked_races ? 0 : a.first_race, a.race, a.equipped_race) ||
            (a.unlocked_races && !(a.unlocked_races & (1 << a.equipped_race))))) return false;
        if (legacy_rewards && r.isMember("free_rewards")) {
            // Older versions offered one hand per shop. Keep a pending choice
            // when resuming an old save and leave already-claimed hands empty.
            std::vector<std::string> keys;
            if (!next.open || !next.shop_generation || !ReadRewardOrder(r["free_rewards"], keys)) return false;
            if (!keys.empty()) a.reward_hands.emplace(next.shop_generation, RewardHand{std::move(keys), 0});
        } else if (!legacy_rewards && r.isMember("reward_hands")) {
            if (!r["reward_hands"].isArray() || r["reward_hands"].size() > next.reward_generation) return false;
            for (const auto& hand : r["reward_hands"]) {
                if (!hand.isObject() || !hand["generation"].isUInt()) return false;
                const unsigned generation = hand["generation"].asUInt();
                std::vector<std::string> keys;
                if (!generation || generation > next.reward_generation || !ReadRewardOrder(hand["order"], keys) ||
                    keys.empty()) return false;
                int team = 0, choices = 4;
                if (!ReadInt(hand.get("team", 0), 0, LobbyAuthority::kMaxSlots, team) ||
                    !ReadInt(hand.get("choices", 4), 1, 4, choices) ||
                    !a.reward_hands.emplace(generation, RewardHand{std::move(keys), team, choices}).second) return false;
            }
        }
        int old_main, old_offhand;
        if (!ReadWallet(r["w"], a.wallet) || !ReadCombatRanks(r, b) || !ReadInt(r["speed"], 0, kMaxRank, b.speed) ||
            !ReadInt(r.get("throw_distance", 0), 0, kMaxRank, b.throw_distance) ||
            !ReadInt(r.get("throw_speed", 0), 0, kMaxRank, b.throw_speed) ||
            !ReadInt(r.get("fall_resistance", 0), 0, kMaxRank, b.fall_resistance) ||
            !ReadInt(r.get("stealth_passive", 0), 0, kMaxRank, b.stealth_passive) ||
            !ReadInt(r.get("stealth_active", 0), 0, kMaxRank, b.stealth_active) ||
            !ReadInt(r.get("luck", 0), 0, kMaxRank, b.luck) ||
            !ReadInt(r.get("dagger_variant", 0), 0, WeaponCategories::kLegacyCount - 1, old_offhand) ||
            !ReadInt(r["big"], 0, WeaponCategories::kLegacyCount - 1, old_main) || !ReadInt(r["ai"], 0, j["v"].asInt() < 5 ? 3 : kScalingRank, b.ai)) return false;
        if (j["v"].asInt() < 5 && b.ai == 3) b.ai = kScalingRank;
        for (unsigned i = 0; i < b.armor.size(); ++i) {
            int value;
            if (!ReadInt(r["armor"][i], 0, j["v"].asInt() == 1 ? ArmorProtection::Dog : ArmorProtection::Grey, value)) return false;
            b.armor[i] = ArmorProtection::RestoredShopMaterial(i, value, j["v"].asInt() == 1);
        }
        for (int bit = 0; bit < WeaponCategories::kLegacyCount; ++bit)
            if (r["weapons"].asUInt64() & (uint64_t{1} << bit)) a.weapons.insert(WeaponCategories::FromLegacy(bit));
        if (r.isMember("extra_weapons")) {
            const auto& extra = r["extra_weapons"];
            if (!extra.isArray() || extra.size() > 4096) return false;
            for (const auto& category : extra) {
                if (!category.isString() || category.asString().empty() || category.asString().size() > 80) return false;
                a.weapons.insert(category.asString());
            }
        }
        if (r.isMember("assigned_weapons")) {
            const auto& slots = r["assigned_weapons"];
            if (!slots.isArray() || slots.size() != 4) return false;
            for (unsigned i = 0; i < 4; ++i) {
                const auto& slot = slots[i];
                if (slot.isNull()) continue;
                if (!slot.isObject() || !slot["category"].isString() || slot["category"].asString().empty() ||
                    slot["category"].asString().size() > 80 || !slot["purchase"].isUInt()) return false;
                b.weapons[i] = {slot["category"].asString(), slot["purchase"].asUInt()};
            }
        } else {
            if ((r.isMember("main_category") && !r["main_category"].isString()) ||
                (r.isMember("offhand_category") && !r["offhand_category"].isString())) return false;
            std::string main = r.get("main_category", old_main ? WeaponCategories::FromLegacy(old_main) : "").asString();
            std::string off = r.get("offhand_category", r["dagger"].asBool() ? WeaponCategories::FromLegacy(old_offhand) : "").asString();
            for (const auto& id : {main, off}) {
                if (id.empty()) continue;
                if (!a.weapons.count(id)) return false;
                const auto* cat = WeaponCategories::Find(id);
                int slot = id == off ? 3 : cat && cat->can_sheathe ? 2 : 1;
                b.weapons[slot] = {id, r["id"].asUInt()};
            }
        }
        b.trained = r["trained"].asBool();
        b.recruited = r["recruited"].asBool(); b.owner = r["owner"].asUInt();
    }
    std::set<std::pair<ID, std::string>> used_weapons;
    for (const auto& entry : next.players) for (const auto& assignment : entry.second.build.weapons) {
        if (assignment.category.empty()) continue;
        auto source = next.players.find(assignment.purchase);
        if (source == next.players.end() || !source->second.weapons.count(assignment.category) ||
            !used_weapons.emplace(assignment.purchase, assignment.category).second) return false;
    }
    for (const auto& r : j["teams"]) {
        if (!r.isObject() || !r["team"].isInt() || r["team"].asInt() < 1 ||
            !r["recipient"].isUInt()) return false;
        auto& t = next.teams[r["team"].asInt()];
        if (!ReadWallet(r["w"],t.wallet) || !ReadInt(r["recruits"],0,100000,t.recruits) ||
            !ReadCombatRanks(r,t) ||
            !ReadInt(r["speed"],0,kMaxRank,t.speed) ||
            !ReadInt(r.get("throw_distance",0),0,kMaxRank,t.throw_distance) ||
            !ReadInt(r.get("throw_speed",0),0,kMaxRank,t.throw_speed) ||
            !ReadInt(r.get("fall_resistance",0),0,kMaxRank,t.fall_resistance)) return false;
        if (!ReadInt(r.get("stealth_passive",0),0,kMaxRank,t.stealth_passive) ||
            !ReadInt(r.get("stealth_active",0),0,kMaxRank,t.stealth_active) ||
            !ReadInt(r.get("luck",0),0,kMaxRank,t.luck)) return false;
        if (!ReadLevels(r, t.levels) || !ReadInt(r.get("battery_cost", 0), 0, INT_MAX, t.battery_cost) ||
            !r.get("level_recipient", invalid).isUInt()) return false;
        t.last_level_recipient = r.get("level_recipient", invalid).asUInt();
        if (!ReadInt(r.get("last_boss", 0), 0, INT_MAX, t.last_boss) ||
            !r.get("chest_recipient", invalid).isUInt()) return false;
        t.last_chest_recipient = r.get("chest_recipient", invalid).asUInt();
        if (r.isMember("chest")) {
            if (!t.last_boss || !r["chest"].isArray() || r["chest"].size() > LobbyAuthority::kMaxSlots * 5 ||
                !r["chest_ms"].isNumeric()) return false;
            double remaining = r["chest_ms"].asDouble();
            if (!std::isfinite(remaining) || remaining < 0 || remaining > 6000. * LobbyAuthority::kMaxSlots) return false;
            for (const auto& item : r["chest"]) {
                if (!item["player"].isUInt() || !item["label"].isString() || item["label"].asString().size() > 192 ||
                    !item["rarity"].isUInt() || item["rarity"].asUInt() > 4) return false;
            }
            t.chest = r["chest"];
            t.chest_until = OnlineClockMs() + remaining;
        }
        t.last_recipient = r["recipient"].asUInt();
    }
    if (j.isMember("sold_map_weapons")) {
        const auto& sales = j["sold_map_weapons"];
        if (!sales.isArray() || sales.size() > 65536) return false;
        for (const auto& sale : sales) {
            if (!sale.isObject() || !sale["item"].isInt() || sale["item"].asInt() < 0 ||
                !sale["weapon"].isString() || (!OnlineUtility::IsSafeAssetPath(sale["weapon"].asString()) &&
                WeaponCategories::OldItemPath(sale["weapon"].asString()).empty()) ||
                !next.sold_authored.emplace(sale["item"].asInt(),sale["weapon"].asString()).second) return false;
        }
    }
    if (next.open && j.get("rolls_only", false).asBool()) {
        next.open = next.final;
        if (!next.open) {
            next.ready.clear();
            next.deadline_ms = 0;
        }
    }
    if (!validate_only) {
        pending_restores.clear();
        run = std::move(next);
        stats_cache.clear();
        if (Net()->IsHosting() && Campaign() && &j != &campaign_anchor) campaign_anchor = j;
        restore_sales = !run.sold_authored.empty();
    }
    return true;
}
}
