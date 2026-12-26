"""Survivors integration using a real host, remote player and the running director."""

import json
import math
from pathlib import Path

from .campaign_scaling_suite import RENDER_KEYS
from .mode_settings_suite import SANDBOX_MAP, _code, _probe, _resume
from .newcampaign_local_suite import _ready, _rows
from .scenarios import script_errors


def _total_xp(view, participants=1):
    levels = view["level"] - 1
    return view["level_xp"] + participants * 10 * levels * (levels + 1)


def survivors_opening(ctx):
    """The first real defeat pays for a choice even without any damage credit."""
    host = ctx.instance("first_defeat", width=848, height=477, keys={
        **RENDER_KEYS, "player_invincible": "true", "mp_port": "29761", "difficulty_scaling": "false"})
    _code(host, f'LobbyBeginHost();LobbySetSelection("survival","","{SANDBOX_MAP}",false);')
    assert _probe(host, 'LobbyApplyVariant("Wolfire Survivors")') == "true"
    _code(host, 'LobbySetModeSetting("survival_seed",6102);LobbySetModeSetting("progression_gain_damage",0);LobbyStart();')
    _ready(host, SANDBOX_MAP)

    def survival(expr):
        return _probe(host, expr, "level", "level_specific")

    host.bridge.wait(lambda: survival("host_ready && phase==fighting && continuous && waves.length()>0 && "
                                     "waves[0].remaining.length()>0 && waves[0].remaining[0].id>=0 && "
                                     "NextArrival(1) !is null") == "true", 60, what="first fighter")
    seat = _rows(host)[0]

    def view():
        return host.bridge.call("progression", actor=seat["id"])["view"]

    assert view()["level_target"] == 20 and _total_xp(view()) == 0
    assert survival("NextArrival(1).delay_ms==20000 && ScoreFor(1).next_mob-the_time>15.f") == "true"
    assert survival("waves[0].remaining[0].spent") == "1"
    foe = int(survival("waves[0].remaining[0].id"))
    _code(host, f'attacked_by_id={seat["avatar_id"]};SetKnockedOut(_unconscious);SetKnockedOut(_dead);Ragdoll(_RGDL_LIMP);', foe)
    host.bridge.wait(lambda: view()["reward_pending"], 20, what="first level on a single defeat")
    result = view()
    assert result["level"] == 2 and result["level_xp"] == 0 and result["level_target"] == 40, result
    assert len(result["reward_cards"]) == 2 and result["level_queue"] == 0
    assert not script_errors(host), script_errors(host)
    return {"passed": True, "metrics": {"level": result["level"], "xp": _total_xp(result)}, "notes": []}


def wolfire_survivors(ctx):
    return _play(ctx, False)


def shared_survivors(ctx):
    return _play(ctx, True)


