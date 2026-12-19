// Host-owned personal and shared sightings. Apache-2.0.
#include <Online/character_races.h>
#include <Online/player_sight.h>
#include <Online/waypoint_hud.h>
#include <Online/online.h>
#include <Online/pvp_rules.h>
#include <Online/weapon_inventory.h>
#include <Online/match_score.h>
#include <Editors/map_editor.h>
#include <Objects/itemobject.h>
#include <Objects/riggedobject.h>
#include <Scripting/angelscript/asfuncs.h>
#include <GUI/dimgui/dimgui.h>
#include <imgui.h>
#include <Main/engine.h>
#include <Main/scenegraph.h>
#include <Objects/movementobject.h>
#include <Physics/bulletworld.h>
#include <Internal/timer.h>
#include <JSON/json.h>
#include <map>
#include <set>
#include <utility>
#include <vector>
#include <array>
#include <algorithm>
#include <limits>
#include <cmath>

extern Timer game_timer;

namespace PlayerSight {
namespace {
constexpr float kRecognitionDelay = 1.5f;
constexpr float kMemory = 3.f;
constexpr float kScanInterval = 0.1f;
// enemycontrol.as samples at 200-300 ms intervals. A single missed scan
// ends an unconfirmed glimpse, just as it does for a human observer.
constexpr float kBotScanGrace = 0.36f;
constexpr float kRange = 34.f;
using Sightings = std::map<int, std::set<int>>;
struct Observation {
    float first = 0;
    float last = -kMemory;
    bool confirmed = false;
    bool bot = false;
};
struct PeerView {
    Sightings sent;
    float refresh_at = 0;
};
struct Loadout {
    std::array<int,4> assigned{};
    std::array<int,4> issued = {{-1,-1,-1,-1}};
    std::array<float,4> replace_at{};
    bool offhand_blocked = false;
};
struct Vitals {
    float bone = 0, bleed = 0;
};
struct State {
    // Only firsthand observations extend a timestamp. A report already
    // delivered to a teammate outlives a fallen scout, but cannot be relayed.
    std::map<int, std::map<int, Observation>> direct;
    std::map<int, std::map<int, float>> shared_until;
    Sightings seen;  // Common object IDs, also used on receiving peers.
    std::map<PeerID, PeerView> peers;
    std::map<int, Loadout> loadouts;
    std::map<int, Vitals> health;
    float next_equipment = 0;
    float next_scan = 0;
} state;

MovementObject* Actor(int id) {
    auto* graph = Engine::Instance()->GetSceneGraph();
    auto* obj = graph && id >= 0 ? graph->GetObjectFromID(id) : nullptr;
    return obj && obj->GetType() == _movement_object ? static_cast<MovementObject*>(obj) : nullptr;
}

bool Alive(MovementObject* actor) {
    return actor && actor->enabled_ && actor->as_context && actor->ASHasVar("knocked_out") &&
           actor->ASGetIntVar("knocked_out") == 0;
}

float Delay(int viewer, int target, bool recognition) {
    if (!PvPRules::Active()) return recognition ? kRecognitionDelay : kMemory;
    const int ms = PvPRules::Trait(viewer, recognition ? "recognition" : "memory");
    const int percent = PvPRules::Trait(target, recognition ? "recognition_mult" : "memory_mult");
    if (ms < 0 || percent < 0) return std::numeric_limits<float>::infinity();
    return ms * .001f * (percent * .01f);
}

bool InView(SceneGraph& graph, MovementObject& viewer, MovementObject& target) {
    const vec3 eyes = viewer.position + vec3(0, .48f, 0);
    const vec3 point = target.position + vec3(0, .36f, 0);
    const vec3 delta = point - eyes;
    const float d2 = length_squared(delta);
    // Keep the view cone at arm's length too. A proximity reveal here would
    // make every attacker visible immediately before the grab.
    if (!(d2 > 0 && d2 <= kRange * kRange) || !(dot(viewer.GetViewFacing(), normalize(delta)) >= .15f)) return false;
    vec3 hit;
    return graph.bullet_world_ && (!graph.bullet_world_->CheckRayCollision(eyes, point, &hit) ||
                                  distance_squared(hit, point) < .025f);
}

void Publish(const std::vector<PlayerState>& seats, float now) {
    auto* net = Online::Instance();
    const bool chokes = PvPRules::Active() || net->ModeSetting("unseen_chokeholds") != 0;
    std::set<PeerID> connected;
    for (const auto& peer : net->GetPeers()) {
        connected.insert(peer.peer_id);
        Sightings view;
        for (const auto& seat : seats) {
            if (seat.is_bot || !seat.connected || seat.peer_id != peer.peer_id || seat.object_id < 0) continue;
            const int local = net->GetOriginalID(seat.object_id);
            auto own = state.seen.find(local);
            if (own != state.seen.end()) view[local] = own->second;
            // The attacker also needs to predict whether a remote player
            // knows about this particular local avatar.
            if (!chokes) continue;
            for (const auto& other : seats) {
                if (!other.connected || other.peer_id == peer.peer_id || other.object_id < 0) continue;
                const int victim = net->GetOriginalID(other.object_id);
                auto row = state.seen.find(victim);
                if (row != state.seen.end() && row->second.count(local)) view[victim].insert(local);
            }
        }
        auto& last = state.peers[peer.peer_id];
        if (view == last.sent && now < last.refresh_at) continue;
        Json::Value message;
        message["action"] = "player_sight";
        message["rows"] = Json::Value(Json::arrayValue);
        for (const auto& entry : view) {
            Json::Value row(Json::arrayValue);
            row.append(entry.first);
            for (int target : entry.second) row.append(target);
            message["rows"].append(row);
        }
        net->SendTo<OnlineMessages::LobbyControl>(peer.conn_id, Json::FastWriter().write(message));
        last.sent = std::move(view);
        last.refresh_at = now + 4.f;
    }
    for (auto it = state.peers.begin(); it != state.peers.end();) {
        if (!connected.count(it->first)) it = state.peers.erase(it);
        else ++it;
    }
}
}

void Reset() { state = State{}; }

void Forget(int actor) {
    state.loadouts.erase(actor);
    state.health.erase(actor);
    state.direct.erase(actor);
    for (auto& row : state.direct) row.second.erase(actor);
    state.shared_until.erase(actor);
    for (auto& row : state.shared_until) row.second.erase(actor);
    auto* net = Online::Instance();
    const int common = net->GetOriginalID(actor);
    if (net->GetObjectID(common) != actor) return;  // Unrelated local object with a reused ID.
    state.seen.erase(common);
    for (auto& row : state.seen) row.second.erase(common);
}

bool Direct(int viewer, int target) {
    auto* observer = Actor(viewer);
    auto* subject = Actor(target);
    return Alive(observer) && Alive(subject) && observer != subject && !observer->ASOnSameTeam(subject) &&
           ((PvPRules::Active() && PvPRules::Trait(viewer, "see_all")) ||
            InView(*Engine::Instance()->GetSceneGraph(), *observer, *subject));
}

void ObserveBotTarget(int viewer, int target) {
    if (!Online::Instance()->IsHosting()) return;
    const float now = game_timer.game_time;
    auto& sight = state.direct[viewer][target];
    if (!PvPRules::Active()) {
        // The script can report between two host scans. Give it the same
        // delivery window as a competitive bot's peripheral observation.
        sight = {now, now, true, true};
        return;
    }
    if (sight.last < 0 || now < sight.last || (!sight.confirmed && now-sight.last > kBotScanGrace))
        sight = {now, now, false};
    sight.last = now;
    sight.bot = true;
    if (!sight.confirmed && now >= sight.first + Delay(viewer, target, true)) sight.confirmed = true;
}

bool HasSeen(int viewer, int target) {
    auto* net = Online::Instance();
    auto it = state.seen.find(net->GetOriginalID(viewer));
    return it != state.seen.end() && it->second.count(net->GetOriginalID(target));
}

bool UnawareOf(int victim, int attacker) {
    auto* subject = Actor(victim);
    if (!subject || !subject->as_context) return false;
    auto* net = Online::Instance();
    PlayerState seat;
    const bool pvp = PvPRules::Active();
    if (pvp && !PvPRules::Trait(attacker, "can_choke")) return false;
    if (!net->TryGetPlayerState(seat, victim) || (seat.is_bot && !pvp)) {
        // During competitive deployment a missing seat is not an unaware
        // campaign guard. Never bypass the host's sight/trait checks.
        if (pvp) return false;
        return subject->HasFunction("int IsUnaware()") && subject->QueryIntFunction("int IsUnaware()") == 1;
    }
    const int vulnerability = pvp ? PvPRules::Trait(victim, "chokeable") : net->ModeSetting("unseen_chokeholds");
    if (!vulnerability || !seat.connected || !Alive(subject) ||
        !subject->ASHasVar("tethered") || subject->ASGetIntVar("tethered") != 0 ||
        (vulnerability != 2 && HasSeen(victim, attacker))) return false;
    auto* holder = Actor(attacker);
    // Only confirmed sightings above block the grab, even on the host.
    return Alive(holder) && holder != subject && !subject->ASOnSameTeam(holder);
}

void Update(SceneGraph* graph) {
    auto* net = Online::Instance();
    if (!graph || !net->IsActive() || net->LobbyWaiting() || net->LobbyBuild()) return;
    const float now = game_timer.game_time;
    if (now < state.next_scan && state.next_scan - now <= kScanInterval * 2) return;
    state.next_scan = now + kScanInterval;
    const auto seats = net->GetPlayerStates();
    const bool pvp = PvPRules::Active();
    std::map<int, MovementObject*> viewers;
    for (const auto& seat : seats) {
        auto* viewer = Actor(seat.object_id);
        if (!seat.connected || !Alive(viewer) || (seat.is_bot && !pvp && !net->IsSurvivalMode() && !net->LobbyBotUsesPvP(seat.player_id))) continue;
        viewers.emplace(seat.object_id, viewer);
        const bool all = pvp && PvPRules::Trait(seat.object_id, "see_all");
        // In competitive play every seat gets the same reliable sight test.
        // AI scans also supply peripheral sightings, but depend on combat
        // orders, animation and a randomly chosen bone for the ray endpoint.
        if (seat.is_bot && !all && (!pvp || (viewer->ASHasVar("asleep") && viewer->ASGetBoolVar("asleep")))) continue;
        for (auto* obj : graph->movement_objects_) {
            auto* target = static_cast<MovementObject*>(obj);
            if (target == viewer || (!all && distance_squared(target->position, viewer->position) > (kRange + 1) * (kRange + 1)))
                continue;
            if (!Alive(target) || viewer->ASOnSameTeam(target) || (!all && !InView(*graph, *viewer, *target))) continue;
            auto& sight = state.direct[seat.object_id][target->GetID()];
            if (now < sight.last || sight.last < 0) sight = {now, now, false};
            sight.bot = false;
            sight.last = now;
            // If a teammate already identified the target, keeping them in
            // direct view doesn't require a second recognition countdown.
            if (all || HasSeen(seat.object_id, target->GetID()) ||
                now >= sight.first + Delay(seat.object_id, target->GetID(), true)) sight.confirmed = true;
        }
    }

    state.seen.clear();
    for (auto it = state.direct.begin(); it != state.direct.end();) {
        auto viewer = viewers.find(it->first);
        if (viewer == viewers.end()) {
            it = state.direct.erase(it);
            continue;
        }
        auto* source = viewer->second;
        const bool shared = pvp ? PvPRules::Trait(it->first, "share") != 0 : net->ModeSetting("shared_vision") != 0;
        auto& reports = it->second;
        for (auto report = reports.begin(); report != reports.end();) {
            const Observation& sight = report->second;
            const float age = now - sight.last;
            const bool stale = age > (sight.bot ? kBotScanGrace : 0.f);
            if (!sight.confirmed) {
                // Missing even one scan breaks an unconfirmed glimpse. Never
                // combine separate glances or pass them on to teammates.
                if (age < 0 || stale) report = reports.erase(report);
                else ++report;
                continue;
            }
            auto* enemy = Actor(report->first);
            if (age < 0 || !Alive(enemy) || source->ASOnSameTeam(enemy) ||
                (stale && age >= Delay(it->first, report->first, false))) {
                report = reports.erase(report);
                continue;
            }
            const int common_target = net->GetOriginalID(report->first);
            state.seen[net->GetOriginalID(it->first)].insert(common_target);
            // Only deliver fresh reports. Respawn/team changes clear the
            // recipient's memory through Forget.
            if (shared && !stale) {
                const float expiry = sight.last + Delay(it->first, report->first, false);
                for (const auto& recipient : viewers) {
                    auto* ally = recipient.second;
                    if (ally == source || !source->ASOnSameTeam(ally) || ally->ASOnSameTeam(enemy)) continue;
                    state.seen[net->GetOriginalID(recipient.first)].insert(common_target);
                    auto& until = state.shared_until[recipient.first][report->first];
                    until = std::max(until, expiry);
                }
            }
            ++report;
        }
        ++it;
    }
    for (auto& row : state.shared_until) {
        auto recipient = viewers.find(row.first);
        for (auto it = row.second.begin(); it != row.second.end();) {
            auto* enemy = Actor(it->first);
            if (recipient == viewers.end() || now >= it->second || !Alive(enemy) || recipient->second->ASOnSameTeam(enemy)) {
                it = row.second.erase(it);
            } else {
                state.seen[net->GetOriginalID(row.first)].insert(net->GetOriginalID(it->first));
                ++it;
            }
        }
    }
    Publish(seats, now);
}

void Receive(const Json::Value& rows) {
    if (!rows.isArray()) return;
    Sightings next;
    for (const auto& row : rows) {
        if (!row.isArray() || row.size() < 2 || !row[0].isInt()) return;
        auto& targets = next[row[0].asInt()];
        for (Json::ArrayIndex i = 1; i < row.size(); ++i) {
            if (!row[i].isInt()) return;
            targets.insert(row[i].asInt());
        }
    }
    state.seen.swap(next);
}

namespace {
bool Objective(ItemObject* item) {
    return item && item->obj_file == "Data/Items/heavenly_blade.xml";
}

void Retire(SceneGraph& scene, MovementObject& owner, ItemObject* item) {
    if (!item || Objective(item)) return;
    const int id = item->GetID();
    owner.NetworkDetachItem(id);
    owner.Execute("NotifyItemDetach(" + std::to_string(id) + ");");
    item->SetParent(nullptr);
    Online::Instance()->Send<OnlineMessages::AttachToMessage>(owner.GetID(), id, 0, false, false, nullptr, vec3(1), 0, true);
    scene.map_editor->DeleteID(id);
}

void UpdateLoadout(SceneGraph& scene, MovementObject& owner, float now) {
    const int actor = owner.GetID();
    auto& loadout = state.loadouts[actor];
    const bool replenish = PvPRules::Trait(actor, "regenerate") != 0;
    // Both stock controllers drop everything as wolves. Equipment runs before
    // the rig swap, so wait for both the rule and the body to allow weapons.
    const bool wolf = PvPRules::Trait(actor, "race") == CharacterRaces::Wolf ||
                      owner.character_script_getter.GetTag("species") == "wolf";
    for (int i : {1, 0, 2, 3}) {
        const int choice = wolf ? 0 : PvPRules::Trait(actor, "weapon" + std::to_string(i));
        const bool changed = loadout.assigned[i] != choice;
        if (!changed && (!choice || !replenish)) continue;
        const int previous = loadout.issued[i];
        WeaponInventory inventory(&scene, &owner);
        ItemObject* owned = nullptr;
        for (auto* item : inventory.slots) {
            if (item && item->GetID() == previous && item->GetScriptParams()->HasParam("PvP Loadout"))
                owned = item;
        }
        if (!changed) {
            // Moving a weapon from a hand to a belt isn't a drop.
            if (owned || inventory.slots[i]) {
                loadout.replace_at[i] = 0;
                continue;
            }
            if (!loadout.replace_at[i]) loadout.replace_at[i] = now + 1.5f;
            if (now < loadout.replace_at[i]) continue;
        }
        if (i < 2 && (Objective(inventory.slots[0]) || Objective(inventory.slots[1]))) continue;
        if (changed && i == 1 && loadout.offhand_blocked) {
            // A new layer may free the supporting hand of a two-handed item.
            loadout.assigned[0] = 0;
            loadout.offhand_blocked = false;
        }
        if (changed && owned) {
            Retire(scene, owner, owned);
            inventory = WeaponInventory(&scene, &owner);
        }
        loadout.assigned[i] = choice;
        loadout.issued[i] = -1;
        loadout.replace_at[i] = 0;
        if (!choice) continue;
        const auto path = PvPRules::Weapon(choice);
        if (path.empty()) continue;
        auto weapon = Engine::Instance()->GetAssetManager()->LoadSync<Item>(path);
        AttachmentSlot slot;
        if (!weapon.valid() || !WeaponInventory::SocketFor(owner, weapon, i, slot)) continue;
        if (i < 2 && inventory.slots[1-i] &&
            (weapon->GetNumHands() == 2 || inventory.SupportingGrip(i))) {
            // A conflicting off-hand rule must never displace a required two-handed grip.
            if (i == 0 && loadout.assigned[1]) {
                loadout.offhand_blocked = true;
                continue;
            }
            if (!changed) continue;
            if (i == 1 && loadout.assigned[0]) loadout.offhand_blocked = true;
            Retire(scene, owner, inventory.slots[1-i]);
        }
        Retire(scene, owner, inventory.slots[i]);
        const int id = scene.map_editor->CreateObject(path);
        if (id < 0 || !scene.DoesObjectWithIdExist(id)) continue;
        auto* item = scene.GetObjectFromID(id);
        item->exclude_from_save = item->exclude_from_undo = true;
        item->GetScriptParams()->ASSetInt("PvP Loadout", actor);
        item->GetScriptParams()->ASAddIntCheckbox("No Save", true);
        item->SetTranslation(owner.position);
        item->SetParent(&owner);
        Online::Instance()->Send<OnlineMessages::CreateEntity>(path, owner.position, id);
        owner.AttachItemToSlot(id, slot.type, slot.mirrored);
        owner.Execute("HandleEditorAttachment(" + std::to_string(id) + "," + std::to_string(int(slot.type)) + "," +
                      (slot.mirrored ? "true" : "false") + ");");
        Online::Instance()->Send<OnlineMessages::AttachToMessage>(actor, id, slot.type, true, slot.mirrored, nullptr, vec3(1), 0, true);
        loadout.issued[i] = id;
        // Do not accumulate an infinite supply of discarded copies. A thrown
        // weapon lodged in someone or claimed by another player stays theirs.
        if (!changed && previous >= 0 && scene.DoesObjectWithIdExist(previous)) {
            Object* old = scene.GetObjectFromID(previous);
            if (old && old->GetType() == _item_object && old->GetScriptParams()->HasParam("PvP Loadout")) {
                auto* dropped = static_cast<ItemObject*>(old);
                if (dropped->HeldByWhom() < 0 && dropped->StuckInWhom() < 0) scene.map_editor->DeleteID(previous);
            }
        }
    }
}

void Heal(int actor, float amount) {
    auto* target = Actor(actor);
    if (!Alive(target) || !(amount > 0) || !std::isfinite(amount)) return;
    if (Online::Instance()->IsLocalAvatar(actor)) {
        auto value = std::to_string(std::min(amount, 1.f));
        target->Execute("PvPHeal(" + value + "," + value + ");");
    } else if (Online::Instance()->IsHosting()) {
        Json::Value message;
        message["action"] = "vampirism";
        message["actor"] = static_cast<int>(Online::Instance()->GetOriginalID(actor));
        message["amount"] = amount;
        Online::Instance()->SendToOwnerOf(actor, message_handler.Create<OnlineMessages::LobbyControl>(
            Json::FastWriter().write(message)), false);
    }
}
}

void ReceiveHealing(const Json::Value& msg) {
    if (!PvPRules::Active() || !msg["actor"].isInt() || !msg["amount"].isNumeric()) return;
    Heal(Online::Instance()->GetObjectID(msg["actor"].asInt()), msg["amount"].asFloat());
}

void Equipment(SceneGraph* graph) {
    const float now = game_timer.game_time;
    if (!graph || !graph->map_editor || !PvPRules::Active() || !MatchScore::CompetitiveRoundLive()) {
        state.loadouts.clear();
        state.health.clear();
        return;
    }
    if (now < state.next_equipment) return;
    state.next_equipment = now + .1f;
    std::map<int, float> drain;
    for (const auto& seat : Online::Instance()->GetPlayerStates()) {
        const int id = seat.object_id;
        auto* actor = Actor(id);
        if (!actor || !seat.connected || !actor->as_context || !actor->NetworkVitalsSupported()) continue;
        // Measure actual damage after armor and role resistance, including the
        // final hit. Never let a client submit an arbitrary amount of healing.
        Vitals current{std::max(0.f, actor->ASGetFloatVar("temp_health")),
                       std::max(0.f, actor->ASGetFloatVar("blood_health"))};
        auto& prior = state.health[id];
        const float lost = std::max(0.f, prior.bone-current.bone) + std::max(0.f, prior.bleed-current.bleed);
        if (lost > 0) {
            const int source = actor->ASGetIntVar("attacked_by_id");
            auto* attacker = Actor(source);
            if (source != id && Alive(attacker) && !actor->ASOnSameTeam(attacker))
                drain[source] += lost * .01f * PvPRules::Trait(source, "vampirism");
        }
        prior = current;
        if (!MatchScore::CompetitiveSeatAlive(seat.player_id)) {
            state.loadouts.erase(id);
            state.health.erase(id);
            continue;
        }
        UpdateLoadout(*graph, *actor, now);
    }
    for (const auto& healing : drain) Heal(healing.first, healing.second);
}

void Draw() {
    auto* net = Online::Instance();
    if (!net->IsActive() || net->LobbyWaiting() || !net->host_started_level || net->CoopCutscene() ||
        net->LobbyBuild() || MatchScore::Results() || !ImGui::GetCurrentContext()) return;
    const bool competitive = PvPRules::Active();
    auto* draw = ImGui::GetForegroundDrawList();
    const auto& size = ImGui::GetIO().DisplaySize;
    const float r = std::max(5.f, size.y * .008f);
    const auto roster = net->GetPlayerStates();
    for (const auto& local : net->GetLocalPlayerStates()) {
        auto* viewer = Actor(local.object_id);
        const bool can_mark = competitive && Alive(viewer);
        const bool mark = can_mark && PvPRules::Trait(local.object_id, "markers") != 0;
        for (const auto& seat : roster) {
            if (!seat.connected || seat.object_id == local.object_id || (!seat.is_bot && !competitive)) continue;
            auto* actor = Actor(seat.object_id);
            if (!Alive(actor) || !viewer) continue;
            const bool objective = WaypointHUD::Tracks(local.screen, seat.player_id);
            if (viewer->ASOnSameTeam(actor)) {
                if (seat.is_bot ? !objective : seat.peer_id != net->LocalPeerID())
                    WaypointHUD::DrawRosterTag(local.screen, seat, *actor, false);
                continue;
            }
            // Being close enough to read a teammate's name must never be a
            // second way to reveal an opponent. Sight and HUD opt-in are separate.
            if (!can_mark || objective) continue;
            const int mode = PvPRules::Trait(seat.object_id, "waypoint");
            if (mode != 2 && (!(mark || mode == 1) || !HasSeen(local.object_id, seat.object_id))) continue;
            if (seat.is_bot) {
                WaypointHUD::DrawRosterTag(local.screen, seat, *actor, true);
                continue;
            }
            vec2 px;
            if (!ProjectToLocalScreen(local.screen, actor->position + vec3(0,1.14f,0), 2*r, px, false, true)) continue;
            const float x = px.x(), y = size.y - px.y();
            draw->AddTriangleFilled({x-r-2,y-r-2},{x+r+2,y-r-2},{x,y+r+2},IM_COL32(24,12,10,225));
            draw->AddTriangleFilled({x-r,y-r},{x+r,y-r},{x,y+r},IM_COL32(255,92,57,255));
        }
    }
}
}
