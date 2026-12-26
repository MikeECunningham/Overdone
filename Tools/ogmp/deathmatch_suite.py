"""Exercise deathmatch attribution, respawns and the end-of-match sequence on two peers."""
import math

from .mode_settings_suite import ARENA_MAP, RENDER_KEYS, SANDBOX_MAP, _code, _probe
from .newcampaign_local_suite import _ready, _rows
from .scenarios import script_errors


def deathmatch(ctx):
    host = ctx.instance("dm_host", keys={**RENDER_KEYS, "mp_port": "28191"})
    guest = ctx.instance("dm_guest", keys={**RENDER_KEYS, "mp_port": "28192"})
    peers = (host, guest)

    def wait(predicate, what):
        return host.bridge.wait(predicate, 40, step=.12, what=what)

    def score(peer):
        return peer.bridge.status()["match_score"]

    def row(peer, seat):
        return next((r for r in score(peer).get("rows", []) if r[0] == seat), [seat, 0, 0, 0])

    assert _probe(host, 'ModSessionFeature("deathmatch")') == "true"
    _code(host, 'ProfileEdit("create","Captain","","");LobbyBeginHost();')
    guest.bridge.call("connect", ip="127.0.0.1:28191")
    wait(lambda: len(_rows(host)) == 2, "guest joins")
    leader = next(p for p in _rows(host) if p["host"])
    visitor = next(p for p in _rows(host) if not p["host"])
    assert leader["name"] == "Captain", leader

    for mode in ("deathmatch", "team_deathmatch"):
        level = ARENA_MAP if mode == "deathmatch" else SANDBOX_MAP
        _code(host, f'LobbySetSelection("deathmatch","","{level}",false);')
        if mode == "deathmatch":
            assert _probe(host, 'LobbyGetModeSetting("og-online-deathmatch.limit")') == "2"
        _code(host, f'LobbySetModeSetting("og-online-deathmatch.ffa",{int(mode == "deathmatch")});')
        if mode == "team_deathmatch":
            _code(host, 'LobbyAddLocalPlayer();LobbySetModeSetting("og-online-deathmatch.lives",0);')
            helper = next(p for p in _rows(host) if p["id"] not in (visitor["id"], leader["id"]))
        _code(host, 'LobbySetModeSetting("og-online-deathmatch.limit",0);')
        if mode == "deathmatch":
            _code(host, 'LobbySetModeSetting("og-online-deathmatch.lives",2);')
        _code(host, "LobbyStart();")
        for peer in peers:
            _ready(peer, level)
        attacker = next(p["avatar_id"] for p in _rows(guest) if p["host"])
        victim = next(p["avatar_id"] for p in _rows(guest) if p["id"] == visitor["id"])
        wait(lambda: _probe(guest, f'!this_mo.OnSameTeam(ReadCharacterID({attacker}))', victim) == "true",
             "teams separate opposing fighters")
        if mode == "team_deathmatch":
            def actual_teams(peer):
                chars = {p["id"]: p["teams"] for p in peer.bridge.state()}
                return [chars.get(next(p["avatar_id"] for p in _rows(peer) if p["id"] == seat["id"]))
                        for seat in (leader, visitor, helper)]
            for peer in peers:
                wait(lambda: actual_teams(peer) == ["lobby_team_1", "lobby_team_2", "lobby_team_1"],
                     f"automatic teams for {peer.name}, currently {actual_teams(peer)}")
        host.bridge.call("key", key="Tab", down=True)
        wait(lambda: any(w["name"] == "Scoreboard" for w in host.bridge.call("ui_state")["windows"]), "Tab scoreboard")
        ctx.shot(host, mode + "_scores")
        host.bridge.call("key", key="Tab", down=False)

        rounds = 2 if mode == "deathmatch" else 5
        for n in range(1, rounds + 1):
            wait(lambda: _probe(guest, "knocked_out", victim) == "0", "guest respawns")
            if mode == "deathmatch" and n == 1:
                # Heal the prior attack completely, then die to the environment.
                damage = (f'TakeBloodDamage(.2f,{attacker});RecoverHealth();'
                          f'TakeBloodDamage(.1f,{attacker});score_wounds[0].when=the_time-11;TakeBloodDamage(10);')
            else:
                damage = f'TakeBloodDamage(10,{attacker});'
            if mode == "team_deathmatch":
                support = next(p["avatar_id"] for p in _rows(guest) if p["id"] == helper["id"])
                # Oldest flesh injury is fully removed on the first defeat.
                # A later bone injury survives the same flesh-only healing.
                prefix = f"TakeBloodDamage(.1f,{support});blood_health=1;" if n == 1 else f"TakeDamage(.1f,{support});"
                damage = prefix + damage
            _code(guest, 'invincible=false;ko_shield=0;' + damage, victim)
            try:
                wait(lambda: all(row(p, visitor["id"])[2] == n for p in peers), "replicated defeat")
            except Exception as exc:
                raise AssertionError((mode, n, [score(p) for p in peers],
                                      [p.bridge.status()["online"]["lobby_waiting"] for p in peers])) from exc
            expected = n - (1 if mode == "deathmatch" else 0)
            assert all(row(p, leader["id"])[1] == expected for p in peers)
            scoring_side = leader["id"] if mode == "deathmatch" else 1
            assert all(dict(score(p)["teams"])[scoring_side] == expected for p in peers), [score(p) for p in peers]
            if mode == "deathmatch" and n == 1:
                assert all(row(p, leader["id"])[3] == 1 for p in peers)
                assert all("environment" in score(p)["feed"][-1][1] for p in peers)
            if mode == "team_deathmatch":
                assert all(row(p, helper["id"])[3] == n-1 for p in peers), (n, [score(p) for p in peers], [actual_teams(p) for p in peers])
        winner = "Captain" if mode == "deathmatch" else "Team 1"
        wait(lambda: all(score(p).get("winner") == winner for p in peers), "win announcement")
        wait(lambda: all(p.bridge.status()["open_menu_players"] for p in peers), "results lock inputs")
        wait(lambda: all(p.bridge.status()["online"]["lobby_waiting"] for p in peers), "both return to lobby")
    # Isolate patrol movement. PvP squad roles otherwise follow a human
    # teammate, and shared sightings deliberately override always_unaware.
    _code(host, f'LobbySetSelection("deathmatch","","{ARENA_MAP}",false);'
                'LobbySetModeSetting("og-online-deathmatch.ffa",1);'
                'LobbySetModeSetting("pvp.deathmatch.base.waypoint",2);LobbyAddBot();LobbyStart();')
    _ready(host, ARENA_MAP)
    def roaming_bot():
        return next((p["avatar_id"] for p in _rows(host) if p["bot"] and p["avatar_id"] >= 0), None)
    wait(roaming_bot, "bot assigned to an avatar")
    bot = roaming_bot()
    wait(lambda: _probe(host, "on_ground && knocked_out==_awake", bot)=="true", "bot deployed")
    _code(host, 'always_unaware=true;combat_allowed=false;SetGoal(_patrol);', bot)
    wait(lambda: _probe(host, "deathmatch_roamer && !lobby_escort_bot && has_roam_target", bot) == "true",
         "bot selects a reachable patrol destination")
    wait(lambda: _probe(host, "goal==_patrol && length(this_mo.velocity)>2.5f", bot) == "true",
         "bot runs while patrolling")
    # With Always waypoints, both split screens and the remote view should
    # have a figure for the bot, even when it wanders out of sight.
    bot_id = next(p["id"] for p in _rows(host) if p["bot"])
    def bot_pins(peer):
        return sorted((p["screen"], p["follow"]) for p in peer.bridge.status()["waypoints"] if p["icon"] == "bot")
    wait(lambda: bot_pins(host) == [(1, bot_id), (2, bot_id)] and bot_pins(guest) == [(1, bot_id)],
         "bot marker follows the same lobby slot on every view")
    for peer in peers:
        assert not script_errors(peer), script_errors(peer)
    return {"passed": True, "metrics": {"modes": 2, "peers": 2, "defeats": 7}}


