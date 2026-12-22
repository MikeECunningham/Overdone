// Integrated from Overgrowth Online 0.52.0 (crxhvrd, e0aabb90). Apache-2.0.
//-----------------------------------------------------------------------------
//           Name: ai/roles.as
//    Description: The Insane AI: who does what when several fight one enemy. Included by
//                 enemycontrol.as.
//                 - eyes: the one it is looking at. Keeps it looking, strikes when it can, and
//                   waits a moment for the one behind so that they hit together
//                 - rear: goes round behind it and strikes there
//                 - cut: stands on the open side, and when it runs, runs to where it is going
//                 - the rest keep further out until a place is free
//                 - nobody attacks down a lane an ally is already attacking in
//                 Nobody gives orders: each works out the same answer from where everybody
//                 stands. A player on our side that it looks at is its eyes.
//                 Turns (how many strike at once) stay as they were in brain.as
//-----------------------------------------------------------------------------

bool aio_roles = false;             // Settings > Insane AI "Team roles", aio_team_roles

enum AIORole {kRoleNone, kRoleEyes, kRoleRear, kRoleCut, kRoleSpare}
const array<string> kRoleNames = {"none", "eyes", "rear", "cut", "spare"};
const float kRoleTogether = 2.5f;   // how long one waits for the other to get into place

int aio_role = kRoleNone;           // (allies read both)
int aio_role_target = -1;
int aio_role_rear = -1;             // who is behind it
float aio_role_next = 0.0f;
float aio_role_since = 0.0f;
float aio_role_side = 1.0f;         // the open side, for the one that cuts it off

void AIOSetRole(int role, int target) {
    if(role != aio_role || target != aio_role_target || time > aio_role_since + 7.0f) {
        if(aio_log && (role != aio_role || target != aio_role_target)) AIOLog("role " + kRoleNames[role] + " target=" + target);
        aio_role_since = time;      // (a new role, or the next time they go in together)
    }

    aio_role = role;
    aio_role_target = target;
}

int AIOKeptRole(MovementObject@ c, int target) {
    return c.GetIntVar("aio_role_target") == target ? c.GetIntVar("aio_role") : kRoleNone;
}

void AIOUpdateRoles(MovementObject@ t) {
    // (only with more of us than of them: going round it in an even fight leaves a friend alone)
    if(!aio_roles || !aio_group || !combat_allowed || aio_team_state < 1) {
        aio_role = kRoleNone;
        aio_role_target = -1;
        return;
    }

    if(time < aio_role_next && aio_role_target == t.GetID()) {
        return;
    }

    aio_role_next = time + 0.35f;
    int t_id = t.GetID();
    vec3 at = AIOFlat(t.position);
    vec3 front = AIOFlat(t.GetFacing());
    front = length_squared(front) > 0.01f ? normalize(front) : vec3(0.0f, 0.0f, 1.0f);

    array<int> ids;
    int eyes = -1;
    float eyes_score = -100.0f;
    bool player_eyes = false;

    for(int i = 0, len = GetNumCharacters(); i < len; ++i) {
        MovementObject@ c = ReadCharacter(i);
        int id = c.GetID();

        if(id == t_id || c.static_char || c.GetIntVar("knocked_out") != _awake || c.GetIntVar("state") == _ragdoll_state ||
                !this_mo.OnSameTeam(c) || distance_squared(c.position, t.position) > 100.0f) {
            continue;
        }

        vec3 rel = AIOFlat(c.position) - at;
        float d = length(rel);
        float ahead = d > 0.1f ? dot(rel / d, front) : 1.0f;

        if(c.controlled) {
            if(d < 5.0f && ahead > 0.3f) {
                player_eyes = true;
            }

            continue;
        }

        if(id != this_mo.GetID() && (!AIOIsAIOBrain(c) || !c.HasVar("aio_roles") || !c.GetBoolVar("aio_roles") ||
                c.GetIntVar("chase_target_id") != t_id || c.QueryIntFunction("int IsAggro()") != 1)) {
            continue;
        }

        ids.insertLast(id);
        float score = ahead * 2.0f - d * 0.3f + (AIOKeptRole(c, t_id) == kRoleEyes ? 0.6f : 0.0f) -
            (c.GetFloatVar("temp_health") < 0.4f ? 1.2f : 0.0f);

        if(score > eyes_score) {
            eyes_score = score;
            eyes = id;
        }
    }

    if(player_eyes) {
        eyes = -1;
    }

    if(int(ids.length()) + (player_eyes ? 1 : 0) < 2) {
        AIOSetRole(kRoleNone, t_id);
        aio_role_rear = -1;
        return;
    }

    // Behind it, then its open side: the nearest of those left, keeping a role once taken
    vec3 side = vec3(-front.z, 0.0f, front.x);
    vec3 nav = GetNavPointPos(t.position);

    if(nav != vec3(0.0f)) {
        float one = distance(nav, NavRaycast(nav, nav + side * 6.0f));
        float other = distance(nav, NavRaycast(nav, nav - side * 6.0f));

        if(abs(one - other) > 1.0f) {
            aio_role_side = one > other ? 1.0f : -1.0f;
        }
    }

    int rear = AIONearestFor(ids, at - front * 2.2f, kRoleRear, t_id, eyes, -1);
    int cut = AIONearestFor(ids, at + side * aio_role_side * 2.5f, kRoleCut, t_id, eyes, rear);
    aio_role_rear = rear;
    int me = this_mo.GetID();
    AIOSetRole(me == eyes ? kRoleEyes : (me == rear ? kRoleRear : (me == cut ? kRoleCut : kRoleSpare)), t_id);
}

