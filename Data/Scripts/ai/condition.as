// Integrated from Overgrowth Online 0.52.0 (crxhvrd, e0aabb90). Apache-2.0.
//-----------------------------------------------------------------------------
//           Name: ai/condition.as
//    Description: The Insane AI: what shape both fighters are in, and what to do about it.
//                 Included by enemycontrol.as. How the body works (aschar.as):
//                 - temp_health is what a knockout takes. It grows back 0.05 a second, up to
//                   permanent_health, which every hit lowers by 0.4 of its damage for good:
//                   backing off pays early in a fight, hardly at all late
//                 - block_health is never above temp_health: a hurt fighter's guard breaks
//                   sooner, so it loses any trade of blows
//                 - a knockout shield swallows a whole bare-handed hit; it never comes back,
//                   and it doesn't stop a blade (blood_health, which doesn't grow back either)
//                 So: count the hits each can still take. Ahead, press, and don't let a hurt
//                 enemy stand back and heal. One hit from going down with health to win back:
//                 get out, heal, come back. Cornered, fight.
//                 Both numbers are on screen for a player too (the bars over the heads).
//-----------------------------------------------------------------------------

bool aio_condition = true;       // Settings > Insane AI "Mind the health"
float aio_my_hits = 3.0f;        // about how many more hits we take...
float aio_foe_hits = 3.0f;       // ...and the enemy we fight
float aio_nerve = 0.0f;          // added to the aggression

float aio_heal_until = 0.0f;     // backing off to heal
float aio_heal_next = 0.0f;
float aio_heal_from = 0.0f;
float aio_heal_dir_next = 0.0f;
vec3 aio_heal_goal;
bool aio_heal_cornered = false;
int aio_heal_count = 0;          // times in this fight
int aio_heal_foe = -1;
float aio_press_log_next = 0.0f;
float aio_foe_last_swing = 0.0f; // when the enemy we fight last attacked anyone
int aio_foe_swing_id = -1;

// The hits `c` can still take from `by`: bare-handed ones eat a shield each, then about 0.4
// of its health; a blade cuts past the shields
float AIOHitsLeft(MovementObject@ c, MovementObject@ by) {
    float hits = c.GetIntVar("ko_shield") + max(0.0f, min(1.0f, c.GetFloatVar("temp_health"))) / 0.4f;

    if(AIOHasBlade(by)) {
        hits = min(hits, max(0.2f, c.GetFloatVar("blood_health")) / 0.5f);
    }

    return hits;
}

float AIOHealable(MovementObject@ c) {
    return max(0.0f, c.GetFloatVar("permanent_health") - c.GetFloatVar("temp_health"));
}

void AIOEndHeal(const string &in why) {
    if(time < aio_heal_until) {
        if(aio_log) AIOLog("heal_end " + why + " after=" + (time - aio_heal_from) + " temp=" + temp_health);
    }

    aio_heal_until = 0.0f;
    aio_breath_until = 0.0f;
    aio_heal_next = time + (why == "healed" ? 4.0f : 7.0f);
    instant_range_change = true;
}

void AIOUpdateCondition(MovementObject@ t) {
    if(t.GetIntVar("state") == _attack_state || aio_foe_swing_id != chase_target_id) {
        aio_foe_swing_id = chase_target_id;
        aio_foe_last_swing = time;
    }

    if(!aio_condition) {
        aio_nerve = 0.0f;
        aio_heal_until = 0.0f;
        return;
    }

    aio_my_hits = AIOHitsLeft(this_mo, t);
    aio_foe_hits = AIOHitsLeft(t, this_mo);

    // Bolder the further ahead we are, careful when the next hit is the last
    aio_nerve = max(-0.2f, min(0.3f, (aio_my_hits - aio_foe_hits) * 0.1f));

    if(aio_foe_hits <= 1.0f && aio_my_hits >= aio_foe_hits) {
        aio_nerve = 0.35f;  // one more lands it
    }

    if(chase_target_id != aio_heal_foe) {
        aio_heal_foe = chase_target_id;
        aio_heal_count = 0;
    }

    float dist = xz_distance(this_mo.position, t.position);
    bool pressed = t.GetIntVar("state") == _attack_state && t.GetIntVar("target_id") == this_mo.GetID();

    if(time < aio_heal_until) {
        if(temp_health >= permanent_health - 0.03f) {
            AIOEndHeal("healed");
        } else if(aio_foe_hits <= 1.0f && aio_my_hits > 1.0f && dist < 4.0f) {
            AIOEndHeal("finish_it");  // an ally got to it meanwhile
        } else if(dist < 2.0f && (pressed || aio_heal_cornered) && time - aio_heal_from > 0.6f) {
            AIOEndHeal(aio_heal_cornered ? "cornered" : "caught");
        }

        return;
    }

    if(time < aio_heal_next || aio_heal_count >= 3 || pressed || !combat_allowed || state != _movement_state || !on_ground ||
            species == _wolf || AIOHasBlade(t)) {
        return;  // (against a blade it isn't this health that runs out)
    }

    float gain = AIOHealable(this_mo);
    float limit = 1.3f * max(0.6f, AIOTrait(aio_tr_breath)) + (aio_allies_near > 0 ? 0.5f : 0.0f);  // allies cover us

    if(gain < 0.2f || aio_my_hits > limit) {
        return;  // not worth it yet, or no longer: what's lost for good doesn't heal
    }

    if(aio_foe_hits <= 1.0f || AIOHealable(t) > gain + 0.1f) {
        return;  // it is worse off: finish it, the rest would do more for it than for us
    }

    ++aio_heal_count;
    aio_heal_from = time;
    aio_heal_until = time + min(7.0f, gain / 0.05f + 0.5f);
    aio_heal_dir_next = 0.0f;
    aio_heal_cornered = false;
    if(aio_log) AIOLog("heal_start temp=" + temp_health + " perm=" + permanent_health + " hits=" + aio_my_hits + " foe_hits=" + aio_foe_hits);
}

