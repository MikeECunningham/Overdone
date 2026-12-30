# Overdone for Linux

1. Install Overgrowth through Steam. Overdone reads the art, levels and sounds from that installation.
2. Extract the archive into its own folder. Keep the executable, libraries, Data and mod directories together.
3. Run `./overdone`. For another Steam library, supply the full installation path.

```sh
./overdone --game-data "/path/to/SteamLibrary/steamapps/common/Overgrowth"
```

To reuse that path, set `OVERGROWTH_GAME_DATA` to the directory containing `Data`.
Your profile, saves and logs normally live in `~/.local/share/OvergrowthOnline`.

## Ubuntu 24.04

The archive targets Linux x86-64 and needs a working graphics driver. Install missing runtime libraries with

```sh
sudo apt install libsdl2-2.0-0 libopenal1 libvorbisfile3 libgtk2.0-0t64 libpng16-16t64 libharfbuzz0b libbrotli1 libbz2-1.0 libssl3t64 libstdc++6 zlib1g
```

OpenGL is the default. To use Vulkan, install your driver’s Vulkan support, select Vulkan in Settings → Screen and restart. The first run may take longer while shaders compile.

## Multiplayer

Use the same Overdone build and gameplay mods on every computer. Lichenthrope has a separate network protocol. Choose **Play** to set up a local game. To invite friends, select **Open to online players** below the roster. Guests choose **Join** and enter the host’s name or IP address. Direct connections use UDP port 25744 by default.

Select **Profiles** on the main menu to create a profile. Open **…** on a lobby
row to edit that seat. With **Ready check** enabled, each local leader readies
everyone on their computer. The host can let friends join immediately, join
next round or spectate. Cycle fighters with **Q / E** or **LB / RB** while
watching. The host can bring spectators in from **Pause → Players**.

See [Playing with friends](https://github.com/MikeECunningham/Overdone/blob/main/FRIENDS.md) for setup and troubleshooting. Source and notices are available in [Overdone](https://github.com/MikeECunningham/Overdone) and the included `licenses` folder.
