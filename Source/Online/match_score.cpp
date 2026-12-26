// Host-authoritative combat scores, competitive rounds and deployment. Apache-2.0.
#include <Online/match_score.h>
#include <Online/pvp_settings.h>
#include <Online/player_sight.h>
#include <Online/weapon_inventory.h>
#include <Online/Message/create_entity.h>
#include <Online/Message/attach_to_message.h>
#include <Objects/itemobject.h>
#include <Objects/envobject.h>
#include <Objects/terrainobject.h>
#include <Game/terraininfo.h>
#include <Compat/fileio.h>
#include <Internal/filesystem.h>
#include <Physics/bulletworld.h>
#include <random>
#include <limits>
#include <Online/competitive_spawn.h>
#include <Online/friendly_progression.h>
#include <Online/session_saves.h>
#include <Online/online.h>
#include <Main/engine.h>
#include <Main/scenegraph.h>
#include <Game/level.h>
#include <AI/navmesh.h>
#include <Objects/movementobject.h>
#include <Internal/timer.h>
#include <Editors/map_editor.h>
#include <deque>
#include <UserInput/input.h>
#include <GUI/dimgui/dimgui.h>
#include <GUI/dimgui/imgui_impl_sdl_gl3.h>
#include <imgui.h>
#include <algorithm>
#include <cmath>
#include <set>
#include <map>

extern Timer game_timer;
std::vector<vec3> CompetitiveSpawn::Perimeter(SceneGraph* graph, const vec3& origin, vec3& center, vec3& half_extent) {
    center = origin;
    half_extent = vec3(0.f);
    if (auto* nav = graph->GetNavMesh()) {
        vec3 area_min = origin, area_max = origin;
        int solid_objects = 0;
        for (auto* obj : graph->GetObjectsOfType(_env_object)) {
            auto* env = static_cast<EnvObject*>(obj);
            if (!obj->enabled_ || obj->exclude_from_save || !env->bullet_object_ || env->no_navmesh) continue;
            ++solid_objects;
            for (int i = 0; i < Box::NUM_POINTS; ++i) {
                vec3 corner = obj->GetTransform() * obj->box_.GetPoint(i);
                for (int axis : {0,2}) {
                    area_min[axis] = std::min(area_min[axis],corner[axis]);
                    area_max[axis] = std::max(area_max[axis],corner[axis]);
                }
            }
        }
        if (solid_objects < 3) area_max = area_min;
        return nav->ReachablePerimeter(origin, area_min, area_max, center, half_extent);
    }
    return {};
}

