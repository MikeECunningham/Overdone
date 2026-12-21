"""Exercise bundled gameplay mods through the Mod menu's actual activation API."""
import json
import os
import shutil
from pathlib import Path
from unittest.mock import patch

from .campaign_scaling_suite import RENDER_KEYS
from .mode_settings_suite import _code, _probe, ARENA, ARENA_MAP
from .newcampaign_local_suite import _ready
from .scenarios import script_errors


def mod_sources(ctx):
    """The same menu and source controls run in both standalone clients."""
    inst = ctx.instance("mod_sources", width=960, height=540, keys=RENDER_KEYS)
    folder = Path(inst.dir) / "extra mods"
    fixture = Path(__file__).resolve().parents[2] / "test/mods/session-rules"
    first = folder / "first"
    shutil.copytree(fixture, first)
    other = Path(inst.dir) / "second"
    shutil.copytree(fixture, other)

    def open_menu():
        inst.bridge.call("menu", script="modmenu/main.as")

    def wait_sources(count):
        inst.bridge.wait(lambda: _probe(inst, 'ModSourceCount()') == str(count),
                         10, what=f"{count} sources after scan")

    def view(group, count):
        _code(inst, f'SelectSource({group});')
        assert _probe(inst, "current_mods.size()") == str(count)

    open_menu()
    assert _probe(inst, 'GetConfigValueBool("steam_workshop_mods")') == "true"
    assert _probe(inst, 'ModSourceCount()') == "2"
    for i, path in enumerate((folder, other), 3):
        _code(inst, f'source_path = {json.dumps(path.as_posix(), ensure_ascii=False)}; ChangeSource(-1);')
        wait_sources(i)
    view(3, 0)  # The same ID only appears in the earlier group.
    view(2, 1)
    item = 'current_mods[0]'
    assert _probe(inst, f'ModGetSourceGroup({item})') == "2"
    assert Path(_probe(inst, f'ModGetPath({item})')).resolve() == first.resolve()
    assert _probe(inst, f'ModIsActive({item})') == "false"
    _code(inst, 'imGUI.receiveMessage(IMMessage("toggle_mod", 0));')
    inst.bridge.wait(lambda: _probe(inst, f'ModIsActive({item})') == "true",
                     10, what="custom mod activation")
    inst.stop()
    # A private Steam library exercises the same rescan as a subscription.
    # Never add to or rename anything in the tester's actual Steam library.
    data = Path(inst.dir) / "test data"
    apps = data / "Steam/steamapps"
    library = Path(inst.dir) / "extra library"
    workshop = library / "steamapps/workshop/content/25000"
    apps.mkdir(parents=True)
    (apps / "libraryfolders.vdf").write_text(
        f'"path" "{library.as_posix()}"\n', encoding="utf-8")
    with patch.dict(os.environ, XDG_DATA_HOME=str(data)):
        inst.start(reuse_profile=True)
    open_menu()
    wait_sources(4)
    view(2, 1)
    assert _probe(inst, f'ModIsActive({item})') == "true"
    _code(inst, 'ChangeSource(2);')
    wait_sources(3)
    view(2, 1)
    assert Path(_probe(inst, f'ModGetPath({item})')).resolve() == other.resolve()
    _code(inst, 'ChangeSource(2);')
    wait_sources(2)
    assert (first / "mod.xml").exists() and (other / "mod.xml").exists()
    if os.name == "posix":
        # Only Linux uses XDG_DATA_HOME to locate the Steam client.
        # The local copy was enabled. A Workshop copy with that ID needs
        # a separate opt-in, and incomplete download folders stay hidden.
        shutil.copytree(fixture, workshop / "200")
        shutil.copytree(fixture, workshop / "downloading")
        pending = workshop / "downloading/mod.xml"
        pending.write_text(pending.read_text(encoding="utf-8")
                           .replace("<Id>session-rules</Id>", "<Id>pending-rules</Id>")
                           .replace("Session rules test", "Unfinished rules test")
                           .replace("session-rules.duration", "pending-rules.duration"),
                           encoding="utf-8")
        _code(inst, 'refresh_sources = true;')
        found = f'ModSourcePath(1).findFirst({json.dumps(workshop.as_posix(), ensure_ascii=False)}) >= 0'
        inst.bridge.wait(lambda: _probe(inst, found) == 'true',
                         10, what="new Workshop library")
        _code(inst, 'SelectSource(1); search.GetSearchResults("Session rules test");')
        assert _probe(inst, "current_mods.size()") == "1"
        assert _probe(inst, f'IsWorkshopMod({item})') == "true"
        assert _probe(inst, f'ModIsActive({item})') == "false"
        _code(inst, 'imGUI.receiveMessage(IMMessage("toggle_mod", 0));')
        inst.bridge.wait(lambda: _probe(inst, f'ModIsActive({item})') == "true",
                         10, what="Workshop mod activation")
        _code(inst, 'search.GetSearchResults("Unfinished rules test");')
        assert _probe(inst, "current_mods.size()") == "0"
        _code(inst, 'SetConfigValueBool("steam_workshop_mods", false); refresh_sources = true;')
        inst.bridge.wait(lambda: _probe(inst, 'search.counts[1]') == "0",
                         10, what="disable Workshop discovery")
        _code(inst, 'SetConfigValueBool("steam_workshop_mods", true); refresh_sources = true;')
        inst.bridge.wait(lambda: _probe(inst, 'search.counts[1]') != "0",
                         10, what="restore Workshop discovery")
        _code(inst, 'SelectSource(1); search.GetSearchResults("Session rules test");')
        assert _probe(inst, "current_mods.size()") == "1"
        assert _probe(inst, f'ModIsActive({item})') == "true"
    assert not script_errors(inst), script_errors(inst)
    return {"passed": True, "metrics": {"folder_precedence": True, "saved_preferences": True}, "notes": []}


