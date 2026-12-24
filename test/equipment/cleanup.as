// SPDX-License-Identifier: Apache-2.0
// The original loadout can outlive two distinct changes of possession.
// Keep the rigs still so a hand update cannot hide an erroneous teleport.
int tick = 0, origin = -1, taker = -1, loose = -1, taken = -1;
vec3 floor_position, hand_position;

void Init(string level_name) {}

int SpawnActor() {
    int id = CreateObject("Data/Objects/characters/rabbits/male_rabbit_1_actor.xml", true);
    ReadObjectFromID(id).SetEnabled(false);
    return id;
}

int GiveBlade(bool mirror) {
    int id = CreateObject("Data/Items/flint_knife.xml", true);
    ReadObjectFromID(id).SetTranslation(vec3(-30, 50, -50));
    ReadObjectFromID(origin).AttachItem(ReadObjectFromID(id), _at_grip, mirror);
    return id;
}

void LetGo(int id) {
    ReadCharacterID(origin).Execute("this_mo.DetachItem(" + id + "); NotifyItemDetach(" + id + ");");
}

void Update(int paused) {
    if (paused != 0) return;
    ++tick;
    if (tick == 40) {
        origin = SpawnActor();
        taker = SpawnActor();
        loose = GiveBlade(false);
        taken = GiveBlade(true);
        if (ReadItemID(loose).HeldByWhom() == origin && ReadItemID(taken).HeldByWhom() == origin)
            Log(info, "Equipment original loadout");
    }
    if (tick == 65) {
        LetGo(loose);
        LetGo(taken);
        ReadItemID(loose).ActivatePhysics();
        mat4 pose;
        pose.SetTranslationPart(vec3(15, 80, -30));
        ReadItemID(loose).SetPhysicsTransform(pose);
        ReadCharacterID(taker).Execute("this_mo.AttachItemToSlot(" + taken + ", _at_grip, false);");
        pose.SetTranslationPart(vec3(19, 80, -30));
        ReadItemID(taken).SetPhysicsTransform(pose);
        if (ReadItemID(loose).HeldByWhom() == -1 && ReadItemID(taken).HeldByWhom() == taker)
            Log(info, "Equipment changed hands");
    }
    if (tick == 105) {
        floor_position = ReadItemID(loose).GetPhysicsPosition();
        hand_position = ReadItemID(taken).GetPhysicsPosition();
        QueueDeleteObjectID(origin);
    }
    if (tick == 110) {
        if (!MovementObjectExists(origin) && ReadItemID(taken).HeldByWhom() == taker &&
            ReadItemID(loose).HeldByWhom() == -1 &&
            distance(hand_position, ReadItemID(taken).GetPhysicsPosition()) < 1.0f &&
            distance(floor_position, ReadItemID(loose).GetPhysicsPosition()) < 1.0f)
            Log(info, "Equipment survived cleanup");
        else
            Log(error, "Equipment moved on former owner deletion");
    }
}