def _play(ctx, shared):
    keys = {**RENDER_KEYS, "player_invincible": "true", "difficulty_scaling": "false"}
    host, guest = [ctx.instance(name, width=848, height=477, keys={**keys, "mp_port": str(port)})
                   for name, port in (("survivors_host", 29741), ("survivors_guest", 29742))]
    bridge = host.bridge

    def wait(fn, label):
        bridge.wait(fn, 60, step=.16, what=label)

    def script(text):
        _code(host, text, "level", "level_specific")

    def check(expr):
        return _probe(host, expr, "level", "level_specific") == "true"

    def state():
        return json.loads(_probe(host, 'SessionGetModData("og-online-survival")', "level"))

    def view(peer, player):
        return peer.bridge.call("progression", actor=player)["view"]

    _code(host, "LobbyBeginHost();")
    guest.bridge.call("connect", ip="127.0.0.1:29741")
    wait(lambda: len(_rows(host)) == 2, "guest connects")
    owner, visitor = [p["id"] for p in sorted(_rows(host), key=lambda p: not p["host"])]
    _code(host, f'LobbySetSelection("survival","","{SANDBOX_MAP}",false);'
                f'LobbySetPlayerTeam({owner},1);LobbySetPlayerTeam({visitor},1);')
    assert _probe(host, 'LobbyApplyVariant("Wolfire Survivors")') == "true"
    _code(host, 'LobbySetModeSetting("survival_seed", 6102);'
                f'LobbySetModeSetting("progression_shared_choices",{int(shared)});'
                'LobbySetModeSetting("progression_loss_damage",1);LobbyStart();')
    for peer in host, guest:
        _ready(peer, SANDBOX_MAP)
    wait(lambda: check("host_ready && continuous && phase==fighting && waves.length()>0 && "
                       "waves[0].remaining.length()>0 && waves[0].remaining[0].id>=0"), "first enemy")
    hero = next(p["avatar_id"] for p in _rows(host) if p["id"] == owner)
    assert view(host, owner)["level_target"] == (20 if shared else 40)
    assert not view(host, owner)["shop_enabled"]
    assert 270 < state()["boss_in"] <= 300
    # Fixed input seeds must give different speed/strength trade-offs. A
    # regular arrival spends the same 24 points either way. Bosses can't
    # trade their grant for time and neither order can buy multiple units.
    script("""
        bool valid=true;
        int shortest=20000, longest=0;
        for (int i=0; i<16; ++i) {
            JSONValue q=DirectorWaveQuote(mod_id,i,24,1,1,1,2,414,false);
            int delay=q["delay_ms"].asInt();
            shortest=min(shortest,delay); longest=max(longest,delay);
            int cost=q["interval_spend"].asInt();
            valid=valid && q["budget"].asInt()+cost==24 &&
                  (delay<20000)==(cost>0) && Purchase(q,1).length()==1;
        }
        JSONValue elite=DirectorWaveQuote(mod_id,3,24,1,1,1,2,414,true);
        valid=valid && elite["interval_spend"].asInt()==0 && elite["budget"].asInt()==120 &&
              Purchase(elite,1).length()==1 && shortest>=10000 && longest<=20000 && shortest<longest;
        JSONValue fixed=DirectorWaveQuote(mod_id,7,24,1,1,1,2,414,false,4,12000,0);
        JSONValue maxed=DirectorWaveQuote(mod_id,9,24,1,1,1,2,100000,false);
        valid=valid && arrival_delay_ms==20000 && max_reduction==50 &&
              maxed["delay_ms"].asInt()==10000 && fixed["delay_ms"].asInt()==12000 &&
              fixed["interval_spend"].asInt()==0;
        level.GetScriptParams().SetInt("valid quotes",valid?1:0);
        float deadline=boss_due;
        ScoreFor(1).next_mob=the_time;
        level.GetScriptParams().SetFloat("deadline",deadline);
    """)
    assert check('level.GetScriptParams().GetInt("valid quotes")==1')
    wait(lambda: check("waves[0].remaining.length()>=2 && waves[0].remaining[1].id>=0"), "next arrival")
    assert check('boss_due==level.GetScriptParams().GetFloat("deadline")')
    # The clock stops as soon as an enemy takes the loose blade.
    script('int id=CreateObject(weapons[0],true);Object@ item=ReadObjectFromID(id);'
           'item.GetScriptParams().SetInt("Survival Weapon",1);'
           'item.GetScriptParams().SetInt("Survival Loose Since",0);'
           'level.GetScriptParams().SetInt("recovered",id);'
           'ReadObjectFromID(waves[0].remaining[0].id).AttachItem(item,_at_grip,false);')
    recovered = int(_probe(host, 'level.GetScriptParams().GetInt("recovered")', "level"))
    wait(lambda: check(f"ReadItemID({recovered}).HeldByWhom()==waves[0].remaining[0].id && "
                       f'!ReadObjectFromID({recovered}).GetScriptParams().HasParam("Survival Loose Since")'),
         "enemy recovery cancels the sale")
    # The opening defeat covers a pooled first level, including both seats
    # with individual choices. Credit for damage carries over intact.
    script(f"int foe=waves[0].remaining[1].id;ProgressionReportHit(foe,{hero},1.f,false);"
           f"ProgressionReportHit(foe,{hero},0.f,true);ProgressionReportHit(foe,{hero},0.f,true);")
    wait(lambda: view(host, owner)["reward_pending"] and view(guest, visitor)["level"] == 2, "opening team level")
    opening = view(host, owner)
    assert opening["level"] == 2 and opening["level_target"] == (40 if shared else 80), opening
    assert opening["level_xp"] == 10, opening
    # Force the timed event without running a five-minute real-time test.
    script("stream_start=the_time-boss_interval;boss_due=the_time;")
    wait(lambda: check("waves[0].remaining.length()>1 && waves[0].remaining[waves[0].remaining.length()-1].boss && "
                       "waves[0].remaining[waves[0].remaining.length()-1].id>=0"), "first timed boss")
    assert check("boss_due-the_time>285")
    script("ScoreFor(1).next_mob=the_time;")
    assert check("!AdvanceArrivals(GetPlayerStates())"), "ordinary spawn during the boss fight"
    script(f"ProgressionReportHit(waves[0].remaining[waves[0].remaining.length()-1].id,{hero},1.0f,false);")
    wait(lambda: view(host, owner)["level"] >= 3, "more levels from the boss")
    v = view(host, owner)
    assert v["level"] >= 3 and v["level_queue"] == v["level"]-2, v
    assert len(v["reward_cards"]) == 2 and not v["shop_open"]
    wait(lambda: view(guest, visitor)["level"] == v["level"], "synchronized level")
    assert view(guest, visitor)["reward_pending"] != shared
    if shared:
        assert not guest.bridge.call("progression", actor=visitor, action="reward",
                                     key=v["reward_cards"][0]["id"])["submitted"]
    script(f"ProgressionReportHit({hero},waves[0].remaining[waves[0].remaining.length()-1].id,1000.f,false);")
    penalty = view(host, owner)
    assert penalty["level_xp"] == 0 and penalty["level"] == v["level"]
    assert penalty["reward_generation"] == v["reward_generation"]
    key = v["reward_cards"][0]["id"]
    assert bridge.call("progression", actor=owner, action="reward", key=key)["submitted"]
    wait(lambda: view(host, owner)["reward_generation"] > v["reward_generation"], "deal next hand")
    after = view(host, owner)
    assert after["level_queue"] == v["level_queue"] - 1
    if shared:
        assert after["level_recipient"] != v["level_recipient"]
    # Exercise the enemy-loot timer on a friendly grip, then settle once.
    script('int item=CreateObject(weapons[0],true);Object@ o=ReadObjectFromID(item);'
           'o.GetScriptParams().SetInt("Survival Weapon",1);o.GetScriptParams().SetInt("Survival Weapon Team",1);'
           'level.GetScriptParams().SetInt("borrowed",item);'
           f'ReadObjectFromID({hero}).AttachItem(o,_at_grip,false);')
    item = int(_probe(host, 'level.GetScriptParams().GetInt("borrowed")', "level"))
    wait(lambda: check(f"ReadItemID({item}).HeldByWhom()=={hero}"), "friendly holds the enemy weapon")
    party = 1 if shared else 2
    before = _total_xp(view(host, owner), party)
    script(f'ReadObjectFromID({item}).GetScriptParams().SetInt("Survival Loose Since",int(1000.f*RunSeconds())-30001);RecycleWeapons();')
    wait(lambda: check(f"!ObjectExists({item})"), "expired weapon removed")
    assert _total_xp(view(host, owner), party) == before + 100
    # A milestone records its kill and releases the waiting order. It must
    # never open the battery intermission or stretch the next boss deadline.
    boss = int(_probe(host, "waves[0].remaining[waves[0].remaining.length()-1].id", "level", "level_specific"))
    _code(host, "SetKnockedOut(_dead);Ragdoll(_RGDL_LIMP);", boss)
    wait(lambda: check("ScoreFor(1).waves==1 && ScoreFor(1).serial>=4 && phase==fighting"), "resume after boss")
    assert check("abs(boss_due-stream_start-600)<.25f")
    # Chest rolls are granted without a choice or a debit. A retransmission
    # of the same milestone must leave both the receipt and current hand alone.
    wait(lambda: all(view(p, i).get("boss_chest") for p, i in ((host, owner), (guest, visitor))),
         "both peers see their boss rewards")
    receipt = view(host, owner)
    mine, theirs = receipt["boss_chest"], view(guest, visitor)["boss_chest"]
    assert len(mine) in (1, 3, 5) and len(theirs) in (1, 3, 5)
    assert all(c["label"] for c in mine + theirs)
    if shared:
        assert [x["player"] for x in mine] == [x["player"] for x in theirs]
        assert all(a["player"] != b["player"] for a, b in zip(mine, mine[1:]))
    else:
        assert {c["player"] for c in mine} == {owner}
        assert {c["player"] for c in theirs} == {visitor}
    assert receipt["reward_generation"] == after["reward_generation"]
    script("ProgressionBossChest(1,1);")
    assert view(host, owner)["boss_chest"] == mine
    autosave = Path(host.writedir, "Data/SessionSaves/slot0.json")

    def saved_boss():
        if not autosave.is_file():
            return False
        data = json.loads(autosave.read_text())["session_mods"]["og-online-survival"]["data"]
        return any(score["waves"] == 1 for score in data["scores"])

    wait(saved_boss, "boss milestone autosave")
    team = json.loads(autosave.read_text())["session_mods"]["og-online-progression"]["runtime"]["teams"][0]
    assert team["last_boss"] == 1 and "chest" not in team
    assert not view(host, owner)["shop_open"]
    assert not any(script_errors(p) for p in (host, guest))
    return {"passed": True, "metrics": {"level": v["level"], "shared": shared}, "notes": []}


