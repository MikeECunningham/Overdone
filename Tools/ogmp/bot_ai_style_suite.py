"""Lobby AI inheritance, firsthand team sightings and floor scavenging on a real Survival host."""
import json
import math
from pathlib import Path

from .mode_settings_suite import CAMPAIGN, CAMPAIGN_LEVEL, RENDER_KEYS, SANDBOX_MAP, _code, _probe
from .newcampaign_local_suite import _ready, _rows
from .scenarios import script_errors


def player_sight(ctx):
    """Host and client agree on who has seen a particular attacker."""
    host = ctx.instance("sight_host", keys={**RENDER_KEYS, "mp_port": "31240"})
    guest = ctx.instance("sight_guest", keys={**RENDER_KEYS, "mp_port": "31241"})

    def wait(check, what):
        host.bridge.wait(check, 25, step=.08, what=what)

    def test(peer, expression):
        return _probe(peer, expression, "level") == "true"

    _code(host, 'LobbyBeginHost();LobbyAddBot();')
    guest.bridge.call("connect", ip="127.0.0.1:31240")
    wait(lambda: len(_rows(host)) == len(_rows(guest)) == 3, "two humans and a scout")
    visitor = next(p["id"] for p in _rows(host) if not p["bot"] and not p["host"])
    _code(host, f'LobbySetSelection("survival","","{SANDBOX_MAP}",false);'
                f'LobbySetPlayerTeam({visitor},2);LobbySetModeSetting("progression",0);')
    assert _probe(host, 'LobbyGetModeSetting("shared_vision")') == "1"
    assert _probe(host, 'LobbyGetModeSetting("unseen_chokeholds")') == "0"
    assert _probe(guest, 'LobbySetModeSetting("unseen_chokeholds",1)') == "false"
    _code(host, 'LobbySetModeSetting("unseen_chokeholds",1);LobbyStart();')
    for peer in (host, guest):
        _ready(peer, SANDBOX_MAP)
        assert test(peer, 'LobbyGetModeSetting("unseen_chokeholds")==1')
    wait(lambda: _probe(host, "host_ready", "level", "level_specific") == "true", "survival ready")
    _code(host, "due=the_time+240;", "level", "level_specific")
    rows = _rows(host)
    defender = next(p["avatar_id"] for p in rows if p["host"])
    scout = next(p["avatar_id"] for p in rows if p["bot"])
    enemy = next(p["avatar_id"] for p in rows if p["id"] == visitor)
    remote_defender = next(p["avatar_id"] for p in _rows(guest) if p["host"])
    attacker = guest.bridge.me()["id"]
    _code(host, 'next_vision_check_time=time+240;combat_allowed=false;ResetPvPSight();', scout)
    wait(lambda: _probe(host, "on_ground", defender) == "true", "defender standing")
    assert not test(host, f'Online_UnawareOf({defender},{scout})')
    facing = _probe(host, "this_mo.GetViewFacing()", defender)
    x, _, z = map(float, facing.strip("vec3() ").replace(",", " ").split())
    forward = f'normalize(vec3({x},0,{z}))'
    _code(host, f'this_mo.SetRotationFromFacing({forward});', defender)

    def place(offset):
        _code(guest, f'this_mo.position=ReadCharacterID({remote_defender}).position+{forward}*{offset};'
                     f'this_mo.velocity=vec3(0);this_mo.SetRotationFromFacing({forward});FixDiscontinuity();', attacker)

    seen = f"Online_HasSeen({defender},{enemy})"
    shared = f"Online_HasSeen({scout},{enemy})"
    direct = f"Online_DirectSight({defender},{enemy})"
    eligible = f"Online_UnawareOf({defender},{enemy})"
    predicted = f"Online_UnawareOf({remote_defender},{attacker})"
    place(3.0)
    wait(lambda: test(host, f'{direct} && {seen} && {shared} && !{eligible}') and
         test(guest, f'!{predicted}'), "player reports to scout and remote grab is blocked")
    place(-1.2)
    wait(lambda: test(host, f'!{direct} && {seen} && !{eligible}'), "brief turn retains awareness")
    wait(lambda: test(host, f'!{seen} && !{shared} && {eligible}') and
         test(guest, predicted), "both peers forget an unseen attacker")
    _code(host, f'array<int> sight={{{enemy}}};SelectPvPFocus(sight);', scout)
    wait(lambda: test(host, f'!{direct} && {seen} && !{eligible}') and
         test(guest, f'!{predicted}'), "bot report protects the player")
    wait(lambda: test(host, eligible) and test(guest, predicted), "relayed sightings expire")
    _code(host, f'this_mo.SetRotationFromFacing({forward});', defender)
    guest.bridge.hold(grab=1.0)
    wait(lambda: _probe(guest, f'tethered==_TETHERED_REARCHOKE && tether_id=={remote_defender}', attacker) == "true"
         and host.bridge.status()["online"]["overrides"] > 0, "host admits a remote rear choke on an unaware player")
    guest.bridge.release_all()
    for peer in (host, guest):
        assert not script_errors(peer), script_errors(peer)
    return {"passed": True, "metrics": {"shared": True, "expires": True, "remote_grab": True}}


