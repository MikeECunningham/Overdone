# Difficulty modes and progression

In Campaign, Arena and Survival, enable the bundled **Difficulty Scaling** mod, open **Options → Difficulty** in the lobby and choose **Traditional** or **Scaling**. The same controls are under
**Settings → Game → Difficulty** during play. Traditional offers Casual, Hardcore, Expert and [Insane](Overhaul%20AI.md). Scaling keeps the selected preset as its
base and enables optional party, physical equipment, AI and progression factors.
Each scaling category has its own rate buttons, including **AI scaling**.

The host owns shared difficulty choices. They are replicated to late joiners
and preserved through a host handoff. Fresh installations start in Traditional;
existing enabled party/Nightmare settings migrate to Scaling. Scaling also
uses the private local simulation when a solo game has no multiplayer lobby.
No network listener is opened for that private session.

## Progression rules

Time, completion and AI use Standard by default. Performance scaling starts Off.
Gentle runs at half the Standard rate, Brisk at 1.5× and Nightmare at 2×. Time counts active gameplay and excludes
loading, ready screens, upgrade shops, shared pauses, editor sessions and cinematics.

| Rule | Standard behavior |
| --- | --- |
| Active time | +5% enemy durability per five active minutes |
| Level / match completion | +8% per completed campaign level, Arena match or Survival battery |
| Performance: On win | +4% per encounter victory |
| Performance: On loss | +5% per complete human-party wipe |
| Performance: Forced-50 | +8% per victory; each wipe eases that encounter's retries by 2.5%, up to 25% |

A loss means every human on the reference side is down. Friendly bots do not
prevent it, and individual human knockouts do not count as separate losses.
An attempt is rearmed after the human party recovers. Repeated dead frames and
knockout-to-death transitions cannot count another wipe.

**Forced-50** replaces the old adaptive option. Its retry relief belongs only
to that unfinished encounter, applies to its subsequent attempts, and clears
when the encounter is won. It can make an initial encounter easier even before
any run pressure has accumulated. The name describes the feedback option;
its asymmetric adjustments do not guarantee a measured 50% victory rate.

General run pressure survives retries and level transitions, and caps at +150%.
It primarily changes enemy durability, with damage growing at 15% of that rate.
Physical armor and extra-enemy weapons use their own delayed equipment curves;
there is no numerical armor/passive-block multiplier. The optional AI factor is
separate. Player progression can independently grant purchased upgrades.

The original story player anchors the reference side. In other modes its
current effective team determines the relevant opponents. Campaign objectives
and Arena results provide authored encounters. Survival counts a wave victory
once every surviving team has cleared that wave, and reports a wipe when the
last team falls. Modes without those events use combat groups. Only future events use changed settings: enabling a driver does
not reprice old wins or losses, and retries cannot farm a credited victory.
Starting a fresh game from the lobby or adopting a fresh solo run resets the
ledger. Host snapshots carry the current run and retry relief to other clients.

## Host readout

**Settings → Game → Show difficulty scaling readout** controls the larger Cella/edosz
readout in the designated host's view. It follows that player's screen
assignment and remains hidden in unscaled contexts, regardless of the checkbox.
Cinematics, loading and the host's personal menu hide it too.

The host samples enemy base difficulty, pressure, party size and scaling options on level load, checkpoint
save, retry and the start of each Arena match. Survival samples new waves and uses
the size of the team each enemy faces. Enemies from earlier waves keep their stats.
During a fight, time and results
accumulate toward the next sample. Later spawns use the same sample and
existing enemies keep their injuries when the sample changes. **Applied** is
the pressure used on this attempt. **Pending** shows accumulated pressure for
the next boundary when it differs. Current encounters use installed actor modifiers and actual equipment and
reinforcements. The next forecast assumes the present party and the pending
victory result; it does not assume extra elapsed time, losses or level awards.
An unknown upcoming lineup is labeled as an estimate.

