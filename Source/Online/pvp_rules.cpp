// Runtime trait layers are owned by the host. Only transitions and late-join
// refreshes cross the wire. Every peer resolves the same validated rules.
#include <Online/pvp_settings.h>
#include <Online/online.h>
#include <Online/match_score.h>
#include <Online/weapon_categories.h>
#include <Editors/map_editor.h>
#include <Main/scenegraph.h>
#include <Objects/itemobject.h>
#include <Objects/movementobject.h>
#include <Internal/timer.h>
#include <JSON/json.h>
#include <limits>
#include <map>
#include <random>
#include <sstream>
extern Timer game_timer;

namespace PvPRules {
namespace {
using std::string;
struct Layers {
    std::vector<string> roles;
    float respawn_until = 0, power_until = 0;
    string power;
};
struct Runtime {
    std::map<int, Layers> actors;  // common avatar IDs
    std::map<PlayerID, int> betrayals;
    std::map<int, float> powerup_pads;
    float next_pickup = 0;
    bool dirty = false, filtered = false;
    float refresh = 0;
} run;
Online* Net() { return Online::Instance(); }
int Common(int actor) { return Net()->GetOriginalID(actor); }
float Now() { return game_timer.game_time; }

// Only the host consumes pickups. Disable the actual map marker on all
// peers so a late joiner also sees the current cooldown.
void UpdatePickups(SceneGraph& graph) {
    if (run.powerup_pads.empty() || Now() < run.next_pickup) return;
    run.next_pickup = Now() + .08f;
    for (auto& pad : run.powerup_pads) {
        if (Now() < pad.second || !graph.DoesObjectWithIdExist(pad.first)) continue;
        auto* marker = graph.GetObjectFromID(pad.first);
        if (marker->GetType() != _hotspot_object) continue;
        auto* params = marker->GetScriptParams();
        if (!params->HasParam("PvP powerup")) continue;
        if (pad.second > 0) {
            pad.second = 0;
            marker->SetEnabled(true);
            Net()->Send<OnlineMessages::SetObjectEnabledMessage>(marker->GetID(), true);
        }
        if (!marker->enabled_) continue;
        const float radius = std::min(20.f, std::max(.5f, params->ASGetFloat("Pickup radius")));
        const int type = params->ASGetInt("PvP powerup");
        const string power = type == 1 ? "haste" : type == 2 ? "guard"
                                                             : "custom";
        if (Rule(power + "_duration") <= 0) continue;
        for (const auto& seat : Net()->GetPlayerStates()) {
            if (!MatchScore::CompetitiveSeatAlive(seat.player_id)) continue;
            auto* body = static_cast<MovementObject*>(graph.GetObjectFromID(seat.object_id));
            if (!body || distance_squared(body->position, marker->GetTranslation()) > radius * radius) continue;
            Powerup(seat.object_id, power);
            marker->SetEnabled(false);
            Net()->Send<OnlineMessages::SetObjectEnabledMessage>(marker->GetID(), false);
            pad.second = Now() + std::min(86400.f, std::max(1.f, params->ASGetFloat("Recharge seconds")));
            break;
        }
    }
}

void FilterMapWeapons(SceneGraph& graph) {
    int filter = Rule("map_weapons");
    if (!filter) return;
    std::vector<string> pool;
    const auto& cats = WeaponCategories::Catalog();
    for (int i = 1; i <= int(cats.size()); ++i)
        if (cats[i - 1].shop && !Weapon(i).empty() && (filter == 1 || filter == i + 1 || (filter < 0 && -filter != i)))
            pool.push_back(Weapon(i));
    if (pool.empty()) return;
    std::vector<ItemObject*> items;
    for (auto* o : graph.item_objects_) {
        auto* item = static_cast<ItemObject*>(o);
        if (item->obj_file == "Data/Items/heavenly_blade.xml" || !item->enabled_ || item->IsHeld() || item->StuckInWhom() >= 0 || item->created_on_the_fly) continue;
        auto* cat = WeaponCategories::ForItem(item->obj_file);
        if (!cat || !cat->shop || (filter < 0 && cat != &cats[-filter - 1])) continue;
        items.push_back(item);
    }
    std::mt19937 rng(std::random_device{}());
    std::uniform_int_distribution<size_t> pick(0, pool.size() - 1);
    for (auto* old : items) {
        const string& path = pool[pick(rng)];
        if (old->obj_file == path) continue;
        int id = graph.map_editor->CreateObject(path);
        if (id < 0 || !graph.DoesObjectWithIdExist(id)) continue;
        auto* object = graph.GetObjectFromID(id);
        object->SetTranslation(old->GetTranslation());
        object->SetRotation(old->GetRotation());
        Net()->Send<OnlineMessages::CreateEntity>(path, old->GetTranslation(), id);
        graph.map_editor->RemoveObject(old, &graph);
    }
}
}  // namespace

void Reset() { run = Runtime{}; }
void Forget(int actor) {
    if (run.actors.erase(Common(actor))) run.dirty = true;
}

// Match cards use stable lobby slot IDs. World-object IDs are only stable
// across loads for authored objects, including the powerup pads.
Json::Value SaveTimers() {
    Json::Value data(Json::objectValue);
    auto& actors = data["actors"] = Json::Value(Json::objectValue);
    for (const auto& seat : Net()->GetPlayerStates()) {
        const auto* slot = Net()->GetLobbySlot(seat.player_id);
        const auto found = run.actors.find(Common(seat.object_id));
        if (!slot || found == run.actors.end()) continue;
        const auto& state = found->second;
        auto& row = actors[slot->uid];
        row["spawn"] = std::max(0.f, state.respawn_until - Now());
        row["duration"] = std::max(0.f, state.power_until - Now());
        row["power"] = state.power;
        row["betrayals"] = run.betrayals[seat.player_id];
    }
    auto& pads = data["pads"] = Json::Value(Json::arrayValue);
    for (auto pad : run.powerup_pads) {
        if (pad.second <= Now()) continue;
        Json::Value row;
        row.append(pad.first);
        row.append(pad.second - Now());
        pads.append(row);
    }
    return data;
}

bool ValidTimers(const Json::Value& data) {
    if (data.isNull()) return true;
    auto seconds = [](const Json::Value& n) {
        return n.isNumeric() && n.asDouble() >= 0 && n.asDouble() <= 86400;
    };
    if (!data.isObject() || !data["actors"].isObject() || !data["pads"].isArray() ||
        data["actors"].size() > 4096 || data["pads"].size() > 4096) return false;
    for (const auto& row : data["actors"]) {
        if (!row.isObject() || !seconds(row["spawn"]) || !seconds(row["duration"]) ||
            !row["betrayals"].isUInt() || row["betrayals"].asUInt() > 100000 ||
            !row["power"].isString()) return false;
        const auto& power = row["power"].asString();
        if (!power.empty() && power != "guard" && power != "haste" && power != "custom") return false;
    }
    for (const auto& row : data["pads"])
        if (!row.isArray() || row.size() != 2 || !row[0].isInt() || !seconds(row[1])) return false;
    return true;
}

void RestoreTimers(const Json::Value& data) {
    if (data.isNull()) return;
    for (const auto& seat : Net()->GetPlayerStates()) {
        const auto* slot = Net()->GetLobbySlot(seat.player_id);
        if (!slot || seat.object_id < 0 || !data["actors"].isMember(slot->uid)) continue;
        const auto& row = data["actors"][slot->uid];
        auto& state = run.actors[Common(seat.object_id)];
        state.respawn_until = Now() + row["spawn"].asFloat();
        state.power_until = Now() + row["duration"].asFloat();
        state.power = row["power"].asString();
        run.betrayals[seat.player_id] = row["betrayals"].asUInt();
    }
    for (const auto& row : data["pads"])
        run.powerup_pads[row[0].asInt()] = Now() + row[1].asFloat();
    run.dirty = true;
}

void Respawn(int actor) {
    if (!Net()->IsHosting() || actor < 0) return;
    auto& state = run.actors[Common(actor)];
    state.respawn_until = Now() + Rule("spawn_duration");
    state.power_until = 0;
    state.power.clear();
    run.dirty = true;
}

void Powerup(int actor, const string& type) {
    if (!Active() || !Net()->IsHosting() || actor < 0 || (type != "custom" && type != "haste" && type != "guard")) return;
    auto& state = run.actors[Common(actor)];
    state.power = type;
    state.power_until = Now() + Rule(type + "_duration");
    run.dirty = true;
}

void SetRoles(int actor, const string& names) {
    if (!Net()->IsHosting() || actor < 0) return;
    auto& state = run.actors[Common(actor)];
    std::istringstream input(names);
    std::vector<string> roles;
    string role;
    while (std::getline(input, role, ','))
        if (!role.empty()) roles.push_back(role);
    if (state.roles != roles) {
        state.roles.swap(roles);
        run.dirty = true;
    }
}

int Trait(int actor, const string& key) {
    if (!Active()) return 0;
    int result = Rule("base." + key);
    auto found = run.actors.find(Common(actor));
    static const Layers empty;
    const auto& state = found == run.actors.end() ? empty : found->second;
    auto layer = [&](const string& name) {
        const string suffix = name + "." + key;
        if (!Find("pvp." + Net()->LobbyMode() + "." + suffix)) return;
        int value = Rule(suffix);
        if (value != std::numeric_limits<int>::min()) result = value;
    };
    if (Now() < state.respawn_until) layer("respawn");
    bool last = false;
    for (const auto& role : state.roles) {
        if (role == "last")
            last = true;
        else
            layer(role);
    }
    // Team conversion policy overrides faction defaults. A last survivor can
    // still be protected even on a team that normally surrenders members.
    if (Net()->LobbyMode() == "infection" && (key == "convertible" || key == "convert")) {
        int team = Net()->AssignedModeTeam(actor);
        PlayerState player;
        if (team <= 0 && Net()->TryGetPlayerState(player, actor)) team = player.team;
        if (team > 0) {
            int policy = Net()->ModeSetting("og-online-deathmatch." + key + "@" + std::to_string(team));
            if (policy) result = policy - 1;
        }
    }
    if (last) layer("last");
    if (Now() < state.power_until) layer(state.power);
    return result;
}

void Betrayal(int actor) {
    PlayerState p;
    if (!Rule("boot") || !Net()->IsHosting() || !Net()->TryGetPlayerState(p, actor) || p.is_bot ||
        p.peer_id == Net()->LocalPeerID() || ++run.betrayals[p.player_id] != 3) return;
    for (const auto& peer : Net()->GetPeers())
        if (peer.peer_id == p.peer_id)
            Net()->CloseConnection(peer.conn_id, ConnectionClosedReason::DISCONNECTED);
}

void Update(SceneGraph* graph) {
    if (!graph || !Net()->IsHosting() || Net()->LobbyWaiting()) return;
    if (!run.filtered && graph->map_editor && MatchScore::CompetitiveRoundLive()) {
        run.filtered = true;
        FilterMapWeapons(*graph);
        for (auto* marker : graph->GetObjectsOfType(_hotspot_object)) {
            if (!marker->GetScriptParams()->HasParam("PvP powerup")) continue;
            if (run.powerup_pads[marker->GetID()] > Now()) {
                marker->SetEnabled(false);
                Net()->Send<OnlineMessages::SetObjectEnabledMessage>(marker->GetID(), false);
            }
        }
    }
    if (MatchScore::CompetitiveRoundLive()) UpdatePickups(*graph);
    if (!run.dirty && Now() < run.refresh) return;
    run.refresh = Now() + 2;
    run.dirty = false;
    Json::Value msg;
    msg["action"] = "pvp_traits";
    msg["actors"] = Json::Value(Json::arrayValue);
    for (const auto& p : Net()->GetPlayerStates()) {
        if (p.object_id < 0) continue;
        int id = Common(p.object_id);
        auto it = run.actors.find(id);
        if (it == run.actors.end()) continue;
        auto& state = it->second;
        Json::Value row;
        row["id"] = id;
        row["spawn"] = std::max(0.f, state.respawn_until - Now());
        row["duration"] = std::max(0.f, state.power_until - Now());
        row["power"] = state.power;
        for (const auto& role : state.roles) row["roles"].append(role);
        msg["actors"].append(row);
    }
    Net()->Send<OnlineMessages::LobbyControl>(Json::FastWriter().write(msg));
}

void Receive(const Json::Value& rows) {
    if (!rows.isArray()) return;
    std::map<int, Layers> next;
    for (const auto& row : rows) {
        if (!row.isObject() || !row["id"].isInt() || !row["spawn"].isNumeric() ||
            !row["duration"].isNumeric() || !row["power"].isString()) return;
        auto& state = next[row["id"].asInt()];
        state.respawn_until = Now() + row["spawn"].asFloat();
        state.power_until = Now() + row["duration"].asFloat();
        state.power = row["power"].asString();
        for (const auto& role : row["roles"])
            if (role.isString()) state.roles.push_back(role.asString());
    }
    run.actors.swap(next);
}
}  // namespace PvPRules