// Last word of the tick, over the tempo, the footwork and the openings
void AIOApplyCondition(MovementObject@ t) {
    if(!aio_condition) {
        return;
    }

    if(time < aio_heal_until) {
        aio_breath_until = aio_heal_until;  // (everything that waits for a breather waits for this)
        target_attack_range = 8.0f;
        ai_attacking = false;
        return;
    }

    // It is hurt and stands back to get its breath: that is health we took, don't give it back
    float dist = xz_distance(this_mo.position, t.position);

    if(combat_allowed && aio_foe_hits <= 2.0f && aio_my_hits > 1.0f && AIOHealable(t) > 0.12f && dist > 3.0f && dist < 12.0f &&
            t.GetIntVar("knocked_out") == _awake && t.GetIntVar("state") == _movement_state && !AIODisengaging() &&
            aio_team_state >= 0 && sub_goal != _surround_target && sub_goal != _escape_surround && aio_match != -1) {
        target_attack_range = 0.0f;
        ai_attacking = true;
        aio_tempo_pause_until = 0.0f;

        if(time > aio_press_log_next) {
            aio_press_log_next = time + 3.0f;
            if(aio_log) AIOLog("press_hurt foe_hits=" + aio_foe_hits + " dist=" + dist);
        }
    }
}

// Where to heal: the most open way out, away from every enemy, towards friends
bool AIOHealMovement(vec3 &out move) {
    if(time >= aio_heal_until) {
        return false;
    }

    if(time >= aio_heal_dir_next) {
        aio_heal_dir_next = time + 0.35f;
        vec3 from = GetNavPointPos(this_mo.position);

        if(from == vec3(0.0f)) {
            return false;
        }

        array<vec3> enemies;
        vec3 friends;
        int friend_count = 0;

        for(int i = 0, len = GetNumCharacters(); i < len; ++i) {
            MovementObject@ c = ReadCharacter(i);

            if(c.GetID() == this_mo.GetID() || c.static_char || c.GetIntVar("knocked_out") != _awake ||
                    distance_squared(c.position, this_mo.position) > 400.0f || AIOIsNeutral(c)) {
                continue;
            }

            if(this_mo.OnSameTeam(c)) {
                friends += c.position;
                ++friend_count;
            } else {
                enemies.insertLast(c.position);
            }
        }

        float best = -1000.0f;
        float best_room = 0.0f;

        for(int i = 0; i < 12; ++i) {
            vec3 dir = AIORotateY(vec3(1.0f, 0.0f, 0.0f), i * 0.5236f);
            vec3 end = NavRaycast(from, from + dir * 7.0f);
            float room = xz_distance(end, from);
            float nearest = 20.0f;

            for(uint j = 0; j < enemies.length(); ++j) {
                nearest = min(nearest, xz_distance(end, enemies[j]));
                vec3 at = AIOFlat(enemies[j] - from);

                if(length(at) < 4.0f && length_squared(at) > 0.01f && dot(normalize(at), dir) > 0.5f) {
                    nearest -= 6.0f;  // through it
                }
            }

            float score = nearest + room * 0.5f;

            if(friend_count > 0) {
                score -= xz_distance(end, friends / float(friend_count)) * 0.4f;
            }

            if(score > best) {
                best = score;
                best_room = room;
                aio_heal_goal = end;
            }
        }

        aio_heal_cornered = best_room < 2.0f;
    }

    move = GetMovementToPoint(aio_heal_goal, 0.5f);
    return true;
}
