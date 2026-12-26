# Custom games

Choose **Play** from the main menu, then select **Game**. Choose **Map** and **Mode** in either order. Each opens a row of choices. Pick a card to see its variants below. A rabbit marks a built-in choice. Crossed tools mark layouts supplied by mods. Host saves follow the built-ins. Scroll each row independently with the mouse wheel or drag its scrollbar. On a controller, move left and right to scroll with the selection. **Random map** draws from the filtered maps at launch.

Highlight a card or setting with the mouse or controller to see its description in the help box at the bottom. Edits under **Options** apply immediately. Choose **Save variant** to name your rules and add an optional description (up to 512 bytes in UTF-8). Return to **Mode** to use them on another map. Saving with an existing custom name asks before replacing the variant. Built-in names are reserved, including changes in capitalization. To delete one, first select it, then open **Options**. The roster, map and hosting permissions stay with the session.

The host stores the library by mode in `Data/rulesets.json` under the game's write directory. There is no fixed number of slots. Guests receive the selected values, name and description. **Add slot** creates a bot by default. Uncheck **Add as bot** beside it to reserve a seat for a player. Session save cards include the rules, so deleting a variant leaves saved games playable.

## Playing PvP

| Mode | Objective | Variants to try |
| --- | --- | --- |
| Deathmatch | Score kills and configurable bonuses. | Free for all, Blades only, Last life |
| Capture the Flag | Bring a rival flag to a friendly capture point. | One flag, Tank, Attrition, Hardcore |
| Heavenly Blade | Hold the two-handed blade to score every second. | Lone swordsman, Weakest link, Fleet of foot |
| King of the Hill | Occupy the active zone. Team control shares one scoring tick across teammates. | Open hill, Fortress, Roaming hill |
| Big Bad Wolf | Defeat the wolf to take its place, then hunt the other players. | Mad Dash, Night Wolf |
| Infection | Convert opponents or score as a survivor. | Defection, Flu d'etat, Tug of Gore, Alpha zombie |
| VIP | Defend your VIP, take down a rival VIP or escort yours to a goal. | One VIP, Escort, Honor guard |
| Territories | Capture and hold zones or lock them on capture. | Siege, Land grab, Domination |
| Assault | Carry a blade to an enemy pedestal. Stay in range to arm it and defend it until detonation. | Neutral blade, One-sided assault, Flash point |

Set **Options → General settings → Player traits → Appearance → Race** to choose Mouse, Rabbit, Cat, Dog or Wolf for players and bots. The default is Rabbit. Wolves fight unarmed and cannot carry weapons, including the objective blade.

In **Big Bad Wolf settings → Big Bad Wolf traits → Appearance**, Race defaults to **Wolf**. Take down the wolf and you turn into one. The former wolf respawns in their usual body. Pick a different race for the role or choose **Unchanged** to keep each player’s inherited race. Respawn traits and powerups can also change race temporarily.

**General settings → Objective waypoints** has separate friendly and enemy switches for relevant objectives. They start on. Neutral markers use the friendly switch. Each split-screen view uses its own team. Flag ownership determines the flag's side. **Mark enemy flag carriers** also governs enemy carrier visibility. Hiding waypoints leaves the physical models in place.

Nearby friendly bots have a small figure above their heads. Built-in variants leave ordinary enemies unmarked, even when a teammate spots them. To show confirmed sightings, enable **Player traits → Vision → Mark seen enemies**. **Appearance → Waypoint** can also reveal a specific role to opponents.

A figure carrying a flag or blade marks the carrier. A downward arrow marks a drop-off point. A crown marks a VIP and a wolf's head marks the Big Bad Wolf. Crossed blades mean a zone is contested.

The score strip stays visible during play. In Territories, the numbered zones show their owners. Stand inside a rival or neutral zone to start the capture bar. An opponent in the zone pauses progress. Leaving the zone empty resets progress.