**Threat ~2.0x** estimates twice the enemy burden of that same authored encounter
at the selected preset without scaling. It multiplies the enemy-count ratio by
the average durability-times-damage multiplier. Armor coverage, weapon matchups,
AI, terrain, player skill and the additional strength of allies are outside this
estimate. The configured wave includes its defeated members; it is not a
remaining-enemy counter. Actual equipment is reported separately.

All participants need the matching prerelease and protocol. The new progression
and equipment replication are incompatible with older clients.

## Player progression

The bundled **Friendly Progression** mod supplies the XP rules, shop and loadouts. It starts enabled in **Mods**. Each supported mode remembers its own **Progression** toggle.

Enable **Progression** under **Options** for Campaign, Arena or Survival. It works
with either Traditional or Scaling difficulty. XP rewards use enemy species,
spawn equipment and the selected difficulty. Scaling also considers the enemy's
durability, outgoing damage and current run pressure.

**XP shop** and **Free upgrade choice** are independent. The shop starts on
and lets players spend committed XP between campaign levels, Arena matches or Survival batteries.
With **Free upgrade choice** enabled, each new campaign checkpoint, Arena round
end or Survival battery clear can offer a free upgrade. A successful roll
offers one card at first. Luck ranks **3**, **9** and **18** increase the
selection to two, three and four cards respectively, subject to availability.
The draw keeps its size if you save or buy more Luck. Pick one with **1–4**
or the matching numpad keys. On a controller, D-pad up, right, down and left
choose cards 1, 2, 3 and 4 respectively. The other players can keep playing. Offers wait
for their owner and saves retain outstanding choices with their slots.

The shop and stats column show **Luck** only while **Free upgrade choice** is enabled.
Existing Luck ranks carry over when the host turns the option back on.
Luck starts at a 20% chance per roll. The first rank raises it to 24%. Each
new rank adds a smaller bonus until rank 20, which adds one percentage point
and brings the chance to 70%. Later ranks add one point each, reaching 100%
at rank 50. Luck also increases the chance of drawing expensive upgrades.
For each card, the game groups eligible upgrades by their current shop price and
rolls a price first. Each successively higher price has a fraction
`2^(-1 - 2 × price_gap / budget)` of the preceding price's weight. The Luck
budget starts at 100 XP and reaches the first recruit’s price at rank 20.
At starting Luck, a 50 XP gap gives the higher price one quarter of the lower
price's weight. The game picks uniformly among upgrades at the winning price
and removes the chosen card before drawing again.
A player can improve both odds by buying Luck in the shop or taking
it as a free upgrade. In independent mode each fighter rolls separately. In
shared mode all participating humans and companion bots contribute their own
Luck. If any roll succeeds, the host picks once for the team of one randomly
selected successful fighter. That fighter's Luck sets the number of cards and
the odds of drawing expensive upgrades. Two fighters at 20% give a 36% chance of a choice, and
three give 48.8%. The HUD shows the combined chance for the connected roster.

These modes have independent checkboxes for damage dealt, kills, damage taken
and defeat. Damage and kill rewards start enabled. The game multiplies
earned XP by 1.25, leaving penalties, transfers and shop sales unchanged.
For a 16 XP bounty, dealing a full health bar of damage earns 20 XP.
Finishing that enemy earns another 20 XP if both rewards are enabled. The damage
penalty costs 40% of a bounty per full health bar lost and draws from pooled
XP down to zero. Defeat costs one bounty. It uses pooled XP first and takes
any remainder from committed XP. For a 16 XP penalty with 10 XP pooled,
the committed balance loses 6 XP.

With progression enabled, the host can select **XP handicap** on each human
slot in the Players panel. A defeat awards that slot 1.25 times its defeat bounty in
committed XP, including when **Lose XP on defeat** is enabled. Shared
upgrades credit the team's wallet. The slot keeps its handicap when saved or
reassigned. **Local leaders may set XP handicaps** lets each computer's
designated leader edit its own players. This permission starts off.

