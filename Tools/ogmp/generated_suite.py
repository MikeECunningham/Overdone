"""Play generated maps from the actual lobby, then reconstruct them in another profile."""
import json
import math
from pathlib import Path
import re
import shutil
import struct
import xml.etree.ElementTree as ET

from .campaign_scaling_suite import RENDER_KEYS
from .mode_settings_suite import _code, _main_play, _probe
from .newcampaign_local_suite import _ready, _rows, _status
from .scenarios import script_errors


def _choose(host, mode, card):
    _code(host, 'LobbyReadModes();'
          'for(uint i=0;i<lobby_modes.length();++i){LobbyModeChoice@ mode=lobby_modes[i];'
          f'if(mode.id!="{mode}")continue;mode.GroupMaps();'
          'for(uint j=0;j<mode.maps.length();++j){LobbyMapChoice@ map=mode.maps[j];'
          f'if(map.path=="{card}" && map.layout==0)'
          '{ LobbyChooseMap(i,j); break; } } }')
    assert _probe(host, 'LobbyGetMode()') == mode
    assert _probe(host, 'LobbyGetMap()') == card


def _assets(instance, level, kind):
    assert re.fullmatch(r'Data/Levels/_gen/v1_' + kind + r'_[0-9a-f]{16}_[0-9a-f]{16}\.xml', level), level
    profile = Path(instance.writedir)
    source = profile / level
    xml = source.read_bytes()
    ground = (profile / 'Data/Textures/Terrain/_gen' / (source.stem + '_hm.png.ground')).read_bytes()
    magic, version, vertices, faces = struct.unpack_from('<4I', ground)
    assert magic == 0x444e5247 and version == 1 and vertices and faces
    assert len(ground) == 16 + 12 * (vertices + faces)
    assert b'NavmeshRegionObject' in xml and b'_gen/wood/' in xml
    assert not script_errors(instance), script_errors(instance)
    return xml, ground


def generated_arena(ctx):
    host = ctx.instance("new_field", width=896, height=504, keys=RENDER_KEYS)
    _main_play(host)
    _choose(host, 'com-wolfire-arena', '@generate:arena')
    _code(host, 'StartSelectedLobbyMap();')
    _ready(host, 'Data/Levels/_gen/')
    level = _status(host)['level']
    xml, _ = _assets(host, level, 'a[2-8][0234][01]')
    assert b'arena_battle' in xml and b'arena_spawn' in xml
    host.bridge.wait(lambda: len(host.bridge.state()) >= 2, 40, what="arena opponents")
    _code(host, 'ReceiveMessage("new_match");', 'level', 'level_specific')
    _changed_arena(host, level)


def _changed_arena(instance, previous):
    def changed():
        now = _status(instance)
        return now['level_loaded'] and now['level'].startswith('Data/Levels/_gen/') and now['level'] != previous
    instance.bridge.wait(changed, 240, what="next match on a new field")
    _ready(instance)
    level = _status(instance)['level']
    _assets(instance, level, 'a[2-8][0234][01]')
    return level


def generated_arena_network(ctx):
    host = ctx.instance("arena_host", width=704, height=396, keys={**RENDER_KEYS, 'mp_port': '28975'})
    guest = ctx.instance("arena_guest", width=704, height=396, keys={**RENDER_KEYS, 'mp_port': '28976'})
    _code(host, 'LobbyBeginHost();'
          'LobbySetSelection("com-wolfire-arena","com-wolfire-arena","@generate:arena",false);'
          'LobbySetModeSetting("progression",0);')
    guest.bridge.call("connect", ip="127.0.0.1:28975")
    host.bridge.wait(lambda: len(_rows(host)) == len(_rows(guest)) == 2, 40, what="arena roster")
    _code(host, 'LobbyStart();')
    for player in [host, guest]:
        _ready(player, 'Data/Levels/_gen/')
    level = _status(host)['level']
    assert _status(guest)['level'] == level
    host.bridge.wait(lambda: _probe(host, 'round_number > 0', 'level', 'level_specific') == 'true',
                     60, what="first arena match")
    _code(host, 'phase = kShoppingNextMatch;', 'level', 'level_specific')
    following = _changed_arena(host, level)
    assert _changed_arena(guest, level) == following
    for player in [host, guest]:
        assert len(_rows(player)) == 2


