# Difficulty modes and progression

Open **Options → Difficulty** in a Campaign, Arena or Survival lobby. In a
running game the host can use **Settings → Game → Difficulty**. The bundled
**Difficulty Scaling** mod supplies these options. Its choices travel with
the lobby, including late joins and host handoffs. A solo game can use the
same rules without opening a network listener.

**Traditional** keeps your selected preset and remembers your scaling
preferences. In Survival the [Director](Director%20and%20session%20economy.md)
still buys a seeded formation from the battery and wave number.
**Scaling** starts from the same preset and gives the host two sets of
controls. The Director can spend income from any source on any enabled
purchase. For example, to fight a small number of tough enemies, raise
**Party size** and **Combat stats** and turn **Extra enemies** off.

## Budget growth

Choose how much each source contributes. **Gentle** gives half the Standard
amount, **Brisk** gives 1.5× and **Nightmare** gives twice the amount.
**Off** removes that source. Rates start at Standard, with Performance off.

| Source | At Standard |
| --- | --- |
| Party size | More credits per ally. Humans contribute more than bots. Survival also reserves credits for each team's peak strength in numbers. |
| Active time | 0.5 credits per five minutes of play |
| Levels, matches or batteries completed | 0.8 credits per completion |
| Performance on win | 0.4 credits per encounter won |
| Performance on loss | 0.5 credits per wipe |
| Performance Forced-50 | 0.8 credits per win. Each wipe deducts 0.25 credits from retries of that encounter, up to 2.5. |

Time pauses during loading, menus that pause play, shop intermissions and cinematics.
Fractional earnings accumulate before the Director rounds the budget. Time,
completion and results can contribute up to 15 credits together. Party size
is calculated separately. A fresh run starts a new ledger. Changing rates
only affects future events and a win can only pay once. Forced-50 relief
expires when that encounter is won.

Campaign counts a wipe when all humans on the reference side go down.
Survival counts a wave win when all surviving teams finish that wave and
a wipe when the last team falls. Arena reports its own results.

## Dynamic archetype

Under **Difficulty → Scaling**, enable **Dynamic archetype** to make the
selected difficulty a ceiling. Each enemy begins on Casual, moving and
attacking at 80% of its usual speed. Players, companions and the game clock
keep their normal speed. The first promotion restores normal speed.

**Archetype promotions** sets the price curve. On Standard, the Director
needs a budget of 4 credits for Hardcore, 13 for Expert and 36 for Insane.
These are the minimum whole-credit budgets for promoting a single enemy.
Off keeps enemies on Casual. The Director can only buy Insane tactics
when the host selects Insane and the fighter has reached that rank. With
Dynamic archetype off, the preset applies immediately as usual.

## Purchase costs

Each rate changes how fast the price rises. **Gentle** makes repeat
purchases and higher tiers expensive. **Nightmare** makes their prices
rise most slowly. **Off** leaves the money available for other purchases.
A purchased rank gives the same benefit at every rate.

| Purchase | What gets more expensive |
| --- | --- |
| Archetype promotions | Advancing from Casual toward the selected difficulty |
| AI training | Further training on one fighter, including tactical drills on Insane |
| Combat stats | Further health, damage, throwing speed and throwing range ranks on that fighter |
| Armor | Additional pieces on that fighter |
| Weapons | Higher tiers above a dagger |
| Extra enemies | Each additional opponent in Survival or a supported campaign encounter |
| Species | Stronger animals in Survival |

Authored enemies and their gear stay in place. With Extra enemies off,
Survival always has a first opponent. With Species off it uses the cheapest
animal. Turning off extra enemies stops new recruits. Existing campaign
guards still count against the budget at Standard prices.
Changes apply at the next planning boundary. A prepared wave keeps
its purchases, even if the host edits a rate before the enemies arrive.

## Host readout

Turn on **Settings → Game → Scaling HUD** to see the host's current
encounter, its estimated threat and the next forecast. The display follows
the host's screen assignment and hides during loading, cinematics and
personal menus. **Growth credits** shows the contribution from time,
completions and results used for the current sample. **Pending** shows
the accrued amount for the next decision. Party income depends on the
roster and the mode.

Campaign takes a new sample on load, checkpoint or retry. Arena samples
at match start. Survival plans each team's upcoming wave separately.
Enemy injuries survive a settings change. A forecast can include a pending
win but assumes no more elapsed time, losses or completion awards.

