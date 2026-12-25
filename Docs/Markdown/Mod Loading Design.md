---
format: Markdown
...

# Mod Loading Design

*Note that this document is WIP and any thing written here might be changed*

## Rationale

Modding for Overgrowth has become a popular pasttime for many of our fans. This is largely enabled by Angel Script layer giving modders insight and freedom play around.
The current way of modding involved replacing existing content and script-files in the games data folder, usually making mods incompatible and demanding to keep updated as we modify the game and overwrite the modified files. It also creates issues for users who wish to restore their game to the original state. Therefore it's important to simplify modding and make it more modular and easier for the end user.

The mod loading system should fullfill the following features for mods

- Separated to individual folders or packages.
- Have the possibility to co-exist with other mods.
- Remove the necessity to overload or replace existing script files.
- Allow overloading of default files (only one active mod should be able to mask a single file to prevent odd behaviour)
- Enabled to intercommunicate.
- Enabled to have unique names, version numbers.
- Enabled to indicate depencies on other mods.
- Be possible to disable from within the game.
- Automatically detected.
- Be able to specify what version of the game they depend on.

## Overview

**Mods → Sources** controls which folders the standalone game searches. Local mods come from the game and profile `Data/Mods` directories and the checkout's `mod` directory. Steam Workshop discovery is on by default. It reads installed items from `steamapps/workshop/content/25000/<item>/mod.xml` in the selected game library and other Steam libraries. Steam handles downloads and subscriptions.

Set `steam_workshop_mods` to `false` in the profile's `Data/config.txt` to skip Workshop items. Additional directories use numbered settings such as `mod_path0` and `mod_path1`. Each can contain a single `mod.xml` or a set of immediate child mod directories. The loader visits numbered settings in numeric order and allows gaps. The first copy of each manifest ID wins.

Menu scripts can query `ModSourceCount()`, `ModSourcePath(group)` and `ModGetSourceGroup(id)`. Group 0 covers local mods, group 1 covers Workshop, and subsequent groups represent user folders. Workshop paths are separated by newlines. Group numbers are valid only until the next rescan. Use the manifest ID for persistent or networked state.

`ChangeModSource(-1, absolutePath)` adds a folder. `ChangeModSource(group, "")` removes a user folder. Both return an empty string on success or a message explaining what went wrong. Save settings and call `ReloadMods()` before rebuilding the list of mod IDs.

## Checking a mod collection

Run the read-only inventory from the Overdone checkout. Point `--game` at the
game installation and pass the directories that contain your mods. You can
also supply individual mod folders.

```sh
steam="$HOME/.local/share/Steam/steamapps"
python3 Tools/mod_audit.py --game "$steam/common/Overgrowth" --maps \
  "$steam/workshop/content/25000"
```

Use `--json` for the files behind each finding. The inventory reads manifests,
AngelScript and asset references without launching the game or changing the
active mods. It follows literal paths through prefabs and object definitions,
including converted images. If several packs contain a file, it lists the
candidates and stops following that branch. A pack may include unused assets
or construct a path in code. Check the actual map before adding a dependency.

If loading stops on a missing file, the game can also name inactive installed
packs that provide it. Verify the intended pack and version before enabling it.
When publishing a map, declare required packs with `ModDependency`. Use a
level hook for additive behavior when possible. Two replacements of the same
script or shader do not merge, even if their manifests can both be loaded.

An online declaration, a successful level load and a working save are separate
checks. Test a host and guest with the same active packages. Test a missing
dependency on the guest. Save with the objective partway complete, quit, then
load and check the objective, inventory and next transition. A normal Overdone
save restores the engine's session and world state. It cannot infer the meaning
of private script globals. Use the session data hooks below to store the
smallest amount of extra state needed to resume a run.

For collections also used by Lichenthrope, the report lists extra string
fields requested by `*.replay.json` files next to level XML. It reads only
the declarations. The Lichenthrope recorder handles those fields. Overdone
uses the session API below for persistent mod state.

## Character scripts

See [Actor events](Actor%20events.md) for calling another character by
function name and sending typed events with a fallback for older controllers.

## Session mods

Overgrowth Online installs **Difficulty Scaling**, **Friendly Progression** and
**Survival** under `Data/Mods/`. They are active on first discovery. At the main
menu, change them in **Mods**, then start or load a game.
The choice takes effect without restarting the application and survives restarts and updates.
In the lobby, the host still chooses Traditional or Scaling difficulty and whether
to award XP for that mode. Slot ownership, split-screen, host-local save cards
and armor protection work independently of these packages.

