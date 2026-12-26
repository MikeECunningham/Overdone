"""Exercise flag ownership, authored objectives, role rotation and dropping on two peers."""
import json
import math
import time
from pathlib import Path

from .mode_settings_suite import RENDER_KEYS, SANDBOX_MAP, _code, _probe
from .newcampaign_local_suite import _ready, _rows
from .scenarios import script_errors


def ctf(ctx):
    host = ctx.instance("ctf_host", keys={**RENDER_KEYS, "mp_port": "28241"})
    guest = ctx.instance("ctf_guest", width=1024, height=640, keys={**RENDER_KEYS, "mp_port": "28242"})
    peers = (host, guest)
    assert _probe(host, 'ModSessionFeature("ctf")') == "true"
    _code(host, 'LobbyBeginHost();')
    guest.bridge.call("connect", ip="127.0.0.1:28241")
    host.bridge.wait(lambda: len(_rows(host)) == 2, 30, what="guest at lobby")
    visitor = next(s["id"] for s in _rows(host) if not s["host"])
    _code(host, f'LobbyAddLocalPlayer();LobbySetAllowLatecomers(true);LobbySetSelection("ctf","","{SANDBOX_MAP}",false);'
                'LobbySetModeSetting("og-online-ctf.limit",1);LobbySetModeSetting("progression",0);LobbyStart();')
    for p in peers:
        _ready(p, SANDBOX_MAP)

    def probe(expr, p=host):
        return _probe(p, expr, "level", "level_specific")

    def execute(code):
        _code(host, code, "level", "level_specific")

    def state(p):
        raw = probe('SessionGetModData("og-online-ctf")', p)
        return json.loads(raw) if raw.strip() else {}

    def wait(check, what):
        return host.bridge.wait(check, 40, step=.2, what=what)

    def flag(p, team):
        snap = state(p)
        return next((row for row in snap.get("flags", []) if snap["sites"][row["base"]]["team"] == team),
                    {"seat": -1, "state": -1, "losses": -1})

    def move(actor, where, p=host):
        if p is not host:
            seat = next(s["id"] for s in _rows(p) if s["avatar_id"] == actor)
            actor = next(s["avatar_id"] for s in _rows(host) if s["id"] == seat)
        execute(f'Online_PlaceAvatar({actor},vec3({where[0]},{where[1]+0.9},{where[2]}),vec3(0,0,1));')

    def score(peer, player):
        return next(row for row in peer.bridge.status()["match_score"]["rows"] if row[0] == player)

    def pins(peer, icon):
        return [pin for pin in peer.bridge.status()["waypoints"] if pin["icon"] == icon]

    wait(lambda: all(len(state(p).get("flags", [])) == 2 for p in peers), "two flags on both peers")
    original = state(host)
    assert original["roles"] == [2, 2] and len(original["sites"]) == 2
    assert all(s["kind"] == 3 for s in original["sites"])
    home, target = [s["pos"] for s in original["sites"]]
    base_distance = math.dist(home,target)
    assert base_distance > 45, ("Red Hills bases should be farther apart than the old 22 m ring", home, target)
    seats = _rows(host)
    leader = next(s for s in seats if s["host"])
    helper = next(s for s in seats if not s["host"] and s["id"] != visitor)
    wait(lambda: all(probe(f'CompetitiveSeatAlive({s["id"]})') == "true" for s in seats), "all initial deployments acknowledged")
    host_actor = leader["avatar_id"]
    guest_actor = guest.bridge.me()["id"]
    # Hold pending cues long enough to check routing on both sound devices.
    for p in peers:
        _code(p, "next_alert=the_time+600;", "level", "level_specific")
    for p, base in zip(peers, (original["sites"][1], original["sites"][0])):
        at = p.bridge.me()["pos"]
        assert math.hypot(at[0]-base["pos"][0], at[2]-base["pos"][2]) >= base["field"], (at, base)

    # The two defenders must share the return even when only the guest owns the dying avatar.
    guest_row = next(s for s in seats if s["id"] == visitor)
    execute(f'ReadCharacterID({host_actor}).position=sites[1].pos+vec3(6,1,0);'
            f'ReadCharacterID({helper["avatar_id"]}).position=sites[1].pos+vec3(-6,1,0);')
    move(guest_actor, home, guest)
    try:
        wait(lambda: flag(host, 1)["seat"] == visitor, "remote carrier takes the flag")
    except Exception as exc:
        raise AssertionError((flag(host, 1), flag(host, 2), _rows(host), guest.bridge.me()["pos"], home)) from exc
    wait(lambda: probe("flag_alerts.find(lost_flag)>=0") == "true" and
         probe("flag_alerts.find(took_flag)>=0",guest) == "true", "opposing theft sounds")
    place = [float(probe("home."+axis)) for axis in "xyz"]
    place[1] += 3
    move(guest_actor, place, guest)
    wait(lambda: probe(f'distance(ReadCharacterID({guest_row["avatar_id"]}).position, sites[0].pos)>5') == "true",
         "host sees guest position away from base")
    _code(guest, 'this_mo.velocity=vec3(2,-1,0);invincible=false;ko_shield=0;TakeBloodDamage(10);', guest_actor)
    try:
        wait(lambda: all(flag(p, 1)["state"] == 3 for p in peers), "dropped flag settles on terrain on both peers")
    except Exception as exc:
        raise AssertionError(([flag(p, 1) for p in peers], host.bridge.status()["match_score"])) from exc
    loose = flag(host, 1)
    assert loose["velocity"] == [0, 0, 0] and math.dist(loose["pos"], home) > 2
    wait(lambda: len(pins(host, "flag")) == 2 and len(pins(guest, "flag")) == 1, "loose flag on all views")
    wait(lambda: probe("flag_alerts.find(dropped_flag)>=0") == "true", "owner hears the drop")
    execute(f'ReadCharacterID({host_actor}).position=flags[0].pos+vec3(-.65,.8,0);')
    wait(lambda: all(flag(p,1).get("returners") == 1 for p in peers), "solo return starts on both peers")
    wait(lambda: float(probe("flags[0].return_progress")) > .02, "return makes progress")
    assert math.isclose(float(probe("1.0f/ReturnRate(1)")),3,abs_tol=.001)
    assert math.isclose(float(probe("1.0f/ReturnRate(4)")),1.5,abs_tol=.001)
    assert probe("SessionSave(5)") == "true"
    partial = Path(host.writedir,"Data/SessionSaves/slot5.json")
    wait(partial.exists,"solo return progress saved")
    saved_flag = json.loads(partial.read_text())["session_mods"]["og-online-ctf"]["data"]["flags"][0]
    assert saved_flag["returners"] == 1 and 0 < saved_flag["return_progress"] < 1
    execute(f'ReadCharacterID({host_actor}).position=flags[0].pos+vec3(4,.8,0);')
    wait(lambda: all(probe("flags[0].returners==0 && flags[0].return_progress==0",p)=="true" for p in peers),
         "walking away interrupts the return")
    execute(f'ReadCharacterID({host_actor}).position=flags[0].pos+vec3(-0.65,0.8,0);'
            f'ReadCharacterID({helper["avatar_id"]}).position=flags[0].pos+vec3(0.65,0.8,0);')
    wait(lambda: all(flag(p, 1)["state"] == 0 and score(p, helper["id"])[6] == 1 and score(p, leader["id"])[6] == 1
                     for p in peers), "both teammates credited with the same return")
    assert probe("flag_alerts.find(returned_flag)>=0") == "true"
    move(guest_actor, [target[0]+6, target[1], target[2]], guest)
    def movement(peer):
        avatar = next(s["avatar_id"] for s in _rows(peer) if s["id"] == leader["id"])
        return tuple(float(v) for v in _probe(peer, '""+run_speed+"|"+p_jump_initial_velocity+"|"+p_jump_fuel', avatar).split("|"))
    normal = movement(host)
    def speed_matches(peer, factors):
        return all(math.isclose(v, base * factor, rel_tol=.001) for v, base, factor in zip(movement(peer), normal, factors))
    move(host_actor, target)
    wait(lambda: all(flag(p, 2)["seat"] == leader["id"] for p in peers), "host flag pickup replicated")
    wait(lambda: all(speed_matches(p, (.8, .85, .85)) for p in peers), "carrier movement penalties on both peers")
    wait(lambda: all(len(pins(p, "flag_runner")) == 1 for p in peers), "carrier visible to teammate and opponent")
    friendly, enemy = (pins(p, "flag_runner")[0] for p in peers)
    assert friendly["screen"] == helper["screen"], friendly
    assert friendly["follow"] == enemy["follow"] == leader["id"]
    assert friendly["radius"] > enemy["radius"], (friendly, enemy)
    # Snapshot arrives independently of the steal event for a genuine late join.
    late = ctx.instance("ctf_late", keys={**RENDER_KEYS, "mp_port": "28243"})
    late.bridge.call("connect", ip="127.0.0.1:28241")
    _ready(late, SANDBOX_MAP)
    wait(lambda: flag(late, 2)["seat"] == leader["id"], "late joiner sees existing carrier")
    wait(lambda: any(p["follow"] == leader["id"] for p in pins(late, "flag_runner")), "late joiner sees carrier icon")
    wait(lambda: speed_matches(late, (.8, .85, .85)), "late joiner applies the carrier penalty")
    new_seat = next(s["id"] for s in _rows(host) if s["id"] not in {p["id"] for p in seats})
    wait(lambda: probe(f"CompetitiveSeatAlive({new_seat})") == "true", "late joiner's deployment acknowledged")

    # Use the engine's normal dialogue camera for a fixed screenshot showing
    # the actual meshes and world-space marker under gameplay graphics settings.
    move(host_actor, [target[0] + 2.4, target[1], target[2]])
    wait(lambda: probe('distance(ReadCharacterID(GetPlayerStates()[SeatIndex(GetPlayerStates(),flags[1].seat)].avatar_id).position,sites[1].pos)>2', late)
         == "true", "viewer receives the carrier moving off the pedestal")
    viewer = late.bridge.me()["id"]
    _code(late, 'dialogue_control=true;', viewer)
    _code(late, 'int c=SeatIndex(GetPlayerStates(),flags[1].seat);'
          'vec3 center=ReadCharacterID(GetPlayerStates()[c].avatar_id).position+vec3(0,.35f,0);'
          'vec3 eye=center+vec3(3,1.2f,3);'
          'for(int j=0;j<16;++j){float a=0.785f+j*0.3927f;vec3 p=center+vec3(cos(a)*4,1.3f,sin(a)*4);'
          'if(col.GetRayCollision(center,p)==p){eye=p;break;}}'
          'camera.SetDistance(0);camera.SetPos(eye);camera.LookAt(center);camera.SetFOV(47);camera.FixDiscontinuity();',
          "level", "level_specific")
    time.sleep(.4)
    ctx.shot(late, "flag_runner")
    _code(late, 'dialogue_control=false;', viewer)
    move(host_actor, home)
    wait(lambda: all(flag(p, 2)["losses"] == 1 and score(p, leader["id"])[5] == 1 for p in peers),
         "capturing seat and team both credited")
    wait(lambda: all(speed_matches(p, (1, 1, 1)) for p in (*peers, late)), "capture restores normal movement")
    wait(lambda: probe("flag_alerts.find(scored_flag)>=0") == "true" and
         probe("flag_alerts.find(conceded_flag)>=0",guest) == "true", "opposing capture sounds")
    for p in peers:
        _code(p, "next_alert=0;", "level", "level_specific")
    wait(lambda: all(probe("flag_alerts.isEmpty()",p) == "true" for p in peers), "all queued sound cues played")
    # Start a new match, verify asymmetric defaults and score a loose standard.
    execute('LobbyEndGame();')
    wait(lambda: all(p.bridge.status()["online"]["lobby_waiting"] and not p.bridge.status()["level_loaded"] for p in peers),
         "teams back in the lobby")
    late.stop()
    _code(host, 'LobbySetModeSetting("og-online-ctf.rounds",1);LobbySetModeSetting("og-online-ctf.limit",0);'
                'LobbySetModeSetting("og-online-ctf.asymmetric",1);LobbySetModeSetting("og-online-ctf.carried_only",0);LobbyStart();')
    for p in peers:
        _ready(p, SANDBOX_MAP)
    wait(lambda: state(host).get("roles") == [0, 1] and probe("CompetitiveRoundLive()") == "true", "asymmetric match deployed")
    asym = state(host)
    assert [s["kind"] for s in asym["sites"]] == [1, 2]
    assert len(asym["flags"]) == 1
    guest_actor = guest.bridge.me()["id"]
    wait(lambda: probe(f"CompetitiveSeatAlive({visitor})") == "true", "attacker deployment acknowledged")
    move(guest_actor, asym["sites"][0]["pos"], guest)
    wait(lambda: flag(host, 1)["seat"] == visitor, "attacker steals defender's flag")
    # Save between objective broadcasts. The card must capture the current
    # clock and carrier, even if a previously published snapshot was stale.
    execute('remaining=121;Publish();remaining=77;next_publish=the_time+30;SessionSave(4);')
    card = Path(host.writedir, "Data/SessionSaves/slot4.json")
    wait(card.exists, "CTF save card written")
    saved = json.loads(card.read_text())["session_mods"]["og-online-ctf"]["data"]
    assert 76.0 < saved["remaining"] <= 77.0 and saved["flags"][0]["seat"] == visitor, saved
    assert probe("SessionLoad(4)") == "true"
    wait(lambda: all(p.bridge.status()["online"]["lobby_waiting"] and not p.bridge.status()["level_loaded"] for p in peers),
         "saved CTF lobby restored")
    _code(host, "LobbyStart();")
    for p in peers:
        _ready(p, SANDBOX_MAP)
    wait(lambda: flag(host, 1)["seat"] == visitor and probe("CompetitiveRoundLive()") == "true",
         "resumed flag remains on its slot's avatar")
    # Simulate a flag falling from above the zone, retaining the real last-bearer record.
    execute('flags[0].seat=-1;flags[0].state=airborne;flags[0].pos=sites[1].pos+vec3(0,4,0);'
            'flags[0].velocity=vec3(0,-6,0);')
    wait(lambda: all(score(p, visitor)[5] == 1 for p in peers), "loose flag credited to its last bearer")
    # Place authored goals before the next round, including distinct per-object settings.
    execute('for(int i=0;i<3;++i){array<string> types={"base","capture","combined"};'
            'int id=CreateObject("Data/Objects/ctf/"+types[i]+".xml",true);Object@ obj=ReadObjectFromID(id);'
            'obj.SetTranslation(sites[i==2?1:0].pos+vec3(i,0,0));obj.GetScriptParams().SetInt("Team",i==2?2:1);'
            'if(i>0)obj.GetScriptParams().SetFloat("Capture radius (-1 inherits)",4.5f);'
            'if(i!=1)obj.GetScriptParams().SetFloat("Flag radius (-1 inherits)",1.7f);}')
    wait(lambda: probe("current_round") == "2" and probe("CompetitiveRoundLive()") == "true", "second round deployed")
    second = state(host)
    assert second["roles"] == [1, 0] and [s["kind"] for s in second["sites"]] == [2, 1]
    assert second["sites"][0]["zone"] == 4.5 and abs(second["sites"][1]["reach"] - 1.7) < .001
    # When the flag falls in the other team's zone with no prior bearer, only the team scores.
    execute('flags[0].state=airborne;flags[0].pos=sites[0].pos+vec3(0,4,0);flags[0].velocity=vec3(0,-6,0);')
    wait(lambda: int(dict(host.bridge.status()["match_score"].get("wins", [])).get(1, 0)) == 1, "team-only capture wins round")
    assert sum(r[5] for r in host.bridge.status()["match_score"]["rows"]) == 1
    wait(lambda: probe("current_round") == "3" and probe("CompetitiveRoundLive()") == "true", "roles rotate again")
    execute('remaining=0.1f;')
    wait(lambda: all(p.bridge.status()["match_score"].get("final") and p.bridge.status()["match_score"].get("winner") == "Team 1"
                     for p in peers), "defender holds the flag and wins the match")
    for p in peers:
        assert not script_errors(p), script_errors(p)
    return {"passed": True, "metrics": {"peers_including_late_join": 3, "initial_players": 3,
                                        "asymmetric_rounds": 3, "shared_returns": 1, "alert_types": 6,
                                        "base_spacing_m": round(base_distance)}}


