# Overdone

**Overdone is a fork of [crxhvrd’s Overgrowth Online](https://github.com/crxhvrd/overgrowth-online).**
It builds on that project’s online multiplayer for [Overgrowth] with
improved netcode and support for split-screen parties on both ends of a connection.
Two players on one couch can take on two friends on another, or all four
can play through the campaign together.

**[Build and play](FRIENDS.md)** · [Game modes](#game-modes) · [PvP](#pvp) · [Custom games guide](Docs/Markdown/Custom%20Games.md) · [Troubleshooting](FRIENDS.md#updates-and-troubleshooting)

![Two players on opposite teams in split-screen Deathmatch with six bots in Stucco Courtyard](Docs/Markdown/img/overdone-deathmatch.jpg)

## Getting started

**Install [Overgrowth] on each computer** for the art, levels and sounds.
Download the [Windows or Linux x64 build](https://github.com/MikeECunningham/Overdone/releases)
and extract the entire archive into a separate folder. Start [Overdone.exe on Windows](Tools/package/PLAY-WINDOWS.md)
or [./overdone on Linux](Tools/package/PLAY.md). You can also [build from source](FRIENDS.md#get-the-source)
on [Linux](FRIENDS.md#linux) or [Windows](FRIENDS.md#windows).
Use the same build and gameplay mods on every computer. You can try a mod
with friends or bots even if its author only lists single-player support.

- **Play** — Set up **Game → Mode → Options → Map**, then choose **Start Game**. You can play alone, add bots or reserve seats for friends. A new lobby starts offline.
- **Split-screen** — Press a button on an unused controller to join, even midway through a solo campaign. If P1 uses a controller, press **Enter** to join with keyboard and mouse.
- **Host** — Choose **Play**, then **Open to online players** below the roster. Wait for friends to join before starting. When everyone is local, Overdone closes the listener and runs locally.
- **Join** — Enter the host’s name or IP address, or select a saved host. [Direct connections](FRIENDS.md#host-and-connect) use UDP port **25744** by default.

## Engine improvements

- **Split-screen and lobbies** — Both hosts and guests can bring local players into the same online game. Each local leader can ready up for their whole party. Hosts can reserve seats, add bots and let late arrivals play immediately, wait for the next round or spectate. The last match card shows the results and lets the host queue a rematch.
- **[Netcode](Docs/Markdown/Multiplayer%20Networking.md#traffic-policy)** — Overdone smooths movement after packet loss and uses recent positions to check melee reach at the time of a swing. On busy connections, the host prioritizes combat and inventory updates and accounts for every split-screen player’s view.
- **Windows graphics** — Choose DirectX 11, DirectX 12, Vulkan or OpenGL in **Settings → Screen → Renderer** and restart the game.
- **Game saves** — Choose **+ New save** to keep as many manual saves as you like. **Load game** shows the autosave above a scrollable grid of screenshots, newest first. **Continue** loads the autosave. Multiplayer saves live on the host’s computer and restore the lobby rules and roster. Equipment and upgrades stay with each slot, so a friend can take over a missing player’s character.

## Game modes

- **Campaign** — Play through the story together. Turn on [Force lobby teams](Docs/Markdown/Campaign%20Difficulty.md#campaign-teams-and-adversaries) to let friends join the guards when a fight breaks out.
- **Arena** — Bring your own teams or let the arena draw the matchups and fill empty places with house fighters.
- **Survival** — Each team faces its own waves of enemies. Waves can overlap, so finish fights quickly. Everyone regroups between sets of waves, called *batteries*.

All three support two optional mods. [Difficulty Scaling](Docs/Markdown/Mode%20Challenge.md)
lets you choose what adds to the enemy budget and how much the Director
pays for reinforcements, gear and training.
[Friendly Progression](Docs/Markdown/Mode%20Challenge.md#player-progression)
lets you earn level upgrades and spend coins on gear and companions. Choose
which events pay into each wallet and whether to shop during play or at breaks.
Press **G** or controller **Y** when **Anytime** shopping is enabled.
**Wolfire Survivors** is a separate mode under Survival with continuous arrivals.
Pick upgrades on the move and defeat bosses for a chance at a chest of five upgrades.

### PvP

Inspired by **Halo 3’s custom games**, these nine modes put Overgrowth’s
melee combat and parkour to work. Pick one of **40 built-in rulesets**
or save your own.

| Mode | How to play |
| --- | --- |
| Deathmatch | Race to the kill limit in teams or a free-for-all. |
| Capture the Flag | Steal an enemy flag and get it home. Carriers run slower and jump lower. |
| Heavenly Blade | Score every second you hold the two-handed sword. |
| King of the Hill | Hold the moving hill uncontested to score. |
| Big Bad Wolf | Bring down the wolf to become the next one. Score by hunting the other players. |
| Infection | Every survivor killed by the infected switches sides. |
| VIP | Protect your VIP and take out theirs. |
| Territories | Claim zones and move on. Each one keeps scoring until another team takes it. |
| Assault | Plant a blade at an enemy pedestal and defend it until it detonates. |

## Custom games

**Save your rules.** Give flag carriers a higher jump or make the
[Big Bad Wolf a mouse](Docs/Markdown/Custom%20Games.md#playing-pvp).
Choose **Options → Save variant**, then pick your ruleset under **Mode**
to try it on another map.

**Save map variants.** Overdone groups [alternate layouts](Docs/Markdown/Custom%20Games.md#building-maps)
under their original map. Choose **Build a level** to open Overgrowth Online’s
shared editor and try placing flag bases on opposing rooftops. Save the layout,
then choose it under **Map** alongside the original and the built-in
**Bare**, **PVP** and **PVP Weapons** variants. **Freeplay** opens saved
builds and mod maps. **Sandbox Levels** runs the original sandbox pack.

## Credits and license

Overdone also builds on Overgrowth Online’s shared editor and renderer.
Both projects use [Wolfire's open-source engine](https://github.com/WolfireGames/overgrowth).
Wolfire Games does not sponsor or endorse Overdone.

The code is licensed under [Apache 2.0](LICENSE) unless otherwise noted.
Third-party libraries retain their own licenses. The optional [Overhaul scripts](mod/overgrowth-online/NOTICE.txt) are by crxhvrd. [Content and mod credits](Docs/Markdown/Content%20sources.md) explain what the game loads locally.

[Build options](COMPILING.md) · [Networking](Docs/Markdown/Multiplayer%20Networking.md) · [Writing mods](Docs/Markdown/Mod%20Loading%20Design.md#session-mods) · [Release guide](RELEASE.md)

[Overgrowth]: https://overgrowth.wolfire.com
