//-----------------------------------------------------------------------------
//           Name: coop_revive.as
//    Script Type: Level (included by level.as)
//    Description: Overgrowth Online: reviving a downed teammate. Drag their
//                 body (crouch + hold grab) for kReviveSeconds and they get
//                 up. The lobby can instead revive teammates after combat.
//                 The host checks team, round, roster and input owner.
//
//                 The reviver's machine counts (its own character drags, the
//                 body is its for the drag) and tells the others:
//                   ohl coop_revive #<reviver> #<downed> <percent>   (-1: stopped)
//                   ohl coop_revived #<reviver> #<downed>
//                 A guest says it to the host ("ohr ..."), which passes it on.
//                 When done the reviver lets go; the body goes back to its
//                 machine, and the host has that machine stand it up
//                 (Online_PlaceAvatar waits for the body to come back).
//        License: Apache-2.0
//-----------------------------------------------------------------------------

const float kReviveSeconds = 3.0f;
const int kReviveDragBody = 3;  // aschar.as _TETHERED_DRAGBODY

const float kReviveReach = 2.5f; // ankle to body centre during an ownership handoff
const float kRecoveryDelay = 6.0f;
class ReviveHold {
    int actor = -1;
    int target = -1;
    float elapsed = 0.0f;
    float next_share = 0.0f;
    float lost_at = -1.0f;
    int blocked = -1;
    float block_until = 0.0f;
}
array<ReviveHold@> revive_holds;
class Recovery {
    int actor = -1;
    float quiet_since = 0.0f;
}
array<Recovery@> recoveries;
float recovery_check = 0.0f;
bool revival_window = false;

// What the others are doing (from messages)
int revive_seen_reviver = -1;
int revive_seen_target = -1;
float revive_seen_pct = 0.0f;
float revive_seen_time = -10.0f;

string revive_flash = "";     // "You revived ..." / "... revived you"
float revive_flash_until = 0.0f;

int revive_me = -1;           // our player's character (the engine's "mp_role ... #<me>")
// Not "the character we run": a body we drag is ours for the drag too
int ReviveOwnCharacter() {
    if(revive_me != -1 && MovementObjectExists(revive_me)) {
        return revive_me;
    }
    int num = GetNumCharacters();
    for(int i = 0; i < num; ++i) {
        MovementObject@ char = ReadCharacter(i);
        if(char.controlled && !char.remote) {
            return char.GetID();
        }
    }
    return -1;
}

bool ReviveIsPlayer(int id) {
    array<PlayerState>@ states = GetPlayerStates();
    for(uint k = 0; k < states.length(); ++k) {
        if(states[k].avatar_id == id) {
            return true;
        }
    }
    return false;
}

string ReviveName(int id) {
    array<PlayerState>@ states = GetPlayerStates();
    for(uint k = 0; k < states.length(); ++k) {
        if(states[k].avatar_id == id && states[k].playername != "") {
            return states[k].playername;
        }
    }
    return "Your teammate";
}

bool ReviveSameTeam(int a, int b) {
    string ta = ReadObjectFromID(a).GetScriptParams().GetString("Teams");
    string tb = ReadObjectFromID(b).GetScriptParams().GetString("Teams");
    array<string> la = ta.split(",");
    array<string> lb = tb.split(",");
    for(uint i = 0; i < la.length(); ++i) {
        string x = la[i];
        x = join(x.split(" "), "");
        if(x == "") {
            continue;
        }
        for(uint j = 0; j < lb.length(); ++j) {
            string y = lb[j];
            y = join(y.split(" "), "");
            if(x == y) {
                return true;
            }
        }
    }
    return false;
}

// Says it to everyone: the host directly, a guest through the host
void ReviveShare(const string &in what) {
    if(Online_IsHosting()) {
        level.SendMessage("ohl " + what);
    } else {
        level.SendMessage("ohr " + what);
    }
}

int RevivePolicy() {
    int rule = LobbyGetModeSetting("teammate_revival");
    if(rule != 0) return rule;
    return PvPActive() || LobbyGetMode() == "com-wolfire-arena" ? 3 : 1;
}

bool ReviveWindowOpen() {
    if(ProgressionShopOpen() || SessionResumingGameplay()) return false;
    if(PvPActive()) return CompetitiveRoundLive();
    string mode = LobbyGetMode();
    return (mode != "survival" && mode != "wolfire_survivors" && mode != "com-wolfire-arena") || revival_window;
}

