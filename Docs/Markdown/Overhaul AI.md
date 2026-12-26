# Insane AI

Choose **Insane** in the lobby difficulty menu to give enemies Overhaul tactics under Expert rules. A companion set to **Lobby** follows that choice. Select Insane on an individual bot to give it the same tactics in an easier match. The **bot AI style** setting still decides its assignment.

The host can adjust **Insane AI** under Difficulty. Skill variation at 100% mixes novices, regulars and veterans. At 0% every fighter gets full skill. Jump kicks, air combat, weapon throws and feints each have a separate strength control. The switches cover positioning, flanking, morale, recovery, reactions and reading an opponent. Habit learning starts off. A map author can uncheck **AI - Overhaul** on a particular character to keep its ordinary AI.

## How scaling spends its points

The Director only buys tactical drills for Insane enemies. With **Dynamic archetype** on, select Insane as the maximum and enable **Archetype promotions**. Each enemy starts on Casual and needs three promotions before it can learn drills. The Director pays for training, equipment and promotions from the same budget. Each skill has up to five ranks. Its base cost is one credit per rank before the **AI training** price adjustment.

| Skill | Each rank adds | At rank five |
| --- | --- | --- |
| Judgment | 10% of the original gap to full skill | Closes half the gap |
| Feints | 10% of the base preference | +50% |
| Jump kicks | 6% | +30% |
| Aerial combat | 10% | +50% |
| Throws | 8% | +40% |

Companion AI promotions in the shop cost 1,800 coins for Hardcore, 3,400 for Expert, 10,000 for Insane and 15,000 for Scaling.

These multipliers apply after the character’s own preferences. Setting a drive to zero keeps it off. The fighter still needs a viable attack. Skill gates are 35% for reading openings, 45% for blade judgment, 60% for evaluating exchanges and 70% for checking dodge exits.

## Optional Overhaul 0.41.36 mod

Leave this older mod disabled to use the built-in fighters. It supplies its own character and enemy scripts, which take precedence over the built-in scripts when enabled.

The host can tune NPCs live under **F9 → Overhaul AI**. A level author can also tune each fighter in the character editor. Overhaul responds to all three original difficulty presets. The Difficulty Scaling adapter can raise four Overhaul controls on Insane enemies. An older controller that cannot report individual promotions keeps its authored controls in Dynamic archetype mode.

## What a fighter does

