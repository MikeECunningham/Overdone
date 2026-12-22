// Integrated from Overgrowth Online 0.52.0 (crxhvrd, e0aabb90). Apache-2.0.
// A reply belongs to a particular fighter and a particular opportunity.
// The first five replies are the animations published by aschar.as.
bool aio_learn_habits = false;
enum AIOHabitSituation {
    kHabitDefended, kHabitMiss, kHabitTheirMiss, kHabitTheirBlock,
    kHabitUp, kHabitClose, kHabitFeint, kHabitCount
}
enum AIOHabitMotion {
    kHabitJump = 6, kHabitBack, kHabitLeft, kHabitRight, kHabitGuard, kHabitIdle
}
const array<string> kHabitSituations = {"defended", "miss", "their_miss", "we_blocked", "get_up", "close", "feint"};
const array<string> kHabitReplies = {"", "stationary", "moving", "low", "jump_kick", "grab",
    "jump_away", "back", "left", "right", "guard", "idle"};

class AIOHabitRow {
    int reply;
    int repeats;
    float started = -1.0f;
    vec3 origin;
    vec3 away;
    int animation;
    bool jumped;
    bool guarded;
}

class AIOHabits {
    array<AIOHabitRow> rows;
    int known;

    AIOHabits() { rows.resize(kHabitCount); }
}

// Only publish firsthand streaks of two or more, four bits per situation.
// The table itself lives in AIOFoe and goes away with its fighter epoch.
AIOHabits@ aio_watching;
int aio_habit_target = -1;
int aio_habit_epoch = -1;
int aio_habit_owner = -1;
int aio_habit_known = 0;
float aio_habit_seen = -1.0f;
int aio_habit_miss;
int aio_habit_animation;
int aio_habit_passive;
bool aio_habit_stunned;
bool aio_habit_down;
bool aio_habit_outside;
vec3 aio_habit_position;

void AIOStopWatching() {
    @aio_watching = null;
    aio_habit_target = -1;
    aio_habit_known = 0;
}

void AIOResetHabits() {
    AIOStopWatching();
    for(uint i = 0; i < aio_foes.length(); ++i) {
        if(aio_foes[i] !is null) @aio_foes[i].habits = null;
    }
}

bool AIOWatching(int id) {
    return aio_learn_habits && aio_bind_active && aio_watching !is null && id == aio_habit_target &&
        id == chase_target_id && aio_habit_owner == aio_fighter_epoch && aio_habit_epoch == AIOFighterEpoch(id);
}

void AIOHabitOpen(int situation, MovementObject@ t) {
    AIOHabitRow@ r = aio_watching.rows[situation];
    r.started = time;
    r.origin = t.position;
    r.away = AIOFlat(t.position - this_mo.position);
    if(length_squared(r.away) > 0.001f) r.away = normalize(r.away);
    r.animation = t.GetIntVar("aio_anim_serial");
    r.jumped = false;
    r.guarded = false;
}

// Open at contact, not when block stun expires: a reversal happens inside it.
void AIOHabitContact(AIOAttackRecord@ a, int situation) {
    if(!a.local || a.kind == "throw" || !AIOWatching(a.victim) || a.epoch != aio_habit_epoch) return;
    MovementObject@ t = ReadCharacterID(a.victim);
    if(t.visible && AIOClearLine(this_mo.position, t.position)) AIOHabitOpen(situation, t);
}

void AIOHabitAnswer(int situation, int reply) {
    AIOHabitRow@ r = aio_watching.rows[situation];
    r.started = -1.0f;
    // A consecutive run gives the newest answer veto power even after a long streak.
    if(r.reply != reply) {
        if(aio_log && r.repeats >= 2) AIOLog("habit drop situation=" + kHabitSituations[situation] +
            " reply=" + kHabitReplies[r.reply] + " n=" + r.repeats + " target=" + aio_habit_target);
        r.repeats = 0;
        r.reply = reply;
        aio_watching.known &= ~(15 << (4 * situation));
    }
    ++r.repeats;
    if(r.repeats >= 2) {
        aio_watching.known |= reply << (4 * situation);
        if(aio_log) AIOLog("habit learn situation=" + kHabitSituations[situation] +
            " reply=" + kHabitReplies[reply] + " n=" + r.repeats + " target=" + aio_habit_target);
    }
    aio_habit_known = aio_watching.known;
}

void AIOHabitGrab(int id) {
    if(!AIOWatching(id)) return;
    for(int i = 0; i < kHabitCount; ++i) {
        float start = aio_watching.rows[i].started;
        if(start >= 0.0f && time - start <= 0.8f) AIOHabitAnswer(i, kHabitGrab);
    }
}

