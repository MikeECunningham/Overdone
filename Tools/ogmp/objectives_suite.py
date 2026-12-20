"""Exercise real lobby deployment, script rendering, and objective scoring."""
import math
import os
import time
from itertools import combinations

from .mode_settings_suite import RENDER_KEYS, SANDBOX_MAP, _probe, _code
from .newcampaign_local_suite import _ready, _rows
from .scenarios import script_errors


def objectives(ctx):
    h = ctx.instance("objective_host", width=960, height=540, keys={**RENDER_KEYS, "mp_port":"31850"})
    _code(h, "LobbyBeginHost();LobbyAddLocalPlayer();")
    # Captures and fuses count simulation time. Split-screen software rendering
    # can advance only a few simulation steps per second of wall time.
    timeout = 60 if os.environ.get("LIBGL_ALWAYS_SOFTWARE", "").lower() in ("true", "1") else 20

    def scores():
        return h.bridge.status()["match_score"]

    def wait(predicate, what):
        return h.bridge.wait(predicate, timeout, step=.15, what=what)

    def icons(name):
        return [pin for pin in h.bridge.status()["waypoints"] if pin["icon"] == name]

    def move(actor, at):
        _code(h, f'Online_PlaceAvatar({actor},vec3({at[0]},{at[1]+.9},{at[2]}),vec3(0,0,1));', "level")

    def attach(actor):
        # Do not attach until the asynchronous PlaceAvatar script has
        # settled and put the new actor into its playable state.
        wait(lambda: _probe(h,"on_ground && knocked_out == _awake",actor)=="true", "avatar on the ground")
        items = h.bridge.call("state")["items"]
        blades = [i for i in items if i["file"] == "Data/Items/heavenly_blade.xml"]
        assert blades, items
        blade = min(blades,key=lambda i:i["id"])
        _code(h, f'AttachWeapon({blade["id"]});',actor)
        assert int(_probe(h,"weapon_slots[primary_weapon_slot]",actor)) == blade["id"]
        try:
            wait(lambda: any(marker[3] == "Carrier" for marker in scores()["markers"]), "held blade")
        except Exception as exc:
            raise AssertionError((scores(), h.bridge.call("state")["items"],_rows(h))) from exc

    def spacing(a,b):
        return math.hypot(a[0]-b[0], a[2]-b[2])

    modes = ["territories", "ctf", "hill", "blade", "assault", "vip", "juggernaut", "infection"]
    for mode in modes:
        assert _probe(h, f'LobbySetSelection("{mode}","","{SANDBOX_MAP}",false)') == "true"
        if mode=="assault":
            _code(h,'LobbySetModeSetting("pvp.assault.fuse",2);')
        _code(h, 'LobbyStart();')
        _ready(h, SANDBOX_MAP)
        wait(lambda: scores().get("live"), mode + " starts")
        assert not script_errors(h), script_errors(h)
        seats = _rows(h)
        assert len(seats)==2
        actor = next(p["avatar_id"] for p in seats if p["host"])
        if mode not in ("infection", "ctf"):
            wait(lambda: scores().get("markers"), mode + " creates objectives")
            wait(lambda: _probe(h,"objectives.length()", "level", "level_specific") != "0", mode+" draws markers")
        if mode == "hill":
            wait(lambda: len(icons("hill")) == 2, "hill on both screens")
            move(actor,scores()["markers"][0])
            wait(lambda: any(row[1]>0 for row in scores()["teams"]), "exclusive occupancy")
        elif mode == "territories":
            zones = scores()["markers"]
            assert len(zones)==3, zones
            gap = min(spacing(a,b) for a,b in combinations(zones,2))
            assert gap > 75, ("zones clustered at the campaign entry", zones)
            rival = next(p["avatar_id"] for p in seats if not p["host"])
            wait(lambda: all(_probe(h,"on_ground",seat)=="true" for seat in (actor,rival)), "teams deployed")
            positions = {p["id"]:p["pos"] for p in h.bridge.state()}
            assert spacing(positions[actor],positions[rival])>150,positions
            assert all(spacing(positions[p],z)>20 for p in (actor,rival) for z in zones)
            move(actor,zones[0])
            def claiming():
                zone=scores()["markers"][0]
                return zone[3]=="Capturing" and zone[4]==0 and 0.15<zone[6]<1 and zone[9]==1
            wait(claiming,"visible progress from the claiming team")
            wait(lambda: {p["number"] for p in icons("territory")} == {1, 2, 3}
                 and any(p["number"] == 1 and p["progress"] > 0 for p in icons("territory")),
                 "numbered territory with capture meter")
            ctx.shot(h,"capturing")
            move(rival,[zones[0][0]+1.8,zones[0][1],zones[0][2]])
            wait(lambda: scores()["markers"][0][3]=="Contested","contested territory")
            wait(lambda: any(p["number"] == 1 for p in icons("contested")), "crossed swords on contested zone")
            paused=scores()["markers"][0][6]
            time.sleep(.55)
            assert scores()["markers"][0][6]==paused,scores()
            move(rival,positions[rival])
            wait(lambda: scores()["markers"][0][4] == 1, "capture territory after contest")
            wait(lambda: dict(scores()["teams"])[1] > 0, "held territory awards team points")
            ctx.shot(h,"secured")
        elif mode == "blade":
            wait(lambda: len(icons("sword")) == 2, "loose Heavenly Blade")
            attach(actor)
            wait(lambda: len(icons("sword_runner")) == 2, "blade carrier on both screens")
            ctx.shot(h,"sword_runner")
            wait(lambda: any(row[1]>0 for row in scores()["teams"]), "blade earns points")
        elif mode == "assault":
            pedestals=[m for m in scores()["markers"] if m[3]=="Pedestal"]
            assert len(pedestals)==2 and spacing(*pedestals)>150,pedestals
            defender = next(p["avatar_id"] for p in seats if not p["host"])
            move(defender, next(m for m in scores()["markers"] if m[3] == "Pedestal" and m[4]==1))
            attach(actor)
            move(actor, next(m for m in scores()["markers"] if m[3] == "Pedestal" and m[4]==2))
            wait(lambda: any(m[7]==2 for m in scores()["markers"]), "plant blade")
            wait(lambda: any(p["progress"] > 0 for p in icons("planted")), "planted blade timer")
            ctx.shot(h,"planted")
            wait(lambda: any(row[1]>0 for row in scores()["teams"]), "detonation")
        elif mode in ("vip", "juggernaut"):
            icon = "crown" if mode == "vip" else "wolf"
            wait(lambda: len(icons(icon)) == (4 if mode == "vip" else 2), "role icons on both screens")
            ctx.shot(h,icon)
        elif mode == "infection":
            chars = {p["teams"]: p["id"] for p in h.bridge.state() if p["id"] in [s["avatar_id"] for s in seats]}
            _code(h, f'invincible=false;ko_shield=0;TakeBloodDamage(10,{chars["lobby_team_2"]});', chars["lobby_team_1"])
            wait(lambda: scores()["winner"] == "Team 2", "last human converted")
        elif mode == "ctf":
            wait(lambda: _probe(h,"flags.length()", "level", "level_specific") == "2", "ctf deploys two flags")
            wait(lambda: len(icons("flag_goal")) == 4, "one combined flag and goal icon per site per screen")
            for screen in (1, 2):
                pins = [p for p in icons("flag_goal") if p["screen"] == screen]
                assert len(pins) == 2, pins
                for pin in pins:
                    assert (screen-1)*270 + pin["radius"] <= pin["y"] <= screen*270 - pin["radius"], pin
                assert math.dist(*[(p["x"], p["y"]) for p in pins]) > sum(p["radius"] for p in pins), pins
            ctx.shot(h,"ctf_points")
        assert not script_errors(h), script_errors(h)
        _code(h, 'LobbyEndGame();', 'level')
        wait(lambda: h.bridge.status()["online"]["lobby_waiting"] and not h.bridge.status()["level_loaded"], "return to lobby")
    return {"passed":True, "metrics":{"modes":len(modes), "min_territory_gap":round(gap)}}


