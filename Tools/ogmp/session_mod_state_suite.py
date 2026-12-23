"""An installed data mod can replicate and persist its own session, independently of native providers."""
import json
import shutil
import tempfile
from pathlib import Path

from .campaign_scaling_suite import RENDER_KEYS
from .mode_settings_suite import _code, _probe
from .newcampaign_local_suite import CAMPAIGN, FIRST, _ready, _rows
from .scenarios import script_errors


def session_mod_state(ctx):
    fixture = Path(__file__).resolve().parents[2] / "test/mods/session-rules"
    mods = [str(fixture)]

    def start(name, port, bundles):
        return ctx.instance("moddata_" + name, width=640, height=360, mods=bundles,
                            keys={**RENDER_KEYS, "mp_port": str(port), "playername": "Mod " + name})

    def get(inst, target="menu"):
        return json.loads(_probe(inst, 'SessionGetModData("session-rules")', target))

    def set_data(inst, data, target="menu"):
        encoded = json.dumps(json.dumps(data, separators=(",", ":")))
        return _probe(inst, f'SessionSetModData("session-rules",{encoded})', target) == "true"

    def card(inst, slot):
        return Path(inst.writedir, "Data/SessionSaves", f"slot{slot}.json")

    account = '"session-rules","silver","team:1"'
    def balances(inst, target="menu"):
        return tuple(float(_probe(inst, f"SessionWalletBalance({account},{pending})", target))
                     for pending in ("false", "true"))

    host = start("host", 28974, mods)
    _code(host, f'LobbyBeginHost();LobbySetSelection("{CAMPAIGN}","{CAMPAIGN}","Data/Levels/{FIRST}",false);')
    slot = _rows(host)[0]["id"]
    stat = f'"session-rules",{slot},"speed"'
    # Fill the mod's allowance without transmitting a giant bridge command.
    # Check both directions and make sure a rejection leaves the old data intact.
    large = ('string pad="x"; for(int i=0;i<16;++i)pad+=pad; JSON book;'
             'book.getRoot()["pad"]=JSONValue(pad.substr(0,65515));'
             'SessionSetModData("session-rules",book.writeString());')
    _code(host, large)
    assert _probe(host, 'SessionGetModData("session-rules").length()>65515') == "true"
    assert _probe(host, f'SessionWalletCredit({account},1.0)') == "false"
    assert _probe(host, f'SessionSetStatModifier({stat},3)') == "false"
    assert balances(host) == (0., 0.) and _probe(host, f'SessionStatModifier({stat})') == "0"
    assert set_data(host, {})
    assert _probe(host, f'SessionSetStatModifier({stat},3)') == "true"
    assert _probe(host, f'SessionSetStatModifier({stat},51)') == "false"
    assert _probe(host, f'SessionSetStatModifier("session-rules",{slot},"imaginary",1)') == "false"
    assert _probe(host, f'SessionStatModifier({stat})') == "3"
    assert balances(host) == (0., 0.)
    assert _probe(host, f'SessionWalletCredit({account},12.5)') == "true"
    assert _probe(host, f'SessionWalletCredit({account},3.0,true)') == "true"
    assert _probe(host, f'SessionWalletSpend({account},13.0)') == "false"
    assert _probe(host, 'SessionWalletCredit("missing","silver","team:1",1.0)') == "false"
    assert _probe(host, 'SessionWalletCredit("session-rules","","team:1",1.0)') == "false"
    assert _probe(host, 'SessionWalletCredit("session-rules","silver","team:2",1.0)') == "true"
    _code(host, large)
    assert get(host) == {}
    assert balances(host) == (12.5, 3.)
    data = {"chapter": 7, "roster": ["lead", "guest"]}
    assert set_data(host, data)
    assert _probe(host, 'SessionSetModData("missing","{}")') == "false"
    assert _probe(host, 'SessionSetModData("session-rules","[]")') == "false"
    assert _probe(host, 'LobbySetModeSetting("session-rules.duration",2)') == "true"

    with tempfile.TemporaryDirectory() as tmp:
        copy = Path(tmp, "session-rules")
        shutil.copytree(fixture, copy)
        xml = copy / "mod.xml"
        xml.write_text(xml.read_text().replace('network_version="1"', 'network_version="2"'))
        wrong = start("incompatible", 28975, [str(copy)])
        wrong.bridge.call("connect", ip="127.0.0.1:28974")
        host.bridge.wait(lambda: any("mod mismatch" in line for line in host.bridge.call("build")["chat"]),
                         25, what="network schema mismatch")
        assert any("session-rules@2" in line for line in host.bridge.call("build")["chat"])
        assert len(_rows(host)) == 1
        wrong.stop()

    guest = start("guest", 28976, mods)
    guest.bridge.call("connect", ip="127.0.0.1:28974")
    guest.bridge.wait(lambda: len(_rows(guest)) == 2 and get(guest) == data, 30, what="mod data at join")
    assert not set_data(guest, {"chapter": 99})
    assert _probe(guest, f'SessionStatModifier({stat})') == "3"
    assert _probe(guest, f'SessionSetStatModifier({stat},5)') == "false"
    assert _probe(host, f'SessionSetStatModifier({stat},2)') == "true"
    guest.bridge.wait(lambda: _probe(guest, f'SessionStatRank({slot},"speed")') == "2",
                      10, what="slot modifiers update independently of script writes")
    assert balances(guest) == (12.5, 3.)
    assert _probe(guest, f'SessionWalletCredit({account},100.0)') == "false"
    assert _probe(guest, f'SessionWalletSpend({account},1.0)') == "false"
    assert _probe(host, f'SessionWalletLose({account},.5)') == "true"
    assert _probe(host, f'SessionWalletCommit({account})') == "true"
    assert _probe(host, f'SessionWalletSpend({account},4.0)') == "true"
    assert _probe(host, f'SessionWalletCredit({account},5.0,true)') == "true"
    assert _probe(host, f'SessionWalletDiscard({account})') == "true"
    guest.bridge.wait(lambda: balances(guest) == (11., 0.), 15, what="currency changes without script writes")
    assert get(guest) == data
    assert _probe(host, f'SessionWalletCredit({account},1.5,true)') == "true"
    data["chapter"] += 1
    assert set_data(host, data)
    guest.bridge.wait(lambda: get(guest) == data, 15, what="live mod data update")
    _code(host, "LobbyStart();")
    _ready(host, FIRST)
    _ready(guest, FIRST)
    host.bridge.wait(lambda: card(host, 0).is_file(), 30, what="autosave with mod data")
    saved = json.loads(card(host, 0).read_text())
    wallets = {"silver": {"team:1": {"held": 11., "pooled": 1.5, "serial": 1, "amount": 2.5},
                          "team:2": {"held": 1., "pooled": 0., "serial": 0, "amount": 0.}}}
    assert saved["version"] == 2 and saved["session_mods"]["session-rules"] == {
        "version": "1", "data": data, "wallets": wallets, "modifiers": {str(slot): {"speed": 2}}}
    assert balances(guest, "level") == (11., 1.5)
    def rank(peer):
        actor = next(p["avatar_id"] for p in _rows(peer) if p["host"])
        return _probe(peer, f'ReadCharacterID({actor}).GetIntVar("progression_speed")', "level")
    for peer in (host, guest):
        peer.bridge.wait(lambda: rank(peer) == "2", 10, what="modified avatar")
    assert _probe(host, f'SessionSetStatModifier({stat},0)', "level") == "true"
    for peer in (host, guest):
        peer.bridge.wait(lambda: rank(peer) == "0", 10, what="removed modifier")
    assert saved["rules"]["mode_settings"][CAMPAIGN]["session-rules.duration"] == 2

    guest.stop()
    host.stop()
    cold = start("cold", 28977, mods)
    dest = card(cold, 0)
    dest.parent.mkdir(exist_ok=True, parents=True)
    dest.write_text(json.dumps(saved))
    for slot, broken, expected in [(3, "stat", "Invalid session data for mod session-rules"),
                                   (6, "wallet", "Invalid session data for mod session-rules"),
                                   (1, "version", "Incompatible save version for mod session-rules"),
                                   (2, "missing", "Enable the required mod unavailable-fixture")]:
        candidate = json.loads(json.dumps(saved))
        sections = candidate["session_mods"]
        if broken == "stat":
            sections["session-rules"]["modifiers"]["1"] = {"speed": -100}
        elif broken == "wallet":
            sections["session-rules"]["wallets"]["silver"]["team:1"]["held"] = -1
        elif broken == "version":
            sections["session-rules"]["version"] = "2"
        else:
            sections["unavailable-fixture"] = sections.pop("session-rules")
        card(cold, slot).write_text(json.dumps(candidate))
        assert _probe(cold, f"SessionLoad({slot})") == "false"
        status = _probe(cold, "SessionSaveStatus()")
        assert expected in status, (broken, status)
        assert not cold.bridge.status()["online"]["active"]
    assert _probe(cold, "SessionLoad(0)") == "true"
    cold.bridge.wait(lambda: cold.bridge.status()["online"]["lobby_waiting"] and get(cold) == data,
                     20, what="cold restore with custom state")
    assert balances(cold) == (11., 1.5)
    assert _probe(cold, f'SessionStatModifier({stat})') == "2"
    assert _probe(cold, 'LobbyGetModeSetting("session-rules.duration")') == "2"
    data["roster"].append("edited in restored lobby")
    assert set_data(cold, data)
    _code(cold, "LobbyStart();")
    _ready(cold, FIRST)
    assert get(cold, "level") == data
    assert balances(cold, "level") == (11., 1.5)
    cold.bridge.wait(lambda: rank(cold) == "2", 10, what="stat modifier restored on the same seat")
    assert not script_errors(cold), script_errors(cold)
    # Old offline cards always serialized stock module defaults, even if the
    # player never used either system. Test restoring one with both switched off.
    cold.stop()
    cold.start(reuse_profile=True)
    _code(cold, 'array<ModID>@ ids=GetModSids(); for(uint i=0;i<ids.length();++i){'
          'if(ModGetID(ids[i])=="og-online-scaling" || ModGetID(ids[i])=="og-online-progression")'
          'ModActivation(ids[i],false);} SaveModConfig();')
    cold.stop()
    cold.start(reuse_profile=True)
    assert _probe(cold, '!ModSessionFeature("scaling") && !ModSessionFeature("progression")') == "true"
    legacy = json.loads(json.dumps(saved))
    legacy["version"] = 1
    legacy.pop("session_mods")
    legacy["rules"].pop("mode_settings")
    legacy["rules"]["challenge"] = {"version": 2, "modes": {}}
    legacy["rules"]["match"]["difficulty_scaling"] = "false"
    legacy["progression"] = {"v": 2, "shop": 0, "attempt": 0, "open": False, "final": False,
                             "loop": False, "ms_left": -1, "ready": [], "xp_scales": [], "players": [], "teams": []}
    for number, key, value, required in [(3, "progression", 1, "og-online-progression"),
                                         (4, "challenge_round", 4, "og-online-scaling")]:
        used = json.loads(json.dumps(legacy))
        used["rules"]["challenge"]["modes"] = {CAMPAIGN: {key: value}}
        card(cold, number).write_text(json.dumps(used))
        assert _probe(cold, f"SessionLoad({number})") == "false"
        assert required in _probe(cold, "SessionSaveStatus()")
    card(cold, 5).write_text(json.dumps(legacy))
    assert _probe(cold, "SessionLoad(5)") == "true"
    cold.bridge.wait(lambda: cold.bridge.status()["online"]["lobby_waiting"], 20, what="legacy vanilla lobby")
    _code(cold, "LobbyStart();")
    _ready(cold, FIRST)
    assert not script_errors(cold), script_errors(cold)
    return {"passed": True, "metrics": {"wallets": True, "schema_mismatch": True, "late_join": True, "guest_read_only": True,
                                        "live_update": True, "save_version": 2, "cold_restore": True}, "notes": []}
