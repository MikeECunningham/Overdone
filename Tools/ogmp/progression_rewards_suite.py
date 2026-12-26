"""Exercise coin and level rewards, checkpoint rewind and Arena score transitions."""
import math

from .campaign_scaling_suite import RENDER_KEYS
from .mode_settings_suite import ARENA, ARENA_MAP, _code, _probe, _resume
from .newcampaign_local_suite import CAMPAIGN, FIRST, _ready, _rows, _skip
from .scenarios import script_errors


def progression_rewards(ctx):
    host = ctx.instance("xp_event_rewards", width=640, height=360, keys={
        **RENDER_KEYS, "mp_port": "28766", "player_invincible": "true", "tutorials": "false",
        "difficulty_scaling": "false", "oo_arena_random": "false"})
    bridge = host.bridge

    def wallet():
        view = bridge.call("progression", actor=owner)["view"]
        return view["held"], view["pooled"]

    def meter():
        view = bridge.call("progression", actor=owner)["view"]
        return view["level"], view["level_xp"], view["level_queue"]

    def rolls():
        return bridge.call("progression", actor=owner)["ledger"]["reward_generation"]

    def level(code):
        _code(host, code, "level")

    def settings(**values):
        for key, value in values.items():
            assert _probe(host, f'LobbySetModeSetting("progression_{key}",{value})') == "true", key

    def phase(value):
        return _probe(host, "int(phase)", "level", "level_specific") == str(value)

    def wait(fn, label):
        return bridge.wait(fn, 45, step=.1, what=label)

    _code(host, 'LobbyBeginHost();'
          f'LobbySetSelection("{CAMPAIGN}","{CAMPAIGN}","Data/Levels/{FIRST}",false);'
          'LobbySetModeSetting("progression",1);')
    settings(gain_damage=1, gain_kill=1, loss_damage=1, loss_death=1, gain_checkpoint=1, levels=1)
    _code(host, 'LobbyStart();')
    _ready(host, FIRST)
    _skip(host)
    owner = next(p["id"] for p in _rows(host) if not p["bot"])
    hero = bridge.me()["id"]
    pos = bridge.me()["pos"]
    marker = bridge.call("spawn", path="Data/Objects/placeholder/placeholder_player_spawn.xml", pos=pos)["object_id"]
    controllers = []
    for controller in ("therium/Hotspots/goal_level", "Hotspots/overgrowth_level"):
        goal = bridge.call("spawn", path=f"Data/Objects/{controller}.xml", pos=pos)["object_id"]
        controllers.append(goal)
        before = wallet()
        xp_before = meter()[1]
        level(f'Object@ o = ReadObjectFromID({goal}); ScriptParams@ p = o.GetScriptParams();'
              'p.SetString("goal_0","reach 17");p.SetString("goal_1","reach 18");'
              f'p.SetString("player_spawn","{marker} {hero}");o.ReceiveScriptMessage("player_entered_checkpoint 17 {hero}");')
        wait(lambda: wallet()[0] == sum(before) + 31.25, f"authored {controller} checkpoint")
        level(f'ReadObjectFromID({goal}).ReceiveScriptMessage("player_entered_checkpoint 18 {hero}");')
        wait(lambda: _probe(host, f"cast<Hotspot@>(ReadObjectFromID({goal})).GetIntVar(\"progress\")", "level") == "2",
             "objective without a valid respawn marker advances")
        assert wallet()[0] == sum(before) + 31.25, "a non-spawn objective awarded checkpoint coins"
        assert meter()[1] == xp_before + 31.25 and not rolls(), "checkpoint XP below the threshold must not roll"
    for goal in controllers:
        level(f"QueueDeleteObjectID({goal});")
    enemy = bridge.call("spawn", path="Data/Objects/IGF_Characters/IGF_GuardActor.xml",
                        pos=[pos[0]+4, pos[1]+.25, pos[2]+3], teams="xp_enemy")["object_id"]
    _code(host, "this_mo.static_char=true;", enemy)
    held, pooled = wallet()
    level(f"ProgressionReportHit({enemy},{hero},.25f,false);")
    damage = wallet()[1] - pooled
    assert damage > 0 and wallet()[0] == held, wallet()
    level(f"ProgressionReportHit({enemy},{hero},0,true);ProgressionReportHit({enemy},{hero},0,true);")
    assert wallet() == (held, pooled + damage * 5), wallet()
    level("ProgressionCheckpoint(7);ProgressionCheckpoint(7);ProgressionCheckpoint();")
    banked, pool = wallet()
    wait(lambda: meter()[0] == 2 and rolls() == 1, "first level earned")
    anchor = meter()
    assert (banked, pool) == (held + pooled + damage * 5 + 31.25, 0), wallet()
    level(f"ProgressionResetAttempt();ProgressionReportHit({enemy},{hero},.25f,false);"
          f"ProgressionReportHit({hero},{enemy},.25f,false);")
    remaining, pending = wallet()
    assert remaining == banked and math.isclose(pending, damage * .68), wallet()
    level(f"ProgressionReportHit({hero},{enemy},1.f,false);")
    assert wallet() == (banked, 0), "Damage in excess of the pool must leave the bank intact"
    level(f"ProgressionReportHit({enemy},{hero},.25f,false);")
    bounty = damage * 4 / 1.25  # losses remain based on the original bounty
    # A partial pool pays first; duplicate reports for the same down cost nothing.
    level(f"ProgressionReportHit({hero},{enemy},0,true);ProgressionReportHit({hero},{enemy},0,true);")
    after_partial = banked - (bounty - damage)
    assert wallet() == (after_partial, 0), wallet()
    level(f"ProgressionReportRecovery({hero});ProgressionReportHit({enemy},{hero},1.f,false);"
          f"ProgressionReportHit({hero},{enemy},0,true);")
    assert wallet() == (after_partial, damage * 4 - bounty), "the death cost must leave surplus in the pool"
    # A real knockout consumes one bounty; its leftover pool expires on retry.
    level(f"ProgressionReportRecovery({hero});ProgressionReportHit({enemy},{hero},1.f,false);"
          f"ProgressionReportHit({enemy},{hero},.25f,false);")
    _code(host, f"attacked_by_id={enemy};SetKnockedOut(_unconscious);SetKnockedOut(_dead);", hero)
    assert wallet() == (after_partial, damage * 9 - 2 * bounty), wallet()
    level('level.SendMessage("reset");')
    wait(lambda: wallet() == (banked, 0) and bridge.me()["knocked_out"] == 0, "retry restores checkpoint wallet")
    assert meter() == anchor
    _code(host, "attacked_by_id=-1;SetKnockedOut(_dead);", bridge.me()["id"])
    after_repeat, pending = wallet()
    assert 0 <= after_repeat < banked and pending == 0, "A second death with no pool must hit the bank"
    before_shop = sum(wallet())
    level("ProgressionBeginShop(false);")
    assert wallet() == (before_shop, 0), "The shop banks coins without paying a checkpoint bonus"

    level("LobbyEndGame();")
    wait(lambda: bridge.status()["online"]["lobby_waiting"] and not bridge.status()["level_loaded"], "lobby")
    _code(host, f'LobbySetSelection("{ARENA}","{ARENA}","{ARENA_MAP}",false);'
          'LobbySetModeSetting("progression",1);LobbySetForceTeams(true);')
    bot = bridge.call("session_slots", action="add")["created"]
    _code(host, f"LobbySetPlayerTeam({owner},1);LobbySetPlayerTeam({bot},2);")
    settings(gain_damage=1, gain_kill=0, loss_damage=1, loss_death=0, gain_round=1, gain_match=1, levels=1)
    _code(host, 'LobbyStart();')
    _ready(host, ARENA_MAP)
    wait(lambda: phase(2), "first fight")
    _code(host, "max_points=2;", "level", "level_specific")
    starting_balance = wallet()[0]
    initial_rolls = rolls()
    combat_earned = 0
    for score in (1, 2):
        enemy = next(p["avatar_id"] for p in _rows(host) if p["id"] == bot)
        hero = bridge.me()["id"]
        held_before, pool_before = wallet()
        level(f"ProgressionReportHit({enemy},{hero},.5f,false);")
        earned = wallet()[1] - pool_before
        assert earned > 0 and wallet()[0] == held_before
        level(f"ProgressionReportHit({hero},{enemy},.5f,false);")
        assert math.isclose(wallet()[1], pool_before + earned * .68) and wallet()[0] == held_before
        before_defeat = wallet()
        level(f"ProgressionReportHit({hero},{enemy},0,true);ProgressionReportRecovery({hero});")
        assert wallet() == before_defeat, "Disabling defeat loss should preserve both balances"
        combat_earned += wallet()[1]
        _code(host, f"attacked_by_id={hero};SetKnockedOut(_unconscious);Ragdoll(_RGDL_LIMP);", enemy)
        wait(lambda: phase(3), "winning round")
        assert math.isclose(wallet()[0], starting_balance + combat_earned + score * 31.25 + (125 if score == 2 else 0)) and wallet()[1] == 0, wallet()
        assert meter()[0] >= score, "arena round transition lost XP"
        if score == 1:
            wait(lambda: phase(2), "second fight")
    wait(lambda: phase(4), "winning match")
    assert math.isclose(wallet()[0], starting_balance + combat_earned + 187.5) and wallet()[1] == 0, wallet()
    assert meter()[0] >= 3 and rolls() > initial_rolls, "the match should cross multiple level thresholds"
    arena_won_xp = wallet()[0] - starting_balance

    level("LobbyEndGame();")
    wait(lambda: bridge.status()["online"]["lobby_waiting"] and not bridge.status()["level_loaded"], "Arena lobby")
    settings(shared=1, loss_damage=0, loss_death=1)
    _code(host, "LobbyStart();")
    _ready(host, ARENA_MAP)
    wait(lambda: phase(2), "Arena round with shared defeat loss")
    _code(host, "max_points=2;", "level", "level_specific")
    enemy = next(p["avatar_id"] for p in _rows(host) if p["id"] == bot)
    hero = bridge.me()["id"]
    shared_bank, shared_pool = wallet()
    assert shared_pool == 0
    level(f"ProgressionReportHit({enemy},{hero},1.f,false);ProgressionReportHit({enemy},{hero},.5f,false);")
    earned = wallet()[1]
    assert earned > 0 and wallet()[0] == shared_bank, "Defeat loss alone must keep Arena combat coins pooled"
    level(f"ProgressionReportHit({hero},{enemy},1.f,false);")
    assert wallet() == (shared_bank, earned), "The ordinary damage penalty is off"
    level(f"ProgressionReportHit({hero},{enemy},0,true);")
    surplus = earned - earned / 1.5 / 1.25
    assert wallet()[0] == shared_bank and math.isclose(wallet()[1], surplus), wallet()
    _code(host, f"attacked_by_id={hero};SetKnockedOut(_unconscious);Ragdoll(_RGDL_LIMP);", enemy)
    wait(lambda: phase(3), "shared Arena round banks the surplus after defeat")
    assert math.isclose(wallet()[0], shared_bank + surplus + 31.25) and wallet()[1] == 0, wallet()
    wait(lambda: phase(2), "next shared Arena round")
    enemy = next(p["avatar_id"] for p in _rows(host) if p["id"] == bot)
    hero = bridge.me()["id"]
    shared_bank = wallet()[0]
    level(f"ProgressionReportHit({enemy},{hero},.5f,false);")
    half_bounty = wallet()[1]
    assert 0 < half_bounty < shared_bank
    _code(host, f"attacked_by_id={enemy};SetKnockedOut(_unconscious);Ragdoll(_RGDL_LIMP);", hero)
    wait(lambda: phase(3), "real Arena defeat")
    assert math.isclose(wallet()[0], shared_bank - half_bounty * .6) and wallet()[1] == 0, wallet()
    assert not script_errors(host), script_errors(host)
    return {"passed": True, "metrics": {"campaign_damage_xp": damage, "death_bounty": bounty,
            "partial_pool_bank_loss": banked - after_partial, "empty_pool_bank_loss": banked - after_repeat,
            "arena_won_xp": arena_won_xp, "shared_arena_surplus_banked": surplus}, "notes": []}