The bundled manifests contain numerical tuning under `Rule`, including XP bounties,
shop prices and difficulty gains. Their AngelScript files supply the campaign and
Arena event hooks and campaign shop transitions.

**Difficulty Scaling** contributes the host's budget sources, purchase rates
and encounter events. All peers use the host's settings. Saves include
earned pressure, completion and retry history, and the captured purchase rates.
**Friendly Progression** lets the host choose XP rules for each mode. Kill rewards
start enabled. Damage dealt can also earn XP. Damage taken can cost pooled XP,
and defeat can draw from pooled XP first and committed XP for any shortfall.
Campaign checkpoints and Arena round and match wins have
independent bonuses. An older Arena save that awarded XP for damage keeps its
damage rewards and penalties when loaded. The host can offer a paid XP shop
and free upgrades independently. The host rolls for participating fighters at each
campaign checkpoint, Arena round end or Survival battery clear. Shared upgrades
combine human and bot rolls into at most one choice. Luck determines the chance
to receive an offer, its size and its price distribution. Peers receive the
host's rules, draws, wallets and purchases. Saves keep race unlocks, Luck and
the size and order of pending choices. Earlier saves retain their outstanding
four-card offers and the races unlocked under the old upgrade sequence.

### Declare a lobby option

In `mod.xml`, describe the gameplay, network and save effects in the normal
`Description` field. Add a `Session` element for machine-readable compatibility.
This example gives the host a three-choice Arena control in **Mode settings**.

```xml
<SupportsOnline>true</SupportsOnline>
<Session network_version="1" save_version="1">
    <LobbySetting key="session-rules.duration" label="Round length"
                  modes="arena" default="1" description="Choose the length of a round.">
        <Choice>Short</Choice>
        <Choice>Normal</Choice>
        <Choice>Long</Choice>
    </LobbySetting>
</Session>
```

Prefix each setting key with the mod ID and a dot. Values are zero-based indices
into the choices. The host can set preferences per mode, and the engine supplies
the lobby control and preserves the selection across peers, host handoffs and
save/load. A pair of `Off` and `On` choices draws a checkbox. Other choices draw
a dropdown. Omit `modes` for all play modes or comma-separate `campaign`, `arena`,
`survival`, `sandbox`, `deathmatch` and `ctf`. To show an option only when another of the mod's settings is
nonzero, use its full key in `depends_on`. Set `live="true"` to allow host scripts
to change the setting during play. The default permits edits in the lobby.

A setting with `type="seed"` accepts integers from 0 through 2147483647.
Omit its choices. The host generates its first value when selecting the mode,
and the lobby offers a number field and a Randomize seed button. Switching
maps preserves the seed. For a dropdown shared with other modes, append
`<Choice modes="survival">` entries after its common choices to offer extra
values in Survival while preserving the existing indices.

Read the selection with `LobbyGetModeSetting("session-rules.duration")`.
`LobbySetModeSetting(key, value)` checks host authority, mode, timing and range.
Set `placement="team"` on a choice setting to show one control per team in the lobby’s Teams panel.
Use `LobbyGetTeamSetting(key, team)` and `LobbySetTeamSetting(key, team, value)` with a positive team number.
The host’s selections travel with the lobby and save card. The optional `even_default` choice index
overrides `default` for even-numbered teams. CTF uses it to start alternating teams as defenders and attackers.

With lobby settings, each omitted schema defaults to the mod’s package version.
Bump the network and save schemas when the meaning of an existing index changes.

