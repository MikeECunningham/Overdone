"""Exercise per-connection votes, watches, live admission and rematches."""

import json
from pathlib import Path
import tempfile

from .campaign_scaling_suite import RENDER_KEYS
from .mode_settings_suite import SANDBOX_MAP, _code, _main_play, _probe
from .newcampaign_local_suite import _ready, _rows
from .scenarios import script_errors


def _machine(ctx, name, port):
    return ctx.instance(name, width=784, height=441,
                        keys={**RENDER_KEYS, "mp_port": str(port)})


def _join(guest, port):
    _code(guest, 'imGUI.receiveMessage(IMMessage("Join"));')
    guest.bridge.call("menu", script="multiplayer_connect.as")
    _code(guest, f'address="127.0.0.1:{port}";Connect(false);')


def _action(game, op, value, seat=0, target="menu"):
    expr = f'LobbyPartyAction("{op}",{seat},{value})'
    assert _probe(game, expr, target) == "true", expr


def _view(game, target="menu"):
    return json.loads(_probe(game, "LobbyPartyView()", target))


def _wait(game, until, label, target="menu"):
    game.bridge.wait(lambda: until(_view(game, target)), 30, what=label)


def _active(game, count):
    game.bridge.wait(lambda: sum(p["avatar_id"] >= 0 for p in _rows(game)) == count,
                     35, what=f"{count} participants in the world")


def _returned(game):
    def waiting():
        status = game.bridge.status()
        return not status["level_loaded"] and status["online"]["lobby_waiting"]
    game.bridge.wait(waiting, 45, what="back in the lobby")
    game.bridge.wait(lambda: _probe(game, "have_last_match") == "true",
                     15, what="last match card")


def _deployed(game):
    _ready(game, SANDBOX_MAP)
    game.bridge.wait(lambda: _probe(game, "host_ready && teams.length()>0",
                                    "level", "level_specific") == "true",
                     30, what="director deployed the roster")


def party_launcher(ctx):
    """Use an offline campaign menu, a second local player, a bot and a peer."""
    with tempfile.TemporaryDirectory() as root:
        bundle = Path(root, "party-launch")
        bundle.mkdir()
        (bundle / "mod.xml").write_text("""<Mod>
          <Id>party-launch</Id><Name>Party launch test</Name><Author>Test</Author>
          <Category>Test</Category><Description>Choose a map on Start.</Description>
          <Version>0.1.0</Version><SupportedVersion>*</SupportedVersion>
          <SupportsOnline>false</SupportsOnline>
          <MenuItem title="Party play item" category="play">main_menu_profiles.as</MenuItem>
          <Campaign title="Party test" menu_script="main_menu_profiles.as"
                    main_script="linear_campaign.as" supports_online="false">
            <Level id="hills" title="Red Hills">Project60/4_red_hills.xml</Level>
          </Campaign>
        </Mod>""")
        def machine(name, port):
            return ctx.instance(name, width=900, height=520, mods=[str(bundle)],
                                keys={**RENDER_KEYS, "mp_port": str(port)})

        host = machine("launch_host", 28742)
        _main_play(host)
        assert _probe(host, "lobby_unconfirmed_mods") == "true"
        _code(host, 'for(uint i=0;i<lobby_launchers.length();++i)'
              'if(lobby_launchers[i].campaign_id=="party-launch") LobbyQueueMod(lobby_launchers[i]);')
        assert _probe(host, 'selected_launcher !is null && LobbyCanLaunchMod()') == 'true'
        # Adding seats must keep the queued mod, including after reopening the lobby.
        for join in ("LobbyAddBot", "LobbyAddLocalPlayer"):
            assert _probe(host, f"{join}()") == "true"
            _code(host, "LobbyReadModes();")
            assert _probe(host, 'selected_launcher !is null && selected_launcher.campaign_id=="party-launch"'
                          ' && LobbyCanLaunchMod()') == 'true'
        assert _probe(host, 'LobbyOpenToNetwork()') == 'true'
        guest = machine("launch_guest", 28743)
        _join(guest, 28742)
        guest.bridge.wait(lambda: len(_rows(guest)) == 4, 30, what="party including local player and bot")
        assert _probe(guest, 'selected_launcher !is null && !LobbyCanLaunchMod()') == 'true'
        # Both entries use the same menu file. Selecting a play item with
        # the party already connected must also update the campaign identity.
        for title in ("Party play item", "Party test"):
            _code(host, 'for(uint i=0;i<lobby_launchers.length();++i)'
                  f'if(lobby_launchers[i].name=="{title}") LobbyQueueMod(lobby_launchers[i]);')
            selected = f'selected_launcher !is null && selected_launcher.name=="{title}"'
            guest.bridge.wait(lambda expr=selected: _probe(guest, expr) == 'true',
                              15, what=f"guest can see queued {title}")
            assert len(_rows(host)) == len(_rows(guest)) == 4
        for peer in (host, guest):
            assert _probe(peer, "LobbyHasRules() && LobbyHasProgression()") == "true"
            for page in ("lp_options", "lp_difficulty", "lp_host"):
                _code(peer, f"LobbyOpen({page});")
                peer.bridge.wait(lambda peer=peer, page=page: _probe(peer, f"lobby_page == {page}") == "true",
                                 10, what=f"custom campaign opens {page}")
            _code(peer, "LobbyRoot(0);")
        _code(host, "StartSelectedLobbyMap();")
        host.bridge.call("menu", script="main_menu_profiles.as")
        assert _probe(guest, 'LobbyGetCampaign()=="party-launch" && selected_launcher !is null') == 'true'
        assert host.bridge.status()['online']['lobby_waiting']
        _code(host, 'this_ui.SendCallback("Project60/4_red_hills.xml");')
        for game in (host, guest):
            _ready(game, SANDBOX_MAP)
            _active(game, 4)
            assert _probe(game, 'LobbyGetMap()', "level") == SANDBOX_MAP
            assert len({row["avatar_id"] for row in _rows(game)}) == 4
            assert not script_errors(game), script_errors(game)
    return {"passed": True, "metrics": {"seats": 4}}