def objective_peers(ctx):
    """Verify a remote carrier, save/load ownership and remote score snapshots."""
    from pathlib import Path
    import json
    host = ctx.instance("objective_host_mp", width=960, height=540, keys={**RENDER_KEYS, "mp_port":"31851"})
    guest = ctx.instance("objective_guest_mp", width=960, height=540, keys={**RENDER_KEYS, "mp_port":"31852"})
    peers = (host,guest)

    def wait(predicate, name):
        return host.bridge.wait(predicate,40,step=.2,what=name)

    def score(peer):
        return peer.bridge.status()["match_score"]

    def blades(peer):
        return [item for item in peer.bridge.call("state")["items"] if item["file"] == "Data/Items/heavenly_blade.xml"]

    def seats(peer):
        return sorted(_rows(peer),key=lambda p: not p["host"])

    def blade_icons(peer):
        return [(p["icon"], p["follow"]) for p in peer.bridge.status()["waypoints"]
                if p["icon"] in ("sword", "sword_runner")]

    _code(host, "LobbyBeginHost();LobbySetAllowLatecomers(true);")
    guest.bridge.call("connect", ip="127.0.0.1:31851")
    wait(lambda: len(seats(host))==2,"join")
    _code(host,f'LobbySetSelection("blade","","{SANDBOX_MAP}",false,3);LobbyStart();')
    for p in peers:
        _ready(p,SANDBOX_MAP)
    wait(lambda: all(score(p).get("live") and len(blades(p))==1 for p in peers),"same objective on both peers")
    rival=seats(guest)[1]["avatar_id"]
    wait(lambda: _probe(guest,"on_ground",rival)=="true","remote fighter deployed")
    _code(guest,f'AttachWeapon({blades(guest)[0]["id"]});',rival)

    def carried(p,points):
        return (len(blades(p)) == 1 and blades(p)[0]["held_by"] == seats(p)[1]["avatar_id"] and
                any(row[3] == "Carrier" for row in score(p).get("markers",[])) and
                blade_icons(p) == [("sword_runner", seats(p)[1]["id"])] and
                dict(score(p).get("teams",[])).get(2,0)>=points)
    try:
        wait(lambda: all(carried(p,2) for p in peers),"remote carrier scores on both peers")
        ctx.shot(guest, "blade_guest")
        wait(lambda: all(carried(p,5) for p in peers),"guest HUD continues scoring while blade is held")
        ctx.shot(guest, "blade_guest_later")
        who = seats(host)[1]["avatar_id"]
        _code(host,f'PvPPowerup({who},"haste");', "level")
        wait(lambda: _probe(guest, f'PvPTrait({rival},"speed")', "level")=="150", "remote haste")
        card = Path(host.writedir,"Data/SessionSaves/slot1.json")
        assert _probe(host,"SessionSave(1)","level")=="true"
        wait(card.is_file,"held blade snapshot")
        world=json.loads(card.read_text())["world"]
        points=next(r[1] for r in world["match_score"]["teams"] if r[0]==2)
        assert len(world["match_score"]["objectives"]["blades"])==1
        assert _probe(host,"SessionLoad(1)","level")=="true"
        wait(lambda: all(p.bridge.status()["online"]["lobby_waiting"] and not p.bridge.status()["level_loaded"]
                         for p in peers),"load lobby")
        wait(lambda: all(_probe(p,"LobbyGetSaveSlot()")=="1" for p in peers),"save selected on both")
        assert all(_probe(p,"LobbyGetLayout()") == "3" for p in peers)
        assert _probe(host,"LobbyStart()")=="true"
        for p in peers:
            _ready(p,SANDBOX_MAP)
        wait(lambda: all(carried(p,points+1) for p in peers),"one restored blade continues scoring")
        for peer in peers:
            items = peer.bridge.call("state")["items"]
            assert len([item for item in items if item["file"] != "Data/Items/heavenly_blade.xml"]) == 5, items
        rival=seats(guest)[1]["avatar_id"]
        wait(lambda: _probe(guest, f'PvPTrait({rival},"speed")', "level")=="150", "restored haste")
        _code(guest,f'invincible=false;ko_shield=0;TakeBloodDamage(10,{seats(guest)[0]["avatar_id"]});',rival)
        wait(lambda: all(len(blades(p))==1 and blades(p)[0]["held_by"]<0 for p in peers),"death drops objective")
        wait(lambda: all(blade_icons(p) == [("sword", -1)] for p in peers), "loose sword replaces carrier on both views")
        previous = dict(score(host)["teams"])[2]
        _code(host,f'AttachWeapon({blades(host)[0]["id"]});',seats(host)[0]["avatar_id"])
        wait(lambda: all(dict(score(p)["teams"])[1] >= 3 for p in peers), "host pickup scores on both peers")
        assert all(dict(score(p)["teams"])[2] == previous for p in peers)
        ctx.shot(guest, "blade_host")
        late = ctx.instance("blade_late", width=960, height=540, keys={**RENDER_KEYS, "mp_port":"31859"})
        try:
            late.bridge.call("connect", ip="127.0.0.1:31851")
            _ready(late, SANDBOX_MAP)
            wait(lambda: score(late).get("live") and dict(score(late).get("teams",[])).get(1,0) >= 3,
                 "late joiner receives the current blade score")
            wait(lambda: blade_icons(late) == [("sword_runner", seats(host)[0]["id"])], "late joiner sees host carrying blade")
            at_join = dict(score(late)["teams"])[1]
            wait(lambda: dict(score(late)["teams"])[1] >= at_join + 2, "late joiner's HUD advances")
            assert dict(score(late)["teams"])[2] == previous
            ctx.shot(late,"blade_late")
        finally:
            late.stop()
    except Exception as exc:
        raise AssertionError([(score(p),blades(p),seats(p)) for p in peers]) from exc
    _code(host,'LobbyEndGame();','level')
    wait(lambda: all(p.bridge.status()["online"]["lobby_waiting"] and not p.bridge.status()["level_loaded"]
                     for p in peers), "return to lobby")
    _code(host,f'LobbySetSelection("territories","","{SANDBOX_MAP}",false);LobbyStart();')
    for p in peers:
        _ready(p,SANDBOX_MAP)
    wait(lambda: all(len(score(p).get("markers",[]))==3 for p in peers),"territories replicated")
    rival=seats(guest)[1]["avatar_id"]
    wait(lambda: _probe(guest,"on_ground",rival)=="true","guest deployed away from territories")
    zone=score(guest)["markers"][0]
    remote=seats(host)[1]["avatar_id"]
    _code(host, f'Online_PlaceAvatar({remote},vec3({zone[0]},{zone[1]+.9},{zone[2]}),vec3(0,0,1));', "level")
    def claim(p):
        marker=score(p)["markers"][0]
        return marker[3]=="Capturing" and marker[9]==2 and marker[6]>.1
    wait(lambda: all(claim(p) for p in peers),"same claimant and visible progress on both peers")
    ctx.shot(guest,"claim")
    wait(lambda: all(score(p)["markers"][0][4]==2 and dict(score(p)["teams"])[2]>0 for p in peers),
         "guest claim and team score replicated")
    initial = dict(score(guest)["teams"])[2]
    wait(lambda: all(dict(score(p)["teams"])[2] >= initial + 2 for p in peers),
         "held territory keeps scoring on both HUDs")
    ctx.shot(guest,"held_score")
    assert all(not script_errors(p) for p in peers)
    return {"passed":True,"metrics":{"peers":3,"restored_points":points,"late_join_score":at_join,"remote_capture":True}}