If a level hook needs host authority or player slots in solo Play, add
`<Rule key="local_roster.MODE_ID" value="1"/>` inside `Session`, replacing
`MODE_ID` with the lobby mode ID. This keeps the party local with no network
worker. See the [standalone Director example](Director%20and%20session%20economy.md#modify-existing-enemies).

### Try a mod with a party

A custom campaign menu or a menu item in the `play` category appears in
the lobby even when bots, split-screen players or remote guests are present.
Selecting it queues the launcher. **Start Game** opens it on the host.
When the script chooses a map the party starts that level together. Only
the host runs setup, so pass any settings needed in play through the lobby
or session APIs.

A missing multiplayer support declaration produces a warning. The lobby
still checks that peers have the same gameplay mods and schemas. For a mod
without declared support or a network schema, it compares package versions.
Matching releases cannot guarantee that a single-player script handles
multiple characters, respawns, saves or shared objectives.

### Bundle an adapter for an optional mod

A session mod can declare the exact release its compatibility script supports.
For example, Difficulty Scaling uses the following declaration inside its
`Session` element.

```xml
<OnlineAdapter mod="seans-smarter-deaths" version="1.2.5" host_level_hooks="true"/>
```

The player installs and enables the original mod separately. Scripts can check
`ModOnlineAdapterActive(mod_id)` before accessing its settings. When both
packages are active, the lobby accepts the declared release and compares it on
join. The host's save records it as a dependency. Set `host_level_hooks` for
mods whose level hooks change authoritative gameplay state. Their hooks run in
single-player and on the host. A client receives the resulting game state.

To supply a per-object numeric input to a sibling level hook, call
`level.AdaptHookFloatParameter(hook_path, key)` from your hook's `Init`.
Implement `bool AdaptLevelHookFloat(int object_id, const string &in key, float &out value)`.
Return true with the value to expose through that hook's `ScriptParams.HasParam`
and `GetFloat` calls. Return false to use the original parameter. Other hooks
and the editor still read the authored parameters. The registration lasts for
the level and the first adapter to register a given hook and key owns it.
Use `level.GetHookFloat(hook_path, name, value)` to read a live float declared
by that hook. It returns false if the hook or float is unavailable.

### System settings and player profiles

A mod can add a tab to **Settings → Mod settings** by declaring its controls in
`mod.xml`. Settings persist in the local write directory. The mod ID scopes both
setting keys and subprofile IDs.

```xml
<ModSettings>
    <Setting key="collection" label="Use collection outfits" type="checkbox" default="0"/>
    <Setting key="reward_style" label="Reward style" type="choice" default="1">
        <Choice>Quiet</Choice>
        <Choice>Show card</Choice>
    </Setting>
</ModSettings>
<ProfileLayers>
    <SubProfile id="rewards" active_when="collection"/>
    <SubProfile id="records"/>
</ProfileLayers>
```

Read a control with `ProfileGetModSetting(mod_id, key)`. Checkboxes return zero
or one. Choice values are zero-based indices. Each declared subprofile has its
own cosmetic selections and JSON data. An enabled `active_when` control selects
that subprofile's cosmetics. A subprofile without a control can store records
independently. If multiple overlays are enabled, Friendly Progression's
collection takes precedence, followed by mod ID and subprofile ID in lexical
order.

Use `ProfileGetModData(profile_name, mod_id, subprofile_id)` and
`ProfileSetModData(profile_name, mod_id, subprofile_id, json)` to read or replace
the subprofile's JSON. An empty data field returns JSON `null`. An unknown
profile or inactive declaration returns an empty string on read. Check the
boolean result of writes. Existing profiles can receive a subprofile the first
time a newly installed mod writes data. Removing a profile removes every
subprofile, including those belonging to disabled or uninstalled mods.

System settings operate on the current machine. Lobby selectors and purchases
use the host's profiles. Remote players can change their assigned profiles and
cosmetics through the lobby controls. Peers receive selected cosmetics, lobby
names, and the unlocks displayed in the lobby. Arbitrary mod profile data stays
in the local archive, at `Data/player_profiles.json` in the write
directory. Session saves refer to profiles by stable identity, so renaming a
profile preserves its assignments.

### Synchronize and save gameplay data

The host calls `SessionSetModData(mod_id, json_string)` with a JSON object.
It returns whether the write succeeded. Scripts on any peer can read the latest
object using `SessionGetModData(mod_id)`. The empty object is `{}`. Use the stable
lobby slot ID when recording per-player state, so swapping devices or reconnecting
a player preserves ownership. The JSON object, wallets and stat modifiers share
a 64 KiB allowance per mod and 256 KiB across the session.

A level script can implement `void BeforeSessionSave()` and call
`SessionSetModData` there to record its current simulation state. The owner
invokes this callback once per captured frame immediately before serializing
manual and automatic save cards. Several cards requested on one frame share
the same snapshot. Host transfers take place in the waiting lobby and use its
retained mod state.

- `network_version` includes data in live updates, the initial host snapshot
  and host migration. Joining requires a matching network schema for each active
  session mod. Keep this value when publishing backward-compatible package updates.
- `save_version` includes data in the host's autosave and manual save cards. Load
  checks the installed mod and its save schema before changing the running session.
  A missing or incompatible required mod is identified to the host. Extra active
  mods start with their defaults when a card predates them.

A script mod that only needs stored state can declare just a save schema. A
network-only script mod can declare just a network schema. The usual active-mod
compatibility check still applies. Save-only data stays on the host during play.
A host handoff transfers it to the newly elected host. Use the mod’s own ID for
data access.

### Plan encounters and manage currencies

The [Director and session economy](Director%20and%20session%20economy.md)
guide covers wave budgets, replacing a formation, modifying enemies already
in play, holding pending currency and applying temporary stat changes. These
services are available to other mods even when Scaling and Progression are off.

## Folder structure

Mods are usually installed in the game Data folder, in the Mods folder, it can look something like this

Overgrowth/Data/Mods/

In the mods folder there is one folder for each mod.

A mod contains at least a mod.xml file. But usually other data as well such as Scripts, Shaders, Models, Textures or Levels, All these folders are contained in the Data folder, resulting in the following structure

~~~
Overgrowth/Data/Mods/
   - my_mod/
       - mod.xml
       - Data/
          - Scripts/
          - Shaders/
          - Models/
          - Textures/
          - Levels/
~~~

## mod.xml - file

The mod.xml file is the primary meta-file for a mod. It's the file that the game searches for and parses to understand how to integrate the mod into the game. Following is a complete example.

    <? xml version="1.0" ?>
    <Mod>
        <!-- The ID is necessary and should never change between versions of the same mod -->
        <Id>unique-name</Id> 
        <!-- The human readable name is presented in UI's -->
        <Name>Human Readable Name</Name> 
        <!-- Version number, can have any formatting you wish. -->
        <Version>1.2.5</Version>

        <Thumbnail>unique_mod.png</Thumbnail>
        
        <!-- Specification for which version of the game that is supported. It's possible to specify more than one and use wildcards -->
        <SupportedVersion>a216</SupportedVersion>
        <SupportedVersion>a215-10*</SupportedVersion>

        <!-- It's possible to specify dependencies of other mods -->
        <ModDependency>
            <Id>other-mod</Id>
            <Version>1.0</Version> <!-- It's possible to specify multiple versions -->
            <Version>1.1</Version>
            <Version>2.*</Version> <!-- And even wildcards -->
        </ModDependency>
        <ModDependency>
            <Id>other-mod2</Id>
            <Version>1.0.0</Version> 
        </ModDependency>

        <!-- Files normally don't replace the standard files of the games, using these it's possible. -->
        <!-- If more than one mod specifies the same file, they are incompatible to run simultaneously -->
        <!-- If a file collides with a system file and isn't listed here it's going to generate an error -->
        <OverloadFile>GLSL/shader.vert</OverloadFile>
        <OverloadFile>Scripts/aschar.as</OverloadFile>

        <!-- Hooks are entrypoints for the engine into the mod -->
        <!-- They are necessary for mods that aren't used through hotspots, levels or similar but instead are always on-->
        <Hook>
            <!-- Available types are ModLoad, LevelLoad, Update, Draw, LevelClose and ModClose, EventReceive-->
            <Type>Update</Type>
            <!-- Path to script file containing the registered function -->
            <File>Scripts/aschar.as</File>
            <!-- Name of the function to be called -->
            <Function>Update</Function>
            <!-- Optional filter for EventReceive calls, these are inclusive, so it's possible to specify multiple. -->
            <Filter>set_player_position</Filter>
            <Filter>change_player_position</Filter>
        </Hook>
        <Hook>
            <Type>ModLoad</Type>
            <File>Scripts/mymodinit.as</File>
            <Function>Init</Function>
        </Hook>
    </Mod>

## Modding related API

### Mod meta data

It's possible to request the state of the loaded mods with the following function.

    array<ModInstance> GetLoadedModsList();

### Message API

One way for mods to globally communicated with eachothers is through the message API. It consists of the following functions.

    ModMessageSend( string message_name, string message );

It's possible to Hook a function to receive messages in a mod. An example is the following

    EventMessageReceive( string mod_name, string message_name, string message );
    
