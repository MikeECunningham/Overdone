# Overdone for Windows x64

1. Install Overgrowth through Steam. Keep that installation in place for the art, music and levels.
2. Extract **the whole ZIP** to a separate folder. Keep the DLLs and Data folder beside Overdone.exe.
3. Run **Overdone.exe**. The game looks up Steam and its libraries at startup.

On Windows, choose **DirectX 11**, **DirectX 12**, **Vulkan** or **OpenGL**
under **Settings → Screen → Renderer**, then restart. The first time you
load a level with a new renderer, the game may take a little longer to
prepare its shaders. Use Vulkan for ray tracing and upscaling.

If DirectX 12 gets stuck on a blank window, close the game and open it again.
An interrupted startup should switch the next launch to OpenGL. To switch
manually, open `Wolfire\OvergrowthOnline\Data\config.txt` under Documents
and change the renderer line to `renderer: gl`. The last DirectX startup log
is in `Wolfire\OvergrowthOnline\Data\Direct3D\startup.txt` under Documents.
OpenGL leaves it intact.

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

See [Playing with friends](https://github.com/MikeECunningham/Overdone/blob/main/FRIENDS.md)
for setup and troubleshooting. Source and notices are available in
[Overdone](https://github.com/MikeECunningham/Overdone) and the included licenses folder.
