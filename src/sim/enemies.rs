//! Enemies: one archetype table, one AI system, one spawner. Every archetype
//! is a recognisable silhouette with one trick: the grunts shoot, the boars
//! charge, the shamans split, the giants slam, the elite archer draws a laser
//! before it looses. The telegraph is the readability contract.

use bevy_ecs::prelude::*;
use glam::Vec2;

use super::arena::{self, Arena, push_out, spawn_edge};
use super::state::{Bullet, POP_LIFE, Player, Pops, RunState, SfxCue, WORLD, queue_sfx};
use super::status::{self, Status, Statuses};
use repame_sim::rng::{Rng as _, SimRng};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EnemyKind {
    /// The basic shooter: stops, aims, fires once.
    Grunt,
    /// Charges in a straight line after a crouch.
    Boar,
    /// Fires three shots that split when they land.
    Shaman,
    /// Never moves. Throws a boomerang that comes back.
    Cactus,
    /// Never moves. Spits a fan of bubbles.
    Flower,
    /// Stomps and the floor spits back.
    Giant,
    /// Draws a thin line, then a fast arrow that knocks you down.
    EliteArcher,
    /// The three bosses.
    Kiln,
    Spire,
    King,
}

pub const GRUNT: &str = "GRUNT";

#[derive(Clone, Copy, Debug)]
pub struct EnemyDef {
    pub hp: f32,
    pub speed: f32,
    pub radius: f32,
    /// Contact does not hurt by default: a body bumping you is not a threat,
    /// a telegraphed attack is.
    pub contact: i32,
    pub essence: i32,
    pub telegraph: f32,
    pub shoot_period: f32,
    pub shot_speed: f32,
    pub shot_spread: u8,
    pub shot_damage: f32,
    pub keep_away: f32,
    pub boss_shots: u8,
}

