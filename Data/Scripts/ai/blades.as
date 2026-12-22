// Integrated from Overgrowth Online 0.52.0 (crxhvrd, e0aabb90). Apache-2.0.
//-----------------------------------------------------------------------------
//           Name: ai/blades.as
//    Description: The Insane AI: fights with weapons in them. Included by enemycontrol.as.
//                 How the body works (aschar.as HitByAttack, Data/Attacks):
//                 - a weapon's blow that isn't blocked kills (sharp damage 1.3-1.8, of 1.0)
//                 - a weapon blocks another weapon's blow by itself, facing it, feet on the
//                   ground: 0.4-0.6 of block_health each, half more in the middle of our own
//                   attack; it grows back 0.3 a second. Two blows break it, the third kills
//                 - nothing is blocked in the air or in a roll; a knife blocks nothing, and
//                   nothing blocks a knife; bare hands block no blade
//                 So: count the blows each guard still stands. While ours holds, stand and
//                 let it take them; worn, step out until it is back; theirs worn, strike. No
//                 kicks, hops or rolls in front of a blade that is free to swing. And a
//                 weapon lying in view is worth fetching when nobody can cut us down on the way
//-----------------------------------------------------------------------------

bool aio_blade_judge = false;       // Settings > Insane AI "Weapon sense", and aio_weapon_judgment
const float kBladeBlow = 0.5f;      // what one blocked blow takes of a guard
float aio_blade_log_next = 0.0f;

bool AIOHoldsKnife(MovementObject@ c) {
    int weap = GetCharPrimaryWeapon(c);
    return ItemExists(weap) && ReadItemID(weap).GetLabel() == "knife";
}

// Standing and facing it, does `c` block a blow of what `by` holds?
bool AIOCanParry(MovementObject@ c, MovementObject@ by) {
    return AIOIsBlade(GetCharPrimaryWeapon(c)) && !AIOHoldsKnife(c) && !AIOHoldsKnife(by);
}

// How many blows its guard still takes
int AIOParries(MovementObject@ c) {
    return int(c.GetFloatVar("block_health") / kBladeBlow + 0.05f);
}

// `c` holds a blade, sees us and could swing it at us now
bool AIOBladeReady(MovementObject@ c) {
    if(!AIOHasBlade(c) || c.GetIntVar("knocked_out") != _awake || c.static_char || this_mo.OnSameTeam(c)) {
        return false;
    }

    int c_state = c.GetIntVar("state");

    if(c_state == _ragdoll_state || c_state == _hit_reaction_state || c_state == _ground_state || !c.GetBoolVar("on_ground") ||
            c.GetBoolVar("startled")) {
        return false;
    }

    if(c_state == _attack_state) {  // past its blow, or at someone else
        return c.GetIntVar("target_id") == this_mo.GetID() &&
            c.rigged_object().anim_client().GetTimeUntilEvent("attackimpact") >= 0.0f;
    }

    vec3 to_us = AIOFlat(this_mo.position - c.position);
    return length_squared(to_us) < 0.01f || dot(normalize(AIOFlat(c.GetFacing())), normalize(to_us)) > 0.0f;
}

// Leaving the ground here (or rolling) would put us, unable to block, before a blade
bool AIOFeedsBlade(const string &in kind, float margin = 1.2f) {
    if(!aio_blade_judge) {
        return false;
    }

    array<int> nearby;
    GetCharactersInSphere(this_mo.position, 5.0f, nearby);

    for(uint i = 0; i < nearby.length(); ++i) {
        if(nearby[i] == this_mo.GetID()) {
            continue;
        }

        MovementObject@ c = ReadCharacterID(nearby[i]);

        if(distance(c.position, this_mo.position) < AIOReach(GetCharPrimaryWeapon(c)) + margin && AIOBladeReady(c)) {
            if(aio_log && time > aio_blade_log_next) {
                aio_blade_log_next = time + 1.0f;
                AIOLog("blade_keeps_feet " + kind);
            }

            return true;
        }
    }

    return false;
}

// It swings at us and our weapon takes it: stand there and face it, no rolling, no sidestep
bool AIOStandsTheBlow(MovementObject@ attacker) {
    return aio_blade_judge && AIOHasBlade(attacker) && AIOCanParry(this_mo, attacker) && AIOParries(this_mo) >= 1;
}