def private_player_sight(ctx):
    """A friendly scout cannot protect the player with vision sharing disabled."""
    host = ctx.instance("private_sight_host", width=640, height=360, keys={**RENDER_KEYS, "mp_port": "31242"})
    _code(host, 'LobbyBeginHost();LobbyAddBot();LobbyAddBot();')
    rival = [p["id"] for p in _rows(host) if p["bot"]][-1]
    _code(host, f'LobbySetSelection("survival","","{SANDBOX_MAP}",false);LobbySetPlayerTeam({rival},2);'
                'LobbySetModeSetting("progression",0);LobbySetModeSetting("shared_vision",0);'
                'LobbySetModeSetting("unseen_chokeholds",1);LobbyStart();')
    _ready(host, SANDBOX_MAP)
    host.bridge.wait(lambda: _probe(host, "host_ready", "level", "level_specific") == "true", 20)
    _code(host, "due=the_time+240;", "level", "level_specific")
    scout, attacker = [p["avatar_id"] for p in _rows(host) if p["bot"]]
    player = host.bridge.me()["id"]
    for bot in (scout, attacker):
        _code(host, "combat_allowed=false;next_vision_check_time=time+240;ResetPvPSight();", bot)
    assert _probe(host, "SessionSave(2)", "level") == "true"
    card = Path(host.writedir, "Data/SessionSaves/slot2.json")
    host.bridge.wait(card.exists, 10, what="saved vision rules")
    saved = json.loads(card.read_text())["rules"]["mode_settings"]["survival"]
    assert saved["shared_vision"] == 0 and saved["unseen_chokeholds"] == 1

    def place(offset):
        _code(host, f'MovementObject@ victim=ReadCharacterID({player});vec3 dir=victim.GetViewFacing();'
                    'dir.y=0;dir=normalize(dir);victim.SetRotationFromFacing(dir);'
                    f'this_mo.position=victim.position+dir*{offset};this_mo.velocity=vec3(0);'
                    'this_mo.SetRotationFromFacing(dir);FixDiscontinuity();', attacker)

    def wait(expression):
        host.bridge.wait(lambda: _probe(host, expression, "level") == "true", 10, step=.06, what=expression)

    def elapsed(seconds):
        end = host.bridge.status()["game_time"] + seconds
        host.bridge.wait(lambda: host.bridge.status()["game_time"] >= end, 10, step=.01, what="sight timer")

    seen = f"Online_HasSeen({player},{attacker})"
    report = f"Online_HasSeen({scout},{attacker})"
    eligible = f"Online_UnawareOf({player},{attacker})"
    direct = f"Online_DirectSight({player},{attacker})"
    place(-2.4)
    elapsed(.25)  # Clear any pending camera samples from the initial spawn.
    wait(f"!{direct} && !{seen} && {eligible}")
    # A one-second glimpse cannot block a grab, even after the recognition
    # delay has elapsed out of view.
    place(2.2)
    elapsed(1.0)
    assert _probe(host, f"{direct} && !{seen} && {eligible}", "level") == "true"
    place(-2.4)
    elapsed(.7)
    assert _probe(host, f"!{direct} && !{seen} && {eligible}", "level") == "true"
    place(2.2)
    elapsed(1.8)
    assert _probe(host, f"{seen} && !{report} && !{eligible}", "level") == "true"
    place(-2.4)
    elapsed(2.6)
    assert _probe(host, f"!{direct} && {seen} && !{eligible}", "level") == "true"
    wait(eligible)
    _code(host, f'array<int> sight={{{attacker}}};SelectPvPFocus(sight);', scout)
    wait(f"!{seen} && {report} && {eligible}")
    _code(host, f'combat_allowed=true;array<int> sight={{{player}}};SelectPvPFocus(sight);next_vision_check_time=0;', attacker)
    host.bridge.wait(lambda: _probe(host, f'tethered==_TETHERED_REARCHOKE && tether_id=={player}', attacker) == "true",
                     8, step=.05, what="unseen PvP bot grabs the player")
    assert not script_errors(host), script_errors(host)
    return {"passed": True, "metrics": {"private": True, "rules_saved": True, "bot_grab": True}}