void AIOHabitSample(MovementObject@ t, int pose, bool grounded, int serial) {
    bool guard = t.GetBoolVar("active_blocking");
    for(int i = 0; i < kHabitCount; ++i) {
        AIOHabitRow@ r = aio_watching.rows[i];
        if(r.started < 0.0f) continue;
        float age = time - r.started;
        if(age > 0.8f) {
            AIOHabitAnswer(i, r.jumped ? kHabitJump : (r.guarded ? kHabitGuard : kHabitIdle));
            continue;
        }
        if(serial != r.animation) {
            AIOHabitAnswer(i, t.GetIntVar("aio_anim_kind"));
            continue;
        }
        // Don't count recoil or the tail of the missed swing as footwork.
        if(pose != _movement_state) {
            r.origin = t.position;
            continue;
        }
        if(guard && age > 0.1f) r.guarded = true;
        vec3 delta = AIOFlat(t.position - r.origin);
        float back = dot(delta, r.away);
        if(!grounded) {
            if(t.velocity.y > 1.0f && back >= 0.0f) r.jumped = true;
            continue;  // a kick may yet start in the air
        }
        if(r.jumped || age < 0.1f) continue;
        // Their left is our right. Use their displacement, not a change of
        // bearing caused by our own circling. Steps and rolls share a bin.
        float left = dot(delta, vec3(-r.away.z, 0.0f, r.away.x));
        if(back > 0.48f && back >= abs(left)) AIOHabitAnswer(i, kHabitBack);
        else if(abs(left) > 0.48f && abs(left) > abs(back)) AIOHabitAnswer(i, left > 0.0f ? kHabitLeft : kHabitRight);
    }
}

void AIOWatchHabits(MovementObject@ t) {
    if(!aio_bind_active || aio_watch is null || this_mo.controlled || !combat_allowed ||
            !t.visible || t.GetIntVar("knocked_out") != _awake || distance_squared(this_mo.position, t.position) > 100.0f) {
        AIOStopWatching();
        return;
    }
    bool fresh = aio_watching is null || aio_habit_target != t.GetID() || aio_habit_owner != aio_fighter_epoch ||
        aio_habit_epoch != aio_engaged_epoch || time - aio_habit_seen > 0.2f;
    if(!fresh && time - aio_habit_seen < 0.05f) return;
    if(!AIOClearLine(this_mo.position, t.position)) {
        AIOStopWatching();
        return;
    }
    int pose = t.GetIntVar("state");
    bool down = pose == _ragdoll_state || pose == _ground_state;
    bool grounded = t.GetBoolVar("on_ground");
    int serial = t.GetIntVar("aio_anim_serial");
    int miss = t.GetIntVar("aio_miss_serial");
    bool stunned = t.GetFloatVar("block_stunned") > 0.0f && t.GetIntVar("block_stunned_by_id") == this_mo.GetID();
    float dist = distance(this_mo.position, t.position);
    float reach = AIOReach(GetCharPrimaryWeapon(t));
    if(fresh) {
        AIOFoe@ f = AIOFoeFor(t.GetID());
        if(f.habits is null) @f.habits = AIOHabits();
        @aio_watching = f.habits;
        aio_habit_target = f.id;
        aio_habit_epoch = f.epoch;
        aio_habit_owner = aio_fighter_epoch;
        aio_habit_known = aio_watching.known;
        aio_habit_outside = dist > reach;
    }
    if(fresh || down) {
        for(int i = 0; i < kHabitCount; ++i) aio_watching.rows[i].started = -1.0f;
    } else {
        // Include an opener already playing on the first sample in reach
        // or on their feet. A new miss/block window starts AFTER that swing.
        if(aio_habit_down) {
            AIOHabitOpen(kHabitUp, t);
            aio_watching.rows[kHabitUp].animation = aio_habit_animation;
        }
        if(aio_habit_outside && dist <= reach) {
            if(grounded && on_ground && dot(this_mo.position - aio_habit_position, t.position - this_mo.position) > 0.0f) {
                AIOHabitOpen(kHabitClose, t);
                aio_watching.rows[kHabitClose].animation = aio_habit_animation;
            }
            aio_habit_outside = false;
        }
        AIOHabitSample(t, pose, grounded, serial);
        if(!t.network_proxy) {
            if(miss != aio_habit_miss && t.GetIntVar("aio_miss_target") == this_mo.GetID()) AIOHabitOpen(kHabitTheirMiss, t);
            if((stunned && !aio_habit_stunned) || (aio_passive_serial != aio_habit_passive &&
                    aio_passive_attacker == t.GetID())) AIOHabitOpen(kHabitTheirBlock, t);
        }
    }
    if(dist > reach + 0.35f) aio_habit_outside = true;
    aio_habit_position = this_mo.position;
    aio_habit_seen = time;
    aio_habit_down = down;
    aio_habit_miss = miss;
    aio_habit_animation = serial;
    aio_habit_passive = aio_passive_serial;
    aio_habit_stunned = stunned;
}