def survivors_save(ctx):
    """The first card is fixed, but a Luck pick changes the next level's width."""
    host = ctx.instance("survivors_save", width=960, height=540, keys={
        **RENDER_KEYS, "player_invincible": "true", "mp_port": "29906"})
    bridge = host.bridge

    def script(text):
        _code(host, text, "level", "level_specific")

    def check(expr):
        return _probe(host, expr, "level", "level_specific") == "true"

    def wait(fn, label):
        bridge.wait(fn, 65, step=.15, what=label)

    def view():
        return bridge.call("progression", actor=owner)["view"]

    _code(host, f'LobbyBeginHost();LobbySetSelection("survival","","{SANDBOX_MAP}",false);')
    assert _probe(host, 'LobbyApplyVariant("Wolfire Survivors")') == "true"
    _code(host, 'LobbySetModeSetting("survival_seed",6102);LobbyStart();')
    _ready(host, SANDBOX_MAP)
    wait(lambda: check('phase==fighting && continuous && waves.length()>0 && waves[0].remaining.length()>0 && '
                       'waves[0].remaining[0].id>=0 && forecasts.length()>0'), "first fighter")
    seat = _rows(host)[0]
    owner = seat["id"]
    hero = seat["avatar_id"]
    # Ten seconds of the weapon lifetime have elapsed, and two orders have
    # been made. Move the clocks, keeping the same absolute five-minute deadline.
    script(f'stream_start=the_time-135;boss_due=stream_start+boss_interval;'
           f'ProgressionReportHit(waves[0].remaining[0].id,{hero},120.f,false);'
           'int id=CreateObject(weapons[0],true);Object@ item=ReadObjectFromID(id);'
           'item.SetTranslation(home+vec3(0,1,0));'
           'item.GetScriptParams().SetInt("Survival Weapon",1);'
           'item.GetScriptParams().SetInt("Survival Weapon Team",1);'
           'item.GetScriptParams().SetInt("Survival Loose Since",125000);Publish();')
    wait(lambda: view().get("reward_pending") and view()["level_queue"] >= 2, "multiple levels")
    path = Path(host.writedir, "Data/SessionSaves/slot3.json")
    script("Publish();SessionSave(3);")
    wait(path.is_file, "save with loose gear")
    record = json.loads(path.read_text())
    survival = record["session_mods"]["og-online-survival"]["data"]
    assert survival["continuous"] and survival["pending"] and 158 < survival["boss_in"] < 166
    assert '"loose_since": 125000' in json.dumps(record), "lost the lifetime of a dropped weapon"
    run = record["session_mods"]["og-online-progression"]["runtime"]
    player = next(p for p in run["players"] if p["id"] == owner)
    assert len(player["reward_hands"]) == 1
    player["luck"] = 13
    hand = player["reward_hands"][0]
    assert hand["choices"] == 2
    hand["order"].remove("luck")
    hand["order"].insert(0, "luck")
    path.write_text(json.dumps(record))
    _resume(host, 3)
    _ready(host, SANDBOX_MAP)
    wait(lambda: check("host_ready && phase==fighting && RunSeconds()>=135"), "resume continuous time")
    assert check('abs(RunSeconds()+boss_due-the_time-300)<.25f')
    restored = view()
    assert len(restored["reward_cards"]) == 2 and restored["reward_cards"][0]["id"] == "luck"
    assert restored["reward_generation"] == hand["generation"] and restored["stats"]["luck_rank"] == 19
    assert bridge.call("progression", actor=owner, action="reward", key="luck",
                       generation=hand["generation"])["submitted"]
    wait(lambda: view()["reward_generation"] > hand["generation"], "re-evaluate Luck after the previous choice")
    after = view()
    assert len(after["reward_cards"]) == 3 and after["level_queue"] == restored["level_queue"] - 1
    assert not bridge.call("progression", actor=owner, action="reward", key="luck",
                           generation=hand["generation"])["submitted"]
    script('array<int>@ items=GetObjectIDsType(_item_object); int expired=0;'
           'for(uint i=0;i<items.length();++i){ScriptParams@ p=ReadObjectFromID(items[i]).GetScriptParams();'
           'if(p.HasParam("Survival Loose Since") && p.GetInt("Survival Loose Since")==125000){'
           '++expired;p.SetInt("Survival Loose Since",int(RunSeconds()*1000)-30001);}}'
           'level.GetScriptParams().SetInt("aged",expired);RecycleWeapons();RecycleWeapons();')
    assert check('level.GetScriptParams().GetInt("aged")==1'), "expected exactly one copy after restore"
    wait(lambda: _total_xp(view()) >= _total_xp(after) + 100,
         "dropped blade credited once")
    end = view()
    assert _total_xp(end) == _total_xp(after) + 100
    assert not script_errors(host), script_errors(host)
    return {"passed": True, "metrics": {"queued": after["level_queue"], "choices_after_luck": 3}, "notes": []}