pub const DEFS: [EnemyDef; 10] = [
    // Grunt
    EnemyDef {
        hp: 8.0,
        speed: 96.0,
        radius: 15.0,
        contact: 0,
        essence: 1,
        telegraph: 0.3,
        shoot_period: 1.8,
        shot_speed: 300.0,
        shot_spread: 1,
        shot_damage: 1.0,
        keep_away: 230.0,
        boss_shots: 0,
    },
    // Boar
    EnemyDef {
        hp: 10.0,
        speed: 80.0,
        radius: 18.0,
        contact: 2,
        essence: 1,
        telegraph: 0.45,
        shoot_period: 0.0,
        shot_speed: 0.0,
        shot_spread: 0,
        shot_damage: 2.0,
        keep_away: 0.0,
        boss_shots: 0,
    },
    // Shaman
    EnemyDef {
        hp: 15.0,
        speed: 80.0,
        radius: 17.0,
        contact: 0,
        essence: 2,
        telegraph: 0.35,
        shoot_period: 2.4,
        shot_speed: 250.0,
        shot_spread: 3,
        shot_damage: 1.0,
        keep_away: 260.0,
        boss_shots: 0,
    },
    // Cactus
    EnemyDef {
        hp: 20.0,
        speed: 0.0,
        radius: 18.0,
        contact: 0,
        essence: 2,
        telegraph: 0.3,
        shoot_period: 2.6,
        shot_speed: 260.0,
        shot_spread: 1,
        shot_damage: 1.0,
        keep_away: 0.0,
        boss_shots: 0,
    },
    // Flower
    EnemyDef {
        hp: 8.0,
        speed: 0.0,
        radius: 15.0,
        contact: 0,
        essence: 1,
        telegraph: 0.25,
        shoot_period: 2.2,
        shot_speed: 220.0,
        shot_spread: 9,
        shot_damage: 1.0,
        keep_away: 0.0,
        boss_shots: 0,
    },
    // Giant
    EnemyDef {
        hp: 40.0,
        speed: 70.0,
        radius: 28.0,
        contact: 0,
        essence: 3,
        telegraph: 0.6,
        shoot_period: 3.0,
        shot_speed: 240.0,
        shot_spread: 5,
        shot_damage: 1.0,
        keep_away: 0.0,
        boss_shots: 0,
    },
    // Elite archer
    EnemyDef {
        hp: 12.0,
        speed: 90.0,
        radius: 15.0,
        contact: 0,
        essence: 2,
        telegraph: 0.7,
        shoot_period: 2.8,
        shot_speed: 640.0,
        shot_spread: 1,
        shot_damage: 2.0,
        keep_away: 300.0,
        boss_shots: 0,
    },
    // Kiln
    EnemyDef {
        hp: 420.0,
        speed: 44.0,
        radius: 50.0,
        contact: 2,
        essence: 8,
        telegraph: 0.55,
        shoot_period: 3.2,
        shot_speed: 250.0,
        shot_spread: 0,
        shot_damage: 1.0,
        keep_away: 0.0,
        boss_shots: 12,
    },
    // Spire
    EnemyDef {
        hp: 640.0,
        speed: 56.0,
        radius: 52.0,
        contact: 2,
        essence: 10,
        telegraph: 0.55,
        shoot_period: 3.0,
        shot_speed: 250.0,
        shot_spread: 0,
        shot_damage: 1.0,
        keep_away: 0.0,
        boss_shots: 16,
    },
    // King
    EnemyDef {
        hp: 900.0,
        speed: 62.0,
        radius: 58.0,
        contact: 2,
        essence: 15,
        telegraph: 0.6,
        shoot_period: 2.8,
        shot_speed: 260.0,
        shot_spread: 0,
        shot_damage: 1.0,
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

/// A champion is the same silhouette in a purple shell, tougher and meaner.
/// The source game uses them to make one room in a floor a real decision.
pub fn is_champion(kind: EnemyKind) -> bool {
    matches!(kind, EnemyKind::Grunt | EnemyKind::Boar | EnemyKind::Shaman)
}

pub const MAX_ENEMIES: usize = 24;
pub const MAX_BULLETS: usize = 200;

#[derive(Component, Clone, Copy, Debug)]
pub struct Enemy {
    pub kind: EnemyKind,
    pub pos: Vec2,
    pub vel: Vec2,
    pub hp: f32,
    pub hp_max: f32,
    /// Health at spawn, so a boss knows when it is half dead.
    pub spawn_hp: f32,
    /// Champion rooms get the purple shell and the extra health.
    pub champion: bool,
    pub t: f32,
    pub teleg: f32,
    pub hit_flash: f32,
    /// Behaviour phase: 0 idle, 1 windup, 2 commit, 3 recover.
    pub phase: u8,
    pub phase_t: f32,
    pub next_shot: f32,
    pub next_add: f32,
    pub speed_scale: f32,
    /// Impulse carried from the last thing that hit it.
    pub push: Vec2,
    /// Bosses enrage once and stay enraged.
    pub enraged: bool,
    /// Set on the half-health mark so the orb drops exactly once.
    pub paid_out: bool,
}

impl Enemy {
    pub fn spawn(kind: EnemyKind, pos: Vec2, loop_: u32) -> Self {
        Self::spawned(kind, pos, loop_, false)
    }

    pub fn spawned(kind: EnemyKind, pos: Vec2, loop_: u32, champion: bool) -> Self {
        let spec = def(kind);
        let scale = if is_boss(kind) {
            1.0
        } else {
            1.0 + 0.25 * loop_ as f32
        };
        let champion_scale = if champion && !is_boss(kind) { 2.5 } else { 1.0 };
        let hp = spec.hp * scale * champion_scale;
        Self {
            kind,
            pos,
            vel: Vec2::ZERO,
            hp,
            hp_max: hp,
            spawn_hp: hp,
            champion,
            t: 0.0,
            teleg: 0.0,
            hit_flash: 0.0,
            phase: 0,
            phase_t: 0.0,
            next_shot: 0.0,
            next_add: 0.0,
            speed_scale: if is_boss(kind) {
                1.0
            } else {
                1.0 + 0.08 * loop_ as f32
            },
            push: Vec2::ZERO,
            enraged: false,
            paid_out: false,
        }
    }
}

/// Attach the status component an enemy carries. Every body has one; the table
/// decides what bites it.
pub fn spawn_enemy(world: &mut World, enemy: Enemy) -> Entity {
    world.spawn((enemy, Statuses::default())).id()
}

/// Put a status on one body, scaled down hard on a boss.
pub fn apply_status(world: &mut World, entity: Entity, status: Status) {
    let Ok(mut entity_ref) = world.get_entity_mut(entity) else {
        return;
    };
    let boss = entity_ref
        .get::<Enemy>()
        .map(|enemy| is_boss(enemy.kind))
        .unwrap_or(false);
    let enraged = entity_ref
        .get::<Enemy>()
        .map(|enemy| enemy.enraged)
        .unwrap_or(false);
    let scale = if boss {
        if enraged { 0.2 } else { 0.5 }
    } else {
        1.0
    };
    let Some(mut statuses) = entity_ref.get_mut::<Statuses>() else {
        return;
    };
    match status {
        Status::Burn => statuses.burn_t = statuses.burn_t.max(status::ENEMY_BURN_TICK * scale),
        Status::Freeze => statuses.freeze_t = statuses.freeze_t.max(status::ENEMY_FREEZE_T * scale),
        Status::Poison => statuses.poison_t = statuses.poison_t.max(status::ENEMY_POISON_T * scale),
        Status::Stun => statuses.stun_t = statuses.stun_t.max(status::ENEMY_STUN_T * scale),
        Status::Electrify => statuses.shock_t = status::ENEMY_SHOCK_T * scale,
        Status::Vulnerable => statuses.weak_t = 6.0,
    }
}

/// Statuses tick on enemies: burn and poison hurt, freeze and stun stop the
/// body, shock makes everything else land harder.
fn enemy_status(world: &mut World, dt: f32) {
    let bosses: Vec<(Entity, Vec2)> = world
        .query::<(Entity, &Enemy)>()
        .iter(world)
        .map(|(entity, enemy)| (entity, enemy.pos))
        .collect();
    for (entity, pos) in bosses {
        let Ok(mut entity_ref) = world.get_entity_mut(entity) else {
            continue;
        };
        let burn_dps = entity_ref
            .get::<Statuses>()
            .map(|statuses| statuses.burn_t > 0.0)
            .unwrap_or(false);
        let poison_dps = entity_ref
            .get::<Statuses>()
            .map(|statuses| statuses.poison_t > 0.0)
            .unwrap_or(false);
        let shocked = entity_ref
            .get::<Statuses>()
            .map(|statuses| statuses.shock_t > 0.0)
            .unwrap_or(false);
        let Some(mut statuses) = entity_ref.get_mut::<Statuses>() else {
            continue;
        };
        statuses.tick += dt;
        statuses.burn_t = (statuses.burn_t - dt).max(0.0);
        statuses.poison_t = (statuses.poison_t - dt).max(0.0);
        statuses.freeze_t = (statuses.freeze_t - dt).max(0.0);
        statuses.stun_t = (statuses.stun_t - dt).max(0.0);
        statuses.shock_t = (statuses.shock_t - dt).max(0.0);
        statuses.weak_t = (statuses.weak_t - dt).max(0.0);
        let half = statuses.tick >= 0.5;
        let hurt = if half && burn_dps {
            3.0
        } else if half && poison_dps {
            2.0
        } else {
            0.0
        };
        if half {
            statuses.tick -= 0.5;
        }
        if hurt > 0.0
            && let Ok(mut again) = world.get_entity_mut(entity)
            && let Some(mut enemy) = again.get_mut::<Enemy>()
        {
            enemy.hp -= hurt;
            enemy.hit_flash = enemy.hit_flash.max(0.06);
        }
        if shocked {
            super::status::electrify_chains(world, pos);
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
    enemy_status(world, dt);
    let player = world
        .query::<&Player>()
        .iter(world)
        .next()
        .map(|p| p.pos)
        .unwrap_or(Vec2::new(WORLD[0] * 0.5, WORLD[1] * 0.5));
    let blocks = world.resource::<Arena>().blocks.clone();
    let floor = world.resource::<RunState>().floor as u64;
    let kills = world.resource::<RunState>().kills as u64;
    let mut rng = SimRng::seeded(floor.wrapping_mul(7919) ^ kills);

    struct Step {
        entity: Entity,
        pos: Vec2,
        vel: Vec2,
        teleg: f32,
        phase: u8,
        phase_t: f32,
        next_shot: f32,
        next_add: f32,
        push: Vec2,
        enraged: bool,
        paid_out: bool,
    }
    let mut steps: Vec<Step> = Vec::new();
    let mut shots: Vec<Bullet> = Vec::new();
    let mut adds: Vec<(EnemyKind, Vec2, bool)> = Vec::new();

    let held: Vec<(Entity, bool)> = world
        .query::<(Entity, &Statuses)>()
        .iter(world)
        .map(|(entity, statuses)| (entity, statuses.held()))
        .collect();

    let mut q = world.query::<(Entity, &Enemy)>();
    for (entity, enemy) in q.iter(world) {
        let held = held
            .iter()
            .find(|(id, _)| *id == entity)
            .map(|(_, held)| *held)
            .unwrap_or(false);
        let spec = def(enemy.kind);
        let to_player = player - enemy.pos;
        let dist = to_player.length().max(1.0);
        let dir = to_player / dist;
        let speed = if held {
            0.0
        } else {
            spec.speed * enemy.speed_scale
        };
        let mut teleg = 0.0f32;
        let mut phase = enemy.phase;
        let mut phase_t = enemy.phase_t + dt;
        let mut next_shot = enemy.next_shot - dt;
        let mut next_add = enemy.next_add - dt;
        let mut enraged = enemy.enraged;
        let paid_out = enemy.paid_out;

        // A boss past half health steps up for good: faster volleys, more
        // shots, quicker status recovery, and it pays out energy as it goes.
        if is_boss(enemy.kind) && !enemy.enraged && enemy.hp <= enemy.spawn_hp * 0.5 {
            enraged = true;
        }

        enemy_bullet(
            enemy,
            spec,
            dt,
            dir,
            dist,
            &mut teleg,
            &mut phase,
            &mut phase_t,
            &mut next_shot,
            &mut next_add,
            enraged,
            &mut shots,
            &mut adds,
            &mut rng,
        );

        let mut vel = match enemy.kind {
            EnemyKind::Boar => match phase {
                1 => Vec2::ZERO,
                2 => dir * 540.0,
                _ => dir * speed,
            },
            EnemyKind::Grunt | EnemyKind::Shaman | EnemyKind::EliteArcher => {
                // Shooters hold a ring at their range and strafe a little.
                let tangent = Vec2::new(-dir.y, dir.x);
                if dist > spec.keep_away {
                    dir * speed
                } else if dist < spec.keep_away - 70.0 {
                    -dir * speed
                } else {
                    tangent * speed * 0.5
                }
            }
            EnemyKind::Giant => {
                if dist > 220.0 {
                    dir * speed
                } else {
                    Vec2::ZERO
                }
            }
            _ => Vec2::ZERO,
        };
        if phase == 1 || held {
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
            push: enemy.push * (1.0 - 6.0 * dt).max(0.0),
            enraged,
            paid_out,
        });
    }

    let mut enraged_now = false;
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
            e.push = step.push;
            e.t += dt;
            e.hit_flash = (e.hit_flash - dt).max(0.0);
            if step.enraged && !e.enraged {
                e.enraged = true;
                enraged_now = true;
            }
            e.paid_out = step.paid_out;
        }
    }
    if enraged_now {
        queue_sfx(world, SfxCue::Boss);
    }
    for shot in shots {
        if world.query::<&Bullet>().iter(world).count() < MAX_BULLETS {
            world.spawn(shot);
        }
    }
    for (kind, at, champion) in adds {
        spawn_enemy(
            world,
            Enemy::spawned(kind, at, world.resource::<RunState>().loop_, champion),
        );
    }
}

/// The timed part of a behaviour: telegraphs, shots and adds.
#[allow(clippy::too_many_arguments)]
fn enemy_bullet(
    enemy: &Enemy,
    spec: &'static EnemyDef,
    dt: f32,
    dir: Vec2,
    dist: f32,
    teleg: &mut f32,
    phase: &mut u8,
    phase_t: &mut f32,
    next_shot: &mut f32,
    next_add: &mut f32,
    enraged: bool,
    shots: &mut Vec<Bullet>,
    adds: &mut Vec<(EnemyKind, Vec2, bool)>,
    rng: &mut SimRng,
) {
    if enemy.kind == EnemyKind::Boar {
        if *phase == 0 && dist < 320.0 && enemy.t > 0.6 {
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

    let period = spec.shoot_period * if enraged { 0.62 } else { 1.0 };
    if period <= 0.0 {
        return;
    }
    // Windup covers the first slice of the loop, then the shot, then cooldown.
    let looped = (enemy.t % period) / period;
    let telegraph = (spec.telegraph / period).min(0.9);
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
        spec.boss_shots + if enraged { 4 } else { 0 }
    } else {
        spec.shot_spread
    };
    let speed = spec.shot_speed * if enraged { 1.25 } else { 1.0 };
    for i in 0..spread {
        let angle = if spread == 1 {
            0.0
        } else if is_boss(enemy.kind) || enemy.kind == EnemyKind::Flower {
            // Rings go all the way around; a boss's volley and a flower's
            // bubbles are the same shape for different reasons.
            std::f32::consts::TAU * i as f32 / spread as f32
        } else {
            (i as f32 - (spread as f32 - 1.0) * 0.5) * 0.2
        };
        let shot = rotate(dir, angle);
        let mut bullet = Bullet::shot(
            enemy.pos + shot * spec.radius,
            shot * speed,
            2.6,
            spec.shot_damage,
            6.0,
            false,
        );
        match enemy.kind {
            // A boomerang comes back.
            EnemyKind::Cactus => {
                bullet.homing = 0.6;
            }
            // A shaman's shot splits on impact.
            EnemyKind::Shaman => {
                bullet.aoe = 40.0;
            }
            // The giant's clumps burst where they land.
            EnemyKind::Giant => {
                bullet.aoe = 54.0;
            }
            // The elite archer's arrow hits like a truck.
            EnemyKind::EliteArcher => {
                bullet.knock = 420.0;
            }
            _ => {}
        }
        shots.push(bullet);
    }
    if is_boss(enemy.kind) {
        for i in 0..(5 + if enraged { 2 } else { 0 }) {
            let shot = rotate(dir, (i as f32 - 2.0) * 0.16);
            shots.push(
                Bullet::shot(
                    enemy.pos + shot * spec.radius,
                    shot * (speed + 90.0),
                    2.6,
                    spec.shot_damage,
                    6.0,
                    false,
                )
                .knock(90.0),
            );
        }
        if *next_add <= 0.0 {
            *next_add = period * 2.0;
            for _ in 0..2 {
                let jitter = Vec2::new(
                    rng.random_range(-1.0f32..1.0),
                    rng.random_range(-1.0f32..1.0),
                );
                let at = (enemy.pos - dir * (spec.radius + 40.0) + jitter * 40.0).clamp(
                    Vec2::splat(60.0),
                    Vec2::new(WORLD[0] - 60.0, WORLD[1] - 60.0),
                );
                adds.push((
                    if enemy.kind == EnemyKind::King {
                        EnemyKind::Boar
                    } else {
                        EnemyKind::Grunt
                    },
                    at,
                    false,
                ));
            }
        }
    }
}

fn rotate(dir: Vec2, radians: f32) -> Vec2 {
    let (sin, cos) = radians.sin_cos();
    Vec2::new(dir.x * cos - dir.y * sin, dir.x * sin + dir.y * cos)
}

/// Keep the floor populated: one enemy at a time from the queue, gated by the
/// live cap and a spawn interval, so a room never dumps its roster at once.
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
    let mut rng = SimRng::seeded(world.resource::<RunState>().floor as u64 * 104729 + live as u64);
    let champion = arena::is_champion_room(floor);
    let pos = if is_boss(kind) {
        Vec2::new(WORLD[0] * 0.5, WORLD[1] * 0.34)
    } else {
        spawn_edge(&mut rng)
    };
    spawn_enemy(world, Enemy::spawned(kind, pos, loop_, champion));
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

/// Death bookkeeping: coins, energy, a pop, the splitter's children.
pub fn deaths(world: &mut World) {
    let dead: Vec<(Entity, EnemyKind, Vec2, bool)> = world
        .query::<(Entity, &Enemy)>()
        .iter(world)
        .filter(|(_, enemy)| enemy.hp <= 0.0)
        .map(|(entity, enemy)| (entity, enemy.kind, enemy.pos, enemy.champion))
        .collect();
    if dead.is_empty() {
        return;
    }
    let loop_ = world.resource::<RunState>().loop_;
    let kills = world.resource::<RunState>().kills as u64;
    let character = world.resource::<RunState>().character;
    let mut rng = SimRng::seeded(0xD20D5 ^ kills.wrapping_mul(7919));
    let mut gold_mult = 1.0;
    if let Some(player) = world.query::<&Player>().iter(world).next()
        && super::buffs::has(player, super::buffs::BuffId::Cascade)
    {
        gold_mult = 1.5;
    }
    for (entity, kind, at, champion) in dead {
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
        let dropped = (spec.essence as f32 * gold_mult * if champion { 2.0 } else { 1.0 }) as i32;
        {
            let mut run = world.resource_mut::<RunState>();
            if is_boss(kind) {
                run.boss_down = true;
            } else {
                run.kills += 1;
            }
        }
        // A kill feeds the weapon back for the characters whose whole kit is
        // not running dry.
        let energy = super::heroes::kill_energy(character);
        if energy > 0.0 {
            let mut q = world.query::<&mut Player>();
            if let Some(mut player) = q.iter_mut(world).next() {
                player.essence = (player.essence + energy).min(player.essence_max());
            }
        }
        // Enemies drop coins, and a small chance of an orb. Energy is the
        // scarce thing, so it comes mostly from chests.
        // A corpse is the only faucet. The essence it drops is the only way
        // the pool ever grows, so the pool and the drop cannot both count it.
        world.spawn(super::state::Drop {
            pos: at,
            bob: at.x * 0.01,
            pickup: super::state::Pickup::Essence { amount: dropped },
        });
        let orb_chance = if is_boss(kind) { 1.0 } else { 0.12 };
        if rng.unit_f32() < orb_chance {
            world.spawn(super::state::Drop {
                pos: at + Vec2::new(14.0, 0.0),
                bob: 0.0,
                pickup: super::state::Pickup::Essence { amount: 8 },
            });
        }
        if kind == EnemyKind::Shaman {
            // The shaman's stars burst into three smaller ones.
            for i in 0..3 {
                let angle = std::f32::consts::TAU * i as f32 / 3.0;
                spawn_enemy(
                    world,
                    Enemy::spawned(
                        EnemyKind::Grunt,
                        at + Vec2::new(angle.cos(), angle.sin()) * 20.0,
                        loop_,
                        false,
                    ),
                );
            }
        }
        world
            .resource_mut::<Pops>()
            .list
            .push((at, POP_LIFE, dropped));
    }
}