def generated_pvp(ctx):
    """A landscape's own shape selector bypasses the stock PvP variants."""
    host = ctx.instance("river_ctf", keys={**RENDER_KEYS, "mp_port": "28364"})
    _main_play(host)
    _choose(host, "ctf", "@generate:land0")
    _code(host, 'LobbyAddBot(); LobbySetForceTeams(true);')
    seats = sorted(_rows(host), key=lambda row: row["id"])
    assert len(seats) == 2
    _code(host, "".join(f'LobbySetPlayerTeam({row["id"]},{i+1});'
                        for i, row in enumerate(seats)) + "StartSelectedLobbyMap();")
    _ready(host, "Data/Levels/_gen/")
    assert "/v1_l0_" in _status(host)["level"]

    def probe(expr):
        return _probe(host, expr, "level", "level_specific")

    host.bridge.wait(lambda: probe("CompetitiveRoundLive() && sites.length()==2") == "true",
                     40, what="both teams deployed")
    sites = json.loads(probe('SessionGetModData("og-online-ctf")'))["sites"]
    a, b = [s["pos"] for s in sites]
    separation = math.hypot(a[0]-b[0], a[2]-b[2])
    assert separation >= 32, sites
    # The generator checks water and cover against its survey. Independently
    # verify that the final game mesh supports the pedestal and its approach.
    for i in range(2):
        p = f'sites[{i}].pos'
        for x, z in ((0, 0), (2, 0), (-2, 0), (0, 2), (0, -2)):
            hit = f'col.GetRayCollision({p}+vec3({x},1.6,{z}),{p}+vec3({x},-2,{z}))'
            assert probe(f'abs(({hit}).y - {p}.y) <= 1.5f') == "true", (sites[i], x, z)
    assert not script_errors(host), script_errors(host)
    return {"passed": True, "metrics": {"flag_separation_m": round(separation, 1)}}


def generated_landscape(ctx):
    first = ctx.instance("river_valley", width=704, height=396, keys=RENDER_KEYS)
    _main_play(first)
    _choose(first, 'freeplay', '@generate:land0')
    _code(first, 'StartSelectedLobbyMap();')
    _ready(first, 'Data/Levels/_gen/')
    level = _status(first)['level']
    xml, ground = _assets(first, level, 'l0')
    path = Path(first.writedir) / level
    itinerary = json.loads(path.with_suffix('.json').read_text())
    assert itinerary['landform'] == "River valley"
    assert len(itinerary['clearings']) >= 6 and itinerary['length_m'] >= 400
    # A save or replay stores the canonical level path, never a copy of Steam
    # assets. A second instance has no local capture of the terrain or models.
    first.stop()
    other = ctx.instance("rebuilt_valley", width=704, height=396, keys=RENDER_KEYS)
    assert not (Path(other.writedir) / level).exists()
    other.bridge.call('load_level', path=level, timeout=240)
    _ready(other, level)
    assert _assets(other, level, 'l0') == (xml, ground)
    for obj in ET.fromstring(b'<objects>' + xml.split(b'<ActorObjects>')[1].split(b'</ActorObjects>')[0] + b'</objects>'):
        file = obj.get('type_file', '')
        if file.startswith('Data/Objects/_gen/'):
            assert (Path(other.writedir) / file).is_file(), file


