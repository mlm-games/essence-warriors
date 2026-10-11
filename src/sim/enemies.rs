//! Enemies: one archetype table, one AI system, one spawner that keeps the
//! floor's population under the caps. Every dangerous action telegraphs first;
//! the telegraph is the readability contract, not decoration.

use bevy_ecs::prelude::*;
use glam::Vec2;

use super::arena::{self, Arena, push_out, spawn_edge};
use super::rng::Rng;
use super::state::{Bullet, POP_LIFE, Player, Pops, RunState, SfxCue, WORLD, queue_sfx};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EnemyKind {
    Wisp,
    Mote,
    Spitter,
    Ram,
    Bloom,
    Weaver,
    Kiln,
    Spire,
    King,
}

#[derive(Clone, Copy, Debug)]
pub struct EnemyDef {
    pub hp: f32,
    pub speed: f32,
    pub radius: f32,
    pub contact: i32,
    pub essence: i32,
    pub telegraph: f32,
    pub shoot_period: f32,
    pub shot_speed: f32,
    pub shot_spread: u8,
    pub keep_away: f32,
    pub boss_shots: u8,
}

pub const DEFS: [EnemyDef; 9] = [
    EnemyDef {
        hp: 18.0,
        speed: 128.0,
        radius: 16.0,
        contact: 1,
        essence: 1,
        telegraph: 0.0,
        shoot_period: 0.0,
        shot_speed: 0.0,
        shot_spread: 0,
        keep_away: 0.0,
        boss_shots: 0,
    },
    EnemyDef {
        hp: 8.0,
        speed: 182.0,
        radius: 10.0,
        contact: 1,
        essence: 1,
        telegraph: 0.0,
        shoot_period: 0.0,
        shot_speed: 0.0,
        shot_spread: 0,
        keep_away: 0.0,
        boss_shots: 0,
    },
    EnemyDef {
        hp: 26.0,
        speed: 92.0,
        radius: 18.0,
        contact: 1,
        essence: 2,
        telegraph: 0.35,
        shoot_period: 1.6,
        shot_speed: 330.0,
        shot_spread: 1,
        keep_away: 210.0,
        boss_shots: 0,
    },
    EnemyDef {
        hp: 34.0,
        speed: 108.0,
        radius: 20.0,
        contact: 1,
        essence: 2,
        telegraph: 0.4,
        shoot_period: 0.0,
        shot_speed: 0.0,
        shot_spread: 0,
        keep_away: 0.0,
        boss_shots: 0,
    },
    EnemyDef {
        hp: 30.0,
        speed: 120.0,
        radius: 19.0,
        contact: 1,
        essence: 2,
        telegraph: 0.0,
        shoot_period: 0.0,
        shot_speed: 0.0,
        shot_spread: 0,
        keep_away: 0.0,
        boss_shots: 0,
    },
    EnemyDef {
        hp: 24.0,
        speed: 150.0,
        radius: 15.0,
        contact: 1,
        essence: 2,
        telegraph: 0.3,
        shoot_period: 2.2,
        shot_speed: 300.0,
        shot_spread: 3,
        keep_away: 0.0,
        boss_shots: 0,
    },
    EnemyDef {
        hp: 330.0,
        speed: 44.0,
        radius: 52.0,
        contact: 2,
        essence: 8,
        telegraph: 0.55,
        shoot_period: 3.4,
        shot_speed: 250.0,
        shot_spread: 0,
        keep_away: 0.0,
        boss_shots: 12,
    },
    EnemyDef {
        hp: 540.0,
        speed: 56.0,
        radius: 54.0,
        contact: 2,
        essence: 10,
        telegraph: 0.55,
        shoot_period: 3.4,
        shot_speed: 250.0,
        shot_spread: 0,
        keep_away: 0.0,
        boss_shots: 16,
    },
    EnemyDef {
        hp: 780.0,
        speed: 62.0,
        radius: 62.0,
        contact: 2,
        essence: 15,
        telegraph: 0.6,
        shoot_period: 3.2,
        shot_speed: 260.0,
        shot_spread: 0,
        keep_away: 0.0,
        boss_shots: 18,
    },
];