// Check live combat, not simple proximity. A guard unaware of a stealth
// party should not prevent recovery on the other side of a wall.
bool ReviveInCombat(MovementObject@ ally) {
    if(ally.HasVar("last_damaged_time")) {
        float hit = ally.GetFloatVar("last_damaged_time");
        if(hit > 0.0f && ally.GetFloatVar("time") - hit < 0.5f) return true;
    }
    const int attacking = 2; // aschar.as _attack_state
    if(ally.GetIntVar("state") == attacking) return true;
    for(int i = 0, n = GetNumCharacters(); i < n; ++i) {
        MovementObject@ enemy = ReadCharacter(i);
        if(enemy.static_char || enemy.GetID() == ally.GetID() || ally.OnSameTeam(enemy) ||
           !ReadObjectFromID(enemy.GetID()).GetEnabled() || enemy.GetIntVar("knocked_out") != _awake ||
           distance_squared(ally.position, enemy.position) > 625.0f) continue;
        if(enemy.GetIntVar("state") == attacking && enemy.GetIntVar("target_id") == ally.GetID()) return true;
        if(enemy.HasVar("goal") && enemy.HasVar("chase_target_id") && enemy.GetIntVar("goal") == 1 &&
           enemy.GetIntVar("chase_target_id") == ally.GetID() &&
           (!enemy.HasVar("combat_allowed") || enemy.GetBoolVar("combat_allowed"))) return true;
    }
    return false;
}

void ReviveAfterCombat() {
    if(the_time < recovery_check) return;
    recovery_check = the_time + 0.2f;
    array<PlayerState>@ seats = GetPlayerStates();
    array<Recovery@> pending;
    array<int> combat(seats.length(), -1);
    for(uint i = 0; i < seats.length(); ++i) {
        int id = seats[i].avatar_id;
        if(!MovementObjectExists(id) || ReadCharacterID(id).GetIntVar("knocked_out") == _awake ||
           !ReadObjectFromID(id).GetEnabled()) continue;
        Recovery@ rec;
        for(uint j = 0; j < recoveries.length(); ++j)
            if(recoveries[j].actor == id) { @rec = recoveries[j]; break; }
        if(rec is null) {
            @rec = Recovery(); rec.actor = id; rec.quiet_since = the_time;
        }
        pending.insertLast(rec);
        int anchor = -1;
        for(uint k = 0; k < seats.length(); ++k) {
            int who = seats[k].avatar_id;
            if(id == who || !MovementObjectExists(who) || !ReadObjectFromID(who).GetEnabled() ||
               ReadCharacterID(who).GetIntVar("knocked_out") != _awake || !ReviveSameTeam(id, who)) continue;
            if(combat[k] < 0) combat[k] = ReviveInCombat(ReadCharacterID(who)) ? 1 : 0;
            if(combat[k] != 0) { anchor = -1; break; }
            if(anchor == -1 || who < anchor) anchor = who;
        }
        if(anchor < 0) rec.quiet_since = the_time;
        else if(the_time - rec.quiet_since >= kRecoveryDelay) {
            ReviveDo(anchor, id, true);
            rec.quiet_since = the_time;
        }
    }
    recoveries = pending;
}

void CoopReviveUpdate() {
    if(!Online_IsActive()) return;
    int rule = RevivePolicy();
    if(rule == 2 && Online_IsHosting() && ReviveWindowOpen()) ReviveAfterCombat();
    else if(!recoveries.isEmpty()) recoveries.resize(0);
    if(rule != 1 || (Online_IsHosting() && !ReviveWindowOpen())) {
        revive_holds.resize(0);
        return;
    }
    // Split-screen hands belong to different controllers, even on one peer.
    for(int i = int(revive_holds.length()) - 1; i >= 0; --i) {
        int who = revive_holds[i].actor;
        if(!MovementObjectExists(who) || !Online_OwnPlayerCharacter(who)) revive_holds.removeAt(i);
    }
    for(int i = 0, count = GetNumCharacters(); i < count; ++i) {
        MovementObject@ actor = ReadCharacter(i);
        int who = actor.GetID();
        if(!actor.controlled || !Online_OwnPlayerCharacter(who)) continue;
        ReviveHold@ hold;
        for(uint j = 0; j < revive_holds.length(); ++j)
            if(revive_holds[j].actor == who) { @hold = revive_holds[j]; break; }
        if(hold is null) {
            if(actor.GetIntVar("tethered") != kReviveDragBody) continue;
            @hold = ReviveHold(); hold.actor = who;
            revive_holds.insertLast(hold);
        }
        ReviveDrag(who, hold);
    }
}