def party_ready(ctx):
    host = _machine(ctx, "ready_host", 28725)
    _main_play(host)
    assert _probe(host, "LobbyOpenToNetwork()") == "true"
    _code(host, f'LobbySetSelection("survival","","{SANDBOX_MAP}",false);')
    _action(host, "check", 1)
    assert not _view(host)["voting"]
    guest = _machine(ctx, "ready_guest", 28726)
    _join(guest, 28725)
    _wait(guest, lambda v: v["voting"], "need one vote per device")
    _action(host, "ready", 1)
    _action(guest, "ready", 1)
    _wait(host, lambda v: v["remaining"] >= 0, "countdown")
    _action(guest, "ready", 0)
    _wait(host, lambda v: v["remaining"] == -1 and v["mine"], "guest withdrawal")

    assert _probe(guest, "LobbyAddLocalPlayer()") == "true"
    host.bridge.wait(lambda: len(_rows(host)) == len(_rows(guest)) == 3, 20,
                     what="one more seat on guest machine")
    _wait(host, lambda v: len(v["parties"]) == 2 and not v["ready"], "invalidate votes")
    _action(guest, "ready", 1)
    _wait(host, lambda v: len(v["ready_players"]) == 2, "one vote readies two players")
    couch = next(p["id"] for p in _rows(guest) if p["local_index"] == 1)
    _action(host, "admit", 2, couch)
    _wait(guest, lambda v: v["watching"] == [couch] and not v["mine"], "watch from second screen")
    _action(guest, "ready", 1)
    _wait(host, lambda v: len(v["ready_players"]) == 1, "spectator excluded")
    _action(host, "ready", 1)
    host.bridge.wait(lambda: not host.bridge.status()["online"]["lobby_waiting"],
                     12, what="start after countdown")
    _deployed(host)
    _ready(guest, SANDBOX_MAP)
    _code(host, "due=the_time+3600;", "level", "level_specific")
    assert _probe(host, "GetPlayerStates().length()", "level") == "2"
    guest.bridge.wait(lambda: _probe(guest, "watch_views.length()>1 && watch_views[1].target>=0",
                                    "level") == "true", 20, what="second camera follows participant")
    _action(host, "admit", 1, couch, "level")
    _wait(guest, lambda v: v["next"] == [couch], "wait for round", "level")
    assert _probe(host, "GetPlayerStates().length()", "level") == "2"
    _code(host, "LobbyNextRound();", "level")
    _wait(guest, lambda v: not v["watching"], "admitted", "level")
    for game in (guest, host):
        _active(game, 3)
        assert not script_errors(game), script_errors(game)


