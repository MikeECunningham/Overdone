"""Competitive rules supersede legacy co-op shops and scaling on real avatars."""
import json
import math
from pathlib import Path

from .mode_settings_suite import ARENA_MAP, RENDER_KEYS, SANDBOX_MAP, _code, _probe
from .newcampaign_local_suite import _ready, _rows
from .scenarios import script_errors


def _assert_coop_disabled(peer):
    assert _probe(peer, "!ProgressionEnabled() && !ProgressionShopOpen() && Online_ChallengePressure()==0", "level") == "true"


def _reject_coop_settings(host):
    for key in ("progression", "progression_gain_damage", "progression_shop_death", "progression_shop_round",
                "og-online-scaling.competitive_death", "og-online-scaling.competitive_round", "challenge_round"):
        assert _probe(host, f'LobbySetModeSetting("{key}",1) || LobbyGetModeSetting("{key}") != 0') == "false", key


def competitive_progression(ctx):
    host = ctx.instance("competitive_progression", keys={**RENDER_KEYS, "mp_port": "29465"})
    _code(host, 'LobbyBeginHost(true);LobbyAddLocalPlayer();')
    ctf = f'LobbySetSelection("ctf","","{ARENA_MAP}",false)'
    assert _probe(host, ctf) == "true"
    assert _probe(host, 'LobbySetModeSetting("og-online-ctf.asymmetric",1)') == "true"
    role = '"og-online-ctf.role"'
    assert _probe(host, f'LobbyGetTeamSetting({role},1)==0 && LobbyGetTeamSetting({role},2)==1') == "true"
    assert _probe(host, f'LobbySetTeamSetting({role},2,2) && LobbyGetTeamSetting({role},2)==2') == "true"
    assert _probe(host, f'LobbySetTeamSetting({role},0,0) || LobbySetTeamSetting({role},1,3)') == "false"
    _code(host, f'LobbySetSelection("deathmatch","","{ARENA_MAP}",false);')
    _reject_coop_settings(host)
    assert _probe(host, "LobbyStart()") == "true"
    _ready(host, ARENA_MAP)

    def wait(check, label):
        return host.bridge.wait(check, 40, step=.12, what=label)

    wait(lambda: _probe(host, "CompetitiveRoundLive()", "level") == "true", "competitive fighters deployed")
    hero, target = sorted(_rows(host), key=lambda row: not row["host"])
    avatar, victim = hero["avatar_id"], target["avatar_id"]
    _assert_coop_disabled(host)
    _code(host, f'invincible=false;ko_shield=0;TakeBloodDamage(10,{avatar});', victim)
    wait(lambda: any(row[0] == target["id"] and row[2] == 1
                     for row in host.bridge.status()["match_score"]["rows"]), "defeat scored")
    _assert_coop_disabled(host)
    wait(lambda: _probe(host, f'CompetitiveSeatAlive({target["id"]})', "level") == "true",
         "defeated player respawns without a shop")
    _assert_coop_disabled(host)

    def horizontal_speed():
        _code(host, 'float travel_time;vec3 v=CalcLaunchVel(vec3(0),vec3(10,0,0),1,vec3(0),vec3(0),travel_time);'
                    'ReadObjectFromID(this_mo.GetID()).GetScriptParams().SetFloat("test_launch_speed",v.x-this_mo.velocity.x);', avatar)
        return float(_probe(host, 'ReadObjectFromID(this_mo.GetID()).GetScriptParams().GetFloat("test_launch_speed")', avatar))

    base = horizontal_speed()
    assert math.isclose(base, 20.0, abs_tol=1e-4)
    for actor in (avatar, victim):
        assert _probe(host, "progression_throw_distance==0 && progression_throw_speed==0", actor) == "true"
        assert _probe(host, "ThrowRangeFactor()==1 && ThrowLaunchFactor()==1", actor) == "true"
    # Existing loadout nibbles remain compatible. A director can buy just the
    # two throwing skills, and the cost and caps hold on saved wave loadouts.
    plan = int(_probe(host, "Online_BuyEnemyUpgrades(20, (1<<5)|(1<<6), 17)", "level"))
    assert plan == (6 << 20) + (6 << 24)
    assert _probe(host, f"Online_EnemyUpgradeCost({plan})", "level") == "12"
    assert not script_errors(host), script_errors(host)
    return {"passed": True, "metrics": {"throw_speed": base, "shops": 0}, "notes": []}