void ReviveDrag(int me, ReviveHold@ hold) {
    int target = -1;
    if(me != -1 && the_time < hold.block_until) {
        MovementObject@ mo = ReadCharacterID(me);
        if(mo.GetIntVar("tethered") == kReviveDragBody && mo.GetIntVar("tether_id") == hold.blocked) {
            mo.Execute("UnTether();");
        }
    }
    if(me != -1) {
        MovementObject@ mo = ReadCharacterID(me);
        if(mo.GetIntVar("knocked_out") == _awake && mo.GetIntVar("tethered") == kReviveDragBody) {
            int t = mo.GetIntVar("tether_id");
            if(t != -1 && t != me && MovementObjectExists(t) && ReviveIsPlayer(t) && ReviveSameTeam(me, t) &&
                    ReadCharacterID(t).GetIntVar("knocked_out") != _awake) {
                target = t;
            }
        }
        // Started with a drag, it goes on while the hand stays on the body: a
        // drag of another player's body slips (its machine hands it over)
        if(target == -1 && hold.target != -1 && MovementObjectExists(hold.target) &&
                mo.GetIntVar("knocked_out") == _awake && GetInputDown(mo.controller_id, "grab") &&
                ReadCharacterID(hold.target).GetIntVar("knocked_out") != _awake &&
                distance(mo.position, ReadCharacterID(hold.target).position) <= kReviveReach && ReviveSameTeam(me, hold.target)) {
            target = hold.target;
        }
    }

    // A drag that slips for a moment (it does, as it starts) keeps its progress
    if(target == -1 && hold.target != -1) {
        if(hold.lost_at < 0.0f) {
            hold.lost_at = the_time;
        }
        if(the_time - hold.lost_at < 0.5f) {
            return;
        }
    }
    if(target != hold.target) {
        if(hold.target != -1 && me != -1) {
            ReviveShare("coop_revive #" + me + " #" + hold.target + " -1");  // stopped
        }
        hold.target = target;
        hold.elapsed = 0.0f;
        hold.next_share = 0.0f;
    }
    hold.lost_at = -1.0f;
    if(target == -1) {
        return;
    }

    hold.elapsed += time_step;
    if(the_time >= hold.next_share) {
        hold.next_share = the_time + 0.25f;
        ReviveShare("coop_revive #" + me + " #" + target + " " + int(100.0f * min(1.0f, hold.elapsed / kReviveSeconds)));
    }

    if(hold.elapsed >= kReviveSeconds) {
        // Let go: the body goes back to its machine (a second once settled),
        // which stands it up itself (its own script and physics agree there;
        // stood up here, it came back unable to move). Don't take it again meanwhile
        ReadCharacterID(me).Execute("UnTether();");
        Online_ReleaseTakeOver(target);  // now (not once settled): it gets up there
        hold.blocked = target;
        hold.block_until = the_time + 3.0f;
        if(Online_IsHosting()) {
            ReviveDo(me, target, false);
        } else {
            ReviveShare("coop_revive_done #" + me + " #" + target);
        }
        hold.target = -1;
        hold.elapsed = 0.0f;
    }
}

// Host: stand the downed one up where it lies, tell everyone
void ReviveDo(int reviver, int target, bool automatic = false) {
    if(!Online_IsHosting() || !ReviveWindowOpen() || RevivePolicy() != (automatic ? 2 : 1) ||
       reviver == target || !MovementObjectExists(target) || !MovementObjectExists(reviver) ||
       !ReviveIsPlayer(target) || !ReviveIsPlayer(reviver) || !ReviveSameTeam(reviver, target) ||
       !ReadObjectFromID(target).GetEnabled() || !ReadObjectFromID(reviver).GetEnabled()) return;
    MovementObject@ body = ReadCharacterID(target);
    MovementObject@ helper = ReadCharacterID(reviver);
    if(body.GetIntVar("knocked_out") == _awake || helper.GetIntVar("knocked_out") != _awake ||
       (!automatic && distance(helper.position, body.position) > 3.0f)) return;
    if(PvPActive()) {
        int seat = -1;
        array<PlayerState>@ seats = GetPlayerStates();
        for(uint i = 0; i < seats.length(); ++i)
            if(seats[i].avatar_id == target) seat = int(seats[i].id);
        if(!CompetitiveReviveSeat(seat)) return;
    } else {
        vec3 spot;
        const vec3 facing(0.0f, 0.0f, 1.0f);
        if((automatic || !Online_FindSafeSpot(body.position, facing, 0, spot)) &&
           !Online_FindSafeSpot(helper.position, facing, 1 + target % 8, spot)) return;
        Online_PlaceAvatar(target, spot, facing);
    }
    level.SendMessage("ohl coop_revived #" + reviver + " #" + target);
}