def pvp_bot_ledges(ctx):
    """A sprint toward the Scrubby Hills void must stop, a proven jump must launch."""
    host = ctx.instance("pvp_bot_ledges", keys={**RENDER_KEYS, "mp_port": "36738"})
    level = "Data/Levels/starters/scrubby_hills.xml"
    _code(host, f'LobbyBeginHost();LobbyAddBot();LobbySetSelection("ctf","","{level}",false);LobbyStart();')
    _ready(host, level)
    host.bridge.wait(lambda: host.bridge.status()["match_score"].get("live"), 30, what="CTF live")
    bot = next(p["avatar_id"] for p in _rows(host) if p["bot"])

    def wait(expr, label):
        host.bridge.wait(lambda: _probe(host, expr, bot) == "true", 10, step=.05, what=label)

    wait("lobby_pvp_ai && on_ground", "bot deployed")
    # Start a sprint on the west side of the tallest block. Force a lingering
    # drop order as if the target went over the edge after a path was chosen.
    order = ('ctf_has_goal=true;path_find_type=_pft_drop;path_find_give_up_time=3;'
             'path_find_point=vec3(-197,193.756,-158);')
    _code(host, 'always_unaware=true;combat_allowed=false;'
                'this_mo.position=vec3(-184,193.756,-158);this_mo.velocity=vec3(-8,0,0);'
                'SetOnGround(true);' + order, bot)
    wait("this_mo.position.x < -187 && this_mo.velocity.x < -1", "bot pursues toward the lip")
    wait("this_mo.velocity.x >= -.5f && on_ground && this_mo.position.y > 193 && this_mo.position.x > -188.6f",
         "bot brakes on the roof")

    # Add a second roof just across a four-metre gap. Use the same trajectory
    # test that authorizes jumps at off-mesh links, then observe a real landing.
    _code(host, 'int id=CreateObject("Data/Objects/Crete/CreteBlockStandard.xml",true);'
                'ReadObjectFromID(id).SetScale(vec3(4.06684));'
                'ReadObjectFromID(id).SetTranslation(vec3(-201,181.105,-157.749));', "level", "level_specific")
    wait("col.GetRayCollision(vec3(-197,210,-158),vec3(-197,130,-158)).y > 193 && "
         "col.GetRayCollision(vec3(-190,210,-158),vec3(-190,130,-158)).y == 130", "landing beyond the gap")
    _code(host, 'this_mo.position=vec3(-187.98,193.756,-158);this_mo.velocity=vec3(0);' + order +
                'has_jump_target=JumpToTarget(path_find_point,jump_target_vel,.5f);'
                'level.SendMessage("ledge_arc "+(has_jump_target && GetTargetVelocity().x < -.9f));', bot)
    assert host.bridge.call("level_messages", prefix="ledge_arc ")["messages"] == ["ledge_arc true"]
    wait("!on_ground && this_mo.position.x < -189", "bot crosses the gap")
    wait("on_ground && this_mo.position.y > 193 && this_mo.position.x < -193", "bot lands on second roof")
    assert not script_errors(host), script_errors(host)
    return {"passed": True, "metrics": {"approach_mps": 8, "gap_crossed": True}}