def ctf_perimeter(ctx):
    """Four directions on a map whose navmesh extends beyond the authored play area."""
    host = ctx.instance("ctf_layout", keys={**RENDER_KEYS, "mp_port": "28361"})
    _code(host, f'LobbyBeginHost();LobbyAddBot();LobbyAddBot();LobbyAddBot();'
                f'LobbySetSelection("ctf","","{SANDBOX_MAP}",false);LobbySetForceTeams(true);')
    seats = sorted(_rows(host),key=lambda row: row["id"])
    assert len(seats) == 4
    _code(host, "".join(f'LobbySetPlayerTeam({seat["id"]},{i+1});' for i,seat in enumerate(seats)) + "LobbyStart();")
    _ready(host,SANDBOX_MAP)
    def probe(expr):
        return _probe(host,expr,"level","level_specific")
    host.bridge.wait(lambda: probe("CompetitiveRoundLive() && sites.length()==4") == "true",40,what="four bases deployed")
    snap = json.loads(probe('SessionGetModData("og-online-ctf")'))
    sites = [s["pos"] for s in snap["sites"]]
    # Measure the four directions independently of the layout algorithm.
    angles = sorted(math.atan2(z - 18.5, x - 32.1) % math.tau for x, _, z in sites)
    gaps = [(angles[(i+1)%4]-angles[i]) % math.tau for i in range(4)]
    assert all(.7 < angle < 2.35 for angle in gaps), (angles,gaps)
    _code(host, """
        bool all_connected = true;
        for (uint i = 0; i < sites.length(); ++i) {
            vec3 a=GetNavPointPos(sites[i].pos), b=GetNavPointPos(home);
            NavPath route=GetPath(a,b);
            if(!route.success || route.NumPoints()==0 ||
               distance_squared(route.GetPoint(route.NumPoints()-1),b)>=4) all_connected=false;
            // Alternate a constructed and a skipped temporary in the same
            // stack slot. Skipping the return trip must also skip its destructor.
            if((i & 1) == 0 && !GetPath(b,a).success) all_connected=false;
            if(!GetPath(a,b).success || ((i & 1) != 0 && !GetPath(b,a).success)) all_connected=false;
        }
        SetConfigValueBool("ctf_test_connected", all_connected);
    """, "level", "level_specific")
    assert probe('GetConfigValueBool("ctf_test_connected")') == "true", sites
    for site in snap["sites"]:
        assert math.hypot(site["pos"][0],site["pos"][2]) < 280, ("base on empty terrain beyond the structures",site)
    if probe('GetConfigValueBool("no_decals")') == "true":
        assert int(probe("site_lines.length()")) > 8  # Four two-part pillars plus ground strips.
    else:
        assert probe('rings.length()==4 && ReadObjectFromID(rings[0]).GetType()==_decal_object') == "true"
    # Place the projection on sloping ground and frame it from above. Find a
    # slope from collision data so the fixture survives an art-only map edit.
    _code(host, "dialogue_control=true;",host.bridge.me()["id"])
    _code(host, '''
        float best = 0; vec3 center = FloorAt(home);
        for (int ix=-4; ix<=4; ++ix) for (int iz=-4; iz<=4; ++iz) {
            vec3 at = home + vec3(ix*3,0,iz*3);
            vec3 end = at-vec3(0,12,0);
            vec3 floor = col.GetRayCollision(at+vec3(0,5,0),end);
            if (floor == end) continue;
            float lo = 0, hi = 0; bool valid = true;
            for (int j=0; j<24; ++j) {
                float a = 6.2831853f*j/24;
                vec3 xy = floor+vec3(3*cos(a),0,3*sin(a));
                vec3 bottom = xy-vec3(0,1.5f,0);
                vec3 edge = col.GetRayCollision(xy+vec3(0,1.5f,0),bottom);
                if (edge == bottom) { valid=false; break; }
                lo=min(lo,edge.y-floor.y); hi=max(hi,edge.y-floor.y);
            }
            if (valid && hi-lo>best) { best=hi-lo; center=floor; }
        }
        SetConfigValueFloat("ctf_test_ring_relief",best);
        sites[0].pos=center; sites[0].zone=3; visuals_changed=true;
        camera.SetDistance(0);camera.SetPos(center+vec3(1,8,4));camera.LookAt(center);
        camera.SetFOV(47);camera.FixDiscontinuity();''',"level","level_specific")
    relief=float(probe('GetConfigValueFloat("ctf_test_ring_relief")'))
    assert relief>.5, ("expected uneven ground around the 3m boundary",relief)
    time.sleep(.35)
    ctx.shot(host,"sloped_zone")
    _code(host, "dialogue_control=false;",host.bridge.me()["id"])
    assert not script_errors(host), script_errors(host)
    return {"passed": True, "metrics": {"team_sectors_degrees": [round(math.degrees(v)) for v in gaps],
                                         "ring_ground_relief_m": round(relief,2)}}


