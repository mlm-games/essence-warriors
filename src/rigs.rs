//! The art layer: renamite rigs for the player and the pickups, drawn shapes
//! for everything else. `.ren` text is the source of truth and what ships
//! (`include_str!`); `repame-view2d` paints each rig as a Repose view, so art
//! is vector and resolution independent.
//!
//! Hosts are `Rc<RefCell<..>>` and therefore `!Send`: they live here in the
//! shell, never in the sim world. The sim owns positions; this file turns them
//! into surfaces and ticks playback. Every rig type gets a pool indexed by
//! entity order and wraps at the cap, because one host per entity stops working
//! the moment a floor holds more than a handful of bodies.

use bevy_ecs::prelude::*;
use glam::Vec2;
use repame_view2d::{PlayerHostRef, actors_view, host_from_str};
use repose_core::prelude::{Color, Modifier, View};
use repose_core::{Dp, RenderContext};
use repose_ui::{Box as RBox, Spacer, ViewExt as _, ZStack};

use crate::sim::arena::Arena;
use crate::sim::enemies::{Enemy, EnemyKind, def, is_boss};
use crate::sim::rooms::Room;
use crate::sim::state::{Bullet, Chest, Drop, PLAYER_R, Pickup, Player, Pops, RunState, Shrine};
use crate::sim::status::Statuses;
use crate::sim::weapons::{Prop, Rarity, def as wdef};
use crate::ui::palette::{self, CREAM, PINK, label, rect};

const BACKDROP: &str = include_str!("../assets/rigs/backdrop.ren");
const PLAYER: &str = include_str!("../assets/rigs/player.ren");
const COIN: &str = include_str!("../assets/rigs/coin.ren");
const BURST: &str = include_str!("../assets/rigs/burst.ren");
const GRUNT: &str = include_str!("../assets/rigs/grunt.ren");
const BOAR: &str = include_str!("../assets/rigs/boar.ren");
const SHAMAN: &str = include_str!("../assets/rigs/shaman.ren");
const CACTUS: &str = include_str!("../assets/rigs/cactus.ren");
const FLOWER: &str = include_str!("../assets/rigs/flower.ren");
const GIANT: &str = include_str!("../assets/rigs/giant.ren");
const ARCHER: &str = include_str!("../assets/rigs/archer.ren");
const KILN: &str = include_str!("../assets/rigs/kiln.ren");
const SPIRE: &str = include_str!("../assets/rigs/spire.ren");
const KING: &str = include_str!("../assets/rigs/king.ren");

const COIN_HOSTS: usize = 28;
const BURST_SLOTS: usize = 12;
/// Live bodies per enemy rig. A busy room wraps rather than allocating, which
/// is the whole reason these are pools and not one host per entity.
const GRUNT_HOSTS: usize = 12;
const BOAR_HOSTS: usize = 8;
const SHAMAN_HOSTS: usize = 6;
const CACTUS_HOSTS: usize = 6;
const FLOWER_HOSTS: usize = 6;
const GIANT_HOSTS: usize = 4;
const ARCHER_HOSTS: usize = 6;
const BOSS_HOSTS: usize = 1;

/// A rig type's worth of hosts, handed out by index and wrapped at the cap.
struct Pool {
    hosts: Vec<PlayerHostRef>,
}

impl Pool {
    fn new(name: &str, source: &str, count: usize) -> Self {
        let rig = |_: ()| {
            host_from_str(source)
                .unwrap_or_else(|error| panic!("rig {name} did not parse: {error}"))
        };
        Self {
            hosts: (0..count).map(|_| rig(())).collect(),
        }
    }

    fn at(&self, index: usize) -> PlayerHostRef {
        self.hosts[index % self.hosts.len()].clone()
    }

    fn tick(&self, dt: f64) {
        for host in &self.hosts {
            host.borrow_mut().tick_playback_fixed(dt);
        }
    }
}

pub struct Rigs {
    backdrop: PlayerHostRef,
    player: Pool,
    coins: Pool,
    bursts: Pool,
    grunt: Pool,
    boar: Pool,
    shaman: Pool,
    cactus: Pool,
    flower: Pool,
    giant: Pool,
    archer: Pool,
    kiln: Pool,
    spire: Pool,
    king: Pool,
}

impl Default for Rigs {
    fn default() -> Self {
        Self::new()
    }
}

