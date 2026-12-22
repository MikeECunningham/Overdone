// Integrated from Overgrowth Online 0.52.0 (crxhvrd, e0aabb90). Apache-2.0.
// One ground decision from the approach through ChooseAttack. Only a bound
// start can arm a second strike, and only its own result can release it.
bool aio_judge_exchange = false;
const array<string> kGroundChoices = {"stationary", "moving", "low"};

int AIOGroundSlot(const string &in kind) {
    for(int i = 0; i < 3; ++i) if(kind == kGroundChoices[i]) return i;
    return -1;
}

class AIOExchange {
    string option;
    string why;
    string first;
    string second;
    float score;
    float until;
    float tip;
    float side;
    bool hold;
    bool circle;
    int openings;
    int band;
    bool duck;
    bool weak;
    bool incoming;
    bool pending;
    float impact;
    float dist;
    bool blocking;
    bool whiff;
    int weapon;
    int their_weapon;
    int cue;
    int reply;
    bool anticipate;
    float confidence;
    float strike_bias;
    float chain_cost;
    float feint_bonus;

    void Offer(const string &in action, const string &in reason, float value) {
        value += AIOMisjudge();  // (the less skilled, the further off)
        if(option == "" || value > score + 0.06f || (abs(value - score) <= 0.06f && rand() % 2 == 0)) {
            option = action;
            why = reason;
            score = value;
        }
    }
}

AIOExchange@ aio_exchange;
AIOExchange@ aio_prepared_exchange;
string aio_combo_option;
int aio_exchange_id = -1;
int aio_seen_miss = -1;
float aio_quiet_since = 0.0f;
float aio_miss_until = 0.0f;
int aio_combo_serial = -1;
string aio_follow;
float aio_follow_until = 0.0f;
float aio_block_at_start = 0.0f;
bool aio_saw_answer = false;

void AIOClearExchange() {
    @aio_exchange = null;
    @aio_prepared_exchange = null;
    aio_exchange_id = -1;
    aio_seen_miss = -1;
    aio_miss_until = 0.0f;
    aio_combo_serial = -1;
    aio_follow = "";
    aio_follow_until = 0.0f;
}

bool AIOJudgingGround(MovementObject@ t) {
    return aio_judge_exchange && aio_bind_active && on_ground && t.GetBoolVar("on_ground") &&
        t.GetIntVar("state") != _ragdoll_state && t.GetIntVar("knocked_out") == _awake;
}

bool AIOHasExchange() {
    return aio_judge_exchange && aio_exchange !is null && aio_exchange_id == chase_target_id;
}

// Costs are in units of roughly one clean hit. Shrink small samples toward
// the foe's overall rate. A reversal is an extra cost, not another block.
class AIOGroundMove {
    string choice;
    string kind;
    float impact;
    float prepare;
    float risk;
    float score;
}

array<AIOGroundMove@> AIOGroundMoves(MovementObject@ t, bool bound, bool guarded, float incoming, float approach) {
    array<AIOGroundMove@> moves;
    AIOFoe@ f = AIOFoeFor(t.GetID());
    bool duck = t.GetFloatVar("duck_amount") >= 0.5f;
    bool close = distance(this_mo.position, t.position) < GetCloseAttackRange();
    float prior = aio_adapt ? (f.blocked + 0.6f) / (f.attempts + 2.0f) : 0.3f;
    for(int i = 0; i < 3; ++i) {
        AIOGroundMove@ m = AIOGroundMove();
        m.choice = kGroundChoices[i];
        string path;
        m.kind = bound ? AIOResolveAttack(m.choice, path) : AIOResolveAttack(m.choice, path, t);
        int slot = AIOGroundSlot(m.kind);
        if(slot < 0 || path == "") continue;
        AIOAtk@ a = AIOAtkFor(m.choice, close, path);
        if(duck && a.height == _high) continue;
        m.impact = a.impact;
        m.prepare = a.prepare;
        float tries = aio_adapt ? f.ground_tries[slot] : 0.0f;
        float block = aio_adapt ? (f.ground_blocks[slot] + 2.0f * prior) / (tries + 2.0f) : prior;
        float passive = aio_adapt ? f.ground_passive[slot] / (tries + 2.0f) : 0.0f;
        float reversals = slot == 0 ? f.rev_stationary : (slot == 1 ? f.rev_moving : f.rev_low);
        float thrown = aio_adapt ? (reversals + 0.5f * f.reversed) / (tries + 0.5f * f.attempts + 1.0f) : 0.0f;
        float arrival = approach + a.impact;
        float prepare = approach + max(0.0f, a.prepare);
        if(!t.network_proxy) {
            float active = t.GetBoolVar("active_blocking") ? t.GetFloatVar("active_block_duration") : 0.0f;
            if(active > prepare) {
                block = 1.0f;
            } else if(active + t.GetFloatVar("active_block_recharge") > prepare) {
                block = 0.0f;
                thrown = 0.0f;
            }
        }
        m.risk = guarded ? block * 1.4f + passive * 0.65f + thrown * 1.8f : 0.0f;
        m.score = 1.0f - m.risk + (0.4f - a.impact) * 1.6f;
        if(incoming >= 0.0f) m.score += arrival + 0.04f < incoming ? 1.2f : -5.0f;
        if(m.kind == aio_prev_attack) m.score -= aio_prev_attack == aio_prev_attack2 ? 100.0f : 0.32f;
        if(aio_force_low && m.kind == "low") m.score += 1.0f;
        moves.insertLast(m);
    }
    return moves;
}

