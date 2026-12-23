// A level hook on an existing map, independent of the bundled game modes.
#include "encounter_director.as"

bool reinforced = false;
void Init(string level_name) { reinforced = false; }

void Update(int paused) {
    if (paused != 0 || reinforced || !Online_IsHosting()) return;
    for (int i = 0; i < GetNumCharacters(); ++i) {
        int id = ReadCharacter(i).GetID();
        if (!DirectorTarget(id)) continue;
        array<int> guards = {id};
        reinforced = DirectorRefit("session-rules", guards, 4, 1 << DirectorEndurance, 42);
        return;
    }
}