def objective_variants(ctx):
    """Command simultaneous defeats and inspect per-viewer waypoint policy."""
    h=ctx.instance("objective_variants", width=960, height=540, keys={**RENDER_KEYS, "mp_port":"31853"})
    _code(h,"LobbyBeginHost(); LobbyAddLocalPlayer(); LobbyAddLocalPlayer(); LobbyAddLocalPlayer();")
    assert len(_rows(h))==4, _rows(h)

    def score():
        return h.bridge.status()["match_score"]

    def wait(predicate,label):
        return h.bridge.wait(predicate,20,step=.15,what=label)

    def actors(team):
        return [p["id"] for p in h.bridge.state() if p["teams"]=="lobby_team_"+str(team) and
                p["id"] in {s["avatar_id"] for s in _rows(h)}]

    def start(mode,variant,settings=""):
        assert _probe(h,f'LobbySetSelection("{mode}","","{SANDBOX_MAP}",false)')=="true"
        if variant:
            assert _probe(h,f'LobbyApplyVariant("{variant}")')=="true"
        _code(h,settings+'LobbyStart();')
        _ready(h,SANDBOX_MAP)
        wait(lambda: score().get("live") and all(_probe(h, "on_ground",p["avatar_id"])=="true"
                                                for p in _rows(h)), "all seats deployed")

    def end():
        assert not script_errors(h),script_errors(h)
        _code(h,'LobbyEndGame();',"level")
        wait(lambda: h.bridge.status()["online"]["lobby_waiting"] and not h.bridge.status()["level_loaded"], "return")

    def defeat(victims,attacker):
        _code(h,''.join(f'ReadCharacterID({v}).Execute("invincible=false;ko_shield=0;TakeBloodDamage(10,{attacker});");'
                        for v in victims),"level")

    for variant in ("Defection","Flu d'etat"):
        start("infection",variant)
        team1,team2=actors(1),actors(2)
        assert len(team1)==len(team2)==2
        assert all(_probe(h, f'PvPTrait({a},"convertible")==1 && PvPTrait({a},"convert")==1',a)=="true"
                   for a in team1+team2)
        defeat(team2,team1[0])
        if variant=="Defection":
            wait(lambda: len(actors(1))==3 and len(actors(2))==1,"only one defection on simultaneous defeats")
            assert _probe(h,f'PvPTrait({actors(2)[0]},"convertible")',"level")=="0"
            assert not score()["winner"]
        else:
            wait(lambda: score()["winner"]=="Team 1","conversion-only victory")
            assert all(v==0 for _,v in score()["teams"])
        end()

    start("vip","Honor guard",'LobbySetModeSetting("pvp.vip.markers_enemy_role",0);')
    assert _probe(h,'ShowWaypoint("role",1,1) && !ShowWaypoint("role",1,2) && ShowWaypoint("role",0,2)',
                  "level","level_specific")=="true"
    markers=score()["markers"]
    assert len([m for m in markers if m[3]=="VIP"])==2
    crowns = {m[4]: m[8] for m in markers if m[3] == "VIP"}
    # Automatic team assignments can differ from the original lobby slots.
    teams = {actor: team for team in crowns for actor in actors(team)}
    expected = sorted((s["screen"], crowns[teams[s["avatar_id"]]]) for s in _rows(h))
    wait(lambda: sorted((p["screen"], p["follow"]) for p in h.bridge.status()["waypoints"]
                        if p["icon"] == "crown") == expected, "only friendly VIP visible in each view")
    target=next(m for m in markers if m[3]=="VIP" and m[4]==2)
    chars={p["id"]:p["pos"] for p in h.bridge.state()}
    victim=min(actors(2),key=lambda p: sum((chars[p][i]-target[i])**2 for i in [0,2]))
    defeat([victim],actors(1)[0])
    wait(lambda: dict(score()["teams"])[1]==1,"VIP takedown awarded")
    end()

    start("juggernaut","","")
    seats=_rows(h)
    champions=[s for s in seats if _probe(h,f'PvPTrait({s["avatar_id"]},"bone")',"level")=="250"]
    assert len(champions)==1
    champion=champions[0]["avatar_id"]
    hunter=next(s for s in seats if s["avatar_id"]!=champion)
    defeat([champion],hunter["avatar_id"])
    wait(lambda: any(m[3]=="Big Bad Wolf" and m[8]==hunter["id"] for m in score()["markers"]),
         "new Big Bad Wolf inherits title")
    avatar=next(s["avatar_id"] for s in _rows(h) if s["id"]==hunter["id"])
    assert _probe(h,f'PvPTrait({avatar},"bone")',"level")=="250"
    assert dict(score()["teams"])[hunter["id"]]==1
    end()
    return {"passed":True,"metrics":{"variants":4,"seats":4}}


