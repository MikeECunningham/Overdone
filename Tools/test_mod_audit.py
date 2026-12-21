"""Isolated inventory fixtures. No game installation or subscriptions needed."""
from pathlib import Path
import tempfile
import unittest

import mod_audit


def write(file, text):
    file.parent.mkdir(parents=True, exist_ok=True)
    file.write_text(text, encoding="utf-8")


class InventoryTests(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.engine = self.root / "engine"
        self.local = self.root / "local"
        self.workshop = self.root / "workshop"
        write(self.engine / "Data/Scripts/aschar.as", "")

    def test_legacy_manifest_comments_and_script_literals(self):
        folder = self.local / "a"
        write(folder / "mod.xml", """<? xml version="1.0"?>
            <Mod><Id>a</Id><Campaign is_linear=false>
              <!-- <Level>example.xml</Level> -->
              <Level>test\t.xml</Level><Level path="Data/Custom/a/Levels/b.xml"/>
            </Campaign><LevelHookFile>Data/Scripts/a.as</LevelHookFile></Mod>""")
        write(folder / "Data/Scripts/a.as", """
            // GetSavedLevel("unused")
            /* CreateObject("Data/Objects/unused.xml"); */
            string text = "rand() // SendUpdateState()";
            uint choice = LichRandom("test", 1);
            CreateObject("Data/Objects/item.xml");
        """)
        result = mod_audit.audit([self.local, folder], self.engine)
        self.assertEqual(result["warnings"], [])
        mod, = result["mods"]
        self.assertEqual(mod["levels"], ["Data/Levels/test.xml", "Data/Custom/a/Levels/b.xml"])
        self.assertEqual(mod["hooks"], ["Data/Scripts/a.as"])
        self.assertEqual(mod["calls"], {"random": 1, "timeline": 1, "objects": 1})
        self.assertEqual(mod["named_saves"], [])
        self.assertEqual(mod["unresolved"], ["Data/Objects/item.xml"])

    def test_replay_settings_are_scoped_to_their_map(self):
        folder = self.local / "maps"
        write(folder / "mod.xml", "<Mod><Id>maps</Id></Mod>")
        levels = folder / "Data/Levels"
        write(levels / "hills.xml", "<Level/>")
        write(levels / "town.xml", "<Level/>")
        write(levels / "town.replay.json",
              '{"strings":[{"record":"world","key":"population"}]}')
        write(levels / "hills.replay.json", '{"strings":[{"record":"world"}]}')
        write(levels / "old.replay.json", '{"strings":[]}')
        fields = mod_audit.audit([self.local], self.engine)["mods"][0]["replay_inputs"]
        self.assertEqual(fields["Data/Levels/town.replay.json"]["strings"],
                         [{"record": "world", "key": "population"}])
        self.assertIn("warning", fields["Data/Levels/hills.replay.json"])
        self.assertIn("warning", fields["Data/Levels/old.replay.json"])

    def test_level_scripts_follow_relative_paths_and_includes(self):
        a, b = self.local / "map", self.workshop / "rules"
        write(a / "mod.xml", '<Mod><Id>map</Id><Level path="test.xml"/></Mod>')
        write(a / "Data/Levels/test.xml", """
            <Script>multiplayer.as</Script>
            <PCScript>Data/Scripts/host.as</PCScript>
            <NPCScript>actors/enemy.as</NPCScript>
            <!-- <Script>missing.as</Script> -->""")
        write(a / "Data/Scripts/multiplayer.as",
              '// #include "missing.as"\n#include "actors/score.as"\n')
        write(b / "mod.xml", '<Mod><Id>rules</Id></Mod>')
        paths = ["Data/Scripts/host.as", "Data/Scripts/actors/enemy.as",
                 "Data/Scripts/actors/score.as"]
        for path in paths:
            write(b / path, "")
        result = mod_audit.audit([self.local, self.workshop], self.engine)
        pack = next(m for m in result["mods"] if m["id"] == "map")
        self.assertEqual(pack["level_candidates"]["Data/Levels/test.xml"],
                         {path: ["rules"] for path in paths})
        self.assertEqual(pack["unresolved"], [])

    def test_explicit_contracts_and_candidate_paths_are_distinct(self):
        write(self.engine / "Data/Mods/a/mod.xml", """<Mod><Id>provider</Id>
            <Session><OnlineAdapter mod="custom" version="1.0"/></Session></Mod>""")
        a, b = self.local / "one", self.workshop / "123"
        write(a / "mod.xml", """<Mod><Id>custom</Id><Version>1.0</Version>
            <ModDependency><Id>required</Id><Version>3</Version></ModDependency></Mod>""")
        write(b / "mod.xml", """<Mod><Id>possible</Id><SupportsOnline>true</SupportsOnline>
            <Session network_version="2" save_version="4"/></Mod>""")
        write(a / "Data/Scripts/AsChar.as", 'Load("Data/items/Pick.xml");')
        write(b / "Data/Scripts/aschar.as", "")
        write(b / "Data/Items/pick.xml", "<Item/>")
        write(a / "Data/Levels/a.xml", '<!-- path="Data/items/ignored.xml" -->')
        result = mod_audit.audit([self.local, self.workshop], self.engine)
        self.assertEqual(result["warnings"], [])
        one, two = result["mods"]
        self.assertEqual(one["entry_points"], ["Data/Scripts/AsChar.as"])
        self.assertEqual(one["conflicts"], {"Data/Scripts/AsChar.as": ["possible"]})
        self.assertEqual(one["requires"], [{"id": "required", "version": "3"}])
        self.assertEqual(one["candidates"], {"Data/items/Pick.xml": ["possible"]})
        self.assertEqual(one["unresolved"], [])
        self.assertEqual(one["adapters"], ["provider"])
        self.assertFalse(one["online"])
        self.assertTrue(two["online"])
        self.assertEqual(two["session"], {"network_version": "2", "save_version": "4"})
        write(a / "mod.xml", "<Mod><Id>custom</Id><Version>1.1</Version></Mod>")
        self.assertEqual(mod_audit.audit([a], self.engine)["mods"][0]["adapters"], [])

    def test_script_level_and_stale_path_are_leads_only(self):
        one, two = self.local / "one", self.local / "two"
        write(one / "mod.xml", "<Mod><Id>map</Id><Level>listed.xml</Level></Mod>")
        write(two / "mod.xml", "<Mod><Id>items</Id></Mod>")
        write(one / "Data/Scripts/launch.as", """
            // LoadLevel("Data/Levels/backup.xml");
            LoadLevel("Data/Levels/listed.xml");
            string path = "Data/Levels/variant.xml";
        """)
        write(one / "Data/Levels/backup.xml", "<Level/>")
        write(one / "Data/Levels/listed.xml", "<Level/>")
        write(one / "Data/Levels/variant.xml", """
            <Model>Data/Old/Bridge.obj</Model>
            <Item path="Data/Items/fork.xml" />
        """)
        write(one / "Data/Models/bridge.obj", "")
        write(two / "Data/Items/fork.xml", "<Item/>")
        result = mod_audit.audit([self.local], self.engine)["mods"][0]
        self.assertEqual(result["levels"], ["Data/Levels/listed.xml"])
        self.assertEqual(result["script_levels"], ["Data/Levels/variant.xml"])
        self.assertEqual(result["unresolved"], ["Data/Old/Bridge.obj"])
        self.assertEqual(result["other_locations"], {"Data/Old/Bridge.obj": ["Data/Models/bridge.obj"]})
        self.assertEqual(result["level_candidates"], {
            "Data/Levels/variant.xml": {"Data/Items/fork.xml": ["items"]},
        })

    def test_conflicting_sources_and_malformed_manifests(self):
        for folder in ("one", "two"):
            write(self.local / folder / "mod.xml", "<Mod><Id>duplicate</Id></Mod>")
        write(self.local / "bad/mod.xml", "<Mod>")
        write(self.local / "invalid/mod.xml", "<Mod/>")
        write(self.local / "dtd/mod.xml", "<!DOCTYPE Mod><Mod><Id>bad</Id></Mod>")
        result = mod_audit.audit([self.local, self.workshop], self.engine)
        self.assertEqual(len(result["mods"]), 2)
        self.assertIn("Multiple folders provide duplicate", result["warnings"])
        self.assertEqual(len(result["warnings"]), 5)

    def test_converted_images_resolve_without_the_originals(self):
        a, b = self.local / "map", self.workshop / "textures"
        write(a / "mod.xml", "<Mod><Id>map</Id></Mod>")
        write(b / "mod.xml", "<Mod><Id>art</Id></Mod>")
        write(a / "Data/Levels/demo.xml",
              '<Layer color="Data/Terrain/a.tga" normal="Data/Terrain/b.png"/>')
        write(a / "Data/Terrain/b.png_converted.crn", "")
        write(b / "Data/Terrain/A.tga_converted.dds", "")
        level, _ = mod_audit.audit([a, b], self.engine)["mods"]
        self.assertEqual(level["candidates"], {"Data/Terrain/a.tga": ["art"]})
        self.assertFalse(level["unresolved"])


    def test_per_level_candidates_follow_cycles_and_only_unique_providers(self):
        a, b, c = self.local / "map", self.workshop / "art", self.workshop / "paint"
        write(a / "mod.xml", "<Mod><Id>map</Id><Level>one.xml</Level><Level>two.xml</Level></Mod>")
        write(b / "mod.xml", "<Mod><Id>art</Id></Mod>")
        write(c / "mod.xml", "<Mod><Id>paint</Id></Mod>")
        write(a / "Data/Levels/one.xml", r'<EnvObject type_file="Data\Objects\house.xml"/>')
        write(a / "Data/Levels/two.xml", "<Level/>")
        write(b / "Data/Objects/house.xml", '<Model>Data/Objects/house.xml</Model>'
              '<ColorMap>Data/brick.tga</ColorMap><Sub>Data/water.xml</Sub>')
        write(b / "Data/water.xml", "<Water/>")
        write(c / "Data/water.xml", "<Water/>")
        write(c / "Data/brick.tga_converted.dds", "")
        level, _, _ = mod_audit.audit([a, b, c], self.engine)["mods"]
        self.assertEqual(level["level_candidates"], {"Data/Levels/one.xml": {
            "Data/Objects/house.xml": ["art"], "Data/brick.tga": ["paint"],
        }})

    def test_unlisted_level_and_external_shader(self):
        a, b = self.local / "map", self.workshop / "art"
        write(a / "mod.xml", "<Mod><Id>map</Id><!-- <Level>x.xml</Level> --></Mod>")
        write(b / "mod.xml", "<Mod><Id>art</Id></Mod>")
        write(a / "Data/Levels/x.xml",
              '<Object><ShaderName>water #TANGENT</ShaderName></Object>')
        write(a / "Data/Levels/x.nav.xml", "<Nav/>")
        write(b / "Data/GLSL/water.vert", "")
        write(a / "Data/Scripts/demo.as", """
            save_file.GetSavedLevel("custom_key");
            save_file.GetSavedLevel(level_name);
            GetRawControllerInputs(0);
            float now = ImGui_GetTime();
            // StartStopwatch();
        """)
        level, _ = mod_audit.audit([a, b], self.engine)["mods"]
        self.assertEqual(level["levels"], [])
        self.assertEqual(level["other_level_xml"], ["Data/Levels/x.xml"])
        self.assertEqual(level["named_saves"], ["custom_key"])
        self.assertEqual(level["calls"]["raw_input"], 1)
        self.assertEqual(level["calls"]["timer"], 1)
        self.assertEqual(level["candidates"], {"Data/GLSL/water.vert": ["art"]})
        self.assertEqual(level["unresolved"], ["Data/GLSL/water.frag"])


if __name__ == "__main__":
    unittest.main()