**Threat ~2.0x** means about twice the enemy burden of the same authored
encounter at the base preset. It multiplies the enemy-count ratio by
average durability times damage. It includes defeated members of the wave.
Gear, AI, terrain, player skill and ally strength are outside the estimate.
The readout lists actual equipment separately.

## Player progression

Cooperative play starts with both **Levels** and **Coin shop** enabled.
Spending coins leaves your XP and queued choices intact. Levels can also
be enabled in PvP and Sandbox.

In **Options → Currency rewards**, scroll sideways to see the available
events. Check one or more wallets to pay them, or clear the column to skip
that reward. Mods can add their own wallets to individual events.

| Event | Default payout |
| --- | --- |
| Damage dealt, enemies defeated | XP |
| Held weapons, floor sales and expired enemy weapons | Coins |
| Checkpoints, waves, batteries, round wins and match wins | Coins and XP |

Choose **Shop access → At breaks** for automatic shop intermissions.
**Anytime** lets you press **G** or controller **Y** to open or close the
shop during a fight. Your character is vulnerable while shopping. With
shared purchases the host shops for the team. Individual shoppers can
open and dismiss their own panels. Combat coins go straight into the wallet
with **Anytime**, even in a match with no checkpoints or rounds.

### Wolfire Survivors

Under **Survival**, choose the **Wolfire Survivors** mode for continuous
arrivals. It uses **Anytime** shopping. Choose the **Survival** mode for
waves and battery breaks. Each mode has its own pacing options and saved
variants.

The first fighter arrives at deployment. The Director then has **20 seconds**
between orders by default. It can spend points to cut the delay in half-second
steps, down to ten seconds, or spend those points on the next fighter.
**Spawns** sets the starting delay, the maximum reduction and the budget
growth rate. In battery play, you can instead change the wave count, base
interval and extra time per fighter. Both patterns have settings for spawn
distance, boss frequency and strength, and how long enemy weapons last.

Every five minutes by default, a boss gets its own arrival. The Director cannot
buy an earlier boss. Regular arrivals wait while a boss is alive. Previously
spawned enemies stay in the fight. The first team to clear each boss milestone
triggers an autosave and advances Scaling’s completion and performance settings.
Other teams get their own rewards without increasing the difficulty again.

By default, enemy weapons in continuous play last 30 seconds outside enemy possession. In battery play the default is no time limit. Picking it up,
throwing it or putting it on a belt keeps the same clock. Another enemy taking
it resets the clock. At expiry it disappears and pays a quarter of its shop
price to its wielder or, for loose weapons, to the team it spawned against.
The **Weapon sales** column controls the payout. It defaults to coins. Equipment
from the map and player purchases are exempt.

If there is no shop, the level-up cards only offer weapons that have room
for an assignment. If you are carrying a borrowed weapon there, drop it or
wait for it to expire to receive the assigned one.

### Levels and Luck

In continuous Survival the first three targets are **20, 40 and 60 XP**,
then 20 more per level. With kill rewards on, the first credited defeat
covers the entire opening target, even for a shared pool with individual
choices. XP earned from damage carries into the next bar. Other modes
start at **75 XP** and add 25 per level. Excess XP carries forward, even
across several levels. Each level gives a small
increase to basic stats, 0.25% of their base per level before purchased ranks.
An XP penalty can empty the current bar. It cannot remove an earned level or a
pending choice.

Pick a card with **1–4** or the indicated D-pad direction. The cards sit at
the bottom of your screen while play continues. Only the current choice has
been rolled. If you wait until you have five choices, taking Luck on the first
improves all four remaining draws. Luck starts at **6** for two cards. Reach
**20** for three and **40** for four. Luck also narrows the odds gap between
cheap and expensive upgrades. A card costs no coins regardless of its shop price.

First targets for a team of three

| XP pool | Who chooses | Continuous | Other modes |
| --- | --- | --- | --- |
| Individual | Each player chooses on earning their own level | 20 XP each | 75 XP each |
| Shared | Each teammate gets a choice on the same level | 60 XP together | 225 XP together |
| Shared with **Shared level choices** | The host picks for the next teammate in rotation | 20 XP together | 75 XP together |

