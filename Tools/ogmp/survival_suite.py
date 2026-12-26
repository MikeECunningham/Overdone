"""Team waves, saved runs, battery celebrations and the end-of-run scoreboard."""

import json
import math
import re
import shutil
import tempfile
import time
from pathlib import Path

from .bridge import BridgeError
from .campaign_scaling_suite import RENDER_KEYS
from .mode_settings_suite import ARENA_MAP, SANDBOX_MAP, _code, _probe
from .newcampaign_local_suite import _ready, _rows
from .scenarios import script_errors


def _resume(host, slot, *guests):
    # An unchanged party can go straight back into the match on Lichenthrope.
    # Mark the old level after capture so a slow teardown cannot pass as a load.
    _code(host, 'level.GetScriptParams().SetInt("pre_load_marker",1);'
          f'SessionLoad({slot});', "level", "level_specific")

    def loading():
        status = host.bridge.status()
        if status["online"]["lobby_waiting"] and not status["level_loaded"]:
            if any(not p.bridge.status()["online"]["lobby_waiting"] or p.bridge.status()["level_loaded"]
                   for p in guests):
                return False
            try:
                _code(host, "LobbyStart();")
            except BridgeError as err:
                # The automatic route can cross this state during teardown.
                if "no scriptable menu" in str(err):
                    return False
                raise
            return True
        return (status["level_loaded"] and not status["online"]["lobby_waiting"] and
                _probe(host, 'level.GetScriptParams().HasParam("pre_load_marker")', "level") == "false")

    host.bridge.wait(loading, 75, step=.15, what="saved party resumes or reopens its lobby")


