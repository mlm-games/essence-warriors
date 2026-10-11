# Essence Warriors

Top-down twin-stick roguelite in the Soul Knight mould, vector rigs, built for
web portals (Poki, Playgama, CrazyGames, Y8) with desktop as the dev target.
One tree, one sim, two front doors; the sim never sees the SDK.

Pillar: **read the room in one glance, move or die.** Every fight must be
legible from a phone in landscape: silhouette, telegraph, then consequence.
Everything below serves that or gets cut.

The read is not decoration, so it has surface: the auto-aimed body is ringed at
its feet, a winding-up archer draws a line to the player, a telegraphing body
wears an expanding ring, a boss carries a bar across the top, and whatever is
on the player (burning, frozen, poisoned, stunned, shocked) is named on the
HUD. If the player cannot see the threat, the mechanic is not finished.

Non-goals: story, inventory management, multiplayer, any screen that scrolls on
a phone. We take Soul Knight's *systems* (energy weapons, auto-aim, character
skills, forge unlocks, buffs, loop-after-win) and none of its assets, look, or
characters: our palette, our rigs, our names.

## The run

Mechanics follow the source game exactly; names and art are ours. Where the two
differ, this document records the difference on purpose.

- 3 stages × 5 rooms (15). Rooms 5, 10 and 15 are bosses; 15 is a win and
  starts **Loop mode**: the same 15 rooms again, every enemy tiered up, endless
  until death.
- A room seals its doors until every enemy in it is dead. On the clear, one
  chest opens in the middle of the floor, and the doors unlock. **Doors are
  exits, not rewards** — they carry nothing.
- A **blessing** (choose 1 of 3, 7 slots, lasts the whole run) is offered at
  rooms 1, 3, 5, 8, 10 and 15, and nowhere else.
- **Champion rooms** appear on rooms 4, 8 and 13: every enemy wears the
  champion shell at 2.5× health. They are optional fights.
- Death banks essence and lands on the interstitial — the `Phase`/`BreakThen`
  contract, unchanged.

## Controls

| Surface | Move | Aim | Fire | Dash | Skills | Swap |
| --- | --- | --- | --- | --- | --- | --- |
| Touch | left stick | auto-aim, right stick nudges | hold fire / aim stick | dash button | two skill buttons | swap button |
| Keyboard | WASD/arrows | mouse | hold mouse or `J` | `Space` / right click | `E`, `Q` | `Tab` |

**Auto-aim is always on** and picks the nearest enemy inside a cone around the
stick; the cursor and the right stick override it. This is the control the
genre runs on, so it is never switched off.

**The attack button is context sensitive**: with something in melee range it
becomes a free knife swipe that costs no energy; otherwise it fires. Standing
in a boar's face and swinging is a real answer, and it is the panic button when
the pool is empty.

## Player

The source game's model, unchanged:

- **Health** never regenerates. **Armor** absorbs before health and returns at
  1/s after 3 seconds out of combat. **Energy** is ammunition and never returns
  on its own: every point comes from a chest, an orb or a boss. **Defense**
  reduces damage on a diminishing curve (100 defense still removes only 12).
- **Crit chance** is a flat percentage added to every weapon; a crit does double
  damage. **Melee** is the knife, free, for when something is in your face.
- **Two weapons** are carried and swapped at will. Picking one up pushes the
  other onto the floor rather than destroying it.
- Post-hit mercy frames are 0.55s.
- **Characters** are stat lines plus two skills on separate cooldowns. Volt
  (6/5/180) is the starter and the only one owned from the start; the rest cost
  essence. Archetypes are deliberately spread: a 1-heart/9-armor bulwark, a
  9-heart/1-armor berserker, a 3-heart/deep-pool caster, a high-crit roller.

## The one pool

Essence is the entire economy, and it has exactly two mouths.

- **It fires your weapons.** One to a dozen per shot, and it never regenerates
  on its own.
- **It buys everything else.** Blessing cards cost 45–110. The shrine sells
  essence capacity, hearts, armor, and a mid-run blessing for 30–80 a head,
  deepening with the floor.

The only faucet is a corpse. What a room pays out is what you have to split
between shooting and building, so a run is a live allocation decision made
every time a card goes up or a shrine appears in the corner. Spend nothing and
you cannot clear the floor; spend everything and you end the run with a full
pool and no build.

**Whatever is still in the pool when the run ends is what you bank.** That is
the pressure in the other direction, and the reason a blessing is never free.

Everything else about the presentation follows from this: the HUD shows the
pool count and its ceiling on one track, the cards carry their prices, a card
you cannot afford is dimmed and silent, and the refusal has its own sound. A
choice you are allowed to make for free is not a choice.

## Weapons

One table in `sim/weapons.rs`, one row per gun, every shot paid for out of the one pool. A row is not a match arm, so
the hundred-and-twenty-first gun is data rather than a new code path. Each row
carries the numbers a player checks — damage, energy cost, an inaccuracy cone
in whole degrees, crit chance — plus its **category**, its **rarity**, its
**element**, and its **attack pattern**.

