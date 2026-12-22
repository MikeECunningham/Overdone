// Copyright 2026 Overdone contributors. License: Apache-2.0.
// A watching seat owns a viewport but never an actor or a network input stream.
class WatchView {
    int target = -1;
    float yaw, pitch;

    void Follow(Camera &inout view, int device, array<int>@ targets) {
        if(targets.length() == 0) return;
        int i = targets.find(target);
        if(i < 0) i = 0;
        else if(GetInputPressed(device,"spectate_next")) i = (i + 1) % int(targets.length());
        else if(GetInputPressed(device,"spectate_previous")) i = (i + int(targets.length()) - 1) % int(targets.length());

        MovementObject@ actor = ReadCharacterID(targets[i]);
        bool cut = target != targets[i];
        if(cut) {
            target = targets[i];
            vec3 facing = actor.GetFacing();
            yaw = atan2(-facing.x, -facing.z) * 57.29578f;
            pitch = -18.0f;
        }
        yaw -= GetLookXAxis(device);
        pitch = min(85.0f,max(-85.0f,pitch - GetLookYAxis(device)));
        view.SetYRotation(yaw);
        view.SetXRotation(pitch);
        view.SetZRotation(0);
        view.CalcFacing();
        view.CalcUp();
        vec3 at = actor.position + vec3(0,0.6f,0);
        vec3 hit = col.GetRayCollision(at,at - view.GetFacing() * 4.25f);
        view.SetPos(at);
        view.SetDistance(max(0.35f,distance(at,hit) - 0.25f));
        if(cut) view.FixDiscontinuity();
    }
}

array<WatchView> watch_views;
void UpdateWatchViews() {
    uint screens = GetLocalPlayerCount();
    array<int> live, down;
    for(uint screen = 0; screen < screens; ++screen) {
        int input = LobbyWatcherInput(screen);
        if(input < 0) {
            if(screen < watch_views.length()) watch_views[screen].target = -1;
            continue;
        }
        if(watch_views.length() < screens) watch_views.resize(screens);
        if(live.length() == 0 && down.length() == 0) {
            array<PlayerState>@ players = GetPlayerStates();
            for(uint k = 0; k < players.length(); ++k) {
                int id = players[k].avatar_id;
                if(id < 0 || !MovementObjectExists(id)) continue;
                if(ReadCharacterID(id).GetIntVar("knocked_out") == 0) live.insertLast(id);
                else down.insertLast(id);
            }
            live.sortAsc();
            down.sortAsc();
        }
        watch_views[screen].Follow(LocalViewCamera(screen),input,live.length() > 0 ? live : down);
    }
}
