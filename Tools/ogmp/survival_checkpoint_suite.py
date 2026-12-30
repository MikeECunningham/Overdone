"""Resume an active battery without reviving casualties or rerolling its enemies."""
import json
import math
from pathlib import Path

from .campaign_scaling_suite import RENDER_KEYS
from .mode_settings_suite import SANDBOX_MAP, _code, _probe, _resume
from .newcampaign_local_suite import _ready, _rows
from .scenarios import script_errors


def survival_checkpoint(ctx):
    host = ctx.instance("checkpoint_host", width=848, height=480,
                        keys={**RENDER_KEYS, "mp_port": "29589", "player_invincible": "true"})

    def run(code):
        _code(host, code, "level", "level_specific")

    def wait(fn, label):
        return host.bridge.wait(fn, 65, step=.10, what=label)

    def poll(expr):
        return _probe(host, expr, "level", "level_specific") == "true"

    def enemies():
        return [c for c in host.bridge.state() if c["enabled"] and "survival_enemies" in c["teams"]]

    def save(slot):
        path = Path(host.writedir, "Data", "SessionSaves", f"slot{slot}.json")
        assert _probe(host, f"SessionSave({slot})", "level") == "true"
        wait(path.exists, "manual save committed")
        return json.loads(path.read_text())["world"]

    def ally():
        return next(r["avatar_id"] for r in _rows(host) if r["bot"])

    _code(host, "LobbyBeginHost(true);LobbyAddBot();")
    bot = next(r["id"] for r in _rows(host) if r["bot"])
    _code(host, f'LobbySetSelection("survival","","{SANDBOX_MAP}",false);LobbySetPlayerTeam({bot},1);'
                'LobbySetModeSetting("progression",1);LobbySetModeSetting("survival_seed",7301);LobbyStart();')
    _ready(host, SANDBOX_MAP)
    wait(lambda: poll("host_ready && teams.length()==1"), "survival ready")
    run('battery=8; StartBattery(GetPlayerStates()); due=the_time;')
    # Leave one wounded enemy alive from each of two simultaneous waves.
    # They reuse slot numbers, so identifying them by team and slot is insufficient.
    deployed = set()
    victims = []
    for wave, health in enumerate((0.45, 0.63), start=1):
        if wave > 1:
            run('due=the_time;')
        wait(lambda: poll(f"launched=={wave} && waves.length()=={wave} && "
                          f"waves[{wave-1}].remaining.length()>=2 && waves[{wave-1}].remaining[0].id>=0")
             and len(enemies()) >= len(deployed) + 2, f"wave {wave} deployed")
        run('due=the_time+60;')
        group = [c["id"] for c in enemies() if c["id"] not in deployed]
        for actor in group:
            _code(host, "this_mo.static_char=true;", actor)
        _code(host, f"temp_health=0.39f; blood_health={health}f;", group[-1])
        victims.extend(group[:-1])
        deployed.update(group)
    for who in victims + [ally()]:
        _code(host, 'this_mo.static_char=false;SetKnockedOut(_dead);Ragdoll(_RGDL_LIMP);', who)
    wait(lambda: poll(f'ScoreFor(1).kills=={len(victims)}'), "director retired the fallen enemies")
    # A just-dropped wave weapon has neither an owner nor a cleanup stamp.
    weapon = "Data/Items/DogHammer.xml"
    run(f'int item=CreateObject("{weapon}",true);Object@ o=ReadObjectFromID(item);'
        'o.SetTranslation(ReadCharacterID(GetPlayerStates()[0].avatar_id).position+vec3(1.3f,0.2f,0));'
        'o.GetScriptParams().SetInt("Survival Weapon",battery);o.GetScriptParams().SetInt("Survival Weapon Team",1);')
    # Multiple untagged copies of one weapon must survive as separate objects.
    loose = "Data/Items/Rapier.xml"
    for offset in range(-3, 4):
        run(f'int item=CreateObject("{loose}",true);Object@ o=ReadObjectFromID(item);'
            f'o.SetTranslation(ReadCharacterID(GetPlayerStates()[0].avatar_id).position+vec3({offset},0.3f,2));')
    first = save(1)

    def spawns(world):
        return {k: v for k, v in world["actors"].items() if k.startswith("spawn:")}

    starting = spawns(first)
    assert len(starting) == len(deployed) and sum(row["ko"] > 0 for row in starting.values()) == len(victims)
    assert first["actors"][f"seat{bot}"]["ko"] != 0
    drops = {name: [r for r in first["survival_floor"] if r["path"] == name] for name in (weapon, loose)}
    assert drops[weapon] and len(drops[loose]) >= 7, first["survival_floor"]
    assert all(len(r["velocity"]) == len(r["spin"]) == 3 for r in first["survival_floor"])
    for slot in (1, 2):
        _resume(host, slot)
        _ready(host, SANDBOX_MAP)
        wait(lambda: poll("host_ready && battery==8 && launched==2"), "battery 8 restored")
        assert _probe(host, "state==_ragdoll_state && knocked_out!=0", ally()) == "true"
        live = enemies()
        assert len(live) == len(starting), [(c["id"], c["knocked_out"]) for c in live]
        assert sum(c["knocked_out"] > 0 for c in live) == len(victims)
        for c in live:
            if not c["knocked_out"]:
                _code(host, "this_mo.static_char=true;", c["id"])
        again = save(slot + 1)
        after = spawns(again)
        assert after.keys() == starting.keys(), after.keys()
        seat = f"seat{bot}"
        assert len(again["actors"][seat]["pose"]) == len(first["actors"][seat]["pose"]) > 0
        assert math.dist(again["actors"][seat]["pos"], first["actors"][seat]["pos"]) < 4
        for key, row in after.items():
            original = starting[key]
            assert row["ko"] == original["ko"]
            if row["ko"]:
                assert len(row["pose"]) == len(original["pose"]) > 0
            assert math.dist(row["pos"], original["pos"]) < 4, (key, row["pos"], original["pos"])
            assert abs(row["blood_health"] - original["blood_health"]) < .05, (key, row)
        for name, originals in drops.items():
            matched = [r for r in again["survival_floor"] if r["path"] == name]
            assert len(matched) == len(originals), (originals, matched)
            for dropped in originals:
                nearest = min(matched, key=lambda r: math.dist(r["position"], dropped["position"]))
                assert math.dist(nearest["position"], dropped["position"]) < 3, (dropped, nearest)
                matched.remove(nearest)
    # Finish both waves, with no ghost slots or repeat credit for the corpses.
    assert poll("waves.length()==2 && waves[0].remaining.length()==1 && waves[1].remaining.length()==1")
    assert poll(f"ScoreFor(1).kills=={len(victims)}")
    for c in enemies():
        if not c["knocked_out"]:
            _code(host, 'this_mo.static_char=false;SetKnockedOut(_dead);Ragdoll(_RGDL_LIMP);', c["id"])
    wait(lambda: poll(f"waves.length()==0 && ScoreFor(1).kills=={len(deployed)}"),
         "resumed waves closed with correct kill credit")
    # Hit the handoff itself. Waiting for another animation sample can conceal a
    # velocity spike between the parking point and the first deployed pose.
    run('int id=Online_PrepareSurvivalObject(actors[0],home);'
        'Object@ obj=ReadObjectFromID(id);'
        'Skeleton@ bones=ReadCharacterID(id).rigged_object().skeleton();'
        'vec3 origin=bones.GetBoneTransform(0).GetTranslationPart();'
        'vec3 delta(17.0f,3.0f,-23.0f);'
        'bool ok=Online_DeploySurvivalObject(id,obj.GetTranslation()+delta);'
        'vec3 moved=bones.GetBoneTransform(0).GetTranslationPart()-origin;'
        'level.GetScriptParams().SetInt("placed_pose",ok && length(moved-delta)<0.001f ? 1 : 0);'
        'QueueDeleteObjectID(id);')
    assert poll('level.GetScriptParams().GetInt("placed_pose")==1'), "staged pose stayed at the parking point"
    assert not script_errors(host), script_errors(host)[:3]
    return {"loads": 2, "raiders": len(starting), "floor_items": len(first["survival_floor"])}