Built-in PvP rules share confirmed sightings with teammates and only allow unseen attackers to initiate a chokehold. The default recognition delay is 1.5 seconds. A confirmed sighting lasts another three seconds after line of sight breaks, even if the teammate who reported it dies. A custom variant can change those rules in **Player traits**.

Under **Team roles and rosters**, set flag roles or override which Infection teams can convert and be converted. In asymmetric Infection, zombies convert humans. Defection enables recruitment on both sides and protects each team's last member. Flu d'etat removes kill scoring and that protection, so conversion can win outright. Tug of Gore adds assists and team respawns on kills to the protected two-team format.

The team-changing rule governs manual changes. When betrayal booting is enabled, three betrayals by one remote player disconnect their peer, including other players sharing that connection.

## Generated maps

Choose a generator under **Map**. The host draws the map when the game starts, so you can change the roster before committing to a field.

* **Generated arena** gives each Arena match a new clearing. All rounds of a match use the same field. A farmhouse, old tree, ruins, dry pond or fallen tree gives the fight a centre.
* **Abandoned field** makes a compact map for Survival, PvP, Freeplay or Build. Try **PVP Weapons** to add pickups.
* **Generated landscape** makes a longer route through a valley, lake basin, rolling woods, mountain, canyon, ridge, joined bowls, fen or coast. Choose a specific form in the variant row or use **Any landscape** for a shuffled rotation. There are no story missions on these maps.

The recipe in the level name contains a seed, layout and content check. Each computer builds the terrain, trees and props locally using the installed game. The host sends a map choice instead of a large level download. If a map fails its content check, make sure everyone has the same build and Overgrowth data. Restoring a save rebuilds its specific map even after the local cache has expired. Keep custom builds in your regular saved levels, outside the generated cache.

## Survival on high ground

Waves look for room at least 10 metres from everyone on the defending team. They can approach along a hillside, climb onto a ledge or search around the foot of a narrow spire. If the remaining enemies have nowhere safe to arrive, **Move to open ground** appears beside the wave count. Move toward a wider path or platform to let them deploy.

## Building maps

Build writes full level XML. A `VariantOf` field identifies the original map even when editing a variant. Older builds without that field remain selectable separately. Each layout is prepared in memory when a map loads. The game saves the layout choice separately from the ruleset.

The rabbit marks layouts supplied by the game. Crossed tools mark layouts supplied by mods, including **PVP** and **PVP Weapons** from the PvP mod.

* **Original** keeps the map as authored.
* **Bare** keeps the terrain, materials, sky and editor camera. Maps without terrain start with the empty editor floor.
* **PVP** removes level exits and authored weapons, including those in groups.
* **PVP Weapons** starts with PVP and places up to five pickups on stable surfaces. Look for one stronger find on high ground. Build can move and save these items.

### Rebuilding navigation

After moving walls, ramps or other solid objects, save the edited level under its own name. In the editor's **Nav Mesh** menu, choose **Create** and then **Save**. Finish terrain preview first. The mesh is built from the current collision geometry and any navigation region. A build host can also use **Rebuild the AI's paths**. Switching a changed build to Play rebuilds paths automatically on maps with navigation enabled.

