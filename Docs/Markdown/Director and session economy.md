# Director and session economy

The engine provides a seeded shop for enemies, wallets for session currencies
and temporary stat modifiers for player slots. Each works independently. A
mode chooses when to ask the Director for a plan, when to deploy it, and what
to save. A mod can offer advice or replace the plan.

## How Survival uses the Director

The stock Director prices a formation using the battery, wave and number of
waves in the battery. A seed breaks ties between purchases. The shop can buy
different species, ordinary weapons and escorts. Every additional fighter
costs more. Adding players, waiting around or retrying a fight does not buy
anything extra on a traditional preset.

The Difficulty Scaling hook can add credits for the party, active time,
completed batteries and results. It also passes along six independent
purchase rates from the [host's settings](Mode%20Challenge.md#purchase-costs).
Raising Party size never discounts extra enemies or reserves the money for
a particular purchase. Training, gear and extra enemies compete for the
same budget.

Each team's wave clock runs independently. Survival quotes the next wave
when that team launches its current wave. It plans the first wave of a new
battery during the break. Changes to the party or difficulty after a quote
affect future orders. Spawn locations still use the players' positions at
deployment.

During the countdown the host works through the orders, preparing one
fighter or weapon at a time across all teams. A reservation belongs to a
particular order. Eliminating a team cancels its unused reservations.
The save contains the pending orders so a reload can rebuild them without
relying on transient object IDs. If the complete state exceeds the session
data limit, Survival saves the active fight and replans pending orders on
load. A short countdown or a late join can always use ordinary creation.

### Quoting a continuous spawn or a boss

The optional arguments to `DirectorWaveQuote` after `party` are
`elapsed = -1`, `boss = false`, `boss_multiplier = 4`, `base_delay_ms = 12000`,
`reduction_percent = 75` and `growth_seconds = 18`. A nonnegative elapsed
time in seconds selects a continuous order for one recruit. A negative value
selects a battery wave. A boss always takes its own order. The budget and
review hooks can inspect `elapsed`, `continuous` and `boss`.

By default a continuous order gets one point plus one per 18 seconds. A boss
receives 24 points plus four times the ordinary budget before mod adjustments.
The spawn settings schedule bosses independently, every five minutes or on
the last wave of every fifth battery by default. Setting the frequency to Off
disables them.

For continuous orders the budget hook can also change `base_delay_ms` and
`reduction_percent`. After the hook, the Director can buy half-second
reductions using the count price. At the defaults this lowers a twenty-second
interval to as little as ten seconds. `interval_spend` tracks that expense
and `delay_ms` records the resulting interval. The remaining `budget` prices
exactly one fighter. Count is disabled for the roster review.
A boss never spends on the clock. It can turn leftover points into knockout
shields. One shield costs three points, up to eight extra shields.

`DirectorSpend(quote, unit, index)` prices the reviewed recruit. Survival
records the price with the actor and saves the team's whole order cost,
including opponents already defeated. Round and match payouts use the
original prices even if a setting changes in the middle of a fight.

## Preparing actors and weapons

A level script or mod hook can name likely assets at load time. Give the
actor XML that you would pass to `CreateObject`, and the item XML for a
weapon. Paths resolve against the current mod order.

```angelscript
void Init(string level_name) {
    PreloadActorAssets("Data/Objects/characters/rats/rat_actor.xml");
    PreloadItemAssets("Data/Items/flint_knife.xml");
}
```

The loading screen can cover body simplification, facial expressions,
fur, item samples and compilation of custom actor scripts. Global
initializers wait until the actor exists. At runtime the engine checks
the controller again, including overrides from the level or object.
Actors keep their own script variables, poses, damage and equipment.

These calls return no ID. They queue local work, so call them on each
machine that needs the assets. They never select a wave, consume a roll
or signal a spawn. Each queue accepts 12 distinct pending paths, in
declaration order. The load phase considers up to four different actor
controllers. Prefer a short list for the current level. A script that
learns a path during play can use the same calls to spread asset work
over ticks. In that case the first use of a new controller can still
require compilation.

Keep the ordinary `CreateObject` call at the intended tick. A skipped
hint, a changed file, an actor spawned before preparation finishes, and
an actor chosen entirely at runtime all use that path. Scripts should
never depend on whether an asset was already cached.

## Write a level hook

Pick a unique script path. Declare the hook in your mod's `mod.xml` and
include a [session declaration](Mod%20Loading%20Design.md#declare-a-lobby-option)
for multiplayer and saves. Use the same mod on each peer.

```xml
<LevelHookFile>Data/Scripts/my_pack/encounters.as</LevelHookFile>
<Session network_version="1" save_version="1"/>
```

This example adds two points on the last wave of a multi-wave battery.

```angelscript
#include "encounter_director.as"

void Init(string level_name) {}

void OnDirector(const JSONValue &in request, JSONValue &out edit) {
    JSONValue q = request;
    if (q["source"].asString() != "og-online-survival" ||
        q["task"].asString() != "wave" || q["stage"].asString() != "budget") return;
    int wave = q["wave"].asInt();
    if (wave > 1 && wave == q["waves"].asInt()) edit["bonus"] = JSONValue(2);
}
```

The host calls hooks twice per decision. Each hook sees the same input for
that stage. The engine visits level hooks in script path order and skips
active contexts. Recursive planning skips hook dispatch. Keep callbacks
free of side effects. Preparation can be discarded if the roster changes,
and Lichenthrope can run the same tick again during rollback.

* **Budget** receives `source`, `task`, `stage`, `team`, `seed`, `budget` and
  `options`, plus a `prices` object. A wave also has `battery`, `wave`,
  `waves` and `party`. The party count is available to hooks. The stock
  shop only uses its budget and prices.
  A refit has `targets`. Return an integer `bonus` to add credits, an
  absolute `budget` to set the total, or an `options` bit mask to open more
  upgrades. The engine applies the budget before the bonus in each reply.
  `seed` overrides the draw. Use `DirectorWaveBudget(battery, wave, waves)`
  to quote the stock total. The minimum is one credit for waves and zero
  for refits.
* **Review** also supplies `units`, the proposed purchases. Return a whole
  `units` array to replace them. The Director checks the total price, all
  ranks, equipment restrictions and squad links. A failed proposal leaves
  the next valid one eligible. The native proposal is the fallback.

Set one or more fields in `edit["prices"]` to change costs. The keys are
`ai`, `stats`, `armor`, `weapons`, `count`, `species` and `archetype`. Each value is an
integer from 0 (Off) to 4 (Nightmare), with Standard (2) as the default.
An unknown field or invalid rate discards that hook's budget reply.
Replies merge by key in path order. A later price for the same key wins.
For example, `edit["prices"]["count"] = JSONValue(1);` raises the cost
of additional enemies while leaving the amount of money alone.

- **AI, stats and armor** each have a separate counter per fighter. For
  `n` ranks in a category, the cumulative surcharge is
  `floor(n × (n − 1) / divisor)`. The divisors for Gentle, Standard, Brisk
  and Nightmare are 2, 6, 12 and 24. For example, three Endurance ranks
  cost 6, 4, 3 or 3 credits. Tactical drills share the AI counter.
- **Weapons and species** cost `1 + ceil(2 × (base − 1) / rate)`. A mouse
  (the `rat` character) always costs one credit, even with Species off. Weapons off still allows
  an unarmed recruit.
- **Count** controls the crowding surcharge on each additional recruit.
  The first has no surcharge. Off permits just that first recruit.

For sole control at the budget stage, set `exclusive` to true. Only that
reply applies and its option mask replaces the initial one. An integer
`priority` (default zero) chooses among exclusive replies, and separately
among valid review replacements. Larger values win. The first path wins
ties. To control both stages, respond to both.

For example, this replacement always sends two unarmed mice together.
Their price is five points, including one crowding point and two for the
escort. Put it in a hook file with the same include and `Init` as above.

```angelscript
void OnDirector(const JSONValue &in request, JSONValue &out edit) {
    JSONValue q = request;
    if (q["source"].asString() != "og-online-survival" ||
        q["task"].asString() != "wave") return;
    edit["priority"] = JSONValue(10);
    if (q["stage"].asString() == "budget") {
        edit["exclusive"] = JSONValue(true);
        edit["budget"] = JSONValue(5);
        edit["prices"]["count"] = JSONValue(2);
        edit["options"] = JSONValue(0);
    } else {
        edit["units"] = JSONValue(JSONarrayValue);
        edit["units"].append(DirectorRecruit(1, -1, 0, 0));
        edit["units"].append(DirectorRecruit(1, -1, 0, 0));
    }
}
```

## Use the shop in another mode

`DirectorWave(source, seed, battery, wave, waves, team, party)` returns
the reviewed JSON array. Call it on the host. Use one-based battery and
wave numbers. `DirectorWaves(battery)` gives the default wave count.

To inspect the effective budget, call `DirectorWaveQuote` with those same
arguments and pass the resulting object to `DirectorPlanWave(quote)`.
Planning that quote runs the review hooks without rerunning budget hooks.
Cache the reviewed units for deployment. For the native shop alone, call
`DirectorStock(seed, battery, wave, budget, options, prices)`. Pass the
**total** budget or omit it for the stock amount. The last two arguments
default to no upgrade options and Standard prices.

Each row is a `DirectorRecruit(kind, weapon = -1, upgrades = 0, squad = -1)`.
Survival interprets the numbers as follows.

| Field | Values |
| --- | --- |
| `kind` | 0 rabbit, 1 mouse (`rat`), 2 raider rabbit, 3 cat, 4 dog, 5 wolf |
| `weapon` | -1 none, 0 flint knife, 1 staff, 2 rapier, 3 bastard sword |
| `upgrades` | 64-bit plan. Keep it as `int64` so tactical ranks survive. |
| `squad` | -1 independent, otherwise the zero-based index of the leader. A leader points to itself and its escorts follow immediately. |

Get `int prices = DirectorPrices(q);` from the quote or review request.
Add `DirectorUnitPrice(kind, weapon, prices)`,
`DirectorCrowding(index, DirectorRate(q, "count"), battery)`,
`Online_EnemyUpgradeCost(plan, prices)` and `DirectorEscortPrice` per follower.
Reject negative prices and accumulate totals in `int64`. Use
`Online_BuyEnemyUpgrades(credits, options, seed, prices)` to build a plan
at those prices. The two low-level `Online_` calls retain their flat costs
when called without a price code. Pass the code when pricing a Director
proposal. A wolf cannot
carry a weapon. A recruit with a weapon cannot also buy armament.
The mode owns the actor and weapon assets. Once the actor exists, call
`DirectorInstallOrder(local_id, upgrades)` even for a zero plan.

Use `1 << DirectorEndurance` for a mask containing one option. Combine
masks with `|`, or pass `DirectorAll`. `DirectorWithRank(plan, option, rank)`
returns a new plan or -1 on error. `DirectorRank(plan, option)` reads a rank,
and `DirectorValid(plan, mask)` checks a whole plan. The option constants are
defined in [encounter_director.as](../../Data/Scripts/encounter_director.as).

| Option | Maximum rank |
| --- | ---: |
| `DirectorEndurance` | 12 |
| `DirectorPower` | 8 |
| `DirectorTraining` | 6 |
| `DirectorProtection` | 9 |
| `DirectorArmament` | 3 |
| `DirectorThrowDistance`, `DirectorThrowSpeed` | 6 |
| `DirectorJudgment`, `DirectorFeints`, `DirectorJumpKicks`, `DirectorAerial`, `DirectorThrows` | 5 |
| `DirectorArchetype` | 3 |

`DirectorAllowedOptions()` returns the session mask. Fixed presets use
ordinary training on every difficulty and reserve tactical drills for Insane.
With Dynamic archetype on, promotion ranks 0–3 mean Casual, Hardcore,
Expert and Insane. Only an Insane lobby can grant rank 3 and only that
rank can use drills. The promotion price curve applies to cumulative
totals of 3.5, 12.5 and 36 credits at Standard. Internally the Director uses
120 units per credit to retain fractional costs. It rounds up the combined
quote once, so the minimum whole budgets are 4, 13 and 36 credits.

`Online_EnemyArchetypeCeiling()` returns the highest purchasable rank,
or `-1` for a fixed preset. The character's `campaign_archetype` is its
actual rank. With dynamic ranks, a value of `-1` on a newly created
actor means its order is pending. Wait for rank 3 before enabling Insane
tactics. A zero-cost order starts at Casual.

Character mods that keep the standard enemy controller receive promotions
even without `SetCampaignScaling(float, float, float, float)`. In that case
the controller sets AI difficulty and applies Casual pace to the movement
and attack speeds the body exposes. Implement the callback to handle
stat upgrades and pace in the body itself.

`DirectorActivePlan(plan)` applies the current ceiling to a structurally
valid plan, including restored orders. The Director rejects a replacement
that would need this adjustment before deployment. Use `DirectorRank`
and `DirectorWithRank` to keep the promotion bits when editing orders.

## Modify existing enemies

Survival already has a session. In a solo campaign, Play normally releases
the lobby when nothing needs it. A mod that needs host authority for a
refit can keep a local player slot by adding a rule to its session declaration.
For example, this opts in only for the Overgrowth campaign.

```xml
<Session network_version="1" save_version="1">
    <Rule key="local_roster.com-wolfire-overgrowth-campaign" value="1"/>
</Session>
```

Replace the suffix with your lobby mode ID, or use `local_roster` alone
to opt in for every mode. The session uses the party's game rules without
opening a network connection. See the [Ice Cliff test hook](../../test/director/authored.as)
for an example that runs with Survival, Scaling and Progression disabled.

Call `DirectorRefit` at a boundary your mode chooses. No built-in mode
periodically refits live enemies. This example shares six credits across
the specified enemies. It can spend on endurance and training.

```angelscript
bool Reinforce(const array<int> &in local_ids, int seed) {
    int options = (1 << DirectorEndurance) | (1 << DirectorTraining);
    return DirectorRefit("my-pack", local_ids, 6, options, seed);
}
```

The optional last parameter is a team number for hooks. Pass local movement
object IDs once each. `DirectorTarget(id)` checks eligibility. The host
sorts by shared ID, divides the remaining credits among remaining targets
and sends the same two hook requests with `task` set to `refit`.
Each `targets` entry contains a shared `id`, eligible `options` and existing
Director `upgrades`. Review rows contain only `id` and `upgrades`. Keep every
ID in the same order. Armament is disabled for wolves and armed characters.

The budget buys **replacement** orders. To retain specific ranks, include
them in the reviewed order and pay their cost. Passing zero credits with
no hook adjustments clears the purchased ranks. The host checks the whole
group again after the callbacks. A duplicate, ineligible or disappeared
target rejects the request before any orders change. Success queues the
orders on the same actors. Stats and gear use the usual update pass, so
equipment can take a few frames to appear. The call creates no new fighter.
Read back the order with `DirectorCurrentOrder(id)`. Survival records the
current orders of surviving enemies. Other modes should persist the orders
alongside their actor records and reinstall them on deployment.

## Session wallets

Use your mod ID, a currency key and an account key. A key is 1–64 ASCII
letters, numbers or `-_.:`. Stable lobby slots or team numbers work well.
Progression uses the same engine wallet for coins. Its level meter keeps
XP in thousandths and consumes whole thresholds as they are crossed.
An account you create here has its own balance, even if named `xp`.

```angelscript
bool BuyRevive(uint slot) {
    return SessionWalletSpend("my-pack", "silver", "slot:" + slot, 3.5);
}
```

All functions take `(mod_id, currency, account)` first. Use finite,
nonnegative amounts. Prefer whole units for exact accounting.

| Function | Remaining arguments | Result |
| --- | --- | --- |
| `SessionWalletBalance` | `pending = false` | Spendable or pending amount, zero for a new account, -1 on invalid lookup |
| `SessionWalletCredit` | `amount, pending = false` | Grant to the chosen balance |
| `SessionWalletSpend` | `amount` | Debit only if the full amount is available to spend |
| `SessionWalletLose` | `amount, use_held = false` | Consume pending funds first, optionally covering a shortfall with spendable funds |
| `SessionWalletCommit` | | Transfer pending funds to spendable funds |
| `SessionWalletDiscard` | | Clear pending funds |

Writes return a boolean. Check it before granting a purchase. The host
writes and peers read. Declare a network version for synchronization and
a save version for persistence. The account book and stat modifiers are
separate from the JSON returned by `SessionGetModData`. All three share the
same 64 KiB per mod and 256 KiB session limits. Treat mods as trusted code
and use your own ID.

## Temporary stats

Declare a network version. `SessionSetStatModifier(mod_id, slot, stat, ranks)`
sets one signed contribution from -50 to 50. Repeating the call is safe.
Zero removes it. Use a lobby slot ID, including for bots. All contributions
sum with the purchased ranks before clamping the result to 0–50. Removing a
modifier restores the underlying purchases. Costs and unlocks are unchanged.
Read your contribution with `SessionStatModifier(mod_id, slot, stat)` and
the result with `SessionStatRank(slot, stat)`. Available keys are
`bone_health`, `flesh_health`, `damage`, `speed`, `fall_resistance`,
`throw_distance`, `throw_speed`, `stealth_passive`, `stealth_active`
and `luck`. Luck affects the number and weighting of cards offered on each level-up.

## Add a reward wallet

An active session mod can add its own checkbox to an event in **Currency rewards**.
Declare the option under the mod's own ID inside its session manifest.
For example, a mod named `my-guild` can opt in to a token payment on a weapon sale.

```xml
<LobbySetting key="my-guild.income.sale.tokens" path="Currency rewards"
              label="Tokens" description="Earn guild tokens when selling weapons."
              default="0" modes="campaign,arena,survival">
    <Choice>Off</Choice>
    <Choice>On</Choice>
</LobbySetting>
```

Each checked option pays the ordinary event amount into its provider's wallet
for the recipient's decimal seat ID. A split sale divides the price once before
crediting those accounts. The source keys are `damage`, `kill`, `sale`,
`checkpoint`, `round` and `match`. The latter two cover waves and batteries.
Choose `survival_waves` for the wave mode alone, `wolfire_survivors` for
continuous play or `survival` for both.