// Read only at a decision. Never copy a borrowed prediction into our history.
int AIOHabitFromAlly(MovementObject@ t, int situation) {
    if(!aio_team) return 0;
    for(int i = 0, n = GetNumCharacters(); i < n; ++i) {
        MovementObject@ ally = ReadCharacter(i);
        if(ally.GetID() == this_mo.GetID() || ally.network_proxy || ally.controlled || ally.static_char ||
                distance_squared(ally.position, this_mo.position) > 225.0f || !this_mo.OnSameTeam(ally) ||
                !ally.HasVar("aio_habit_known") || ally.GetIntVar("aio_habit_target") != t.GetID()) continue;
        int reply = (ally.GetIntVar("aio_habit_known") >> (4 * situation)) & 15;
        if(reply == 0 || ally.GetIntVar("aio_habit_epoch") != aio_habit_epoch ||
                ally.GetIntVar("aio_habit_owner") != ally.GetIntVar("aio_fighter_epoch") ||
                !ally.GetBoolVar("aio_learn_habits") || !ally.GetBoolVar("aio_bind_active") ||
                ally.GetIntVar("knocked_out") != _awake || ally.GetIntVar("state") == _ragdoll_state ||
                ally.GetFloatVar("time") - ally.GetFloatVar("aio_habit_seen") > 0.15f) continue;
        if(AIOClearLine(ally.position, t.position)) return reply;
    }
    return 0;
}

void AIOReadHabit(AIOExchange@ p, MovementObject@ t, bool guarded) {
    if((p.incoming && (!p.whiff || p.pending)) || !AIOWatching(t.GetID()) || !t.visible ||
            time - aio_habit_seen > 0.15f) return;
    // Prefer the most recent specific cue over the approach. Even before a
    // block, its likely cost matters when choosing to wear down a guard.
    int cue = -1;
    float latest = -1.0f;
    for(int i = 0; i < kHabitCount; ++i) {
        float start = aio_watching.rows[i].started;
        if(start < 0.0f || time - start > 0.8f) continue;
        if(cue == -1 || cue == kHabitClose || (i != kHabitClose && start >= latest)) {
            cue = i;
            latest = start;
        }
    }
    if(cue == -1 && !guarded) return;
    bool anticipate = cue == -1;
    if(anticipate) cue = kHabitDefended;
    AIOHabitRow@ r = aio_watching.rows[cue];
    int reply = r.reply;
    float weight = min(1.0f, 0.6f + 0.2f * float(r.repeats - 2));
    if(r.repeats < 2) {
        reply = AIOHabitFromAlly(t, cue);
        if(r.repeats != 0 && r.reply != reply) return;  // a local contradiction wins
        weight = 0.35f;
    }
    if(reply == 0 || (anticipate && reply > kHabitGrab)) return;
    p.cue = cue;
    p.reply = reply;
    p.confidence = weight;
    p.anticipate = anticipate;
}

bool AIOHabitChase(AIOExchange@ p) {
    return p.reply == kHabitBack || p.reply == kHabitJump;
}

// Keep the normal offers, legality and timing. The forecast only changes
// the prices of a commitment, a pause, a sidestep or a second wind-up.
void AIOScoreHabit(AIOExchange@ p, float urge, bool following) {
    float w = p.confidence;
    if(p.reply <= kHabitGrab) {
        p.chain_cost = 2.4f * w;
        if(!p.anticipate) {
            p.strike_bias = -1.8f * w;
            p.Offer("wait", "counter", 0.55f + w * (following ? 4.5f : 3.2f));
        }
        if(p.reply == kHabitGrab) p.feint_bonus = 1.8f * w;
    } else if(p.reply == kHabitLeft || p.reply == kHabitRight) {
        p.strike_bias = -w;
        p.Offer("circle", "cut_off", 0.65f + w * (following ? 5.0f : 3.2f) + 0.2f * urge);
    } else if(p.reply == kHabitGuard) {
        p.feint_bonus = 1.5f * w;
        p.strike_bias = -0.6f * w;
    } else if(p.reply == kHabitIdle || AIOHabitChase(p)) {
        p.strike_bias = 0.75f * w;
    }
}
