"""Controller scrolling and live text drafts, with process-local SDL input.

Run ``python3 -I Tools/ogmp.py run gui_navigation``. No desktop pointer,
keyboard, or attached physical controller is manipulated by this scenario.
"""
import os
import shutil
import tempfile
import time
import traceback
import zlib
from pathlib import Path

from .instance import ROOT
from .newcampaign_local_suite import _ready
from .scenarios import LEVEL, script_errors, wait_loaded


class GUI:
    def __init__(self, ctx, name, **options):
        self.ctx = ctx
        self.inst = ctx.instance(name, width=1280, height=720,
                                 keys={'master_volume': '0', 'mp_port': '26982',
                                       'custom_resolution': 'true'}, **options)
        self.player = None

    def status(self):
        return self.inst.bridge.status()

    def ui(self):
        return self.inst.bridge.call('ui_state')

    def wait(self, predicate, label):
        return self.inst.bridge.wait(predicate, 20, what=label)

    def code(self, code, target=None):
        target = target or ('menu' if self.player is None else 'player_menu')
        options = {'local_player': self.player} if target == 'player_menu' else {}
        return self.inst.bridge.call('exec', target=target, code=code, **options)

    def stored_probe(self):
        path = Path(self.inst.writedir) / 'Data/config.txt'
        return dict(line.split(': ', 1) for line in path.read_text().splitlines()
                    if ': ' in line)['test_gui_probe']

    def probe(self, expression):
        self.code('SetConfigValueString("test_gui_probe", "" + (' + expression + ')); SaveConfig();')
        return self.stored_probe()

    def key(self, name):
        for down in (True, False):
            self.inst.bridge.call('key', key=name, down=down)
            time.sleep(0.09)

    def pad(self, button):
        for down in (True, False):
            self.inst.bridge.call('virtual_pad', action='button', slot=0, button=button, down=down)
            time.sleep(0.09)

    def pointer(self, rect, buttons=0):
        self.inst.bridge.call('pointer', x=int((rect[0] + rect[2]) * 0.5),
                              y=int((rect[1] + rect[3]) * 0.5), buttons=buttons)
        time.sleep(0.12)

    def click(self, rect):
        self.pointer(rect, 1)
        self.pointer(rect)

    def shot(self, tag):
        path = os.path.abspath(os.path.join(self.ctx.out_dir, tag + '.png'))
        self.inst.bridge.call('screenshot', path=path)
        self.wait(lambda: os.path.isfile(path), 'GUI screenshot')
        return path

    def close(self):
        if self.inst.bridge:
            try:
                self.inst.bridge.call('pointer', enabled=False)
                self.inst.bridge.call('virtual_pad', action='clear')
            except Exception:
                pass
        self.inst.stop()
        (Path(self.ctx.out_dir) / (self.inst.name + '.log')).write_text(self.inst.log())


def _native_focus(ctx):
    g = GUI(ctx, 'gui_native_focus')
    try:
        g.inst.bridge.call('menu', script='mainmenu.as')
        g.code('SetConfigValueInt("difficulty_preset_value", 0); imGUI.receiveMessage(IMMessage("Multiplayer"));')
        g.wait(lambda: g.ui()['nav_window'] == 'Multiplayer', 'first-run Multiplayer opens the role picker')
        host = g.ui()
        host_rect = host['nav_rect']
        window = next(w for w in host['windows'] if w['name'] == 'Multiplayer')
        host_id = zlib.crc32(b'Host\nCreate a lobby', window['id'])
        connect_id = zlib.crc32(b'Connect\nJoin a host', window['id'])
        assert host['nav_id'] == host_id
        g.inst.bridge.call('virtual_pad', action='attach', slot=0)
        def pad_right(down):
            g.inst.bridge.call('virtual_pad', action='button', slot=0, button=14, down=down)
        pad_right(True)
        g.wait(lambda: g.ui()['nav_id'] == connect_id, 'pad moves right to Connect')
        g.inst.bridge.call('key', key='Left', down=True)
        g.wait(lambda: g.ui()['nav_id'] == host_id, 'keyboard takes focus from held pad')
        time.sleep(0.6)  # Longer than the D-pad repeat delay.
        assert g.ui()['nav_id'] == host_id
        pad_right(False)
        pad_right(True)
        g.wait(lambda: g.ui()['nav_id'] == connect_id, 'new pad press takes focus from held key')
        time.sleep(0.6)
        assert g.ui()['nav_id'] == connect_id
        g.pointer(host_rect)
        g.wait(lambda: g.ui()['hovered_id'] == host_id, 'mouse hovers Host while both navigation inputs remain held')
        status = g.status()
        assert status['imgui_wants_mouse'] and status['desktop_cursor'] and not status['imgui_draws_cursor']
        g.click(host_rect)
        g.wait(lambda: g.status()['online']['lobby_waiting'], 'one mouse click opens Host')
        assert not script_errors(g.inst), script_errors(g.inst)
        return {'host_id': host_id, 'connect_id': connect_id}
    finally:
        g.close()