Companions count as teammates. When you choose individually, you also
pick for your bots. Check the recipient above the cards. Your own hand takes
priority on a tie. The next hand waits so it can use any change to Luck.
A team with no human left can still give its bots automatic stat upgrades.
Spectators count once they join the game. With shared choices the host picks
in rotation and teammates contribute their Luck ranks to the same draw.

### Boss chests

With **Boss chests** on in Progression, the boss in either pattern also gives
instant upgrades. A short receipt appears beside the action. You can leave a
level choice open while collecting a chest. At starting Luck, the odds are
91.5% for one upgrade, 7.5% for three and 1% for five. Luck improves the
odds of both a larger chest and more expensive rewards. Each award uses
the upgrades the recipient can still receive.

Individual choices give every participant a chest, including companions.
Shared choices give the team one chest and pass its contents around the
roster. Chest rotation is separate from level choices. Boss chests can run
even when Levels or kill XP are off.

### Earning and keeping rewards

Enable damage, kills, checkpoints and wins independently where available.
A Director recruit pays for the actual points spent on its body, equipment,
training, promotions and squad. Each point pays 10 XP for a full health bar
of damage, plus 20 XP for a kill in continuous Survival or 10 XP for a kill
elsewhere. Bosses double those amounts. The extra kill XP in continuous
Survival leaves coin payouts unchanged. Win rewards
start at 31.25 for a round and 125 for a match, with another 10% of the base
per point spent. Wave rewards use that team's wave cost. Battery rewards use
the sum of all its waves. Arena counts the upgrades bought for the fight.

The **Defeat handicap** gives a human slot a defeat reward in place of its
penalty. The host chooses these slots and can let local leaders edit their own
players. A handicap reward banks its coins immediately. Defeat penalties spend
unbanked coins first and then banked coins. Taking damage can only cost
unbanked coins. Both losses respect the XP floor.

**Campaign.** Checkpoints bank pending coins and can pay 31.25 extra. A retry
restores the checkpoint, including the level bar and upgrade choices. Living
allies share kill credit. With **At breaks**, the shop opens between chapters. At the end of a
campaign the host can loop with the party's upgrades, balances and difficulty.

**Arena.** Earned levels survive a defeat. With **At breaks** and either loss setting enabled,
combat coins bank at round end. Otherwise they go straight into the wallet.
The deciding round can pay both a round bonus and a match bonus. With **At breaks**, the shop
opens after the match camera.

**Survival.** Teams bank any pending coins as they finish each wave. By default,
every fifth battery ends with one boss per team. With **At breaks**, the shop follows the ten-second victory
camera. A finite shop timer extends the next deployment countdown. Zero leaves
the ordinary break and Infinite waits for readiness. An outstanding level
choice waits behind the shop and never holds up the next battery. A full
wipe opens the scoreboard. The host can left-click to retry or right-click
to return the party to the lobby.

The Survival director pays for each fighter, weapon, upgrade and squad escort
from one budget. Each additional fighter costs more. After battery 11, the
budget grows faster and the crowding surcharge climbs more slowly. By
battery 34 the Standard surcharge follows a doubling curve every four fighters. Wave size has
no fixed limit. Escorts travel with a leader and can regroup under a survivor
if the leader dies. Wolves start with three knockout shields and can gain
up to two more through Endurance.

Raiders search around a living player, narrowing their patrol over 75 seconds.
After 45 seconds without engagement, the team's markers also reveal remaining
enemies to its surviving companions, even if all human players are down.

### Profiles and unlocks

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
affect the shop and level choices at the next map start. Saved maps retain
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

### Coin shop and equipment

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

With **Shop healing** enabled, the button beside a teammate spends the shopper’s coins, or that team’s shared coins. **Heal All** spends available coins on the lowest health first and raises equally injured teammates together. **H** or **L2** heals the shopper in individual mode and activates Heal All in shared mode. A downed Survival teammate counts as fully injured and revives with the health paid for. With shop healing unavailable, downed members of surviving teams revive after shopping ends.

During a shop intermission, companions and enemy AI hold position. Shop shortcuts require a fresh press to perform a gameplay action after the shop closes.
**Space** or **R2** toggles Ready. Chat suppresses both keyboard shortcuts.
**E** or the controller’s confirm button activates the focused control. Stats, armor,
one-handed weapons, two-handed weapons and character upgrades each start their
own row. Each weapon section runs from cheapest to most expensive. Card
colors change at 800, 1,000, 1,900 and 3,000 coins.
Race unlocks and recruitment are in the Characters section.