impl Rigs {
    pub fn new() -> Self {
        Self {
            backdrop: host_from_str(BACKDROP)
                .unwrap_or_else(|error| panic!("rig backdrop did not parse: {error}")),
            player: Pool::new("player", PLAYER, 1),
            coins: Pool::new("coin", COIN, COIN_HOSTS),
            bursts: Pool::new("burst", BURST, BURST_SLOTS),
            grunt: Pool::new("grunt", GRUNT, GRUNT_HOSTS),
            boar: Pool::new("boar", BOAR, BOAR_HOSTS),
            shaman: Pool::new("shaman", SHAMAN, SHAMAN_HOSTS),
            cactus: Pool::new("cactus", CACTUS, CACTUS_HOSTS),
            flower: Pool::new("flower", FLOWER, FLOWER_HOSTS),
            giant: Pool::new("giant", GIANT, GIANT_HOSTS),
            archer: Pool::new("archer", ARCHER, ARCHER_HOSTS),
            kiln: Pool::new("kiln", KILN, BOSS_HOSTS),
            spire: Pool::new("spire", SPIRE, BOSS_HOSTS),
            king: Pool::new("king", KING, BOSS_HOSTS),
        }
    }

    /// The rig pool a given archetype draws from. One place decides both which
    /// art a body wears and how many hosts back it.
    fn enemy_pool(&self, kind: EnemyKind) -> &Pool {
        match kind {
            EnemyKind::Grunt => &self.grunt,
            EnemyKind::Boar => &self.boar,
            EnemyKind::Shaman => &self.shaman,
            EnemyKind::Cactus => &self.cactus,
            EnemyKind::Flower => &self.flower,
            EnemyKind::Giant => &self.giant,
            EnemyKind::EliteArcher => &self.archer,
            EnemyKind::Kiln => &self.kiln,
            EnemyKind::Spire => &self.spire,
            EnemyKind::King => &self.king,
        }
    }

    /// Sim-rate playback tick: a paused game freezes the art instead of
    /// banking wall-clock time. `steps` is the number of fixed ticks that ran.
    pub fn tick(&mut self, steps: u32) {
        if steps == 0 {
            return;
        }
        let dt = f64::from(steps) / 60.0;
        self.backdrop.borrow_mut().tick_playback_fixed(dt);
        self.player.tick(dt);
        self.coins.tick(dt);
        self.bursts.tick(dt);
        for pool in self.enemy_pools() {
            pool.tick(dt);
        }
    }

    fn enemy_pools(&self) -> [&Pool; 10] {
        [
            &self.grunt,
            &self.boar,
            &self.shaman,
            &self.cactus,
            &self.flower,
            &self.giant,
            &self.archer,
            &self.kiln,
            &self.spire,
            &self.king,
        ]
    }

    /// Everything below the UI. `vp` is the live surface in dp; the grid
    /// scales through `s`.
    pub fn world_view(&self, world: &mut World, ctx: &RenderContext, vp: [f32; 2]) -> View {
        let s = grid_scale(vp);
        let mut layers = vec![self.backdrop_layer(ctx)];
        layers.extend(self.cover_layers(world, vp, s));
        if world.resource::<RunState>().playing() {
            self.door_layers(world, vp, s, &mut layers);
            self.enemy_layers(world, ctx, vp, s, &mut layers);
            self.bullet_layers(world, vp, s, &mut layers);
            self.essence_layers(world, ctx, vp, s, &mut layers);
            self.burst_layers(world, ctx, vp, s, &mut layers);
        }
        if world.resource::<RunState>().playing() {
            self.player_layer(world, ctx, vp, s, &mut layers);
            self.target_layer(world, vp, s, &mut layers);
            self.boss_layer(world, vp, s, &mut layers);
            self.telegraph_layer(world, vp, s, &mut layers);
            self.flash_layers(world, vp, s, &mut layers);
        }
        if let Some(banner) = banner_view(world, vp, s) {
            layers.push(banner);
        }
        ZStack(Modifier::new().fill_max_size()).child(layers)
    }

    /// The archer's aim line: a thin red streak from bow to body, exactly as
    /// wide as the shot that follows, so the dodge is legible rather than
    /// guessed.
    fn telegraph_layer(&self, world: &mut World, vp: [f32; 2], s: f32, layers: &mut Vec<View>) {
        for (from, to) in crate::sim::combat::telegraph_lines(world) {
            layers.push(capsule(vp, s, from, to, 3.0, palette::CORAL));
        }
    }