def survivors_teams(ctx):
    """Independent timed bosses pay their teams, but scaling advances only once."""
    host = ctx.instance("survivors_teams", width=1024, height=720, keys={
        **RENDER_KEYS, "mp_port": "29752", "player_invincible": "true", "difficulty_scaling": "true"})
    bridge = host.bridge

    def script(text):
        _code(host, text, "level", "level_specific")

    def wait(expr):
        bridge.wait(lambda: _probe(host, expr, "level", "level_specific") == "true", 55,
                    step=.15, what=expr)

    def view(player):
        return bridge.call("progression", actor=player)["view"]

    def pressure():
        return bridge.status()["online"]["challenge"]["pressure"]

    _code(host, "LobbyBeginHost();LobbyAddLocalPlayer();SetControllerPlayer(0);")
    bridge.wait(lambda: len(_rows(host)) == 2, 15, what="two local teams")
    seats = sorted(_rows(host), key=lambda p: p["local_index"])
    first, second = [p["id"] for p in seats]
    _code(host, f'LobbySetSelection("survival","","{SANDBOX_MAP}",false);'
                f'LobbySetPlayerTeam({first},1);LobbySetPlayerTeam({second},2);')
    assert _probe(host, 'LobbyApplyVariant("Wolfire Survivors")') == "true"
    for k, v in {"survival_seed": 6102, "challenge_time": 0, "challenge_round": 2,
                 "challenge_performance": 1, "challenge_performance_rate": 2}.items():
        assert _probe(host, f'LobbySetModeSetting("{k}",{v})') == "true"
    _code(host, "LobbyStart();")
    _ready(host, SANDBOX_MAP)
    wait("host_ready && phase==fighting && ScoreFor(1).serial>0 && ScoreFor(2).serial>0")
    heroes = {row["id"]: row["avatar_id"] for row in _rows(host)}
    script("stream_start=the_time-boss_interval;boss_due=the_time;")
    wait("ScoreFor(1).serial>=2 && ScoreFor(2).serial>=2 && waves[0].remaining.length()>=4")
    wait("waves[0].remaining[2].id>=0 && waves[0].remaining[3].id>=0")
    bosses = {}
    for index in (2, 3):
        slot = f"waves[0].remaining[{index}]"
        wait(f"{slot}.boss")
        team, actor, spent = (int(_probe(host, slot + "." + field, "level", "level_specific"))
                              for field in ("team", "id", "spent"))
        bosses[team] = actor, spent
    assert set(bosses) == {1, 2} and pressure() == 0
    for team, seat in [(2, second), (1, first)]:
        actor, spent = bosses[team]
        script(f"ProgressionReportHit({actor},{heroes[seat]},0.05f,false);")
        # At 20 XP per boss point, a 5% hit pays exactly the director spend.
        row = view(seat)
        assert _total_xp(row) == spent
        if team == 2:
            assert view(first)["level_xp"] == 0 and view(first)["level"] == 1
        _code(host, "SetKnockedOut(_dead);Ragdoll(_RGDL_LIMP);", actor)
        wait(f"ScoreFor({team}).waves==1")
        assert math.isclose(pressure(), .12, abs_tol=.0001), pressure()
    assert not script_errors(host)
    return {"passed": True, "metrics": {"bosses": len(bosses), "pressure": pressure()}, "notes": []}