def deathmatch_rounds(ctx):
    host = ctx.instance("dm_rounds_host", keys={**RENDER_KEYS, "mp_port": "28193"})
    _code(host, f'LobbyBeginHost();LobbyAddLocalPlayer();LobbySetSelection("deathmatch","","{SANDBOX_MAP}",false);'
                'LobbySetModeSetting("og-online-deathmatch.rounds",1);'
                'LobbySetModeSetting("og-online-deathmatch.lives",1);')
    assert _probe(host, 'LobbySetModeSetting("progression",1) && LobbySetModeSetting("progression_levels",1)') == "true"
    assert _probe(host, 'LobbySetModeSetting("progression_shop",1)') == "false"
    _code(host,'LobbyStart();')
    _ready(host, SANDBOX_MAP)
    seats = sorted(_rows(host), key=lambda p: not p["host"])
    assert len(seats) == 2

    def scores():
        return host.bridge.status()["match_score"]

    def wait(predicate, label):
        return host.bridge.wait(predicate, 45, step=.2, what=label)

    def positions():
        characters = {c["id"]: c for c in host.bridge.state()}
        return [characters[s["avatar_id"]]["pos"] for s in seats]

    # The losing team in the last round wins the match by total round wins.
    round_winners = (0, 0, 1)
    for round_number, winner_index in enumerate(round_winners, start=1):
        wait(lambda: scores().get("round") == round_number and scores().get("live"),
             f"round {round_number} deployed")
        attacker, victim = seats[winner_index]["avatar_id"], seats[1-winner_index]["avatar_id"]
        wait(lambda: all(_probe(host, "knocked_out", seat["avatar_id"]) == "0" for seat in seats),
             "both fighters revived for this round")
        a, b = positions()
        assert math.hypot(a[0] - b[0], a[2] - b[2]) > 7, ("hostile spawn radius", a, b)
        if round_number == 1:
            _code(host, f'ProgressionReportHit({victim},{attacker},15.f,false);', "level")
            def fighter(i):
                return host.bridge.call("progression", actor=seats[i]["id"])["view"]
            wait(lambda: fighter(0).get("reward_pending"), "combat awards an in-play level")
            assert fighter(0)["level"] > 1 and fighter(1)["level"] == 1
            assert not fighter(0)["shop_enabled"] and fighter(0)["held"] == 0
        _code(host, f'invincible=false;ko_shield=0;TakeBloodDamage(10,{attacker});', victim)
        wait(lambda: scores().get("winner") == "Team 1", "round or final winner declared")
        assert all(not fighter(i)["shop_open"] for i in (0,1)), "PvP rounds have no shop intermission"
        snapshot = scores()
        wins = dict(snapshot["wins"])
        assert wins.get(winner_index + 1) == round_winners[:round_number].count(winner_index), snapshot
        assert snapshot["final"] == (round_number == 3), snapshot
        kills = {r[0]: r[1] for r in snapshot["rows"]}
        assert kills[seats[winner_index]["id"]] == round_winners[:round_number].count(winner_index), snapshot
        if round_number == 1:
            assert _probe(host, "SessionSave(1)", "level") == "true"
            wait(lambda: _probe(host, "SessionSaveExists(1)", "level") == "true", "round recap saved")
            assert _probe(host, "SessionLoad(1)", "level") == "true"
            wait(lambda: host.bridge.status()["online"]["lobby_waiting"] and
                 _probe(host, "LobbyGetSaveSlot()") == "1", "saved round recap reopened in the lobby")
            assert _probe(host, "LobbyStart()") == "true"
            _ready(host, SANDBOX_MAP)
            wait(lambda: scores().get("winner") == "Team 1", "round recap restored with the winning score")
            seats = sorted(_rows(host), key=lambda p: not p["host"])
    wait(lambda: host.bridge.status()["online"]["lobby_waiting"], "final scoreboard returns to lobby")
    assert not script_errors(host), script_errors(host)
    return {"passed": True, "metrics": {"rounds": 3, "teams": 2}}