def party_late(ctx):
    host = _machine(ctx, "captain", 28885)
    _main_play(host)
    assert _probe(host, "LobbyOpenToNetwork()") == "true"
    _code(host, f'LobbySetSelection("survival","","{SANDBOX_MAP}",false);'
          'LobbySetModeSetting("progression",1);LobbySetModeSetting("progression_levels",1);'
          'LobbySetModeSetting("progression_shared_xp",1);LobbySetModeSetting("progression_shared_choices",0);'
          'LobbyPartyAction("arrivals",0,2);LobbyAddBot();StartSelectedLobbyMap();')
    _deployed(host)
    owner = next(p["id"] for p in _rows(host) if p["host"])

    def target():
        return host.bridge.call("progression", actor=owner)["view"]["level_target"]

    assert target() == 150, "the host and bot share one bar with two choices"
    _code(host, "due=the_time+3600;Publish();", "level", "level_specific")
    assert _probe(host, "!LobbyIsLocalOnly() || LobbyOpenToNetwork()", "level") == "true"
    guest = _machine(ctx, "viewer", 28886)
    _join(guest, 28885)
    _wait(host, lambda v: v["watching"], "late spectator", "level")
    _ready(guest, SANDBOX_MAP)
    seat, = _view(host, "level")["watching"]
    assert target() == 150, "spectating must not increase the shared level cost"
    for game in (guest, host):
        assert _probe(game, "GetPlayerStates().length()", "level") == "2"
    guest.bridge.wait(lambda: _probe(guest, "watch_views.length()>0 && watch_views[0].target>=0",
                                    "level") == "true", 25, what="full screen spectator camera")
    _action(host, "admit", 0, seat, "level")
    for game in (host, guest):
        _active(game, 3)
    assert target() == 225, "the new fighter now receives a level choice"
    _code(host, "LobbyEndGame();", "level")
    for game in (host, guest):
        _returned(game)
        assert _probe(game, 'last_match["players"].asInt()') == "3"
        assert not script_errors(game), script_errors(game)


def party_rematch(ctx):
    game = _machine(ctx, "recap", 28672)
    _main_play(game)
    assert _probe(game, "!have_last_match") == "true"
    _code(game, f'LobbySetSelection("survival","","{SANDBOX_MAP}",false);LobbyAddBot();'
          'LobbySetModeSetting("teammate_revival",2);StartSelectedLobbyMap();')
    _deployed(game)
    _code(game, "battery=3;due=the_time+600;Publish();", "level", "level_specific")
    _code(game, "LobbyEndGame();", "level")
    _returned(game)
    assert _probe(game, 'last_result.findFirst("Battery 3")==0') == "true"
    _code(game, f'LobbyOpen(lp_last_match);LobbySetSelection("freeplay","","{SANDBOX_MAP}",false);'
          'QueueLastMatch();')
    assert _probe(game, 'LobbyGetMode()=="survival" && LobbyGetModeSetting("teammate_revival")==2'
                  ' && lobby_page==lp_root') == "true"
    assert not script_errors(game), script_errors(game)


def weapon_floor(ctx):
    """Exercise three trajectories against the actual triangle mesh."""
    host = _machine(ctx, "weapon_floor", 28921)
    _main_play(host)
    _code(host, f'LobbySetSelection("survival","","{SANDBOX_MAP}",false);StartSelectedLobbyMap();')
    _deployed(host)
    _code(host, "due=the_time+3600;", "level", "level_specific")
    actor = next(p["avatar_id"] for p in _rows(host) if not p["bot"])
    x, y, z = next(row["pos"] for row in host.bridge.state() if row["id"] == actor)
    for dz, depth, velocity in [(2, -.075, 0), (-2, 1.15, -80), (3, .8, 2)]:
        item = host.bridge.call("spawn", path="Data/Items/rabbit_weapons/rabbit_knife.xml",
                                pos=[x, y + 20, z])["object_id"]
        # Use the centre, not the grip, to set the penetration depth.
        _code(host, f'ItemObject@ blade=ReadItemID({item});vec3 p=this_mo.position+vec3(0,0,{dz});'
              'vec3 at=col.GetRayCollision(p+vec3(0,1,0),p-vec3(0,6,0));mat4 t=Mat4FromQuaternion(quaternion());'
              't.SetTranslationPart(at);blade.SetPhysicsTransform(t);'
              f't.SetTranslationPart(at+vec3(0,{depth},0)-(blade.GetPhysicsPosition()-at));blade.SetPhysicsTransform(t);'
              f'blade.ActivatePhysics();blade.SetLinearVelocity(vec3(0,{velocity},0));blade.SetAngularVelocity(vec3(0));'
              'level.SendMessage("floor_result "+at.y+" "+(blade.GetPhysicsPosition().y-at.y));', actor)
        message = host.bridge.call("level_messages", prefix="floor_result")["messages"][-1].split()
        assert float(message[-1]) > 0, message
        if depth > 0:
            assert abs(float(message[-1]) - depth) < .005
        start = host.bridge.status()["game_time"]
        host.bridge.wait(lambda: host.bridge.status()["game_time"] > start + .75,
                         15, what="knife falls")
        height = float(_probe(host, f"ReadItemID({item}).GetPhysicsPosition().y", "level"))
        assert height >= float(message[1]) - .06, (height, message)
    assert not script_errors(host), script_errors(host)


