# Publishing Overdone

The source repository is [MikeECunningham/Overdone](https://github.com/MikeECunningham/Overdone).
The current release is **0.47.0**. See [VERSION](VERSION)
for the authoritative version, [FRIENDS.md](FRIENDS.md) for building and playing,
and [COMPILING.md](COMPILING.md) for dependency details.

Alpha.12 adds optional campaign and Arena XP, between-fight shops, persistent
loadouts and campaign loops. Arena fills small mode-managed matches with house
fighters. Campaign checkpoints keep defeated incidental guards behind the
party and recover stalled defeat objectives. The host can choose Legacy,
Weighted or Localized armor. Controllers can scroll menus with the right stick.
Alpha.13 updates shop meshes and locks enemy strength to gameplay boundaries.
Alpha.14 adds four armor materials, stealth upgrades and permission-aware menu pausing.
Alpha.15 adds host-local save cards, persistent lobby slots, selectable AI rates,
and an Arena shop after the match-winning camera. Protocol **16** synchronizes slot
assignments, new loadout choices and Nightmare scaling rates.
Alpha.16 packages Difficulty Scaling and Friendly Progression as default-enabled mods.
Protocol **17** checks gameplay mod network schemas and replicates mod lobby choices
and state. Save cards now carry per-mod save schemas. Linux Vulkan can render
ray-traced diffuse global illumination with the built-in denoiser. Distribute the matching
executable and Data overrides, including Data/Mods, to every participant.

Alpha.17 brings local and online play into one lobby, moves competitive map
presets into the PvP mod, and caches navigation meshes by map geometry.
It updates frame pacing and remote player interpolation, and fixes a crash
when the camera moves between areas with dense ground cover. All players
should use the same alpha and protocol **19**.

Alpha.18 adds a standalone Windows x64 download alongside the Linux package.
Windows finds Steam libraries on other drives, keeps its profile separate from
the original game, and accepts an explicit data or write directory. The desktop
packages keep protocol **19** and use the same gameplay scripts.

Alpha.19 starts new Windows installations on DirectX 12 and tries DirectX 11
if startup fails. It fixes compressed texture copies and keeps the DirectX 12
log when falling back. The multiplayer protocol remains **19**.

Alpha.20 fixes dark triangles that flashed on moving characters in DirectX 11
and 12. The Performance HUD now shows simulation ticks per second beside FPS.

Alpha.21 groups mods by source and finds installed Overgrowth Workshop mods
across Steam libraries. Use **Mods → Sources** to add folders or rescan after a
download. Automatic ledge grab starts off for new profiles.

Alpha.22 improves support for older Workshop maps, including levels with
unusual object IDs, converted textures and custom paths. Missing dependencies
now produce more useful messages. Save cards can reopen more mod levels.

Alpha.23 adds Insane difficulty, new bot training and three tactical upgrades
for the scaling director. Arena can generate a fresh field between matches.
Survival, PvP, Freeplay and Build can use generated fields and landscapes.
Players need matching builds with protocol **20**. Leave the older Overhaul
mod disabled to use the new AI.

Alpha.24 adds a party ready check, spectators, a match recap and configurable
revival. The scaling director can buy individual ranks in five combat skills.
Players need matching builds with protocol **21**.

Alpha.25 fixes a script error when pressing **Start Game** to open a mod's
menu. It uses protocol **21**.

In 0.42.0, you can bring friends and bots into mod campaigns marked for
single-player. Survival builds waves from the battery and wave number.
With Scaling enabled, you can adjust budget growth and purchase costs
separately. Protocol **22** carries the new Director settings, mod wallets
and stat modifiers.

In 0.43.0, Survival prepares the next wave during the countdown. Large maps
reuse more of their scenery and character data. Pausing during a hit now
holds the camera steady. The engine still uses protocol **22**. Survival
1.8.0 uses network schema **15**, so update the mod with the game.

In 0.44.0, the engine spends less time passing events between characters
and scripts. Mods can handle typed actor events alongside existing messages.
Saved variants remember the difficulty preset and Survival seed rules.
Players should update together. The network protocol remains **22**.

In 0.45.0, the PvP map variants have hand-placed bases and objectives.
Generated maps and custom builds can choose sites on dry, accessible ground.
Survival waves can approach across larger height differences. This release
also fixes an AngelScript cleanup error in short-circuited conditions.
Players should update together. The network protocol remains **22**.

In 0.45.1, Vulkan ray tracing skips scenery outside its draw range.
This improves frame rates on densely wooded maps. Objects behind the
camera can still cast shadows and appear in reflections. The network
protocol remains **22**.

In 0.46.0, Wolfire Survivors brings continuous spawns to Survival. Levels
and shop purchases can run together. Dynamic archetype lets the Director
promote enemies from Casual up to the selected difficulty. Manual saves
now appear in a scrollable grid. Update the whole party to protocol **23**.

In 0.46.1, Survival saves preserve the battlefield mid-battery, including
fallen allies and loose weapons. Enemies with dynamic archetypes wait for
their assigned rank before using Insane tactics. You can delete your own
map and ruleset variants. Deleting a variant or save asks for confirmation.
The network protocol remains **23**.

In 0.46.2, the host can open the lobby to online players from below the
roster. A failed connection returns you to Join. PvP counter-throws keep
the camera with the player being thrown and release stale attachments.
The network protocol remains **23**.

In 0.47.0, Survival and Wolfire Survivors have separate mode cards and
rulesets. Choose which rewards pay coins or XP and whether you can shop
during a fight. Co-op companions seek better weapons and sheathe what
they can carry. The network protocol stays at **23**. The bundled gameplay
mods have new network versions, so update the whole party together.

## Versioning

`VERSION` identifies this fork, independently of the optional Overhaul mod.
CMake embeds it into the executable. The game displays the fork version and
Git build metadata; multiplayer checks the fork version and the separately
maintained local-multiplayer protocol revision.

- Use `0.45.0-alpha.1`, `0.45.0-alpha.2`, etc. for testing builds.
- Bump `VERSION` for each distributed revision. Ship the matching scripts and
  shaders with that executable; a matching number cannot detect files someone
  manually replaced afterward.
- Bump the central protocol revision when changing the network format or its
  interpretation. Keep the same version and protocol on Windows and Linux
  builds made from the same release commit.
- Keep the upstream asset/mod compatibility version (`0.41.36`) separate from
  the fork's release number. Publishing a new fork tag must not change which
  existing assets and mods the engine accepts.
- `BUILD_ID=-1` means a local/development build identifier. It does **not** mean
  the compiler used Debug optimization. If assigning a release `BUILD_ID`, use
  a consistent value for tracing artifacts back to their release build. Network
  compatibility is determined by the fork version and protocol, not that ID.

Once a release commit has passed its checks, create its corresponding version
tag, such as `v0.45.1`. Attach the tested artifacts to that GitHub release.
Mark testing builds as prereleases.
Do not move a published tag to different code; publish another version instead.

## What the current builds contain

The Linux build used during development is already **Release**, with `-O3` and
`-DNDEBUG`. It also retains debugging symbols and frame pointers for useful
crash reports. Symbols increase the file size; they do not turn it into an
unoptimized Debug build. Unit tests and the opt-in localhost test bridge are
still compiled in. The bridge runs only when explicitly requested.

The current configuration is the **standalone GameNetworkingSockets** flavor.
It supports direct-IP multiplayer. It has Steamworks disabled, so it does not
provide Steam friends, lobby discovery, invites or Valve relays. Buying the
Steam game provides the assets but does not enable those features in a build.

An optimized executable is one part of a release. Portable dependency packaging,
clean-machine installation and Steam-specific behavior are separate checks.

## Release procedure

1. **Freeze a revision.** Review and commit the source, scripts, shaders, version
   and documentation. Build every artifact from that same commit.
2. **Build in a clean directory.** Use Release configuration and an agreed
   platform/runtime baseline. Keep standalone and Steamworks builds in separate
   directories. Do not use a developer's absolute `AUX_DATA` path as the only
   way for a distributed package to locate assets; provide a launcher using
   `--game-data` and the player's own Overgrowth installation.
3. **Run automated checks.** For a Linux build and a machine with the commercial
   assets and a working display:

   ```sh
   ./Build/OvergrowthOnline.bin.x86_64 --run-unit-tests --no-dialogues
   python3 Tools/ogmp.py suite smoke
   python3 Tools/ogmp.py suite party
   python3 Tools/ogmp.py run local_lobby lobby_lifecycle player_menus mode_teams
   python3 Tools/ogmp.py run lobby_authority lobby_rollback stucco_solo cave_spawns loose_weapon_playback
   python3 Tools/ogmp.py run newcampaign_local newcampaign_roles newcampaign_main_removal
   python3 Tools/ogmp.py run newcampaign_cinematic_retry
   python3 Tools/ogmp.py run lobby_bots roster_bots_arena bot_migration
   python3 Tools/ogmp.py run lobby_role_ui connection_cancel
   python3 Tools/ogmp.py run difficulty_ui difficulty_hud mode_settings_lobby mode_challenge
   python3 Tools/ogmp.py run performance_solo campaign_equipment campaign_menu_resume
   python3 Tools/ogmp.py run session_slots session_saves session_saves_solo arena_saves
   python3 Tools/ogmp.py run difficulty_rates progression_weapons_xp ice_cliffs_retries
   python3 Tools/ogmp.py run gameplay_mods session_mod_state
   python3 Tools/ogmp.py run solo_kill_camera overhaul_solo_kill_camera
   ```

   Close a normally running game before using the test runner. Repeat relevant
   rendering tests with `OGMP_KEYS=renderer=vulkan`. On ray-query hardware,
   exercise the final frame with `python3 Tools/ogmp.py run vk_ray_tracing`. Builds with
   NVIDIA NRD should also pass `python3 Tools/ogmp.py run vk_nrd`, which checks GPU
   dispatches and the effect on the final frame. Enable the installed Vulkan
   validation layer when checking synchronization. Windows uses the executable
   under `Build/Release/` and the same Python test runner.
4. **Test the packaged layout.** Use a fresh profile and a clean machine/VM with
   its own game assets. Check asset discovery, first launch, OpenGL/Vulkan,
   controller reconnects, independent menus, mixed local/remote players,
   mode-managed/forced teams, campaign chapter progression with a retained party,
   joining during dialogue, End game and another match.
5. **Package only redistributable content.** Include the executable, this fork's
   data overrides, needed runtime libraries, launcher/instructions and license
   notices. Keep symbols as a separate diagnostic artifact if desired. Exclude
   purchased game assets, profiles, caches and SDK source.
6. **Publish and test the download.** Attach per-platform/per-networking-flavor
   archives to a versioned GitHub release. Download the uploaded artifact
   and test it, rather than only testing the build directory.

### Windows x64 packages

Build from a clean checkout on Windows with Visual Studio 2022, the C++ desktop
tools and [stable Rust for x64 MSVC](https://rustup.rs/). Leave Steamworks, proprietary SDKs and the local game data path out.

~~~powershell
cmake -S Projects -B Build -G "Visual Studio 17 2022" -A x64 -DBUILD_OGDA=OFF -DENABLE_STEAMWORKS=OFF -DENABLE_GAMENETWORKINGSOCKETS=ON -DAUX_DATA:PATH= -DOPEN_CONSOLE=OFF -DDEPLOY=ON
cmake --build Build --config Release --target Overgrowth --parallel 3
$tests = Start-Process .\Build\Release\OvergrowthOnline.exe -ArgumentList "--run-unit-tests","--no-dialogues" -PassThru -Wait -NoNewWindow
if ($tests.ExitCode) { throw "Engine tests failed" }
~~~

Transfer only the executable to the matching clean checkout on Linux. Use the
POSIX x64 MinGW-w64 toolchain with CMake, Ninja, Python 3, git, curl and zip.
The runtime script builds the shader and codec DLLs from pinned sources and
collects dependency notices. The packager checks the Git revision and x64
imports and includes only reviewed files.

~~~sh
bash Tools/package/windows_runtime.sh /tmp/overdone-x64-runtime
name="Overdone-$(cat VERSION)-windows-x86_64"
python3 -B Tools/package/windows.py /tmp/OvergrowthOnline.exe /tmp/overdone-x64-runtime "dist/$name"
(cd dist && zip -qr "$name.zip" "$name")
~~~

Extract the ZIP in a new folder and test automatic Steam discovery, an explicit
game path, level loading and multiplayer. Ship the [Windows instructions](Tools/package/PLAY-WINDOWS.md)
in the ZIP. Keep the build separate from the Steam launcher replacement.

### Linux x86-64 packages

Use a clean checkout on Ubuntu 24.04 with the [Linux build dependencies](COMPILING.md#linux)
and `patchelf`. Prepare the [shader runtime](COMPILING.md#optional-vulkan-shader-runtime)
before configuring. Use empty SDK paths and leave `AUX_DATA` empty so no installation
path is compiled into the game.

```sh
cmake -S Projects -B Build -DCMAKE_BUILD_TYPE=Release -DBUILD_OGDA=OFF \
    -DENABLE_STEAMWORKS=OFF -DENABLE_GAMENETWORKINGSOCKETS=ON -DAUX_DATA=""
cmake --build Build --target Overgrowth --parallel 6
name="Overdone-$(cat VERSION)-linux-x86_64"
python3 -B Tools/package/linux.py Build "dist/$name"
"dist/$name/overdone" --run-unit-tests --no-dialogues
cd dist
tar --sort=name --mtime="@$(git log -1 --format=%ct)" --owner=0 --group=0 \
    --numeric-owner --format=gnu --mode='u+rw,go+r,go-w,a+X' -cf - "$name" | gzip -n -8 > "$name.tar.gz"
sha256sum "$name.tar.gz" > SHA256SUMS
```

The packager checks the revision and SDK flags, strips a copy of the executable
and copies only reviewed game files, notices, glslang, protobuf and SDL2_net.
Keep the original build for debugging. Run the developer tests in the build
environment. Two FreeType tests read `Libraries/imgui-1.85/misc/fonts/Roboto-Medium.ttf`
at the compiled source path. Players do not need that test font.

Download the published files, run `sha256sum --check SHA256SUMS` and extract
into a fresh directory. Check `ldd OvergrowthOnline.bin.x86_64` there and use
the [play guide](Tools/package/PLAY.md) to test the launcher against an installed
game. Confirm both OpenGL and Vulkan can load a level.

### Continuous integration

Branch pushes and pull requests build the standalone x64 client and run the
engine tests on Ubuntu 24.04, Fedora, Steam Linux Runtime 4 and Windows Server
2022. The Windows job also exercises Direct3D using WARP. The Steam runtime
job tests the Linux SDK environment with standalone networking. It requires
no Steamworks credentials or game data.

The source checks cover package contents, the launcher, texture worker
synchronization and static analysis of networking and mod loading. Formatting
uses clang-format 18 on changed C and C++ lines under `Source`. To preview the
same check for a branch locally, run
`git-clang-format-18 --diff --binary clang-format-18 --style file --extensions c,cc,cpp,cxx,h,hpp origin/main HEAD -- Source`.

Run the asset-dependent gameplay and clean-machine checks above before
publishing. Tags and release uploads remain separate from these workflows.

`Tools/package/make_package.py` is a Windows-specific packaging prototype. It
contains machine-specific paths and requires shader-cache preparation.
Run `python3 Tools/package/check_content.py` before packaging. The configure/build
batch files also contain machine-specific paths. `DO_DIST_ARCHIVE` is an older
binary/library archive step and does not supply this fork's complete overlay.
These scripts need adaptation before use; the generic CMake commands in
[FRIENDS.md](FRIENDS.md) avoid those hardcoded build paths.

## Steam friends, invites and relays

The source already implements Steam friends, public/friends-only lobbies,
invites, rich presence and Steam-backed P2P networking. The missing work for this
fork is building, packaging and testing that flavor on the target platforms.
No Steamworks SDK is currently installed in the development checkout, and the
recent multiplayer tests used standalone UDP.

Download the SDK through Valve's [Steamworks SDK page](https://partner.steamgames.com/doc/sdk)
and accept its terms. Keep it outside Git, for example at
`Proprietary/steamworks/sdk`. Use headers and runtime libraries from the **same**
SDK release. Do not combine current headers with the old Steam runtime already
present under `Libraries/Linux`. Valve permits distribution of the SDK's
designated redistributable binaries under its
[SDK access agreement](https://partner.steamgames.com/documentation/sdk_access_agreement?l=english);
that is separate from publishing the SDK source.

The following Linux configuration is a starting point, **not a verified Steam
release recipe**:

```sh
cmake -S Projects -B Build_steam \
    -DCMAKE_BUILD_TYPE=Release -DBUILD_OGDA=OFF \
    -DENABLE_STEAMWORKS=ON \
    -DSTEAMWORKS_SDK="/absolute/path/to/sdk" \
    -DOVERGROWTH_SHADER_RUNTIME_DIR="$PWD/Build/Dependencies/gpu/runtime" \
    -DAUX_DATA="/path/to/SteamLibrary/steamapps/common/Overgrowth"
cmake --build Build_steam --parallel 6
```

For Windows, use the generic Visual Studio CMake configuration in `FRIENDS.md`
with a separate `Build_steam` directory and the same Steamworks/SDK options,
then build with `--config Release`. An SDK version must be recorded once a
successful Steam build has been tested.

Valve's [API overview](https://partner.steamgames.com/doc/sdk/api) describes the
required Steam runtime: `steam_api64.dll` on Windows or `libsteam_api.so` on
Linux. Linux's current CMake path links the SDK library but does not finish
runtime copying/launcher setup, so packaging must supply the matching library
in a directory the loader actually searches.

The existing integration assumes Overgrowth's App ID **25000**. Steam must be
running with the appropriate game license and application context. Merely
starting the standalone executable from a Steam shortcut does not add missing
Steamworks code. For development, Valve documents `steam_appid.txt` in the
working directory; this project's `--working-dir` option changes that directory.
For an actual Steam-depot release, follow Valve's instructions to omit that
development override and use the launch-provided App ID. A separate Steam
product requires its own application setup and the necessary distribution
rights; this repository is not permission to publish under Wolfire's app.

Before labeling a Steam build ready, test with **two Steam accounts on two
machines**: overlay, friend discovery, invitations while the game is running,
invitation launch when it is closed, lobby entry before loading, relay/P2P
connectivity without manual port forwarding, multiple local players per peer,
End game and reconnect. Test Windows/Linux together if distributing both.
Closed-game invites must launch the fork rather than the stock executable;
the existing Windows launcher illustrates that requirement but is not a
finished Linux solution.

Standalone GameNetworkingSockets does not include Valve relay access. See
Valve's [Steam Datagram Relay documentation](https://partner.steamgames.com/doc/features/multiplayer/steamdatagramrelay)
for how Steam-backed P2P and relay services fit together.