// At bind time the body may have selected a different victim, mirror or
// close variant. Keep the plan if still legal, else take the best legal move.
string AIOExchangeAttack(MovementObject@ t) {
    @aio_prepared_exchange = null;
    if(AIOHasExchange() && target_id == aio_exchange_id) @aio_prepared_exchange = aio_exchange;
    string planned = aio_prepared_exchange is null ? "" : aio_prepared_exchange.first;
    array<AIOGroundMove@> moves = AIOGroundMoves(t, true, !AIOCantBlockFrom(t, this_mo.position), -1.0f, 0.0f);
    float best = -1.0e6f;
    string choice = "stationary";
    for(uint i = 0; i < moves.length(); ++i) {
        AIOGroundMove@ m = moves[i];
        if(m.choice == planned && m.score > -50.0f) return planned;
        if(m.score > best) {
            choice = m.choice;
            best = m.score;
        }
    }
    return choice;
}

void AIOScoreExchange(AIOExchange@ p, MovementObject@ t, float dist, float incoming) {
    float approach = max(0.0f, dist - GetAttackRange()) / 5.0f;
    bool guarded = p.openings == 0 && !p.incoming && t.GetIntVar("tethered") == _TETHERED_FREE;
    bool last = aio_condition && aio_my_hits <= 1.0f;
    float quiet = time - aio_quiet_since;
    float urge = min(8.0f, quiet * 0.7f) + AIOAggressionBonus();
    if(aio_condition && aio_my_hits > aio_foe_hits) urge += 0.2f;
    if(last) urge -= 0.45f;
    if(guarded && aio_weapon_sense && !AIOIsBlade(p.weapon) && AIOIsBlade(p.their_weapon)) urge -= 1.0f;

    if(aio_learn_habits) AIOReadHabit(p, t, guarded);
    bool follow = time < aio_follow_until && !p.incoming;
    bool chase = p.confidence > 0.0f && AIOHabitChase(p);
    array<AIOGroundMove@> moves = AIOGroundMoves(t, false, guarded, incoming, approach);
    AIOGroundMove@ best;
    for(uint i = 0; i < moves.length(); ++i) {
        AIOGroundMove@ m = moves[i];
        if(chase && m.kind == "moving") m.score += 1.4f * p.confidence;
        if(best is null || m.score > best.score + 0.06f ||
                (abs(m.score - best.score) <= 0.06f && rand() % 2 == 0)) @best = m;
        if(follow && !chase && m.choice == aio_follow && m.score > -50.0f) {
            @best = m;
            break;
        }
    }
    p.Offer("wait", p.incoming ? "incoming" : "reach", last ? 0.85f : 0.55f);
    if(best is null) return;
    p.first = best.choice;
    p.impact = best.impact;
    if(AIOScoreBlades(p, t, best, dist, incoming, approach)) return;
    if(p.incoming && !p.whiff && approach + best.impact + 0.04f >= incoming) return;

    bool following = follow && (best.choice == aio_follow || (chase && best.score > -50.0f));
    if(p.confidence > 0.0f) AIOScoreHabit(p, urge, following);
    if(following) {
        // Start so blockprepare falls just after the active window closes.
        float delay = t.GetFloatVar("active_block_duration") - max(0.0f, best.prepare) + 0.025f;
        if(p.blocking && guarded && delay > 0.0f) {
            p.until = time + min(0.3f, delay);
            p.Offer("circle", "drawn", 4.0f);
        } else {
            p.Offer("strike", "follow", 4.0f + p.strike_bias);
        }
        return;
    }

    string why = p.whiff ? "miss" : (p.incoming ? "first" : (p.openings != 0 ? "open" : (quiet > 1.5f ? "stall" : "risk")));
    float gain = p.whiff || p.openings != 0 || incoming >= 0.0f ? 2.0f : urge;
    p.Offer("strike", why, best.score + gain - approach + p.strike_bias);
    if(!guarded || p.whiff) return;

    if(dist >= p.tip - 0.22f && dist < p.tip + 1.3f) {
        p.Offer("circle", "guard", 0.65f + min(0.45f, best.risk * 0.5f) + urge * 0.2f);
    }
    AIOGroundMove@ next;
    for(uint i = 0; i < moves.length(); ++i) {
        AIOGroundMove@ m = moves[i];
        if(m.kind == best.kind) continue;
        if(next is null || m.impact + m.risk * 0.2f < next.impact + next.risk * 0.2f) @next = m;
    }
    if(next is null) return;
    p.second = next.choice;
    if(p.weak && max(best.impact, next.impact) <= 0.5f) {
        p.Offer("wear", "weak", 1.65f + urge - best.risk - (best.impact + next.impact) * 0.45f - p.chain_cost);
    }
    AIOFoe@ f = AIOFoeFor(t.GetID());
    if(aio_feint > 0.0f && aio_adapt && !p.blocking && best.prepare > 0.04f &&
            (f.early_blocks > f.ignored_feints + 0.25f || p.feint_bonus > 0.0f) && time >= aio_follow_until) {
        p.Offer("feint", "answers", 1.25f + urge - 0.3f * next.risk + p.feint_bonus);
    }
}