    /// The body auto-aim has picked, ringed at its feet. Without it the player
    /// is shooting at something they cannot point at, which is exactly the
    /// confusion the genre solved by marking the target.
    fn target_layer(&self, world: &mut World, vp: [f32; 2], s: f32, layers: &mut Vec<View>) {
        let Some(pos) = world.query::<&Player>().iter(world).next().map(|p| p.pos) else {
            return;
        };
        let aim = world.resource::<crate::sim::state::InputState>().aim;
        if let Some(target) = crate::sim::combat::auto_aim_target(world, pos, aim) {
            layers.push(ring(
                vp,
                s,
                target + Vec2::new(0.0, 6.0),
                15.0,
                palette::CORAL,
            ));
        }
    }

    /// The boss's health, across the top of the arena. A boss is the only fight
    /// where the player needs to know how much is left before deciding to
    /// retreat.
    fn boss_layer(&self, world: &mut World, vp: [f32; 2], s: f32, layers: &mut Vec<View>) {
        let boss: Option<(Vec2, f32, f32)> = world
            .query::<&Enemy>()
            .iter(world)
            .filter(|enemy| is_boss(enemy.kind))
            .map(|enemy| (enemy.pos, enemy.hp, enemy.hp_max))
            .next();
        let Some((_, hp, max)) = boss else {
            return;
        };
        if max <= 0.0 {
            return;
        }
        let width = 420.0;
        let y = 122.0;
        let x = (crate::ui::DESIGN[0] - width) * 0.5;
        layers.push(RBox(
            rect(vp, s, [0.0; 4], [x, y, x + width, y + 18.0])
                .background(palette::INK)
                .clip_rounded(Dp(9.0 * s))
                .hit_passthrough(),
        ));
        let filled = width * (hp / max).clamp(0.0, 1.0);
        layers.push(RBox(
            rect(vp, s, [0.0; 4], [x, y, x + filled, y + 18.0])
                .background(if hp < max * 0.5 {
                    palette::CORAL
                } else {
                    palette::GOLD
                })
                .clip_rounded(Dp(8.0 * s))
                .hit_passthrough(),
        ));
        layers.push(
            RBox(
                rect(vp, s, [0.0; 4], [x, y, x + width, y + 18.0])
                    .align_items(repose_core::prelude::AlignItems::CENTER)
                    .justify_content(repose_core::JustifyContent::CENTER)
                    .hit_passthrough(),
            )
            .child(label(
                Modifier::new(),
                if hp < max * 0.5 { "ENRAGED" } else { "BOSS" },
                12.0,
                palette::CREAM,
                s,
            )),
        );
    }

    fn backdrop_layer(&self, ctx: &RenderContext) -> View {
        RBox(Modifier::new().fill_max_size()).child(actors_view(self.backdrop.clone(), ctx.clone()))
    }

    /// The player rig, with mercy frames drawn as a ring rather than by
    /// flickering the body out of existence: a silhouette that blinks is a
    /// silhouette you cannot find on a busy floor.
    fn player_layer(
        &self,
        world: &mut World,
        ctx: &RenderContext,
        vp: [f32; 2],
        s: f32,
        layers: &mut Vec<View>,
    ) {
        let Some((pos, invuln, armor, dashing)) = world
            .query::<&Player>()
            .iter(world)
            .next()
            .map(|p| (p.pos, p.invuln, p.armor > 0, p.dash_t > 0.0))
        else {
            return;
        };
        if dashing {
            layers.push(ring(vp, s, pos, PLAYER_R * 1.8, palette::CYAN));
        }
        if armor {
            layers.push(ring(vp, s, pos, PLAYER_R * 1.3, palette::SKY_DEEP));
        }
        layers.push(disc(vp, s, pos, PLAYER_R * 2.0, palette::CREAM));
        for index in 0..self.player.hosts.len() {
            layers.push(box_(
                self.player.at(index),
                pos,
                if dashing {
                    PLAYER_R * 2.6
                } else {
                    PLAYER_R * 2.2
                },
                vp,
                s,
                ctx,
            ));
        }
        if invuln > 0.0 {
            layers.push(ring(vp, s, pos, PLAYER_R * 1.5, palette::GOLD));
        }
    }

