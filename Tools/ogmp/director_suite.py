"""A third-party director can contribute, take over or refit a live group."""
import json
from pathlib import Path
import shutil
import tempfile

from .campaign_scaling_suite import CAMPAIGN, LEVEL, RENDER_KEYS
from .mode_settings_suite import SANDBOX_MAP, _code, _main_play, _probe
from .newcampaign_local_suite import _ready, _rows
from .scenarios import script_errors
from .survival_suite import _resume


def _bundle(tmp, hooks, rules=""):
    fixtures = Path(__file__).resolve().parents[2] / "test"
    bundle = Path(tmp, "session-rules")
    shutil.copytree(fixtures / "mods/session-rules", bundle)
    shutil.copytree(fixtures / "director", bundle / "Data/Scripts")
    files = "".join(f"<LevelHookFile>Data/Scripts/{name}.as</LevelHookFile>" for name in hooks)
    xml = bundle / "mod.xml"
    xml.write_text(xml.read_text().replace("</Session>", rules + "</Session>")
                   .replace("</Mod>", files + "</Mod>"))
    return str(bundle)


def _disable(host, *features):
    condition = " || ".join(f'ModGetID(ids[i])=="og-online-{name}"' for name in features)
    _code(host, 'array<ModID>@ ids=GetModSids(); for(uint i=0;i<ids.length();++i){'
          f'if({condition})ModActivation(ids[i],false);}} SaveModConfig();')
    host.stop()
    host.start(reuse_profile=True)
    assert _probe(host, " && ".join(f'!ModSessionFeature("{name}")' for name in features)) == "true"


def director_authored(ctx):
    """A standalone mod can refit Ice Cliff's wolf when Play has one local player."""
    with tempfile.TemporaryDirectory() as tmp:
        rule = f'<Rule key="local_roster.{CAMPAIGN}" value="1"/>'
        host = ctx.instance("guard_host", width=640, height=360, mods=[_bundle(tmp, ("authored",), rule)],
                            keys={**RENDER_KEYS, "mp_port": "28499", "player_invincible": "true",
                                  "difficulty_scaling": "false"})
        _disable(host, "scaling", "progression", "survival")
        _main_play(host)
        _code(host, f'LobbySetSelection("{CAMPAIGN}","{CAMPAIGN}","{LEVEL}",false);StartSelectedLobbyMap();')
        _ready(host, LEVEL)
        online = host.bridge.status()["online"]
        assert online["local_only"] and not online["network_worker"] and len(online["players"]) == 1

        def upgraded():
            return [row["id"] for row in host.bridge.state() if row["enabled"] and
                    abs(row["combat_stats"]["campaign_vitality_mult"] - 1.66) < .001]

        host.bridge.wait(lambda: len(upgraded()) == 1, 25, what="refit the existing enemy")
        actor, = upgraded()
        assert _probe(host, f"Online_IsDifficultyEnemy({actor})", "level") == "true"
        assert _probe(host, f'ReadObjectFromID({actor}).GetScriptParams().GetInt("Director Loadout")',
                      "level") == "3"
        assert not script_errors(host), script_errors(host)
        return {"passed": True, "metrics": {"authored_enemy": actor, "network_worker": False}}


