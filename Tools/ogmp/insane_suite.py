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


def _archetypes(ctx, preset, dynamic, remote=False, resume=False):
    """Exercise the planner, a deployed enemy, manual refits and the speed boundary."""
    keys = {**RENDER_KEYS, "mp_port": "28964", "difficulty_scaling": "true", "player_invincible": "true"}
    host = ctx.instance("host_archetype", width=848, height=477, keys=keys)
    guest = ctx.instance("visit_archetype", width=720, height=405, keys={
        **RENDER_KEYS, "mp_port": "28965", "insane_ai": "false"}) if remote else None
    _code(host, f'LobbyBeginHost();LobbySetSelection("survival","","{SANDBOX_MAP}",false);'
                f'SetConfigValueString("difficulty_preset","{preset}");SetConfigValueBool("difficulty_scaling",true);'
                'LobbySetModeSetting("progression",0);LobbySetModeSetting("survival_seed",6102);')
    assert _probe(host, 'LobbyGetModeSetting("challenge_dynamic_archetype")') == '0'
    assert _probe(host, 'LobbyGetModeSetting("challenge_archetype")') == '2'
    for key, rate in dict(dynamic_archetype=int(dynamic), party=0, time=0, count=0, species=0,
                          armor=0, weapons=0, stats=0, ai=4).items():
        assert _probe(host, f'LobbySetModeSetting("challenge_{key}",{rate})') == 'true', key
    assert _probe(host, 'LobbySaveVariant("Archetype test")') == 'true'
    _code(host, f'LobbySetModeSetting("challenge_dynamic_archetype",{int(not dynamic)});'
                'LobbySetModeSetting("challenge_archetype",1);')
    assert _probe(host, 'LobbyApplyVariant("Archetype test")') == 'true'
    assert _probe(host, 'LobbyGetModeSetting("challenge_dynamic_archetype")') == str(int(dynamic))
    assert _probe(host, 'LobbyGetModeSetting("challenge_archetype")') == '2'
    if guest:
        guest.bridge.call("connect", ip="127.0.0.1:28964")
        host.bridge.wait(lambda: len(_rows(host)) == len(_rows(guest)) == 2, 30, what="promotion peers")
    _code(host, "LobbyStart();")
    for peer in [host, guest] if guest else [host]:
        _ready(peer, SANDBOX_MAP)
        assert _probe(peer, 'LobbyGetModeSetting("challenge_dynamic_archetype")', "level") == str(int(dynamic))

    def survival(expr):
        return _probe(host, expr, "level", "level_specific")

    def script(text):
        _code(host, text, "level", "level_specific")

    host.bridge.wait(lambda: survival('host_ready && phase==fighting && waves.length()>0 && '
                                    'waves[0].remaining.length()>0 && waves[0].remaining[0].id>=0') == 'true',
                     60, what="opening fighter")
    foe = int(survival("waves[0].remaining[0].id"))
    hero = next(p["avatar_id"] for p in _rows(host) if p["host"])
    script(f'due=the_time+3600;ReadCharacterID({foe}).ReceiveScriptMessage("set_combat_allowed false");')
    assert _probe(host, "campaign_archetype==-1 && campaign_base_difficulty<0.f", hero) == "true"
    host.bridge.wait(lambda: host.bridge.status()["time_scale"] > .99, 5, what="full-speed world")
    ceiling = ["Casual", "Hardcore", "Expert", "Insane"].index(preset)
    allowed = (4095 if ceiling==3 else 127) | (4096 if dynamic and ceiling else 0)
    assert int(survival('DirectorAllowedOptions()')) == allowed
    mask = int(survival('DirectorWaveQuote(mod_id,100,20,3,5,1,1)["options"].asInt()'))
    assert mask == allowed & (3968 | 4 | 4096), (mask, allowed)
    assert survival("Online_BuyEnemyUpgrades(60,3968,13)") == "0"
    assert survival("DirectorRank(Online_BuyEnemyUpgrades(60,4,13),2)") == "6"
    if dynamic:
        assert int(survival("DirectorRank(Online_BuyEnemyUpgrades(60,4096,13),12)")) == ceiling
        # Remove all other alternatives. A higher price curve has to matter
        # to the actual stock optimizer as well as the one-off native call.
        for rate, highest in [(0,0), (1,1), (2,2), (4,3)]:
            assert survival(f'LobbySetModeSetting("challenge_archetype",{rate})') == 'true'
            q = 'DirectorWaveQuote(mod_id,100,6,1,1,1,1)'
            plan = f'DirectorStock(78,6,1,6,4096,DirectorPrices({q}))[0]["upgrades"].asInt64()'
            rank = int(survival(f'DirectorRank({plan},12)'))
            assert rank == min(highest, ceiling), (rate, rank, ceiling)
        assert survival('LobbySetModeSetting("challenge_archetype",2)') == 'true'

    def expect(rank, training=False, drills=False):
        flags = f'campaign_archetype=={rank} && aio_on=={str(rank==3).lower()} && (aio_drills>0)=={str(drills).lower()}'
        base = min(1, (rank if rank>=0 else ceiling)*.5)
        pace = .8 if rank==0 else 1
        factors = (f'abs(game_difficulty-{base:.1f}f)<.001f && '
                   f'abs(run_speed/_base_run_speed/p_speed_mult/(1.f+3.f*campaign_ai_bonus)-{pace:.1f}f)<.001f && '
                   f'abs(p_attack_speed_mult/campaign_authored_attack_speed-{pace:.1f}f)<.001f && '
                   f'(campaign_ai_bonus>0)=={str(training).lower()}')
        def applied(peer, actor):
            return _probe(peer, flags+' && '+factors, actor) == 'true'
        host.bridge.wait(lambda: applied(host,foe), 10, what=flags+' && '+factors)
        # The optional Overhaul adapter must respect the same ceiling before
        # modifying the authored jump, aerial, feint or throw preferences.
        permit = _probe(host, f"CanTrainOverhaul(ReadCharacterID({foe}))",
                        "level", "Data/Scripts/scaling_ai_adapters.as")
        assert permit == str(ceiling == 3 and (not dynamic or rank == 3)).lower()
        if guest:
            def received():
                target = next((r["id"] for r in guest.bridge.state() if r["common_id"]==foe), None)
                return target is not None and applied(guest,target)
            guest.bridge.wait(received, 20, what="client "+flags)

    def refit(points, options):
        script(f'array<int> ids={{{foe}}};bool ok=DirectorRefit("training",ids,{points},{options},131);'
               'level.GetScriptParams().SetInt("refit ok",ok?1:0);')
        assert survival('level.GetScriptParams().GetInt("refit ok")') == "1"

    expect(0 if dynamic else -1)
    if dynamic:
        for points, rank in [(2,1),(5,2),(9,3)]:
            refit(points,4096)
            expect(min(ceiling,rank))
        if ceiling == 3:
            refit(15,4096|3968)
            expect(3,drills=True)
        if resume:
            import json
            from pathlib import Path
            from .mode_settings_suite import _resume

            script("SessionSave(3);")
            card = Path(host.writedir, "Data/SessionSaves/slot3.json")
            host.bridge.wait(card.is_file, 10, what="save the promoted enemy")
            data = json.loads(card.read_text())["session_mods"]["og-online-survival"]["data"]
            order = data["waves"][0]["remaining"][0]
            assert order[4] >> 28 == ceiling and order[6] > 0, order
            refit(0,0)
            expect(0)
            _resume(host,3)
            _ready(host,SANDBOX_MAP)
            host.bridge.wait(lambda: survival('host_ready && waves.length()>0 && waves[0].remaining.length()>0'
                                               ' && waves[0].remaining[0].id>=0')=='true', 40, what="saved fighter")
            foe = int(survival("waves[0].remaining[0].id"))
            expect(ceiling,drills=True)
        refit(0,0)
        expect(0)
    else:
        refit(60,3968|4)
        expect(-1,training=True)
        script(f'ReadObjectFromID({foe}).GetScriptParams().SetInt("Director Drills",23405);')
        _code(host, 'aio_drills=23405;AIORefreshSettings();level.SendMessage("guard_check "+(!aio_on));', foe)
        assert host.bridge.call("level_messages", prefix="guard_check ")["messages"][-1] == "guard_check true"
        expect(-1,training=True)
    if not (remote or resume):
        # The bundled fighter exposes the same authored sliders. Exercise
        # the optional adapter without installing or copying another mod.
        adapter = "Data/Scripts/scaling_ai_adapters.as"
        _code(host, "overhaul=true;", "level", adapter)
        for options in [4096 | 4, 4]:
            refit(60, options)
            rank = (ceiling if options & 4096 else 0) if dynamic else -1
            expect(rank, training=True)
            _code(host, "ScanFighters();", "level", adapter)
            boost = float(_probe(host, f"Online_EnemyTacticsBoost({foe})", "level", adapter))
            assert boost > 0
            base = float(survival(f'ReadObjectFromID({foe}).GetScriptParams().GetFloat("AI - Air Combat")'))
            expected = min(1, base * (1 + boost)) if rank == 3 else base
            actual = float(_probe(host, "p_aio_air_combat", foe))
            assert 0 < base < 1 and abs(expected - actual) < .0002, (rank, boost, base, expected, actual)
        _code(host, "overhaul=false;", "level", adapter)
    for peer in [host, guest] if guest else [host]:
        assert not script_errors(peer), script_errors(peer)
    return {"passed": True, "metrics": {"preset":preset, "dynamic":dynamic, "client":remote}, "notes":[]}