pub fn def(kind: EnemyKind) -> &'static EnemyDef {
    &DEFS[kind as usize]
}

pub fn is_boss(kind: EnemyKind) -> bool {
    matches!(kind, EnemyKind::Kiln | EnemyKind::Spire | EnemyKind::King)
}

pub const MAX_ENEMIES: usize = 24;
pub const MAX_BULLETS: usize = 200;

#[derive(Component, Clone, Copy, Debug)]
pub struct Enemy {
    pub kind: EnemyKind,
    pub pos: Vec2,
    /// Movement for this tick, resolved against cover.
    pub vel: Vec2,
    pub hp: f32,
    /// Health at spawn, so a boss knows when it is half dead.
    pub hp_max: f32,
    /// Local clock for the behaviour loop.
    pub t: f32,
    pub teleg: f32,
    pub hit_flash: f32,
    /// Behaviour phase, `Ram` only: 0 roam, 1 windup, 2 dash, 3 recover.
    pub phase: u8,
    pub phase_t: f32,
    pub next_shot: f32,
    pub next_add: f32,
    /// Loop-mode speed factor, baked in at spawn.
    pub speed_scale: f32,
    /// Burning and slowed time left, and the burn's damage per second.
    pub burn_t: f32,
    pub burn_dps: f32,
    pub slow_t: f32,
    /// Impulse carried from the last thing that hit it.
    pub push: Vec2,
}

impl Enemy {
    pub fn spawn(kind: EnemyKind, pos: Vec2, loop_: u32) -> Self {
        let spec = def(kind);
        let scale = if is_boss(kind) {
            1.0
        } else {
            1.0 + 0.25 * loop_ as f32
        };
        let speed_scale = if is_boss(kind) {
            1.0
        } else {
            1.0 + 0.08 * loop_ as f32
        };
        Self {
            kind,
            pos,
            vel: Vec2::ZERO,
            hp: spec.hp * scale,
            hp_max: spec.hp * scale,
            t: 0.0,
            teleg: 0.0,
            hit_flash: 0.0,
            phase: 0,
            phase_t: 0.0,
            next_shot: 0.0,
            next_add: 0.0,
            speed_scale,
            burn_t: 0.0,
            burn_dps: 0.0,
            slow_t: 0.0,
            push: Vec2::ZERO,
        }
    }
}