int ReviveId(const string &in tok) {
    if(tok.length() < 2 || tok.substr(0, 1) != "#") {
        return -1;
    }
    return atoi(tok.substr(1));
}

// level.as ReceiveMessage: true if it was ours
bool CoopReviveMessage(const string &in msg) {
    if(msg == "revival_open" || msg == "revival_closed" || msg == "reset") {
        revival_window = msg == "revival_open";
        recoveries.resize(0);
        revive_holds.resize(0);
        recovery_check = 0.0f;
        return false;
    }
    if(msg.length() > 9 && msg.substr(0, 8) == "mp_role ") {  // "mp_role host|client #<me> ..." (theirs too)
        TokenIterator r;
        r.Init();
        if(r.FindNextToken(msg) && r.FindNextToken(msg)) {
            string role = r.GetToken(msg);
            revive_me = (role != "none" && r.FindNextToken(msg)) ? ReviveId(r.GetToken(msg)) : -1;
        }
        return false;
    }
    if(msg.length() < 5 || (msg.substr(0, 4) != "ohl " && msg.substr(0, 4) != "ohr ") || msg.findFirst("coop_reviv") < 0) {
        return false;
    }
    TokenIterator it;
    it.Init();
    array<string> t;
    while(it.FindNextToken(msg) && t.length() < 7) {
        t.insertLast(it.GetToken(msg));
    }
    if(t.length() < 2) {
        return false;
    }

    // Host: a guest's word, passed on ("ohr <peer> coop_revive ...")
    if(t[0] == "ohr" && t.length() >= 5 && Online_IsHosting()) {
        // The transport supplies t[1]. Never accept another connection's
        // character as the helper or let a client announce a completed revive.
        int reviver = ReviveId(t[3]);
        array<PlayerState>@ seats = GetPlayerStates();
        bool owns = false;
        for(uint i = 0; i < seats.length(); ++i)
            if(!seats[i].is_bot && int(seats[i].peer_id) == atoi(t[1]) && seats[i].avatar_id == reviver) owns = true;
        if(!owns || RevivePolicy() != 1 || !ReviveWindowOpen()) return true;
        if(t[2] == "coop_revive" && t.length() >= 6) {
            level.SendMessage("ohl coop_revive " + t[3] + " " + t[4] + " " + t[5]);
        } else if(t[2] == "coop_revive_done") {
            ReviveDo(reviver, ReviveId(t[4]));
        }
        return true;
    }

    if(t[0] != "ohl" || t.length() < 4) {
        return false;
    }
    int me = ReviveOwnCharacter();
    if(t[1] == "coop_revive" && t.length() >= 5) {
        int reviver = ReviveId(t[2]);
        int target = ReviveId(t[3]);
        int pct = atoi(t[4]);
        if(reviver == me) {
            return true;  // (we draw our own from our count)
        }
        if(pct < 0) {
            if(revive_seen_target == target) {
                revive_seen_target = -1;
            }
        } else {
            revive_seen_reviver = reviver;
            revive_seen_target = target;
            revive_seen_pct = pct;
            revive_seen_time = the_time;
        }
        return true;
    }
    if(t[1] == "coop_revived") {
        int reviver = ReviveId(t[2]);
        int target = ReviveId(t[3]);
        if(reviver == me && me != -1 && RevivePolicy() == 1) {
            revive_flash = "You revived " + ReviveName(target) + "!";
            revive_flash_until = the_time + 2.5f;
        } else if(target == me && me != -1) {
            revive_flash = ReviveName(reviver) + " revived you!";
            revive_flash_until = the_time + 2.5f;
        }
        if(revive_seen_target == target) {
            revive_seen_target = -1;
        }
        return true;
    }
    return false;
}