def checkpoint_reward_slots(ctx):
    host, guest = [ctx.instance(f"checkpoint_{name}", width=640, height=360, keys={
        **RENDER_KEYS, "mp_port": str(28778 + i), "tutorials": "false", "player_invincible": "true"})
        for i, name in enumerate(("host", "guest"))]

    def wait(fn, what):
        return host.bridge.wait(fn, 45, step=.1, what=what)

    def ready():
        for peer in (host, guest):
            _ready(peer, FIRST)
        _skip(host)

    def data(peer, seat, **action):
        return peer.bridge.call("progression", actor=seat, **action)

    def queues():
        ledger = data(host, owner)["ledger"]
        return {p["id"]: p.get("reward_hands", []) for p in ledger["players"]}

    def level(code):
        _code(host, code, "level")

    _code(host, 'LobbyBeginHost();'
          f'LobbySetSelection("{CAMPAIGN}","{CAMPAIGN}","Data/Levels/{FIRST}",false);'
          'LobbySetModeSetting("progression",1);LobbySetModeSetting("progression_levels",1);'
          'LobbySetModeSetting("progression_shared",0);LobbySetModeSetting("progression_shared_xp",0);LobbySetModeSetting("progression_gain_checkpoint",1);LobbySetModeSetting("progression_timer",0);')
    guest.bridge.call("connect", ip="127.0.0.1:28778")
    wait(lambda: len(_rows(host)) == len(_rows(guest)) == 2, "both human slots")
    owner, visitor = [p["id"] for p in sorted(_rows(host), key=lambda p: not p["host"])]
    _code(host, "LobbyStart();")
    ready()
    # Twelve 31.25 XP checkpoints buy three levels per player, with 75 XP left.
    step = 12
    level(f"for(int i=1; i<={step}; ++i) ProgressionCheckpoint(i,1000123);")
    wait(lambda: all(len(queues().get(i, [])) == 1 for i in (owner, visitor)), "one drawn hand per seat")
    hands = queues()
    assert hands[owner][0]["generation"] != hands[visitor][0]["generation"]
    for i in owner, visitor:
        v = data(host,i)["view"]
        assert (v["level"], v["level_xp"], v["level_queue"]) == (4,75,2), v
    generation = data(host, owner)["ledger"]["reward_generation"]
    level(f"ProgressionCheckpoint({step},1000123);ProgressionCheckpoint();ProgressionResetAttempt();"
          f"ProgressionCheckpoint({step},1000123);")
    assert data(host, owner)["ledger"]["reward_generation"] == generation and queues() == hands
    for peer, seat in ((host, owner), (guest, visitor)):
        wait(lambda: data(peer, seat)["view"]["reward_pending"], "offered an in-play hand")
        view = data(peer, seat)["view"]
        assert len({card["id"] for card in view["reward_cards"]}) == 2 and not view["shop_open"]
    key = data(host, owner)["view"]["reward_cards"][0]["id"]
    token = hands[owner][0]["generation"]
    assert not data(guest, owner, action="reward", key=key)["submitted"]
    assert data(host, owner, action="reward", key=key, generation=token)["submitted"]
    assert not data(host, owner, action="reward", key=key, generation=token)["submitted"]
    assert queues()[owner] != hands[owner] and queues()[visitor] == hands[visitor]
    assert data(host, owner)["view"]["level_queue"] == 1
    generation += 1
    owed = queues()

    level("ProgressionBeginShop(false);")
    wait(lambda: data(guest, visitor)["view"]["shop_open"], "paid shop opens with pending level choices")
    for peer, seat in ((host, owner), (guest, visitor)):
        assert data(peer, seat, action="ready")["submitted"]
    wait(lambda: not data(host, owner)["view"]["shop_open"], "paid shop closes independently")
    assert queues() == owed and data(host, owner)["ledger"]["reward_generation"] == generation
    assert _probe(host, "SessionSave(2)", "level") == "true"
    wait(lambda: _probe(host, "SessionSaveExists(2)", "level") == "true", "checkpoint ledger saved")
    _resume(host, 2, guest, context=None)
    ready()
    wait(lambda: queues() == owed and data(guest, visitor)["view"]["reward_generation"] == owed[visitor][0]["generation"],
         "restored both slots and the original guest hand")
    level(f"ProgressionCheckpoint({step},1000123);")
    assert data(host, owner)["ledger"]["reward_generation"] == generation
    view = data(guest, visitor)["view"]
    assert data(guest, visitor, action="reward", key=view["reward_cards"][0]["id"])["submitted"]
    wait(lambda: queues()[visitor] != owed[visitor] and data(host, visitor)["view"]["level_queue"] == 1, "guest claimed their saved hand exactly once")
    assert all(not script_errors(p) for p in (host, guest))
    return {"passed": True, "metrics": {"checkpoints": step, "levels_earned": 3}, "notes": []}