def generated_network(ctx):
    host = ctx.instance("field_host", width=704, height=396, keys={**RENDER_KEYS, 'mp_port': '28971'})
    guest = ctx.instance("field_guest", width=704, height=396, keys={**RENDER_KEYS, 'mp_port': '28972'})
    _code(host, 'LobbyBeginHost();LobbySetSelection("survival","","@generate:field",false);')
    guest.bridge.call('connect', ip="127.0.0.1:28971")
    host.bridge.wait(lambda: len(_rows(host)) == len(_rows(guest)) == 2, 40, what="field roster")
    _code(host, 'LobbyStart();')
    for player in [host, guest]:
        _ready(player, 'Data/Levels/_gen/')
    level = _status(host)['level']
    assert _status(guest)['level'] == level
    kind = 'f2[02][01]'
    assert _assets(host, level, kind) == _assets(guest, level, kind)
    for player in [host, guest]:
        player.bridge.wait(lambda: all(p['avatar_id'] >= 0 for p in _rows(player)), 40, what="field avatars")


def generated_scenery(ctx):
    """A canyon has more placements than the network message pool can hold."""
    def player(name, port):
        return ctx.instance(name, width=704, height=396, keys={**RENDER_KEYS, "mp_port": str(port)})

    host = player("canyon_host", 28978)
    _code(host, 'LobbyBeginHost();LobbySetSelection("freeplay","","@generate:land4",false);'
          'LobbySetAllowLatecomers(true);LobbyAddBot();LobbyStart();')
    _ready(host, 'Data/Levels/_gen/')
    level = _status(host)['level']
    # Skip the four map boundaries. This rock should be the only placement
    # whose transform the late joiner needs to receive from the host.
    rock = int(_probe(host, 'GetObjectIDsType(_env_object)[4]', 'level'))
    obj = f'ReadObjectFromID({rock})'

    def height(instance):
        return float(_probe(instance, f'{obj}.GetTranslation().y', 'level'))

    original = height(host)
    _code(host, f'{obj}.SetTranslation({obj}.GetTranslation()+vec3(0,5,0));', 'level')
    assert abs(height(host) - original - 5) < 0.001
    guest = player("canyon_guest", 28979)
    guest.bridge.call('connect', ip="127.0.0.1:28978")
    _ready(guest, level)
    guest.bridge.wait(lambda: abs(height(guest) - original - 5) < 0.001, 30, what="pre-join edit")
    _code(host, f'{obj}.SetTranslation({obj}.GetTranslation()-vec3(0,5,0));', 'level')
    guest.bridge.wait(lambda: abs(height(guest) - original) < 0.001, 30, what="live edit")
    for instance in (host, guest):
        assert not script_errors(instance), script_errors(instance)
        assert 'Out of block allocator' not in Path(instance.dir, 'console.log').read_text(errors='replace')


def generated_save(ctx):
    """Only the save slot and its timeline survive a cache purge."""
    def player(name):
        return ctx.instance(name, width=704, height=396, keys={**RENDER_KEYS, "mp_port": "28977"})

    host = player("save_field")
    _code(host, 'LobbyBeginHost();LobbySetSelection("survival","","@generate:field",false);LobbyStart();')
    _ready(host, 'Data/Levels/_gen/')
    level = _status(host)['level']
    assets = _assets(host, level, 'f200')
    host.bridge.wait(lambda: _rows(host)[0]['avatar_id'] >= 0, 40, what="avatar")
    assert _probe(host, 'SessionSave(3)', 'level') == 'true'
    slot = Path(host.writedir, 'Data/SessionSaves/slot3.json')
    host.bridge.wait(slot.exists, 60, what="saved field")
    card = json.loads(slot.read_text())
    assert card['map'] == level
    host.stop()

    fresh = player("load_field")
    for folder in ("SessionSaves", "Textures/SessionSaves"):
        root = Path(host.writedir, "Data", folder)
        if root.exists():
            shutil.copytree(root, Path(fresh.writedir, "Data", folder), dirs_exist_ok=True)
    assert not (Path(fresh.writedir) / level).exists()
    _code(fresh, 'SessionLoad(3);')
    fresh.bridge.wait(lambda: _status(fresh)['online']['lobby_waiting'], 90, what="saved lobby")
    assert _probe(fresh, 'LobbyGetMap()') == level
    _code(fresh, 'StartSelectedLobbyMap();')
    _ready(fresh, level)
    assert _status(fresh)['level'] == level
    assert _assets(fresh, level, 'f200') == assets