def ctf_spires(ctx):
    host = ctx.instance("ctf_spires", keys={**RENDER_KEYS, "mp_port": "28362"})
    level = "Data/Levels/starters/scrubby_hills.xml"
    _code(host, f'LobbyBeginHost();LobbyAddBot();LobbySetSelection("ctf","","{level}",false);'
                'LobbySetForceTeams(true);LobbySetModeSetting("og-online-ctf.rounds",1);')
    seats = sorted(_rows(host), key=lambda row: row["id"])
    _code(host, "".join(f'LobbySetPlayerTeam({row["id"]},{i+1});' for i, row in enumerate(seats)) + "LobbyStart();")
    _ready(host, level)

    def probe(expr):
        return _probe(host, expr, "level", "level_specific")

    host.bridge.wait(lambda: probe("CompetitiveRoundLive() && sites.length()==2") == "true", 40, what="spire bases")
    sites = json.loads(probe('SessionGetModData("og-online-ctf")'))["sites"]
    a, b = [site["pos"] for site in sites]
    separation = math.hypot(a[0]-b[0], a[2]-b[2])
    assert separation > 110 and abs(a[1]-b[1]) < 25, sites
    # Start in the sky to catch enclosed shelves inside a taller stack.
    for i, point in enumerate((a, b)):
        assert 138 < point[1] < 157, point
        hit = f'col.GetRayCollision(sites[{i}].pos+vec3(0,360,0),sites[{i}].pos-vec3(0,2,0))'
        assert probe(f'distance_squared(sites[{i}].pos,{hit}) < .01f') == "true", point
    # In a busy variant the editor can occupy several of the best landings.
    # Ask for more starts with all three territory pads already in use.
    _code(host, """
        array<vec3> taken={vec3(-104,149,-73), vec3(-160,141.6,-38), vec3(-75,154.65,-34)};
        array<vec3>@ starts=CompetitiveBaseSites(home,12,taken);
        bool safe=starts.length()==12;
        for(uint i=0;i<starts.length();i++) {
            vec3 p=starts[i];
            if(p.y<130 || p.y>175) safe=false;
            for(uint j=0;j<taken.length();j++) {
                vec3 delta=p-taken[j];
                if(delta.x*delta.x+delta.z*delta.z<64) safe=false;
            }
            taken.insertLast(p);
        }
        SetConfigValueBool("ctf_test_room",safe);
    """, "level", "level_specific")
    assert probe('GetConfigValueBool("ctf_test_room")') == "true"
    seats = sorted(_rows(host), key=lambda row: row["id"])
    def at_base(seat, site):
        if probe(f'CompetitiveSeatAlive({seat["id"]})') != "true":
            return False
        pos = next(c["pos"] for c in host.bridge.state() if c["id"] == seat["avatar_id"])
        base = site["pos"]
        return abs(pos[1] - base[1]) <= 4 and math.hypot(pos[0]-base[0],pos[2]-base[2]) < 18

    for i, (seat, site) in enumerate(zip(seats, sites)):
        p = f"sites[{i}].pos"
        assert probe(f"col.GetRayCollision({p}+vec3(0,60,0),{p}+vec3(0,1,0)).y <= {p}.y+1.01f") == "true", (
            "automatic base buried inside a spire", site)
        host.bridge.wait(lambda: at_base(seat, site), 25, what="team deploys on its elevated base")
    seat, site = seats[0], sites[0]

    def respawn(base):
        _code(host, "invincible=false;ko_shield=0;TakeBloodDamage(10);", seat["avatar_id"])
        host.bridge.wait(lambda: probe(f'CompetitiveSeatAlive({seat["id"]})') == "false", 12, what="death registered")
        host.bridge.wait(lambda: at_base(seat, base), 25, what="respawn at spire height")

    def footing():
        host.bridge.wait(lambda: _probe(host, "on_ground && knocked_out==_awake", seat["avatar_id"]) == "true",
                         8, what="spawn settled on the spire")
        # Probe the actual character's footing independently of the spawn search.
        _code(host, f'vec3 p=ReadCharacterID({seat["avatar_id"]}).position;' + '''
            vec3 ground=FloorAt(p);
            float relief=0;
            for (int i=0; i<8; ++i) {
                float a=6.2831853f*i/8;
                vec3 q=ground+vec3(cos(a),0,sin(a));
                vec3 hit=col.GetRayCollision(q+vec3(0,1,0),q-vec3(0,16,0));
                relief=max(relief,abs(hit.y-ground.y));
            }
            level.SendMessage("spawn_relief "+relief);
        ''', "level", "level_specific")
        relief = float(host.bridge.call("level_messages", prefix="spawn_relief ")["messages"][-1].split()[1])
        assert relief < .65, ("unsafe footing within 1 m of deployment", relief, host.bridge.me()["pos"])
        return relief

    samples = [footing()]
    respawn(site)
    samples.append(footing())
    # A standard water volume can leave the collision mesh and navmesh
    # unchanged. Flood one stock landing, then remove the hazard. Neither
    # replan should disturb the far team's position or the live flags.
    _code(host, '''
        int id=CreateObject("Data/Objects/Hotspots/wet_cube.xml",true);
        Object@ water=ReadObjectFromID(id);
        water.SetTranslation(sites[0].pos);
        water.SetScale(vec3(2.0f));
        water.GetScriptParams().SetInt("Invisible",1);
        level.SendMessage("water_id "+id);
    ''', "level", "level_specific")
    water = int(host.bridge.call("level_messages", prefix="water_id ")["messages"][-1].split()[1])

    def check_sites(flooded):
        _code(host, '''
            array<vec3> reserved;
            array<vec3>@ bases=CompetitiveBaseSites(home,2,reserved);
            bool valid=bases.size()==2 && distance(bases[1],sites[1].pos)<0.1f;
            float moved=valid ? distance(bases[0],sites[0].pos) : -1.0f;
            level.SendMessage("site_offset "+moved);
        ''', "level", "level_specific")
        offset = float(host.bridge.call("level_messages", prefix="site_offset ")["messages"][-1].split()[1])
        return offset >= 6 if flooded else 0 <= offset < .1

    host.bridge.wait(lambda: check_sites(True), 8, what="flag placement avoids deep water")
    _code(host, f'ReadObjectFromID({water}).SetEnabled(false);', "level", "level_specific")
    host.bridge.wait(lambda: check_sites(False), 8, what="disabled water allows stock placement")
    # Place the next round's authored base on the lip of a spire. The old
    # four 45 cm samples all hit ground, but one step led into a lethal drop.
    _code(host, '''
        vec3 edge=vec3(-122.497f,141.517f,-4.19f);
        for (int i=0; i<2; ++i) {
            int id=CreateObject("Data/Objects/ctf/combined.xml",true);
            Object@ marker=ReadObjectFromID(id);
            marker.SetTranslation(i==0 ? edge : sites[i].pos);
            marker.GetScriptParams().SetInt("Team",i+1);
        }
        EndCTFDefenseRound(1);
    ''', "level", "level_specific")
    host.bridge.wait(lambda: probe("current_round==2 && CompetitiveRoundLive()") == "true", 30,
                     what="round with a cliffside base")
    edge = json.loads(probe('SessionGetModData("og-online-ctf")'))["sites"][0]
    assert probe("col.GetRayCollision(sites[0].pos+vec3(1,1,0),sites[0].pos+vec3(1,-16,0)).y < sites[0].pos.y-12") == "true", edge
    host.bridge.wait(lambda: at_base(seat, edge), 25, what="team deploys near the cliffside base")
    samples.append(footing())
    respawn(edge)
    samples.append(footing())
    assert not script_errors(host), script_errors(host)
    return {"passed": True, "metrics": {"base_separation_m": round(separation, 1),
                                        "max_spawn_relief_m": round(max(samples), 3)}}