def survival_waves(ctx):
    keys = {**RENDER_KEYS, "player_invincible": "true", "difficulty_scaling": "true", "campaign_weapon_scaling": "true"}
    host = ctx.instance("survival_director_host", width=640, height=360, keys={**keys, "mp_port": "29264"})
    guest = ctx.instance("survival_director_guest", width=640, height=360, keys={**keys, "mp_port": "29265"})
    wait = lambda fn, label: host.bridge.wait(fn, 50, step=.12, what=label)

    def script(text):
        return _code(host, text, "level", "level_specific")

    def state(peer=host):
        value = _probe(peer, 'SessionGetModData("og-online-survival")', "level")
        return json.loads(value)

    def enemies(peer=host):
        return [row for row in peer.bridge.state() if "survival_enemies" in row["teams"] and row["enabled"] and row["knocked_out"] == 0]

    def freeze():
        for row in enemies():
            _code(host, 'this_mo.static_char = true; this_mo.ReceiveScriptMessage("set_combat_allowed false");', row["id"])

    def kill(peer, avatar):
        _code(peer, "SetKnockedOut(_dead); Ragdoll(_RGDL_LIMP);", avatar)

    def all_spawned(number):
        snapshot = state()
        return (snapshot.get("launched") == number and snapshot.get("enemies", 0) > 0
                and len(enemies()) == snapshot["enemies"])

    def next_wave(number):
        script("due = the_time;")
        wait(lambda: all_spawned(number), f"wave {number} deploys its whole formation")
        freeze()

    def hud(peer):
        return _probe(peer, "status_text", "level", "level_specific")

    def countdown(peer):
        match = re.search(r"next wave in (\d+)s", hud(peer), re.IGNORECASE)
        return int(match.group(1)) if match else None

    def hear_countdown():
        prefix = "ohl survival countdown "
        peers = (host, guest)
        heard = {peer: [] for peer in peers}
        for peer in peers:
            peer.bridge.call("level_messages", prefix=prefix)
        script("due = the_time + 3.4f;")

        def collect():
            for peer in peers:
                heard[peer].extend(peer.bridge.call("level_messages", prefix=prefix)["messages"])
            return all(len(ticks) >= 3 for ticks in heard.values())

        wait(collect, "last three countdown cues reach both peers")
        for ticks in heard.values():
            assert ticks == [prefix + str(second) for second in (3, 2, 1)], ticks

    def unarmed_opening():
        for row in enemies():
            assert all(slot < 0 for slot in row["weapon_slots"][:4]), row
            assert any(kind in row["char_path"].lower() for kind in ("rat", "rabbit")), row
            params = f'ReadObjectFromID({row["id"]}).GetScriptParams()'
            assert _probe(host, f'{params}.HasParam("Wave Difficulty Weapons") && '
                          f'{params}.GetInt("Wave Difficulty Weapons") == 0', "level") == "true"

    def confirm_teams():
        team1 = next(row["avatar_id"] for row in _rows(host) if row["host"])
        team2 = next(row["avatar_id"] for row in _rows(host) if not row["host"])
        for row in enemies():
            owned = "lobby_team_2" in row["teams"]
            for target, allied in ((team1, not owned), (team2, owned)):
                assert _probe(host, f'ReadCharacterID({row["id"]}).OnSameTeam(ReadCharacterID({target}))', "level") == str(allied).lower()

    _code(host, 'LobbyBeginHost();')
    guest.bridge.call("connect", ip="127.0.0.1:29264")
    wait(lambda: len(_rows(host)) == 2, "guest joins")
    visitor = next(p["id"] for p in _rows(host) if not p["host"])
    _code(host, f'LobbySetSelection("survival","","{SANDBOX_MAP}",false);'
          f'LobbySetPlayerTeam({visitor},2);LobbySetModeSetting("progression",0);LobbySetModeSetting("survival_seed",7301);LobbyStart();')
    for peer in (host, guest):
        _ready(peer, SANDBOX_MAP)
    wait(lambda: len(enemies()) == 2, "first wave has an enemy for each team")
    freeze()
    confirm_teams()
    wait(lambda: len(enemies(guest)) == 2 and state(guest).get("launched") == 1, "guest sees both host-owned enemies")
    for peer, viewer_team in ((host, 1), (guest, 2)):
        for enemy in enemies(peer):
            neutral = f"lobby_team_{viewer_team}" in enemy["teams"]
            assert _probe(peer, f'IsNeutralWaveEnemy(ReadCharacterID({enemy["id"]}),{viewer_team})',
                          "level", "level_specific") == str(neutral).lower()
    def locator_count(peer):
        _code(peer, 'int count=0;for(uint i=0;i<neutral_markers.length();++i)'
                    'if(neutral_markers[i].locator)++count;level.SendMessage("locator_count "+count);',
              "level", "level_specific")
        return int(peer.bridge.call("level_messages", prefix="locator_count ")["messages"][-1].split()[-1])

    assert locator_count(guest) == 0
    script("ScoreFor(2).last_contact=the_time-46;Publish();")
    wait(lambda: locator_count(guest) == 1, "idle guest team sees its hostile raider")
    assert locator_count(host) == 0
    script("ScoreFor(2).last_contact=the_time;Publish();")
    wait(lambda: locator_count(guest) == 0, "renewed contact hides the locator")
    assert state()["wave_count"] == 1
    # Timed locators stay on the HUD at close range, beyond geometry draw
    # distance, and at the edge of the screen for an enemy behind the viewer.
    script('vec3 eye=camera.GetPos(), forward=camera.GetFacing(); vec2 near,far,behind;'
           'bool ok=ProjectToLocalScreen(1,eye+forward*2,8,near,false,true) && '
           'ProjectToLocalScreen(1,eye+forward*100000,8,far,false,true) && '
           'ProjectToLocalScreen(1,eye-forward*100000,8,behind,false,true);'
           'level.SendMessage("locator_projection "+(ok && abs(near.x-far.x)<2 && '
           'abs(near.y-far.y)<2 && abs(behind.y-8)<1));')
    assert host.bridge.call("level_messages", prefix="locator_projection ")["messages"] == ["locator_projection true"]
    assert _probe(host, "DirectorWaveBudget(1,1)==1 && DirectorWaveBudget(2,1)==1 && DirectorWaveBudget(2,2)==2"
                        " && DirectorWaveBudget(4,1,1)-DirectorWaveBudget(4,1,3)==2", "level","level_specific") == "true"
    assert _probe(host, "DirectorWaveBudget(11,4)==14 && DirectorCrowding(4,1)==255"
                        " && DirectorCrowding(4,2)==15 && DirectorCrowding(4,4)==3", "level", "level_specific") == "true"
    # The selected Scaling hook funds one shared shop. More teammates
    # change the grant without altering the seed or any purchase price.
    script('int extras=0; int mask=Online_SurvivalDirectorOptions(1,extras);'
           'int prices=0;array<string> categories={"ai","stats","armor","weapons","count","species"};'
           'for(uint k=0;k<categories.length();++k)prices|=LobbyGetModeSetting("challenge_"+categories[k])<<(3*k);'
           'int bonus=(LobbyGetModeSetting("challenge_party")*7*8+1)/2;'
           'bool same=Online_DifficultyScalingEnabled() && mask!=0, trained=false;'
           'for(int seed=1;seed<=8;++seed){JSON expected,actual;'
           'expected.getRoot()=DirectorStock(seed,20,3,DirectorWaveBudget(20,3,5)+extras+bonus,mask,prices);'
           'actual.getRoot()=DirectorWave(mod_id,seed,20,3,5,1,8);'
           'if(expected.writeString()!=actual.writeString())same=false;'
           'array<Raider@> group=Deployment(actual.getRoot(),1);'
           'for(uint i=0;i<group.length();++i)if(group[i].upgrades!=0)trained=true;}'
           'level.SendMessage("scaling_order "+same+" "+trained);')
    assert host.bridge.call("level_messages", prefix="scaling_order ")["messages"] == ["scaling_order true true"]
    # Exercise the actual director, including squads, equally matched teams,
    # the midgame price curve and waves larger than the old fixed-size buffer.
    script('array<int> batteries={1,2,3,4,8,16,34,40,80,150}; int errors=0, largest=0, joined=0; '
           'for(uint b=0;b<batteries.length();++b){int number=batteries[b];'
           'for(int rate=1;rate<=4;++rate){int previous=0;JSONValue row;row["prices"]["count"]=JSONValue(rate);int prices=DirectorPrices(row);'
           'for(int wave=1;wave<=WavesForBattery(number);++wave){'
           'int cost=DirectorWaveBudget(number,wave); if(cost<=previous)++errors; previous=cost;'
           'array<Raider@> a=Deployment(DirectorStock(8901,number,wave,cost,0,prices),1), z=Deployment(DirectorStock(8901,number,wave,cost,0,prices),2);'
           'int spent=0; if(a.length()!=z.length())++errors; largest=max(largest,a.length());'
           'for(uint j=0;j<a.length();++j){Raider@ r=a[j]; spent+=DirectorUnitPrice(r.kind,r.weapon)+DirectorCrowding(j,rate,number);'
           'if(r.squad>=0 && r.squad!=int(j)){spent+=DirectorEscortPrice; ++joined;'
           'if(j==0 || a[j-1].squad!=r.squad)++errors;}'
           'if(number<4 && (r.kind>2 || r.weapon>=0))++errors;'
           'if(z[j].kind!=r.kind || z[j].weapon!=r.weapon || z[j].squad!=r.squad)++errors;}'
           'if(spent>cost || cost-spent>DirectorCrowding(a.length(),rate,number))++errors;}}}'
           'if(largest<=20 || joined==0)++errors; level.SendMessage("test_budget " + errors);')
    assert host.bridge.call("level_messages", prefix="test_budget ")["messages"] == ["test_budget 0"]
    party_sizes = {}
    for members in (9, 12):
        script(f'int members={members}, low=2147483647, high=0, total=0;'
               'for(int seed=0;seed<64;++seed){int n=Deployment(DirectorWave(mod_id,seed,11,4,4,1,members),1).length();'
               'low=min(low,n);high=max(high,n);total+=n;}'
               'level.SendMessage("large_party "+low+" "+high+" "+total);')
        low, high, total = map(int, host.bridge.call("level_messages", prefix="large_party ")["messages"][-1].split()[1:])
        assert total > 64 * 4, (members, low, high, total)
        party_sizes[members] = dict(minimum=low, maximum=high, mean=total / 64)
    script('int total=0; for(int seed=0;seed<128;++seed){'
           'total+=Deployment(DirectorStock(seed,34,1+seed%6,-1,seed%3==0?0:127),1).length();}'
           'level.SendMessage("midgame_roster "+total);')
    assert host.bridge.call("level_messages", prefix="midgame_roster ")["messages"] == ["midgame_roster 1333"]
    # The armament purchase and the budget charged for it must use the same
    # one-, five- and nine-point thresholds in campaign and merged Survival.
    script('int errors=0; for(int points=0;points<=12;++points){'
           'int rank=points>=9?3:points>=5?2:points>=1?1:0; int64 plan=Online_BuyEnemyUpgrades(points,16,42);'
           'if(plan!=(rank<<16) || Online_EnemyUpgradeCost(plan)!=(rank==3?9:rank==2?5:rank))++errors;}'
           'level.SendMessage("armament_cost "+errors);')
    assert host.bridge.call("level_messages", prefix="armament_cost ")["messages"] == ["armament_cost 0"]
    script('for(int rank=2;rank<=3;++rank){bool found=false; int credits=rank==2?4:8;'
           'for(int seed=0;seed<256 && !found;++seed){array<Raider@> wave=Deployment(DirectorStock(seed,4,1,DirectorWaveBudget(4,1)+credits,16),1);'
           'found=wave.length()==1 && wave[0].kind==1 && wave[0].upgrades==(rank<<16);}'
           'level.SendMessage("armament_offer "+rank+" "+found);}')
    assert host.bridge.call("level_messages", prefix="armament_offer ")["messages"] == ["armament_offer 2 true", "armament_offer 3 true"]
    script('for(int seed=0;seed<24;++seed){array<Raider@> p=Deployment(DirectorStock(seed,2,1,1),1);'
           'level.SendMessage("test_draw " + p.length());}')
    sizes = set(host.bridge.call("level_messages", prefix="test_draw ")["messages"])
    assert sizes == {"test_draw 1"}, sizes  # Two rats cost three with the second-fighter surcharge.
    # At equal total spend the director can choose another fighter or train one.
    script('int failures=0; bool trained=false, pair=false; for(int seed=0;seed<100;++seed){'
           'array<Raider@> a=Deployment(DirectorStock(seed,2,1,4,4),1); int spend=0;'
           'for(uint j=0;j<a.length();++j){Raider@ r=a[j];'
           'spend+=DirectorUnitPrice(r.kind,r.weapon)+(1<<j)-1+Online_EnemyUpgradeCost(r.upgrades);'
           'if(r.weapon!=-1 || (r.upgrades & ~0xf00)!=0)++failures;}'
           'if(spend!=4)++failures; if(a.length()==1 && a[0].upgrades!=0)trained=true;'
           'if(a.length()==2)pair=true;}level.SendMessage("director_trade "+failures+" "+trained+" "+pair);')
    assert host.bridge.call("level_messages", prefix="director_trade")["messages"] == ["director_trade 0 true true"]
    for number, waves in ((3, 2), (4, 3), (7, 3), (8, 4), (15, 4), (16, 5), (32, 6), (64, 7)):
        assert _probe(host, f"WavesForBattery({number})", "level", "level_specific") == str(waves)
    for number in (1, 10, 19, 20, 75):
        growth = min(1.0, (number - 1) / 19.0)
        for axis, expected in (("x", 12 + 28 * growth), ("y", 20 + 44 * growth)):
            value = float(_probe(host, f"SpawnRadii({number}).{axis}", "level", "level_specific"))
            assert abs(value - expected) < 0.001, (number, axis, value, expected)

    # Sample actual grounded candidates before actors can move in from the ring.
    # This large hillside has traversable ground in both the opening and mature rings.
    anchor = host.bridge.me()["id"]
    for number, low, high in ((1, 12, 20), (20, 40, 64)):
        script(f'array<int> targets = {{{anchor}}}; vec3 center = ReadCharacterID({anchor}).position; '
               f'vec3 spot, rally; for(int i=0; i<8; ++i) if(SpawnSpot(targets, center, SpawnRadii({number}), 0, spot, rally, i)) '
               '{level.SendMessage("survival_ring " + sqrt(xz_distance_squared(spot, center)) + " " + '
               'distance(center, rally)); break;}')
        hits = host.bridge.call("level_messages", prefix="survival_ring")["messages"]
        assert hits, (number, "no reachable ground in the preferred ring")
        distance, search_distance = map(float, hits[-1].split()[1:])
        assert low <= distance <= high and search_distance >= 1.0, (number, distance, search_distance)
    unarmed_opening()
    cue = "ohl survival battery_complete"
    peers = (host, guest)
    for peer in peers:
        peer.bridge.call("level_messages", prefix=cue)
    opening_bodies = [row["id"] for row in enemies()]
    for body in opening_bodies:
        kill(host, body)
    for peer in peers:
        wait(lambda: peer.bridge.call("level_messages", prefix=cue)["messages"] == [cue],
             "battery win cue reaches each peer once")
    wait(lambda: all(state(peer).get("phase") == 4 for peer in peers), "win camera on host and guest")
    wait(lambda: state().get("phase") == 2, "first battery enters its break after the camera")
    def opening_body_exists(body):
        return _probe(host, f'MovementObjectExists({body}) && ReadObjectFromID({body}).GetScriptParams().HasParam("Survival Corpse Battery") && '
                            f'ReadObjectFromID({body}).GetScriptParams().GetInt("Survival Corpse Battery")==1', "level") == "true"
    assert all(opening_body_exists(body) for body in opening_bodies)
    hear_countdown()
    wait(lambda: state().get("battery") == 2 and state()["phase"] == 0, "second battery prepares")
    next_wave(1)
    unarmed_opening()
    for peer in (host, guest):
        wait(lambda: (countdown(peer) or 0) > 1, "next-wave timer visible")
    initial = [countdown(peer) for peer in (host, guest)]
    wait(lambda: all(0 < (countdown(peer) or 99) < first for peer, first in zip((host, guest), initial)),
         "next-wave countdown decreases on host and guest while both enemies live")
    hear_countdown()
    wait(lambda: all_spawned(2), "next wave arrives after its third cue")
    freeze()
    confirm_teams()
    for peer in (host, guest):
        wait(lambda: "2/2" in hud(peer) and countdown(peer) is None, "last wave hides next-wave timer")
    card = Path(host.writedir, "Data/SessionSaves/slot1.json")
    script("SessionSave(1);")
    wait(card.is_file, "manual save in two overlapping waves")
    record = json.loads(card.read_text())
    saved = record["session_mods"]["og-online-survival"]["data"]
    counts = [len(w["remaining"]) for w in saved["waves"]]
    assert len(counts) == 2 and all(n >= 2 for n in counts) and saved["phase"] == 1, saved
    assert [score["peak_members"] for score in saved["scores"]] == [1, 1]
    # Both the squad slot and the high word of training ranks are saved.
    assert all(len(raider) == 7 for w in saved["waves"] for raider in w["remaining"]), saved
    team_one_count = sum(counts) // 2

    # An earlier release could already have two waves alive in its first battery.
    saved["battery"] = 1
    saved["wave_count"] = 3
    saved["wait"] = 20
    saved.pop("scores", None)
    # Advance one genuinely old wave alongside a persisted seeded wave.
    for raider in saved["waves"][0]["remaining"]:
        del raider[2:]
    card.write_text(json.dumps(record))
    manual_save = card.read_bytes()

    # Down the owner on the owner's machine. Team 1's enemies remain alive.
    kill(guest, guest.bridge.me()["id"])
    wait(lambda: state().get("eliminated") == [2] and len(enemies()) == team_one_count, "defeated team's two groups despawn")
    wait(lambda: len(enemies(guest)) == team_one_count, "despawn replicated to guest")
    assert all("lobby_team_2" in row["teams"] for row in enemies())
    for row in enemies():
        kill(host, row["id"])
    wait(lambda: state().get("phase") == 2, "battery clears only after surviving team clears its waves")
    assert state()["enemies"] == 0
    wait(lambda: not any(opening_body_exists(body) for body in opening_bodies), "first battery corpses retire after the second")
    wait(lambda: state().get("revive_after_shop") is False, "team revivals finish before reassigning the survivor")
    owner = next(p["id"] for p in _rows(host) if p["host"])
    assert _probe(host, f"LobbySetPlayerTeam({owner},2)", "level") == "true"
    time.sleep(1)
    assert state()["battery"] == 2 and state()["phase"] == 2, "reassigning the sole survivor ended the break"
    assert _probe(host, f"LobbySetPlayerTeam({owner},1)", "level") == "true"
    script("due = the_time;")
    wait(lambda: state().get("battery") == 3, "surviving team advances to the third battery")

    wait(lambda: all_spawned(1), "third battery deploys for the surviving team")
    assert guest.bridge.me()["knocked_out"] != 0 and state()["eliminated"] == [2]
    assert all("lobby_team_2" in row["teams"] for row in enemies())
    freeze()
    unarmed_opening()
    next_wave(2)
    unarmed_opening()

    _resume(host, 1, guest)
    for peer in (host, guest):
        _ready(peer, SANDBOX_MAP)
    wait(lambda: all_spawned(2), "restored both surviving waves and targets")
    freeze()
    confirm_teams()
    assert state()["wave_count"] == 3
    restored_waves = state()["waves"]
    assert restored_waves[1]["remaining"] == saved["waves"][1]["remaining"]
    assert all(len(fighter) == 7 for fighter in restored_waves[0]["remaining"])
    next_wave(3)
    after_first_wave = len(enemies()) - counts[0]
    for row in enemies():
        params = f'ReadObjectFromID({row["id"]}).GetScriptParams()'
        if _probe(host, f'{params}.GetInt("Survival Wave")', "level") == "1":
            kill(host, row["id"])
    wait(lambda: len(enemies()) == after_first_wave, "both teams clear an overlapping saved wave")
    kill(guest, guest.bridge.me()["id"])
    wait(lambda: state().get("eliminated") == [2] and len(enemies()) == after_first_wave // 2,
         "the defeated guest's remaining enemies despawn while the host plays")
    remaining = {r["common_id"] for r in enemies()}
    kill(host, host.bridge.me()["id"])
    wait(lambda: all(state(peer).get("phase") == 3 for peer in peers), "last team falls on both peers")
    for peer in peers:
        assert {r["common_id"] for r in enemies(peer)} == remaining, "opponents disappeared on the last knockout"
    wait(lambda: all(state(peer).get("phase") == 5 for peer in peers), "both peers reach the final scoreboard")
    for peer in peers:
        wait(lambda: bool(_probe(peer, "score_text", "level", "level_specific")), "visible results")
    score = state()["scores"]
    assert state(guest)["scores"] == score
    assert {r["team"] for r in score} == {1, 2}
    assert all(r["waves"] >= 1 and r["kills"] >= 1 for r in score), score
    ctx.shot(guest, "survival_results")
    guest.bridge.call("pointer", x=250, y=170, buttons=4)
    guest.bridge.call("pointer", x=250, y=170, buttons=0)
    # Advancing the old timeout or a guest clicking must leave the host in control.
    script("due = the_time - 60;")
    time.sleep(.5)
    assert state()["phase"] == 5
    host.bridge.call("pointer", x=250, y=170, buttons=4)
    host.bridge.call("pointer", x=250, y=170, buttons=0)
    wait(lambda: all(p.bridge.status()["online"]["lobby_waiting"] and not p.bridge.status()["level_loaded"]
                     for p in peers), "game over returns the intact party to its lobby")
    assert card.read_bytes() == manual_save
    assert len(_rows(host)) == len(_rows(guest)) == 2

    # Magma Arena supplies spawn markers rather than an authored player.
    # Its first marker has a roof directly above the playing floor.
    _code(host, f'LobbySetSelection("survival","","{ARENA_MAP}",false); LobbyStart();')
    for peer in (host, guest):
        _ready(peer, ARENA_MAP)
    wait(lambda: len(enemies()) == len(enemies(guest)) == 2, "marker-only map creates a roster and two teams of enemies")
    script('array<int>@ markers=GetObjectIDsType(_placeholder_object); for(uint i=0;i<markers.length();++i){'
           'Object@ marker=ReadObjectFromID(markers[i]); ScriptParams@ p=marker.GetScriptParams();'
           'if(p.HasParam("Name") && p.GetString("Name")=="arena_spawn"){'
           'level.SendMessage("survival_marker "+distance(home,marker.GetTranslation()));break;}}')
    marker = host.bridge.call("level_messages", prefix="survival_marker")["messages"][-1]
    assert float(marker.split()[-1]) < 3, marker

    # Battery two spends one point per formation on its extra wave. Losing
    # the guest before the finale preserves the original two-person budget.
    assert _probe(host, f"LobbySetPlayerTeam({visitor},1)", "level") == "true"
    wait(lambda: state().get("eliminated") == [2], "guest joins the host's team")
    for row in enemies():
        kill(host, row["id"])
    wait(lambda: state().get("phase") == 2, "team clears the opener")
    script("due = the_time;")
    wait(lambda: state().get("battery") == 2 and state().get("launched") == 1, "two-person formation")
    assert next(score for score in state()["scores"] if score["team"] == 1)["peak_members"] == 2
    kill(guest, guest.bridge.me()["id"])
    wait(lambda: _probe(host, "int(Members(GetPlayerStates(),1,true).length())", "level", "level_specific") == "1",
         "host sees the guest fall")
    script("due = the_time;")
    wait(lambda: state().get("launched") == 2, "finale launches for the survivor")
    final_wave = next(w for w in state()["waves"] if w["number"] == 2)
    script('int credits; Online_SurvivalDirectorOptions(1,credits);level.SendMessage("director_credits "+credits);')
    credits = int(host.bridge.call("level_messages", prefix="director_credits")["messages"][-1].split()[-1])
    # One tier field per category. The party grant never discounts a purchase.
    quote = sum(2 << (3 * i) for i in range(6))
    spend = sum((1 if r[2] == 1 else 2) + ((1 << i) - 1) +
                int(_probe(host, f"Online_EnemyUpgradeCost({r[4]} | (int64({r[6]}) << 32), {quote})", "level"))
                for i, r in enumerate(final_wave["remaining"]))
    assert spend == 4 + credits, (spend, credits, final_wave)
    for peer in (host, guest):
        assert not script_errors(peer), (peer.name, script_errors(peer))
    return {"passed": True, "metrics": {"teams": 2, "battery_11_finale_by_party_size": party_sizes, "overlapping_waves_restored": 2,
            "other_team_despawns": 2, "enforced_break": True, "game_over_returns_to_lobby": True, "marker_only_map": ARENA_MAP}}


