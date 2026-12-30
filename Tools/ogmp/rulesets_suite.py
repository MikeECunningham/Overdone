"""Host-local archetypes, named rules and client snapshots."""
from pathlib import Path
import shutil

from .mode_settings_suite import SANDBOX_MAP, RENDER_KEYS, _code, _probe
from .newcampaign_local_suite import _rows
from .scenarios import script_errors


def lobby_rulesets(ctx):
    fixture = Path(ctx.out_dir, "session-rules")
    shutil.copytree(Path(__file__).resolve().parents[2] / "test/mods/session-rules", fixture)
    manifest = fixture / "mod.xml"
    manifest.write_text(manifest.read_text().replace("</Session>", """
        <LobbySetting key="session-rules.wind" label="Wind" path="Weather/Storms" modes="pvp">
            <Choice>Calm</Choice><Choice>Breezy</Choice>
        </LobbySetting>
        <LobbySetting key="session-rules.senses" label="Senses" path="Vision" modes="pvp" trait="true">
            <Choice>Normal</Choice><Choice>Enhanced</Choice>
        </LobbySetting>
    </Session>"""))
    h = ctx.instance("rules_host", mods=[str(fixture)], width=960, height=540, keys={**RENDER_KEYS, "mp_port":"32640"})
    g = ctx.instance("rules_guest", mods=[str(fixture)], width=960, height=540, keys={**RENDER_KEYS, "mp_port":"32641"})
    _code(h, 'LobbyBeginHost();')
    g.bridge.call("connect", ip="127.0.0.1:32640")
    h.bridge.wait(lambda: len(_rows(h)) == len(_rows(g)) == 2, 30)

    def mode(name):
        assert _probe(h, f'LobbySetSelection("{name}","","{SANDBOX_MAP}",false)') == "true"

    renamed = {"deathmatch": [("Shadow slayer", "Shadow deathmatch"), ("Slayer", "Deathmatch")],
               "juggernaut": [("Ninjanaut", "Night Wolf"), ("Juggernaut", "Big Bad Wolf")]}
    for name in ("deathmatch","ctf","blade","hill","juggernaut","vip","territories","assault","infection"):
        mode(name)
        # Apply the standard preset last so the following checks use its
        # objective settings. Seeing an enemy and marking them are independent.
        for i in reversed(range(int(_probe(h, 'LobbyBuiltinVariantCount("")')))):
            assert _probe(h, f'LobbyApplyVariant(LobbyVariants()[{i}]) && '
                             'PvPRule("base.markers")==0 && PvPRule("base.waypoint")==0') == "true", (name, i)
        for old, new in renamed.get(name, ()):
            assert _probe(h, f'LobbyApplyVariant("{old}") && LobbyVariant()=="{new}"') == "true"
            assert _probe(h, f'!LobbySaveVariant("{old}") && !LobbySaveVariant("{new}")') == "true"
            h.bridge.wait(lambda: _probe(g, "LobbyVariant()") == new, 15, what=new)
        assert _probe(h, 'PvPRule("base.race")==1') == "true", name
        if name == "juggernaut":
            assert _probe(h, 'PvPRule("juggernaut.race")==4') == "true"
            # Non-base race choices start with Unchanged, then Mouse.
            assert _probe(h, 'LobbySetModeSetting("pvp.juggernaut.juggernaut.race",1) && LobbySaveVariant("Big Bad Mouse")') == "true"
            assert _probe(h, 'LobbyApplyVariant("Big Bad Wolf") && PvPRule("juggernaut.race")==4') == "true"
            assert _probe(h, 'LobbyApplyVariant("Big Bad Mouse") && PvPRule("juggernaut.race")==0') == "true"
            h.bridge.wait(lambda: _probe(g, 'LobbyVariant()=="Big Bad Mouse" && PvPRule("juggernaut.race")==0') == "true", 15)
        assert int(_probe(h, "LobbyModOptions().length()")) >= 200, name
        assert int(_probe(h, "LobbyVariants().length()")) >= 3, name
        assert _probe(h, 'LobbySetModeSetting("pvp.' + name + '.base.damage",999)') == "false"
        assert _probe(h, 'LobbySetModeSetting("progression",1) && LobbySetModeSetting("progression_levels",1)') == "true"
        assert _probe(h, 'LobbySetModeSetting("progression_shop",1)') == "false"
        assert _probe(h, 'LobbySetModeSetting("progression",0)') == "true"
        markers = {"ctf": ("zone", "base", "flag"), "hill": ("zone",), "blade": ("blade",),
                   "territories": ("zone",), "assault": ("zone", "base", "blade"),
                   "vip": ("role", "zone"), "juggernaut": ("role", "zone")}
        for item in markers.get(name, ()):
            assert _probe(h, f'PvPRule("markers_enemy_{item}")==1 && PvPRule("markers_friendly_{item}")==1') == "true"
    assert _probe(h, 'LobbyApplyVariant("Defection")') == "true"
    assert _probe(h, 'PvPRule("symmetric")==1 && PvPRule("last.convertible")==0') == "true"
    assert _probe(h, 'LobbyApplyVariant("Flu d\'etat")') == "true"
    assert _probe(h, 'PvPRule("conversion_win")==1 && PvPRule("last.convertible")==1 && PvPRule("human_kill")==0') == "true"
    assert _probe(h, 'LobbySetModeSetting("pvp.infection.base.damage",1)') == "true"
    assert _probe(h, 'LobbySetModeSetting("pvp.infection.base.markers",1)') == "true"
    assert _probe(h, 'LobbySetModeSetting("session-rules.wind",1)') == "true"
    assert _probe(h, 'LobbySetModeSetting("pvp.infection.last.session-rules.senses",2)') == "true"
    assert _probe(h, 'LobbyVariantDescription("", "Defection").findFirst("convert") >= 0') == "true"
    assert _probe(h, '!LobbySaveVariant("defection", "Replacement") && !LobbySaveVariant("Infection", "")') == "true"
    assert _probe(h, 'LobbySaveVariant("Pocket plague", "A short outbreak")') == "true"
    assert _probe(h, 'LobbySaveVariant("Pocket plague") && LobbyVariantDescription("infection","Pocket plague") == "A short outbreak"') == "true"
    h.bridge.wait(lambda: _probe(g,'LobbyVariant()=="Pocket plague" && PvPRule("base.damage")==10')=="true",15)
    assert _probe(g, 'PvPRule("base.markers")==1') == "true"
    assert _probe(g, 'LobbyVariantDescription("", LobbyVariant())') == "A short outbreak"
    assert _probe(g, 'LobbyGetModeSetting("session-rules.wind")==1 && PvPRule("last.session-rules.senses")==1') == "true"
    assert _probe(g,'LobbySaveVariant("Forbidden")')=="false"
    assert not Path(g.writedir,"Data/rulesets.json").exists()
    assert Path(h.writedir,"Data/rulesets.json").exists()
    assert _probe(h, f'LobbySetSelection("hill","","{SANDBOX_MAP}",false,3)') == "true"
    h.bridge.wait(lambda: _probe(g, 'LobbyGetMode()=="hill" && LobbyGetLayout()==3') == "true", 15)
    assert _probe(h,'LobbyApplyVariant("Pocket plague")')=="false"
    assert _probe(h,'LobbyApplyVariant("Fortress") && PvPRule("hill.bone")==200')=="true"
    mode("infection")
    assert _probe(h,'LobbyApplyVariant("Infection") && PvPRule("symmetric")==0')=="true"
    assert _probe(h, 'PvPRule("base.markers")==0') == "true"
    assert _probe(h,'LobbyApplyVariant("Pocket plague") && PvPRule("base.damage")==10')=="true"
    assert _probe(h, 'PvPRule("base.markers")==1') == "true"
    assert _probe(h, 'LobbyGetModeSetting("session-rules.wind")==1 && PvPRule("last.session-rules.senses")==1') == "true"
    assert _probe(h,'LobbyDeleteVariant("Pocket plague") && !LobbyVariantIsCustom("Pocket plague")')=="true"
    assert _probe(h,'!LobbyDeleteVariant("Infection")')=="true"
    mode("assault")
    assert _probe(h, 'LobbySetModeSetting("pvp.assault.markers_enemy_blade",0)') == "true"
    h.bridge.wait(lambda: _probe(g, 'PvPRule("markers_enemy_blade")==0 && PvPRule("markers_friendly_blade")==1')=="true",
                  15, what="separate friendly and enemy waypoints")
    mode("survival")
    _code(h, 'SetConfigValueString("difficulty_preset","Expert"); SetConfigValueInt("difficulty_preset_value",3); '
             'SetConfigValueBool("difficulty_scaling",true);')
    assert _probe(h, 'LobbySetModeSetting("progression",1) && LobbySaveVariant("Climb")') == "true"
    _code(h, 'SetConfigValueString("difficulty_preset","Insane"); SetConfigValueInt("difficulty_preset_value",4); '
             'SetConfigValueBool("difficulty_scaling",false); LobbySetModeSetting("progression",0);')
    assert _probe(h, 'LobbySetModeSetting("og-online-survival.randomize_retries",1) && '
                     'LobbySetModeSetting("survival_seed",1234) && LobbySaveVariant("Shuffle")') == "true"
    for name, preset, index, shuffle in [("Climb", "Expert", 3, 0), ("Shuffle", "Insane", 4, 1)]:
        assert _probe(h, f'LobbyApplyVariant("{name}") && GetConfigValueInt("difficulty_preset_value")=={index} && '
                         f'LobbyGetModeSetting("progression")=={1-shuffle} && '
                         f'GetConfigValueBool("difficulty_scaling")=={str(not shuffle).lower()}') == "true"
        check = (f'GetConfigValueString("difficulty_preset")=="{preset}" && '
                 f'LobbyGetModeSetting("og-online-survival.randomize_retries")=={shuffle}')
        assert _probe(h, check) == "true"
        h.bridge.wait(lambda: _probe(g, check) == "true", 15, what=f"guest applies {name}")
    assert _probe(h, 'LobbyGetModeSetting("survival_seed")==1234') == "true"
    assert not script_errors(h) and not script_errors(g)
    return {"passed":True, "metrics":{"modes":9, "peers":2}}