def ctf_build(ctx):
    """Place the three objective types through Build, play the saved overlapping bases."""
    host = ctx.instance("ctf_build", keys={**RENDER_KEYS, "mp_port": "28251"})
    _code(host, f'LobbyBeginHost();LobbyAddBot();LobbySetSelection("build","","{SANDBOX_MAP}",true);LobbyStart();')
    _ready(host, SANDBOX_MAP)
    host.bridge.call("build", on=True)
    assert host.bridge.call("build", editor=True)["editor_ok"]
    origin = host.bridge.me()["pos"]
    placements = [("base", 1, -.5), ("capture", 1, -4), ("combined", 2, .5)]
    for kind, team, offset in placements:
        path = f"Data/Objects/ctf/{kind}.xml"
        pos = [origin[0] + offset, origin[1] - .6, origin[2]]
        host.bridge.call("edit", op="spawn", path=path, pos=pos)
        found = host.bridge.call("edit", op="find", path=path)["objects"]
        assert len(found) == 1, (kind, found)
        obj = found[0]["id"]
        _code(host, f'ReadObjectFromID({obj}).GetScriptParams().SetInt("Team",{team});', "level")
    path = "Data/Levels/ctf_editor_overlap.xml"
    map_file = Path(host.writedir, path)
    assert host.bridge.call("build", save_to=str(map_file))["save_to_ok"]
    saved = map_file.read_text().replace("\\", "/")
    assert all(f"Data/Objects/ctf/{kind}.xml" in saved for kind, _, _ in placements)
    assert "Data/Objects/ctf/pedestal.xml" not in saved, "runtime preview leaked into saved map"
    _code(host, "LobbyEndGame();", "level")
    host.bridge.wait(lambda: host.bridge.status()["online"]["lobby_waiting"] and not host.bridge.status()["level_loaded"], 50,
                     what="editor closed")
    _code(host, f'LobbySetSelection("ctf","","{path}",false);LobbyStart();')
    _ready(host, path)
    host.bridge.wait(lambda: _probe(host, "CompetitiveRoundLive()", "level", "level_specific") == "true", 45,
                     what="contested bases deployed")
    state = json.loads(_probe(host, 'SessionGetModData("og-online-ctf")', "level", "level_specific"))
    assert [(s["kind"], s["team"]) for s in state["sites"]] == [(1, 1), (2, 1), (3, 2)], state
    enemy_bases = {s["team"]: s for s in state["sites"] if s["kind"] & 1}
    for player in _rows(host):
        obj = player["avatar_id"]
        host.bridge.wait(lambda: _probe(host, f'CompetitiveSeatAlive({player["id"]})', "level") == "true", 20,
                         what="seat spawned outside contested base")
        team = int(_probe(host, f'LobbyGetAssignedTeam({obj})', "level"))
        enemy = enemy_bases[3-team]
        at = next(c["pos"] for c in host.bridge.state() if c["id"] == obj)
        assert math.hypot(at[0]-enemy["pos"][0], at[2]-enemy["pos"][2]) >= enemy["field"], (team, at, enemy)
        if player["bot"]:
            host.bridge.wait(lambda: _probe(host, "ctf_has_goal", obj) == "true", 10, what="bot assigned its flag objective")
            goal = [float(_probe(host, "ctf_goal_"+axis, obj)) for axis in "xyz"]
            assert math.dist(goal, enemy["pos"]) < .01, (goal, enemy)
            host.bridge.wait(lambda: math.dist(at, next(c["pos"] for c in host.bridge.state() if c["id"] == obj)) > 1.5,
                             10, what="bot moves from its spawn")
    card = Path(host.writedir, "Data/SessionSaves/slot0.json")
    host.bridge.wait(lambda: card.exists() and len(json.loads(card.read_text()).get("session_mods", {})
                     .get("og-online-ctf", {}).get("data", {}).get("flags", [])) == 2, 10,
                     what="autosave contains both flags and bases")
    assert not script_errors(host), script_errors(host)
    return {"passed": True, "metrics": {"placed_types": 3, "overlapping_bases": 2}}