    /// Every enemy is its authored rig, tinted by status: an alight one burns
    /// coral, a frozen one goes cyan, a poisoned one greens. A champion wears
    /// the purple shell underneath. A telegraphing enemy wears an expanding
    /// ring before its dangerous frame, because the ring is the warning.
    fn enemy_layers(
        &self,
        world: &mut World,
        ctx: &RenderContext,
        vp: [f32; 2],
        s: f32,
        layers: &mut Vec<View>,
    ) {
        let statuses: Vec<Statuses> = world.query::<&Statuses>().iter(world).copied().collect();
        let mut q = world.query::<&Enemy>();
        let seen: Vec<(Vec2, EnemyKind, f32, f32, bool, Statuses)> = q
            .iter(world)
            .enumerate()
            .map(|(index, enemy)| {
                (
                    enemy.pos,
                    enemy.kind,
                    enemy.teleg,
                    enemy.hit_flash,
                    enemy.champion,
                    statuses.get(index).copied().unwrap_or_default(),
                )
            })
            .collect();
        let mut used: std::collections::HashMap<EnemyKind, usize> = Default::default();
        for (pos, kind, teleg, flash, champion, status) in seen {
            let radius = def(kind).radius;
            let size = radius * 2.5;
            if champion {
                layers.push(disc(vp, s, pos, size * 1.06, PINK));
            }
            if status.burn_t > 0.0 {
                layers.push(ring(vp, s, pos, radius * 1.2, palette::CORAL));
            }
            let index = used.entry(kind).or_insert(0);
            let host = self.enemy_pool(kind).at(*index);
            *index += 1;
            layers.push(box_(host, pos, size, vp, s, ctx));
            if flash > 0.0 {
                layers.push(disc(vp, s, pos, size * 0.5, CREAM));
            }
            if status.freeze_t > 0.0 || status.stun_t > 0.0 {
                layers.push(ring(vp, s, pos, radius * 1.25, palette::CYAN));
            } else if status.poison_t > 0.0 {
                layers.push(ring(vp, s, pos, radius * 1.15, palette::GREEN));
            }
            if teleg > 0.0 {
                let grow = 1.0 + 0.7 * (1.0 - (teleg / def(kind).telegraph).clamp(0.0, 1.0));
                layers.push(ring(vp, s, pos, radius * grow, CREAM));
            }
        }
    }

    fn bullet_layers(&self, world: &mut World, vp: [f32; 2], s: f32, layers: &mut Vec<View>) {
        let mut q = world.query::<&Bullet>();
        let seen: Vec<(
            Vec2,
            Vec2,
            f32,
            bool,
            Option<crate::sim::weapons::Element>,
            bool,
        )> = q
            .iter(world)
            .map(|b| (b.pos, b.vel, b.r, b.friendly, b.element, b.gravity != 0.0))
            .collect();
        for (pos, vel, r, friendly, element, lob) in seen {
            let colour = if !friendly {
                palette::CORAL
            } else {
                match element {
                    Some(crate::sim::weapons::Element::Fire) => palette::CORAL,
                    Some(crate::sim::weapons::Element::Ice) => palette::CYAN,
                    Some(crate::sim::weapons::Element::Poison) => palette::GREEN,
                    Some(crate::sim::weapons::Element::Shock) => {
                        palette::mix(palette::CYAN, palette::CREAM, 0.4)
                    }
                    None => palette::GOLD,
                }
            };
            // A lobbed shell leaves a shadow where it will land, so the splash
            // is something you can step away from rather than a surprise.
            if lob {
                let ground = Vec2::new(pos.x, crate::sim::state::WORLD[1] - 12.0);
                layers.push(disc(vp, s, ground, r * 2.4, palette::INK));
            }
            if friendly && vel.length_squared() > 1.0 {
                let dir = vel.normalize();
                let tail = pos - dir * r * 3.2;
                layers.push(capsule(vp, s, tail, pos, r * 1.7, colour));
            } else {
                layers.push(disc(vp, s, pos, (r * 2.0).max(9.0), colour));
            }
        }
    }

