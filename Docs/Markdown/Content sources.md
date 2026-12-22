# Content and mod credits

[Wolfire’s code release](https://github.com/WolfireGames/overgrowth#overgrowth) separates the open-source engine from the game data. Install Overgrowth on each machine. The project uses paths to the player’s own models, animations, textures, sounds and maps. The engine and mod scripts can change how those assets behave locally.

## Insane difficulty

The [combat scripts](../../Data/Scripts/ai) adapt crxhvrd’s [Insane AI in Overgrowth Online 0.52](https://github.com/crxhvrd/overgrowth-online/tree/e0aabb9037d85d9c0a859997cdb6886f81e1313a/Data/Scripts/ai) under Apache 2.0. Our changes include per-seat training, director purchases, multiplayer settings and controller handoffs.

## Optional AI integrations

- **Overhaul** by crxhvrd. [Overgrowth Online](https://github.com/crxhvrd/overgrowth-online#license) publishes its code under Apache 2.0 unless otherwise noted. Our [optional copy](../../mod/overgrowth-online/NOTICE.txt) includes the scripts, actor references and a new thumbnail. The battle menu filters missing map files and uses installed scenarios when it finds no clean maps. The weather controller requests the installed rain and snow particles.
- [**Dynamic AI Aggression**](https://steamcommunity.com/sharedfiles/filedetails/?id=1241215386) by dDefinder. The adapter observes defensive and group waits while the original script runs. It advances those counters in response to the host’s scaling settings.
- [**Smarter Deaths**](https://steamcommunity.com/sharedfiles/filedetails/?id=3506649883) by PuppyGirlIsla. The adapter supplies scaled minimum and maximum recovery times to the installed level hook. It respects a wake-up time set explicitly by a map author.

The [mod manifest](../../Data/Mods/og-online-scaling/mod.xml) names the supported versions. The [AI adapter](../../Data/Mods/og-online-scaling/Data/Scripts/scaling_ai_adapters.as) and [XP observer](../../Data/Mods/og-online-scaling/Data/Scripts/scaling_overhaul_xp.as) use identifiers and state exposed at runtime. Neither writes to a user’s mod files. Obtain the two Workshop mods from their authors. Ask the authors before distributing their work or modified copies.

## Keeping releases separate from local content

Run `python3 Tools/package/check_content.py` from the checkout before packaging. Use the packaging tools on tracked files. A copy of a developer’s working directory may include installed content, local maps and caches ignored by Git.

* **Map builds.** The editor can save the whole level, including existing placements, terrain references and a parent name. A `VariantOf` element alone does not make the file a patch. Keep saves, level exports, reflection captures and navigation meshes local. The built-in Bare and PvP variants apply rules to the installed level when loading it.
* **Items.** The [objective blade](../../Data/Items/heavenly_blade.xml) names an installed item with `base_item` and replaces only the specified top-level sections. Use one item stem from `Data/Items` without a path or file extension. The installed item supplies the model, animations, grip and attacks.
* **Editor tools.** The Blender importer and exporter are separate from Wolfire’s example rig. The original [Blender tools directory](https://github.com/WolfireGames/overgrowth/tree/main/Data/BlenderScript/2.93) is available from Wolfire.
* **Artwork.** Gameplay screenshots illustrate features. The optional mod and test thumbnails use original vector designs under `ArtSource`. The SDK and runtime packages exclude personal levels and arbitrary Workshop content.