Fifteen categories (pistol, SMG, shotgun, rifle, sniper, laser, bow, staff,
launcher, cannon, sword, hammer, spear, claw, throwing) and thirteen patterns
(single, burst, spray, rail, lob, beam, chain, radial, bounce, homing, return,
swing, charge). That is the whole behavioural vocabulary; every gun is a row
that picks one of each. 122 guns, 7 rarities each with its own colour, 4
elements, and 9 attachments.

| Gun | Pattern | Note |
| --- | --- | --- |
| Magpin (starter) | single | one round, one energy |
| Thistle | spray | six pellets in a 26° cone |
| Lance | rail | through three bodies |
| Arc Rod | chain | three links of lightning |
| Mortar | lob | shell with a big splash |
| Kings Bellow | spray | nine pellets, legendary |
| Anvil | swing | stuns on crit, as all hammers do |
| Moonblade | return | cuts a circle and comes home |
| Heavens Arch | charge | draw for 1.6× the damage |

**Four things a critical hit can do, and the rules that pick between them**,
because getting this wrong makes every elemental gun wrong:

| Rule | Weapons | Behaviour |
| --- | --- | --- |
| `Double` | plain solid projectile | 2× damage |
| `StatusOnly` | elemental, and all hammers | applies the status, damage unchanged |
| `StatusRandom` | splash | no critical at all; the status rolls per hit |
| `Never` | continuous beams | nothing |

Splash cannot crit (except melee, which can), hammers always stun rather than
double, and a beam never crits.

**Seven rarities** scale damage and size only, never behaviour, so a legendary
Cleaver still plays like a Cleaver. Colour is the flash on pickup: white,
green, blue, purple, orange, red, magenta. The top two refuse attachments.

**One attachment per weapon**, rolled on drops: damage, cheaper shots, an extra
round, a narrower cone (with the leftover degrees rolling into crit), faster,
crit-pierce, or an elemental stone.

**The forge takes a weapon after a number of *picks* set by its rarity**: 2 for
common through 10 for legendary. Not a flat count of shots.

**A melee weapon is the attack button, not a side action.** It swings as far as
it says, hits everything inside its arc, and clears whatever the enemy fired
into that arc — which is the entire reason to carry a sword and not just a gun
with a bigger number. Bare hands still do the short knife swipe.

## Buffs

Seven slots, held for the whole run, offered three at a time at the six
blessing levels. Taking one with the hand full replaces the oldest. The set
covers hearts, armor, energy, crit, piercing crits, speed, elemental shots,
extra rounds, pierce, damage, attack speed, cooldown, instant armor, crit
healing, kill bursts, damage reduction and the one energy trickle the game
otherwise never allows.

## Status effects

Burn, freeze, poison, stun, electrify, vulnerable — on both sides. Enemies
shrug off half of every duration, and four fifths of it while enraged, so a
status-heavy build cannot lock a boss down. Freeze and stun stop the player
moving and firing, and pause the skill cooldowns while they last.

## Enemies

Five archetypes plus three bosses, one rig and one small AI each. Every enemy
telegraphs before its dangerous frame — the telegraph is the readability
budget, so it is part of the AI, not decoration.

| Enemy | Behaviour | Telegraph |
| --- | --- | --- |
| Grunt | stops at range, fires once | 0.3s |
| Boar | charges in a straight line, 2 contact damage | 0.45s crouch |
| Shaman | fires three shots that split on impact | 0.35s |
| Cactus | never moves, throws a returning boomerang | 0.3s |
| Flower | never moves, spits a nine-way fan | 0.25s |
| Giant | stomp, five clumps that burst where they land | 0.6s |
| Elite Archer | draws a line, then a fast knockback arrow | 0.7s |
| Bosses (rooms 5, 10, 15) | rings of shots, aimed volleys, adds | 0.55s |

**Only the boars and the bosses hurt by touch.** A grunt walking into you is
not a hit; that rule is the difference between a run and a coin flip.

Bosses **enrage once, below half health, and stay enraged**: faster volleys,
more shots, faster projectiles, faster status recovery.

Live caps: 24 enemies, 200 bullets. Over cap the spawner stalls rather than
drops frames. Loop mode multiplies health and speed by loop.

## Meta-progression

Two currencies, as in the source: **coins** are earned during a run and spent
inside it, **essence** banks at the end and buys characters and weapons
out of run.

- Save: `essence`, `best_floor`, `total_runs`, `wins`, `loops`, `characters`,
  `weapons`, `picks` (forge progress), `uses`, `schema`.
- Cloud merge folds each field the way `best_score` folds today; a newer local
  `schema` wins on conflict.
- Stretch, only after the run is fun: pets, daily challenge, achievements.

## Art direction

Rigs, not sprites (template contract): `.ren` is the source of truth and ships
via `include_str!`; the `.svg` from renamite/VectorCraft is the authoring
export.