def automatic_revival(ctx):
    host = _machine(ctx, "automatic", 28970)
    _main_play(host)
    _code(host, f'LobbySetSelection("survival","","{SANDBOX_MAP}",false);LobbyAddBot();')
    assert _probe(host, 'LobbyGetModeSetting("teammate_revival")') == "0"
    assert _probe(host, 'LobbySetModeSetting("teammate_revival",4)') == "false"
    assert _probe(host, 'LobbySetModeSetting("teammate_revival",2)') == "true"
    _code(host, 'StartSelectedLobbyMap();')
    _deployed(host)
    _code(host, 'due=the_time+3600;level.SendMessage("revival_open");', "level", "level_specific")
    bot = next(p["avatar_id"] for p in _rows(host) if p["bot"])
    hero = next(p["avatar_id"] for p in _rows(host) if not p["bot"])
    assert _probe(host, "ReviveWindowOpen() && RevivePolicy()==2", "level") == "true"
    _code(host, "SetKnockedOut(_dead);Ragdoll(_RGDL_FALL);", bot)
    host.bridge.wait(lambda: _probe(host, "recoveries.length()>0", "level") == "true",
                     20, what="downed companion")
    # Even an expired recovery must wait if another teammate was just hit.
    _code(host, "last_damaged_time=time;", hero)
    _code(host, "recoveries[0].quiet_since=the_time-7.0f;recovery_check=0;ReviveAfterCombat();", "level")
    assert _probe(host, "recoveries.length()==1 && recoveries[0].quiet_since>the_time-2.0f", "level") == "true"
    assert _probe(host, "knocked_out!=_awake", bot) == "true"
    host.bridge.wait(lambda: _probe(host, "knocked_out==_awake", bot) == "true",
                     75, what="automatic revival")
    assert not script_errors(host), script_errors(host)


def party_cards(ctx):
    """Scroll a short row and start a scripted menu through the rendered cards."""
    import time
    from .gui_navigation_suite import GUI

    ui = GUI(ctx, 'party_cards')
    host = ui.inst
    _main_play(host)

    def window(prefix):
        return next((w for w in ui.ui()['windows'] if w['name'].startswith(prefix)), None)

    def click(prefix, x):
        ui.wait(lambda: window(prefix), prefix)
        left, top, right, bottom = window(prefix)['rect']
        x = left + (right - left) * x
        y = (top + bottom) / 2
        ui.pointer((x, y, x, y))
        ui.click((x, y, x, y))

    ui.code(f'LobbySetSelection("survival","","{SANDBOX_MAP}",false);')
    ui.wait(lambda: ui.probe('LobbySelectedMode() >= 0') == 'true', 'selected Survival')
    click('##lobby_cards', .3)
    modes = '##lobby_browser/##archetypes_'
    ui.wait(lambda: window(modes), 'single mode row')
    time.sleep(.35)
    row = window(modes)
    assert row['max_scroll_x'] == 0, row
    left, top, right, bottom = row['rect']
    for delta in (-2, -4, 3, 2):
        host.bridge.call('pointer', x=int(left + (right-left) * .1), y=int((top+bottom) * .5), wheel=delta)
        time.sleep(.2)
        assert window(modes)['rect'] == row['rect']

    # Use an installed menu as a mod callback. No Workshop item is needed.
    ui.code('lobby_launchers.resize(0);'
            'lobby_launchers.insertLast(LevelInfo("main_menu_profiles.as","Test mod","",true,false));'
            'LobbyOpen(lp_games);')
    click('##lobby_browser/##mod_menus_', .15)
    ui.wait(lambda: ui.probe('lobby_page == lp_root && selected_launcher !is null') == 'true',
            'queue the menu until Start')
    assert ui.status()['online']['lobby_waiting']
    ui.code('LobbyChooseMode(LobbyDefaultMode("Campaign"));')
    assert ui.probe('selected_launcher is null && LobbySelectedMode() >= 0') == 'true'
    ui.code('LobbyOpen(lp_games);')
    click('##lobby_browser/##mod_menus_', .15)
    assert ui.probe('selected_launcher !is null') == 'true'
    click('##lobby_cards', .9)
    ui.wait(lambda: not ui.status()['online']['lobby_waiting'], 'Start runs the selected callback')
    ui.wait(lambda: ui.probe('current_screen') == 'Profiles', 'destination menu')
    assert not script_errors(host), script_errors(host)