def gameplay_mods(ctx):
    host = ctx.instance("bundled_gameplay_mods", width=1200, height=700,
                        mods=[str(Path(__file__).resolve().parents[2] / "test/mods/session-rules")],
                        keys={**RENDER_KEYS, "mp_port": "28916", "difficulty_scaling": "true",
                              "player_invincible": "true", "oo_arena_random": "false"})
    assert _probe(host, 'ModSessionFeature("scaling") && ModSessionFeature("progression")') == "true"

    def choose_features(scaling, progression, cold_start=False):
        def flag(yes):
            return "true" if yes else "false"
        _code(host, 'array<ModID>@ ids=GetModSids(); for(uint i=0;i<ids.length();++i){'
              f'if(ModGetID(ids[i])=="og-online-scaling") ModActivation(ids[i],{flag(scaling)});'
              f'if(ModGetID(ids[i])=="og-online-progression") ModActivation(ids[i],{flag(progression)});'
              '} SaveModConfig();')
        if cold_start:
            host.stop()
            host.start(reuse_profile=True)
        assert _probe(host, 'ModSessionFeature("scaling")') == flag(scaling)
        assert _probe(host, 'ModSessionFeature("progression")') == flag(progression)
        _code(host, 'LobbyBeginHost();this_ui.SendCallback("multiplayer_lobby.as");')
        host.bridge.call("menu", script="multiplayer_lobby.as")
        _code(host, f'LobbySetSelection("{ARENA}","{ARENA}","{ARENA_MAP}",false);')
        assert _probe(host, 'LobbyScalingDifficulty()') == flag(scaling)
        assert _probe(host, 'LobbySetModeSetting("challenge_time",3)') == flag(scaling)
        assert _probe(host, 'LobbySetModeSetting("progression",1)') == flag(progression)
        assert _probe(host, 'LobbySetModeSetting("session-rules.duration",2)') == 'true'
        assert _probe(host, 'LobbySetModeSetting("session-rules.duration",3)') == 'false'
        _code(host, 'array<LobbyOption>@ opts=LobbyModOptions(); string s="";'
                    'for(uint i=0;i<opts.length();i++){s+=opts[i].key+" ";} SetConfigValueString("test_mod_options",s);')
        options = _probe(host, 'GetConfigValueString("test_mod_options")').split()
        assert "session-rules.duration" in options, options
        assert ("progression" in options) == progression, options
        if not scaling and not progression:
            ctx.shot(host, "third_party_option_with_bundles_disabled")
        _code(host, 'LobbyAddBot();LobbyStart();')
        _ready(host, ARENA_MAP)
        assert _probe(host, 'LobbyGetModeSetting("session-rules.duration")', "level") == "2"
        assert _probe(host, 'LobbySetModeSetting("session-rules.duration",1)', "level") == "false"
        # Both packages and the vanilla scripts expose the same hooks. Only
        # the active scaling overlay turns the real Arena round into an encounter.
        host.bridge.wait(lambda: _probe(host, "int(phase)", "level", "level_specific") == "2",
                         30, what="Arena starts its first fight")
        match = _probe(host, 'challenge_arena_match_key!="" && challenge_arena_round_key!=""',
                       "level", "level_specific")
        assert match == flag(scaling)
        current = host.bridge.status()
        assert bool(current["progression_ui"]) == progression, (progression, current["progression_ui"])
        assert not script_errors(host), script_errors(host)
        host.bridge.call("disconnect")
        host.bridge.wait(lambda: not host.bridge.status()["online"]["active"] and not host.bridge.status()["level_loaded"],
                         30, what="leave the session before changing mods")
        host.bridge.call("menu", script="mainmenu.as")

    choose_features(False, False, cold_start=True)
    # Recompile the same level with its overlay enabled and disabled in one process.
    pid = host.pid
    choose_features(True, False)
    choose_features(False, True)
    assert host.pid == pid
    return {"passed": True, "metrics": {"default_enabled": True, "explicit_off_after_restart": True,
                                        "live_overlay_switch": True, "third_party_lobby_setting": True}, "notes": []}