**Campaign.** Purple XP is pending until a checkpoint or chapter victory banks
it as green XP. A new checkpoint can also award a 31.25 XP bonus. A retry clears
the pool left after defeat penalties. In independent mode, living teammates
share credit for hostile kills. A downed spectator keeps their remaining XP
while teammates continue. The paid shop opens between chapters when enabled. At campaign end the
host can choose to loop, carrying upgrades, balances and difficulty into the first
chapter. The host can resume a saved run through Continue or Load game.

**Arena.** Combat XP goes straight into the green balance by default. When
**Lose pooled XP on damage** or **Lose XP on defeat** is enabled, combat XP goes into the purple pool and
the balance left at the end of each round banks automatically. The host can enable a
31.25 XP round-win bonus and a 125 XP match-win bonus independently. Winning the
deciding round with both enabled earns 156.25 XP. The paid shop opens once
the match-win camera finishes. Players can carry pending free choices into the next round or match.

**Survival.** A team banks its pooled XP when it clears its own enemies from a
wave. With the respective rewards on, each wave pays 31.25 XP and a completed
battery pays surviving teams another 125 XP. Free upgrades roll after the finishing
camera at the start of the battery break. A full wipe opens the team scoreboard.
The host can left-click to retry or right-click to return the party to the lobby.
In Survival, a finite upgrade timer adds its seconds to the next battery
countdown. Zero keeps the ordinary break. Players can shop until the first wave
deploys, or mark themselves ready earlier. Infinite waits for players to finish.

The Survival director pays for each fighter, weapon, upgrade and squad escort
from one budget. Each additional fighter costs more. After battery 11, the
budget grows faster and the crowding surcharge climbs more slowly. By
battery 34 the underlying cost doubles every four fighters. Wave size has
no fixed limit. Escorts travel with a leader and can regroup under a survivor
if the leader dies. Wolves start with three knockout shields and can gain
up to two more through Endurance.

Raiders search around a living player, narrowing their patrol over 75 seconds.
After 45 seconds without engagement, the team's markers also reveal remaining
enemies to its surviving companions, even if all human players are down.

**Cosmetic progression** and **Non-cosmetic progression** are independent
checkboxes in Settings → Mod settings → Friendly Progression. When either is enabled,
a profile earns one token for every 10 campaign levels cleared, 10 Arena matches
won or 10 Survival batteries survived. Each mode tracks its own milestones.
Named profiles retain unfinished milestones across sessions, and loading an
earlier save preserves credit for clears already counted. Both roll buttons
appear under **Profiles** on the main menu for the selected profile and in each player's
lobby entry when their corresponding options are enabled. **Roll cosmetic** and
**Roll upgrade** each spend one token from the same balance and draw from that
profile's remaining prizes.

Profiles start with zero gameplay upgrades. On each fresh map the host combines
the upgrades of participating humans across teams. Anyone in that lobby can use
the combined pool for the map, including bots and late joiners. Unlocks first
affect the shop and free upgrade choices at the next map start. Saved maps retain
their original pool. Guests keep their progress and unlocks for the current
session.

Each basic stat unlock covers all purchasable ranks of that stat. Armor unlocks
one material for one body slot. Each race has its own unlock. Companion AI
unlocks one step at a time.
An upgrade roll first draws among rarity tiers that contain eligible, unowned
upgrades, with relative weights of 65,536, 512, 64, 8 and 1 from common through
legendary. It then chooses uniformly within that tier. Only the basic stats
are common. With every tier available, the chance to draw a remaining stat is
about 99.1%. Higher armor and training tiers require their previous unlock.

Cosmetic rolls use per-item weights of 32 for common, 16 for uncommon, 8 for
rare, 3 for epic and 1 for legendary. Turning cosmetic progression off restores
the profile's original outfits and weapon selections. Turning it on again
restores the saved cosmetic collection.