// ImGui 1.85 divides by zero on a rounded corner of a radius just over 0 (the
// bar barely started): round only rects big enough for it
void ReviveRectFilled(const vec2 &in a, const vec2 &in b, uint col, float rounding = 0.0f) {
    float side = min(max(b.x - a.x, a.x - b.x), max(b.y - a.y, a.y - b.y));
    ImDrawList_AddRectFilled(a, b, col, side >= rounding * 2.0f + 4.0f ? rounding : 0.0f);
}

uint ReviveCol(const vec3 &in c, float a) {
    uint r = uint(max(0.0f, min(1.0f, c.x)) * 255.0f);
    uint g = uint(max(0.0f, min(1.0f, c.y)) * 255.0f);
    uint b = uint(max(0.0f, min(1.0f, c.z)) * 255.0f);
    uint al = uint(max(0.0f, min(1.0f, a)) * 255.0f);
    return (al << 24) | (b << 16) | (g << 8) | r;
}

// level.as DrawGUI: a bar under the middle of the screen
void CoopReviveDraw() {
    if(!Online_IsActive()) {
        return;
    }
    int me = ReviveOwnCharacter();
    string label = Online_CampaignWaitingText();
    float fraction = -1.0f;

    ReviveHold@ current;
    for(uint i = 0; i < revive_holds.length(); ++i)
        if(revive_holds[i].target >= 0 && (current is null || revive_holds[i].elapsed > current.elapsed))
            @current = revive_holds[i];
    if(current !is null) {
        label = "Reviving " + ReviveName(current.target) + "...";
        fraction = min(1.0f, current.elapsed / kReviveSeconds);
    } else if(revive_seen_target != -1 && revive_seen_target == me && the_time - revive_seen_time < 0.75f) {
        label = ReviveName(revive_seen_reviver) + " is reviving you...";
        fraction = revive_seen_pct / 100.0f;
    } else if(revive_seen_target != -1 && the_time - revive_seen_time < 0.75f) {
        label = ReviveName(revive_seen_reviver) + " is reviving " + ReviveName(revive_seen_target) + "...";
        fraction = revive_seen_pct / 100.0f;
    } else if(the_time < revive_flash_until) {
        label = revive_flash;
    }
    if(label == "") {
        return;
    }

    float w = float(GetScreenWidth());
    float h = float(GetScreenHeight());
    ImGui_SetNextWindowPos(vec2(0.0f, 0.0f), ImGuiSetCond_Always);
    ImGui_SetNextWindowSize(vec2(w, h), ImGuiSetCond_Always);
    ImGui_PushStyleColor(ImGuiCol_WindowBg, vec4(0.0f, 0.0f, 0.0f, 0.0f));
    ImGui_Begin("coop_revive", ImGuiWindowFlags_NoTitleBar | ImGuiWindowFlags_NoResize | ImGuiWindowFlags_NoMove |
        ImGuiWindowFlags_NoScrollbar | ImGuiWindowFlags_NoInputs | ImGuiWindowFlags_NoSavedSettings |
        ImGuiWindowFlags_NoFocusOnAppearing | ImGuiWindowFlags_NoBringToFrontOnFocus);
    ImGui_SetWindowFontScale(1.6f);

    float bar_w = min(420.0f, w * 0.4f);
    float bar_h = 14.0f;
    vec2 at(w * 0.5f - bar_w * 0.5f, h * 0.68f);
    vec2 size = ImGui_CalcTextSize(label);
    vec2 text_at(w * 0.5f - size.x * 0.5f, at.y - size.y - 8.0f);
    ImDrawList_AddText(text_at + vec2(2.0f, 2.0f), ReviveCol(vec3(0.0f), 0.8f), label);
    ImDrawList_AddText(text_at, ReviveCol(vec3(1.0f), 1.0f), label);
    if(fraction >= 0.0f) {
        ReviveRectFilled(at - vec2(2.0f, 2.0f), at + vec2(bar_w + 2.0f, bar_h + 2.0f), ReviveCol(vec3(0.0f), 0.7f), 3.0f);
        ReviveRectFilled(at, at + vec2(bar_w * fraction, bar_h), ReviveCol(vec3(0.35f, 0.85f, 0.4f), 0.95f), 3.0f);
    }

    ImGui_End();
    ImGui_PopStyleColor();
}
