//! The art layer: renamite rigs for the player and the pickups, drawn shapes
//! for everything else until the authored rigs land. `.ren` text is the source
//! of truth and what ships (`include_str!`); `repame-actors` paints each rig as
//! a Repose view, so art is vector and resolution independent.
//!
//! Hosts are `Rc<RefCell<..>>` and therefore `!Send`: they live here in the
//! shell, never in the sim world. The sim owns positions; this file turns them
//! into surfaces and ticks playback.

use bevy_ecs::prelude::*;
use glam::Vec2;
use repame_actors::{PlayerHostRef, actors_view, host_from_str};
use repose_core::Dp;
use repose_core::RenderContext;
use repose_core::prelude::{Color, Modifier, View};
use repose_ui::{Box as RBox, Spacer, ViewExt as _, ZStack};

use crate::sim::enemies::{Enemy, EnemyKind, def, is_boss};
use crate::sim::state::{Bullet, Essence, PLAYER_R, Player, Pops, RunState};
use crate::ui::palette::{self, rect};

const BACKDROP: &str = include_str!("../assets/rigs/backdrop.ren");
const PLAYER: &str = include_str!("../assets/rigs/blob.ren");
const COIN: &str = include_str!("../assets/rigs/coin.ren");
const BURST: &str = include_str!("../assets/rigs/burst.ren");

const PLAYER_HOSTS: usize = 1;
const COIN_HOSTS: usize = 24;
const BURST_SLOTS: usize = 12;

pub struct Rigs {
    backdrop: PlayerHostRef,
    player: Vec<PlayerHostRef>,
    coins: Vec<PlayerHostRef>,
    bursts: Vec<PlayerHostRef>,
}

impl Default for Rigs {
    fn default() -> Self {
        Self::new()
    }
}

impl Rigs {
    pub fn new() -> Self {
        let rig = |name: &str, source: &str| {
            host_from_str(source)
                .unwrap_or_else(|error| panic!("rig {name} did not parse: {error}"))
        };
        Self {
            backdrop: rig("backdrop", BACKDROP),
            player: (0..PLAYER_HOSTS).map(|_| rig("player", PLAYER)).collect(),
            coins: (0..COIN_HOSTS).map(|_| rig("coin", COIN)).collect(),
            bursts: (0..BURST_SLOTS).map(|_| rig("burst", BURST)).collect(),
        }
    }

    /// Sim-rate playback tick: a paused game freezes the art instead of
    /// banking wall-clock time. `steps` is the number of fixed ticks that ran.
    pub fn tick(&mut self, steps: u32) {
        if steps == 0 {
            return;
        }
        let dt = f64::from(steps) / 60.0;
        for host in self.player.iter().chain(&self.coins).chain(&self.bursts) {
            host.borrow_mut().tick_playback_fixed(dt);
        }
    }

    /// Everything below the UI. `vp` is the live surface in dp; the grid
    /// scales through `s`.
    pub fn world_view(&self, world: &mut World, ctx: &RenderContext, vp: [f32; 2]) -> View {
        let s = grid_scale(vp);
        let mut layers = vec![self.backdrop_layer(ctx)];
        if world.resource::<RunState>().playing() {
            self.enemy_layers(world, vp, s, &mut layers);
            self.bullet_layers(world, vp, s, &mut layers);
            self.essence_layers(world, ctx, vp, s, &mut layers);
            self.burst_layers(world, ctx, vp, s, &mut layers);
        }
        self.player_layer(world, ctx, vp, s, &mut layers);
        let cover = self.cover_layers(world, vp, s);
        layers.extend(cover);
        ZStack(Modifier::new().fill_max_size()).child(layers)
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
        let Some((pos, invuln)) = world
            .query::<&Player>()
            .iter(world)
            .next()
            .map(|p| (p.pos, p.invuln))
        else {
            return;
        };
        layers.push(disc(vp, s, pos, PLAYER_R * 2.0, palette::CREAM));
        for host in &self.player {
            layers.push(box_(host.clone(), pos, PLAYER_R * 2.2, vp, s, ctx));
        }
        if invuln > 0.0 {
            layers.push(ring(vp, s, pos, PLAYER_R * 1.5, palette::GOLD));
        }
    }