    /// The effects a fight leaves for a frame: a hitscan beam, and the arc of a
    /// melee swing. Both are why a staff and a sword read differently from a
    /// gun, so neither can be a bullet-shaped dot.
    fn flash_layers(&self, world: &mut World, vp: [f32; 2], s: f32, layers: &mut Vec<View>) {
        for (from, to) in world.resource::<Pops>().beams.clone() {
            layers.push(capsule(
                vp,
                s,
                from,
                to,
                3.0,
                palette::mix(palette::CYAN, palette::CREAM, 0.3),
            ));
        }
        for (from, aim, reach, _arc) in world.resource::<Pops>().swings.clone() {
            let mid = from + aim * reach * 0.5;
            layers.push(ring(vp, s, mid, reach * 0.75, palette::CREAM));
        }
    }

    /// Coins, energy orbs, potions and dropped guns, plus the chest itself.
    fn essence_layers(
        &self,
        world: &mut World,
        ctx: &RenderContext,
        vp: [f32; 2],
        s: f32,
        layers: &mut Vec<View>,
    ) {
        let chests: Vec<(Vec2, bool)> = world
            .query::<&Chest>()
            .iter(world)
            .map(|chest| (chest.pos, chest.opened))
            .collect();
        for (pos, opened) in chests {
            layers.push(disc(
                vp,
                s,
                pos,
                64.0,
                if opened {
                    palette::mix(palette::GOLD, palette::INK, 0.55)
                } else {
                    palette::GOLD
                },
            ));
            layers.push(disc(
                vp,
                s,
                pos + Vec2::new(0.0, -8.0),
                22.0,
                palette::CREAM,
            ));
        }
        // The shrine: a gold plinth with what it sells and what it costs,
        // dark while it is out of reach and lit while you can afford it.
        let pool = world.resource::<RunState>().essence;
        let floor = world.resource::<RunState>().floor;
        let shrines: Vec<(Vec2, crate::sim::state::ShrineOffer, i32, bool)> = world
            .query::<&Shrine>()
            .iter(world)
            .map(|shrine| {
                let price = crate::sim::state::ShrineOffer::cost(floor);
                (
                    shrine.pos,
                    shrine.offer,
                    price,
                    pool >= price && shrine.cooldown <= 0.0,
                )
            })
            .collect();
        for (pos, offer, price, ready) in shrines {
            layers.push(disc(vp, s, pos, 54.0, palette::SKY_DEEP));
            layers.push(disc(
                vp,
                s,
                pos + Vec2::new(0.0, -10.0),
                26.0,
                if ready {
                    palette::GOLD
                } else {
                    palette::mix(palette::GOLD, palette::INK, 0.5)
                },
            ));
            layers.push(
                RBox(
                    rect(
                        vp,
                        s,
                        [0.0; 4],
                        [pos.x - 46.0, pos.y + 18.0, pos.x + 46.0, pos.y + 40.0],
                    )
                    .align_items(repose_core::prelude::AlignItems::CENTER)
                    .justify_content(repose_core::JustifyContent::CENTER)
                    .hit_passthrough(),
                )
                .child(label(
                    Modifier::new(),
                    &format!("{}  {}", price, offer.name()),
                    12.0,
                    palette::CREAM,
                    s,
                )),
            );
        }
        let mut q = world.query::<&Drop>();
        let seen: Vec<(Vec2, Pickup)> = q.iter(world).map(|d| (d.pos, d.pickup)).collect();
        for (index, (pos, pickup)) in seen.iter().enumerate() {
            match pickup {
                // Every drop of essence is the same coin rig. There is only
                // one pool, so there is only one thing to pick up.
                Pickup::Essence { .. } => {
                    layers.push(box_(self.coins.at(index), *pos, 34.0, vp, s, ctx));
                }
                Pickup::Heart => {
                    layers.push(disc(vp, s, *pos, 30.0, palette::CORAL));
                    layers.push(disc(vp, s, *pos, 12.0, palette::CREAM));
                }
                Pickup::Potion { .. } => {
                    layers.push(disc(vp, s, *pos, 26.0, palette::GREEN));
                }
                Pickup::Weapon(slot) => {
                    layers.push(ring(vp, s, *pos, 32.0, tier_colour(slot.rarity())));
                    layers.push(disc(vp, s, *pos, 20.0, tier_colour(slot.rarity())));
                    layers.push(weapon_badge(vp, s, *pos, wdef(slot.id).name, slot.prop));
                }
            }
        }
    }

