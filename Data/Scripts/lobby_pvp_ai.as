#include "lobby_player_sight.as"

// Lobby bot tactics. Sight lists contain only each observer's latest direct
// observations. Repeating a teammate's report never extends its lifetime.
int pvp_assignment = 0, pvp_priority_target = -1;
float pvp_engage_radius = 28.0f, pvp_leash_radius = 0.0f;
float pvp_leash_x, pvp_leash_y, pvp_leash_z;
bool pvp_prioritize_goal = false;
array<int> pvp_seen_ids;
int pvp_seen_count = 0;
float pvp_sight_time = -100.0f;
int pvp_focus = -1, pvp_dm_leader = -1;
float pvp_focus_time = -100.0f, pvp_next_squad = 0.0f;

void ResetPvPSight() {
    pvp_seen_ids.resize(0);
    pvp_seen_count = 0;
    pvp_sight_time = pvp_focus_time = -100.0f;
    pvp_focus = pvp_dm_leader = -1;
    pvp_next_squad = 0.0f;
}

bool LivePvPOpponent(int id) {
    if(!MovementObjectExists(id)) return false;
    MovementObject@ enemy = ReadCharacterID(id);
    if(enemy.static_char || !ReadObjectFromID(id).GetEnabled() ||
       enemy.GetIntVar("knocked_out") != _awake || this_mo.OnSameTeam(enemy)) return false;
    return true;
}

// Set only on friendly Survival seats and cleared on renewed contact.
// A waypoint is a team report. Neither raiders nor rival teams inherit it.
int survival_search_team = -1;
bool SurvivalSight(MovementObject@ enemy) {
    if(survival_search_team < 0 || !enemy.OnTeam("survival_enemies")) return false;
    ScriptParams@ p = ReadObjectFromID(enemy.GetID()).GetScriptParams();
    return p.HasParam("Survival Team") && p.GetInt("Survival Team") == survival_search_team;
}

void AddSurvivalSight(array<int> &inout visible) {
    int nearest = -1;
    float best = 1e20f;
    for(int i = 0, count = GetNumCharacters(); i < count; ++i) {
        MovementObject@ enemy = ReadCharacter(i);
        int id = enemy.GetID();
        if(!SurvivalSight(enemy) || !LivePvPOpponent(id)) continue;
        if(visible.find(id) == -1) visible.insertLast(id);
        situation.Notice(id);
        float d = distance_squared(this_mo.position, enemy.position);
        if(d < best || (d == best && id < nearest)) { best = d; nearest = id; }
    }
    // Ordinary guard sight builds suspicion over a short range. A confirmed
    // team report also lets a stranded PvE companion start a distant chase.
    if(!lobby_pvp_ai && nearest >= 0 && !LobbyEscortHoldFire() && combat_allowed &&
       (goal == _patrol || goal == _escort || goal == _investigate)) {
        Notice(nearest);
    }
}

bool PvPEnemy(int id) {
    if(!LivePvPOpponent(id)) return false;
    MovementObject@ enemy = ReadCharacterID(id);
    if(SurvivalSight(enemy)) return true;
    float radius = min(40.0f, max(2.0f, pvp_engage_radius));
    if(distance_squared(this_mo.position, enemy.position) > radius * radius) return false;
    return pvp_leash_radius <= 0.0f || distance_squared(vec3(pvp_leash_x, pvp_leash_y, pvp_leash_z),
                                                         enemy.position) <= pvp_leash_radius * pvp_leash_radius;
}

bool PvPHasFooting(vec3 ahead) {
    vec3 low = ahead - vec3(0, kBotMaxDrop + _leg_sphere_size, 0);
    if(col.GetRayCollision(ahead, low) != low) return true;
    // A rise can put the probe inside a wall. Let the normal climbing
    // controller handle obstacles in front of us.
    return col.GetRayCollision(this_mo.position, ahead) != ahead;
}