def map_archetypes(ctx):
    from .newcampaign_local_suite import _ready
    from .build_suite import _build, _edit

    host = ctx.instance("archetypes", width=960, height=540, keys={**RENDER_KEYS, "mp_port": "32643"})
    level = "Data/Levels/Project60/8_dead_volcano.xml"
    child = "Data/Levels/test_archetype_child.xml"
    out = Path(host.writedir, child)
    source = Path(_probe(host, f'FindFilePath("{level}")'))
    original = source.read_bytes()
    assert b"loadlevel.xml" in original

    def bases():
        _code(host, '''
            array<vec3> occupied;
            array<vec3>@ points=CompetitiveBaseSites(ReadCharacter(0).position,2,occupied);
            for(uint i=0; i<points.length(); ++i)
                level.SendMessage("build_base "+points[i].x+" "+points[i].z);
        ''', "level")
        messages = host.bridge.call("level_messages", prefix="build_base ")["messages"]
        assert len(messages) >= 2, messages
        return [tuple(float(x) for x in msg.split()[1:]) for msg in messages[-2:]]

    _code(host, 'LobbyBeginHost();')
    assert _probe(host, f'LobbySetSelection("build","","{level}",true,2) && LobbyStart()') == "true"
    _ready(host, level)
    host.bridge.wait(lambda: _build(host)["build_mode"], 25, what="build mode")
    assert not _edit(host, op="find", path="Data/Objects/Hotspots/loadlevel.xml")["objects"]
    original_bases = bases()
    assert _build(host, editor=True)["editor_ok"]
    for kind in ("zone", "powerup"):
        path = f"Data/Objects/pvp/{kind}.xml"
        _edit(host, op="spawn", path=path, pos=[1.0, 5.0, 2.0])
        host.bridge.wait(lambda: _edit(host, op="find", path=path)["objects"], 10, what=kind)
    assert _build(host, save_to=str(out))["save_to_ok"]
    host.bridge.wait(lambda: out.exists() and b"VariantOf" in out.read_bytes(), 15, what="variant metadata")
    assert _probe(host, f'LobbyMapParent("{child}")', "level") == level
    assert b"loadlevel.xml" not in out.read_bytes() and source.read_bytes() == original
    assert not script_errors(host), script_errors(host)
    _code(host, 'LobbyEndGame();', 'level')
    host.bridge.wait(lambda: host.bridge.status()["online"]["lobby_waiting"] and not host.bridge.status()["level_loaded"],
                     40, what="lobby after building")
    _code(host, f'LobbyAddLocalPlayer(); LobbySetSelection("deathmatch","","{child}",false);')
    assert _probe(host, 'LobbySetModeSetting("pvp.deathmatch.custom.speed",1) && LobbyStart()') == 'true'
    _ready(host, child)
    host.bridge.wait(lambda: host.bridge.status()["match_score"].get("live"), 25, what="saved build starts")
    seat = next(p for p in _rows(host) if p["host"])
    avatar = seat["avatar_id"]
    host.bridge.wait(lambda: _probe(host, f'CompetitiveSeatAlive({seat["id"]})', "level") == "true",
                     25, what="deployment")
    # The saved build has a different filename. Neither of the two edits
    # blocks a base or should change its position.
    inherited = bases()
    assert inherited == original_bases, (inherited, original_bases)
    _code(host, f'Online_PlaceAvatar({avatar},vec3(1,5,2),vec3(0,0,1));', "level")
    host.bridge.wait(lambda: _probe(host, f'PvPTrait({avatar},"speed")', "level")=="0",
                     12, what="placed custom powerup overrides movement")
    assert not script_errors(host), script_errors(host)
    return {"passed": True, "metrics": {"parent": level, "variant": child}}