/// The behaviour loop, one kind at a time, resolved in a write phase so the
/// spawner and the shots stay out of the borrow.
pub fn ai(world: &mut World) {
    if !world.resource::<RunState>().playing() {
        return;
    }
    let dt = world.resource::<repame_sim::SimTime>().delta_secs;
    let player = world
        .query::<&Player>()
        .iter(world)
        .next()
        .map(|p| p.pos)
        .unwrap_or(Vec2::new(WORLD[0] * 0.5, WORLD[1] * 0.5));
    let blocks = world.resource::<Arena>().blocks.clone();
    let floor = world.resource::<RunState>().floor as u64;
    let kills = world.resource::<RunState>().kills as u64;
    let mut rng = Rng::new(floor.wrapping_mul(7919) ^ kills);

    struct Step {
        entity: Entity,
        pos: Vec2,
        vel: Vec2,
        teleg: f32,
        phase: u8,
        phase_t: f32,
        next_shot: f32,
        next_add: f32,
        burn_t: f32,
        slow_t: f32,
        push: Vec2,
    }
    let mut steps: Vec<Step> = Vec::new();
    let mut shots: Vec<Bullet> = Vec::new();
    let mut adds: Vec<(EnemyKind, Vec2)> = Vec::new();

    let mut q = world.query::<(Entity, &Enemy)>();
    for (entity, enemy) in q.iter(world) {
        let spec = def(enemy.kind);
        let to_player = player - enemy.pos;
        let dist = to_player.length().max(1.0);
        let dir = to_player / dist;
        let slow = if enemy.slow_t > 0.0 { 0.55 } else { 1.0 };
        let speed = spec.speed * enemy.speed_scale * slow;
        let mut teleg = 0.0f32;
        let mut phase = enemy.phase;
        let mut phase_t = enemy.phase_t + dt;
        let mut next_shot = enemy.next_shot - dt;
        let mut next_add = enemy.next_add - dt;
        enemy_bullet(
            enemy,
            spec,
            dt,
            dir,
            dist,
            speed,
            &mut teleg,
            &mut phase,
            &mut phase_t,
            &mut next_shot,
            &mut next_add,
            &mut shots,
            &mut adds,
            &mut rng,
        );
        let mut vel = match enemy.kind {
            EnemyKind::Wisp | EnemyKind::Mote => dir * speed,
            EnemyKind::Bloom => dir * speed,
            EnemyKind::Spitter => {
                if dist > spec.keep_away {
                    dir * speed
                } else if dist < spec.keep_away - 60.0 {
                    -dir * speed
                } else {
                    Vec2::ZERO
                }
            }
            EnemyKind::Weaver => {
                let tangent = Vec2::new(-dir.y, dir.x);
                let push = if dist > 300.0 { dir } else { -dir };
                (tangent * 0.8 + push * 0.6) * speed
            }
            EnemyKind::Ram => match phase {
                1 => Vec2::ZERO,
                2 => dir * 580.0,
                _ => dir * speed,
            },
            _ => Vec2::ZERO,
        };
        if phase == 1 {
            vel = Vec2::ZERO;
        }
        vel += enemy.push;
        let pos = push_out(enemy.pos + vel * dt, spec.radius, &blocks);
        vel = (pos - enemy.pos) / dt.max(1e-4);
        steps.push(Step {
            entity,
            pos,
            vel,
            teleg,
            phase,
            phase_t,
            next_shot,
            next_add,
            burn_t: (enemy.burn_t - dt).max(0.0),
            slow_t: (enemy.slow_t - dt).max(0.0),
            push: enemy.push * (1.0 - 6.0 * dt).max(0.0),
        });
    }

    for step in steps {
        if let Ok(mut entity) = world.get_entity_mut(step.entity)
            && let Some(mut e) = entity.get_mut::<Enemy>()
        {
            e.pos = step.pos;
            e.vel = step.vel;
            e.teleg = step.teleg;
            e.phase = step.phase;
            e.phase_t = step.phase_t;
            e.next_shot = step.next_shot.max(0.0);
            e.next_add = step.next_add.max(0.0);
            e.t += dt;
            e.hit_flash = (e.hit_flash - dt).max(0.0);
            e.burn_t = step.burn_t;
            e.slow_t = step.slow_t;
            e.push = step.push;
            if e.burn_t > 0.0 {
                e.hp -= e.burn_dps * dt;
                e.hit_flash = e.hit_flash.max(0.05);
            }
        }
    }
    for shot in shots {
        if world.query::<&Bullet>().iter(world).count() < MAX_BULLETS {
            world.spawn(shot);
        }
    }
    for (kind, at) in adds {
        world.spawn(Enemy::spawn(kind, at, world.resource::<RunState>().loop_));
    }
}

