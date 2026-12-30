// Per-character rules. Health stays in the native normalized pools so
// changes of role preserve the fraction already lost and existing wounds.
float pvp_speed = 1.0f, pvp_jump = 1.0f;

float PvPFactor(const string &in key) {
    return PvPActive() ? PvPTrait(this_mo.GetID(), key) * .01f : 1.0f;
}

bool PvPProtectedAlly(int source) {
    return PvPActive() && source != this_mo.GetID() && MovementObjectExists(source) &&
           PvPRule("friendly_fire") == 0 && this_mo.OnSameTeam(ReadCharacterID(source));
}

bool PvPCanPickUp(int item) {
    return !PvPActive() || PvPTrait(this_mo.GetID(), "pickup") != 0 ||
           Online_ObjectFile(item) == "Data/Items/heavenly_blade.xml";
}

void PvPHeal(float bone, float flesh) {
    if(knocked_out != _awake) return;
    if(bone > 0) {
        permanent_health = min(1.0f, permanent_health + bone);
        temp_health = min(permanent_health, temp_health + bone);
    }
    if(flesh > 0) {
        blood_health = min(1.0f, blood_health + flesh);
        blood_amount = min(_max_blood_amount, blood_amount + flesh * _max_blood_amount);
    }
}

void UpdatePvPMovement() {
    float speed = PvPFactor("speed");
    float jump = PvPFactor("jump");
    if(pvp_speed != speed || pvp_jump != jump) {
        pvp_speed = speed;
        pvp_jump = jump;
        SetObjectiveMovement(objective_run_multiplier, objective_jump_multiplier);
    }
}

// The owner runs Update(). Proxies receive the same role layers but only
// mirror the movement parameters. Healing stays with the simulation owner.
void UpdateMultiplayer(int frames) {
    if(!this_mo.network_proxy) return;
    if(PvPActive()) UpdatePvPMovement();
    // Chokes and drags can lend the body to another machine. Follow the
    // received pose every physics tick, without running its controls twice.
    if(this_mo.controlled && !this_mo.remote && (this_mo.controller_id == 0 || GetSplitscreen())) {
        camera_shake *= 0.95f;
        ApplyCameraControls(Timestep(time_step, 1));
    }
}

void UpdatePvPTraits(float seconds) {
    if(!PvPActive() && pvp_speed == 1.0f && pvp_jump == 1.0f) return;
    UpdatePvPMovement();
    if(PvPActive() && knocked_out == _awake)
        PvPHeal(seconds * PvPFactor("bone_regen"), seconds * PvPFactor("bleed_regen"));
}