**Independent upgrades** give each player a wallet and an individual shop on
their screen. Use the target selector for self or friendly bots. **Shared
upgrades** give each team a wallet. The host manages every slot from one full-screen shop and readies for the whole lobby. A stat purchase raises every eligible teammate and costs the sum of their individual prices. Race purchases rotate among eligible characters, humans first. Armor serves the lowest eligible tier, with humans first among ties. New weapons go first to an unarmed teammate. The shop considers weapons picked up in play and purchases still waiting to be issued. Among equally equipped fighters, it uses the usual rotation. One AI training card serves the least-trained bot, including new arrivals. Each slot advances to its next material after every
teammate owns the current tier for that slot. The host assigns loadouts in Equipment.
Shared armor, race and bot training cards show how many eligible teammates
already meet the offered tier. Weapon cards show how many own that category.
Each segment of the bar represents one teammate. A new recruit counts immediately.
Each bot slot has a **Bot difficulty** selector. **Lobby** inherits the base
enemy difficulty. **Mode** uses the mode's default, which is Casual in
Survival, and otherwise falls back to Lobby when the mode has no default.
The host can also choose Casual, Hardcore, Expert or Insane directly. Purchased AI
training raises the bot from its current tier. Reassigning its slot to a human
keeps the training for when a bot next occupies that slot.
**Lobby bot AI style** controls teamwork independently of that training. Its
default **Mode** selects PvP for Campaign, Survival and competitive games. Other modes use PvE. Each bot slot can follow the lobby, follow the
mode directly, or use an explicit PvE or PvP style. Saved lobbies retain both
the lobby choice and each slot’s override.

The multiplayer upgrade timer can
advance everyone after 10, 15, 30, 60 or 120 seconds.
Independent Survival shops wait for the surviving players. Solo Campaign and Arena shops wait for the player.
The host can select **Force finish** beside Ready to close the shop for every seat.

Fighters recover at each new level, match or battery by default. Equipment lists the shopper first and gives each teammate a separate section. In individual mode the dropdown selects whose upgrades to buy. In shared mode the host buys upgrades directly and can assign any team weapon to a teammate by selecting it in their section. Each purchased copy equips one fighter at a time.

With **Shop healing** enabled, the button beside a teammate spends the shopper’s XP, or that team’s shared XP. **Heal All** spends available XP on the lowest health first and raises equally injured teammates together. **H** or **L2** heals the shopper in individual mode and activates Heal All in shared mode. A downed Survival teammate counts as fully injured and revives with the health paid for. With shop healing unavailable, downed members of surviving teams revive after shopping ends.

Companions and enemy AI hold position while the party shops. Shop shortcuts require a fresh press to perform a gameplay action after the shop closes.
**Space** or **R2** toggles Ready. Chat suppresses both keyboard shortcuts.
**E** or the controller’s confirm button activates the focused control. Stats, armor,
one-handed weapons, two-handed weapons and character upgrades each start their
own row. Each weapon section runs from cheapest to most expensive. Card
colors change at 800, 1,000, 1,900 and 3,000 XP.
Race unlocks and recruitment are in the Characters section.

Each stat card shows the gain for its next rank. The gain decreases linearly
from the first rank through rank 20. Every later rank gives the same gain as
rank 20, while purchase prices continue to rise. Throw distance starts at +3.5% and
tapers to +1% per rank. It extends both target acquisition and ballistic reach.
Throw speed starts at +2.5% and tapers to +0.75% per rank. Both use the regular stat prices.