def survival_team_clocks(ctx):
    """Staggered teams keep their deadlines and committed orders across roster changes and a save."""
    host = ctx.instance("team_clocks", keys={**RENDER_KEYS, "mp_port":"29284","player_invincible":"true","difficulty_scaling":"true"})
    _code(host, 'LobbyBeginHost();LobbyAddBot();')
    bot = next(row["id"] for row in _rows(host) if row["bot"])
    _code(host, f'LobbySetSelection("survival","","{SANDBOX_MAP}",false);LobbySetPlayerTeam({bot},2);'
                'LobbySetModeSetting("progression",0);LobbySetModeSetting("survival_seed",7301);LobbyStart();')
    _ready(host,SANDBOX_MAP)

    def run(code):
        _code(host, code, "level", "level_specific")

    def probe(expr):
        return _probe(host, expr, "level", "level_specific")

    def wait(expr):
        host.bridge.wait(lambda: probe(expr) == "true", 35, what=expr)

    wait("host_ready && teams.length()==2")
    # Replace the opening forecast explicitly for this synthetic battery.
    # Set up before deployment and choose a seed that actually buys extra bodies.
    run('battery=2;StartBattery(GetPlayerStates());due=the_time+60;'
        'while(!forecasts.isEmpty())DiscardForecast(0);'
        'ScoreFor(2).peak_members=5;'
        'for(int seed=1;seed<200;++seed){if(DirectorWave(mod_id,seed,2,1,2,2,5).size()>DirectorWave(mod_id,seed,2,1,2,1,1).size()){'
        'LobbySetModeSetting("survival_seed",seed);break;}}PlanNextWave(GetPlayerStates());')
    wait("forecasts.length()==2 && forecasts[0].jobs==0 && forecasts[1].jobs==0")
    assert probe("forecasts[0].last_stage!=forecasts[1].last_stage") == "true"
    parked = int(probe("Formation(2,1,2,5).fighters[0].staged_actor"))
    assert parked >= 0
    assert int(probe("Formation(2,1,2,11).fighters[0].staged_actor")) == parked
    assert probe("Formation(2,1,2,11).members==5") == "true"
    run("due=the_time;")
    wait("ScoreFor(1).launched==1 && ScoreFor(2).launched==1")
    delay = float(probe("ScoreFor(2).delay"))
    assert delay >= 3, delay
    # Both teams already made their next purchases even though neither is due.
    assert probe("forecasts.length()==2 && forecasts[0].wave==2 && forecasts[1].wave==2") == "true"
    run("ScoreFor(2).peak_members=11;")
    # Advance both clocks together; only the smaller team's second wave is due.
    run('due=the_time;Fight(GetPlayerStates());')
    wait("ScoreFor(1).launched==2 && ScoreFor(2).launched==1")
    run("due=the_time+16;Publish();SessionSave(3);")
    card = Path(host.writedir, "Data/SessionSaves/slot3.json")
    host.bridge.wait(card.exists, 10, what="staggered wave save")
    saved = json.loads(card.read_text())["session_mods"]["og-online-survival"]["data"]
    assert {r["team"]:r["launched"] for r in saved["scores"]} == {1:2,2:1}
    order, = saved["pending"]
    assert (order["team"], order["wave"], order["members"]) == (2, 2, 5), order
    _resume(host, 3)
    _ready(host,SANDBOX_MAP)
    wait("host_ready && phase==fighting && ScoreFor(1).launched==2 && ScoreFor(2).launched==1")
    assert probe("forecasts.length()==1 && forecasts[0].members==5 && ScoreFor(2).peak_members==11") == "true"
    assert 0 < float(probe("due-the_time")) <= 16
    run("due=the_time;Fight(GetPlayerStates());")
    wait("ScoreFor(2).launched==2")
    assert probe("waves[waves.length()-1].teams.length()==2") == "true"
    run("Publish();")
    active = json.loads(_probe(host, 'SessionGetModData("og-online-survival")', "level", "level_specific"))
    final = next(w for w in active["waves"] if w["number"] == 2)
    assert [[r[2],r[3],r[5],r[4],r[6]] for r in final["remaining"] if r[0] == 2] == order["orders"]
    assert not script_errors(host), script_errors(host)
    return {"passed":True,"metrics":{"team_countdown_difference_seconds":delay}}


