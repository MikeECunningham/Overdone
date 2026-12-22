"""Preset, per-seat overrides and paid Insane drills in real game scripts."""

from .campaign_scaling_suite import RENDER_KEYS
from .mode_settings_suite import SANDBOX_MAP, _code, _main_play, _probe
from .newcampaign_local_suite import _ready, _rows
from .scenarios import script_errors


def insane_ai(ctx):
    host = ctx.instance("mixed_brains", width=896, height=504,
                        keys={**RENDER_KEYS, "mp_port": "28961", "player_invincible": "true",
                              "difficulty_preset_value": "3", "insane_ai": "false"})
    _main_play(host)
    _code(host, f'LobbySetSelection("survival","","{SANDBOX_MAP}",false);'
          'SetConfigValueString("difficulty_preset","Insane");'
          'SetConfigValueFloat("aio_skill_spread",0.0f);'
          'SetConfigValueFloat("aio_throwing",0.0f);'
          'SetConfigValueBool("aio_team_roles",false);'
          'SetConfigValueBool("difficulty_scaling",false);'
          'LobbySetModeSetting("progression",0);'
          'LobbyAddBot();LobbyAddBot();LobbyAddBot();LobbyAddBot();')
    assert _probe(host, 'GetConfigValueString("difficulty_preset")') == 'Insane'
    assert _probe(host, 'GetConfigValueBool("insane_ai")') == 'true'
    assert _probe(host, 'GetConfigValueFloat("game_difficulty") == 1.0f') == 'true'
    bots = [row["id"] for row in _rows(host) if row["bot"]]
    assert len(bots) == 4, bots
    for seat, level in zip(bots, [0, 1, 4, 5]):
        assert _probe(host, f"LobbySetBotDifficulty({seat},{level})") == "true"
    assert _probe(host, f"LobbySetBotDifficulty({bots[-1]},6)") == "false"
    _code(host, 'StartSelectedLobbyMap();')
    _ready(host, SANDBOX_MAP)
    avatars = {p["id"]: p["avatar_id"] for p in _rows(host)}
    for slot, rank in zip(bots, [3, 0, 2, 3]):
        target = avatars[slot]
        flag = "true" if rank == 3 else "false"
        expected = f"aio_bot_rank == {rank} && aio_on == {flag} && game_difficulty <= 1.0f"
        host.bridge.wait(lambda: _probe(host, expected, target) == "true", 25, what=expected)
        if rank == 3:
            assert _probe(host, 'aio_throw == 0.0f && !aio_roles && aio_skill == 1.0f', target) == 'true'
        else:
            assert _probe(host, 'aio_skill_roll < 0.0f', target) == 'true'
    for option in range(7,12):
        bit = 1 << option
        for price in [1, 3, 8]:
            bought = f'Online_BuyEnemyUpgrades({price},{bit},99)'
            rank = min(price, 5)
            assert int(_probe(host, bought, "level")) == rank << (32 + 3 * (option - 7))
            assert int(_probe(host, f'Online_EnemyUpgradeCost({bought})', "level")) == rank
    assert not script_errors(host), script_errors(host)


def insane_network(ctx):
    host = ctx.instance("drill_host", width=800, height=450,
                        keys={**RENDER_KEYS, "mp_port": "28962", "difficulty_scaling": "true",
                              "campaign_ai_scaling": "true", "campaign_ai_scaling_rate": "2"})
    guest = ctx.instance("drill_guest", width=704, height=396, keys={**RENDER_KEYS, "mp_port": "28963"})
    _code(host, 'LobbyBeginHost();'
          f'LobbySetSelection("survival","","{SANDBOX_MAP}",false);'
          'SetConfigValueString("difficulty_preset","Expert");'
          'SetConfigValueFloat("aio_feints",1.25f);SetConfigValueFloat("aio_throwing",0.0f);'
          'SetConfigValueBool("aio_personality",false);')
    guest.bridge.call("connect", ip="127.0.0.1:28962")
    host.bridge.wait(lambda: len(_rows(host)) == len(_rows(guest)) == 2, 35, what="Insane test peers")
    _code(host, "LobbyStart();")
    for peer in [host, guest]:
        _ready(peer, SANDBOX_MAP)
        assert _probe(peer, '!GetConfigValueBool("insane_ai") && !GetConfigValueBool("aio_personality")'
                      ' && GetConfigValueFloat("aio_feints") == 1.25f && GetConfigValueFloat("aio_throwing") == 0.0f', 'level') == 'true'
    _code(host, 'due=the_time+3600;', 'level', 'level_specific')
    _code(host, 'int i=CreateObject("Data/Objects/characters/rabbits/male_rabbit_1_actor.xml",true);'
          'Object@ o=ReadObjectFromID(i); o.SetPlayer(false);'
          'o.SetTranslation(ReadCharacter(0).position+vec3(0,1,3));'
          'ScriptParams@ p=o.GetScriptParams();p.SetString("Teams","drill_enemy");'
          'p.SetInt("Survival Battery",1);p.SetInt("Survival Team",1);'
          'int64 plan=Online_BuyEnemyUpgrades(32,3968,99);p.SetInt("Survival Loadout",int(plan));p.SetInt("Survival Drills",int(plan >> 32));'
          'Online_FreezeSurvivalEnemy(i,false);ReadCharacterID(i).static_char=true;'
          'level.SendMessage("drill_fixture "+i);', 'level')
    target = int(host.bridge.call("level_messages", prefix="drill_fixture")["messages"][-1].split()[-1])
    def trained(peer):
        actor = next((a for a in peer.bridge.state() if a["common_id"] == target), None)
        return actor and _probe(peer, "aio_drills == 23405", actor["id"]) == "true"
    host.bridge.wait(lambda: trained(host) and trained(guest), 35, what="all five training ranks replicate")
    # Confirm that the first fighter receives actual changes on Expert, the
    # off slider is respected and subsequent refreshes don't multiply again.
    _code(host, "AIORefreshSettings();float f=aio_feint;AIORefreshSettings();"
          'level.SendMessage("drill_repeat "+(aio_on && aio_skill >= 0.5f && aio_throw == 0.0f'
          ' && f == aio_feint && abs(aio_feint - p_aio_feints*1.25f*1.5f) < 0.0001f));', target)
    assert host.bridge.call("level_messages", prefix="drill_repeat")["messages"][-1] == "drill_repeat true"
    for peer in [host, guest]:
        assert not script_errors(peer), script_errors(peer)