int AIONearestFor(const array<int> &in ids, const vec3 &in spot, int role, int target, int taken, int taken_too) {
    int best = -1;
    float best_dist = 1000.0f;

    for(uint i = 0; i < ids.length(); ++i) {
        if(ids[i] == taken || ids[i] == taken_too) {
            continue;
        }

        MovementObject@ c = ReadCharacterID(ids[i]);
        float d = xz_distance(c.position, spot) - (AIOKeptRole(c, target) == role ? 1.0f : 0.0f);

        if(d < best_dist) {
            best_dist = d;
            best = ids[i];
        }
    }

    return best;
}

// An ally attacks it from where we would, and is nearer
bool AIOLaneTaken(MovementObject@ t) {
    vec3 mine = AIOFlat(this_mo.position - t.position);
    float d = length(mine);

    if(d < 1.2f) {
        return false;
    }

    for(int i = 0, len = GetNumCharacters(); i < len; ++i) {
        MovementObject@ c = ReadCharacter(i);

        if(c.GetID() == this_mo.GetID() || c.GetID() == t.GetID() || !this_mo.OnSameTeam(c) || c.GetIntVar("knocked_out") != _awake ||
                (!c.controlled && (!AIOIsAIOBrain(c) || c.GetIntVar("aio_attack_slot_target") != t.GetID()))) {
            continue;
        }

        vec3 its = AIOFlat(c.position - t.position);
        float its_d = length(its);

        if(its_d > 0.1f && its_d < d - 0.2f && its_d < 4.0f && dot(its / its_d, mine / d) > 0.82f) {
            return true;
        }
    }

    return false;
}

AISubGoal AIORoleSubGoal(AISubGoal picked, MovementObject@ t, float dist) {
    if(!aio_roles || aio_role == kRoleNone || aio_role_target != t.GetID()) {
        return picked;
    }

    bool attacking = picked == _rush_and_attack || picked == _wait_and_attack;
    bool early = time < aio_role_since + kRoleTogether;
    bool busy = t.GetIntVar("state") != _movement_state;

    if(aio_role == kRoleEyes) {
        if(attacking && early && !busy && aio_role_rear != -1 && MovementObjectExists(aio_role_rear)) {
            MovementObject@ rear = ReadCharacterID(aio_role_rear);

            if(!AIOCantBlockFrom(t, rear.position) && xz_distance(rear.position, t.position) < 8.0f) {
                return _provoke_attack;  // (it is on its way round)
            }
        }
    } else if(aio_role == kRoleSpare) {
        if(attacking && !busy) {
            return _surround_target;
        }
    } else {
        bool placed = AIOCantBlockFrom(t, this_mo.position);

        if(placed && dist < 4.0f && dont_attack_before <= time) {
            return _rush_and_attack;
        }

        if(!placed && early && !busy && dist < 8.0f) {
            return _surround_target;
        }
    }

    return attacking && AIOLaneTaken(t) ? _surround_target : picked;
}

// AIOSurroundMovement: our place round it. False: the usual ring
bool AIORolePlace(MovementObject@ t, float &out deg, float &out radius) {
    radius = 2.7f;
    deg = 180.0f;

    if(!aio_roles || aio_role < kRoleRear || aio_role_target != t.GetID()) {
        return false;
    }

    if(aio_role == kRoleCut) {
        deg = 115.0f * aio_role_side;
    } else if(aio_role == kRoleSpare) {
        deg = -75.0f * aio_role_side;
        radius = 4.2f;
    }

    return true;
}

// It runs: the one who cuts it off goes where it will be
bool AIOCutOff(MovementObject@ t, vec3 &out spot) {
    if(!aio_roles || (aio_role != kRoleCut && aio_role != kRoleRear) || aio_role_target != t.GetID() || !t.GetBoolVar("on_ground")) {
        return false;
    }

    vec3 vel = AIOFlat(t.velocity);
    float speed = length(vel);
    vec3 to_us = AIOFlat(this_mo.position - t.position);

    if(speed < 3.5f || dot(vel, to_us) > 0.0f && length(to_us) < 3.0f) {
        return false;
    }

    float ahead = min(1.2f, length(to_us) / max(run_speed, 1.0f));
    vec3 from = GetNavPointPos(t.position);

    if(from == vec3(0.0f)) {
        return false;
    }

    vec3 lateral = normalize(vec3(-vel.z, 0.0f, vel.x)) * (aio_role == kRoleCut ? aio_role_side : 0.0f);
    spot = NavRaycast(from, from + vel * ahead + lateral);
    return spot != vec3(0.0f);
}