def overhaul_discovery(ctx):
    inst = ctx.instance("overhaul_discovery", width=800, height=450, keys=RENDER_KEYS)
    profile = Path(inst.writedir)

    def menu_row():
        inst.bridge.call("menu", script="modmenu/main.as")
        _code(inst, 'int count=0; int index=-1; for(uint i=0;i<current_mods.size();++i){'
              'if(ModGetID(current_mods[i])=="crxhvrd-overhaul"){++count;index=i;}}'
              'SetConfigValueInt("test_overhaul_rows",count);SetConfigValueInt("test_overhaul_index",index);', "menu")
        assert _probe(inst, 'GetConfigValueInt("test_overhaul_rows")') == "1"
        index = int(_probe(inst, 'GetConfigValueInt("test_overhaul_index")'))
        mod = f"current_mods[{index}]"
        assert _probe(inst, f'ModCanActivate({mod})') == "true"
        return index, mod, Path(_probe(inst, f'ModGetPath({mod})')).resolve()

    index, mod, source = menu_row()
    assert profile.resolve() not in source.parents
    assert _probe(inst, f'ModIsActive({mod})') == "false"
    _code(inst, f'imGUI.receiveMessage(IMMessage("toggle_mod",{index}));', "menu")
    inst.bridge.wait(lambda: _probe(inst, f"ModIsActive({mod})") == "true", 10, what="Overhaul toggled on")
    # Leaving the actual Mods screen runs Dispose() and saves the selection.
    inst.bridge.call("menu", script="mainmenu.as")
    inst.stop()
    inst.start(reuse_profile=True)
    _, mod, same_source = menu_row()
    assert same_source == source and _probe(inst, f'ModIsActive({mod})') == "true"

    # Use an independently copied installation. A symlink would also pass the
    # old same-file check and would not exercise same-ID precedence.
    inst.bridge.call("menu", script="mainmenu.as")
    installed = profile / "Data/Mods/custom-folder-name"
    shutil.copytree(source, installed)
    _, mod, selected = menu_row()
    assert selected == installed.resolve(), selected
    assert _probe(inst, f'ModIsActive({mod})') == "true"
    brain = "Data/Scripts/aio_brain.as"
    assert Path(_probe(inst, f'FindFilePath("{brain}")')).resolve() == selected / brain
    # Keep its files on disk to detect a stale mount after its manifest goes away.
    inst.bridge.call("menu", script="mainmenu.as")
    (installed / "mod.xml").rename(installed / "manifest.disabled")
    _, mod, selected = menu_row()
    assert selected == source and _probe(inst, f'ModIsActive({mod})') == "true"
    assert Path(_probe(inst, f'FindFilePath("{brain}")')).resolve() == source / brain
    inst.bridge.call("load_level", path="Data/Levels/fight_test.xml")
    _ready(inst)
    guard = next(c for c in inst.bridge.state() if not c["controlled"])
    assert _probe(inst, f'ReadCharacterID({guard["id"]}).HasFunction("void AIORefreshSettings()")', "level") == "true"
    assert not script_errors(inst), script_errors(inst)
    return {"passed": True, "metrics": {"default_off": True, "enabled_after_restart": True,
            "loaded_overhaul_ai": True, "installed_copy_preferred": True, "live_fallback": True}, "notes": []}
