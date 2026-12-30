// Integrated from Overgrowth Online 0.52.0 (crxhvrd, e0aabb90). Apache-2.0.
// Shared definitions keep controller scripts and custom character bodies independent.
// Overhaul: filled from the "AI - ..." character parameters and used by
// enemycontrol.as. The two hooks below stay off (vanilla) unless a brain
// switches them on, so other controller scripts that include this file are
// unaffected.
// A bot's training overrides the room preset. The director ranks
// are attached to the actor at the same time as its other scaling factors.
int aio_bot_rank = -1;
int campaign_archetype = -1; // -1 is unassigned. Only fixed difficulty inherits the preset.
int aio_drills = 0;
// These indices follow DifficultyDirector::Option starting at Judgment.
enum AIODrill { DrillJudgment, DrillFeints, DrillJumpKicks, DrillAerial, DrillThrows }
int AIOTraining(AIODrill track) { return (aio_drills >> (3 * int(track))) & 7; }
bool p_aio_enabled = true;
float p_aio_jump_kicks = 0.5f;
float p_aio_throwing = 0.5f;
float p_aio_feints = 0.3f;
float p_aio_air_combat = 0.5f;
bool p_aio_group_tactics = true;
bool p_aio_team_tactics = true;
string p_aio_style = "auto";

// Who follows an attack from its start to its end (ai/mind.as, for Insane enemies). Optional:
// a controller script that doesn't know it (a mod's) still compiles with this body
interface AIOAttackWatcher {
    void BeginAttack(const string &in kind);
    void FinishAttack(const string &in result);
    void InterruptAttack(bool layer);
    void AttackContact(MovementObject@ victim, int response, const string &in event);
    void CheckStun();
    void CloseStun(int grabber);
    void ResetAttackMemory();
    void CancelAttacks();
}
AIOAttackWatcher@ aio_watch;

// The enemy controller enables this after reading both Insane gates. (A character handed from
// one controller script to the other keeps its plain values, not its handles: this can be on
// for a moment with no aio_watch, until ScriptSwap turns it off)
bool aio_bind_active = false;
bool aio_ground_prepared = false;
bool aio_attack_mirror = false;
bool aio_passive_contact = false;  // synchronous HitByAttack result, including guarded cuts
int aio_miss_serial = 0;
int aio_miss_target = -1;
// Public observations for any controller. Publish only at contact or when
// the animation actually starts, including on bodies without an AI watcher.
int aio_passive_serial = 0;
int aio_passive_attacker = -1;
enum AIOVisibleAttack {
    kHabitStationary = 1, kHabitMoving, kHabitLow, kHabitKick, kHabitGrab
}
int aio_anim_serial = 0;
int aio_anim_kind = 0;
int aio_bound_kind = 0;
int aio_fighter_epoch = 0;
bool aio_sees_items = false;  // a weapon in view is noticed (stock asks if it's a known *character*)

bool aio_npc_air_attacks = false;  // NPC may start air attacks (leg cannon)
int aio_throw_target_id = -1;      // character an NPC throws its weapon at

void AIOResolveMoving(string &out attack_path_str, bool orig_mirrored, float attack_distance, bool report) {
    int primary_weapon_id = weapon_slots[primary_weapon_slot];

    if(primary_weapon_id != -1 && (ReadItemID(primary_weapon_id).GetLabel() == "sword" || ReadItemID(primary_weapon_id).GetLabel() == "rapier") && orig_mirrored == left_handed) {
        attack_path_str = "Data/Attacks/smallswordslashright.xml";
    } else if(attack_distance < (_close_attack_range + range_extender * 0.5f) * this_mo.rigged_object().GetCharScale()) {
        attack_path_str = character_getter.GetAttackPath("moving_close");
        if(report) AchievementEvent("attack_moving_close");
    } else {
        attack_path_str = character_getter.GetAttackPath("moving");
        if(report) AchievementEvent("attack_moving_far");
    }
}

// Scoring uses the same remaps as animation loading, without firing achievements.
string AIOResolveAttack(string &in attack_str, string &out attack_path_str, bool orig_mirrored, float attack_distance,
        bool ragdoll_enemy, bool ducking_enemy, bool report) {
    int primary_weapon_id = weapon_slots[primary_weapon_slot];

    if(attack_str == "moving" && ragdoll_enemy && weapon_slots[primary_weapon_slot] == -1) {
        attack_path_str = character_getter.GetAttackPath("moving_low");
    } else if(primary_weapon_id != -1 && attack_str == "stationary" && ReadItemID(primary_weapon_id).GetLabel() == "sword") {
        AIOResolveMoving(attack_path_str, orig_mirrored, attack_distance, report);
        return "moving";
    } else if(attack_str == "stationary" ||
            (attack_str == "moving" && (ducking_enemy || ragdoll_enemy) && weapon_slots[primary_weapon_slot] == -1)) {
        if(attack_distance < GetCloseAttackRange()) {
            attack_path_str = character_getter.GetAttackPath("stationary_close");
            if(report) AchievementEvent("attack_stationary_close");
        } else {
            attack_path_str = character_getter.GetAttackPath("stationary");
            if(report) AchievementEvent("attack_stationary_far");
        }
        return "stationary";
    } else if(attack_str == "moving") {
        AIOResolveMoving(attack_path_str, orig_mirrored, attack_distance, report);
    } else if(attack_str == "low") {
        attack_path_str = character_getter.GetAttackPath("low");

        if(primary_weapon_id != -1 && (ReadItemID(primary_weapon_id).GetLabel() == "sword" || ReadItemID(primary_weapon_id).GetLabel() == "rapier") && orig_mirrored == left_handed) {
            attack_path_str = "Data/Attacks/smallswordslashright.xml";
        }

        if(report) AchievementEvent("attack_low");
        if(attack_path_str == "Data/Attacks/smallswordslashright.xml") return "moving";
    } else if(attack_str == "air") {
        attack_path_str = character_getter.GetAttackPath("air");
        if(report) AchievementEvent("attack_air");
    }
    return attack_str;
}
