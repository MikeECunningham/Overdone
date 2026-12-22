// Integrated from Overgrowth Online 0.52.0 (crxhvrd, e0aabb90). Apache-2.0.
//-----------------------------------------------------------------------------
//           Name: ai/exits.as
//    Description: The Insane AI: getting up, rolling and stepping out of the way. Included by
//                 enemycontrol.as.
//                 - one judgement behind every way out: where is everybody when we pass and
//                   when we arrive, what do they hold, is there room. It used to be "away from
//                   the nearest one, left or right by a coin", often into the next one
//                 - the guard goes to whoever's blow lands first of those in front of us, not
//                   only to the one we are after (same timing, same skill)
//                 - stepping aside from a blow dodges nothing (the body only asks how far we
//                   are) and turns the guard away: get out of its reach, or stand and take it
//                   on the guard
//-----------------------------------------------------------------------------

bool aio_exit_judge = false;        // Settings > Insane AI "Judge every dodge", aio_exit_judgment
const float kExitLength = 4.0f;     // a roll: half a second, about 4 m
const float kExitTime = 0.5f;
float aio_wake_dir_next = 0.0f;
vec3 aio_wake_dir;
float aio_exit_log_next = 0.0f;
int aio_defend_id = -1;
float aio_step_dir_next = 0.0f;
vec3 aio_step_dir;

class AIOThreat {
    vec3 pos;
    vec3 vel;
    float reach;
    float weight;
}

void AIOReadThreats(array<AIOThreat@> &inout threats) {
    array<int> nearby;
    GetCharactersInSphere(this_mo.position, 8.0f, nearby);

    for(uint i = 0; i < nearby.length(); ++i) {
        if(nearby[i] == this_mo.GetID()) {
            continue;
        }

        MovementObject@ c = ReadCharacterID(nearby[i]);

        if(c.static_char || this_mo.OnSameTeam(c) || c.GetIntVar("knocked_out") != _awake || AIOIsNeutral(c)) {
            continue;
        }

        AIOThreat t;
        t.pos = AIOFlat(c.position);
        t.vel = AIOFlat(c.velocity);
        t.reach = AIOReach(GetCharPrimaryWeapon(c)) + 0.3f;
        t.weight = AIOHasBlade(c) ? 2.0f : 1.0f;
        int c_state = c.GetIntVar("state");

        if(c_state == _ragdoll_state || c_state == _ground_state) {
            t.weight *= 0.3f;
        } else if(c_state == _attack_state) {
            t.weight *= 1.5f;
        }

        threats.insertLast(t);
    }
}

// Higher is safer; below -2 somebody reaches us on the way
float AIOExitScore(const vec3 &in dir, array<AIOThreat@> &in threats) {
    vec3 from = AIOFlat(this_mo.position);
    float score = 0.0f;

    for(uint i = 0; i < threats.length(); ++i) {
        AIOThreat@ t = threats[i];
        float start = distance(t.pos, from);

        for(int k = 1; k <= 3; ++k) {
            float part = k / 3.0f;
            float gap = distance(t.pos + t.vel * (kExitTime * part), from + dir * (kExitLength * part));

            // (it is on us already: what counts is that we get further from it)
            if(gap < t.reach && gap < start) {
                score -= (t.reach - gap) * 1.5f * t.weight;
            }

            if(k == 3) {
                score += min(gap, 6.0f) * 0.35f * t.weight / threats.length();
                score -= max(0.0f, t.reach - gap) * 2.0f * t.weight;
            }
        }
    }

    return score;
}

// The safest way within `spread` of `prefer` with room for it. False: there is none
bool AIOBestExit(const vec3 &in prefer, float spread, bool falling, vec3 &out best_dir) {
    array<AIOThreat@> threats;
    AIOReadThreats(threats);
    float best = -1000.0f;
    int steps = int(spread / 0.45f + 0.5f);
    vec3 drift = AIOFlat(this_mo.velocity);
    bool drifts = falling && length(drift) > 1.0f;

    for(int i = -steps; i <= steps; ++i) {
        float angle = steps == 0 ? 0.0f : spread * i / steps;
        vec3 dir = AIORotateY(prefer, angle);
        vec3 real = drifts ? normalize(dir * 0.9f + normalize(drift)) : dir;  // (WakeUp blends it so)

        if(!AIORollRoom(real)) {
            continue;
        }

        float score = AIOExitScore(real, threats) - abs(angle) * 0.15f + RangedRandomFloat(0.0f, 0.25f);

        if(score > best) {
            best = score;
            best_dir = dir;
        }
    }

    if(aio_log && best > -1000.0f && time > aio_exit_log_next) {
        aio_exit_log_next = time + 1.0f;
        AIOLog((falling ? "exit wake" : "exit roll") + " enemies=" + threats.length() + " score=" + best);
    }

    return best > -1000.0f;
}