// Its blow is on the way and nothing we hold stops it
bool AIOMustDodge(MovementObject@ attacker) {
    return aio_blade_judge && species != _wolf && attacker.GetIntVar("state") == _attack_state && AIOHasBlade(attacker) &&
        !AIOHoldsKnife(attacker) && !AIOCanParry(this_mo, attacker);
}

// A knife in front of a longer blade
bool AIOOutreached(MovementObject@ t) {
    return aio_blade_judge && AIOHoldsKnife(this_mo) && AIOHasBlade(t) && !AIOHoldsKnife(t);
}

// The exchange (ai/exchange.as) with weapons in it. True: that settles it
bool AIOScoreBlades(AIOExchange@ p, MovementObject@ t, AIOGroundMove@ best, float dist, float incoming, float approach) {
    bool mine = AIOHasBlade(this_mo);
    bool theirs = AIOHasBlade(t);

    if(!aio_blade_judge || t.GetIntVar("species") == _wolf || (!mine && !theirs)) {
        return false;
    }

    bool we_parry = AIOCanParry(this_mo, t);
    bool they_parry = AIOCanParry(t, this_mo);
    int ours = AIOParries(this_mo);
    int its = AIOParries(t);
    bool first = incoming < 0.0f || approach + best.impact + 0.04f < incoming;  // our blow lands before its
    // (dodged or blocked by us: it stands there for half a second)
    bool stunned = t.GetFloatVar("block_stunned") > 0.0f && t.GetIntVar("block_stunned_by_id") == this_mo.GetID();
    bool open = p.whiff || stunned || (p.openings & (kOpenBack | kOpenBusy | kOpenStartled)) != 0;

    if(!mine && stunned && dist < aio_my_reach + 1.2f) {
        p.Offer("strike", "dodged", 3.2f - approach);
        return true;
    }

    if(!we_parry && theirs && !open && aio_my_reach < aio_their_reach - 0.3f) {
        // Shorter, and its blow can't be stopped: stay where it has to come and swing first
        p.tip = aio_their_reach + 0.3f;
        p.Offer("wait", "outreached", 1.6f);
        return false;
    }

    if(mine && first && (open || !they_parry || its == 0) && dist < aio_my_reach + 1.2f) {
        // This one isn't blocked: it ends the fight. Bare hands can still step out of it
        p.Offer("strike", open ? "blade_open" : (they_parry ? "guard_gone" : "blade_first"), 3.2f - approach);
        return true;
    }

    if(theirs && we_parry && ours == 0) {
        // The next blow kills: out of its reach until the guard is back
        p.tip = aio_their_reach + 1.3f;
        p.until = time + 0.35f;
        p.Offer("wait", "guard_worn", 3.0f);
        return true;
    }

    if(theirs && we_parry && incoming >= 0.0f && !first) {
        p.Offer("wait", "parry", 2.5f);  // (our weapon takes it; its recovery is ours)
        return true;
    }

    if(mine && they_parry) {
        // Guard against guard: worth it while ours lasts longer; every blow brings the last one closer
        p.Offer("strike", "wear_blade", best.score + 0.5f + 0.5f * float(ours - its) - approach);
    }

    return false;
}

// ---- fetching a weapon -------------------------------------------------------------

// Getting there takes longer than an enemy needs to be on us: not now. Bare hands can't do much
// to us on the way, and a weapon is worth a race with them. Under way, only a lost one turns us back
bool AIOFetchSafe(const vec3 &in pos, bool under_way = false) {
    if(!aio_blade_judge) {
        return true;
    }

    float way = xz_distance(pos, this_mo.position);

    for(int i = 0, len = GetNumCharacters(); i < len; ++i) {
        MovementObject@ c = ReadCharacter(i);

        if(c.GetID() == this_mo.GetID() || c.static_char || this_mo.OnSameTeam(c) || c.GetIntVar("knocked_out") != _awake ||
                c.GetIntVar("state") == _ragdoll_state || distance_squared(c.position, pos) > 400.0f) {
            continue;
        }

        bool armed = AIOHasBlade(c);
        float lead = armed ? 1.0f : -0.7f;

        if(xz_distance(c.position, pos) < way + lead - (under_way ? 1.0f : 0.0f)) {
            return false;  // it is there first, or meets us at it
        }

        if(xz_distance(c.position, this_mo.position) < (armed ? 3.0f : 2.0f) && way > 2.0f && !under_way && !AIOBackTurned(c)) {
            return false;  // not out from under its hands
        }
    }

    return true;
}