// A pursuit can run past a partial path's last corner or follow a falling
// enemy even without a navmesh. Check the final movement order, including
// strafing and squad orders. Jump links already have a tested landing arc.
vec3 PvPGroundSteering(vec3 desired) {
    if(has_jump_target && WantsToJump() && p_jump_initial_velocity > 0 && tethered == _TETHERED_FREE)
        return desired;

    vec3 flat(this_mo.velocity.x, 0, this_mo.velocity.z);
    float speed = length(flat);
    if(speed > 1.0f) {
        // Brake against actual momentum. At a sprint, dropping the movement
        // input alone leaves enough ground slide to carry us off a platform.
        vec3 direction = flat / speed;
        float stop = min(3.0f, _leg_sphere_size + speed * .04f + speed * speed / (2 * _walk_accel));
        if(!PvPHasFooting(this_mo.position + direction * stop) ||
           (stop > 1.8f && !PvPHasFooting(this_mo.position + direction * (stop * .5f)))) {
            wants_to_roll = false;
            return direction * -1.0f;
        }
    }

    vec3 heading(desired.x, 0, desired.z);
    if(length_squared(heading) > .001f && !PvPHasFooting(this_mo.position + normalize(heading) * .8f)) {
        if(path_find_type == _pft_drop) path_find_type = _pft_nav_mesh;
        return vec3(0);
    }
    return desired;
}

// Only sneak the last few metres of an authorized pursuit. Check every
// movement tick so a turn, alert, or another grab immediately ends the approach.
bool PvPChokeOpportunity(MovementObject@ target) {
    if(!hostile || !combat_allowed || !allow_throw || startled || LobbyEscortHoldFire() ||
       pvp_prioritize_goal || ctf_carrying || state != _movement_state ||
       tethered != _TETHERED_FREE || !on_ground || flip_info.IsRolling()) return false;

    vec3 delta = target.position - this_mo.position;
    if(length_squared(delta) > 25.0f || abs(delta.y) >= _max_tether_height_diff ||
       !target.GetBoolVar("on_ground") || target.GetIntVar("state") == _ragdoll_state ||
       target.GetIntVar("tethered") != _TETHERED_FREE || !CanRearChoke(target) ||
       !Online_UnawareOf(target.GetID(), this_mo.GetID())) return false;

    // A teammate's sighting can give us a focus on the other side of a wall.
    return col.GetRayCollision(this_mo.position, target.position) == target.position;
}

// Small patrols keep deathmatch teammates together between contacts. Rebuild
// from the live roster after a death, team change or drop-in.
void UpdateDeathmatchSquad() {
    if(!deathmatch_roamer || time < pvp_next_squad) return;
    pvp_next_squad = time + 1.0f;
    array<int> humans, bots;
    for(int i = 0, n = GetNumCharacters(); i < n; ++i) {
        MovementObject@ actor = ReadCharacter(i);
        int id = actor.GetID();
        if(!ReadObjectFromID(id).GetEnabled() || actor.GetIntVar("knocked_out") != _awake ||
           !this_mo.OnSameTeam(actor)) continue;
        if(actor.HasVar("lobby_pvp_ai") && actor.GetBoolVar("lobby_pvp_ai")) bots.insertLast(id);
        else if(actor.is_player || actor.controlled) humans.insertLast(id);
    }
    bots.sortAsc(); humans.sortAsc();
    int index = bots.find(this_mo.GetID());
    if(index < 0) { pvp_assignment = 0; pvp_dm_leader = -1; return; }
    // Give human teammates escorts first, then form independent pairs.
    int leader = index < int(humans.length()) ? humans[index] :
                 bots[index - (index-int(humans.length()))%2];
    pvp_dm_leader = leader == this_mo.GetID() ? -1 : leader;
    pvp_assignment = leader + 1;
}

void AddPvPCandidate(int id, array<int> &inout candidates) {
    if(candidates.find(id) < 0 && PvPEnemy(id)) candidates.insertLast(id);
}