    fn burst_layers(
        &self,
        world: &mut World,
        ctx: &RenderContext,
        vp: [f32; 2],
        s: f32,
        layers: &mut Vec<View>,
    ) {
        let bursts: Vec<(Vec2, f32)> = world
            .resource::<Pops>()
            .bursts
            .iter()
            .map(|(pos, t)| (*pos, *t))
            .collect();
        for (index, (pos, _)) in bursts.iter().enumerate() {
            layers.push(box_(self.bursts.at(index), *pos, 96.0, vp, s, ctx));
        }
    }

    /// Cover: ink blocks with a lit top edge, so the arena reads as solid.
    fn cover_layers(&self, world: &mut World, vp: [f32; 2], s: f32) -> Vec<View> {
        let blocks: Vec<[f32; 4]> = world
            .resource::<Arena>()
            .blocks
            .iter()
            .map(|block| [block.min.x, block.min.y, block.max.x, block.max.y])
            .collect();
        blocks
            .iter()
            .map(|[x0, y0, x1, y1]| {
                RBox(
                    rect(vp, s, [0.0; 4], [*x0, *y0, *x1, *y1])
                        .background(palette::SKY_DEEP)
                        .border(Dp(3.0 * s), palette::INK, Dp(6.0 * s)),
                )
                .child(Spacer())
            })
            .collect()
    }

    /// The doors: an arch per wall, dark while the room is still alive and
    /// lit with its reward letter once it opens.
    fn door_layers(&self, world: &mut World, vp: [f32; 2], s: f32, layers: &mut Vec<View>) {
        let Some(room) = world.get_resource::<Room>().cloned() else {
            return;
        };
        for door in &room.doors {
            // A shut door is dark; an open one is lit and rings, because the
            // room is cleared and the way out is the only thing left to do.
            let colour = if room.open {
                palette::GREEN
            } else {
                palette::mix(palette::INK, palette::SKY_DEEP, 0.6)
            };
            let pulse = if room.open { 2.0 } else { 0.0 };
            let width = 92.0;
            let height = 34.0;
            let at = door.pos;
            let box_rect = match door.side {
                crate::sim::rooms::Side::North => [
                    at.x - width * 0.5,
                    at.y - height * 0.5,
                    at.x + width * 0.5,
                    at.y + height * 0.5,
                ],
                crate::sim::rooms::Side::South => [
                    at.x - width * 0.5,
                    at.y - height * 0.5,
                    at.x + width * 0.5,
                    at.y + height * 0.5,
                ],
                crate::sim::rooms::Side::West => [
                    at.x - height * 0.5,
                    at.y - width * 0.5,
                    at.x + height * 0.5,
                    at.y + width * 0.5,
                ],
                crate::sim::rooms::Side::East => [
                    at.x - height * 0.5,
                    at.y - width * 0.5,
                    at.x + height * 0.5,
                    at.y + width * 0.5,
                ],
            };
            if pulse > 0.0 {
                layers.push(ring(vp, s, at, width * 0.6, colour));
            }
            layers.push(RBox(
                rect(vp, s, [0.0; 4], box_rect).background(colour).border(
                    Dp(3.0 * s),
                    palette::INK,
                    Dp(10.0 * s),
                ),
            ));
            if room.open {
                layers.push(
                    RBox(
                        rect(vp, s, [0.0; 4], box_rect)
                            .align_items(repose_core::prelude::AlignItems::CENTER)
                            .justify_content(repose_core::JustifyContent::CENTER)
                            .hit_passthrough(),
                    )
                    .child(label(
                        Modifier::new(),
                        "\u{2192}",
                        22.0,
                        palette::INK,
                        s,
                    )),
                );
            }
        }
    }
}

/// The room name, centred high, fading on its own clock.
fn banner_view(world: &mut World, vp: [f32; 2], s: f32) -> Option<View> {
    let room = world.get_resource::<Room>()?;
    if room.banner_t <= 0.0 {
        return None;
    }
    let alpha = (room.banner_t / crate::sim::rooms::BANNER_TIME).clamp(0.0, 1.0);
    let size = 40.0 + 22.0 * alpha;
    Some(
        RBox(
            rect(vp, s, [0.0, 0.0, 1.0, 0.0], [0.0, 96.0, vp[0] / s, 150.0])
                .align_items(repose_core::prelude::AlignItems::CENTER)
                .justify_content(repose_core::JustifyContent::CENTER)
                .hit_passthrough(),
        )
        .child(label(
            Modifier::new(),
            room.kind.name(),
            size,
            palette::CREAM,
            s,
        )),
    )
}