def ctf_intermissions(ctx):
    """Carrier death stays live. Recap saves resume even with legacy shop flags."""
    host = ctx.instance("ctf_shop_host", keys={**RENDER_KEYS, "mp_port": "28261", "difficulty_scaling": "true"})
    guest = ctx.instance("ctf_shop_guest", keys={**RENDER_KEYS, "mp_port": "28262"})
    peers = (host, guest)
    _code(host, 'LobbyBeginHost();')
    guest.bridge.call("connect", ip="127.0.0.1:28261")

    def wait(check, what):
        return host.bridge.wait(check, 45, step=.15, what=what)

    def probe(expr, p=host):
        return _probe(p, expr, "level", "level_specific")

    def execute(code):
        _code(host, code, "level", "level_specific")

    wait(lambda: len(_rows(host)) == 2, "guest joins host")
    _code(host, f'LobbySetSelection("ctf","","{SANDBOX_MAP}",false);'
          'LobbySetModeSetting("og-online-ctf.asymmetric",1);LobbySetModeSetting("og-online-ctf.rounds",1);'
          'LobbySetTeamSetting("og-online-ctf.role",1,2);LobbySetTeamSetting("og-online-ctf.role",2,2);')
    legacy = {"progression": 1, "progression_shop": 1, "progression_shop_round": 1,
              "progression_shop_death": 1, "og-online-scaling.competitive_round": 1,
              "og-online-scaling.competitive_death": 1, "challenge_round": 4}
    for key, value in legacy.items():
        assert _probe(host, f'LobbySetModeSetting("{key}",{value})') == "false", key
    assert _probe(host, 'LobbyStart()') == "true"

    def check_pvp():
        for peer in peers:
            assert probe("!ProgressionEnabled() && !ProgressionShopOpen() && Online_ChallengePressure()==0", peer) == "true"

    for p in peers:
        _ready(p, SANDBOX_MAP)
    wait(lambda: all(probe("CompetitiveRoundLive() && flags.length()==2", p) == "true" for p in peers), "round on both peers")
    leader, visitor = sorted(_rows(host), key=lambda s: not s["host"])
    wait(lambda: all(probe(f'CompetitiveSeatAlive({s["id"]})') == "true" for s in (leader, visitor)), "both deployments acknowledged")
    victim = visitor["avatar_id"]
    execute(f'Online_PlaceAvatar({victim},sites[0].pos+vec3(0,.9f,0),vec3(0,0,1));')
    wait(lambda: all(probe(f'flags[0].seat=={visitor["id"]}', p) == "true" for p in peers), "guest takes flag")
    execute(f'Online_PlaceAvatar({victim},(sites[0].pos+sites[1].pos)*.5f+vec3(0,8,0),vec3(0,0,1));')
    wait(lambda: probe("distance(flags[0].pos,sites[0].pos)>8") == "true", "carrier leaves their victim's base")
    _code(guest, 'this_mo.velocity=vec3(0,-1,0);invincible=false;ko_shield=0;TakeBloodDamage(10);', guest.bridge.me()["id"])
    wait(lambda: all(probe("CompetitiveRoundLive() && flags[0].state==on_ground && flags[0].seat<0", p) == "true"
                     for p in peers), "the dropped flag settles on both peers without a death shop")
    check_pvp()
    clock = [float(probe("remaining", p)) for p in peers]
    wait(lambda: all(float(probe("remaining", p)) < before - .4 for p, before in zip(peers, clock)),
         "objective clocks continue after the death")
    wait(lambda: probe(f'CompetitiveSeatAlive({visitor["id"]})') == "true", "guest respawns separately")
    assert probe(f'distance(flags[0].pos,ReadCharacterID({victim}).position)>2 && flags[0].seat<0') == "true"

    execute(f'Online_PlaceAvatar({leader["avatar_id"]},sites[1].pos+vec3(0,.9f,0),vec3(0,0,1));')
    wait(lambda: all(probe(f'flags[1].seat=={leader["id"]}', p) == "true" for p in peers), "living carrier before recap")
    execute("EndCTFDefenseRound(1);")
    wait(lambda: all(probe("!CompetitiveRoundLive()", p) == "true" for p in peers), "round recap replicated")
    clock = [probe("remaining", p) for p in peers]
    time.sleep(.65)
    assert clock == [probe("remaining", p) for p in peers]
    check_pvp()
    assert probe("SessionSave(3)") == "true"
    card = Path(host.writedir, "Data/SessionSaves/slot3.json")
    wait(card.exists, "round recap saved")
    record = json.loads(card.read_text())
    saved = record["session_mods"]["og-online-ctf"]["data"]
    assert saved["flags"][1]["seat"] == leader["id"] and not saved["advancing"]
    assert record["world"]["match_score"]["recap_elapsed"] > 0
    # Older host saves can contain valid co-op settings in their competitive
    # group. They must load without reopening a shop or scaling either team.
    record["rules"]["mode_settings"]["ctf"].update(legacy)
    card.write_text(json.dumps(record))
    assert probe("SessionLoad(3)") == "true"
    wait(lambda: all(p.bridge.status()["online"]["lobby_waiting"] and not p.bridge.status()["level_loaded"] for p in peers),
         "saved recap returns to lobby")
    for key in legacy:
        assert _probe(host, f'LobbyGetModeSetting("{key}")') == "0", key
    assert _probe(host, "LobbyStart()") == "true"
    for p in peers:
        _ready(p, SANDBOX_MAP)
    wait(lambda: all(probe(f'!CompetitiveRoundLive() && flags.length()==2 && flags[1].seat=={leader["id"]}', p)
                     == "true" for p in peers), "restored recap retains the living carrier")
    assert all(abs(float(probe("remaining", p))-saved["remaining"]) < .05 for p in peers)
    check_pvp()
    wait(lambda: all(probe("CompetitiveRound()==2 && CompetitiveRoundLive() && flags[0].state==at_base && flags[1].state==at_base", p)
                     == "true" for p in peers), "round two starts directly after recap and resets both flags")
    check_pvp()
    # Exercise the stale death-shop setting as well as the round setting.
    alive = f'CompetitiveSeatAlive({leader["id"]})'
    wait(lambda: probe(alive) == "true", "host deployed for round two")
    execute('Online_ChallengeCompletion("legacy_ctf");')
    _code(host, 'invincible=false;ko_shield=0;TakeBloodDamage(10);', host.bridge.me()["id"])
    wait(lambda: probe(alive) == "false", "host death registered in the restored game")
    check_pvp()
    wait(lambda: probe(alive) == "true", "automatic respawn despite the old death-shop setting")
    check_pvp()
    for p in peers:
        assert not script_errors(p), script_errors(p)
    return {"passed": True, "metrics": {"peers": 2, "recaps_restored": 1, "shops": 0}}