def equipment_cleanup(ctx):
    """Removing a fighter cannot reset a discarded or reclaimed weapon."""
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(__file__).resolve().parents[2] / "test"
        mod = Path(tmp, "session-rules")
        shutil.copytree(root / "mods/session-rules", mod)
        scripts = mod / "Data/Scripts"
        scripts.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(root / "equipment/cleanup.as", scripts / "cleanup.as")
        xml = mod / "mod.xml"
        hook = "<LevelHookFile>Data/Scripts/cleanup.as</LevelHookFile>"
        xml.write_text(xml.read_text().replace("</Mod>", hook + "</Mod>"))
        host = ctx.instance("equipment_cleanup", mods=[str(mod)], keys={
            **RENDER_KEYS, "mp_port": "29285", "player_invincible": "true"})
    _code(host, f'LobbyBeginHost();LobbySetSelection("survival","","{SANDBOX_MAP}",false);LobbyStart();')
    _ready(host, SANDBOX_MAP)
    host.bridge.wait(lambda: "Equipment survived cleanup" in host.log(), 12, what="weapon cleanup")
    assert "Equipment original loadout" in host.log() and "Equipment changed hands" in host.log()
    assert not script_errors(host)
    return "Dropped and reclaimed knives kept their positions and owners"


def survival_preload(ctx):
    """A declared mod actor can precompile without running its script before spawn."""
    with tempfile.TemporaryDirectory() as tmp:
        mod = Path(tmp, "session-rules")
        shutil.copytree(Path(__file__).resolve().parents[2] / "test/mods/session-rules", mod)
        scripts = mod / "Data/Scripts"
        scripts.mkdir(parents=True, exist_ok=True)
        actors = mod / "Data/Objects"
        actors.mkdir(parents=True, exist_ok=True)
        xml = mod / "mod.xml"
        hook = "<LevelHookFile>Data/Scripts/preload_probe.as</LevelHookFile>"
        xml.write_text(xml.read_text().replace("</Mod>", hook + "</Mod>"))
        (actors / "queue_probe.xml").write_text(
            '<Actor><Character>Data/Characters/rat.xml</Character>'
            '<ControlScript>queue_probe.as</ControlScript></Actor>')
        (scripts / "preload_probe.as").write_text(
            'void Init(string name) {\n'
            '    PreloadActorAssets("Data/Objects/queue_probe.xml");\n'
            '    PreloadActorAssets("Data/Objects/queue_probe.xml");\n'
            '    PreloadActorAssets("Data/Objects/missing_probe.xml");\n'
            '}\n')
        (scripts / "queue_probe.as").write_text(
            '#include "enemycontrol.as"\n'
            'int StampProbe() { Log(info, "Wave probe initialized"); return 1; }\n'
            'int custom_spawn_probe = StampProbe();\n')
        host = ctx.instance("survival_preload", mods=[str(mod)], keys={
            **RENDER_KEYS, "mp_port": "29285", "player_invincible": "true"})
    _code(host, f'LobbyBeginHost();LobbySetSelection("survival","","{SANDBOX_MAP}",false);LobbyStart();')
    _ready(host, SANDBOX_MAP)
    assert "Wave probe initialized" not in host.log()
    create = 'int id=CreateObject("Data/Objects/queue_probe.xml",true);ReadObjectFromID(id).SetEnabled(false);'
    for n in range(2):
        _code(host, create + f'level.GetScriptParams().SetInt("probe{n}",id);', "level")
    first, second = ('ReadCharacterID(level.GetScriptParams().GetInt("probe%d"))' % n for n in range(2))
    _code(host, first + '.SetIntVar("custom_spawn_probe",9);', "level")
    for actor, value in [(first, "9"), (second, "1")]:
        assert _probe(host, actor + '.GetIntVar("custom_spawn_probe")', "level") == value
    host.bridge.wait(lambda: host.log().count("Wave probe initialized") == 2, 12,
                     what="one initializer per new actor")
    assert not script_errors(host)
    return "Two private actor scripts, globals initialized once each"