Each stat card shows the gain for its next rank. The gain decreases linearly
from the first rank through rank 20. Every later rank gives the same gain as
rank 20, while purchase prices continue to rise. Throw distance starts at +3.5% and
tapers to +1% per rank. It extends both target acquisition and ballistic reach.
Throw speed starts at +2.5% and tapers to +0.75% per rank. Both use the regular stat prices.

| Purchase | Coins | Effect |
| --- | ---: | --- |
| Bone health, flesh health, damage, speed | 16, 23, 34 for the first three ranks of each stat | Either health stat starts at +16%, damage at +12%, and speed at +6%. From rank 20 the respective gains are +4%, +3% and +1.5%. |
| Fall resistance | Same prices as the other stats | The first rank reduces damage from a high-speed landing by about 10.7%. It also protects ragdolls during long descents. The character's authored fall multiplier still applies, and level death volumes enforce their map boundaries. |
| Passive stealth | Same as other stats | Standing sight and hearing ranges shrink by 3.5% of base at rank 1 and by 0.125% per rank from rank 20 onward. |
| Active stealth | Same as other stats | Crouched sight and hearing ranges shrink by 7% of base at rank 1 and by 0.25% per rank from rank 20 onward. |
| Luck | Same prices as the other stats | Improves the odds of higher-priced cards. Adds a third choice at 20 and a fourth at 40. |
| Restore health | Up to 20 + 5 per completed campaign level, Arena round or Survival wave | The card shows current price / maximum coins. The most depleted of permanent, temporary, blood and block health determines the price, rounded to the nearest coin. Any injury costs at least one coin. A healthy fighter shows 0 coins. If your balance is smaller than the quote, you can spend it all to repair that fraction of each health pool and reduce ongoing bleeding. Choosing Restore health on a level-up heals in full. |
| Race unlock | 600 / 1,200 / 2,400 / 9,600 / 38,400 | Mouse, Rabbit, Cat, Dog and Wolf respectively. Companions start as rabbits. |
| Wood | 80–125 | First shoulder, forearm or thigh guard |
| Chitin | 160–600 | Second limb guard or first chest, back or head piece |
| Dog armor | 240–900 | Upgrades any Chitin slot |
| Therium grey | 400–1,500 | Upgrades any Dog armor slot |
| Daggers and throwing knives | 400 | Hands or belt sockets |
| Sticks and torches | 800 | Assign to a compatible hand or belt socket |
| Tools, machetes and hatchets, staves | 1,000, 1,300, 1,900 | Assign to a compatible hand or belt socket |
| Hammers | 2,000 | Assign to a compatible hand or belt socket |
| Swords, rapiers and broadswords | 2,300 | Assign to a compatible hand or belt socket |
| Spears and glaives, including Cinderbreathe variants | 3,000 | Assign to a compatible hand |
| Recruit | 2,400 for the team's first | Starts at Casual AI. Subsequent recruits cost 2.25× the preceding price |
| Train a bot | 1,800, 3,400, 10,000, then 15,000 | Hardcore, Expert, Insane, then Scaling. Insane adds Overhaul tactics. Scaling also earns coins and buys its lowest stat ranks at each shop |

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

Both HUD readouts start disabled. Turn them on in Settings → Game. The stats column shows each player’s armor. The green bar shows banked coins as a share of the projected final balance, which includes the estimated reward from remaining enemies. The purple bar shows pending coins against the estimated reward for the current encounter. Both bars display the actual balance for the player or shared team.

All stat cards keep their neutral Common appearance at every rank.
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
prices round up to whole coins. The same rounding applies to a carried weapon
sale or the combined floor sale before splitting it. Individual mode divides the proceeds among connected human players across all teams,
including local split-screen players. Shared mode credits the host team’s pool.
Existing saves merge variant purchases and pending reward cards into the same
categories. Painted flint knives share the plain flint knife's category.
The Cinderbreathe knife, spear, sword and broadsword share their dog
equivalents. Scabbards are excluded from purchases and level rewards. The two glaives retain separate entries because their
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
`broadsword`. Use `shop="false"` to exclude a category from new purchases, upgrade unlock rolls and level choices. Category rarity colors the shop unlock. Skin rarity ranges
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