- House style stays: flat saturated fields, no gradients, every shape wears the
  same ink outline (~3 design units at the 960×540 grid), characters are
  stickers with a belly patch and cream eyes.
- Palette: keep `INK #1E2A4A`, `CREAM #FFF8EA`, `GOLD #FFC93C`, `CYAN #46C8F5`,
  `PINK #FF9EB1`, `CORAL #F4716A`, `GREEN #7BD88F` exactly as `ui/palette.rs`
  defines them. Stages are the same sunburst world in darker sibling tones
  (SKY_DARK family), so bright stickers keep popping on any phone screen.
- Enemies are coded by hue, never shape alone: chasers cyan, shooters coral,
  chargers pink, splitters green, bosses gold. The player is cream/gold.
- Weapon tier reads as outline weight and core fill, not new art.
- Rigs, authored in renamite. Authored and wired:

| Rig | Size | Notes |
| --- | --- | --- |
| `player` | 64 | hood, ink visor, two gold eyes |
| `grunt` | 44 | cream body, ink eye band, pistol stub |
| `boar` | 52 | low and wide, two horns, it charges |
| `shaman` | 48 | hooded, green orb on a staff |
| `cactus` | 44×56 | tall, arms out, pink bloom |
| `flower` | 46 | four petals, a cream core |
| `giant` | 68 | two fists, heavy brow |
| `archer` | 48 | hooded, drawn bow |
| `kiln` / `spire` / `king` | 120 / 120 / 150 | furnace, split crown, crowned jaw |

- Still to author: projectile rigs per weapon class, heart/chest/buff icons,
  per-stage backdrop tints, and a skin per unlocked warrior.

- `src/rigs.rs` is a host *pool* per rig type: one `Vec<PlayerHostRef>` per
  archetype, indexed by entity order, wrapping at the pool cap, playback ticked
  per host. Zipping one host per entity breaks the moment a room fills up.
- Text: Fredoka Bold, cream with an ink stroke on the arena, plain ink on cream
  cards, always `single_line`. No new fonts, no Material Symbols in the arena.

## Audio

Procedural through the existing `app/audio.rs` cue queue. Cues: fire per weapon
class, hit, enemy death, player hurt, dash, skill, essence pickup, buff, chest,
floor clear, boss telegraph. Mute stays player-owned in the save.

## UI

960×540 design grid, unchanged. Three bars top-left (hearts, armor, energy),
coin and room chips across the top, the corner cluster on the right. Two skill
buttons and a swap button bottom-right above the dash. Buff slots sit under the
weapon chip. Death panel gains one line: essence banked + best room. The menu
gains the warriors row (stat line, both skills, price) and the armory (forge
progress or price) — the only two new screens.

## Performance budget

60fps on a mid-range Android inside a portal iframe. Sim fixed 60Hz, render one
ZStack, ≤ 30 rig surfaces live, no per-frame allocation beyond the existing
`Pops` vectors, bullet/enemy storage in reused `Vec`s. Verify on real hardware
at floor 15 with 40 enemies and Loop ×2 before adding a sixth enemy or weapon.

## Task split

Rigs (renamite/VectorCraft, then `assets/rigs/*.ren`):
1. `volt` idle + dash, `heart` fill, `essence` pickup
2. `wisp`, `spitter`, `ram`
3. `bloom`, `mote`, `weaver`
4. `kiln`, `spire`, `king`
5. projectile rigs, `chest`, buff icons, `arena` backdrop (3 tints)
6. armory and character card frames

Sim (Rust, `src/sim/`):
1. `state.rs`: player HP/dash/skill, `aim` in `InputState`, stage/floor state,
   kill quota, loop multiplier
2. `combat.rs`: bullet step, hits, contact damage, knockback, deaths, drops
3. `weapons.rs`: the weapon table, pattern dispatch, drops, forge counts
4. `enemies.rs`: five AIs + spawner + caps
5. `bosses.rs`: three phase-loop bosses
6. `buffs.rs`: the buff table and application
7. `arena.rs`: floor templates, stage tints, chest and gate
8. `progression.rs`: essence, characters, unlocks, save schema + cloud merge
9. `sim/mod.rs`: schedule order and per-floor reset

Shell/UI (`src/app`, `src/ui`):
1. aim merge for mouse/right stick + auto-aim cone, fire button (touch)
2. rig pools in `rigs.rs`
3. HUD hearts/energy/essence/floor pips, skill button
4. armory and character menu screens
5. new sfx cues and the audio director

## Risks

- Rig host pooling with `!Send` hosts: pools live in the shell only, indexed by
  entity order; the sim stays free of rig types (template contract).
- Auto-aim plus touch fire is the make-or-break control — prototype on a real
  phone before the enemy roster exists.
- Cost of 40 enemies × rig surfaces: measure on device early, then hold the
  caps.
- 15 floors is a lot of arenas: three templates per stage (9 total), tinted
  and replayed with different seeds, beats authoring fifteen rooms.
