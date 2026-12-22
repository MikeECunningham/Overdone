# Playing Overdone with friends

Install Overgrowth on each computer and use the same revision of Overdone on each one. These instructions use direct connections. See the [release guide](RELEASE.md) for packaging and Steam integration.

## Windows download

Download the Windows x64 ZIP from [Releases](https://github.com/MikeECunningham/Overdone/releases)
and extract it outside the Steam game folder. Start **Overdone.exe** and skip to
[hosting and joining](#host-and-connect). The [Windows play guide](Tools/package/PLAY-WINDOWS.md)
covers alternate Steam libraries and the Microsoft runtime.

## Linux download

On Linux x86-64, grab the matching archive from [Releases](https://github.com/MikeECunningham/Overdone/releases).
Extract it into its own folder, run `./overdone` and skip to [hosting and joining](#host-and-connect).
The [Linux play guide](Tools/package/PLAY.md) lists runtime packages and explains how to specify another Steam library.

## Get the source

Use Git to clone Overdone and check the revision.

```sh
git clone https://github.com/MikeECunningham/Overdone.git
cd Overdone
git rev-parse HEAD
```

Compare the commit hash with the host's before building. If they differ, run
`git fetch origin` and then `git switch --detach <host-commit>`, replacing
`<host-commit>` with the host's hash. You can skip the private Wolfire
submodules. The executable and profile folders still use the name
`OvergrowthOnline`.

## Linux

Install the [Linux build dependencies](COMPILING.md#linux). On Debian/Ubuntu:

```sh
sudo apt install build-essential cmake git rustc pkg-config python3 mesa-common-dev libsdl2-dev libsdl2-net-dev libgtk2.0-dev libogg-dev libvorbis-dev libopenal-dev libjpeg-dev libpng-dev zlib1g-dev libbz2-dev libfreetype-dev libssl-dev libprotobuf-dev protobuf-compiler
```

From the checkout's root, substitute the folder found in Steam's **Properties > Installed Files > Browse**:

```sh
OVERGROWTH_GAME_DATA="/path/to/SteamLibrary/steamapps/common/Overgrowth"
cmake -S Projects -B Build -DCMAKE_BUILD_TYPE=Release -DBUILD_OGDA=OFF \
    -DENABLE_STEAMWORKS=OFF -DENABLE_GAMENETWORKINGSOCKETS=ON \
    -DAUX_DATA="$OVERGROWTH_GAME_DATA"
cmake --build Build --parallel 6
./Build/OvergrowthOnline.bin.x86_64 --working-dir "$PWD/"
```

OpenGL is the default. For ray tracing, set up Vulkan, select **Vulkan** under **Settings → Screen**, and restart the game. In **Settings → Ray Tracing**, choose **High** for diffuse global illumination. Use one local viewport. [Vulkan setup](COMPILING.md#optional-vulkan-shader-runtime)

Local builds use your system's libraries. To play on another computer, use the release archive or build on that machine.

## Windows

Install CMake, [stable Rust for x64 MSVC](https://rustup.rs/) and Visual Studio 2022 with **Desktop development with C++** and a Windows SDK. Open a VS 2022 Developer PowerShell in the checkout's root:

```powershell
$gamePath = "C:/Program Files (x86)/Steam/steamapps/common/Overgrowth"
cmake -S Projects -B Build -G "Visual Studio 17 2022" -A x64 `
    -DBUILD_OGDA=OFF -DENABLE_STEAMWORKS=OFF -DENABLE_GAMENETWORKINGSOCKETS=ON `
    "-DAUX_DATA=$gamePath"
cmake --build Build --config Release --parallel 6
$repoPath = (Get-Location).Path
$profilePath = Join-Path ([Environment]::GetFolderPath("MyDocuments")) "Wolfire/OvergrowthOnline"
& ".\Build\Release\OvergrowthOnline.exe" --working-dir "$repoPath/" --write-dir "$profilePath/"
```

Replace `$gamePath` with your own installation folder. Keep the executable in `Build/Release` with its adjacent DLLs. Keep `--write-dir` to give the fork its own profile instead of the stock game's settings. This is a source-build recipe; a Windows download must also be compiled and tested on Windows before it is published.

For local DLSS on a Windows RTX system, see the [optional setup and NVIDIA terms](COMPILING.md#local-windows-dlss-builds). The Visual Studio configure switch is `-DOVERDONE_FETCH_DLSS=ON`.

## Ledge grabs

Hold **Grab** to catch a ledge. For automatic grabs, turn on **Settings → Game → Automatic Ledge Grab** on your own computer.

## Mods and Steam Workshop

Open **Mods** to browse local mods and installed Overgrowth Workshop mods. Subscribe in Steam and wait for the download to finish, then choose **Mods → Sources → Rescan**. Check the mods you want to use. New Workshop and custom folder mods start disabled.

In **Sources**, paste the full path to a mod folder or a folder of mods and choose **Add folder**. Each folder gets its own group. **Remove** leaves the files on disk. If several copies share an ID, the game uses the first one it finds, starting with local mods, then Workshop, then your added folders.

## Optional Overhaul mod

Open **Main menu → Mods → Overhaul** to enable the optional scripts by [crxhvrd](https://github.com/crxhvrd/overgrowth-online). Fresh profiles start with these scripts off. The original Large Battles maps and navigation meshes are separate local content. The menu falls back to installed maps if none are present. A separate user installation in `Data/Mods` takes priority. For online play, everyone should use the same version and agree on whether to enable it. The host controls NPC behavior through **F9 → Overhaul AI**. [AI tuning guide](Docs/Markdown/Overhaul%20AI.md)

## Host and connect

1. Choose **Play** for a private lobby. Pick **Game → Mode → Options → Map**. In Campaign, Arena and Survival, **Options → Difficulty** offers Traditional or Scaling when the Difficulty Scaling mod is enabled.
2. For online play, select **Options → Hosting options → Open to online players**. Reserve seats or allow automatic slots. Other computers can now use **Join** on the main menu.
3. Add local players by pressing a button on their controllers. If a controller owns P1, **Enter** adds the keyboard and mouse as another player.
4. Wait for friends to connect, then select **Start Game**. A stock solo game runs on the original offline path. Local parties and modes that need slots keep them without running a network worker. With a connected guest the host stays online. **End game** returns the party to setup.

Enter a hostname or IP address in **Join**. Add a port when the host uses a custom one, for example `games.example.net:27015` or `[::1]:27015`. Successful direct connections appear under **Saved hosts**. Use **Save address** to add one in advance, **Edit** to rename or remove it, and select its name to reconnect. The list checks each host in the background and shows ping, human players, and whether you can join. Hosts running older builds may only show their online status.

On a LAN, use the host's LAN address or a name that resolves on your network. Across the internet, the host may need to allow and forward **UDP 25744** to their computer. The host list uses that same game port. Steam invitations, friends-list joining and Valve relays require a Steamworks build. [Release guide](RELEASE.md)

Keep the same fork version and enabled mods on every machine. Local players can join in the lobby or during play; reconnecting a controller restores its existing player. Each player can open their own Start menu without stopping multiplayer; the designated host has the default shared-pause authority.

## Managing the party

Choose **Profiles** on the main menu to create a profile and set your default. The lobby groups players by team. A gold dot marks the host and a blue dot marks each other local leader. Select **…** on a player's row for their profile, controls and other seat settings.

Under **Options → Hosting options** you can choose how the party plays together.

- **Ready check** gives each computer with active players one vote. Its local leader readies everyone on that computer. Once all parties are ready, anyone can withdraw their vote during the five-second countdown. Changing teams, map or rules clears the votes. A single party can start immediately.
- With **Allow latecomers** on, **Late arrivals** can join immediately, join next round or spectate until admitted. Spectators can cycle between fighters with **Q / E** or **LB / RB**. The host can bring them into play from **Pause → Players**.
- **Teammate revival** can follow the mode, use manual rescue, revive after combat or stay off. For a manual rescue, crouch and hold Grab to drag a downed teammate for three seconds. Automatic rescue takes six seconds out of combat. Lives and round limits still apply.

Back in the lobby, open **Last match** to see the scores. **Queue rematch** restores the map and rules with your current party. Choose **Start** or ready up when everyone is set.

In the lobby, **Add slot** creates a bot by default. Uncheck **Add as bot**
to reserve a seat for a human. Bots have roster entries
with names and teams, and the host can remove them. They do not add screens or
use controllers. In Arena, newly added bots join the next round; its usual
random team/FFA rules apply unless **Force lobby teams** is checked.
Outside Arena, friendly bots spread across human teammates, follow their crouch
and combat cues, and avoid starting fights while their assigned player is quiet.

Joining an already-running single-player game creates a local party. Its roster,
controller settings and screen assignments continue across campaign levels.
Campaign cutscenes fill the window and hold extra players hidden until the scene
ends, including players who join during it. Online hosting remains off until the
host chooses **Open to online players**.

The lobby's **Make local leader** button transfers control of this computer's
screens, player management and shared settings. **Make host** transfers
match authority; selecting someone on another computer performs a pregame
server handoff. Wait for its completion before the original host disconnects.
For direct-IP play, the new host also needs a reachable multiplayer UDP port.
During play, **Pause → Players** shows team assignments and lets the local leader swap screens. The host can open a seat, assign a bot, give a guest an unused profile, or change **Allow latecomers**. A fighter who changes teams joins the new team on their next life. Turning off **Host controls teams** lets local leaders choose teams where the mode permits it.

## Updates and troubleshooting

After changing to the same new tag/commit as your friends, rerun the configure/build commands and restart the game. Release is already optimized; a Debug build is for troubleshooting, not the normal play configuration.

- **Missing modes:** Check **Main menu → Mods**. The bundled **Survival** and **Capture the Flag** mods each supply their own mode. **Competitive modes** supplies the other eight PvP modes. Enable the same set on every computer.
- **Missing assets:** `AUX_DATA` must name the installation folder containing `Data`, and `--working-dir` must name the source checkout. You can also supply `--game-data "/path/to/installed/Overgrowth"` when launching.
- **Cannot connect:** confirm matching versions/mods and the host's IP/UDP port. Start with a LAN test where possible.
- **Missing DLL or `.so`:** keep the executable's runtime files together and check [COMPILING.md](COMPILING.md). A Linux ABI mismatch requires a compatible build, not the game's asset files.
- **Logs:** Linux uses `~/.local/share/OvergrowthOnline/logfile.txt`; Windows uses `Documents/Wolfire/OvergrowthOnline/logfile.txt`. Include that file when reporting a problem.
