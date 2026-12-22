# Overdone for Windows x64

1. Install Overgrowth through Steam. Keep that installation in place for the art, music and levels.
2. Extract **the whole ZIP** to a separate folder. Keep the DLLs and Data folder beside Overdone.exe.
3. Run **Overdone.exe**. The game looks up Steam and its libraries at startup.

New installations try **DirectX 12** first, then **DirectX 11** if startup
fails. If you get a blank window, close it and launch again. The game
remembers your last renderer. To change it, choose
**Settings → Screen → Renderer** and restart. Choose **Vulkan** for ray
tracing and upscaling.

If you can't reach the menu, open `Wolfire\OvergrowthOnline\Data\config.txt`
under Documents and set `renderer: d3d11` or `renderer: gl`. The Direct3D
folder beside that file contains `startup.txt` and, after a fallback,
`startup-dx12.txt`. Include both if you report a launch problem.

If Windows reports a missing MSVCP140 or VCRUNTIME140 file, install the
[Microsoft Visual C++ x64 runtime](https://aka.ms/vc14/vc_redist.x64.exe).

If Steam discovery misses your installation, open PowerShell in the extracted folder
and supply the folder containing Data. For example

~~~powershell
.\Overdone.exe --game-data "D:\SteamLibrary\steamapps\common\Overgrowth"
~~~

You can also set the OVERGROWTH_GAME_DATA environment variable to that folder.
Profiles and saves live in the Wolfire\OvergrowthOnline folder in Documents.

## Multiplayer

Use the same Overdone version and gameplay mods on every computer. Choose **Play**
for a private lobby. Under **Options → Hosting options**, open the game to online
players. Friends choose **Join** and enter your hostname or IP address. The default
port is UDP 25744. This build supports direct connections without Steam invites.

Select **Profiles** on the main menu to create a profile. Open **…** on a lobby
row to edit that seat. With **Ready check** enabled, each local leader readies
everyone on their computer. The host can let friends join immediately, join
next round or spectate. Cycle fighters with **Q / E** or **LB / RB** while
watching. The host can bring spectators in from **Pause → Players**.

See [Playing with friends](https://github.com/MikeECunningham/Overdone/blob/main/FRIENDS.md)
for setup and troubleshooting. Source and notices are available in
[Overdone](https://github.com/MikeECunningham/Overdone) and the included licenses folder.