// For the callers that had a direction of their own
vec3 AIOExitOr(const vec3 &in prefer, float spread, const vec3 &in usual) {
    vec3 dir;
    return aio_exit_judge && AIOBestExit(prefer, spread, false, dir) ? dir : usual;
}

// Getting up (asked every frame on the ground)
bool AIOWakeDir(const vec3 &in away, vec3 &out dir) {
    if(time >= aio_wake_dir_next) {
        aio_wake_dir_next = time + 0.12f;

        if(!AIOBestExit(away, 3.0f, true, aio_wake_dir)) {
            aio_wake_dir = vec3(0.0f);
        }
    }

    dir = aio_wake_dir;
    return dir != vec3(0.0f);
}

// Whose blow to guard against: the one we are after if it swings at us, else the first to land
// among those we can see swinging
int AIODefendId() {
    if(!aio_exit_judge || chase_target_id == -1) {
        return chase_target_id;
    }

    MovementObject@ chased = ReadCharacterID(chase_target_id);

    if(chased.GetIntVar("state") == _attack_state && chased.GetIntVar("target_id") == this_mo.GetID()) {
        return chase_target_id;
    }

    array<int> nearby;
    GetCharactersInSphere(this_mo.position, 4.0f, nearby);
    vec3 front = AIOFlat(this_mo.GetFacing());
    int best = chase_target_id;
    float soonest = 10.0f;

    for(uint i = 0; i < nearby.length(); ++i) {
        if(nearby[i] == this_mo.GetID() || nearby[i] == chase_target_id) {
            continue;
        }

        MovementObject@ c = ReadCharacterID(nearby[i]);

        if(c.GetIntVar("state") != _attack_state || c.GetIntVar("target_id") != this_mo.GetID() || this_mo.OnSameTeam(c) ||
                dot(front, AIOFlat(c.position - this_mo.position)) < 0.0f) {
            continue;
        }

        float lands = c.rigged_object().anim_client().GetTimeUntilEvent("attackimpact");

        if(lands >= 0.0f && lands < soonest) {
            soonest = lands;
            best = nearby[i];
        }
    }

    return best;
}

// Backing off from its blow. True: `move` is settled
bool AIOStepFromBlow(MovementObject@ t, const vec3 &in wanted, vec3 &out move) {
    if(!aio_exit_judge) {
        return false;
    }

    vec3 away = AIOFlat(this_mo.position - t.position);
    float dist = length(away);

    if(dist < 0.1f) {
        return false;
    }

    away /= dist;
    float lands = t.rigged_object().anim_client().GetTimeUntilEvent("attackimpact");
    float closing = dot(AIOFlat(t.velocity), away);
    float leaving = dot(AIOFlat(this_mo.velocity), away) * 0.4f + run_speed * 0.6f;
    float reach = AIOReach(GetCharPrimaryWeapon(t));

    if(dist + (leaving - closing) * lands > reach + 0.3f) {
        if(AIONearbyEnemies(5.0f) > 1) {  // not back into the next one
            if(time >= aio_step_dir_next) {
                aio_step_dir_next = time + 0.15f;
                aio_step_dir = AIOExitOr(away, 0.9f, away);
            }

            away = aio_step_dir;
        }

        move = length_squared(AIOFlat(wanted)) > 0.01f ? away * length(AIOFlat(wanted)) : away;
        return true;  // out of its reach in time
    }

    // (with a second one beside us, standing still only lets it come round)
    if(!AIOHasBlade(t) && block_health > 0.35f && AIONearbyEnemies(4.0f) <= 1) {
        move = vec3(0.0f);
        return true;  // on the guard, facing it
    }

    return false;
}