def survival_formation(ctx):
    """Drive an actual priced wave past the former limit, then reload it on both peers."""
    keys = {**RENDER_KEYS, "player_invincible": "true", "difficulty_scaling": "true",
            "campaign_weapon_scaling": "true"}
    host = ctx.instance("formation_host", width=640, height=360, keys={**keys, "mp_port": "29286"})
    guest = ctx.instance("formation_guest", width=640, height=360, keys={**keys, "mp_port": "29287"})
    peers = host, guest

    def wait(predicate, what):
        return host.bridge.wait(predicate, 160, step=.2, what=what)

    def director(code):
        _code(host, code, "level", "level_specific")

    def ready():
        _ready(host, SANDBOX_MAP)
        wait(lambda: _probe(host, "host_ready", "level", "level_specific") == "true", "director ready")

    def live(peer):
        return [row for row in peer.bridge.state() if "survival_enemies" in row["teams"]
                and row["enabled"] and row["knocked_out"] == 0]

    def deployed(count):
        # Immobilize the fighters as they appear, before the first ones can
        # reach a player. Do not force placements or change the spawn budget.
        director("for(uint i=0;i<waves[0].remaining.length();++i){"
                 "int id=waves[0].remaining[i].id; if(Up(id)) ReadCharacterID(id).static_char=true;}")
        return all(len(live(peer)) == count for peer in peers)

    def save(slot):
        director(f"Publish();SessionSave({slot});")
        card = Path(host.writedir, f"Data/SessionSaves/slot{slot}.json")
        wait(card.is_file, "wave save")
        wave = json.loads(card.read_text())["session_mods"]["og-online-survival"]["data"]["waves"][0]
        assert len(wave["remaining"]) == len(wave["patrol"]) == count
        assert len({r[1] for r in wave["remaining"]}) == count
        return wave["remaining"]

    _code(host, "LobbyBeginHost();")
    guest.bridge.call("connect", ip="127.0.0.1:29286")
    wait(lambda: len(_rows(host)) == 2, "second member")
    visitor = next(p["id"] for p in _rows(host) if not p["host"])
    _code(host, f'LobbySetSelection("survival","","{SANDBOX_MAP}",false);'
          f'LobbySetPlayerTeam({visitor},1);LobbySetModeSetting("survival_seed",1204377605);LobbyStart();')
    ready()
    director("battery=400;StartBattery(GetPlayerStates());wave_count=1;due=the_time+4;")
    _ready(guest, SANDBOX_MAP)
    wait(lambda: _probe(host, "launched", "level", "level_specific") == "1", "large wave launch")
    count = int(_probe(host, "waves[0].remaining.length()", "level", "level_specific"))
    assert count > 20, count
    wait(lambda: deployed(count), "entire formation visible to the guest")
    formation = save(1)
    squads = {r[5] for r in formation if len(r) > 5 and r[5] >= 0}
    assert squads
    _resume(host, 1, guest)
    ready()
    _ready(guest, SANDBOX_MAP)
    wait(lambda: deployed(count), "restored formation visible to the guest")
    assert save(2) == formation
    for peer in peers:
        assert not script_errors(peer), script_errors(peer)
    return {"passed": True, "metrics": {"fighters": count, "squads": len(squads),
                                        "remote_save_roundtrip": True}, "notes": []}


