# Essence Warriors

Top-down twin-stick roguelite in the Soul Knight mould, vector rigs, built for
web portals (Poki, Playgama, CrazyGames, Y8) with desktop as the dev target.
One tree, one sim, two front doors; the sim never sees the SDK.

Pillar: **read the room in one glance, move or die.** Every fight must be
legible from a phone in landscape: silhouette, telegraph, then consequence.
Everything below serves that or gets cut.

Non-goals: story, inventory management, multiplayer, any screen that scrolls on
a phone. We take Soul Knight's *systems* (energy weapons, auto-aim, character
skills, forge unlocks, buffs, loop-after-win) and none of its assets, look, or
characters: our palette, our rigs, our names.

## The run

- 3 stages × 5 floors (15). Floors 5 and 10 are stage bosses, floor 15 is the
  final boss and a win. A win starts **Loop mode**: the same 15 floors again,
  every enemy tiered up, endless until death. That is the "one more run" hook
  the portal session needs, and it costs zero new content.
- A floor is one arena from hand-authored templates filled from a seed: cover
  blocks, spawn gates, a chest, and a gate that opens on the kill quota.
- A floor is 30–45s; a full run is 7–9 minutes. Death or win both bank essence
  and land on the interstitial — the existing `Phase`/`BreakThen` contract,
  unchanged.
- `run_time_left` survives as "floor time left" so the HUD, the pause gate and
  the break watchdog keep working untouched.

## Controls

| Surface | Move | Aim | Fire |
| --- | --- | --- | --- |
| Touch | left stick (existing `ui/touch.rs`) | auto-aim + right-half nudge | hold fire button |
| Keyboard | WASD/arrows | mouse position | hold mouse |
| Gamepad | left stick | right stick | hold RT |

Auto-aim is a Soul Knight staple and the reason the genre works on touch: the
sim aims at the nearest enemy within a cone of the stick direction (or a radius
around the player when the stick is centred). Mouse and right-stick aim override
it. `aim: Vec2` joins `dir` in `InputState`; the shell merges all three sources
the way `dir` is merged today.

## Player

- HP, contact damage, 0.6s invulnerability with knockback. A dash with brief
  i-frames, on a cooldown. Movement, radius and clamping stay `PLAYER_*` in
  `state.rs`.
- **Characters** replace skins: 5 warriors, each a passive plus one active skill
  on a cooldown button. Start with Volt (fast fire). Unlock with essence:
  Bramble (lifesteal on hit), Cinder (burning bullets), Tide (dash leaves a
  shock), Quartz (shield that blocks one hit per floor), Null (bullets pierce).
  This is the character sheet, priced and data-driven — no gameplay branches
  per character beyond passives read from a table.

## Weapons

Energy, not ammo: each weapon carries an energy pool that drains while firing
and regenerates when holstered. No ammo resets, no dry runs, but no infinite
spam either. One table in `sim/weapons.rs`, keyed by enum; fire is
(weapon, pos, aim, rng) pushing bullets.

| Weapon | Behaviour | Energy |
| --- | --- | --- |
| Sparks (starter) | fast single shot | cheap, never empty |
| Thistle | shotgun cone of 5 | mid |
| Lance | piercing beam, hits 3 | mid |
| Arc Rod | chain to nearest, chains 2, no bullet entity | high |
| Mortar | lobbed AoE | high |
| Echo | fires the last weapon you carried alongside Sparks | mid |

Weapons drop from enemies and chests at three tiers (common/rare/epic: tier
scales damage and size, never behaviour). **Forge**: use a weapon 8 times and it
unlocks for the armory; parts from bosses craft the rares. Both are pure save
data.

## Buffs

Floor pickups grant one temporary buff for the rest of the floor: damage, fire
rate, extra projectile, piercing, shield, speed, homing. Two max at once, so a
build emerges without a stat screen. The buff set is data, not UI.

## Enemies

Five archetypes plus three bosses, one rig and one small AI each. Every enemy
telegraphs before its dangerous frame — the telegraph is the readability
budget, so it is part of the AI, not decoration.

| Enemy | Behaviour | Telegraph |
| --- | --- | --- |
| Wisp | chases, contact damage | none, slow and low HP |
| Spitter | keeps distance, arcs shots | windup glow 0.35s |
| Ram | paces, then dashes in a line | crouch/flash 0.4s |
| Bloom | chases, splits into 2 motes on death | none, the split is the surprise |
| Weaver | orbits, fires spread at range | raise 0.3s |
| Boss: Kiln (5), Spire (10), Hollow King (15) | phase loops of bursts + adds | raise before each burst |

Live caps: 40 enemies, 200 bullets, 24 pickups. Over cap the spawner stalls
rather than drops frames. Loop mode multiplies HP and speed by 1 + 0.25×loop.

## Meta-progression

- Currency: **essence** (enemy drops, chests, boss kills, floor clear).
- Essence spends on: characters, weapon blueprints at the forge, buff slots.
- Save grows: `essence`, `best_floor`, `total_runs`, `wins`, `loop`,
  `characters: Vec<CharacterId>`, `weapon_uses: Map<WeaponId, u32>`,
  `unlocked_weapons: Vec<WeaponId>`, `parts`, `schema: u32`.
- Cloud merge folds each field the way `best_score` folds today; a newer local
  `schema` wins on conflict.
- Stretch, only after the run is fun: daily challenge (fixed seed, 3 buffs,
  3 debuffs), achievements.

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
- Rigs to author, artboard sizes in design units:

| Rig | Size | Playback |
| --- | --- | --- |
| `volt` (player + 4 unlocked skins) | 62 | idle bob, dash stretch |
| `wisp` | 44 | hover |
| `spitter` | 52 | windup frame |
| `ram` | 58 | crouch + dash frames |
| `bloom` / `mote` | 52 / 26 | jitter |
| `weaver` | 46 | orbit bob |
| `kiln` / `spire` / `king` | 120 / 120 / 150 | raise + fire frames |
| projectiles: `spark`, `thorn`, `bolt`, `lance`, `arc`, `shell` | 12 / 18 / 14 / 26 / 10 / 16 | spin where useful |
| pickups: `essence`, `heart`, `chest`, `buff` icons | 24 / 26 / 46 / 30 | pulse |
| `arena` (backdrop, 3 stage tints) | 960×540 | static |

- `src/rigs.rs` becomes a host *pool* per rig type (zipping entities to one
  host each, as today, breaks at 40 enemies): one `Vec<PlayerHostRef>` per type
  indexed by entity order, wraparound at the pool cap, playback ticked per host
  exactly as now.
- Text: Fredoka Bold, cream with an ink stroke on the arena, plain ink on cream
  cards, always `single_line`. No new fonts, no Material Symbols in the arena.

## Audio

Procedural through the existing `app/audio.rs` cue queue. Cues: fire per weapon
class, hit, enemy death, player hurt, dash, skill, essence pickup, buff, chest,
floor clear, boss telegraph. Mute stays player-owned in the save.

## UI

960×540 design grid, unchanged. Hearts top-left, energy pips under them,
essence chip top-center, floor pips and stage name top-right beside the
existing pause/mute icon buttons. Skill button bottom-right above the fire
button; the aim zone is the whole right play area and draws nothing. Death panel
gains one line: essence banked + best floor. Menu gains the armory (weapon
cards with forge counts and essence prices) and the character row — the only
two new screens.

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
3. `weapons.rs`: energy table, fire functions, tiers, drops, forge counts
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