void SelectPvPFocus(const array<int> &in visible) {
    UpdateDeathmatchSquad();
    pvp_seen_ids.resize(0);
    pvp_sight_time = time;
    bool custom_vision = PvPActive();
    for(uint i = 0; i < visible.length(); ++i) {
        MovementObject@ actor = ReadCharacterID(visible[i]);
        if(!this_mo.OnSameTeam(actor) && actor.GetIntVar("knocked_out") == _awake) {
            Online_ObserveBotTarget(this_mo.GetID(), visible[i]);
            if(!custom_vision || Online_HasSeen(this_mo.GetID(), visible[i]))
                pvp_seen_ids.insertLast(visible[i]);
        }
    }
    pvp_seen_count = int(pvp_seen_ids.length());
    array<int> observed = pvp_seen_ids;
    array<int> candidates, nearby, supporting, weight;
    // A human can see 34 m beyond either edge of the bot engagement area.
    if(custom_vision || LobbyGetModeSetting("shared_vision") != 0)
        GetCharactersInSphere(this_mo.position, max(60.0f, pvp_engage_radius + 34.0f), nearby);
    for(uint i = 0; i < nearby.length(); ++i) {
        int id = nearby[i];
        if(id == this_mo.GetID()) continue;
        if(custom_vision && Online_HasSeen(this_mo.GetID(), id) && observed.find(id) < 0)
            observed.insertLast(id);
        MovementObject@ ally = ReadCharacterID(id);
        if(!this_mo.OnSameTeam(ally) || ally.static_char ||
           !ReadObjectFromID(id).GetEnabled() || ally.GetIntVar("knocked_out") != _awake) continue;
        if(custom_vision && PvPTrait(id, "share") == 0) continue;
        int target = -1;
        bool same_order = false;
        if(ally.HasVar("lobby_pvp_ai") && ally.GetBoolVar("lobby_pvp_ai")) {
            same_order = pvp_assignment == ally.GetIntVar("pvp_assignment") &&
                         (pvp_assignment != 0 || lobby_escort_player_id == ally.GetIntVar("lobby_escort_player_id"));
            float age = ally.GetFloatVar("time") - ally.GetFloatVar("pvp_sight_time");
            if(!custom_vision && age >= 0.0f && age < 0.75f) {
                int count = ally.GetIntVar("pvp_seen_count");
                for(int j = 0; j < count; ++j) {
                    int opponent = ally.GetArrayIntVar("pvp_seen_ids", j);
                    if(observed.find(opponent) < 0) observed.insertLast(opponent);
                }
            }
            target = ally.GetIntVar("pvp_focus");
        } else if(ally.controlled || ally.is_player) {
            for(uint j = 0; !custom_vision && j < nearby.length(); ++j) {
                int opponent = nearby[j];
                if(observed.find(opponent) < 0 && LivePvPOpponent(opponent) &&
                   PlayerSeesOpponent(ally, ReadCharacterID(opponent))) observed.insertLast(opponent);
            }
            same_order = id == lobby_escort_player_id || id == pvp_dm_leader;
            if(ally.GetIntVar("state") == _attack_state) {
                target = ally.GetIntVar("target_id");
                if(MovementObjectExists(target) && distance_squared(ally.position, ReadCharacterID(target).position) <= 36.0f)
                    AddPvPCandidate(target, candidates);
            }
        }
        if(target >= 0) { supporting.insertLast(target); weight.insertLast(same_order ? 11 : 4); }
    }
    // Record what the team knows independently of permission to break formation.
    // Shared reports never enter pvp_seen_ids (our own outgoing sight report).
    for(uint i = 0; i < observed.length(); ++i) {
        if(LivePvPOpponent(observed[i])) situation.Notice(observed[i]);
    }
    if(!hostile || !combat_allowed || pvp_prioritize_goal || LobbyEscortHoldFire()) {
        pvp_focus = -1;
        return;
    }
    for(uint i = 0; i < observed.length(); ++i) AddPvPCandidate(observed[i], candidates);
    if(LobbyEscortRecentDamage(this_mo)) AddPvPCandidate(attacked_by_id, candidates);
    AddPvPCandidate(pvp_priority_target, candidates);
    if(DefensiveEscortOrder() && time < lobby_escort_combat_until)
        AddPvPCandidate(lobby_escort_aggressor, candidates);
    float best = 1e20f;
    int next = -1;
    for(uint i = 0; i < candidates.length(); ++i) {
        int id = candidates[i];
        int support = 0;
        for(uint j = 0; j < supporting.length(); ++j) if(supporting[j] == id) support += weight[j];
        float score = distance(this_mo.position, ReadCharacterID(id).position) - min(18, support);
        if(id == pvp_focus) score -= 2.5f;
        if(id == pvp_priority_target) score -= 45.0f;
        if(score < best || (score == best && id < next)) { next = id; best = score; }
    }
    if(next >= 0) {
        pvp_focus = next; pvp_focus_time = time;
        MovementObject@ target = ReadCharacterID(next);
        if(goal != _get_weapon && goal != _struggle) {
            SetGoal(_attack); SetChaseTarget(next);
            target_history.Update(target.position, target.velocity, time);
        }
    } else if(time - pvp_focus_time > 1.5f || !PvPEnemy(pvp_focus)) pvp_focus = -1;
}