def pvp_team_sight(ctx):
    """A PvP teammate watching a remote attacker protects a defender facing away."""
    host, guest = [
        ctx.instance("team_sight_" + name, width=640, height=360,
                     keys={**RENDER_KEYS, "mp_port": str(31243 + i)})
        for i, name in enumerate(("host", "guest"))
    ]

    def wait(check, label):
        host.bridge.wait(check, 20, step=.08, what=label)

    def test(peer, expression):
        return _probe(peer, expression, "level") == "true"

    _code(host, "LobbyBeginHost();LobbyAddBot();")
    guest.bridge.call("connect", ip="127.0.0.1:31243")
    wait(lambda: len(_rows(host)) == len(_rows(guest)) == 3, "two humans and a scout")
    visitor = next(p["id"] for p in _rows(host) if not p["bot"] and not p["host"])
    _code(host, f'LobbySetSelection("territories","","{SANDBOX_MAP}",false);LobbySetForceTeams(true);'
                f'LobbySetPlayerTeam({visitor},2);LobbySetModeSetting("pvp.territories.respawn",10);LobbyStart();')
    for peer in (host, guest):
        _ready(peer, SANDBOX_MAP)
    wait(lambda: host.bridge.status()["match_score"].get("live"), "deployment")
    rows = _rows(host)
    defender = next(p["avatar_id"] for p in rows if p["host"])
    scout = next(p["avatar_id"] for p in rows if p["bot"])
    enemy = next(p["avatar_id"] for p in rows if p["id"] == visitor)
    remote_defender = next(p["avatar_id"] for p in _rows(guest) if p["host"])
    attacker = guest.bridge.me()["id"]
    wait(lambda: _probe(host, "on_ground", defender) == _probe(guest, "on_ground", attacker) == "true",
         "both fighters standing")
    assert test(host, f'PvPTrait({scout},"share")==1 && PvPTrait({defender},"chokeable")==1')
    facing = _probe(host, "this_mo.GetViewFacing()", defender)
    x, _, z = map(float, facing.strip("vec3() ").replace(",", " ").split())
    forward = f'normalize(vec3({x},0,{z}))'
    _code(host, f'this_mo.SetRotationFromFacing({forward});', defender)
    # Suppress scripted AI scans and focus changes. A bot holding its post
    # must still report an opponent in clear view of its own facing.
    _code(host, 'combat_allowed=false;next_vision_check_time=time+240;ResetPvPSight();'
                f'this_mo.position=ReadCharacterID({defender}).position-{forward}*5;'
                f'this_mo.SetRotationFromFacing({forward});this_mo.velocity=vec3(0);'
                f'dialogue_rotation={math.degrees(math.atan2(-z, x))};dialogue_control=true;'
                'dialogue_position=this_mo.position;FixDiscontinuity();', scout)
    _code(guest, f'this_mo.position=ReadCharacterID({remote_defender}).position-{forward}*1.2;'
                 f'this_mo.velocity=vec3(0);this_mo.SetRotationFromFacing({forward});FixDiscontinuity();', attacker)
    unseen = f'!Online_DirectSight({defender},{enemy})'
    protected = f'Online_HasSeen({defender},{enemy}) && !Online_UnawareOf({defender},{enemy})'
    predicted = f'Online_UnawareOf({remote_defender},{attacker})'
    wait(lambda: test(host, f'{unseen} && Online_DirectSight({scout},{enemy})'), "only the scout has a sightline")
    wait(lambda: test(host, f'{unseen} && {protected}') and test(guest, f'!{predicted}'),
         "host and remote player both refuse a grab on a warned teammate")
    guest.bridge.hold(grab=1.0)
    start = host.bridge.status()["game_time"]
    wait(lambda: host.bridge.status()["game_time"] > start + .35, "grab input processed")
    guest.bridge.release_all()
    assert _probe(guest, 'tethered==_TETHERED_FREE', attacker) == "true"
    assert host.bridge.status()["online"]["overrides"] == 0
    _code(host, 'dialogue_control=false;invincible=false;ko_shield=0;TakeBloodDamage(10);', scout)
    wait(lambda: _probe(host, 'knocked_out!=_awake', scout) == "true", "scout down")
    start = host.bridge.status()["game_time"]
    wait(lambda: host.bridge.status()["game_time"] > start + 1, "teammate memory")
    assert test(host, f'{unseen} && {protected}') and test(guest, f'!{predicted}')
    wait(lambda: test(host, f'Online_UnawareOf({defender},{enemy})') and test(guest, predicted),
         "no relaying or permanent protection after the scout falls")
    for peer in (host, guest):
        assert not script_errors(peer), script_errors(peer)
    return {"passed": True, "metrics": {"team_sight": True, "rear_grab_blocked": True, "shared_memory": True}}