def survival_orders(ctx):
    """Isolate patrol and escort behavior from the random cost of a wolf and two escorts."""
    host = ctx.instance("survival_orders", width=640, height=360, keys={
        **RENDER_KEYS, "mp_port": "29143", "player_invincible": "true",
        "difficulty_scaling": "true", "campaign_weapon_scaling": "true"})
    b = host.bridge

    def script(source):
        _code(host, source, "level", "level_specific")

    def probe(expression):
        return _probe(host, expression, "level", "level_specific")

    def wait(predicate, what, timeout=40):
        return b.wait(predicate, timeout, step=.12, what=what)

    def enemies():
        return [row for row in b.state() if "survival_enemies" in row["teams"] and
                row["enabled"] and row["knocked_out"] == 0]

    _code(host, f'LobbyBeginHost();LobbySetSelection("survival","","{SANDBOX_MAP}",false);'
          'LobbySetModeSetting("survival_seed",1204377605);LobbyStart();')
    _ready(host, SANDBOX_MAP)
    hero = b.me()["id"]
    # Exercise the same incremental deployment and brain updates as a budgeted wave.
    script('''battery=34; StartBattery(GetPlayerStates()); wave_count=1;
        int t = teams[0]; ScoreFor(t).launched=launched=1; phase=fighting; due=the_time+300;
        Wave w; w.number=1; w.teams.insertLast(t);
        for(int i=0;i<7;++i) {
            Raider r; r.team=t; r.slot=i;
            r.kind=i==0?5:0; r.upgrades=i==0?2:0;
            r.squad=i>=4?4:-1;
            w.remaining.insertLast(r);
        }
        waves.insertLast(w);
        Publish();''')
    wait(lambda: len(enemies()) == 7, 'all raiders deploy')
    script('''for(uint i=0; i<waves[0].remaining.length(); ++i) {
            Raider@ r=waves[0].remaining[i];
            MovementObject@ m=ReadCharacterID(r.id);
            m.Execute("always_unaware=true;chase_allowed=false;combat_allowed=false;next_vision_check_time=time+100;listening=false;");
            level.SendMessage("spawned " + r.slot + " " + r.id + " " + m.GetIntVar("escort_id") + " " + m.GetIntVar("ko_shield") + " " + m.position.x + " " + m.position.y + " " + m.position.z);
        }''')
    rows = [line.split() for line in b.call("level_messages", prefix="spawned ")["messages"]]
    assert len(rows) == 7 and int(rows[0][4]) == 5, rows
    leader = int(rows[6][2])
    assert all(int(rows[slot][3]) == leader for slot in (4, 5)), rows
    initial = [tuple(map(float, row[5:])) for row in rows]
    spans = [math.dist(pos, initial[6]) for pos in initial[4:6]]
    assert all(.8 < span < 10 for span in spans), spans
    assert all(math.dist(initial[i], initial[j]) > 3 for i in range(4) for j in range(i + 1, 7)), initial
    assert all(pos[1] > b.me()["pos"][1] - 7 for pos in initial), initial

    def sweep(age):
        # Advance the search clock, without forcing the destination or AI response.
        script(f'''Raider@ r=waves[0].remaining[1];r.next_order=0;r.search_elapsed={age};r.deployed_at=the_time;
            MovementObject@ mo=ReadCharacterID(r.id);
            mo.Execute("SetGoal(_patrol);investigate_target_id=-1;survival_patrol_idle=true;");
            for(int n=0;n<8 && !mo.GetBoolVar("survival_patrol_pending");++n) {{
                r.next_order=0; Patrol(waves[0],r,mo,GetPlayerStates());
            }}
            vec3 where(mo.GetFloatVar("survival_patrol_x"),mo.GetFloatVar("survival_patrol_y"),mo.GetFloatVar("survival_patrol_z"));
            float gap=sqrt(xz_distance_squared(where,ReadCharacterID({hero}).position));
            level.SendMessage("sweep " + mo.GetBoolVar("survival_patrol_pending")+" "+r.patrol+" "+gap+" "+SearchSpread(r.search_elapsed));''')
        result = b.call("level_messages", prefix="sweep ")["messages"][-1]
        _, pending, number, gap, spread = result.split()
        assert pending == "true", result
        wait(lambda: probe('!ReadCharacterID(waves[0].remaining[1].id).GetBoolVar("survival_patrol_pending")')
             == "true", "brain consumed search order")
        return int(number), float(gap), float(spread)

    first = sweep(0)
    last = sweep(75)
    assert first[0] < last[0] and first[1] > last[1] and last[1] <= last[2] + 1.0, (first, last)
    _code(host, "SetKnockedOut(_dead);Ragdoll(_RGDL_LIMP);", leader)
    successor = int(rows[5][2])
    wait(lambda: _probe(host, f"goal==_escort && escort_id=={successor}", int(rows[4][2])) == "true",
         "promoted living squadmate after leader death", 25)
    assert not script_errors(host), script_errors(host)
    return {"passed": True, "metrics": {"squad_spacing": spans, "patrol_gaps": [first[1], last[1]],
                                        "wolf_shields": int(rows[0][4])}, "notes": []}