def director(ctx):
    with tempfile.TemporaryDirectory() as tmp:
        # Register the two level hooks in reverse lexical order.
        bundle = _bundle(tmp, ("replacement", "contribution"))
        host = ctx.instance("director", width=720, height=400, mods=[bundle], keys={
            **RENDER_KEYS, "mp_port": "28449", "player_invincible": "true",
            "difficulty_scaling": "false"})
        _disable(host, "scaling", "progression")
        _main_play(host)
        _code(host, f'LobbySetSelection("survival","","{SANDBOX_MAP}",false);'
              'SetConfigValueString("difficulty_preset","Insane");LobbyAddBot();StartSelectedLobbyMap();')
        _ready(host, SANDBOX_MAP)

    def run(stmt):
        _code(host, stmt, "level", "level_specific")

    def query(expr):
        return _probe(host, expr, "level", "level_specific")

    def plan(expr):
        run('JSON j;j.getRoot()=' + expr + ';level.SendMessage("formation "+j.writeString());')
        line, = host.bridge.call("level_messages", prefix="formation ")["messages"]
        return json.loads(line.split(" ", 1)[1])

    def enemies():
        return [row["id"] for row in host.bridge.state() if "survival_enemies" in row["teams"]
                and row["enabled"] and row["knocked_out"] == 0]

    # Keep the escort from killing the target while we exercise the gear
    # creation queue. The target itself must remain mobile to receive gear.
    guard = next(row["avatar_id"] for row in _rows(host) if row["bot"])
    _code(host, 'this_mo.static_char=true; this_mo.ReceiveScriptMessage("set_combat_allowed false");', guard)
    host.bridge.wait(lambda: bool(enemies()), 50, what="unscaled team opener")
    actor, = enemies()
    human = next(row for row in _rows(host) if not row["bot"])
    player, slot = human["avatar_id"], human["id"]
    _code(host, 'this_mo.ReceiveScriptMessage("set_combat_allowed false");', actor)
    run('due = the_time + 3600;')
    baseline = plan("DirectorStock(100,20,3,DirectorWaveBudget(20,3,5))")
    assert all(row["upgrades"] == 0 for row in baseline)
    for members in (1, 4, 7, 10):
        assert plan(f"DirectorWave(mod_id,100,20,3,5,1,{members})") == baseline
    assert plan('DirectorWave("add",123,1,1,1,1,1)') == plan("DirectorStock(123,1,1,6)")
    assert plan('DirectorWave("tie",123,1,1,1,1,1)') == plan("DirectorStock(123,1,1)")
    custom = plan('DirectorWave("takeover",123,1,1,1,1,1)')
    assert custom == [dict(kind=0, weapon=-1, upgrades=0, squad=0),
                      dict(kind=1, weapon=-1, upgrades=2 << 41, squad=0)], custom
    stock = plan("DirectorStock(47,7,1,7)")
    for name in ("bad-mask", "bad-price", "unknown-price", "forbidden", "invalid", "overpriced", "lone", "partial"):
        assert plan(f'DirectorWave("{name}",47,7,1,1,1,1)') == stock, name

    limited = plan('DirectorWave("restricted",100,20,3,5,1,12)')
    assert limited == [dict(kind=1, weapon=-1, upgrades=0, squad=-1)], limited

    def refit(options, budget, source="test", ids=(actor,)):
        run('array<int> group={' + ",".join(map(str, ids)) + '};'
            f'level.SendMessage("refit "+DirectorRefit("{source}",group,{budget},{options},131));')
        result, = host.bridge.call("level_messages", prefix="refit ")["messages"]
        return result == "refit true"

    def expect(expr):
        host.bridge.wait(lambda: query(expr) == "true", 8, what=expr)

    # Temporary contributions work without Progression. Reapplying the same
    # one is idempotent, and clearing it restores the underlying rank.
    for change in [4, 4, -1, 0]:
        assert query(f'SessionSetStatModifier("session-rules",{slot},"damage",{change})') == "true"
        expect(f'ReadCharacterID({player}).GetIntVar("progression_damage")=={max(0, change)}')
        assert int(query(f'SessionStatRank({slot},"damage")')) == max(0, change)
    assert query(f'SessionStatModifier("session-rules",{slot},"damage")') == "0"
    target = f"ReadCharacterID({actor})"
    assert not refit(1, 3, ids=(actor, player))
    assert not refit(1, 3, ids=(actor, guard))
    assert not refit(1, 3, ids=(actor, actor))
    assert not refit(1, -1)
    assert not refit(-1, 3)
    assert int(query(f"DirectorCurrentOrder({actor})")) == 0
    assert refit(1, 4, "expensive")
    # Gentle allows two endurance ranks (1 + 2). The unaffordable
    # three-rank review has to be discarded in full.
    assert int(query(f"DirectorCurrentOrder({actor})")) == 2
    # With default prices three ranks cost four. Changing another
    # category must leave that price and the available plan untouched.
    assert refit(1, 3, "other-category")
    assert int(query(f"DirectorCurrentOrder({actor})")) == 2
    assert refit(1, 3)
    assert int(query(f"DirectorCurrentOrder({actor})")) == 2
    assert refit(1, 4)
    expect(f'abs({target}.GetFloatVar("campaign_vitality_mult")-1.66f)<.001f')
    assert refit(1, 3, "retrain")
    assert int(query(f"DirectorCurrentOrder({actor})")) == 1 << 4
    expect(f'abs({target}.GetFloatVar("campaign_damage_mult")-1.025f)<.001f')
    assert refit(1, 4, "redirect")
    # The redirected review was invalid. Retain the correctly priced default
    # for the exclusively selected power option.
    assert int(query(f"DirectorCurrentOrder({actor})")) == 3 << 4
    assert refit(4, 4)
    expect(f'abs({target}.GetFloatVar("campaign_ai_bonus")-.024f)<.0001f')
    assert refit(16, 1)
    expect(f'{target}.GetArrayIntVar("weapon_slots",1)!=-1 || {target}.GetArrayIntVar("weapon_slots",0)!=-1')
    assert refit(8, 2)
    expect(f'{target}.GetIntVar("campaign_armor_regions")!=0')
    assert refit(1 << 10, 4)
    expect(f'{target}.GetIntVar("campaign_armor_regions")==0 && {target}.GetIntVar("aio_drills")==1536')
    run("SessionSave(1);")
    card = Path(host.writedir, "Data/SessionSaves/slot1.json")
    host.bridge.wait(card.is_file, 10, what="refit save")
    saved = json.loads(card.read_text())["session_mods"]["og-online-survival"]["data"]
    assert saved["waves"] and saved["waves"][0]["remaining"][0][6] == 1536, saved
    assert refit(0, 0)
    expect(f'{target}.GetIntVar("aio_drills")==0')
    assert enemies() == [actor]
    assert not script_errors(host), script_errors(host)
    return {"passed": True, "metrics": {"policy_hooks": 2, "refit_saved": True, "scaling_loaded": False}}


