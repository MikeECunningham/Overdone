"""Check layered PvP traits on a host and a remote character."""
from .mode_settings_suite import RENDER_KEYS, SANDBOX_MAP, _code, _probe
from .newcampaign_local_suite import _ready, _rows
from .scenarios import script_errors


def pvp_traits(ctx):
    host, guest = peers = [
        ctx.instance("pvp_traits_" + name, width=640, height=360,
                     keys={**RENDER_KEYS, "mp_port": str(31689 + i)})
        for i, name in enumerate(("host", "guest"))
    ]

    def wait(predicate, what):
        return host.bridge.wait(predicate, 40, step=.10, what=what)

    _code(host, "LobbyBeginHost();")
    guest.bridge.call("connect", ip="127.0.0.1:31689")
    wait(lambda: len(_rows(host)) == len(_rows(guest)) == 2, "lobby connection")
    _code(host, f'LobbySetSelection("deathmatch","","{SANDBOX_MAP}",false);')

    # Resolve labels through the real menu schema, including the extra
    # Unchanged choice on the non-base layers.
    settings = {
        "base.speed": "125%", "base.throw_speed": "125%", "base.throw_distance": "150%",
        "base.bone": "200%", "base.bleed": "50%", "base.can_choke": "No",
        "base.regenerate": "Yes", "base.pickup": "No", "base.camo": 1,
        **{f"base.weapon{i}": "Offhand dagger" for i in range(4)},
        "base.markers": 1, "base.waypoint": 2, "teams": "Free for all",
        "base.see_all": "Yes", "base.vampirism": "100%", "base.chokeable": "Always",
        "spawn_duration": "120 s", "respawn.speed": "150%",
        "leader.speed": "175%",
        "custom_duration": "5 s", "custom.speed": "200%", "custom.can_choke": "Yes",
        "custom.weapon1": "Bastard sword",
        "guard_duration": "1 s", "guard.speed": "0%", "guard.jump": "0%", "guard.gravity": "0%",
    }
    actions = []
    for key, value in settings.items():
        index = str(value) if isinstance(value, int) else f'options[i].Choices().find("{value}")'
        actions.append(f'if(key=="pvp.deathmatch.{key}") LobbySetModeSetting(key,{index});')
    _code(host, 'array<LobbyOption>@ options=LobbyModOptions();'
                'for(uint i=0;i<options.length();++i){string key=options[i].key;'
                + ''.join(actions) + '}')
    _code(host, 'LobbyStart();')
    for peer in peers:
        _ready(peer, SANDBOX_MAP)

    hosts = [next(p['avatar_id'] for p in _rows(peer) if p['host']) for peer in peers]
    visitors = [next(p['avatar_id'] for p in _rows(peer) if not p['host']) for peer in peers]
    host_id, guest_id = hosts[0], visitors[1]

    def held(peer, actor):
        return int(_probe(peer, "weapon_slots[_held_left]", actor))

    def equipped(peer, actor):
        return _probe(peer, " && ".join(f"weapon_slots[{i}]>=0" for i in range(4)), actor) == "true"

    for peer, actor in zip(peers, (host_id, guest_id)):
        wait(lambda: float(_probe(peer, "pvp_speed", actor)) == 1.5, "respawn movement")
        assert _probe(peer, 'PvPTrait(this_mo.GetID(),"can_choke")', actor) == "0"
        assert float(_probe(peer, 'ThrowLaunchFactor()', actor)) == 1.25
        assert float(_probe(peer, 'ThrowRangeFactor()', actor)) == 1.5
        wait(lambda: equipped(peer, actor), "issued weapons in both hands and belts")
        assert _probe(peer, 'PvPCanPickUp(weapon_slots[_held_right])', actor) == "false"
    wait(lambda: _probe(guest, f'Online_HasSeen({guest_id},{hosts[1]})', guest_id) == "true",
         "server shares the remote viewer's sightings")
    assert _probe(guest, f'Online_UnawareOf({hosts[1]},{guest_id})', guest_id) == "false"

    # The match director normally assigns roles each tick. Sample its override
    # synchronously so this test doesn't have to force a score change.
    _code(host, f'PvPSetRoles({host_id},"leader");'
                f'level.SendMessage("traits_role "+PvPTrait({host_id},"speed"));'
                f'PvPSetRoles({host_id},"");', host_id)
    assert host.bridge.call("level_messages", prefix="traits_role ")["messages"] == ["traits_role 175"]

    _code(host, 'invincible=false; ko_shield=0; temp_health=permanent_health=blood_health=1;'
                'TakeDamage(.2f);level.SendMessage("traits_hp "+temp_health);'
                'TakeBloodDamage(.1f);level.SendMessage("traits_hp "+blood_health);', host_id)
    health = host.bridge.call("level_messages", prefix="traits_hp ")["messages"]
    assert [round(float(row.split()[-1]), 3) for row in health] == [.9, .8], health
    _code(guest, 'blood_health=.5f;', guest_id)
    _code(host, f'attacked_by_id={visitors[0]};TakeBloodDamage(.1f,attacked_by_id);', host_id)
    wait(lambda: float(_probe(guest, 'blood_health', guest_id)) >= .69, "remote vampirism")

    _code(host, f'PvPPowerup({visitors[0]}, "custom");', host_id)
    wait(lambda: float(_probe(guest, "pvp_speed", guest_id)) == 2, "remote powerup")
    assert _probe(guest, 'PvPTrait(this_mo.GetID(),"can_choke")', guest_id) == "1"
    assert _probe(guest, f'Online_UnawareOf({hosts[1]},{guest_id})', guest_id) == "true"
    wait(lambda: _probe(guest, 'weapon_slots[0]<0 && weapon_slots[1]>=0 && '
                        'ReadItemID(weapon_slots[1]).GetNumHands()==2', guest_id) == "true",
         "two-handed powerup replaces both grips")
    assert float(_probe(host, 'pvp_speed', host_id)) == 1.5
    wait(lambda: float(_probe(guest, "pvp_speed", guest_id)) == 1.5, "powerup expires")
    wait(lambda: equipped(guest, guest_id), "offhand restored after powerup")
    assert _probe(guest, 'PvPTrait(this_mo.GetID(),"can_choke")', guest_id) == "0"

    original = held(host, host_id)
    _code(host, "DropWeapon();", host_id)
    wait(lambda: held(host, host_id) == -1, "dropped loadout")
    wait(lambda: held(host, host_id) not in (-1, original), "regenerated loadout")
    _code(host, f'PvPPowerup({host_id}, "guard");', host_id)
    wait(lambda: _probe(host, 'run_speed==0 && p_jump_initial_velocity==0 && PvPFactor("gravity")==0',
                        host_id) == "true", "zero movement multipliers")
    wait(lambda: _probe(host, 'run_speed>0 && p_jump_initial_velocity>0', host_id) == "true",
         "movement resumes")
    assert "Overgrowth Online: the host starts with" not in host.log()
    for peer in peers:
        assert not script_errors(peer), script_errors(peer)
    return {"passed": True, "metrics": {"peers": 2, "options": len(settings)}}