def survival_perches(ctx):
    """Test the actual landing positions before a whole wave can start to run."""
    level = "Data/Levels/starters/scrubby_hills.xml"
    host = ctx.instance("survival_perches", width=800, height=450, keys={
        **RENDER_KEYS, "mp_port": "29217", "player_invincible": "true"})
    b = host.bridge
    _code(host, f'LobbyBeginHost();LobbySetSelection("survival","","{level}",false);'
          'LobbySetModeSetting("survival_seed",1204377605);LobbyStart();')
    _ready(host, level)
    hero = b.me()["id"]

    # The upper block is too small to deploy on at all. Even after several
    # full retries the ground far below the spires must remain out of bounds.
    _code(host, f'''vec3 top(-110,166.94,-79); array<int> targets={{{hero}}};
        Online_PlaceAvatar({hero},top,vec3(0,0,1)); ReadCharacterID({hero}).position=top;
        due=the_time+300;
        for(int n=0;n<24;++n) {{
            vec3 at,rally;
            if(SpawnSpot(targets,top,SpawnRadii(34),n,at,rally,1234+n))
                level.SendMessage("high_spot "+sqrt(xz_distance_squared(at,top))+" "+(top.y-at.y));
        }}''', "level", "level_specific")
    high = [tuple(map(float, msg.split()[1:])) for msg in
            b.call("level_messages", prefix="high_spot ")["messages"]]
    assert any(drop > 12 for _, drop in high), high
    assert all(10 <= dist <= 64 and abs(drop) <= 28 for dist, drop in high), high

    # The adjacent lower landing is a short climb. Include it in a real
    # deployment, then let the unmodified guard minds approach the player.
    center = (-104, 149.79, -73)
    _code(host, f'''vec3 center=vec3{center}; array<int> targets={{{hero}}};
        Online_PlaceAvatar({hero},center,vec3(0,0,1)); ReadCharacterID({hero}).position=center;
        battery=34; StartBattery(GetPlayerStates()); wave_count=1; int t=teams[0];
        ScoreFor(t).launched=launched=1; phase=fighting; due=the_time+300;
        Wave w; w.number=1; w.teams.insertLast(t);
        for(int i=0;i<8;++i) {{
            Raider r; r.slot=i; r.team=t; r.kind=0;
            for(int j=0;j<24;++j) {{
                r.spawn_attempt=j;
                if(Spawn(r,1,targets,{{t}})) break;
            }}
            if(r.id<0) continue;
            vec3 p=ReadCharacterID(r.id).position;
            level.SendMessage("on_perch "+r.id+" "+p.x+" "+p.y+" "+p.z);
            w.remaining.insertLast(r);
        }}
        waves.insertLast(w); Publish();''', "level", "level_specific")
    points = {int(row[1]): tuple(map(float, row[2:])) for row in
              (msg.split() for msg in b.call("level_messages", prefix="on_perch ")["messages"])}
    assert len(points) == 8, points
    radius = min(math.hypot(x - center[0], z - center[2]) for x, _, z in points.values())
    spacing = min(math.dist(p, q) for i, p in points.items() for j, q in points.items() if j > i)
    assert radius >= 9.99 and spacing >= 2.99, points
    climbing = {actor for actor, p in points.items() if p[1] < center[1] - 4}
    assert climbing, points
    b.wait(lambda: any(c["id"] in climbing and math.dist(c["pos"], center) < 8 and
                       abs(c["pos"][1] - center[1]) < 1 for c in b.state()),
           22, step=.1, what="raider reaches upper landing")
    return {"passed": True, "metrics": {"min_radius": radius, "min_spacing": spacing,
                                        "lower_starts": len(climbing), "upper_probes": len(high)}, "notes": []}