/// The timed part of a behaviour: telegraphs, shots and adds. Shared by the
/// shooters and the bosses, so a new archetype buys one row in `DEFS`.
#[allow(clippy::too_many_arguments)]
fn enemy_bullet(
    enemy: &Enemy,
    spec: &'static EnemyDef,
    dt: f32,
    dir: Vec2,
    dist: f32,
    _speed: f32,
    teleg: &mut f32,
    phase: &mut u8,
    phase_t: &mut f32,
    next_shot: &mut f32,
    next_add: &mut f32,
    shots: &mut Vec<Bullet>,
    adds: &mut Vec<(EnemyKind, Vec2)>,
    rng: &mut Rng,
) {
    if enemy.kind == EnemyKind::Ram {
        if *phase == 0 && dist < 340.0 && enemy.t > 0.6 {
            *phase = 1;
            *phase_t = 0.0;
        }
        match *phase {
            1 => {
                *phase_t += dt;
                if *phase_t >= spec.telegraph {
                    *phase = 2;
                    *phase_t = 0.0;
                }
            }
            2 => {
                *phase_t += dt;
                if *phase_t >= 0.34 {
                    *phase = 3;
                    *phase_t = 0.0;
                }
            }
            3 => {
                *phase_t += dt;
                if *phase_t >= 0.7 {
                    *phase = 0;
                    *phase_t = 0.0;
                }
            }
            _ => {}
        }
        *teleg = if *phase == 1 { spec.telegraph } else { 0.0 };
        return;
    }

    // A boss past half health steps up: the volleys come faster and the adds
    // come sooner, so the last third of a fight is not the same fight again.
    let enraged = is_boss(enemy.kind) && enemy.hp < enemy.hp_max * 0.5;
    let period = spec.shoot_period * if enraged { 0.62 } else { 1.0 };
    if period <= 0.0 {
        return;
    }
    // Windup covers the first slice of the loop, then the shot, then cooldown.
    let looped = (enemy.t % period) / period;
    let telegraph = spec.telegraph / period;
    *teleg = if looped < telegraph {
        spec.telegraph
    } else {
        0.0
    };
    if looped < telegraph || *next_shot > 0.0 {
        return;
    }
    *next_shot = period;
    let spread = if spec.shot_spread == 0 {
        spec.boss_shots
    } else {
        spec.shot_spread
    };
    let extra = if enraged { 2 } else { 0 };
    for i in 0..spread {
        let angle = if spread == 1 {
            0.0
        } else if is_boss(enemy.kind) {
            std::f32::consts::TAU * i as f32 / spread as f32
        } else {
            (i as f32 - (spread as f32 - 1.0) / 2.0) * 0.22
        };
        let (sin, cos) = angle.sin_cos();
        let shot = Vec2::new(dir.x * cos - dir.y * sin, dir.x * sin + dir.y * cos);
        shots.push(
            Bullet::shot(
                enemy.pos + shot * spec.radius,
                shot * spec.shot_speed,
                2.6,
                1.0,
                6.0,
                false,
            )
            .knock(90.0),
        );
    }
    if is_boss(enemy.kind) {
        // Aimed volleys alongside the ring, and a pair of adds on every other
        // burst, so the arena never clears while the boss lives.
        for i in 0..(5 + extra) {
            let spread = (i as f32 - (4.0 + extra as f32) * 0.5) * 0.16;
            let (sin, cos) = spread.sin_cos();
            let shot = Vec2::new(dir.x * cos - dir.y * sin, dir.x * sin + dir.y * cos);
            shots.push(
                Bullet::shot(
                    enemy.pos + shot * spec.radius,
                    shot * (spec.shot_speed + 90.0),
                    2.6,
                    1.0,
                    6.0,
                    false,
                )
                .knock(90.0),
            );
        }
        if *next_add <= 0.0 {
            *next_add = period * (if enraged { 1.4 } else { 2.0 });
            for _ in 0..2 {
                let jitter = Vec2::new(rng.range(-1.0, 1.0), rng.range(-1.0, 1.0));
                let at = (enemy.pos - dir * (spec.radius + 40.0) + jitter * 40.0).clamp(
                    Vec2::splat(60.0),
                    Vec2::new(WORLD[0] - 60.0, WORLD[1] - 60.0),
                );
                adds.push((
                    if enemy.kind == EnemyKind::King {
                        EnemyKind::Ram
                    } else {
                        EnemyKind::Wisp
                    },
                    at,
                ));
            }
        }
    }
}