def _native_draft(ctx):
    g = GUI(ctx, 'gui_native_draft')
    try:
        g.inst.bridge.call('menu', script='multiplayer_menu.as')
        time.sleep(0.25)
        g.key('Space')
        g.wait(lambda: g.status()['online']['lobby_waiting'], 'rendered Host')
        for _ in range(5):
            if g.ui()['nav_window'].startswith('Players'): break
            g.key('Right')
        assert g.ui()['nav_window'].startswith('Players')
        g.key('Right')  # Team picker to the slot options button.
        g.key('Space')
        g.wait(lambda: g.probe('seat_options') != '-1', 'open player options')
        g.key('Space')  # Open the profile selector inside the modal.
        g.key('Down')
        g.key('Space')
        g.wait(lambda: g.probe('new_profile_seat') != '-1', 'inline New Profile editor')
        field = g.ui()['nav_rect']
        g.click(field)
        g.inst.bridge.call('text', text='HoverDraft')
        g.wait(lambda: g.probe('new_profile_name') == 'HoverDraft', 'live text input')
        draft = g.probe('new_profile_name')
        active = g.ui()['active_id']
        # Create sits directly below the inline editor. Moving there must
        # preserve the current text and keep focus until the click.
        create = [field[0], field[3] + 6, field[0] + 48, field[3] + 24]
        g.pointer(create)
        assert g.probe('new_profile_name') == draft
        assert g.ui()['active_id'] == active, 'hover stole text input focus'
        image = g.shot('native_live_draft_hover')
        g.click(create)
        g.wait(lambda: g.probe('new_profile_seat') == '-1', 'clicking Create saves the live draft')
        assert g.status()['online']['players'][0]['name'] == draft
        assert not script_errors(g.inst), script_errors(g.inst)
        return {'draft': draft, 'screenshot': image}
    finally:
        g.close()


def _native_scroll(ctx):
    g = GUI(ctx, 'gui_native_scroll')
    try:
        g.inst.bridge.call('menu', script='multiplayer_menu.as')
        time.sleep(0.25)
        g.inst.bridge.call('virtual_pad', action='attach', slot=0)
        time.sleep(0.15)
        g.pad(0)
        g.wait(lambda: g.status()['online']['lobby_waiting'], 'controller chooses Host')
        # Open PvP and move across the mode row. The last archetype starts
        # outside the viewport and must scroll into view before activation.
        for button in (0, 14, 14, 14, 0, 14, 0):
            g.pad(button)
        for _ in range(8):
            g.pad(14)
        ui = g.ui()
        parent = next(w for w in ui['windows'] if w['name'].startswith('##lobby_browser/##archetypes_'))
        assert parent['max_scroll_x'] > 0 and parent['scroll_x'] == parent['max_scroll_x'], parent
        assert parent['rect'][0] <= ui['nav_rect'][0] < ui['nav_rect'][2] <= parent['rect'][2]
        g.pad(0)
        g.wait(lambda: g.ui()['nav_window'].startswith('##lobby_browser/##variants_'), 'enter variants')
        g.pad(1)
        g.wait(lambda: g.ui()['nav_id'] == ui['nav_id'], 'Back restores the selected mode card')
        g.pad(1)
        g.wait(lambda: g.ui()['nav_window'] == '##lobby_cards', 'return to Mode card')
        g.code('LobbySetSelection("com-wolfire-arena", "com-wolfire-arena", "Data/Levels/arenas/Magma_Arena.xml", false);')
        g.wait(lambda: g.probe('LobbyModeIsArena()') == 'true', 'Arena rules available')

        def settings_window(ui, name):
            return next((w for w in ui['windows'] if w['name'].startswith('##lobby_browser/##rules/' + name + '/')), None)

        g.pad(14)  # Mode -> Options
        g.pad(0)
        g.wait(lambda: settings_window(g.ui(), 'options'), 'options list')
        for _ in range(16):
            ui = g.ui()
            if ui['nav_id'] == zlib.crc32(b'##session', settings_window(ui, 'options')['id']):
                break
            g.pad(12)
        g.pad(0)
        g.wait(lambda: settings_window(g.ui(), 'hosting'), 'D-pad reaches hosting options')
        visited = []
        for _ in range(16):
            visited.append(g.ui())
            window = settings_window(visited[-1], 'hosting')
            if visited[-1]['nav_id'] == zlib.crc32(b'Public game', window['id']):
                break
            g.pad(12)
        assert window['max_scroll_y'] > 0 and window['scroll_y'] > 0, 'Down did not scroll to offscreen controls'
        assert visited[-1]['nav_id'] == zlib.crc32(b'Public game', window['id']), 'last hosting option is unreachable'
        image = g.shot('native_controller_scrolled')
        for _ in range(16):
            if g.ui()['nav_id'] == zlib.crc32(b'##lobby_ai', window['id']): break
            g.pad(11)
        top = settings_window(g.ui(), 'hosting')
        assert top['scroll_y'] < window['scroll_y'], 'Up did not scroll back toward the first option'
        assert g.ui()['nav_id'] == zlib.crc32(b'##lobby_ai', top['id']), 'first hosting option is unreachable'
        assert g.probe('GetLocalKeyboardPlayerIndex()') == '-1'
        assert g.probe('LobbyAddBot() && LobbyStart()') == 'true'
        _ready(g.inst, 'Magma_Arena.xml')
        g.pad(4)
        g.wait(lambda: g.status()['open_menu_players'] == [0], 'controller host opens its pause menu')
        assert not g.status()['grab_mouse'], 'controller-only pause captured the unassigned mouse'
        assert not script_errors(g.inst), script_errors(g.inst)
        return {'bottom_scroll': window['scroll_y'], 'navigation': visited, 'screenshot': image}
    finally:
        g.close()