def competitive_scaling(ctx):
    host = ctx.instance("competitive_scaling", keys={**RENDER_KEYS, "mp_port": "29466",
        "difficulty_scaling": "true", "campaign_mp_scaling": "true", "campaign_ai_scaling": "false",
        "campaign_armor_scaling": "false", "campaign_weapon_scaling": "false"})
    _code(host, 'LobbyBeginHost(true);LobbyAddBot();LobbyAddBot();LobbySetAllowLatecomers(true);')

    def wait(check, label):
        return host.bridge.wait(check, 40, step=.15, what=label)

    def probe(expression, actor="level"):
        return _probe(host, expression, actor)

    def neutral(actor):
        assert probe('campaign_vitality_mult==1 && campaign_damage_mult==1 && '
                     'scaling_throw_distance==1 && scaling_throw_speed==1', actor) == "true"
        assert probe('ReadObjectFromID(this_mo.GetID()).GetScriptParams().HasParam("Competitive Spawn Pressure")',
                     actor) == "false"

    metrics = {}
    for mode in ("deathmatch", "ctf"):
        assert _probe(host, f'LobbySetSelection("{mode}","","{SANDBOX_MAP}",false)') == "true"
        _reject_coop_settings(host)
        if mode == "deathmatch":
            assert _probe(host, 'LobbyApplyVariant("Free for all") && PvPRule("teams")==1') == "true"
        assert _probe(host, f'LobbySetModeSetting("og-online-{mode}.rounds",1) && '
                      f'LobbySetModeSetting("og-online-{mode}.limit",0) && '
                      f'LobbySetModeSetting("pvp.{mode}.respawn",1)') == "true"
        assert _probe(host, "LobbyStart()") == "true"
        _ready(host, SANDBOX_MAP)
        wait(lambda: probe("CompetitiveRoundLive()") == "true", "round deployed")
        seats = _rows(host)
        attacker = next(s["avatar_id"] for s in seats if s["host"])
        target, other = [s for s in seats if s["bot"]]
        victim, witness = target["avatar_id"], other["avatar_id"]
        _code(host, 'for(int i=0;i<GetNumCharacters();++i){MovementObject@ c=ReadCharacter(i);'
                    'c.static_char=true;c.Execute("always_unaware=true;combat_allowed=false;");}', "level")
        neutral(victim)
        neutral(witness)
        assert probe("LobbyAddLocalPlayer()") == "true"
        wait(lambda: len(_rows(host)) == len(seats) + 1, "late local seat filled")
        _code(host, 'for(int i=0;i<5;++i)Online_ChallengeCompletion("scaling_fixture_"+i);', "level")
        _assert_coop_disabled(host)
        neutral(victim)
        neutral(witness)

        def defeat(number):
            _code(host, f'invincible=false;ko_shield=0;TakeBloodDamage(10,{attacker});', victim)
            wait(lambda: any(r[0] == target["id"] and r[2] == number
                             for r in host.bridge.status()["match_score"].get("rows", [])), "defeat recorded")

        defeat(1)
        wait(lambda: probe("knocked_out", victim) == "0", "victim respawns")
        _assert_coop_disabled(host)
        neutral(victim)
        neutral(witness)
        if mode == "deathmatch":
            assert probe("SessionSave(2)") == "true"
            card = Path(host.writedir, "Data/SessionSaves/slot2.json")
            wait(card.exists, "competitive save card")
            saved = json.loads(card.read_text())["world"]["actors"]
            for seat in (target, other):
                assert "spawn_scaling" not in saved[f'seat{seat["id"]}']
            for n in range(2, 6):
                defeat(n)
                if n < 5:
                    wait(lambda: probe("knocked_out", victim) == "0", "next life")
        else:
            _code(host, 'CreditCTFCapture(1,-1);', "level")
        wait(lambda: probe("CompetitiveRound()==2 && CompetitiveRoundLive()") == "true", "next round started")
        _assert_coop_disabled(host)
        neutral(victim)
        neutral(witness)
        metrics[mode] = {"rounds_started": 2, "pressure": float(probe("Online_ChallengePressure()"))}
        _code(host, 'LobbyEndGame();', "level")
        wait(lambda: host.bridge.status()["online"]["lobby_waiting"] and not host.bridge.status()["level_loaded"], "host back in lobby")
    assert not script_errors(host), script_errors(host)
    return {"passed": True, "metrics": metrics}