For a map that should generate paths on each player's machine, check **Automatically generate navmesh for this level** and save the level. With automatic generation enabled in the client, a missing or invalid mesh is regenerated and cached locally. The engine looks in `Data/LevelNavmeshes` at the same relative path as the level, with `.nav.zip` data and `.nav.xml` metadata. A generated `.nav.obj` contains collision geometry and is optional for loading. Keep local caches out of releases. See [Wolfire's navigation guide](https://wiki.wolfire.com/NPC_Navigation).

### Objectives

Markers you place in Build take priority. Both PvP variants share a [layout list](../../Data/Mods/og-online-deathmatch/Data/PvP/layouts.txt). Saved builds inherit their parent’s layout. A build can list its own bases, zones, or both. Each `map` line names one or more level paths. Add `base x y z` lines in team order, starting with the two opposing bases. The first `zone x y z` holds neutral items, the first three supply Territories, and moving hills and goals use up to five. Coordinates are at ground level. Use `islands` only for hand-picked landings on disconnected platforms such as Scrubby Hills. The planner checks floor support and body clearance again when the round starts.

Generated landscapes provide dry sites near the route. Abandoned fields keep them inside the fence. On other maps the planner samples the walkable area and checks routes to and from a common point. Without a navigation mesh it follows the ground outwards from the start. Automatic placement checks the pedestal and its approaches for deep or lethal water, spikes and active death volumes. Place markers yourself for jump-only routes or hazards that use custom scripts.

* **Capture the Flag** provides a flag base, capture point and combined marker. Choose the team. A radius or pillar height of −1 inherits the lobby setting.
* **PvP → Objective zone** places a hill, territory, destination, blade start or Assault base. Set the radius and team. Zero is neutral. Use one team marker for each Assault base.
* **PvP → Powerup** places a pickup. Type 0 is Custom, 1 is Haste and 2 is Guard. Set the pickup radius and recharge time in seconds. Configure duration and overrides under **Weapons and powerups**. Set duration to zero to disable that type.

## Extending options and traits

Prefix keys with the mod ID. For a mod named `session-rules`, put these entries under the manifest's `Session` element.

```xml
<LobbySetting key="session-rules.wind" label="Wind" path="Weather/Storms"
              modes="pvp" description="Choose wind strength." default="0">
    <Choice>Calm</Choice><Choice>Breezy</Choice>
</LobbySetting>
<LobbySetting key="session-rules.senses" label="Senses" path="Vision"
              trait="true" modes="pvp" default="0">
    <Choice>Normal</Choice><Choice>Enhanced</Choice>
</LobbySetting>
```

The first setting appears under **Options → Weather → Storms**. The second appears in Vision for every applicable trait layer. Use `pvp` for all competitive modes or comma-separated IDs from `deathmatch`, `ctf`, `blade`, `hill`, `juggernaut`, `infection`, `vip`, `territories` and `assault`. Ordinary settings also support `campaign`, `arena`, `survival` and `sandbox`. Use `placement="team"` for ordinary per-team options. Trait declarations use choices without placement or dependencies.

```angelscript
int wind = LobbyGetModeSetting("session-rules.wind");
int senses = PvPTrait(actor_id, "session-rules.senses");
```

Your script supplies the behavior. Mod choices are zero-based. Every non-base trait menu prepends **Unchanged**, which inherits the previous value. **No**, **None** and zero are explicit overrides. Keep choice ordering stable and update session network and save versions for incompatible changes.

The engine evaluates traits in this order.

1. Engine defaults
2. Base player traits
3. Temporary respawn overrides
4. Ordered mode roles, such as zombie followed by alpha or VIP team followed by proximity and VIP
5. One active timed powerup

In Infection, team conversion overrides apply after faction defaults and before last-survivor traits. The host sets roles with `PvPSetRoles(actor_id, "zombie,alpha")` and can grant a timed override with `PvPPowerup(actor_id, "haste")`. The director refreshes role assignments, so use the mode's existing role layers for new trait choices. Read a built-in rule with `PvPRule("respawn")` for seconds or `PvPTrait(actor_id, "speed")` for a percentage. Recognition and memory durations use milliseconds.

The test bridge scenarios `generated_arena`, `generated_arena_network`, `generated_landscape`, `generated_network`, `generated_save`, `generated_pvp`, `ctf_spires`, `ctf_perimeter`, `lobby_rulesets`, `variant_library`, `map_archetypes`, `layout_variants`, `pvp_team_sight`, `pvp_traits`, `pvp_races`, `objectives`, `objective_peers` and `objective_variants` exercise these features.