def variant_library(ctx):
    """More variants than fit in one row and fresh-process persistence."""
    import json
    import time

    def host(name, port):
        return ctx.instance(name, width=1366, height=768, keys={**RENDER_KEYS, "mp_port": str(port)})

    def start(inst):
        _code(inst, f'LobbyBeginHost();LobbySetSelection("deathmatch","","{SANDBOX_MAP}",false);'
                    'this_ui.SendCallback("multiplayer_lobby.as");')
        inst.bridge.call("menu", script="multiplayer_lobby.as")
        inst.bridge.wait(lambda: _probe(inst, 'LobbySelectedMode()>=0') == "true", 20)

    def click(inst, panel, x, y):
        rect = next(w["rect"] for w in inst.bridge.call("ui_state")["windows"] if w["name"] == panel)
        for buttons in (0, 1, 0):
            inst.bridge.call("pointer", x=int(rect[0]*(1-x)+rect[2]*x), y=int(rect[1]*(1-y)+rect[3]*y), buttons=buttons)
            time.sleep(.10)

    h = host("variant_library", 32648)
    start(h)
    count = int(_probe(h, 'LobbyBuiltinVariantCount("deathmatch")'))
    assert count == int(_probe(h, 'LobbyVariants().length()')) and count > 1
    # Save the first custom ruleset and its authored description through
    # the actual editor, then populate enough entries to force scrolling.
    click(h, "##lobby_cards", .50, .5)
    click(h, "##lobby_browser", .91, .065)
    editor = next(w["name"] for w in h.bridge.call("ui_state")["windows"]
                  if w["name"].startswith("##lobby_browser/##rules/saved/"))
    click(h, editor, .20, .12)
    h.bridge.call("text", text="Season 100")
    click(h, editor, .20, .35)
    h.bridge.call("text", text="Trial number 0")
    click(h, editor, .50, .55)
    assert _probe(h, 'LobbyVariant()') == "Season 100"
    assert _probe(h, 'LobbyVariantDescription("", "Season 100")') == "Trial number 0"
    _code(h, 'for(int i=1;i<24;++i){LobbySetModeSetting("pvp.deathmatch.base.damage",i);'
             'LobbySaveVariant("Season "+(100+i));}')
    assert _probe(h, 'LobbySaveVariant("Deathmatch")') == "false"
    assert _probe(h, 'LobbySaveVariant("dEaThMaTcH", "replace a built-in")') == "false"
    assert _probe(h, 'LobbySaveVariant("Season 123","Fog and rain")') == "true"
    assert int(_probe(h, 'LobbyVariants().length()')) == count + 24
    fresh = host("variant_fresh", 32649)
    rules = json.loads(Path(h.writedir, "Data/rulesets.json").read_text())
    # A user could have named a custom ruleset after a now-reserved name.
    rules["juggernaut"] = {"Big Bad Wolf": {"@description": "A custom hunt"}}
    Path(fresh.writedir, "Data/rulesets.json").write_text(json.dumps(rules))
    start(fresh)
    assert _probe(fresh, 'LobbyVariantDescription("juggernaut", "Big Bad Wolf (custom)")') == "A custom hunt"
    assert int(_probe(fresh, 'LobbyVariants().length()')) == count + 24
    assert _probe(fresh, 'LobbyVariantDescription("", "Season 123")') == "Fog and rain"
    assert _probe(fresh, f'LobbyVariants()[{count}]') == "Season 100"
    assert _probe(fresh, f'LobbyVariants()[{count + 23}]') == "Season 123"
    assert _probe(fresh, 'LobbyApplyVariant("Season 123") && LobbyGetModeSetting("pvp.deathmatch.base.damage")==23') == "true"
    click(fresh, "##lobby_cards", .3, .5)
    click(fresh, "##lobby_browser", .09, .27)
    assert int(_probe(fresh, "lobby_builtin_count")) == count
    fresh.bridge.call("pointer", x=870, y=710, buttons=0)
    time.sleep(.15)
    ctx.shot(fresh, "presets")

    def row(name):
        return next(w for w in fresh.bridge.call("ui_state")["windows"]
                    if w["name"].startswith("##lobby_browser/##" + name + "_"))

    def wheel(name, delta):
        left, top, right, bottom = row(name)["rect"]
        fresh.bridge.call("pointer", x=int(left + .1*(right-left)), y=int((top+bottom)/2), wheel=delta)
        time.sleep(.12)

    assert row("variants")["max_scroll_x"] > 0
    wheel("variants", -1)
    assert row("variants")["scroll_x"] > 0 and row("archetypes")["scroll_x"] == 0
    assert _probe(fresh, 'LobbyVariantDescription("deathmatch","Free for all")') in _probe(fresh, 'lobby_visible_hint')
    wheel("variants", 1)
    assert row("variants")["scroll_x"] == 0
    # Wheel travel differs between the native and Rust GUI. Locate the
    # first saved card by its content offset after scrolling.
    variants = row("variants")
    left, top, right, bottom = variants["rect"]
    width = right-left
    gap = float(_probe(fresh, "lobby_gap"))
    step = (variants["max_scroll_x"]+width+gap)/(count+24)
    for _ in range(count):
        if row("variants")["scroll_x"] >= (count-2)*step:
            break
        wheel("variants", -1)
    card_x = count*step-row("variants")["scroll_x"]
    fresh.bridge.call("pointer", x=int(left+card_x+.3*step), y=int((top+bottom)/2), buttons=0)
    fresh.bridge.wait(lambda: "Trial number 0" in _probe(fresh, "lobby_visible_hint"), 5)
    ctx.shot(fresh, "host_variants")

    # The trash control must target the clicked card, never the selected one.
    def trash():
        click(fresh, row("variants")["name"], (card_x+.85*step)/width, .43)
        fresh.bridge.wait(lambda: _probe(fresh, 'variant_removal !is null') == "true", 5)

    trash()
    ctx.shot(fresh, "confirm_variant")
    click(fresh, "Delete variant?", .23, .84)
    assert _probe(fresh, 'variant_removal is null && LobbyVariantIsCustom("Season 100")') == "true"
    trash()
    click(fresh, "Delete variant?", .75, .84)
    assert _probe(fresh, 'variant_removal is null && !LobbyVariantIsCustom("Season 100")'
                         ' && LobbyVariant()=="Season 123" && lobby_variants[lobby_builtin_count]=="Season 101"') == "true"
    assert _probe(fresh, '!LobbyDeleteModeVariant("deathmatch","Deathmatch")') == "true"

    # Drag the other row to its end. It must retain the expanded archetype
    # and the lower row's position even when its selected card is offscreen.
    before = row("variants")["scroll_x"]
    left, _, right, bottom = row("archetypes")["rect"]
    for x, buttons in ((left+30, 0), (left+30, 1), (right-6, 1), (right-6, 0)):
        fresh.bridge.call("pointer", x=int(x), y=int(bottom-8), buttons=buttons)
        time.sleep(.10)
    assert row("archetypes")["scroll_x"] == row("archetypes")["max_scroll_x"] > 0
    assert row("variants")["scroll_x"] == before
    click(fresh, row("variants")["name"], (card_x+.30*step)/width, .43)
    assert _probe(fresh, 'lobby_page == lp_root && LobbyVariantIsCustom(LobbyVariant())') == "true"
    click(fresh, "Session actions", .22, .23)
    assert _probe(fresh, 'lobby_players.length() == 2 && lobby_players[1].bot') == "true"
    click(fresh, "Session actions", .51, .23)
    click(fresh, "Session actions", .22, .23)
    assert _probe(fresh, 'lobby_players.length() == 3 && lobby_players[2].placeholder') == "true"
    # A saved build belongs to several mode catalogues. Delete the selected
    # one, falling back to its original without touching the source map.
    child = "Data/Levels/Deletion fixture.xml"
    build = Path(fresh.writedir, child)
    build.parent.mkdir(parents=True, exist_ok=True)
    build.write_text(f'<Type>saved</Type><VariantOf>{SANDBOX_MAP}</VariantOf>')
    assert _probe(fresh, f'LobbySetSelection("deathmatch","","{child}",false)') == "true"
    _code(fresh, 'LobbyReadModes();LobbyOpen(lp_maps);'
                 'LobbyModeChoice@ m = lobby_modes[LobbySelectedMode()];'
                 'int i=LobbySelectedMap(m);if(i>=0) lobby_archetype=m.family_of[i];')
    assert _probe(fresh, 'lobby_archetype>=0') == "true"
    total = int(_probe(fresh,'lobby_modes[LobbySelectedMode()].families[lobby_archetype].variants.length()'))
    ctx.shot(fresh, "saved_build")
    assert 1 < total <= 5
    click(fresh, row("variants")["name"], .2*total-.025, .42)
    assert _probe(fresh, 'variant_removal !is null') == "true"
    assert build.is_file()
    for down in (True, False):
        fresh.bridge.call("key", key="Escape", down=down)
        time.sleep(.10)
    assert _probe(fresh, 'variant_removal is null && lobby_page == lp_maps && lobby_archetype >= 0') == "true", _probe(fresh, 'lobby_page+"|"+lobby_archetype+"|"+(variant_removal is null)')
    assert build.is_file()
    fresh.bridge.call("pointer", x=100, y=300, buttons=0)
    time.sleep(.15)
    click(fresh, row("variants")["name"], .2*total-.025, .42)
    fresh.bridge.wait(lambda: _probe(fresh, "variant_removal !is null") == "true", 5)
    ctx.shot(fresh, "confirm_build")
    click(fresh, "Delete variant?", .75, .84)
    assert not build.exists() and _probe(fresh, 'LobbyGetMap()') == SANDBOX_MAP
    assert _probe(fresh, f'!LobbyDeleteMapVariant("{SANDBOX_MAP}")') == "true"
    assert _probe(fresh, '!LobbyDeleteMapVariant("Data/Levels/../rulesets.json")') == "true"
    assert _probe(fresh, 'LobbyDeleteModeVariant("juggernaut","Big Bad Wolf (custom)")'
                         ' && LobbyGetMode()=="deathmatch"') == "true"
    assert not script_errors(fresh) and not script_errors(h)
    return {"passed": True, "metrics": {"custom": 24, "built_in": count}}