    /// Enemies are colour-coded discs with an ink outline; a telegraphing
    /// enemy wears an expanding ring before its dangerous frame.
    fn enemy_layers(&self, world: &mut World, vp: [f32; 2], s: f32, layers: &mut Vec<View>) {
        let mut q = world.query::<&Enemy>();
        let seen: Vec<(Vec2, f32, EnemyKind, f32, f32)> = q
            .iter(world)
            .map(|enemy| {
                (
                    enemy.pos,
                    def(enemy.kind).radius,
                    enemy.kind,
                    enemy.teleg,
                    enemy.hit_flash,
                )
            })
            .collect();
        for (pos, radius, kind, teleg, flash) in seen {
            let colour = enemy_colour(kind);
            let fill = if flash > 0.0 { palette::CREAM } else { colour };
            layers.push(disc(vp, s, pos, radius * 2.0, fill));
            if is_boss(kind) {
                layers.push(disc(vp, s, pos, radius * 2.6, palette::SCRIM));
            }
            if teleg > 0.0 {
                let grow = 1.0 + 0.6 * (1.0 - (teleg / def(kind).telegraph).clamp(0.0, 1.0));
                layers.push(ring(vp, s, pos, radius * grow, colour));
            }
        }
    }

    fn bullet_layers(&self, world: &mut World, vp: [f32; 2], s: f32, layers: &mut Vec<View>) {
        let mut q = world.query::<&Bullet>();
        let seen: Vec<(Vec2, f32, bool)> =
            q.iter(world).map(|b| (b.pos, b.r, b.friendly)).collect();
        for (pos, r, friendly) in seen {
            layers.push(disc(
                vp,
                s,
                pos,
                (r * 2.0).max(8.0),
                if friendly {
                    palette::GOLD
                } else {
                    palette::CORAL
                },
            ));
        }
    }

    fn essence_layers(
        &self,
        world: &mut World,
        ctx: &RenderContext,
        vp: [f32; 2],
        s: f32,
        layers: &mut Vec<View>,
    ) {
        let mut q = world.query::<&Essence>();
        let seen: Vec<(Vec2, bool)> = q.iter(world).map(|e| (e.pos, e.weapon.is_some())).collect();
        for (index, (pos, is_weapon)) in seen.iter().enumerate() {
            let size = if *is_weapon { 62.0 } else { 40.0 };
            if *is_weapon {
                layers.push(ring(vp, s, *pos, 30.0, palette::GOLD));
            }
            let host = &self.coins[index % COIN_HOSTS];
            let _ = ctx;
            layers.push(box_(host.clone(), *pos, size, vp, s, ctx));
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
            let host = &self.bursts[index % BURST_SLOTS];
            layers.push(box_(host.clone(), *pos, 90.0, vp, s, ctx));
        }
    }

    /// Cover: ink blocks with a cream lip, so the arena reads as solid.
    fn cover_layers(&self, world: &mut World, vp: [f32; 2], s: f32) -> Vec<View> {
        let blocks: Vec<[f32; 4]> = world
            .resource::<crate::sim::arena::Arena>()
            .blocks
            .iter()
            .map(|block| [block.min.x, block.min.y, block.max.x, block.max.y])
            .collect();
        blocks
            .iter()
            .map(|[x0, y0, x1, y1]| {
                RBox(
                    rect(vp, s, [0.0; 4], [*x0, *y0, *x1, *y1])
                        .background(palette::INK)
                        .border(Dp(0.0), palette::INK, Dp(0.0)),
                )
                .child(Spacer())
            })
            .collect()
    }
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

fn disc(vp: [f32; 2], s: f32, at: Vec2, size: f32, colour: Color) -> View {
    let half = size * 0.5;
    RBox(
        rect(
            vp,
            s,
            [0.0; 4],
            [at.x - half, at.y - half, at.x + half, at.y + half],
        )
        .background(colour)
        .border(Dp(3.0 * s), palette::INK, Dp(10.0 * s)),
    )
    .child(Spacer())
}

/// A ring: the outline of a disc, the telegraph an enemy wears before it
/// commits.
fn ring(vp: [f32; 2], s: f32, at: Vec2, radius: f32, colour: Color) -> View {
    let half = radius;
    RBox(
        rect(
            vp,
            s,
            [0.0; 4],
            [at.x - half, at.y - half, at.x + half, at.y + half],
        )
        .border(Dp(4.0 * s), colour, Dp(100.0 * s)),
    )
    .child(Spacer())
}

fn enemy_colour(kind: EnemyKind) -> Color {
    match kind {
        EnemyKind::Wisp | EnemyKind::Mote => palette::CYAN,
        EnemyKind::Spitter => palette::CORAL,
        EnemyKind::Ram => palette::PINK,
        EnemyKind::Bloom => palette::GREEN,
        EnemyKind::Weaver => palette::GOLD,
        EnemyKind::Kiln | EnemyKind::Spire | EnemyKind::King => {
            palette::mix(palette::GOLD, palette::CORAL, 0.5)
        }
    }
}

fn grid_scale(vp: [f32; 2]) -> f32 {
    (vp[0] / crate::ui::DESIGN[0])
        .min(vp[1] / crate::ui::DESIGN[1])
        .max(1e-6)
}