def survival_locator(ctx):
    """A last defender can find a lost enemy using only the timed team reveal."""
    host = ctx.instance("survival_locator", width=640, height=360, keys={**RENDER_KEYS, "mp_port": "29144"})
    bridge = host.bridge
    _code(host, f'LobbyBeginHost();LobbySetSelection("survival","","{SANDBOX_MAP}",false);'
          'LobbySetModeSetting("survival_seed",1204377605);LobbyAddBot();LobbyStart();')
    _ready(host, SANDBOX_MAP)
    bot = next(p["avatar_id"] for p in _rows(host) if p["bot"])
    hero = bridge.me()["id"]
    _code(host, "next_vision_check_time=time+120;listening=false;", bot)
    _code(host, "SetKnockedOut(_dead);Ragdoll(_RGDL_LIMP);", hero)
    bridge.wait(lambda: _probe(host, "lobby_escort_player_id", bot) == "-1", 10, what="bot left alone")
    raiders = bridge.wait(lambda: [r for r in bridge.state() if "survival_enemies" in r["teams"] and
                                   r["enabled"] and not r["knocked_out"]], 25, what="wave arrival")
    raider = raiders[0]["id"]
    _code(host, "combat_allowed=false;chase_allowed=false;listening=false;hostile=false;", raider)
    _code(host, f"""MovementObject@ b=ReadCharacterID({bot});
        vec3 loc, pt; bool ok=false;
        for(int i=0;i<20&&!ok;i++)ok=SpawnSpot({{{bot}}},b.position,vec2(42,64),0,loc,pt,i);
        if(ok)Online_PlaceAvatar({raider},loc,vec3(0,0,1));
        level.SendMessage("gap "+ok+" "+distance(loc,b.position));""", "level", "level_specific")
    _, success, gap = bridge.call("level_messages", prefix="gap ")["messages"][-1].split()
    assert success == "true" and float(gap) >= 42, gap
    assert _probe(host, f"Online_HasSeen({bot},{raider})", bot) == "false"
    _code(host, "ScoreFor(1).last_contact=the_time-46;Publish();", "level", "level_specific")
    _code(host, "next_vision_check_time=time;", bot)
    bridge.wait(lambda: _probe(host, f"chase_target_id=={raider} && Online_HasSeen({bot},{raider}) && "
                              f"situation.KnowsAbout({raider}) && goal==_attack", bot) == "true",
                12, what="last defender pursues the distant marked raider")
    _code(host, "ScoreFor(1).last_contact=the_time;Publish();", "level", "level_specific")
    bridge.wait(lambda: _probe(host, "survival_search_team", bot) == "-1", 12, what="contact ends reveal")
    assert not script_errors(host), script_errors(host)
    return {"passed": True, "metrics": {"reveal_distance": float(gap)}, "notes": []}