| Purchase | XP | Effect |
| --- | ---: | --- |
| Bone health, flesh health, damage, speed | 16, 23, 34 for the first three ranks of each stat | Either health stat starts at +16%, damage at +12%, and speed at +6%. From rank 20 the respective gains are +4%, +3% and +1.5%. |
| Fall resistance | Same prices as the other stats | The first rank reduces damage from a high-speed landing by about 10.7%. It also protects ragdolls during long descents. The character's authored fall multiplier still applies, and level death volumes enforce their map boundaries. |
| Passive stealth | Same as other stats | Standing sight and hearing ranges shrink by 3.5% of base at rank 1 and by 0.125% per rank from rank 20 onward. |
| Active stealth | Same as other stats | Crouched sight and hearing ranges shrink by 7% of base at rank 1 and by 0.25% per rank from rank 20 onward. |
| Luck | Same prices as the other stats | Increases the chance of a free choice and improves the odds of drawing higher-priced upgrades |
| Restore health | Up to 20 + 5 per completed campaign level, Arena round or Survival wave | The card shows current price / maximum XP. The most depleted of permanent, temporary, blood and block health determines the price, rounded to the nearest XP. Any injury costs at least 1 XP. A healthy fighter shows 0 XP. If your balance is smaller than the quote, you can spend it all to repair that fraction of each health pool and reduce ongoing bleeding. A free choice heals in full. |
| Race unlock | 600 / 1,200 / 2,400 / 9,600 / 38,400 | Mouse, Rabbit, Cat, Dog and Wolf respectively. Companions start as rabbits. |
| Wood | 80–125 | First shoulder, forearm or thigh guard |
| Chitin | 160–600 | Second limb guard or first chest, back or head piece |
| Dog armor | 240–900 | Upgrades any Chitin slot |
| Therium grey | 400–1,500 | Upgrades any Dog armor slot |
| Daggers and throwing knives | 400 | Hands or belt sockets |
| Sticks, torches and scabbards | 800 | Assign to a compatible hand or belt socket |
| Tools, machetes and hatchets, staves | 1,000, 1,300, 1,900 | Assign to a compatible hand or belt socket |
| Hammers | 2,000 | Assign to a compatible hand or belt socket |
| Swords, rapiers and broadswords | 2,300 | Assign to a compatible hand or belt socket |
| Spears and glaives, including Cinderbreathe variants | 3,000 | Assign to a compatible hand |
| Recruit | 2,400 for the team's first | Starts at Casual AI. Subsequent recruits cost 2.25× the preceding price |
| Train a bot | 1,800, 3,400, 10,000, then 15,000 | Hardcore, Expert, Insane, then Scaling. Insane adds Overhaul tactics. Scaling also earns XP and buys its lowest stat ranks at each shop |

Buy Mouse, Rabbit, Cat or Dog in any order. Wolf becomes available once
the same fighter owns all four other races. Their starting race counts.
Purchasing a race equips it immediately. Switch among owned races for free
in Equipment. Each character keeps their own unlocks and selection across
saves. Older saves keep every race they could use under the previous rules.

Each fighter has four equipment dropdowns for their hands and belt. A dropdown
lists one entry per compatible, unassigned weapon category. In shared play the
available copies belong to the team. Choose **None** or right-click a dropdown
to free the assignment. Beside each dropdown, the carried-item button shows
what is actually in that socket, including the supporting grip of a two-handed
weapon. Right-click the carried item to drop it without changing the
assignment. Left-click a priced item to sell it for a quarter of its shop price.

New purchases prefer a free belt socket on weapons with a sheath, or a free
hand on long weapons. Campaign and Arena apply the assigned loadout on deployment.
A selected large weapon replaces the supplied large weapon. A selected dagger
can supplement one supplied dagger. Changing a belt assignment during play
preserves a weapon acquired in the field.

Survival fighters drop held and sheathed weapons on defeat. At the battery
break, available purchased weapons return to their assigned fighters. A
surviving carrier keeps a captured weapon. Unpurchased drops stay on the floor,
and a Survival save records where the party left its loot.

Both HUD readouts start disabled. Turn them on in Settings → Game. The stats column shows each player’s armor. The green bar shows banked XP as a share of the projected final balance, which includes the estimated reward from remaining enemies. The purple bar shows pending XP against the estimated reward for the current encounter. Both bars display the actual balance for the player or shared team.

All eight stat cards keep their neutral Common appearance at every rank.
Active stealth reduces detection range while crouched and passive stealth
applies otherwise. Bone health reduces blunt damage and extends resistance to a choke. Flesh health reduces blood loss from hits and bleeding. Damage improves the fighter’s attack multiplier, including choke strength.