def pvp_bot_choke(ctx):
    """A lobby bot can initiate and finish a rear grab without a preceding counter."""
    host = ctx.instance("pvp_choke_host", width=640, height=360, keys={**RENDER_KEYS, "mp_port": "31239"})
    _code(host, 'LobbyBeginHost();LobbyAddBot();'
          f'LobbySetSelection("survival","","{SANDBOX_MAP}",false);LobbySetModeSetting("progression",0);LobbyStart();')
    _ready(host, SANDBOX_MAP)
    host.bridge.wait(lambda: _probe(host, "host_ready", "level", "level_specific") == "true", 20)
    _code(host, "due=the_time+120;", "level", "level_specific")
    bot = next(p["avatar_id"] for p in _rows(host) if p["bot"])
    _code(host, 'combat_allowed=false;this_mo.SetRotationFromFacing(vec3(1,0,0));', bot)

    def check(expression):
        return _probe(host, expression, bot) == "true"

    host.bridge.wait(lambda: check("lobby_pvp_ai && on_ground"), 10, what="PvP bot on the ground")
    x, y, z = next(row["pos"] for row in host.bridge.state() if row["id"] == bot)
    guard = host.bridge.call("spawn", path="Data/Objects/IGF_Characters/IGF_GuardActor.xml",
                             pos=[x+3, y+.1, z], teams="guard")["object_id"]
    target = f"ReadCharacterID({guard})"
    _code(host, "hostile=false;listening=false;this_mo.SetRotationFromFacing(vec3(1,0,0));", guard)
    host.bridge.wait(lambda: check(f'{target}.GetBoolVar("on_ground")'), 10, what="guard on the ground")
    # Check eligibility in the same tick, before either actor can turn or move.
    _code(host, f'MovementObject@ victim={target};combat_allowed=true;'
          'victim.SetRotationFromFacing(vec3(-1,0,0));bool front=PvPChokeOpportunity(victim);'
          'victim.SetRotationFromFacing(vec3(1,0,0));victim.Execute("SetGoal(_attack);");'
          'bool alert=PvPChokeOpportunity(victim);victim.Execute("SetGoal(_patrol);");'
          'level.SendMessage("grab_checks "+front+" "+alert+" "+PvPChokeOpportunity(victim));'
          'next_vision_check_time=0;this_mo.SetRotationFromFacing(vec3(1,0,0));', bot)
    checks = host.bridge.call("level_messages", prefix="grab_checks ")["messages"]
    assert checks == ["grab_checks false false true"], checks
    host.bridge.wait(lambda: check(f"pvp_choke_target=={guard} && WantsToCrouch()"), 8, step=.03,
                     what="bot sneaks toward the guard")
    host.bridge.wait(lambda: check(f'tethered==_TETHERED_REARCHOKE && tether_id=={guard} && '
                                   f'{target}.GetIntVar("tethered")==_TETHERED_REARCHOKED'), 8,
                     what="bot grabs the guard")
    host.bridge.wait(lambda: check(f'tethered==_TETHERED_FREE && {target}.GetIntVar("knocked_out")!=_awake'),
                     12, what="bot holds through knockout and releases")
    assert not script_errors(host), script_errors(host)
    return {"passed": True, "metrics": {"rear_grab": True, "front_refused": True, "alert_refused": True}}