def objective_build(ctx):
    """Author and reload a zone to verify authored geometry wins over sampling."""
    import math
    from pathlib import Path
    h = ctx.instance("objective_build", width=960, height=540, keys={**RENDER_KEYS, "mp_port":"31854"})
    _code(h, f'LobbyBeginHost();LobbyAddLocalPlayer();LobbySetSelection("build","","{SANDBOX_MAP}",true);LobbyStart();')
    _ready(h,SANDBOX_MAP)
    h.bridge.call("build",on=True)
    assert h.bridge.call("build",editor=True)["editor_ok"]
    path="Data/Objects/pvp/zone.xml"
    pos=h.bridge.me()["pos"]
    pos[0]+=4
    pos[1]-=.8
    h.bridge.call("edit",op="spawn",path=path,pos=pos)
    found=h.bridge.call("edit",op="find",path=path)["objects"]
    assert len(found)==1,found
    obj=found[0]["id"]
    _code(h,f'ReadObjectFromID({obj}).GetScriptParams().SetFloat("PvP zone radius",6.5f);', "level")
    level="Data/Levels/obj_author.xml"
    destination=Path(h.writedir,level)
    assert h.bridge.call("build",save_to=str(destination))["save_to_ok"]
    assert path in destination.read_text().replace("\\","/")
    _code(h,"LobbyEndGame();","level")
    h.bridge.wait(lambda: h.bridge.status()["online"]["lobby_waiting"] and not h.bridge.status()["level_loaded"],
                  45,what="close editor")
    _code(h,f'LobbySetSelection("hill","","{level}",false);LobbyStart();')
    _ready(h,level)
    def hill():
        return h.bridge.status()["match_score"].get("markers")
    h.bridge.wait(hill,20,what="authored hill")
    marker=hill()[0]
    assert marker[3] in ("Hill","Contested") and marker[5]==6.5 and math.dist(pos,marker[:3])<.1, (marker,pos)
    assert not script_errors(h),script_errors(h)
    return {"passed":True,"metrics":{"authored_radius":6.5}}