def survivors_bots(ctx):
    """One leader takes a turn for their companion without opening a shop."""
    host = ctx.instance("survivors_bots", width=1024, height=600, keys={
        **RENDER_KEYS, "mp_port": "29733", "player_invincible": "true", "difficulty_scaling": "false"})
    bridge = host.bridge

    def wait(fn, name):
        bridge.wait(fn, 55, step=.14, what=name)

    def check(expr):
        return _probe(host, expr, "level", "level_specific") == "true"

    def view():
        return bridge.call("progression", actor=owner)["view"]

    _code(host, f'LobbyBeginHost();LobbyAddBot();LobbySetSelection("survival","","{SANDBOX_MAP}",false);')
    wait(lambda: len(_rows(host)) == 2, "one companion")
    owner, bot = [r["id"] for r in sorted(_rows(host), key=lambda p: not p["host"])]
    _code(host, f'LobbySetPlayerTeam({owner},1);LobbySetPlayerTeam({bot},1);')
    assert _probe(host, 'LobbyApplyVariant("Wolfire Survivors")') == "true"
    rules = {"progression_shop": 1, "progression_shared_choices": 0, "progression_shared_xp": 1,
             "og-online-survival.arrival_delay": 4, "og-online-survival.acceleration": 0,
             "og-online-survival.boss_frequency": 1, "og-online-survival.wave_delay": 3}
    for k, value in rules.items():
        assert _probe(host, f'LobbySetModeSetting("{k}",{value})') == "true", k
    # Continuous and batteries are ordinary settings of the same mode.
    assert _probe(host, 'LobbySetModeSetting("og-online-survival.continuous",0) && '
                        'LobbySaveVariant("Breaks") && LobbyApplyVariant("Wolfire Survivors") && '
                        'LobbyGetModeSetting("og-online-survival.continuous")==1 && '
                        'LobbyApplyVariant("Breaks") && LobbyGetModeSetting("og-online-survival.continuous")==0') == "true"
    for k, value in rules.items():
        assert _probe(host, f'LobbyGetModeSetting("{k}")=={value}') == "true", k
    _code(host, 'LobbySetModeSetting("og-online-survival.continuous",1);'
                'LobbySetModeSetting("survival_seed",6102);LobbyStart();')
    _ready(host, SANDBOX_MAP)
    wait(lambda: check("host_ready && continuous && phase==fighting && waves.length()>0 && "
                       "waves[0].remaining.length()>0 && waves[0].remaining[0].id>=0"), "first enemy")
    assert check("arrival_delay_ms==20000 && max_reduction==0 && boss_interval==120")
    hero = next(row["avatar_id"] for row in _rows(host) if row["id"] == owner)
    assert view()["shop_enabled"] and view()["level_target"] == 40, (view()["shop_enabled"], view()["level_target"])
    _code(host, f"ProgressionReportHit(waves[0].remaining[0].id,{hero},4.f,false);",
          "level", "level_specific")
    wait(lambda: view()["reward_pending"], "party levels")
    first = view()
    assert first["level_recipient_id"] == owner and first["level_queue"] >= 1
    assert bridge.call("progression", actor=owner, action="reward", key=first["reward_cards"][0]["id"])["submitted"]
    wait(lambda: view().get("level_recipient_id") == bot, "the bot's turn")
    second = view()
    assert second["level_recipient"] and second["level_queue"] == first["level_queue"] - 1
    assert second["reward_generation"] > first["reward_generation"]
    assert bridge.call("progression", actor=owner, action="reward", key=second["reward_cards"][0]["id"])["submitted"]
    _code(host, "ProgressionBossChest(1,1);", "level", "level_specific")
    wait(lambda: view().get("boss_chest"), "leader's chest and companion receipt")
    awards = view()
    assert not awards["shop_open"] and awards["boss_chest_count"] in (2, 4, 6, 8, 10)
    if awards["boss_chest_count"] <= 5:
        assert {r["player"] for r in awards["boss_chest"]} == {owner, bot}
    assert not script_errors(host), script_errors(host)
    return {"passed": True, "metrics": {"cards": len(second["reward_cards"]),
                                       "awards": awards["boss_chest_count"]}, "notes": []}