def director_network(ctx):
    """Traditional preset, installed Scaling, two teams and a real peer."""
    keys = {**RENDER_KEYS, "player_invincible": "true", "difficulty_scaling": "false"}
    host, guest = [ctx.instance(f"refit_{name}", width=640, height=360,
                                keys={**keys, "mp_port": str(28450 + i)})
                   for i, name in enumerate(("host", "guest"))]
    _code(host, 'LobbyBeginHost();')
    guest.bridge.call("connect", ip="127.0.0.1:28450")
    host.bridge.wait(lambda: len(_rows(host)) == 2, 35, what="guest joins the host")
    visitor = next(p["id"] for p in _rows(host) if not p["host"])
    _code(host, f'LobbySetSelection("survival","","{SANDBOX_MAP}",false);'
          f'LobbySetPlayerTeam({visitor},2);LobbySetModeSetting("progression",0);LobbyStart();')

    def query(peer, expr):
        return _probe(peer, expr, "level", "level_specific")

    def enemies(peer):
        return sorted((row for row in peer.bridge.state() if row["enabled"] and
                       "survival_enemies" in row["teams"] and row["knocked_out"] == 0),
                      key=lambda row: row["common_id"])

    def ready():
        for peer in (host, guest):
            _ready(peer, SANDBOX_MAP)
            peer.bridge.wait(lambda: len(enemies(peer)) == 2, 50, what="one opener per team")
        for row in enemies(host):
            _code(host, 'this_mo.static_char=true; this_mo.ReceiveScriptMessage("set_combat_allowed false");',
                  row["id"])

    def refit(peer, budget, reverse):
        group = [row["id"] for row in enemies(peer)]
        if reverse:
            group.reverse()
        ids = ",".join(map(str, group))
        _code(peer, 'array<int> ids={' + ids + '}; level.SendMessage("refit " + '
              f'DirectorRefit("test",ids,{budget},1<<DirectorEndurance,454));', "level", "level_specific")
        result, = peer.bridge.call("level_messages", prefix="refit ")["messages"]
        return result == "refit true"

    def expect(expected):
        def observations(peer):
            return {row["common_id"]: round(row["combat_stats"]["campaign_vitality_mult"], 2)
                    for row in enemies(peer)}
        for peer in (host, guest):
            def correct():
                values = observations(peer)
                return sorted(values.values()) == expected and values == observations(host)
            peer.bridge.wait(correct, 15, what=f"matching vitality {expected}")
        return observations(host)

    ready()
    assert query(host, 'ModSessionFeature("scaling") && !Online_DifficultyScalingEnabled()') == "true"
    _code(host, 'JSON plan; plan.getRoot()=DirectorStock(13,20,1);'
          'for(int party=1;party<=12;party+=3){JSON q;q.getRoot()=DirectorWave(mod_id,13,20,1,5,1,party);'
          'level.SendMessage("neutral "+(plan.writeString()==q.writeString()));}', "level", "level_specific")
    assert host.bridge.call("level_messages", prefix="neutral ")["messages"] == ["neutral true"] * 4
    expect([1., 1.])
    assert not refit(guest, 6, False)
    assert refit(host, 6, True)
    order = expect([1.44, 1.66])
    assert refit(host, 6, False)
    assert expect([1.44, 1.66]) == order
    _code(host, "SessionSave(1);", "level", "level_specific")
    card = Path(host.writedir, "Data/SessionSaves/slot1.json")
    host.bridge.wait(card.is_file, 15, what="refit snapshot")
    snapshot = json.loads(card.read_text())["session_mods"]["og-online-survival"]["data"]
    assert sorted(row[4] for row in snapshot["waves"][0]["remaining"]) == [2, 3]
    assert refit(host, 0, False)
    expect([1., 1.])
    _resume(host, 1, guest)
    ready()
    expect([1.44, 1.66])
    for peer in (host, guest):
        assert not script_errors(peer), script_errors(peer)
    return {"passed": True, "metrics": {"saved_orders": 2, "peers": 2, "scaling_enabled": False}}