/// Keep the floor populated: one enemy at a time from the queue, gated by the
/// live cap and a spawn interval, so a floor never dumps its roster at once.
pub fn spawner(world: &mut World) {
    if !world.resource::<RunState>().playing() {
        return;
    }
    let dt = world.resource::<repame_sim::SimTime>().delta_secs;
    let live = world.query::<&Enemy>().iter(world).count();
    let floor = world.resource::<RunState>().floor;
    if live >= arena::live_cap(floor) {
        return;
    }
    let (queue, mut spawn_t, loop_) = {
        let mut arena = world.resource_mut::<Arena>();
        (std::mem::take(&mut arena.queue), arena.spawn_t, arena.loop_)
    };
    spawn_t += dt;
    if spawn_t < arena::spawn_period(floor) || queue.is_empty() {
        let mut arena = world.resource_mut::<Arena>();
        arena.queue = queue;
        arena.spawn_t = spawn_t;
        return;
    }
    let kind = queue[0];
    let mut rng = Rng::new(world.resource::<RunState>().floor as u64 * 104729 + live as u64);
    let pos = if is_boss(kind) {
        Vec2::new(WORLD[0] * 0.5, WORLD[1] * 0.34)
    } else {
        spawn_edge(&mut rng)
    };
    world.spawn(Enemy::spawn(kind, pos, loop_));
    let mut arena = world.resource_mut::<Arena>();
    arena.queue = queue;
    arena.queue.remove(0);
    arena.spawn_t = 0.0;
}

/// Keep the HUD's "hostiles left" honest: the roster still to spawn plus
/// everything alive.
pub fn count(world: &mut World) {
    let queued = world.resource::<Arena>().queue.len() as u32;
    let live = world.query::<&Enemy>().iter(world).count() as u32;
    world.resource_mut::<RunState>().remaining = queued + live;
}

/// Death bookkeeping: essence, a pop, the splitter's children, the boss flag.
pub fn deaths(world: &mut World) {
    let dead: Vec<(Entity, EnemyKind, Vec2)> = world
        .query::<(Entity, &Enemy)>()
        .iter(world)
        .filter(|(_, enemy)| enemy.hp <= 0.0)
        .map(|(entity, enemy)| (entity, enemy.kind, enemy.pos))
        .collect();
    if dead.is_empty() {
        return;
    }
    let loop_ = world.resource::<RunState>().loop_;
    let kills = world.resource::<RunState>().kills as u64;
    let character = world.resource::<RunState>().character;
    let mut rng = Rng::new(0xD20D5 ^ kills.wrapping_mul(7919));
    let (essence_mult, kill_energy) = world
        .query::<&Player>()
        .iter(world)
        .next()
        .map(|player| (super::weapons::essence_mult(player), 0.0))
        .unwrap_or((1.0, super::heroes::kill_energy(character)));
    for (entity, kind, at) in dead {
        world.entity_mut(entity).despawn();
        let spec = def(kind);
        queue_sfx(
            world,
            if is_boss(kind) {
                SfxCue::Boss
            } else {
                SfxCue::Hit
            },
        );
        let amount = ((spec.essence as f32 * essence_mult).round() as i32).max(1);
        {
            let mut run = world.resource_mut::<RunState>();
            run.essence += amount;
            if is_boss(kind) {
                run.boss_down = true;
            } else {
                run.kills += 1;
            }
        }
        if kill_energy > 0.0 {
            let mut q = world.query::<&mut Player>();
            if let Some(mut player) = q.iter_mut(world).next() {
                let gun = super::weapons::def(player.weapon);
                player.energy = (player.energy + kill_energy).min(gun.energy_max);
            }
        }
        let weapon = if is_boss(kind) || rng.randf() < 0.10 {
            let held = world
                .query::<&Player>()
                .iter(world)
                .next()
                .map(|p| p.weapon)
                .unwrap_or(super::weapons::WeaponId::Sparks);
            let (id, tier, props) = super::weapons::roll(&mut rng, held);
            Some(super::state::EssencePickup::Weapon { id, tier, props })
        } else if rng.randf() < 0.10 {
            Some(super::state::EssencePickup::Heart)
        } else {
            None
        };
        world.spawn(super::state::Essence {
            pos: at,
            bob: at.x * 0.01,
            pickup: weapon.unwrap_or(super::state::EssencePickup::Essence { amount }),
        });
        if kind == EnemyKind::Bloom {
            for i in 0..2 {
                let offset = Vec2::new(if i == 0 { -16.0 } else { 16.0 }, -12.0);
                world.spawn(Enemy::spawn(EnemyKind::Mote, at + offset, loop_));
            }
        }
        world
            .resource_mut::<Pops>()
            .list
            .push((at, POP_LIFE, amount));
    }
}