The character still chooses goals such as investigating, fighting or fleeing. In a fight, Overhaul adjusts the choice to rush, provoke or surround, then evaluates the current target for air maneuvers, throws, flanking, terrain, individual combat and team support. Different opponents can respond differently to the same player move because their style, gear, allies and recent observations affect which actions qualify. [Goal selection](../../mod/overgrowth-online/Data/Scripts/enemycontrol.as#L1212) · [Combat update](../../mod/overgrowth-online/Data/Scripts/aio_brain.as#L135)

- **Spacing and rhythm.** Footwork can angle in, feint an approach or retreat to draw a swing. Tempo can schedule a 0.4–0.9 second pause followed by a 0.8–1.4 second rush. Attacking during the pause can end it early. Close-combat sense checks for openings such as a whiff, an exposed back or a swing aimed at somebody else. [Footwork](../../mod/overgrowth-online/Data/Scripts/aio_mind.as#L867) · [Tempo](../../mod/overgrowth-online/Data/Scripts/aio_mind.as#L378) · [Opening response](../../mod/overgrowth-online/Data/Scripts/aio_combat.as#L145)
- **Reading the player.** The fighter tracks blocks, reversals and catches against individual opponents. Those counts lose 15% every ten game seconds. **Read the opponent** lets the fighter change its mix of attacks, feints and grabs. Repeated flying kicks have their own learning path. [Opponent memory](../../mod/overgrowth-online/Data/Scripts/aio_mind.as#L227) · [Learning from kicks](../../mod/overgrowth-online/Data/Scripts/aio_brain.as#L1092)
- **Defense.** An active block needs an eligible incoming attack, an available defense and an animation cue. The timing roll uses authored Block Skill, how predictable the attack is, the fighter's subgoal, follower status and base difficulty. A failed roll adds 0.4 seconds to the response, which can let the hit land. [Defense eligibility and block timing](../../mod/overgrowth-online/Data/Scripts/enemycontrol.as#L2410)
- **Group pressure.** With Group tactics on, fighters count allies already committed to the same target. The usual allowance is one striker on Casual and two on Hardcore or Expert. A team pressing its advantage can add one. Others flank or occupy the target's attention. A nearby fighter can jump the queue when the target swings at someone else. [Striker allocation and exceptions](../../mod/overgrowth-online/Data/Scripts/aio_brain.as#L4062)

## Controls you can use today

The four F9 sliders run from **0 to 2×** and default to **1×**. Each scales the fighter's authored value before personality and situational checks. These values control how readily an opportunity is taken. A value of 0.5 does not mean half of all attacks will use the move. [F9 controls](../../mod/overgrowth-online/Data/Scripts/overhaul_tab_ai.as#L18) · [Settings calculation](../../mod/overgrowth-online/Data/Scripts/aio_brain.as#L50)

- **Jump kicks** (`aio_jump_kicks`, authored default 0.5) affects offensive flying kicks, including opening, pursuit and close-range kicks. Rabbits, cats and rats can initiate them. [Species check](../../mod/overgrowth-online/Data/Scripts/aio_brain.as#L251)
- **Air combat** (`aio_air_combat`, 0.5) affects responses to an airborne opponent, including evasion, interception and landing punishment. For a test of repeated player jump kicks, start here and leave Jump kicks at 1× to keep ordinary offensive kick frequency comparable. [Interception](../../mod/overgrowth-online/Data/Scripts/aio_brain.as#L860) · [Landing response](../../mod/overgrowth-online/Data/Scripts/aio_brain.as#L938)
- **Weapon throwing** (`aio_throwing`, 0.5) affects attempts with suitable weapons, including throws at exposed or fleeing targets. Weapon sense also considers the value of keeping the weapon and whether the opponent catches throws. [Throw selection](../../mod/overgrowth-online/Data/Scripts/aio_brain.as#L3744)
- **Feints** (`aio_feints`, 0.3) affects attempts to draw a premature block. Read the opponent and personality can further change the decision. [Feint decision](../../mod/overgrowth-online/Data/Scripts/aio_brain.as#L3955)

**Individual and team switches.** F9 exposes Close-combat sense, Weapon sense, Fighting personalities, Read the opponent, Unpredictable footwork, Change the rhythm and Catch their breath. Group tactics controls flanking and striker allocation. Team tactics, Stick together and Morale control coordination and retreat. Movement options separately enable rolls, fast get-ups, fake retreats, wall maneuvers and ledge use. The debug section can display NPC goals and stealth cues or write individual decisions to the log with the `[AIO]` prefix. [Switches and debug options](../../mod/overgrowth-online/Data/Scripts/overhaul_tab_ai.as#L19)

**Per fighter.** The editor's four `AI -` sliders run from 0 to 1. A fighter can opt out of Overhaul, group or team tactics. `AI - Style` accepts auto, balanced, kicker, boxer, trickster, brawler or skirmisher. Authored Aggression, Ground Aggression, Block Skill, Block Follow-up, movement and attack speed, damage, resistance and weapon-catching skill are additional controls. Focus and peripheral sight distances and the optional Hearing Modifier govern detection. [Character parameters](../../mod/overgrowth-online/Data/Scripts/aschar.as#L16308) · [Overhaul parameters](../../mod/overgrowth-online/Data/Scripts/aschar.as#L16470) · [Hearing](../../mod/overgrowth-online/Data/Scripts/enemycontrol.as#L1094)

## Which difficulty settings reach Overhaul?

- **Casual, Hardcore and Expert all work.** Their combat difficulty values are 0, 0.5 and 1. The Game Difficulty slider supplies intermediate values. Overhaul reads this value live. Chase prediction looks back 150, 95 or 40 milliseconds respectively. An eligible aerial counter starts with a difficulty coefficient of 0.25, 0.50 or 0.75 before air skill and learned behavior. Feints use 0.10, 0.275 or 0.45 before their other multipliers. Group size changes at 0.5, so Hardcore and Expert share the ordinary striker allowance. The preset's game speed, tutorial and automatic ledge-grab settings retain their separate functions. [Preset definitions](../../Source/Internal/config.cpp#L364) · [Live difficulty read](../../mod/overgrowth-online/Data/Scripts/aschar.as#L2830) · [Chase prediction](../../mod/overgrowth-online/Data/Scripts/enemycontrol.as#L3183)
- **Active time, level or match completion, and performance** feed the host's encounter pressure when enabled. Off, Gentle, Standard, Brisk and Nightmare are rates for the relevant scaling controls. Choosing Nightmare for AI scaling does not select a fourth Overhaul combat preset. In a solo lobby on `fight_test.xml` with both mods active, completing an encounter added 4% pressure with the tested settings. The same live Overhaul fighter also changed from 0.5 to 1 when the host selected Expert. [Lobby settings](../../Data/Scripts/settings.as#L681) · [Difficulty Scaling rules](Campaign%20Difficulty.md)
- **AI training** controls how quickly the cost of training and drills rises. Only training on Insane enemies boosts the four Overhaul drives listed above. The host samples prices and income on load, retry, checkpoint or a new Arena match. The adapter scales each fighter’s authored drive up to its cap of 1. Overhaul then applies the host’s F9 choices and the fighter’s personality. An authored zero stays zero. [Bundled AI adapter](../../Data/Mods/og-online-scaling/Data/Scripts/scaling_ai_adapters.as)
- **Party stats, reinforcements, generated equipment and scaled perception** require the character methods and fields used by the native director. Overhaul supplies its own character script and handles its authored equipment and senses. [Director eligibility](../../Source/Online/campaign_difficulty.cpp)
- **Friendly Progression** can award damage and defeat XP and assess both penalties with Overhaul enabled. The adapter observes health and knockout transitions on the machine simulating each fighter. Purchased character stats, gear delivery, bot AI tiers and stealth factors still require the corresponding character hooks. [XP adapter](../../Data/Mods/og-online-scaling/Data/Scripts/scaling_overhaul_xp.as) · [Progression delivery](../../Source/Online/campaign_difficulty.cpp)
- **Large Battles → Team → Skill** is Overhaul's own 0–1 spawn control. It sets block skill and follow-up, attack speed, damage and knockback, movement speed, aggression, ground aggression and damage resistance. Toughness, equipment and the team's AI mode are additional independent choices. [Battle fighter setup](../../mod/overgrowth-online/Data/Scripts/aio_battle.as#L937)

## Group tactics

Overhaul calculates its simultaneous-striker allowance in both team orders and individual group decisions. That cap is internal to Overhaul. The bundled adapter uses the four exposed per-fighter drives. [Team orders](../../mod/overgrowth-online/Data/Scripts/aio_brain.as#L3173) · [Group decisions](../../mod/overgrowth-online/Data/Scripts/aio_brain.as#L4098)