def _lobby_reload(ctx):
    # Edit only this instance's copy of the menu while it is hosting a lobby.
    with tempfile.TemporaryDirectory() as directory:
        mod = Path(directory) / 'session-rules'
        shutil.copytree(Path(ROOT) / 'test/mods/session-rules', mod)
        relative = Path('Data/Scripts/lobby_reload_check.as')
        (mod / relative).parent.mkdir(parents=True, exist_ok=True)
        source = (Path(ROOT) / 'Data/Scripts/multiplayer_lobby.as').read_text()
        (mod / relative).write_text(source + '\nint ReloadGeneration() {return 1;}\n'
                                    'class ReloadState { JSONValue data; }\nReloadState@ saved = ReloadState();\n')
        g = GUI(ctx, 'gui_lobby_reload', mods=[str(mod)])
        try:
            assert g.probe('LobbyBeginHost()') == 'true'
            g.inst.bridge.call('menu', script=relative.name)
            g.wait(lambda: any(w['name'] == 'Players' for w in g.ui()['windows']), 'lobby roster')
            script = Path(g.inst.writedir) / 'Data/Mods/session-rules' / relative
            for generation in (1, 2):
                g.code(f'saved.data["record"] = {generation * 17};')
                script.write_text(script.read_text().replace(f'ReloadGeneration() {{return {generation};',
                                                            f'ReloadGeneration() {{return {generation + 1};'))
                # The engine compares modification times to whole seconds.
                stamp = int(time.time()) + generation
                os.utime(script, (stamp, stamp))
                # F5 is an engine shortcut. Release Dear ImGui's keyboard
                # navigation capture as a mouse user returning to the game would.
                x = 8 + generation
                g.pointer([x, 28, x, 28])
                g.key('F5')
                g.wait(lambda: g.probe('ReloadGeneration()') == str(generation + 1), 'changed lobby script reloaded')
                assert g.probe('saved.data["record"].asInt()') == str(generation * 17)
                assert g.probe('lobby_players.length()') == '1'
            assert 'Unknown app object type:' not in g.inst.log()
        finally:
            g.close()