def pvp_markers(ctx):
    """Two opponents look at the same nearby bot. Only its teammate gets the proximity tag."""
    h = ctx.instance("pvp_markers", width=960, height=540, keys={**RENDER_KEYS, "mp_port": "28198"})
    _code(h, f'LobbyBeginHost();LobbyAddLocalPlayer();LobbyAddBot();'
             f'LobbySetSelection("deathmatch","","{SANDBOX_MAP}",false,2);LobbySetForceTeams(true);')
    for s in _rows(h):
        _code(h, f'LobbySetPlayerTeam({s["id"]},{1 if s["host"] or s["bot"] else 2});')
    # Guarantee a confirmed sighting without changing either default marker trait.
    _code(h, 'LobbySetModeSetting("pvp.deathmatch.base.see_all",1);'
             'LobbySetModeSetting("pvp.deathmatch.custom.markers",2);LobbyStart();')
    _ready(h, SANDBOX_MAP)
    rows = _rows(h)
    bot = next(s for s in rows if s["bot"])
    ally = next(s for s in rows if s["host"])
    rival = next(s for s in rows if not s["bot"] and not s["host"])
    actor = bot["avatar_id"]
    viewer = rival["avatar_id"]
    h.bridge.wait(lambda: _probe(h, "on_ground && knocked_out==_awake", actor) == "true",
                  25, what="bot deployed")
    _code(h, 'this_mo.static_char=true;this_mo.velocity=vec3(0);', actor)
    x, y, z = next(c["pos"] for c in h.bridge.state() if c["id"] == actor)
    h.bridge.call("view", pos=[x, y + 2, z + 4], target=[x, y + 1.3, z], gui=True, pause=False)

    def screens():
        return sorted(p["screen"] for p in h.bridge.status()["waypoints"]
                      if p["icon"] == "bot" and p["follow"] == bot["id"])

    h.bridge.wait(lambda: _probe(h, f"Online_HasSeen({viewer},{actor})", "level") == "true" and
                  screens() == [ally["screen"]], 15, what="only ally has proximity tag despite enemy sighting")
    ctx.shot(h, "friendly_only")
    _code(h, f'PvPPowerup({viewer},"custom");', "level")
    h.bridge.wait(lambda: screens() == [1, 2], 10, what="explicit Mark seen enemies opt-in")
    ctx.shot(h, "opt_in")
    assert not script_errors(h), script_errors(h)
    return {"passed": True, "metrics": {"views": 2}}