def director_rates(ctx):
    """Changing a source changes only income, changing a price changes only that quote."""
    import time

    keys = {**RENDER_KEYS, "player_invincible": "true", "difficulty_scaling": "true",
            "show_difficulty_readout": "true"}
    host, guest = [ctx.instance(f"rates_{name}", width=width, height=height,
                                keys={**keys, "mp_port": str(28520 + i)})
                   for i, (name, width, height) in enumerate([("host", 1280, 720), ("guest", 800, 600)])]
    _code(host, 'LobbyBeginHost();this_ui.SendCallback("multiplayer_lobby.as");')
    guest.bridge.call("connect", ip="127.0.0.1:28520")
    wait = lambda f, label: host.bridge.wait(f, 35, step=.1, what=label)
    wait(lambda: len(_rows(host)) == len(_rows(guest)) == 2, "guest joins the host")
    _code(host, f'LobbySetSelection("survival","","{SANDBOX_MAP}",false);'
          'LobbySetModeSetting("challenge_time",0);LobbySetModeSetting("progression",0);'
          'LobbySetModeSetting("survival_seed",2010001357);')
    wait(lambda: _probe(guest, 'LobbyGetMode()') == "survival", "Survival selected")
    for peer in (host, guest):
        peer.bridge.call("menu", script="multiplayer_lobby.as")
        _code(peer, 'LobbyOpen(lp_difficulty);')

    def panel(peer):
        return next((w for w in peer.bridge.call("ui_state")["windows"]
                     if w["name"].startswith("##lobby_browser/##rules/difficulty/")), None)

    wait(lambda: all(panel(p) and panel(p)["max_scroll_y"] > 0 for p in (host, guest)),
         "both browsers can reach prices")
    for peer in (host, guest):
        ctx.shot(peer, "budget_growth")
        left, top, right, bottom = panel(peer)["rect"]
        x = int(right - .09 * (right - left))
        y = int((top + bottom) / 2)
        peer.bridge.call("pointer", x=x, y=y, buttons=0)
        time.sleep(.15)
        for _ in range(24):
            row = panel(peer)
            if row["scroll_y"] >= row["max_scroll_y"] - 1:
                break
            peer.bridge.call("pointer", x=x, y=y, wheel=-1)
            time.sleep(.1)
        for y in range(int(bottom)-6, int(top), -12):
            peer.bridge.call("pointer", x=x, y=y, buttons=0)
            time.sleep(.08)
            hint = _probe(peer, 'lobby_visible_hint')
            if "stronger species" in hint and "Nightmare" in hint:
                break
        else:
            ctx.shot(peer, "missing_prices")
            raise AssertionError((panel(peer), hint))
        ctx.shot(peer, "purchase_costs")
        if peer is host:
            for buttons in (1, 0):
                peer.bridge.call("pointer", x=x, y=y, buttons=buttons)
                time.sleep(.15)
            wait(lambda: _probe(guest, 'LobbyGetModeSetting("challenge_species")') == "4",
                 "price clicked by host reaches guest")
        else:
            assert _probe(guest, 'LobbySetModeSetting("challenge_species",1)') == "false"
        peer.bridge.call("pointer", enabled=False)

    _code(host, 'LobbyStart();')
    for peer in (host, guest):
        _ready(peer, SANDBOX_MAP)
    # StartBattery and LaunchTeam both capture a new difficulty sample.
    # Make live edits only after the first group actually enters the map.
    def active_group():
        return [row["id"] for row in host.bridge.state()
                if "survival_enemies" in row["teams"] and row["enabled"] and row["knocked_out"] == 0]

    wait(active_group, "opening wave deployed")
    for enemy in active_group():
        _code(host, 'this_mo.static_char=true; this_mo.ReceiveScriptMessage("set_combat_allowed false");', enemy)
    wait(lambda: host.bridge.status()["difficulty_hud"].get("prices", {}).get("species") == 4,
         "the first price snapshot reaches the host HUD")
    hud = host.bridge.status()["difficulty_hud"]
    assert "Growth credits " in " ".join(hud["lines"]), hud
    assert hud["party"]["budget_rate"] == 2
    categories = ("ai", "stats", "armor", "weapons", "count", "species", "archetype")

    def set_rate(name, value):
        assert _probe(host, f'LobbySetModeSetting("challenge_{name}",{value})', "level") == "true"

    def read(expr):
        _code(host, 'JSON j;j.getRoot()=' + expr + ';level.SendMessage("quote "+j.writeString());',
              "level", "level_specific")
        msg, = host.bridge.call("level_messages", prefix="quote ")["messages"]
        return json.loads(msg.split(" ", 1)[1])

    def quote():
        return read('DirectorWaveQuote(mod_id,234,20,3,5,1,2)')

    set_rate("species", 2)
    nominal = quote()
    assert nominal["prices"] == dict.fromkeys(categories, 2), nominal
    budgets = []
    for rate in range(5):
        set_rate("party", rate)
        current = quote()
        assert (current["prices"], current["options"]) == (nominal["prices"], nominal["options"])
        budgets.append(current["budget"])
    assert all(a < b for a, b in zip(budgets, budgets[1:])), budgets
    set_rate("party", 2)
    for category in categories:
        for rate in (0, 1, 3, 4):
            set_rate(category, rate)
            current = quote()
            assert current["budget"] == nominal["budget"], current
            assert current["prices"] == {**nominal["prices"], category: rate}, current
        set_rate(category, 2)

    for category in categories:
        set_rate(category, 0)
    wave = 'DirectorWave(mod_id,234,20,3,5,1,2)'
    assert read(wave) == [dict(kind=1, weapon=-1, upgrades=0, squad=-1)]
    set_rate("stats", 4)
    fighter, = read(wave)
    assert fighter["kind"] == 1 and fighter["weapon"] == -1 and fighter["upgrades"] != 0, fighter
    set_rate("stats", 0)
    set_rate("count", 4)
    formation = read(wave)
    assert len(formation) > 1 and all(u["kind"] == 1 and u["weapon"] == -1
                                      and not u["upgrades"] for u in formation), formation
    # Live edits price future decisions, not the wave that already spawned.
    applied = host.bridge.status()["difficulty_hud"]["prices"]
    assert applied == hud["prices"], (hud["prices"], applied)

    # A save made between decisions needs both the deployed wave's quote
    # and the host's new policy. Restoring one over the other would either
    # reprice a live group or forget the menu edits.
    set_rate("party", 3)
    expected = quote()

    def capture(slot):
        card = Path(host.writedir, f"Data/SessionSaves/slot{slot}.json")
        _code(host, f'Publish();SessionSave({slot});', "level", "level_specific")
        wait(card.is_file, "manual save with a pending price change")
        return json.loads(card.read_text())

    saved = capture(2)
    snapshot = saved["session_mods"]["og-online-scaling"]["runtime"]["enemy_difficulty"]
    # The original party bits precede the optional archetype price.
    assert applied["archetype"] == 0
    rates = [applied[key] for key in categories[:-1]] + [hud["party"]["budget_rate"], applied["archetype"]]
    assert snapshot["rates"] == sum(value << (3 * i) for i, value in enumerate(rates))
    choices = saved["rules"]["mode_settings"]["survival"]
    assert choices["challenge_party"] == 3
    assert all(choices["challenge_" + key] == expected["prices"][key] for key in categories)

    set_rate("count", 1)
    set_rate("party", 0)
    _resume(host, 2, guest)
    for peer in (host, guest):
        _ready(peer, SANDBOX_MAP)
    wave_data = saved["session_mods"]["og-online-survival"]["data"]["waves"]
    deployed = wave_data[0]["remaining"]
    assert any(fighter[2] != 1 or fighter[4] or fighter[6] for fighter in deployed), deployed
    wait(lambda: len(active_group()) == len(deployed), "deployed wave restored")
    resumed = capture(3)
    assert resumed["session_mods"]["og-online-scaling"]["runtime"]["enemy_difficulty"] == snapshot
    assert resumed["session_mods"]["og-online-survival"]["data"]["waves"][0]["remaining"] == deployed
    restored = quote()
    assert (restored["prices"], restored["budget"]) == (expected["prices"], expected["budget"])
    wait(lambda: _probe(guest, 'LobbyGetModeSetting("challenge_party")', "level") == "3" and
         _probe(guest, 'LobbyGetModeSetting("challenge_count")', "level") == "4",
         "restored income and prices reach the guest")
    for peer in (host, guest):
        assert not script_errors(peer), script_errors(peer)[:6]
    return {"passed": True, "metrics": {"budgets": budgets, "count_only": len(formation)}, "notes": []}