// UpdateBrain, before the subgoal switch. Reconsider promptly on a change
// of range band, guard, opening or swing, otherwise keep the whole beat.
bool AIOPlanExchange(MovementObject@ t) {
    if(aio_exchange_id != t.GetID() || (aio_engaged_id == t.GetID() && aio_engaged_epoch != AIOFighterEpoch(t.GetID()))) {
        AIOClearExchange();
        aio_exchange_id = t.GetID();
        aio_quiet_since = time;
    }
    if(!t.network_proxy && t.HasVar("aio_miss_serial")) {
        int serial = t.GetIntVar("aio_miss_serial");
        if(aio_seen_miss >= 0 && serial != aio_seen_miss && t.GetIntVar("aio_miss_target") == this_mo.GetID() &&
                state == _movement_state) {
            aio_miss_until = time + 0.45f;
            aio_quiet_since = time;
        }
        aio_seen_miss = serial;
    }
    float dist = distance(this_mo.position, t.position);
    if(!AIOJudgingGround(t) || dist > 4.0f || !combat_allowed || startled || state != _movement_state ||
            tethered != _TETHERED_FREE || AIODisengaging() || aio_jk_active || time < aio_jk_setup_until ||
            time < aio_throw_setup_until || time < aio_bait_until || time < aio_lane_until || time < aio_duck_until) {
        @aio_exchange = null;
        if(state == _hit_reaction_state || state == _ragdoll_state || !on_ground || dist > 4.0f) {
            aio_quiet_since = time;
            aio_follow_until = 0.0f;
            aio_miss_until = 0.0f;
        }
        return false;
    }

    AIOReadOpenings(t);
    bool incoming = t.GetIntVar("state") == _attack_state && t.GetIntVar("target_id") == this_mo.GetID() &&
        !t.GetBoolVar("feinting");
    float remaining = incoming ? t.rigged_object().anim_client().GetTimeUntilEvent("attackimpact") : -1.0f;
    if(remaining >= 0.0f) aio_miss_until = 0.0f;
    bool whiff = time < aio_miss_until;
    bool duck = t.GetFloatVar("duck_amount") >= 0.5f;
    bool weak = t.GetIntVar("species") != _wolf && t.GetFloatVar("block_health") < 0.52f;
    bool blocking = t.GetBoolVar("active_blocking");
    int weapon = weapon_slots[primary_weapon_slot];
    int theirs = GetCharPrimaryWeapon(t);
    int band = dist < GetCloseAttackRange() ? 0 : (dist <= GetAttackRange() ? 1 : 2);
    AIOExchange@ old = aio_exchange;
    if(old !is null && time < old.until && old.band == band && old.weapon == weapon && old.their_weapon == theirs &&
            old.openings == aio_open && old.duck == duck && old.weak == weak && old.blocking == blocking &&
            old.incoming == incoming && old.whiff == whiff && abs(old.dist - dist) < 0.6f &&
            old.pending == (remaining >= 0.0f) && (!old.pending || old.hold ||
            old.impact + max(0.0f, dist - GetAttackRange()) / 5.0f + 0.04f < remaining)) return false;

    AIOExchange@ p = AIOExchange();
    p.until = time + 0.42f;
    p.band = band;
    p.openings = aio_open;
    p.incoming = incoming;
    p.pending = remaining >= 0.0f;
    p.dist = dist;
    p.whiff = whiff;
    p.duck = duck;
    p.weak = weak;
    p.blocking = blocking;
    p.weapon = weapon;
    p.their_weapon = theirs;
    p.tip = AIOReach(theirs) + 0.22f;
    AIOScoreExchange(p, t, dist, remaining);
    p.circle = p.option == "circle";
    p.hold = p.circle || p.option == "wait";
    vec3 toward = AIOFlat(t.position - this_mo.position);
    p.side = dot(t.GetFacing(), vec3(-toward.z, 0.0f, toward.x)) > 0.0f ? -1.0f : 1.0f;
    if(old !is null && old.circle) p.side = old.side;
    if(p.circle && p.reply == kHabitLeft) p.side = 1.0f;
    if(p.circle && p.reply == kHabitRight) p.side = -1.0f;
    @aio_exchange = p;
    if(aio_log && p.confidence > 0.0f) AIOLog("habit use situation=" + kHabitSituations[p.cue] +
        " reply=" + kHabitReplies[p.reply] + " weight=" + p.confidence + " option=" + p.option + " target=" + t.GetID());
    bool changed = old is null || p.option != old.option || p.first != old.first || p.why != old.why;
    if(aio_log && changed) AIOLog("exchange " + p.option + " why=" + p.why + " score=" + p.score +
        " first=" + p.first + " next=" + p.second + " target=" + t.GetID());
    return true;
}