def squad_respawn(ctx):
    """A nearby opponent disables the whole squad slot until they move away."""
    h = ctx.instance("squad_respawn", keys={**RENDER_KEYS, "mp_port": "28197"})
    _code(h, f'LobbyBeginHost();LobbyAddLocalPlayer();LobbyAddLocalPlayer();'
             f'LobbySetSelection("deathmatch","","{SANDBOX_MAP}",false,2);LobbyStart();')
    _ready(h, SANDBOX_MAP)

    def wait(predicate, label):
        return h.bridge.wait(predicate, 30, step=.15, what=label)

    def score():
        return h.bridge.status()["match_score"]

    def standing(actor):
        return _probe(h, "on_ground && knocked_out==_awake", actor) == "true"

    def positions():
        return {c["id"]: c["pos"] for c in h.bridge.state()}

    def separation(a, b):
        return math.hypot(a[0]-b[0], a[2]-b[2])

    wait(lambda: score().get("live") and all(standing(p["avatar_id"]) for p in _rows(h)), "initial deployment")
    characters = {p["id"]: p["teams"] for p in h.bridge.state()}
    ids = [p["avatar_id"] for p in _rows(h)]
    ally, victim = [i for i in ids if characters[i] == "lobby_team_1"]
    enemy, = [i for i in ids if characters[i] == "lobby_team_2"]
    home = positions()[enemy]
    # Move the fighting pair onto an open section of Red Shards.
    for actor, x in ((ally, 32), (enemy, 37)):
        _code(h, f'Online_PlaceAvatar({actor},vec3({x},-16,18.5),vec3(0,0,1));', "level")
    wait(lambda: separation(positions()[ally], positions()[enemy]) < 7 and standing(enemy) and standing(ally),
         "teammate in enemy contact")

    def respawn(n):
        _code(h, f'invincible=false;ko_shield=0;TakeBloodDamage(10,{enemy});', victim)
        wait(lambda: dict(score()["teams"])[2] == n, "enemy scored")
        wait(lambda: standing(victim), "teammate respawned")
        return positions()

    hot = respawn(1)
    assert separation(hot[ally], hot[enemy]) < 14, hot
    assert min(separation(hot[victim], hot[p]) for p in (ally, enemy)) > 7, hot
    _code(h, f'Online_PlaceAvatar({enemy},vec3({home[0]},{home[1]},{home[2]}),vec3(0,0,1));', "level")
    wait(lambda: separation(positions()[ally], positions()[enemy]) > 14 and standing(enemy), "enemy withdrew")
    clear = respawn(2)
    assert separation(clear[victim], clear[ally]) < 7, clear
    assert not script_errors(h)
    return {"passed": True, "metrics": {"contested": separation(hot[victim],hot[ally]),
                                        "clear": separation(clear[victim],clear[ally])}}