def competitive_throw_sync(ctx):
    host = ctx.instance("throw_sync_host", keys={**RENDER_KEYS, "mp_port": "29467", "difficulty_scaling": "true",
        "campaign_mp_scaling": "false", "campaign_ai_scaling": "false", "campaign_armor_scaling": "false",
        "campaign_weapon_scaling": "false"})
    guest = ctx.instance("throw_sync_guest", keys={**RENDER_KEYS, "mp_port": "29468"})
    _code(host, 'LobbyBeginHost();for(int i=0;i<4;++i)LobbyAddBot();LobbySetAllowLatecomers(true);')
    guest.bridge.call("connect", ip="127.0.0.1:29467")

    def wait(check, label):
        return host.bridge.wait(check, 45, step=.15, what=label)
    wait(lambda: len(_rows(host)) == 6, "guest joins four bots and host")
    _code(host, f'LobbySetSelection("deathmatch","","{SANDBOX_MAP}",false);')
    _reject_coop_settings(host)
    assert _probe(host, 'LobbyApplyVariant("Free for all") && PvPRule("teams")==1') == "true"
    # Range and launch velocity are independent PvP traits. Neither should
    # introduce co-op multipliers, even when a late client inherits them.
    _code(host, 'array<LobbyOption>@ opts=LobbyModOptions();for(uint i=0;i<opts.length();++i){'
                'string key=opts[i].key;'
                'if(key=="pvp.deathmatch.base.throw_speed") LobbySetModeSetting(key,opts[i].Choices().find("125%"));'
                'if(key=="pvp.deathmatch.base.throw_distance") LobbySetModeSetting(key,opts[i].Choices().find("150%"));}')
    assert _probe(host, "LobbyStart()") == "true"
    for peer in (host, guest):
        _ready(peer, SANDBOX_MAP)
    wait(lambda: _probe(host, "CompetitiveRoundLive()", "level") == "true", "bots deployed")
    seats = _rows(host)
    attacker = next(s["avatar_id"] for s in seats if s["host"])
    targets = sorted((s for s in seats if s["bot"]), key=lambda s: s["id"])[-2:]
    _code(host, 'for(int i=0;i<GetNumCharacters();++i){MovementObject@ c=ReadCharacter(i);'
                'c.static_char=true;c.Execute("always_unaware=true;combat_allowed=false;");}', "level")

    def factors(peer, seat_id):
        actor = next((s["avatar_id"] for s in _rows(peer) if s["id"] == seat_id), -1)
        if actor < 0:
            return ()
        result = _probe(peer, '""+scaling_throw_distance+"|"+scaling_throw_speed+"|"+'
                        'campaign_vitality_mult+"|"+campaign_damage_mult+"|"+ThrowRangeFactor()+"|"+ThrowLaunchFactor()', actor)
        return tuple(map(float, result.split("|")))

    def synced(peer):
        expected = (1., 1., 1., 1., 1.5, 1.25)
        return all(factors(peer, s["id"]) == expected for s in targets)

    for peer in (host, guest):
        wait(lambda: synced(peer), f"PvP throw traits on {peer.name}")
    _code(host, 'Online_ChallengeCompletion("competitive_throw_sync");', "level")
    for s in targets:
        _code(host, f'invincible=false;ko_shield=0;TakeBloodDamage(10,{attacker});', s["avatar_id"])
    ids = {s["id"] for s in targets}
    wait(lambda: {row[0] for row in host.bridge.status()["match_score"]["rows"] if row[2] == 1} >= ids,
         "both defeats registered")
    wait(lambda: all(_probe(host, f"CompetitiveSeatAlive({seat})", "level") == "true" for seat in ids),
         "both bots respawn")
    late = ctx.instance("throw_sync_late", keys={**RENDER_KEYS, "mp_port": "29469"})
    late.bridge.call("connect", ip="127.0.0.1:29467")
    _ready(late, SANDBOX_MAP)
    for peer in (host, guest, late):
        wait(lambda: synced(peer), f"PvP throw traits after respawn and late join on {peer.name}")
        _assert_coop_disabled(peer)
        assert not script_errors(peer), script_errors(peer)
    return {"passed": True, "metrics": {"peers": 3, "throw_distance": 1.5, "throw_speed": 1.25}}