def pvp_races(ctx):
    """Check the actual character as well as the resolved race on both peers."""
    host, guest = peers = [
        ctx.instance("pvp_races_" + name, width=640, height=360,
                     keys={**RENDER_KEYS, "mp_port": str(31691 + i)})
        for i, name in enumerate(("host", "guest"))
    ]

    def wait(predicate, what):
        return host.bridge.wait(predicate, 40, step=.15, what=what)

    def start():
        _code(host, "LobbyStart();")
        for peer in peers:
            _ready(peer, SANDBOX_MAP)
        wait(lambda: all(peer.bridge.status()["match_score"].get("live") for peer in peers),
             "both players deployed")

    def configure(settings):
        actions = "".join(f'if(key=="pvp.juggernaut.{key}") LobbySetModeSetting(key,options[i].Choices().find("{value}"));'
                          for key, value in settings.items())
        _code(host, 'array<LobbyOption>@ options=LobbyModOptions();'
                    'for(uint i=0;i<options.length();++i){string key=options[i].key;' + actions + '}')

    def avatar(peer, seat):
        return next(p["avatar_id"] for p in _rows(peer) if p["id"] == seat)

    def races(peer):
        chars = {p["id"]: p for p in peer.bridge.state()}
        return {row["id"]: (actor["char_path"].split("/")[-1], actor["knocked_out"])
                for row in _rows(peer) if (actor := chars.get(row["avatar_id"]))}

    def expect(expected, label):
        try:
            wait(lambda: all(races(peer) == {seat: (path, 0) for seat, path in expected.items()}
                             for peer in peers), label)
        except Exception as exc:
            raise AssertionError((label, expected, [races(peer) for peer in peers])) from exc

    _code(host, "LobbyBeginHost();")
    guest.bridge.call("connect", ip="127.0.0.1:31691")
    wait(lambda: len(_rows(host)) == len(_rows(guest)) == 2, "lobby connection")
    owners = {p["id"]: host if p["host"] else guest for p in _rows(host)}
    _code(host, f'LobbySetSelection("juggernaut","","{SANDBOX_MAP}",false);')
    configure({"base.weapon1": "Offhand dagger", "base.regenerate": "Yes"})
    start()

    # Use the authoritative marker to find the randomly selected champion,
    # independently of which fighter got the new race.
    def champion():
        return next((m[8] for m in host.bridge.status()["match_score"].get("markers", [])
                     if len(m) > 8 and m[8] in owners), None)

    wait(lambda: champion() is not None, "initial champion")
    first = champion()
    hunter = next(seat for seat in owners if seat != first)
    expect({first: "male_wolf.xml", hunter: "turner.xml"}, "only the champion starts as a wolf")

    def armed(seat):
        peer = owners[seat]
        return _probe(peer, "weapon_slots[_held_right]>=0", avatar(peer, seat)) == "true"

    wait(lambda: armed(hunter) and not armed(first), "only the rabbit receives the loadout")
    owner = owners[first]
    wait(lambda: _probe(owner, "on_ground", avatar(owner, first)) == "true", "champion deployed")
    _code(owner, f'invincible=false;ko_shield=0;TakeBloodDamage(100,{avatar(owner, hunter)});',
          avatar(owner, first))
    wait(lambda: champion() == hunter, "the killer takes over")
    expect({first: "turner.xml", hunter: "male_wolf.xml"}, "original race restored on respawn")
    wait(lambda: armed(first) and not armed(hunter), "loadout follows the race change")
    for peer in peers:
        for seat, species, race, speed in [(hunter, "_wolf", 4, .8), (first, "_rabbit", 1, 1.0)]:
            check = (f'species=={species} && PvPTrait(this_mo.GetID(),"race")=={race}'
                     f' && abs(pvp_speed-{speed}f)<0.001f')
            wait(lambda: _probe(peer, check, avatar(peer, seat)) == "true", "role traits on both peers")

    # Exercise the actual lobby choices. An inherited race must supersede
    # the built-in role default, and a timed override must revert to it.
    _code(host, "LobbyEndGame();", "level")
    wait(lambda: all(p.bridge.status()["online"]["lobby_waiting"] and not p.bridge.status()["level_loaded"]
                     for p in peers), "both peers back in lobby")
    configure({"base.race": "Cat", "juggernaut.race": "Unchanged",
               "custom.race": "Dog", "custom_duration": "5 s"})
    start()
    wait(lambda: champion() is not None, "second champion")
    cats = {seat: "male_cat.xml" for seat in owners}
    expect(cats, "both roles inherit the cat base race")
    remote = next(seat for seat in owners if owners[seat] is guest)
    _code(host, f'PvPPowerup({avatar(host, remote)}, "custom");', "level")
    expect({**cats, remote: "dog_soldier.xml"}, "powerup changes the remote player only")
    expect(cats, "powerup expires and restores the inherited race")
    for peer in peers:
        assert not script_errors(peer), script_errors(peer)
    return {"passed": True, "metrics": {"peers": 2, "role_transfers": 1, "powerups": 1}}