def lobby_bot_ai_styles(ctx):
    host = ctx.instance("ai_style_host", keys={**RENDER_KEYS, "mp_port": "31237"})
    guest = ctx.instance("ai_style_guest", keys={**RENDER_KEYS, "mp_port": "31238"})

    def wait(check, what, timeout=35):
        return host.bridge.wait(check, timeout, step=.15, what=what)

    _code(host, "LobbyBeginHost();LobbyAddBot();LobbyAddBot();LobbyAddBot();")
    guest.bridge.call("connect", ip="127.0.0.1:31237")
    wait(lambda: len(_rows(host)) == len(_rows(guest)) == 5, "guest receives bot seats")
    bots = [p["id"] for p in _rows(host) if p["bot"]]
    observer, receiver, guard = bots
    assert _probe(host, "LobbyGetAIStyle()") == "1"
    for mode, campaign, level, competitive in (("sandbox", "", SANDBOX_MAP, False),
            (CAMPAIGN, CAMPAIGN, CAMPAIGN_LEVEL, True), ("deathmatch", "", SANDBOX_MAP, True),
            ("ctf", "", SANDBOX_MAP, True), ("survival", "", SANDBOX_MAP, True)):
        _code(host, f'LobbySetSelection("{mode}","{campaign}","{level}",false);')
        assert _probe(host, f"LobbyBotUsesPvP({observer})") == str(competitive).lower(), mode
    _code(host, f"LobbySetAIStyle(2);LobbySetBotAIStyle({observer},1);LobbySetBotAIStyle({receiver},3);")
    assert _probe(guest, f"LobbySetBotAIStyle({guard},3)") == "false"
    def styles(peer, target="menu"):
        return _probe(peer, f'""+LobbyGetAIStyle()+"|"+LobbyBotUsesPvP({observer})+"|"+'
                            f'LobbyBotUsesPvP({receiver})+"|"+LobbyBotUsesPvP({guard})', target)
    wait(lambda: styles(guest) == "2|true|true|false", "host override and individual exceptions on guest")
    _code(host, 'LobbySetModeSetting("progression",0);LobbyStart();')
    for peer in (host, guest):
        _ready(peer, SANDBOX_MAP)
    avatars = {s["id"]:s["avatar_id"] for s in _rows(host)}
    scout, wing, guard_actor = (avatars[x] for x in bots)
    wait(lambda: _probe(host, "lobby_pvp_ai", scout) == "true", "mode-inheriting scout deployed")
    assert _probe(host, "lobby_pvp_ai", wing) == "true"
    assert _probe(host, "lobby_pvp_ai", guard_actor) == "false"
    # This is the gap after wave one within a two-wave battery, before wave two.
    _code(host, "phase=fighting;launched=1;wave_count=2;due=the_time+240;", "level", "level_specific")
    wait(lambda: _probe(host, "survival_intermission", scout) == "true", "active battery allows idle pickup")
    for other in (wing, guard_actor):
        _code(host, "this_mo.static_char=true;", other)
    for c in host.bridge.state():
        if c["id"] not in avatars.values() and c.get("enabled"):
            _code(host, f'ReadObjectFromID({c["id"]}).SetEnabled(false);',"level")
    pos = next(c["pos"] for c in host.bridge.state() if c["id"] == scout)
    point = None
    for i in range(12):
        offset = 2 * math.pi * i / 12
        raw = _probe(host, f'""+GetNavPoint(this_mo.position+vec3({12.5*math.cos(offset)},0,{12.5*math.sin(offset)})).GetPoint()', scout)
        values = raw.strip("vec3() ").replace(","," ").split()
        at = [float(v) for v in values]
        if math.dist(at,pos)>10 and math.dist(at,pos)<16 and _probe(host,
                f"ReachableFloorWeapon(vec3({at[0]},{at[1]},{at[2]}),true)",scout) == "true":
            point = at
            break
    assert point, ("available walkable floor", pos)
    item = host.bridge.call("spawn", path="Data/Items/flint_knife.xml",
                            pos=[point[0],point[1]+.12,point[2]])["object_id"]
    wait(lambda: _probe(host, f"weapon_slots[primary_weapon_slot]=={item}", scout) == "true",
         "bot independently equips the floor weapon from beyond the old 10 m search", 32)
    assert _probe(host,"phase==fighting && launched==1","level","level_specific") == "true"
    # The next fixture separates a received observation from the wing's own vision.
    for other in (scout,wing):
        _code(host, "this_mo.static_char=false;invincible=true;next_vision_check_time=time+120;"
                    "pvp_assignment=12;", other)
    pos = next(c["pos"] for c in host.bridge.state() if c["id"] == scout)
    hidden = host.bridge.call("spawn", path="Data/Objects/IGF_Characters/IGF_GuardActor.xml",
                              pos=[pos[0],pos[1]-6,pos[2]], teams="buried_guard_fixture")["object_id"]
    # Exercise the actual message used by authored make_all_aware. The floor
    # hides a living guard comfortably inside the normal engagement radius.
    _code(host, "ResetPvPSight();next_vision_check_time=0;this_mo.ReceiveScriptMessage(\"set_omniscient true\");", scout)
    _code(host, 'this_mo.ReceiveScriptMessage("set_omniscient true");', guard_actor)
    wait(lambda: _probe(host,"pvp_sight_time > 0",scout) == "true", "scout performs normal vision scan")
    assert _probe(host, f'distance(this_mo.position,ReadCharacterID({hidden}).position) < 28 && '
                        f'!situation.KnowsAbout({hidden}) && pvp_seen_ids.find({hidden})<0 && pvp_focus!={hidden}', scout) == "true"
    assert _probe(host, f'omniscient && situation.KnowsAbout({hidden})', guard_actor) == "true"
    _code(host, 'array<int> empty;SelectPvPFocus(empty);',wing)
    assert _probe(host,f'pvp_focus!={hidden}',wing) == "true"
    _code(host, f'ReadObjectFromID({hidden}).SetEnabled(false);', "level")
    _code(host,"next_vision_check_time=time+120;",scout)
    enemy = host.bridge.call("spawn", path="Data/Objects/IGF_Characters/IGF_GuardActor.xml",
                             pos=[pos[0]+3,pos[1],pos[2]], teams="unaffiliated_regression_enemy")["object_id"]
    _code(host,"always_unaware=true;listening=false;combat_allowed=false;invincible=true;",enemy)
    assert _probe(host, "lobby_pvp_ai", enemy) == "false"
    def seen(who, ids):
        _code(host, 'array<int> visible={'+','.join(str(x) for x in ids)+'}; SelectPvPFocus(visible);', who)
    # The wing has no firsthand sight or bot report. A silent human looking
    # down an open sightline should be enough to give the wing a target.
    humans = [row["avatar_id"] for row in _rows(host) if not row["bot"]]
    for human in humans:
        other = next(body for body in humans if body != human)
        _code(host, f'MovementObject@ player=ReadCharacterID({human});'
                    f'MovementObject@ other=ReadCharacterID({other});'
                    f'MovementObject@ target=ReadCharacterID({enemy});'
                    'vec3 old_player=player.position, old_other=other.position, old_target=target.position;'
                    'other.position.y-=100;player.position=this_mo.position+vec3(0,2,0);'
                    'target.position=player.position+player.GetViewFacing()*6;'
                    'pvp_focus=-1;array<int> empty;SelectPvPFocus(empty);'
                    'player.position=old_player;other.position=old_other;target.position=old_target;', wing)
        assert _probe(host,"pvp_focus",wing) == str(enemy), human
        assert _probe(host,"pvp_seen_count",wing) == "0"
    seen(scout,[enemy])
    seen(wing,[])
    assert _probe(host, "pvp_seen_count",wing) == "0"
    assert _probe(host, "chase_target_id",wing) == str(enemy)
    # A nearby enemy can pull a bot off a distant unrelated fight, but the
    # same two enemies are ranked differently when the ally is in its squad.
    alt = host.bridge.call("spawn", path="Data/Objects/IGF_Characters/IGF_GuardActor.xml",
                           pos=pos, teams="unaffiliated_regression_enemy")["object_id"]
    _code(host,"always_unaware=true;listening=false;combat_allowed=false;invincible=true;",alt)
    for order, expected in ((12,enemy),(99,alt)):
        _code(host, f'ReadCharacterID({scout}).SetIntVar("pvp_assignment",{order});'
              f'ReadCharacterID({enemy}).position=this_mo.position+vec3(8,0,0);'
              f'ReadCharacterID({alt}).position=this_mo.position+vec3(2,0,0);'
              f'ReadCharacterID({scout}).Execute("array<int> seen={{{enemy}}};SelectPvPFocus(seen);");'
              f'pvp_focus=-1;array<int> visible={{{alt}}};SelectPvPFocus(visible);', wing)
        assert _probe(host,"pvp_focus",wing) == str(expected), (order, expected)
    seen(scout,[])
    _code(host,"pvp_focus_time=time-4;",wing)
    # Remove independent human observations for this expiry check.
    _code(host, "".join(f'vec3 pos{i}=ReadCharacterID({body}).position;'
                        f'ReadCharacterID({body}).position.y-=100;' for i,body in enumerate(humans))
          + 'array<int> empty;SelectPvPFocus(empty);'
          + "".join(f'ReadCharacterID({body}).position=pos{i};' for i,body in enumerate(humans)), wing)
    assert _probe(host,"pvp_focus",wing) == "-1", "relayed reports cannot keep themselves alive"
    _code(host,"pvp_leash_radius=2;pvp_leash_x=this_mo.position.x+60;",wing)
    seen(wing,[enemy])
    assert _probe(host,"pvp_focus",wing) == "-1"
    _code(host,"pvp_leash_radius=0;pvp_engage_radius=2;",wing)
    seen(wing,[enemy])
    assert _probe(host, f'pvp_focus!={enemy} && (pvp_focus<0 || PvPEnemy(pvp_focus))',wing) == "true"
    assert _probe(host,"LobbyAddBot()","level") == "true"
    newcomer = wait(lambda: next((s for s in _rows(host) if s["bot"] and s["id"] not in bots and
                                  s["avatar_id"] >= 0), None), "midgame bot assigned")
    assert _probe(host,"lobby_pvp_ai",newcomer["avatar_id"]) == "false"
    assert _probe(host,"SessionSave(2)","level") == "true"
    card = Path(host.writedir,"Data/SessionSaves/slot2.json")
    wait(card.exists,"saved AI choices")
    slots = json.loads(card.read_text())["slots"]
    assert slots["ai_style"] == 2
    assert {r["id"]: r.get("bot_ai",0) for r in slots["slots"] if r["kind"]=="bot"} == {observer:1, receiver:3, guard:0, newcomer["id"]:0}
    assert _probe(host,"SessionLoad(2)","level") == "true"
    wait(lambda: all(p.bridge.status()["online"]["lobby_waiting"] and not p.bridge.status()["level_loaded"]
                     for p in (host,guest)), "reopen saved lobby")
    wait(lambda: all(styles(p)=="2|true|true|false" for p in (host,guest)), "restore independent AI choices")
    for peer in (host,guest):
        assert not script_errors(peer), script_errors(peer)
    return {"passed":True, "metrics":{"peers":2,"styles_saved":3,"floor_weapon":item}}