def expert_director(ctx):
    return _archetypes(ctx, "Expert", False)


def dynamic_expert(ctx):
    return _archetypes(ctx, "Expert", True)


def dynamic_insane(ctx):
    return _archetypes(ctx, "Insane", True)


def dynamic_casual(ctx):
    return _archetypes(ctx, "Casual", True)


def dynamic_save(ctx):
    return _archetypes(ctx, "Insane", True, resume=True)


def dynamic_network(ctx):
    return _archetypes(ctx, "Insane", True, remote=True)


def insane_network(ctx):
    host = ctx.instance("drill_host", width=800, height=450,
                        keys={**RENDER_KEYS, "mp_port": "28962", "difficulty_scaling": "true",
                              "campaign_ai_scaling": "true", "campaign_ai_scaling_rate": "2"})
    guest = ctx.instance("drill_guest", width=704, height=396, keys={**RENDER_KEYS, "mp_port": "28963"})
    _code(host, 'LobbyBeginHost();'
          f'LobbySetSelection("survival","","{SANDBOX_MAP}",false);'
          'SetConfigValueString("difficulty_preset","Insane");'
          'SetConfigValueFloat("aio_feints",1.25f);SetConfigValueFloat("aio_throwing",0.0f);'
          'SetConfigValueBool("aio_personality",false);')
    guest.bridge.call("connect", ip="127.0.0.1:28962")
    host.bridge.wait(lambda: len(_rows(host)) == len(_rows(guest)) == 2, 35, what="Insane test peers")
    _code(host, "LobbyStart();")
    for peer in [host, guest]:
        _ready(peer, SANDBOX_MAP)
        assert _probe(peer, 'GetConfigValueBool("insane_ai") && !GetConfigValueBool("aio_personality")'
                      ' && GetConfigValueFloat("aio_feints") == 1.25f && GetConfigValueFloat("aio_throwing") == 0.0f', 'level') == 'true'
    _code(host, 'due=the_time+3600;', 'level', 'level_specific')
    _code(host, 'int i=CreateObject("Data/Objects/characters/rabbits/male_rabbit_1_actor.xml",true);'
          'Object@ o=ReadObjectFromID(i); o.SetPlayer(false);'
          'o.SetTranslation(ReadCharacter(0).position+vec3(0,1,3));'
          'ScriptParams@ p=o.GetScriptParams();p.SetString("Teams","drill_enemy");'
          'p.SetInt("Survival Battery",1);p.SetInt("Survival Team",1);'
          'int64 plan=Online_BuyEnemyUpgrades(32,3968,99);p.SetInt("Director Loadout",int(plan));p.SetInt("Director Drills",int(plan >> 32));'
          'Online_FreezeSurvivalEnemy(i,false);ReadCharacterID(i).static_char=true;'
          'level.SendMessage("drill_fixture "+i);', 'level')
    target = int(host.bridge.call("level_messages", prefix="drill_fixture")["messages"][-1].split()[-1])
    def trained(peer):
        actor = next((a for a in peer.bridge.state() if a["common_id"] == target), None)
        return actor and _probe(peer, "aio_drills == 23405", actor["id"]) == "true"
    host.bridge.wait(lambda: trained(host) and trained(guest), 35, what="all five training ranks replicate")
    # Confirm that the first fighter receives actual changes on Insane, the
    # off slider is respected and subsequent refreshes don't multiply again.
    _code(host, "AIORefreshSettings();float f=aio_feint;AIORefreshSettings();"
          'level.SendMessage("drill_repeat "+(aio_on && aio_skill >= 0.5f && aio_throw == 0.0f'
          ' && f == aio_feint && abs(aio_feint - p_aio_feints*1.25f*1.5f) < 0.0001f));', target)
    assert host.bridge.call("level_messages", prefix="drill_repeat")["messages"][-1] == "drill_repeat true"
    for peer in [host, guest]:
        assert not script_errors(peer), script_errors(peer)
