// Shared by the character and AI entries. A mod may replace either root script.

bool lobby_pvp_ai = false;
int pvp_choke_target = -1;
float campaign_perception_mult = 1.0f;

bool CanRearChoke(MovementObject@ victim) {
    int kind = victim.GetIntVar("species");
    return kind != _dog && kind != _wolf &&
           (victim.GetBoolVar("asleep") || dot(victim.GetFacing(), this_mo.position - victim.position) < 0.0f);
}

// A removed item ID can be reused by a different kind of object.
bool ItemExists(int id) {
    return id != -1 && ObjectExists(id) && ReadObjectFromID(id).GetType() == _item_object;
}

#include "ai/actor.as"