### Weapon categories and skins

A shop unlock buys a gameplay category. Its new weapon uses the recipient's
selected skin. New companions start with their own base gear. Shared armor and
weapon cards become available again when a recruit is missing that upgrade.
The equipment list shows the supporting hand of a two-handed weapon. Only the primary grip has a sale button for a saleable weapon.
Bots receive the mundane skin. Purchased weapons remain identifiable through
drops and pickups and stay out of resale. Other carried weapons sell for 25%
of the category price. The host can use **Sell floor trash** in Equipment or
press **F** or **Square** (**X** on Xbox) from either shop tab to sell loose
weapons across the map for 10% of their combined price. Fractional weapon
prices round up to whole XP. The same rounding applies to a carried weapon
sale or the combined floor sale before splitting it. Individual mode divides the proceeds among connected human players across all teams,
including local split-screen players. Shared mode credits the host team’s pool.
Existing saves merge variant purchases and pending reward cards into the same
categories. Painted flint knives share the plain flint knife's category.
The Cinderbreathe knife, spear, sword, broadsword and sword scabbard share
their dog equivalents. The two glaives retain separate entries because their
reach differs. The shop excludes props without weapon attacks and the arrow, whose melee attacks are unarmed strikes. Wolves cannot receive shop weapon assignments.

An active mod can put a `weapon_categories.xml` file beside its `mod.xml`.
Use a stable mod-prefixed category ID and a stable skin ID within each category.
The first skin is the mundane item. A category without alternatives still has
a shop card. Use `Extend` to add a skin to an existing category. For example,
a mod with ID `my-arsenal` could declare the following items, using its own
item XML and thumbnail paths.

```xml
<WeaponCategories>
  <Category id="my-arsenal.sabre" label="Sabre" hand="main" price="sword" rarity="3">
    <Skin id="plain" label="Plain sabre" path="Data/Items/MyArsenal/sabre.xml"
          artwork="Data/UI/MyArsenal/sabre.png" rarity="0"/>
    <Skin id="royal" label="Royal sabre" path="Data/Items/MyArsenal/royal_sabre.xml"
          artwork="Data/UI/MyArsenal/royal_sabre.png" rarity="4"/>
  </Category>
  <Extend id="spear">
    <Skin id="my-arsenal.oak" label="Oak spear" path="Data/Items/MyArsenal/oak_spear.xml"
          artwork="Data/UI/MyArsenal/oak_spear.png" rarity="1"/>
  </Extend>
</WeaponCategories>
```

Choose `main` or `off` for the shop grouping and automatic placement preference. Price families are `dagger`,
`stick`, `tool`, `machete`, `staff`, `spear`, `sword`, `hammer` and
`broadsword`. Use `shop="false"` to exclude a category from new purchases, upgrade unlock rolls and free offers. Category rarity colors the shop unlock. Skin rarity ranges
from 0 (common) to 4 (legendary) and determines the cosmetic roll weight.
Each physical item path can belong to one category. Skin files share the
representative's gameplay declarations, including mass, grip, reach, line
points and materials, attack overrides, reactions and animations. Point their
appearance XMLs at the same model and sharpness map to preserve the physical
collision hull and thrown-weapon penetration. Color and normal textures may
vary. The `cubemap` shader uses a distinct tangent-enabled model representation
and must match across skins. The comparison accepts reordered XML attributes,
indentation and equivalent numeric spellings for grip hand count, reach,
reach multiplier, point coordinates and mass with the same units. It preserves
element order, unit suffixes, mesh and sharpness-map paths and unknown fields,
even when different declarations might behave alike. Bullet derives a weapon's physical hull
from its model path. The item supplies the combat-line materials. Scenery
uses its own object-level material overrides. The registry skips incomplete
items, including missing animations and appearance dependencies, and logs
skins with mismatched mechanics. Online players need the same asset mod
installed to display its physical items.