namespace MatchScore {
namespace {
using PvPRules::Rule;
constexpr float kRoundRecapSeconds = 9.f;
struct Stats {
    int kills = 0, deaths = 0, assists = 0, captures = 0, returns = 0;
};
struct Life {
    int avatar = -1;
    float spawn_at = 0;
    bool down = false, held = false, awaiting_placement = false;
    int searches = 0;
    float placed_at = -100;
    vec3 spawn{0.f};
};
struct Base { int team; vec3 pos; float radius; };
struct Zone {
    vec3 pos{0.f};
    int owner = 0, claimant = 0;
    float progress = 0, radius = 4;
    bool locked = false;
};
struct Blade {
    vec3 home{0.f}, pos{0.f};
    int id = -1, team = 0, carrier = -1, target = -1, planted_by = -1;
    float timer = 0, arming = 0, disarming = 0;
    bool planted = false, moved = false;
};
struct Objectives {
    float started = -1, last = 0, tick = 0, move = 0, overtime = -1, next_jug = 0;
    int current = 0, jug = -1, jug_pending = -1, first_infected = -1, defender = -1;
    bool moving = false, pressures = false, entered = false;
    std::vector<Zone> zones;
    std::vector<Blade> blades;
    std::map<int,int> vip, conversions, vip_wait;
    std::map<int,int> points, streaks, penalties, control;
    std::set<int> alphas, last_bonus, carriers, respawn_now, vip_at_goal;
    std::vector<int> betrayals;
    Json::Value markers{Json::arrayValue};
};
struct State {
    Objectives game;
    std::vector<int> next_alpha;
    float saved_elapsed = 0;
    std::map<PlayerID, Stats> scores;
    std::map<int, int> round_points, round_wins, team_captures;
    std::map<PlayerID, int> round_deaths;
    std::vector<Base> bases;
    std::vector<vec3> markers;
    std::vector<PlayerID> pending_deaths;
    int round = 1, round_winner = -1;
    bool teams_ready = false, bases_ready = false, final = false, pending_finish = false;
    bool round_shop_offered = false;
    std::map<PlayerID, Life> lives;
    std::set<int> defeated;
    std::string winner, objective;
    std::deque<std::pair<float, std::string>> feed;
    std::map<PlayerID, int> ping;
    float finished = 0, next_publish = 0, next_update = 0;
    bool initialized = false, score_changed = false;
} state;
Online* Net() { return Online::Instance(); }
bool Playing() {
    auto* engine = Engine::Instance();
    if (!engine->IsLevelLoaded()) return false;
    if (Net()->IsActive()) return !Net()->LobbyWaiting() && !Net()->LobbyBuild();
    auto* graph = engine->GetSceneGraph();
    return graph && graph->map_editor && graph->map_editor->state_ == MapEditor::kInGame;
}
MovementObject* Actor(int id) {
    auto* graph = Engine::Instance()->GetSceneGraph();
    if (!graph || id < 0 || !graph->DoesObjectWithIdExist(id)) return nullptr;
    auto* obj = graph->GetObjectFromID(id);
    return obj->GetType() == _movement_object ? static_cast<MovementObject*>(obj) : nullptr;
}
bool FindSeat(int id, PlayerState& seat) {
    if (id < 0) return false;
    if (Net()->IsActive()) return Net()->TryGetPlayerState(seat, id);
    auto* actor = Actor(id);
    if (!actor || !actor->controlled) return false;
    seat.player_id = std::max(0, actor->controller_id);
    seat.object_id = id;
    seat.playername = "Player " + std::to_string(seat.player_id + 1);
    return true;
}
std::vector<PlayerState> Roster() {
    if (Net()->IsActive()) return Net()->GetPlayerStates();
    std::vector<PlayerState> rows;
    for (Object* obj : Engine::Instance()->GetSceneGraph()->movement_objects_) {
        PlayerState seat;
        if (FindSeat(obj->GetID(), seat)) rows.push_back(seat);
    }
    return rows;
}
int KillLimit() { return Rule("limit"); }
int RoundCount() { return std::max(1, Rule("rounds")); }
int CaptureLimit() { return Rule("limit"); }
int Lives() { return Rule("lives"); }
bool Mode(const char* id) { return Net()->LobbyMode() == id; }
std::string RoundKey() {
    return Net()->LobbyMode() + ":round:" + std::to_string(state.round);
}
int Group(const PlayerState& p) {
    if (Net()->IsFreeForAll()) return int(p.player_id);
    if (!Net()->IsActive()) return p.team;
    const int assigned = Net()->AssignedModeTeam(p.object_id);
    return assigned ? assigned : p.team;
}
Json::Value Snapshot() {
    Json::Value m;
    m["action"] = "match_scores";
    m["winner"] = state.winner;
    m["round"] = state.round;
    m["live"] = state.initialized && state.winner.empty();
    m["teams_ready"] = state.teams_ready;
    m["final"] = state.final;
    m["objective"] = state.objective;
    if (Net()->IsCompetitive()) m["markers"] = state.game.markers;
    for (const auto& line : state.feed) {
        float age = game_timer.wall_time - line.first;
        if (age < 5) {
            Json::Value item;
            item.append(age);
            item.append(line.second);
            m["feed"].append(item);
        }
    }
    for (const auto& team : state.round_points) {
        Json::Value row;
        row.append(team.first);
        row.append(team.second);
        m["teams"].append(row);
    }
    for (const auto& entry : state.round_wins) {
        Json::Value row;
        row.append(entry.first); row.append(entry.second);
        m["wins"].append(row);
    }
    for (const auto& entry : state.team_captures) {
        Json::Value row;
        row.append(entry.first); row.append(entry.second);
        m["captures"].append(row);
    }
    for (const auto& pair : state.scores) {
        Json::Value row;
        row.append(pair.first);
        row.append(pair.second.kills);
        row.append(pair.second.deaths);
        row.append(pair.second.assists);
        auto ping = state.ping.find(pair.first);
        row.append(ping == state.ping.end() ? 0 : ping->second);
        row.append(pair.second.captures);
        row.append(pair.second.returns);
        row.append(state.game.points[pair.first]);
        m["rows"].append(row);
    }
    return m;
}
void Publish() {
    state.score_changed = false;
    if (Net()->IsHosting()) Net()->Send<OnlineMessages::LobbyControl>(Json::FastWriter().write(Snapshot()));
}
std::string GroupName(int team) {
    if (team < 0) return "Draw";
    if (Net()->IsFreeForAll()) {
        for (const auto& seat : Roster())
            if (int(seat.player_id) == team) return seat.playername;
        return "Player " + std::to_string(team + 1);
    }
    return "Team " + std::to_string(team);
}
int MatchWinner() {
    int best = -1, wins = 0;
    for (const auto& entry : state.round_wins) {
        if (entry.second > wins) { best = entry.first; wins = entry.second; }
        else if (entry.second == wins) best = -1;
    }
    return best;
}
void Finish(int team) {
    if (!state.winner.empty()) return;
    state.round_winner = team;
    if (team >= 0) ++state.round_wins[team];
    state.final = state.round >= RoundCount();
    state.winner = GroupName(state.final ? MatchWinner() : team);
    state.finished = game_timer.wall_time;
    state.pending_finish = true;
    state.round_shop_offered = false;
}
#include "match_objectives.inl"
void Apply(int victim, int source, const std::vector<int>& contributors, int kind = 0) {
    auto* body = Actor(victim);
    if (!body || (Net()->IsCompetitive() && !CompetitiveRoundLive()) || !state.winner.empty() || !state.defeated.insert(victim).second) return;
    PlayerState v, k;
    bool player = FindSeat(victim, v);
    if (Net()->IsCompetitive() && !player) return;
    bool credited = FindSeat(source, k);
    auto* attacker = Actor(source);
    bool enemy = attacker && attacker != body && !body->ASOnSameTeam(attacker);
    const std::string name = player ? v.playername : body->GetName().empty() ? "NPC"
                                                                             : body->GetName();
    if (player) {
        ++state.scores[v.player_id].deaths;
        if (Net()->IsCompetitive()) {
            ++state.round_deaths[v.player_id];
            state.pending_deaths.push_back(v.player_id);
        }
    }
    if (enemy && credited) ++state.scores[k.player_id].kills;
    std::set<PlayerID> assists;
    for (int id : contributors) {
        PlayerState a;
        if (id != source && id != victim && FindSeat(id, a) && Actor(id) && !body->ASOnSameTeam(Actor(id)) && assists.insert(a.player_id).second)
            ++state.scores[a.player_id].assists;
    }
    std::string feed;
    if (source == victim)
        feed = name + " died by suicide";
    else if (!attacker)
        feed = name + " fell to the environment";
    else
        feed = (credited ? k.playername : "NPC") + " defeated " + name + (enemy ? "" : " (friendly fire)");
    state.feed.emplace_back(game_timer.wall_time, feed);
    if (state.feed.size() > 4) state.feed.pop_front();
    if (Net()->IsCompetitive()) ScoreDefeat(v, credited ? &k : nullptr, enemy, assists, kind);
    Publish();
}
bool Spawn(const PlayerState& seat, const std::vector<PlayerState>& roster, const vec3& origin,
           const Life& life, vec3& result) {
    const auto* own_slot = Net()->GetLobbySlot(seat.player_id);
    const int team = !Net()->IsFreeForAll() && own_slot && own_slot->next_team ? own_slot->next_team : Group(seat);
    std::vector<CompetitiveSpawn::Field> fields;
    std::vector<vec3> anchors;
    const bool temporary = !Mode("assault") && !Net()->IsCTF();
    for (const Base& base : state.bases) {
        if (temporary && (life.avatar >= 0 || life.searches > 2)) continue;
        if (base.radius > 0) fields.push_back({base.pos, base.radius, base.team == team, true});
        if (base.team == team) {
            anchors.push_back(base.pos);
            // An attacker-only capture point is a muster, without an exclusion field.
            if (base.radius == 0 && life.avatar < 0) fields.push_back({base.pos, 7.f, true, true});
        }
    }
    const size_t base_count = anchors.size();
    auto near_base_height = [&](const vec3& pos) {
        return !base_count || std::any_of(anchors.begin(), anchors.begin() + base_count,
            [&](const vec3& base) { return std::abs(pos.y() - base.y()) <= 4.f; });
    };
    const float now = game_timer.game_time;
    for (const auto& other : roster) {
        auto it = state.lives.find(other.player_id);
        if (other.player_id == seat.player_id || it == state.lives.end() ||
            it->second.avatar != other.object_id || it->second.down || it->second.held) continue;
        auto* body = Actor(other.object_id);
        if (!body || !body->enabled_) continue;
        // Positions on owning peers may catch up one or more ticks after deployment.
        const bool just_placed = it->second.awaiting_placement || now - it->second.placed_at < .75f;
        if (!just_placed && body->ASGetIntVar("knocked_out")) continue;
        const vec3 pos = just_placed ? it->second.spawn : body->position;
        const bool ally = Group(other) == team;
        fields.push_back({pos, 7.f, ally, false});
    }
    // Initial deployment still gathers the team. On a respawn, keep hot
    // squad slots out of the search and veto them even for other anchors.
    if (state.initialized || life.avatar >= 0) CompetitiveSpawn::MarkContestedSquadSpawns(fields);
    for (const auto& field : fields)
        if (field.friendly && !field.base && !field.contested) anchors.push_back(field.pos);
    anchors.push_back(origin);
    anchors.insert(anchors.end(), state.markers.begin(), state.markers.end());
    std::vector<std::pair<float, vec3>> candidates;
    auto consider = [&](const vec3& p) {
        if (!near_base_height(p)) return;
        float score = CompetitiveSpawn::Score(p, origin, fields);
        if (std::isfinite(score)) candidates.emplace_back(score, p);
    };
    const float phase = (life.searches % 12) * .21f + (seat.player_id % 5) * .17f;
    for (const vec3& a : anchors) {
        consider(a);
        for (float radius : {3.f, 7.5f, 12.f, 20.f, 32.f, 48.f}) {
            for (int i = 0; i < 8; ++i) {
                float angle = i * .7853982f + phase;
                consider(a + vec3(std::cos(angle) * radius, 0, std::sin(angle) * radius));
            }
        }
    }
    // Probe just outside a contested field, including unusually large map-authored bases.
    for (const auto& field : fields) if (!field.friendly) {
        for (int i = 0; i < 12; ++i) {
            float angle = i * .523599f + phase;
            consider(field.pos + vec3(std::cos(angle), 0, std::sin(angle)) * (field.radius + 2.f));
        }
    }
    std::stable_sort(candidates.begin(), candidates.end(), [](const auto& a, const auto& b){ return a.first > b.first; });
    // Rotate through less promising terrain if the highest-scored sector has
    // no safe footing. Never substitute an unvalidated point for a failed probe.
    auto* nav = Engine::Instance()->GetSceneGraph()->GetNavMesh();
    NavPoint anchor_nav;
    if (nav) for (size_t i = 0; i < (base_count ? base_count : anchors.size()); ++i) {
        const vec3& a = anchors[i];
        auto point = nav->GetNavPoint(a);
        if (point.IsSuccess() && distance_squared(a, point.GetPoint()) < 4.f) { anchor_nav = point; break; }
    }
    const size_t probes = std::min<size_t>(96, candidates.size());
    for (size_t i = 0; i < probes; ++i) {
        size_t index = (size_t(life.searches) * probes + i) % candidates.size();
        if (!Net()->FindSafeSpot(candidates[index].second, vec3(0, 0, 1), 0, &result, seat.object_id) ||
            !near_base_height(result) || !std::isfinite(CompetitiveSpawn::Score(result, origin, fields))) continue;
        if (anchor_nav.IsSuccess()) {
            auto dest = nav->GetNavPoint(result);
            if (!dest.IsSuccess() || distance_squared(dest.GetPoint(), result) >= 4.f) continue;
            auto path = nav->FindPath(anchor_nav.GetPoint(), dest.GetPoint(), 0xffff, 0);
            if (!path.success || path.waypoints.empty() || distance_squared(path.waypoints.back(), dest.GetPoint()) > 4.f) continue;
        }
        return true;
    }
    return false;
}
}  // namespace

std::vector<vec3> BaseSites(SceneGraph* graph, vec3 entry, int count, const std::vector<vec3>& occupied) {
    return ObjectiveSites(graph, entry).Plan(count, true, occupied);
}
Json::Value Inspect() { return Snapshot(); }
std::string Markers() { return Json::FastWriter().write(state.game.markers); }
void FlagAway(bool away) { if (Net()->IsHosting() && Net()->IsCTF()) state.game.pressures = away; }
int CompetitiveRound() { return state.round; }
bool CompetitiveRoundLive() {
    return Net()->IsCompetitive() && state.initialized && state.winner.empty() &&
           !SessionSaves::ResumingGameplay() && !FriendlyProgression::CompetitiveIntermissionOpen();
}
bool CompetitiveTeamsReady() { return Net()->IsCompetitive() && state.teams_ready; }
bool ConfirmedDefeat(int avatar) { return Net()->IsHosting() && Net()->IsCompetitive() && state.defeated.count(avatar); }
// A teammate can shorten the delay. The normal deployment path still
// enforces conversions, life budgets, team changes and safe spawn points.
bool ReviveSeat(int seat) {
    if (seat < 0 || !Net()->IsHosting() || !CompetitiveRoundLive()) return false;
    auto entry = state.lives.find(seat);
    if (entry == state.lives.end() || !entry->second.down || entry->second.held ||
        entry->second.awaiting_placement || (Lives() && state.round_deaths[seat] >= Lives())) return false;
    entry->second.spawn_at = 0;
    return true;
}
bool CompetitiveSeatAlive(int seat) {
    if (seat < 0 || !Net()->IsHosting() || !Net()->IsCompetitive()) return false;
    const auto entry = state.lives.find(seat);
    if (entry == state.lives.end()) return false;
    const auto& life = entry->second;
    if (life.down || life.held || life.awaiting_placement || state.defeated.count(life.avatar)) return false;
    auto* actor = Actor(life.avatar);
    return actor && actor->enabled_ && actor->ASHasVar("knocked_out") && !actor->ASGetIntVar("knocked_out");
}
void SetCTFSpawnBase(int team, const vec3& pos, float radius) {
    if (!Net()->IsHosting() || !Net()->IsCTF() || team < 1 ||
        !std::isfinite(pos.x()) || !std::isfinite(pos.y()) || !std::isfinite(pos.z()) ||
        !std::isfinite(radius) || radius < 0) return;
    for (auto& base : state.bases) if (base.team == team && distance_squared(base.pos, pos) < .001f) {
        base.radius = std::max(base.radius, radius);
        return;
    }
    state.bases.push_back({team, pos, radius});
}
void CTFBasesReady() { if (Net()->IsHosting() && Net()->IsCTF()) state.bases_ready = true; }
void CreditCTFCapture(int team, int seat) {
    if (!Net()->IsHosting() || !Net()->IsCTF() || !CompetitiveRoundLive() || team < 1) return;
    if (seat >= 0) ++state.scores[seat].captures;
    ++state.team_captures[team];
    if (seat >= 0) ++state.game.points[seat];
    if (Rule("respawn_cap")) WakeTeam(team);
    ++state.round_points[team];
    if (CaptureLimit() > 0 && state.round_points[team] >= CaptureLimit()) Finish(team);
    Publish();
}
void CreditCTFReturn(int seat) {
    if (!Net()->IsHosting() || !Net()->IsCTF() || !CompetitiveRoundLive() || seat < 0) return;
    ++state.scores[seat].returns;
    Publish();
}
void EndCTFDefenseRound(int team) {
    if (!Net()->IsHosting() || !Net()->IsCTF() || !CompetitiveRoundLive() || team < 0) return;
    Finish(team == 0 ? -1 : team);
    Publish();
}
void SetObjective(const std::string& description) {
    if (!Net()->IsClient()) state.objective = description.substr(0, 256);
}
Json::Value Save() {
    if (!Net()->IsHosting() || !Net()->IsCompetitive()) return {};
    Json::Value data(Json::objectValue);
    data["timers"] = PvPRules::SaveTimers();
    for (const auto& life : state.lives) {
        const auto* slot = Net()->GetLobbySlot(life.first);
        if (slot && life.second.down)
            data["respawn_in"][slot->uid] = std::max(0.f, life.second.spawn_at - game_timer.game_time);
    }
    data["round"] = state.round;
    data["winner"] = state.winner;
    data["final"] = state.final;
    if (!state.winner.empty()) {
        data["recap_elapsed"] = std::max(0.f, std::min(kRoundRecapSeconds, game_timer.wall_time - state.finished));
        data["round_shop_offered"] = state.round_shop_offered;
        if (state.pending_finish) {
            data["pending_round_winner"] = Net()->IsFreeForAll() ? -1 : state.round_winner;
            if (Net()->IsFreeForAll() && state.round_winner >= 0) {
                const auto* slot = Net()->GetLobbySlot(state.round_winner);
                if (slot) data["pending_winning_slot"] = slot->uid;
            }
        }
    }
    auto& game = state.game;
    if (game.started >= 0) {
        auto& obj = data["objectives"];
        obj["elapsed"] = std::max(.001f,game_timer.game_time - game.started);
        obj["move"] = std::max(0.f,game.move-game_timer.game_time);
        obj["current"] = game.current;
        obj["zones"] = Json::Value(Json::arrayValue);
        obj["blades"] = Json::Value(Json::arrayValue);
        obj["bases"] = Json::Value(Json::arrayValue);
        obj["players"] = Json::Value(Json::objectValue);
        for (const auto& b : state.bases) {
            Json::Value row;
            row.append(b.pos.x()); row.append(b.pos.y()); row.append(b.pos.z());
            row.append(b.team); row.append(b.radius);
            obj["bases"].append(row);
        }
        for (const auto& z : game.zones) {
            Json::Value row;
            row.append(z.pos.x()); row.append(z.pos.y()); row.append(z.pos.z());
            row.append(z.owner); row.append(z.claimant); row.append(z.progress); row.append(z.radius); row.append(int(z.locked));
            obj["zones"].append(row);
        }
        for (const auto& b : game.blades) {
            Json::Value row;
            for (float value : {b.home.x(),b.home.y(),b.home.z(),b.pos.x(),b.pos.y(),b.pos.z(),b.timer,b.arming,b.disarming}) row.append(value);
            row.append(b.team); row.append(b.target); row.append(int(b.planted)); row.append(int(b.moved));
            const auto* slot = b.planted_by >= 0 ? Net()->GetLobbySlot(b.planted_by) : nullptr;
            row.append(slot ? slot->uid : "");
            obj["blades"].append(row);
        }
        for (const auto& seat : Roster()) {
            const auto* slot = Net()->GetLobbySlot(seat.player_id);
            if (!slot || !Present(seat)) continue;
            const int team = Group(seat);
            const int id = seat.player_id;
            auto& row = obj["players"][slot->uid];
            row.append(game.points[id]); row.append(game.streaks[id]);
            row.append(game.conversions.count(id) ? game.conversions[id] : team);
            row.append(int(game.vip.count(team) && game.vip[team]==id));
            row.append(int(game.jug==id || game.jug_pending==id));
            row.append(int(game.alphas.count(id))); row.append(int(game.last_bonus.count(id)));
            row.append(int(game.first_infected==id));
        }
    }
    data["players"] = Json::Value(Json::objectValue);
    for (const auto& slot : Net()->GetLobbySlots()) {
        if (slot.uid.empty()) continue;
        const auto& stats = state.scores[slot.id];
        auto& row = data["players"][slot.uid];
        for (int n : {stats.kills, stats.deaths, stats.assists, stats.captures, stats.returns,
                      state.round_deaths[slot.id]}) row.append(n);
        row.append(Net()->IsFreeForAll() ? state.round_points[slot.id] : 0);
        row.append(Net()->IsFreeForAll() ? state.round_wins[slot.id] : 0);
    }
    data["teams"] = Json::Value(Json::arrayValue);
    if (!Net()->IsFreeForAll()) {
        std::set<int> teams;
        for (const auto& e : state.round_points) teams.insert(e.first);
        for (const auto& e : state.round_wins) teams.insert(e.first);
        for (const auto& e : state.team_captures) teams.insert(e.first);
        for (int team : teams) {
            Json::Value row;
            for (int n : {team, state.round_points[team], state.round_wins[team], state.team_captures[team]}) row.append(n);
            data["teams"].append(row);
        }
    }
    return data;
}
bool ValidSave(const Json::Value& data) {
    if (data.isNull()) return true;
    if (!data.isObject() || !PvPRules::ValidTimers(data["timers"]) || !data["round"].isInt() || data["round"].asInt() < 1 || data["round"].asInt() > 15 ||
        !data["winner"].isString() || data["winner"].asString().size() > 256 || !data["final"].isBool() ||
        !data["players"].isObject() || data["players"].size() > 256 ||
        !data["teams"].isArray() || data["teams"].size() > 256) return false;
    if (data.isMember("respawn_in")) {
        if (!data["respawn_in"].isObject() || data["respawn_in"].size() > 4096) return false;
        for (const auto& delay : data["respawn_in"])
            if (!delay.isNumeric() || !(delay.asDouble() >= 0 && delay.asDouble() <= 1e8)) return false;
    }
    if ((data.isMember("round_shop_offered") && !data["round_shop_offered"].isBool()) ||
        (data.isMember("recap_elapsed") && (!data["recap_elapsed"].isNumeric() ||
            !(data["recap_elapsed"].asDouble() >= 0 && data["recap_elapsed"].asDouble() <= kRoundRecapSeconds))) ||
        (data.isMember("pending_round_winner") && (!data["pending_round_winner"].isInt() ||
            data["pending_round_winner"].asInt() < -1 || data["pending_round_winner"].asInt() > 4096)) ||
        (data.isMember("pending_winning_slot") && (!data["pending_winning_slot"].isString() ||
            !data["players"].isMember(data["pending_winning_slot"].asString())))) return false;
    auto valid = [](const Json::Value& row, unsigned size) {
        if (!row.isArray() || row.size() != size) return false;
        for (unsigned i=0; i<size; ++i) {
            bool score = i==(size==8 ? 6u : 1u);
            if (!row[i].isInt() || row[i].asInt() < (score ? -100000000 : 0) || row[i].asInt() > 100000000) return false;
        }
        return true;
    };
    if (data.isMember("objectives")) {
        const auto& obj=data["objectives"];
        auto number=[](const Json::Value& n) { return n.isNumeric() && std::abs(n.asDouble()) <= 100000000; };
        if (!obj.isObject() || !number(obj["elapsed"]) || !number(obj["move"]) || !obj["current"].isUInt() || obj["current"].asUInt()>256 ||
            !obj["players"].isObject() || obj["players"].size()>256) return false;
        const auto& zones=obj["zones"];
        if (!zones.isArray() || (!zones.empty() && obj["current"].asUInt()>=zones.size())) return false;
        for (const std::string key : {"zones", "blades", "bases", "players"}) {
            const auto& rows=obj[key];
            if (key!="players" && (!rows.isArray() || rows.size()>256)) return false;
            for (const auto& row : rows) {
                bool blade = key=="blades";
                auto len=blade ? 14u : key=="bases" ? 5u : 8u;
                if (!row.isArray() || row.size()!=len) return false;
                for (unsigned i=0; i<len-unsigned(blade); ++i) if (!number(row[i])) return false;
                if (blade && (!row[13].isString() || row[13].asString().size()>256 ||
                    (row[11].asInt() && (!row[10].isUInt() || row[10].asUInt()>=zones.size())))) return false;
            }
        }
    }
    for (const auto& row : data["players"]) if (!valid(row, 8)) return false;
    for (const auto& row : data["teams"]) if (!valid(row, 4) || row[0].asInt() < 1) return false;
    return true;
}
bool Restore(const Json::Value& data, const Json::Value& actors) {
    if (!ValidSave(data)) return false;
    if (data.isNull() || !Net()->IsCompetitive()) return true;
    Reset();
    PvPRules::RestoreTimers(data["timers"]);
    state.round = data["round"].asInt();
    state.winner = data["winner"].asString();
    state.final = data["final"].asBool();
    state.finished = game_timer.wall_time - data.get("recap_elapsed", 0.f).asFloat();
    state.round_shop_offered = data.get("round_shop_offered", FriendlyProgression::ShopOpen()).asBool();
    state.pending_finish = !state.winner.empty() && data.isMember("pending_round_winner");
    state.round_winner = data.get("pending_round_winner", -1).asInt();
    for (const auto& row : data["teams"]) {
        int team = row[0].asInt();
        state.round_points[team] = row[1].asInt();
        state.round_wins[team] = row[2].asInt();
        state.team_captures[team] = row[3].asInt();
    }
    if (data.isMember("objectives")) {
        const auto& obj = data["objectives"];
        auto& game = state.game;
        state.saved_elapsed = obj["elapsed"].asFloat();
        game.move = obj["move"].asFloat();
        game.current = obj["current"].asInt();
        auto pos = [](const Json::Value& row) { return vec3(row[0].asFloat(),row[1].asFloat(),row[2].asFloat()); };
        if (Mode("assault")) for (const auto& b : obj["bases"])
            state.bases.push_back({b[3].asInt(),pos(b),b[4].asFloat()});
        for (const auto& z : obj["zones"])
            game.zones.push_back({pos(z),z[3].asInt(),z[4].asInt(),z[5].asFloat(),z[6].asFloat(),z[7].asInt()!=0});
        for (const auto& row : obj["blades"]) {
            Blade b;
            b.home = pos(row);
            b.pos = vec3(row[3].asFloat(),row[4].asFloat(),row[5].asFloat());
            b.timer = row[6].asFloat(); b.arming = row[7].asFloat(); b.disarming = row[8].asFloat();
            b.team = row[9].asInt(); b.target = row[10].asInt();
            b.planted = row[11].asInt()!=0; b.moved = row[12].asInt()!=0;
            for (const auto& slot : Net()->GetLobbySlots()) if (slot.uid==row[13].asString()) b.planted_by=slot.id;
            game.blades.push_back(b);
        }
        for (const auto& slot : Net()->GetLobbySlots()) {
            const auto& row = obj["players"][slot.uid];
            if (row.isNull()) continue;
            int id = slot.id, team = row[2].asInt();
            game.points[id] = row[0].asInt(); game.streaks[id] = row[1].asInt();
            if (!Net()->IsFreeForAll()) game.conversions[id]=team;
            if (row[3].asInt()) game.vip[team]=id;
            if (row[4].asInt()) game.jug=id;
            if (row[5].asInt()) game.alphas.insert(id);
            if (row[6].asInt()) game.last_bonus.insert(id);
            if (row[7].asInt()) game.first_infected=id;
        }
    }
    for (const auto& slot : Net()->GetLobbySlots()) {
        if (!data["players"].isMember(slot.uid)) continue;
        if (data["pending_winning_slot"] == slot.uid) state.round_winner = slot.id;
        const auto& r = data["players"][slot.uid];
        state.scores[slot.id] = {r[0].asInt(), r[1].asInt(), r[2].asInt(), r[3].asInt(), r[4].asInt()};
        state.round_deaths[slot.id] = r[5].asInt();
        if (Net()->IsFreeForAll()) {
            state.round_points[slot.id] = r[6].asInt();
            state.round_wins[slot.id] = r[7].asInt();
        }
    }
    for (const auto& seat : Roster()) {
        const auto* slot = Net()->GetLobbySlot(seat.player_id);
        if (!slot || !data["players"].isMember(slot->uid)) continue;
        // A previously empty slot can have scores from a disconnected fighter.
        // A new occupant still needs a legal deployment if no body was saved.
        if (!actors.isNull() && !actors.isMember("seat" + std::to_string(seat.player_id))) continue;
        auto* a = Actor(seat.object_id);
        if (!a || !a->enabled_) continue;
        auto& life = state.lives[seat.player_id];
        life.avatar = seat.object_id;
        life.spawn = a->position;
        life.down = a->ASGetIntVar("knocked_out") != 0;
        if (life.down) {
            state.defeated.insert(seat.object_id);
            life.spawn_at = game_timer.game_time + (data["respawn_in"].isObject() ?
                data["respawn_in"].get(slot->uid, Rule("respawn")).asFloat() : float(Rule("respawn")));
        }
    }
    Publish();
    return true;
}
void Reset() { state = State{}; PvPRules::Reset(); }
bool Results() {
    return !state.winner.empty() && Playing() && !FriendlyProgression::CompetitiveIntermissionOpen() &&
           game_timer.wall_time - state.finished >= 3;
}
void Defeat(int victim, int killer, const std::vector<int>& assists, int kind) {
    if (!Playing() || !Net()->IsLocalAvatar(victim)) return;
    if (!Net()->IsActive() || Net()->IsHosting()) {
        Apply(victim, killer, assists, kind);
        return;
    }
    Json::Value m;
    m["action"] = "match_defeat";
    m["victim"] = Net()->GetOriginalID(victim);
    m["round"] = state.round;
    m["kind"] = kind;
    m["killer"] = killer < 0 ? -1 : Net()->GetOriginalID(killer);
    for (int id : assists)
        if (id >= 0) m["assists"].append(Net()->GetOriginalID(id));
    Net()->Send<OnlineMessages::LobbyControl>(Json::FastWriter().write(m));
}
void Recover(int victim) {
    if (!Playing() || !Net()->IsLocalAvatar(victim)) return;
    if (!Net()->IsClient()) {
        state.defeated.erase(victim);
        return;
    }
    Json::Value m;
    m["action"] = "match_recover";
    m["victim"] = Net()->GetOriginalID(victim);
    m["round"] = state.round;
    Net()->Send<OnlineMessages::LobbyControl>(Json::FastWriter().write(m));
}
void Receive(unsigned peer, const Json::Value& m) {
    if (!Playing()) return;
    const auto round = m.get("round", 1);
    if (!round.isInt() || (Net()->IsHosting() && Net()->IsCompetitive() && round.asInt() != state.round)) return;
    if (Net()->IsHosting() && m["action"] == "match_recover" && m["victim"].isInt()) {
        int victim = Net()->GetObjectID(m["victim"].asInt());
        if (Net()->GetAvatarOwner(victim) == peer) state.defeated.erase(victim);
        return;
    }
    if (Net()->IsHosting() && m["action"] == "match_defeat" && m["victim"].isInt() && m["killer"].isInt()) {
        int victim = Net()->GetObjectID(m["victim"].asInt());
        if (Net()->GetAvatarOwner(victim) != peer || (!m["assists"].isNull() && !m["assists"].isArray()) || m["assists"].size() > 256) return;
        std::vector<int> ids;
        for (const auto& a : m["assists"])
            if (a.isInt()) ids.push_back(Net()->GetObjectID(a.asInt()));
        int kind = m["kind"].isInt() ? m["kind"].asInt() : 0;
        Apply(victim, Net()->GetObjectID(m["killer"].asInt()), ids, kind >= 0 && kind <= 5 ? kind : 0);
    } else if (Net()->IsClient() && peer == 0 && m["action"] == "match_scores") {
        const auto winner = m["winner"].asString();
        if (round.asInt() != state.round || winner != state.winner) state.finished = game_timer.wall_time;
        state.winner = winner;
        state.round = round.asInt();
        state.final = m.get("final", false).asBool();
        state.initialized = m.get("live", false).asBool();
        state.teams_ready = m.get("teams_ready", false).asBool();
        state.objective = m["objective"].asString();
        state.game.markers = m["markers"];
        state.round_points.clear();
        state.round_wins.clear();
        state.team_captures.clear();
        for (const auto& row : m["teams"]) state.round_points[row[0].asInt()] = row[1].asInt();
        for (const auto& row : m["wins"]) state.round_wins[row[0].asInt()] = row[1].asInt();
        for (const auto& row : m["captures"]) state.team_captures[row[0].asInt()] = row[1].asInt();
        state.feed.clear();
        for (const auto& line : m["feed"]) state.feed.emplace_back(game_timer.wall_time - line[0].asFloat(), line[1].asString());
        for (const auto& row : m["rows"]) {
            if (row.size() < 5) continue;
            state.scores[row[0].asUInt()] = {row[1].asInt(), row[2].asInt(), row[3].asInt(),
                                               row.size() > 5 ? row[5].asInt() : 0, row.size() > 6 ? row[6].asInt() : 0};
            state.ping[row[0].asUInt()] = row[4].asInt();
            if (row.size() > 7) state.game.points[row[0].asUInt()] = row[7].asInt();
        }
    }
}
static void UpdateRound(SceneGraph* graph, float now) {
    auto roster = Net()->GetPlayerStates();
    if (roster.empty()) return;
    const int budget = Lives();
    for (int id : state.game.betrayals) PvPRules::Betrayal(id);
    state.game.betrayals.clear();
    CommitTeams(roster);
    if (budget && state.initialized && state.winner.empty()) {
        std::set<int> groups, remaining;
        for (const auto& seat : roster) {
            if ((!seat.connected && !seat.is_bot) || !Actor(seat.object_id)) continue;
            int group = Group(seat);
            groups.insert(group);
            if (state.round_deaths[seat.player_id] < budget) remaining.insert(group);
        }
        if (groups.size() > 1 && remaining.size() <= 1) {
            Finish(remaining.empty() ? -1 : *remaining.begin());
            Publish();
        }
    }
    // Defeat reports can arrive under the network peer lock. Deliver the
    // callbacks here. A decisive defeat uses the round intermission.
    if (state.winner.empty())
        for (PlayerID player : state.pending_deaths) FriendlyProgression::CompetitiveDeath(player);
    state.pending_deaths.clear();
    if (state.pending_finish) {
        state.pending_finish = false;
        std::vector<int> winners, match_winners;
        const int match_winner = state.final ? MatchWinner() : -1;
        bool human_win = false;
        for (const auto& seat : roster) {
            if ((!seat.connected && !seat.is_bot) || !Actor(seat.object_id)) continue;
            const int team = Group(seat);
            if (team == state.round_winner) {
                human_win |= !seat.is_bot;
                winners.push_back(seat.object_id);
            }
            if (team == match_winner) match_winners.push_back(seat.object_id);
        }
        if (Net()->ModeSetting("og-online-scaling.competitive_round")) {
            if (human_win) Net()->ChallengeEncounterWin(RoundKey());
            else if (state.round_winner >= 0) Net()->ChallengeEncounterWipe(RoundKey());
            Net()->ChallengeCompletion(RoundKey());
        }
        Net()->CompetitiveScalingBoundary(false);
        FriendlyProgression::CompetitiveRound(winners, state.final, match_winners);
    }
    if (FriendlyProgression::CompetitiveIntermissionOpen()) return;
    if (!state.winner.empty()) {
        if (game_timer.wall_time - state.finished < kRoundRecapSeconds) return;
        if (state.final) { Net()->EndLobbyGame(Net()->LobbyHostPlayerID()); return; }
        if (!state.round_shop_offered) {
            state.round_shop_offered = true;
            FriendlyProgression::BeginCompetitiveRoundShop();
            if (FriendlyProgression::CompetitiveIntermissionOpen()) return;
        }
        EndObjectives(graph, roster);
        Net()->AdmitNextRound();
        roster = Net()->GetPlayerStates();
        ++state.round;
        state.winner.clear();
        state.round_points.clear();
        state.round_deaths.clear();
        state.defeated.clear();
        state.lives.clear();
        state.bases.clear();
        state.bases_ready = false;
        state.initialized = false;
        state.teams_ready = false;
        state.round_winner = -1;
        Publish();
    }
    if (!state.teams_ready) {
        for (auto& seat : roster)
            if ((seat.connected || seat.is_bot) && !Actor(seat.object_id)) return;
        if (Net()->ModeSetting("og-online-scaling.competitive_round")) Net()->ChallengeEncounterBegin(RoundKey());
        if (state.round == 1) {
            for (Object* o : graph->movement_objects_)
                if (!Net()->IsPlayerCharacter(o->GetID()) && o->enabled_) {
                    o->SetEnabled(false);
                    Net()->Send<OnlineMessages::SetObjectEnabledMessage>(o->GetID(), false);
                }
        }
        state.markers.clear();
        for (Object* o : graph->GetObjectsOfType(_spawn_point)) state.markers.push_back(o->GetTranslation());
        for (Object* marker : graph->GetObjectsOfType(_placeholder_object)) {
            auto* params = marker->GetScriptParams();
            if (!params->HasParam("Name")) continue;
            const auto& name = params->GetStringVal("Name");
            if (name == "arena_spawn" || name == "player_spawn" || name == "character_spawn")
                state.markers.push_back(marker->GetTranslation());
        }
    }
    SetUpTeams(roster);
    if (!state.teams_ready) StartObjectives(graph, roster, now);
    state.teams_ready = true;
    if (Net()->IsCTF() && !state.bases_ready) return;
    bool deployed = false;
    for (const auto& seat : roster) {
        auto* a = Actor(seat.object_id);
        if ((!seat.connected && !seat.is_bot) || !a || !a->ASHasVar("knocked_out")) continue;
        state.scores[seat.player_id];
        auto& life = state.lives[seat.player_id];
        if (budget && state.round_deaths[seat.player_id] >= budget) continue;
        bool initial = life.avatar != seat.object_id;
        bool down = a->ASGetIntVar("knocked_out") != 0 || state.defeated.count(seat.object_id);
        if (!initial && life.awaiting_placement) {
            // The owner applies PlaceAvatar asynchronously. Interpolated proxies
            // can still be at a map start (or their previous corpse) meanwhile.
            if (!down && distance_squared(a->position, life.spawn) < 16.f) {
                life.awaiting_placement = false;
            } else if (!state.defeated.count(seat.object_id)) {
                if (now - life.placed_at >= 5.f) {
                    life.placed_at = now;
                    vec3 retry;
                    if (Spawn(seat, roster, life.spawn, life, retry)) {
                        life.spawn = retry;
                        Net()->PlaceAvatar(seat.object_id, retry, vec3(0, 0, 1));
                    } else ++life.searches;
                }
                continue;
            }
        }
        if (!initial && !down) {
            deployed = true;
            life.down = false;
            continue;
        }
        if (!initial && !life.down) {
            // Only the actor owner can report the detailed damage ledger. A
            // replacement character script without it still incurs a defeat.
            if (!state.defeated.count(seat.object_id) && !a->HasFunction("int RecordScoreDefeat()") &&
                !a->HasFunction("void RecordScoreDefeat()"))
                Apply(seat.object_id, -1, {});
            life.down = true;
            life.spawn_at = now + Rule("respawn") + state.game.penalties[seat.player_id]
                          + Rule("growth") * std::max(0, state.round_deaths[seat.player_id] - 1);
            if (!state.game.respawn_now.count(seat.player_id) && life.spawn_at > now) continue;
        }
        if (!initial && state.game.respawn_now.erase(seat.player_id)) life.spawn_at = now;
        if (now < life.spawn_at) continue;
        if (!initial && Rule("sync_respawn")) WakeTeam(Group(seat));
        vec3 spot;
        if (!Spawn(seat, roster, initial ? a->position : life.spawn, life, spot)) {
            ++life.searches;
            life.spawn_at = now + .65f;
            if (initial && !life.held) {
                life.held = true;
                static_cast<Object*>(a)->SetEnabled(false);
                Net()->Send<OnlineMessages::SetObjectEnabledMessage>(seat.object_id, false);
            }
            continue;
        }
        if (life.held) {
            static_cast<Object*>(a)->SetEnabled(true);
            Net()->Send<OnlineMessages::SetObjectEnabledMessage>(seat.object_id, true);
        }
        Net()->CommitRespawnTeam(seat.player_id);
        if (!initial) Net()->CompetitiveScalingBoundary(true, seat.object_id);
        state.defeated.erase(seat.object_id);
        state.game.respawn_now.erase(seat.player_id);
        state.game.penalties.erase(seat.player_id);
        life = Life{};
        life.avatar = seat.object_id;
        life.spawn = spot;
        life.placed_at = now;
        life.awaiting_placement = seat.peer_id != Net()->LocalPeerID();
        life.spawn_at = now + 3;
        deployed = true;
        Net()->ApplyAssignedTeam(seat.object_id);
        FriendlyProgression::CompetitiveRespawn(seat.object_id);
        Net()->PlaceAvatar(seat.object_id, spot, vec3(0, 0, 1));
        PlayerSight::Forget(seat.object_id);
        PvPRules::Respawn(seat.object_id);
    }
    if (!state.initialized && deployed) {
        state.initialized = true;
        state.score_changed = true;
    }
    if (state.initialized) UpdateObjectives(graph, roster, now);
}

void Update(SceneGraph* graph) {
    if (!Playing() || Net()->IsClient() || !graph || SessionSaves::ResumingGameplay() || Engine::Instance()->waiting_for_input_ ||
        (Net()->IsActive() && !Net()->host_started_level)) return;
    float now = game_timer.game_time;
    if (now < state.next_update) return;
    state.next_update = now + .2f;
    for (auto it = state.defeated.begin(); it != state.defeated.end();) {
        auto* a = Actor(*it);
        if (!a || (Net()->IsLocalAvatar(*it) && a->ASHasVar("knocked_out") && !a->ASGetIntVar("knocked_out")))
            it = state.defeated.erase(it);
        else
            ++it;
    }
    if (!Net()->IsActive()) return;
    // Score, ownership and progress must describe the same simulation tick.
    // Coalesce all objective awards before sending the periodic snapshot.
    if (Net()->IsCompetitive()) UpdateRound(graph, now);
    if (Net()->IsHosting() && (state.score_changed || game_timer.wall_time >= state.next_publish)) {
        state.score_changed = false;
        state.next_publish = game_timer.wall_time + (Net()->IsCompetitive() ? 1 : 4);
        const auto peers = Net()->GetPeers();
        if (!peers.empty()) {
            for (const auto& seat : Net()->GetPlayerStates()) {
                state.scores[seat.player_id];
                for (const auto& peer : peers)
                    if (peer.peer_id == seat.peer_id)
                        state.ping[seat.player_id] = std::lround(peer.current_ping_delta * 1000.f);
            }
            Publish();
        }
    }
}
// Draw from the same authoritative score and marker snapshot on every peer.
// Team cards stay in a stable order even when the lead changes hands.
struct ScoreLayout {
    float scale, width;
    bool sides;
    unsigned columns;
    explicit ScoreLayout(ImVec2 screen) {
        scale = std::max(.8f, std::min({screen.x/1280.f, screen.y/720.f, 2.5f}));
        width = screen.x / scale;
        sides = state.round_points.size() == 2 && width >= 600;
        columns = std::min(unsigned(state.game.markers.size()), unsigned(std::max(1.f,(width-24)/105.f)));
    }
};
float ScoreStripHeight() {
    if (!Net()->IsCompetitive() || state.round_points.empty()) return 0;
    const ScoreLayout layout(ImGui::GetIO().DisplaySize);
    float height = layout.sides ? 42 : 77;
    if (Mode("territories") && layout.columns)
        height += 31 + 30 * ((state.game.markers.size()-1) / layout.columns);
    return height * layout.scale;
}
static void DrawRoundScores(ImDrawList* draw, ImVec2 screen) {
    if (state.round_points.empty()) return;
    auto* font = ImGui_ImplSdlGL3_MenuFont(false);
    if (!font) font = ImGui::GetFont();
    auto* heading = ImGui_ImplSdlGL3_MenuFont(true);
    if (!heading) heading = font;
    const ScoreLayout layout(screen);
    const float scale = layout.scale;
    const float width = layout.width;
    const float center = width * .5f;
    const ImU32 dark = IM_COL32(12,16,22,224);
    auto tint = [](int team) {
        auto c = team ? Online::LobbyTeamColor(team) : vec3(.58f,.65f,.7f);
        return IM_COL32(int(255*c.x()),int(255*c.y()),int(255*c.z()),255);
    };
    auto box = [&](float x, float y, float w, float h, ImU32 color) {
        draw->AddRectFilled({x*scale,y*scale},{(x+w)*scale,(y+h)*scale},color);
    };
    auto label = [&](float x, float y, float w, float h, float size, const std::string& text, bool emphasis=false) {
        auto* face = emphasis ? heading : font;
        float pixels = size*scale;
        auto dim = face->CalcTextSizeA(pixels,1e5f,0,text.c_str());
        if (dim.x > w*scale) {
            pixels *= w*scale/dim.x;
            dim = face->CalcTextSizeA(pixels,1e5f,0,text.c_str());
        }
        draw->AddText(face,pixels,{(x+w*.5f)*scale-dim.x*.5f,(y+h*.5f)*scale-dim.y*.5f},IM_COL32_WHITE,text.c_str());
    };
    const bool ffa = Net()->IsFreeForAll();
    const int limit = Rule("limit");
    std::vector<std::pair<int,int>> teams(state.round_points.begin(), state.round_points.end());
    auto seats = ffa ? Roster() : RosterRows{};
    if (ffa) {
        std::stable_sort(teams.begin(),teams.end(),[](const auto& a, const auto& b){return a.second > b.second;});
        // Keep local split-screen players visible even below sixth place.
        if (teams.size() > 6) {
            std::set<int> local;
            for (const auto& p : seats)
                if (!p.is_bot && p.peer_id == Net()->LocalPeerID()) local.insert(p.player_id);
            for (size_t i = teams.size(); i && teams.size() > 6; --i)
                if (!local.count(teams[i-1].first)) teams.erase(teams.begin() + (i-1));
        }
    }
    const int count = int(teams.size());
    const bool sides = layout.sides;
    float y = 10;
    const float title_width = std::min(206.f,width*.36f);
    const float title_x = center-title_width*.5f;
    std::string title = state.objective.empty() && Net()->IsCTF() ? "Capture the Flag" : state.objective;
    if (RoundCount()>1) title += "   R" + std::to_string(state.round);
    box(title_x,y,title_width,32,dark);
    label(title_x+7,y,title_width-14,32,23,title,true);
    if (!sides) y+=35;
    const float card = std::min(170.f,(width-24)/count);
    for (int i=0; i<count; ++i) {
        const int team = teams[i].first, score = teams[i].second;
        const float x = sides ? (i ? title_x+title_width+3 : title_x-card-3) : center + card*(i-.5f*count);
        std::string name = "Team " + std::to_string(team);
        if (ffa) {
            name = "P" + std::to_string(team+1);
            for (const auto& p : seats) if (int(p.player_id)==team) name=p.playername;
        }
        auto color = tint(team);
        float split = card*.48f;
        box(x,y,card-2,32,dark);
        box(x,y,split,32,color);
        label(x+4,y,split-8,32,18,name);
        std::string points = std::to_string(score);
        if (limit > 0) points += "/" + std::to_string(limit);
        label(x+split+3,y,card-split-8,32,24,points,true);
        if (limit>0) box(x+split,y+29,(card-split-2)*std::min(1.f,float(std::max(0,score))/limit),3,color);
    }
    if (!Mode("territories")) return;
    const auto& zones = state.game.markers;
    if (!zones.size()) return;
    const unsigned columns = layout.columns;
    const float slot = std::min(144.f,(width-24)/columns);
    y+=35;
    for (unsigned i=0; i<zones.size(); ++i) {
        const auto& row = zones[i];
        const int owner = row[4].asInt(), claimant = row.size()>9 ? row[9].asInt() : 0;
        if (i && !(i%columns)) y+=30;
        const unsigned in_row = std::min(columns,unsigned(zones.size())-(i/columns)*columns);
        const float x = center + slot*(i%columns-.5f*in_row);
        const float amount = row[6].asFloat();
        std::string status = row[3].asString();
        if (status=="Territory") status=owner ? "Team "+std::to_string(owner) : "Neutral";
        if (status=="Secured") status="T"+std::to_string(owner)+" locked";
        if (status=="Capturing") status="T"+std::to_string(claimant)+"   "+std::to_string(int(amount*100))+"%";
        box(x,y,slot-3,28,dark);
        box(x,y,26,28,tint(owner));
        label(x,y,26,28,20,std::to_string(i+1),true);
        label(x+28,y,slot-34,25,17,status);
        if (amount>0) {
            box(x+26,y+23,slot-29,5,IM_COL32(87,89,96,255));
            box(x+26,y+23,(slot-29)*amount,5,tint(claimant));
        }
    }
}
void Draw() {
    if (!Playing() || !ImGui::GetCurrentContext() || FriendlyProgression::CompetitiveIntermissionOpen()) return;
    auto& io = ImGui::GetIO();
    bool tab = !io.WantTextInput && !IsWritingOnlineChat() && Input::Instance()->getKeyboard().isScancodeDown(SDL_SCANCODE_TAB, KIMF_PLAYING);
    auto* draw = ImGui::GetForegroundDrawList();
    auto banner = [&](std::string text, float y) {
        auto size = ImGui::CalcTextSize(text.c_str());
        float x = (io.DisplaySize.x - size.x) * .5f;
        draw->AddRectFilled({x - 10, y - 5}, {x + size.x + 10, y + size.y + 5}, IM_COL32(18, 18, 18, 225));
        draw->AddText({x, y}, IM_COL32_WHITE, text.c_str());
    };
    float feed_y = io.DisplaySize.y - 45;
    for (auto it = state.feed.rbegin(); it != state.feed.rend() && game_timer.wall_time - it->first < 5; ++it) {
        banner(it->second, feed_y);
        feed_y -= ImGui::GetTextLineHeight() + 12;
    }
    if (!state.winner.empty() && !Results()) banner(state.winner == "Draw" ? "Draw" :
        state.winner + (state.final ? " wins the match" : " wins round " + std::to_string(state.round)), io.DisplaySize.y * .45f);
    if (!tab && !Results()) {
        if (Net()->IsCompetitive() && (state.initialized || !state.winner.empty()))
            DrawRoundScores(draw,io.DisplaySize);
        return;
    }
    auto rows = Roster();
    std::sort(rows.begin(), rows.end(), [](const PlayerState& a, const PlayerState& b) {
        if (!Net()->IsFreeForAll() && Group(a) != Group(b)) return Group(a) < Group(b);
        if (Net()->IsCompetitive() && !Net()->IsCTF() && state.game.points[a.player_id] != state.game.points[b.player_id])
            return state.game.points[a.player_id] > state.game.points[b.player_id];
        return state.scores[a.player_id].kills != state.scores[b.player_id].kills ? state.scores[a.player_id].kills > state.scores[b.player_id].kills : a.player_id < b.player_id;
    });
    ImGui::SetNextWindowPos({io.DisplaySize.x * .5f, io.DisplaySize.y * .5f}, ImGuiCond_Always, {.5f, .5f});
    ImGui::SetNextWindowSize({io.DisplaySize.x * .84f, io.DisplaySize.y * .69f}, ImGuiCond_Always);
    ImGui::Begin("Scoreboard", nullptr, ImGuiWindowFlags_NoSavedSettings | ImGuiWindowFlags_NoCollapse | ImGuiWindowFlags_NoResize);
    const float scale = std::max(1.1f, std::min(2.6f, io.DisplaySize.y / 540.f));
    ImGui::SetWindowFontScale(scale);
    ImGui::PushStyleVar(ImGuiStyleVar_CellPadding, ImVec2(5 * scale, 4 * scale));
    if (!state.winner.empty()) ImGui::TextUnformatted(state.winner.c_str());
    if (Net()->IsCompetitive()) ImGui::Text("Round %d of %d", state.round, RoundCount());
    if (Net()->IsCTF()) ImGui::Text("Capture the flag   |   First to %d captures", CaptureLimit());
    if (Net()->IsDeathmatch()) {
        ImGui::Text("%s   |   First to %d points", PvPRules::Title(Net()->IsFreeForAll() ? "deathmatch" : "team_deathmatch").c_str(), KillLimit());
        if (Lives()) {
            ImGui::SameLine();
            ImGui::Text("|   %d deaths per player", Lives());
        }
    } else if (!state.objective.empty())
        ImGui::TextUnformatted(state.objective.c_str());
    else if (Net()->IsActive())
        ImGui::TextUnformatted(Net()->level_name.c_str());
    const bool player_wins = Net()->IsFreeForAll() && RoundCount() > 1;
    const bool points = Net()->IsCompetitive() && !Net()->IsCTF();
    // Hold points belong to the owning team even when nobody occupies the zone.
    const bool team_points = Mode("territories") && Rule("hold_points");
    if (ImGui::BeginTable("scores", 7 + int(points) + (Net()->IsCTF() ? 2 : 0) + (player_wins ? 1 : 0), ImGuiTableFlags_RowBg)) {
        ImGui::TableSetupColumn("Player", ImGuiTableColumnFlags_WidthStretch, 2.8f);
        if (points) ImGui::TableSetupColumn(team_points ? "Team pts" : "Score", ImGuiTableColumnFlags_WidthStretch, 1.f);
        for (auto title : {"Kills", "Deaths", "Assists", "+/-", "K/D", "Ping"}) ImGui::TableSetupColumn(title, ImGuiTableColumnFlags_WidthStretch, 1.f);
        if (Net()->IsCTF()) {
            ImGui::TableSetupColumn("Captures", ImGuiTableColumnFlags_WidthStretch);
            ImGui::TableSetupColumn("Returns", ImGuiTableColumnFlags_WidthStretch);
        }
        if (player_wins) ImGui::TableSetupColumn("Wins", ImGuiTableColumnFlags_WidthStretch, 1.f);
        ImGui::TableHeadersRow();
        int last = -1;
        for (const auto& row : rows) {
            int team = Group(row);
            if (team != last && !Net()->IsFreeForAll()) {
                ImGui::TableNextColumn();
                if (Net()->IsCompetitive()) {
                    ImGui::Text("Team %d   %d/%d", team, state.round_points[team], Net()->IsCTF() ? CaptureLimit() : KillLimit());
                    if (RoundCount() > 1) { ImGui::TableNextColumn(); ImGui::Text("Wins %d", state.round_wins[team]); }
                    if (Net()->IsCTF()) {
                        ImGui::TableSetColumnIndex(7);
                        ImGui::Text("%d", state.team_captures[team]);
                    }
                } else
                    ImGui::Text("Team %d", team);
                ImGui::TableNextRow();
            } else
                ImGui::TableNextRow();
            last = team;
            ImGui::TableSetColumnIndex(0);
            auto color = Net()->LobbyTeamColor(team);
            ImGui::TableSetBgColor(ImGuiTableBgTarget_RowBg0, ImGui::GetColorU32(ImVec4(color.x(), color.y(), color.z(), .35f)));
            const auto& s = state.scores[row.player_id];
            ImGui::TextUnformatted(row.playername.c_str());
            if (points) {
                ImGui::TableNextColumn();
                ImGui::Text("%d", team_points ? state.round_points[team] : state.game.points[row.player_id]);
            }
            for (int value : {s.kills, s.deaths, s.assists, s.kills - s.deaths}) {
                ImGui::TableNextColumn();
                ImGui::Text("%d", value);
            }
            ImGui::TableNextColumn();
            ImGui::Text("%.2f", double(s.kills) / std::max(1, s.deaths));
            ImGui::TableNextColumn();
            if (row.is_bot || !Net()->IsActive())
                ImGui::TextUnformatted("-");
            else
                ImGui::Text("%d ms", state.ping[row.player_id]);
            if (Net()->IsCTF()) {
                ImGui::TableNextColumn(); ImGui::Text("%d", s.captures);
                ImGui::TableNextColumn(); ImGui::Text("%d", s.returns);
            }
            if (player_wins) {
                ImGui::TableNextColumn();
                ImGui::Text("%d", state.round_wins[row.player_id]);
            }
        }
        ImGui::EndTable();
    }
    ImGui::PopStyleVar();
    ImGui::End();
}
}  // namespace MatchScore