def layout_variants(ctx):
    """Check real map contents, a second peer, and a terrain-only editor save."""
    import math
    from itertools import combinations
    from .newcampaign_local_suite import _ready
    from .build_suite import _build

    h = ctx.instance("layout_host", width=960, height=540, keys={**RENDER_KEYS, "mp_port":"32655"})
    g = ctx.instance("layout_guest", width=960, height=540, keys={**RENDER_KEYS, "mp_port":"32656"})
    _code(h, "LobbyBeginHost();")
    g.bridge.call("connect", ip="127.0.0.1:32655")
    h.bridge.wait(lambda: len(_rows(h)) == len(_rows(g)) == 2, 30)

    def start(path, layout):
        assert _probe(h, f'LobbySetSelection("build","","{path}",true,{layout})') == "true"
        assert _probe(h, 'LobbyStart()') == "true"
        for inst in (h,g):
            _ready(inst, path)
            inst.bridge.wait(lambda: _build(inst)["build_mode"], 25, what="build mode")

    def end():
        _code(h,'LobbyEndGame();','level')
        for inst in (h,g):
            inst.bridge.wait(lambda: inst.bridge.status()["online"]["lobby_waiting"] and not inst.bridge.status()["level_loaded"],40)

    def weapons(inst):
        return sorted((i["common_id"], i["file"], i["pos"]) for i in inst.bridge.call("state")["items"]
                      if "/collectable/" not in i["file"])

    start(SANDBOX_MAP,3)
    pickups = weapons(h)
    assert len(pickups) == 5, pickups
    assert [(a,b) for a,b,_ in pickups] == [(a,b) for a,b,_ in weapons(g)], (pickups, weapons(g))
    assert min(math.dist(a[2],b[2]) for a,b in combinations(pickups,2)) > 2, pickups
    assert pickups[0][2][1] >= max(item[2][1] for item in pickups) - .5, pickups
    end()
    path = "Data/Levels/Project60/22_grass_beach.xml"
    start(path,0)
    assert weapons(h), "missing original weapons"
    end()
    start(path,2)
    assert not weapons(h) and not weapons(g), (weapons(h), weapons(g))
    end()
    start(SANDBOX_MAP,1)
    out = Path(h.writedir, "Data/Levels/bare_test.xml")
    assert _build(h, editor=True)["editor_ok"]
    assert _build(h, save_to=str(out))["save_to_ok"]
    h.bridge.wait(lambda: out.exists() and b"VariantOf" in out.read_bytes(), 15)
    data = out.read_bytes()
    assert b"<Terrain>" in data and b"<EnvObject " not in data and b"<Hotspot " not in data
    assert not weapons(h) and not weapons(g)
    assert not script_errors(h) and not script_errors(g)
    return {"passed":True, "metrics":{"peers":2, "weapons":pickups}}