def _check_edge_drag(g):
    width, height = map(int, g.probe('GetScreenWidth()+"|"+GetScreenHeight()').split('|'))
    left = (width - float(g.probe('screenMetrics.screenSize.x'))) / 2
    # Capture starts in unoccupied menu space. A held drag may leave the SDL
    # window and re-enter it on either side, even with a controller present.
    path = [(6, 24), (-8, 28), (12, 32), (width - 4, 34), (width + 8, 38),
            (width - 12, height - 8), (width - 12, height + 8), (width - 12, height // 3)]
    for x, y in path:
        g.pointer([x, y, x, y], 1)
        p = 'screenMetrics.GUIToScreen(imGUI.guistate.mousePosition)'
        seen_x, seen_y = map(float, g.probe(p+'.x+"|"+'+p+'.y').split('|'))
        for sent, seen, limit in ((x, seen_x + left, width), (y, seen_y, height)):
            edge = max(0, min(sent, limit - 1))
            assert min(sent, edge) - 1 <= seen <= max(sent, edge) + 1, (x, y, seen_x + left, seen_y)
        assert not g.status()['grab_mouse'], 'menu captured the pointer during a drag'
    g.pointer([x, y, x, y])
    status = g.status()
    assert status['cursor_visible'] and status['desktop_cursor'] and not status['imgui_draws_cursor']


def _main_button(g, name):
    g.wait(lambda: g.probe('controller_items.length() > 0') == 'true', 'main menu buttons')
    g.code('SetConfigValueString("test_gui_probe","missing");'
           'for(uint i=0;i<controller_items.length();++i){IMElement@ e=controller_items[i];'
           f'if(e.controllerItem.getMessage() !is null && e.controllerItem.getMessage().name == "{name}")'
           'SetConfigValueString("test_gui_probe",i+"|"+e.getScreenPosition().x+"|"+e.getScreenPosition().y+"|"+'
           'e.getSizeX()*screenMetrics.GUItoScreenXScale+"|"+e.getSizeY()*screenMetrics.GUItoScreenYScale);}SaveConfig();')
    bounds = g.stored_probe()
    assert bounds != 'missing', name
    index, x, y, w, h = map(float, bounds.split('|'))
    return int(index), [x, y, x + w, y + h]


def single_player_menu(ctx):
    """Go through the front door, then confirm the campaign runs without a host."""
    import json
    from .mode_settings_suite import ARENA, ARENA_MAP, SANDBOX_MAP, _probe
    from .newcampaign_local_suite import CAMPAIGN, FIRST, SECOND, _code, _skip

    g = GUI(ctx, 'single_player_menu')

    def offline(private_roster=False):
        status = g.status()
        net = status['online']
        assert not net['network_worker'] and not net['client'] and not net['peers']
        assert net['lobby_waiting'] != status['level_loaded']
        assert not net['bytes_in'] and not net['bytes_out']
        assert not net['single_player_setup']
        assert net['single_player_run'] == status['level_loaded']
        if private_roster or not status['level_loaded']:
            assert net['local_only'] and len(net['players']) == 1
        else:
            assert not net['active'] and not net['hosting'] and not net['players']
        if status['level_loaded']:
            assert status['local_players'] == 1 and not status['split_screen']

    def open_picker():
        play, button = _main_button(g, 'Play')
        join, _ = _main_button(g, 'Join')
        assert (play, join) == (0, 1)
        g.pointer(button)
        g.click(button)
        g.wait(lambda: g.ui()['nav_window'] == '##lobby_cards', 'single-player cards')
        windows = {w['name'] for w in g.ui()['windows']}
        assert '##lobby_browser' in windows, windows
        offline()

    def next_game(mode, campaign, path):
        g.inst.bridge.call('load_level', path='back_to_main_menu')
        g.wait(lambda: not g.status()['level_loaded'], 'return to main menu')
        open_picker()
        assert g.probe(f'LobbyChooseMode(LobbyDefaultMode("{mode}"))') == 'true'
        assert g.probe(f'LobbySetSelection(LobbyGetMode(),"{campaign}","{path}",false) && LobbyCanStart()') == 'true'
        offline()
        g.code('StartSelectedLobbyMap();')
        _ready(g.inst, path)

    try:
        g.inst.bridge.call('menu', script='mainmenu.as')
        assert g.probe('ProfileEdit("create","Solo","","") && ProfileEdit("set","Solo","outfit.rabbit","guard")') == 'true'
        open_picker()
        g.key('Escape')
        g.wait(lambda: all(w['name'] != '##lobby_cards' for w in g.ui()['windows']), 'Back to main menu')
        assert not g.status()['online']['single_player_setup']
        open_picker()
        g.key('Space')
        g.wait(lambda: g.probe('lobby_page==lp_games') == 'true', 'game choices')
        for game in ('Campaign', 'Arena', 'Survival', 'Workshop', 'PvP'):
            assert g.probe(f'LobbyDefaultMode("{game}")>=0') == 'true', game
        g.shot('single_player_games')
        g.key('Space')  # Campaign
        g.wait(lambda: g.probe('LobbySelectedMode()>=0 && LobbyGame(lobby_modes[LobbySelectedMode()])=="Campaign"')
               == 'true', 'campaign selected')
        # The general lobby permits direct chapter selection.
        g.code('for(uint i=0;i<lobby_modes.length();++i) if(lobby_modes[i].id=="'+CAMPAIGN+'") LobbyChooseMode(i);')
        assert g.probe('LobbyGetMode()') == CAMPAIGN
        assert g.probe('lobby_modes[LobbySelectedMode()].maps[1].unlocked') == 'true'
        assert g.probe('LobbySetModeSetting("progression",1) && LobbySaveVariant("Solo custom","Solo test") && '
                       'LobbySetModeSetting("progression",0) && LobbyApplyVariant("Solo custom") && '
                       'LobbyGetModeSetting("progression")==1 && LobbySetModeSetting("progression",0)') == 'true'
        # The order of installed campaigns can vary. Pin the authored opening
        # level and launch through the real Start card.
        assert g.probe(f'LobbySetSelection("{CAMPAIGN}","{CAMPAIGN}","Data/Levels/{FIRST}",false) && LobbyCanStart()') == 'true'
        offline()
        g.wait(lambda: g.ui()['nav_window'] == '##lobby_cards', 'return to cards')
        for _ in range(4):
            g.key('Right')
        ui = g.ui()
        cards = next(w for w in ui['windows'] if w['name'] == '##lobby_cards')
        assert ui['nav_id'] == zlib.crc32(b'##start', cards['id']), 'Start Game unreachable'
        g.key('Space')
        _ready(g.inst, FIRST)
        offline()
        g.wait(lambda: g.status()['dialogue_camera_control'], 'authored opening dialogue')
        _skip(g.inst)
        _code(g.inst, 'SendGlobalMessage("levelwin");')
        _ready(g.inst, SECOND)
        offline()

        next_game('Arena', ARENA, ARENA_MAP)
        offline()
        assert _probe(g.inst, 'GetCurrCampaignID()', 'level') == ARENA

        # Survival keeps its local slot for the wave director.
        next_game('Survival', '', SANDBOX_MAP)
        def wave():
            return any('survival_enemies' in c['teams'] and c['enabled'] for c in g.inst.bridge.state())
        g.wait(wave, 'first solo Survival wave')
        offline(private_roster=True)
        seed = _probe(g.inst, 'LobbyGetModeSetting("survival_seed")', 'level')
        assert _probe(g.inst, 'SessionSave(2)', 'level') == 'true'
        card = Path(g.inst.writedir, 'Data/SessionSaves/slot2.json')
        g.wait(card.is_file, 'single-player save')
        record = json.loads(card.read_text())
        assert record['single_player'] and not record['lobby'] and record['mode'] == 'survival'
        _code(g.inst, 'LobbyEndGame();')
        g.wait(lambda: not g.status()['level_loaded'] and g.status()['online']['lobby_waiting'],
               'End game returns to the private lobby')
        offline()
        assert g.probe('SessionLoad(2)') == 'true'
        _ready(g.inst, SANDBOX_MAP)
        g.wait(wave, 'resumed solo Survival wave')
        g.wait(lambda: _probe(g.inst, 'SessionCanSave()', 'level') == 'true', 'save restored')
        assert _probe(g.inst, 'LobbyGetModeSetting("survival_seed")', 'level') == seed
        offline(private_roster=True)
        assert not script_errors(g.inst), script_errors(g.inst)
        return {'passed': True, 'metrics': {'offline_levels': [FIRST, SECOND, ARENA_MAP], 'survival_map': SANDBOX_MAP}}
    finally:
        g.close()


def _legacy_focus(ctx):
    g = GUI(ctx, 'gui_main_menu_focus')
    try:
        g.inst.bridge.call('menu', script='mainmenu.as')
        g.inst.bridge.call('virtual_pad', action='attach', slot=0)
        g.wait(lambda: g.probe('controller_items.length() > 0') == 'true', 'main menu buttons')
        _check_edge_drag(g)
        index, settings = _main_button(g, 'Settings')
        hovered = f'controller_items[{index}].isMouseOver()'
        g.pointer(settings)
        assert g.probe(hovered) == 'true', 'parked pointer did not reach Settings'
        g.inst.bridge.call('virtual_pad', action='axis', slot=0, axis=1, value=5000)
        time.sleep(0.12)
        assert g.probe('GetMenuInputSource(0) == MenuMouse') == 'true', 'stick drift took focus'

        # Keep Down held throughout the handoffs. A stationary click should work
        # on the first try, even when the pad's selection is somewhere else.
        g.inst.bridge.call('virtual_pad', action='button', slot=0, button=12, down=True)
        time.sleep(0.12)
        assert g.probe('controller_active && GetMenuInputSource(0) == MenuController') == 'true'
        assert g.probe(hovered) == 'false', 'parked pointer retained its hover'
        g.key('Down')
        assert g.probe('!GetInputDown(0,"menu_down") && GetMenuInputSource(0) == MenuKeyboard') == 'true', 'held pad leaked into keyboard navigation'
        g.pad(11)
        assert g.probe('!GetInputDown(0,"menu_down") && GetMenuInputSource(0) == MenuController') == 'true', 'old Down resumed after a fresh Up'
        g.click(settings)
        g.wait(lambda: g.probe('controller_items.length() > 0 && controller_items[0].controllerItem.getMessage().name == "switch_category"') == 'true',
               'one click opens Settings')
        assert g.probe('current_screen') == 'Screen'
        assert g.probe('!controller_active && GetMenuInputSource(0) == MenuMouse') == 'true'
        assert not script_errors(g.inst), script_errors(g.inst)
        return {'opened': 'Settings'}
    finally:
        g.close()


def _legacy(ctx):
    g = GUI(ctx, 'gui_legacy_scroll_draft', level=LEVEL)
    try:
        wait_loaded(g.inst)
        g.wait(lambda: not g.status()['waiting_for_input'], 'loaded world ready')
        time.sleep(0.2)
        g.key('Escape')
        g.wait(lambda: g.status()['open_menu_players'] == [0], 'keyboard pause menu')
        g.player = 0
        g.inst.bridge.call('virtual_pad', action='attach', slot=0)
        _check_edge_drag(g)
        g.code('imGUI.receiveMessage(IMMessage("Settings"));')
        g.wait(lambda: g.probe('personal_settings') == 'true', 'settings page')
        g.code('SwitchSettingsScreen("Screen");')
        time.sleep(0.15)

        def numeric():
            g.code('for(uint i=0;i<gui_elements.length();++i){if(gui_elements[i].name=="textbox_screenwidth") {'
                   'TextboxNumeric@ f=cast<TextboxNumeric>(gui_elements[i]);'
                   'SetConfigValueString("test_gui_probe",f.query+"|"+f.element_open+"|"+f.unsaved_values);}}SaveConfig();')
            return g.stored_probe()

        def element_rect(name, slider=False):
            item = 'cast<Slider>(gui_elements[i]).slider_image' if slider else 'gui_elements[i].container'
            g.code('for(uint i=0;i<gui_elements.length();++i){if(gui_elements[i].name=="' + name + '") {'
                   'IMElement@ e=' + item + ';SetConfigValueString("test_gui_probe",'
                   'e.getScreenPosition().x+"|"+e.getScreenPosition().y+"|"+'
                   'e.getSizeX()*screenMetrics.GUItoScreenXScale+"|"+e.getSizeY()*screenMetrics.GUItoScreenYScale);}}SaveConfig();')
            x, y, width, height = map(float, g.stored_probe().split('|'))
            return [x, y, x + width, y + height]

        g.click(element_rect('textbox_screenwidth'))
        for key in ('1', 'Keypad 2', '3', 'Keypad 4'):
            g.key(key)
        assert numeric() == '1234|true|true', numeric()
        g.pointer(element_rect('Brightness', slider=True))
        g.code('for(uint i=0;i<gui_elements.length();++i) if(gui_elements[i].name=="Brightness")'
               ' SetConfigValueString("test_gui_probe",""+cast<Slider@>(gui_elements[i]).slider_image.isMouseOver());SaveConfig();')
        assert g.stored_probe() == 'true', 'fixture did not hover the slider'
        assert g.probe('active_slider') == '-1', 'hover captured a slider without a press'
        assert numeric() == '1234|true|true', 'hover ended/reset numeric entry'
        g.code('imGUI.receiveMessage(IMMessage("Settings_refresh"));')
        time.sleep(0.2)
        assert numeric() == '1234|true|true', 'settings rebuild lost a draft'
        g.code('IMMessage m("option_changed");m.addString("Window mode");m.addString("0");imGUI.receiveMessage(m);')
        time.sleep(0.2)
        assert numeric() == '1234|true|true', 'another option discarded numeric entry'
        draft_image = g.shot('legacy_numeric_draft_hover')
        g.key('Escape')
        assert numeric() == '1280|false|false', 'explicit cancel did not restore configured resolution'
        assert g.probe('personal_settings') == 'true', 'cancel also closed settings'
        g.code('this_ui.SendCallback("close");')
        g.wait(lambda: not g.status()['open_menu_players'], 'close P1 menu')
        g.inst.bridge.call('pointer', enabled=False)

        g.pad(0)
        g.wait(lambda: g.status()['local_players'] == 2, 'actual controller joins')
        g.key('Escape')
        g.wait(lambda: g.status()['open_menu_players'] == [0], 'keyboard opens its split-screen pause menu')
        _check_edge_drag(g)
        g.code('this_ui.SendCallback("close");')
        g.wait(lambda: not g.status()['open_menu_players'], 'close split-screen keyboard menu')
        g.inst.bridge.call('pointer', enabled=False)
        g.pad(4)  # Configured quit/menu button, SDL Back.
        g.wait(lambda: g.status()['open_menu_players'] == [1], 'joined controller opens its menu')
        g.player = 1
        g.pad(12)
        g.pad(0)
        g.wait(lambda: g.probe('personal_settings') == 'true', 'controller Settings')
        g.pad(12)
        g.pad(14)  # Leave the category column for the keybind list.
        down = []
        for _ in range(24):
            down.append(g.probe('show_keybinds_offset+"|"+GetCurrentControllerItemName()'))
            g.pad(12)
        assert '5|rebind_gamepad_1_grab' in down, 'Down skipped the hidden final bindings'
        key_image = g.shot('legacy_controller_last_bindings')
        up = []
        for _ in range(26):
            up.append(g.probe('show_keybinds_offset+"|"+GetCurrentControllerItemName()'))
            g.pad(11)
        assert '0|rebind_gamepad_1_up' in up, 'Up did not restore the first binding'

        # P2 has neither host nor leader authority: these are read-only rows.
        g.code('for(int n=0;n<4;++n) LobbyAddBot();', target='level')
        g.wait(lambda: len(g.status()['online']['players']) == 6, 'large roster')
        g.code('BuildPlayerTeamsMenu();')
        team_down = []
        for _ in range(10):
            team_down.append(g.probe('team_scroll_offset+"|"+GetCurrentControllerItemName()'))
            g.pad(12)
        assert any(item.startswith('3|team_row_5') for item in team_down), 'read-only Teams rows cannot scroll'
        team_image = g.shot('legacy_controller_teams_bottom')
        for _ in range(10):
            g.pad(11)
        assert g.probe('team_scroll_offset') == '0', 'Teams cannot scroll back up'
        assert not script_errors(g.inst), script_errors(g.inst)
        return {'numeric_draft': '1234', 'keybind_down': down, 'keybind_up': up,
                'teams_down': team_down,
                'screenshots': [draft_image, key_image, team_image]}
    finally:
        g.close()


def _controller_host_join(ctx):
    gui = GUI(ctx, 'controller_host_join')
    try:
        _main_button(gui, 'Play')
        gui.inst.bridge.call('virtual_pad', action='attach', slot=0)
        time.sleep(.3)
        gui.pad(12)
        gui.pad(0)
        gui.wait(lambda: gui.status()['online']['lobby_waiting'], 'controller opens Play')
        assert gui.probe('GetLocalKeyboardPlayerIndex()') == '-1'
        assert gui.probe('LobbyOpenToNetwork()') == 'true'
        guest = ctx.instance('controller_host_guest', keys={'mp_port': '26983'})
        try:
            guest.bridge.call('connect', ip='127.0.0.1:26982')
            gui.wait(lambda: len(gui.status()['online']['players']) == 2, 'network guest joins')
            selected = set()
            for _ in range(4):
                gui.pad(12)
                selected.add(gui.ui()['nav_id'])
            assert len(selected) > 1 and 0 not in selected, selected
        finally:
            guest.stop()
    finally:
        gui.close()


def pause_slider(ctx):
    return slider_drag(ctx, pause=True)


def slider_drag(ctx, pause=False):
    """Move a real menu slider with SDL coordinates at a non-integer UI scale."""
    g = GUI(ctx, 'pause_drag' if pause else 'settings_drag')
    try:
        if pause:
            from .mode_settings_suite import SANDBOX_MAP
            g.code(f'LobbyBeginHost();LobbySetSelection("survival","","{SANDBOX_MAP}",false);'
                   'SetConfigValueBool("player_invincible",true);LobbySetModeSetting("progression",0);LobbyStart();')
            _ready(g.inst, SANDBOX_MAP)
            g.key('Escape')
            g.wait(lambda: g.status()['open_menu_players'] == [0], 'host pause menu open')
            g.player = 0
            g.code('imGUI.receiveMessage(IMMessage("Settings"));')
            g.wait(lambda: g.probe('personal_settings') == 'true', 'pause settings open')
        else:
            g.inst.bridge.call('menu', script='main_menu_settings.as')
        g.code('SwitchSettingsScreen("Controls");SetConfigValueFloat("mouse_sensitivity",0.6325f);RefreshAllOptions();')
        g.wait(lambda: g.probe('current_screen') == 'Controls', 'mouse controls visible')
        g.code('for(uint i=0;i<gui_elements.length();i++){'
               'if(gui_elements[i].config_name!="mouse_sensitivity") continue;'
               'Slider@ slider=cast<Slider@>(gui_elements[i]);'
               'vec2 p=slider.parent.getScreenPosition();float scale=screenMetrics.GUItoScreenXScale;'
               'SetConfigValueString("test_gui_probe", ""+p.x+"|"+(p.y+slider.parent.getSizeY()*'
               'screenMetrics.GUItoScreenYScale*0.5f)+"|"+(slider.max_x_slide*scale)+"|"+'
               '(slider.slider_image.getSizeX()*scale*0.5f)+"|"+i);SaveConfig();}')
        left, y, span, radius, index = map(float, g.stored_probe().split('|'))
        origin = left + radius
        mid = round(origin + span / 2)

        def move(x, row, down):
            g.inst.bridge.call('pointer', x=x, y=round(row), buttons=int(down))
            # The bridge may answer before the menu has consumed the next SDL
            # frame. Synchronize on the input itself, never on the slider result.
            def arrived():
                sample = g.probe('screenMetrics.GUIToScreen(imGUI.guistate.mousePosition).x+"|"+'
                                 '(imGUI.guistate.leftMouseState == kMouseDown || '
                                 'imGUI.guistate.leftMouseState == kMouseStillDown)')
                px, pressed = sample.split('|')
                return abs(float(px) - x) < .5 and (pressed == 'true') == down

            g.inst.bridge.wait(arrived, 3, step=.04, what=f'pointer at {x}, held={down}')

        def position(x):
            observed = float(g.probe(f'cast<Slider@>(gui_elements[{int(index)}]).slider_value'))
            expected = max(0, min(1, (x-origin)/span))
            assert abs(observed - expected) * span < 1.5, (observed, expected, span, x, origin)
            config = float(g.probe('GetConfigValueFloat("mouse_sensitivity")'))
            assert abs(config - (.01 + 2.49*observed**2)) < .0002, (config, observed)

        # A new window can start at (0, 0), over the debug menu bar. Put
        # the cursor on the thumb before pressing so IMGUI can release it.
        move(mid+3, y, False)
        g.wait(lambda: not g.status()['imgui_wants_mouse'], 'pointer over the settings panel')
        # Grab a little off-centre. A fast jump, vertical deviation, many
        # single pixel steps, overshoot and reversal must keep the same offset.
        move(mid+3, y, True)
        assert int(g.probe('active_slider')) == int(index), (left, y, span, g.probe('imGUI.guistate.mousePosition.x'))
        for dx, dy in [(36, 0), (19, 5-round(y)), (-27, 106), *[(d, 8) for d in range(-26, -12)],
                       (int(span), -58), (int(span)-9, -58), (9, 30)]:
            move(mid+3+dx, y+dy, True)
            position(mid+dx)
        move(mid+8, y+40, False)
        assert g.probe('active_slider') == '-1'
        position(mid+5)
        move(mid+20, y, False)
        position(mid+5)
        # Click on the track, then drag it to its lower limit.
        x = round(origin + span*.82)
        move(x, y, True)
        position(x)
        move(round(left)-18, y, False)
        position(left-18)
        assert not script_errors(g.inst), script_errors(g.inst)
        return {'passed': True, 'metrics': {'track_px': span}, 'notes': []}
    finally:
        g.close()


def gui_navigation(ctx):
    metrics = {}
    try:
        metrics['slider'] = slider_drag(ctx)['metrics']
        _controller_host_join(ctx)
        metrics['native_focus'] = _native_focus(ctx)
        metrics['native_draft'] = _native_draft(ctx)
        metrics['native_scroll'] = _native_scroll(ctx)
        _lobby_reload(ctx)
        metrics['main_menu_focus'] = _legacy_focus(ctx)
        metrics['legacy'] = _legacy(ctx)
        return {'passed': True, 'metrics': metrics, 'notes': []}
    except Exception:
        return {'passed': False, 'metrics': metrics, 'notes': [traceback.format_exc()]}