vec3 AIOCircleExchange() {
    vec3 toward = AIOFlat(ReadCharacterID(chase_target_id).position - this_mo.position);
    float dist = length(toward);
    if(dist < 0.01f) return vec3(0.0f);
    toward /= dist;
    vec3 side = vec3(-toward.z, 0.0f, toward.x) * aio_exchange.side;
    return normalize(side + toward * max(-1.0f, min(1.0f, (dist - aio_exchange.tip) * 1.8f)));
}

void AIOExchangeStarted(AIOAttackRecord@ a) {
    AIOExchange@ plan = aio_prepared_exchange;
    @aio_prepared_exchange = null;
    aio_quiet_since = time;
    aio_combo_serial = -1;
    aio_miss_until = 0.0f;
    aio_follow_until = 0.0f;
    if(plan is null || !a.local || a.victim != aio_exchange_id || AIOGroundSlot(a.kind) < 0 ||
            plan.second == "" || AIOAttackKind(plan.second) == a.kind) return;
    aio_combo_serial = a.serial;
    aio_combo_option = plan.option;
    aio_follow = plan.second;
    aio_block_at_start = ReadCharacterID(a.victim).GetFloatVar("active_block_time");
    aio_saw_answer = false;
}

// A fresh block *before* blockprepare is evidence even on a real wind-up.
// Ordinary animation-triggered blocks therefore never teach us to feint.
bool AIOExchangeFeint() {
    if(!can_feint || aio_attack is null || aio_attack.serial != aio_combo_serial ||
            target_id != aio_exchange_id || !MovementObjectExists(target_id) || !aio_adapt || aio_feint <= 0.0f) return false;
    MovementObject@ t = ReadCharacterID(target_id);
    if(t.network_proxy || AIOFighterEpoch(target_id) != aio_attack.epoch) return false;
    bool answered = t.GetBoolVar("active_blocking") && t.GetFloatVar("active_block_time") > aio_block_at_start;
    if(answered && !aio_saw_answer) {
        AIOFoeFor(target_id).early_blocks += 1.0f;
        aio_saw_answer = true;
    }
    if(aio_combo_option != "feint") return false;
    if(!answered && time - aio_attack.started < 0.08f &&
            this_mo.rigged_object().anim_client().GetTimeUntilEvent("blockprepare") > 0.035f) return false;
    return true;
}

void AIOExchangeResult(AIOAttackRecord@ a, const string &in result) {
    if(a.serial != aio_combo_serial || a.victim != aio_exchange_id || a.epoch != AIOFighterEpoch(a.victim) || !a.local) return;
    if(result == "feint" || (result == "passive" && aio_combo_option == "wear")) {
        if(result == "feint" && !aio_saw_answer) AIOFoeFor(a.victim).ignored_feints += 1.0f;
        aio_follow_until = time + 1.25f;
    }
    aio_combo_serial = -1;
}