/// A capsule between two points: the streak a friendly round leaves.
fn capsule(vp: [f32; 2], s: f32, from: Vec2, to: Vec2, width: f32, colour: Color) -> View {
    let mid = (from + to) * 0.5;
    let size = to.distance(from).max(width);
    RBox(
        rect(
            vp,
            s,
            [0.0; 4],
            [
                mid.x - size * 0.5,
                mid.y - width * 0.5,
                mid.x + size * 0.5,
                mid.y + width * 0.5,
            ],
        )
        .background(colour)
        .clip_rounded(Dp(width * 0.5 * s))
        .hit_passthrough(),
    )
    .child(Spacer())
}

/// The weapon a dropped gun carries, spelled out so the player can read the
/// tier and its properties off the floor.
fn weapon_badge(vp: [f32; 2], s: f32, at: Vec2, name: &str, prop: Option<Prop>) -> View {
    let text = match prop {
        Some(prop) => format!("{} · {}", name, prop.name()),
        None => name.to_string(),
    };
    RBox(
        rect(
            vp,
            s,
            [0.0; 4],
            [at.x - 74.0, at.y + 22.0, at.x + 74.0, at.y + 44.0],
        )
        .hit_passthrough(),
    )
    .child(label(Modifier::new(), &text, 13.0, palette::CREAM, s))
}

/// One rig surface on the design grid: a square box centred on `pos`, `size`
/// design units across.
fn box_(
    host: PlayerHostRef,
    pos: Vec2,
    size: f32,
    vp: [f32; 2],
    s: f32,
    ctx: &RenderContext,
) -> View {
    let half = size * 0.5;
    RBox(rect(
        vp,
        s,
        [0.0; 4],
        [pos.x - half, pos.y - half, pos.x + half, pos.y + half],
    ))
    .child(actors_view(host.clone(), ctx.clone()))
}

/// A disc with the house ink outline: the outline is its own slightly larger
/// circle behind the fill, which keeps the round edge at any size.
fn disc(vp: [f32; 2], s: f32, at: Vec2, size: f32, colour: Color) -> View {
    let half = size * 0.5;
    ZStack(Modifier::new().fill_max_size()).child(vec![
        RBox(
            rect(
                vp,
                s,
                [0.0; 4],
                [
                    at.x - half - 3.0,
                    at.y - half - 3.0,
                    at.x + half + 3.0,
                    at.y + half + 3.0,
                ],
            )
            .background(palette::INK)
            .clip_rounded(Dp((half + 3.0) * s))
            .hit_passthrough(),
        )
        .child(Spacer()),
        RBox(
            rect(
                vp,
                s,
                [0.0; 4],
                [at.x - half, at.y - half, at.x + half, at.y + half],
            )
            .background(colour)
            .clip_rounded(Dp(half * s))
            .hit_passthrough(),
        )
        .child(Spacer()),
    ])
}

/// A ring: the outline of a disc, the telegraph an enemy wears before it
/// commits and the arc a ward makes around the player.
fn ring(vp: [f32; 2], s: f32, at: Vec2, radius: f32, colour: Color) -> View {
    RBox(
        rect(
            vp,
            s,
            [0.0; 4],
            [at.x - radius, at.y - radius, at.x + radius, at.y + radius],
        )
        .border(Dp(4.0 * s), colour, Dp(100.0 * s)),
    )
    .child(Spacer())
}

fn tier_colour(tier: Rarity) -> Color {
    match tier {
        Rarity::Common => palette::CREAM,
        Rarity::Uncommon => palette::GREEN,
        Rarity::Rare => palette::CYAN,
        Rarity::VeryRare => palette::PINK,
        Rarity::Epic => palette::GOLD,
        Rarity::Legendary => palette::CORAL,
        Rarity::Mythical => palette::PINK,
    }
}

fn grid_scale(vp: [f32; 2]) -> f32 {
    (vp[0] / crate::ui::DESIGN[0])
        .min(vp[1] / crate::ui::DESIGN[1])
        .max(1e-6)
}
