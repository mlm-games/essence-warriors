//! Combat: bullets fly, bullets land, bodies touch. Friendly and hostile fire
//! share one step so a bullet never behaves differently because of who shot it.

use bevy_ecs::prelude::*;
use glam::Vec2;

use super::arena::{Arena, push_out};
use super::enemies::{Enemy, def};
use super::heroes;
use super::state::{
    Bullet, Essence, EssencePickup, InputState, PLAYER_R, Player, Pops, RunState, SfxCue, WORLD,
    queue_sfx,
};
use super::weapons;

pub fn bullets(world: &mut World) {
    if !world.resource::<RunState>().playing() {
        return;
    }
    let dt = world.resource::<repame_sim::SimTime>().delta_secs;
    let blocks = world.resource::<Arena>().blocks.clone();
    let mut gone: Vec<Entity> = Vec::new();
    let mut bursts: Vec<(Vec2, f32, f32, bool)> = Vec::new();

    let live: Vec<(Entity, Vec2, f32, f32, f32, f32, bool)> = world
        .query::<(Entity, &Bullet)>()
        .iter(world)
        .map(|(entity, bullet)| {
            (
                entity,
                bullet.pos + bullet.vel * dt,
                bullet.life - dt,
                bullet.r,
                bullet.aoe,
                bullet.dmg,
                bullet.friendly,
            )
        })
        .collect();

    for (entity, next, life, r, aoe, dmg, friendly) in live {
        let wall = next.x < r || next.y < r || next.x > WORLD[0] - r || next.y > WORLD[1] - r;
        let cover = blocks.iter().any(|block| {
            next.x > block.min.x
                && next.x < block.max.x
                && next.y > block.min.y
                && next.y < block.max.y
        });
        if life <= 0.0 || wall || cover {
            bursts.push((next, aoe, dmg, friendly));
            gone.push(entity);
            continue;
        }
        if let Ok(mut entity_ref) = world.get_entity_mut(entity)
            && let Some(mut bullet) = entity_ref.get_mut::<Bullet>()
        {
            bullet.pos = next;
            bullet.life = life;
        }
    }

    for (at, aoe, dmg, friendly) in bursts {
        if aoe > 0.0 {
            explode(world, at, aoe, dmg, friendly);
        }
    }
    for entity in gone {
        world.entity_mut(entity).despawn();
    }
}

/// Bullet against body. Friendly fire looks for enemies, hostile fire for the
/// player; a piercing round keeps flying until its pierce runs out.
pub fn hits(world: &mut World) {
    if !world.resource::<RunState>().playing() {
        return;
    }
    let player = world
        .query::<&Player>()
        .iter(world)
        .next()
        .map(|p| (p.pos, p.invuln, p.shield));
    let bullets: Vec<(Entity, Vec2, Vec2, f32, f32, u8, u8, f32, f32, f32, bool)> = world
        .query::<(Entity, &Bullet)>()
        .iter(world)
        .map(|(entity, bullet)| {
            (
                entity,
                bullet.pos,
                bullet.vel,
                bullet.r,
                bullet.dmg,
                bullet.pierce,
                bullet.hits,
                bullet.aoe,
                bullet.burn,
                bullet.slow,
                bullet.friendly,
            )
        })
        .collect();
    if bullets.is_empty() {
        return;
    }
    let enemies: Vec<(Entity, Vec2, f32)> = world
        .query::<(Entity, &Enemy)>()
        .iter(world)
        .map(|(entity, enemy)| (entity, enemy.pos, def(enemy.kind).radius))
        .collect();

    let mut dead: Vec<(Entity, Vec2, f32, f32, bool)> = Vec::new();
    let mut wounded: Vec<(Entity, Vec2, Vec2, f32, f32, f32, f32)> = Vec::new();
    for (entity, pos, vel, r, dmg, pierce, hits, aoe, burn, slow, friendly) in bullets {
        if friendly {
            let mut spent = hits;
            for (enemy_entity, epos, er) in enemies.iter() {
                if spent as i32 > pierce as i32 {
                    break;
                }
                if pos.distance(*epos) > r + *er {
                    continue;
                }
                let push = if vel.length_squared() > 1.0 {
                    vel.normalize()
                } else {
                    (*epos - pos).normalize_or_zero()
                };
                wounded.push((*enemy_entity, *epos, push, 60.0, burn, slow, dmg));
                spent += 1;
            }
            if spent > hits {
                if spent as i32 > pierce as i32 {
                    dead.push((entity, pos, aoe, 7.0, friendly));
                } else if let Ok(mut entity_ref) = world.get_entity_mut(entity)
                    && let Some(mut b) = entity_ref.get_mut::<Bullet>()
                {
                    b.hits = spent;
                }
            }
        } else if let Some((ppos, invuln, _)) = player
            && invuln <= 0.0
            && pos.distance(ppos) <= r + PLAYER_R
        {
            dead.push((entity, pos, aoe, 1.0, friendly));
            hurt(world, 1);
        }
    }

    for (entity, _at, push, knock, burn, slow, dmg) in wounded {
        if let Ok(mut entity_ref) = world.get_entity_mut(entity)
            && let Some(mut e) = entity_ref.get_mut::<Enemy>()
        {
            e.hp -= dmg;
            e.hit_flash = 0.1;
            e.push = push * knock;
            if burn > 0.0 {
                e.burn_t = 3.0;
                e.burn_dps = e.burn_dps.max(burn);
            }
            if slow > 0.0 {
                e.slow_t = 3.0;
            }
        }
    }
    for (entity, at, aoe, dmg, friendly) in dead {
        if aoe > 0.0 {
            explode(world, at, aoe, dmg, friendly);
        }
        world.entity_mut(entity).despawn();
    }
}

/// An enemy touching the player lands one hit, shoves the player clear and
/// shoves itself clear too: contact that chains means three hearts gone in a
/// corner with no way to answer it.
pub fn contact(world: &mut World) {
    if !world.resource::<RunState>().playing() {
        return;
    }
    let Some((ppos, invuln, hp, shield)) = world
        .query::<&Player>()
        .iter(world)
        .next()
        .map(|p| (p.pos, p.invuln, p.hp, p.shield))
    else {
        return;
    };
    if invuln > 0.0 || hp <= 0 || shield > 0 {
        return;
    }
    let touching: Vec<(Entity, Vec2, i32)> = world
        .query::<(Entity, &Enemy)>()
        .iter(world)
        .filter(|(_, enemy)| enemy.pos.distance(ppos) <= def(enemy.kind).radius + PLAYER_R)
        .map(|(entity, enemy)| (entity, enemy.pos, def(enemy.kind).contact))
        .collect();
    let Some((toucher, epos, damage)) = touching.first().copied() else {
        return;
    };
    let away = (ppos - epos).normalize_or_zero();
    hurt(world, damage);
    if let Ok(mut entity_ref) = world.get_entity_mut(toucher)
        && let Some(mut enemy) = entity_ref.get_mut::<Enemy>()
    {
        // A real stagger, not a nudge: the toucher has to cross the gap again,
        // so being touched costs a heart and a heartbeat, not the run.
        enemy.pos = epos + away * (def(enemy.kind).radius + PLAYER_R + 90.0);
        enemy.vel = away * 240.0;
        enemy.teleg = 0.0;
        enemy.phase = 0;
        enemy.phase_t = 0.0;
    }
    let mut q = world.query::<&mut Player>();
    if let Some(mut player) = q.iter_mut(world).next() {
        player.pos = ppos + away * 26.0;
        player.dash_dir = away;
        player.dash_t = 0.14;
    }
}

fn explode(world: &mut World, at: Vec2, radius: f32, dmg: f32, friendly: bool) {
    if !friendly {
        return;
    }
    let victims: Vec<(Entity, Vec2)> = world
        .query::<(Entity, &Enemy)>()
        .iter(world)
        .filter(|(_, enemy)| enemy.pos.distance(at) <= radius + def(enemy.kind).radius)
        .map(|(entity, enemy)| (entity, enemy.pos))
        .collect();
    for (entity, epos) in victims {
        if let Ok(mut entity_ref) = world.get_entity_mut(entity)
            && let Some(mut e) = entity_ref.get_mut::<Enemy>()
        {
            e.hp -= dmg;
            e.hit_flash = 0.12;
            e.push = (epos - at).normalize_or_zero() * 160.0;
        }
    }
    world.resource_mut::<Pops>().bursts.push((at, 0.32));
}

/// A ring of damage and shove: every skill that clears space uses this, so
/// they all read the same way on screen.
pub fn shockwave(world: &mut World, at: Vec2, radius: f32, dmg: f32, knock: f32) {
    let victims: Vec<(Entity, Vec2)> = world
        .query::<(Entity, &Enemy)>()
        .iter(world)
        .filter(|(_, enemy)| enemy.pos.distance(at) <= radius + def(enemy.kind).radius)
        .map(|(entity, enemy)| (entity, enemy.pos))
        .collect();
    for (entity, epos) in victims {
        if let Ok(mut entity_ref) = world.get_entity_mut(entity)
            && let Some(mut e) = entity_ref.get_mut::<Enemy>()
        {
            e.hp -= dmg;
            e.hit_flash = 0.12;
            e.push = (epos - at).normalize_or_zero() * knock;
        }
    }
    world.resource_mut::<Pops>().bursts.push((at, 0.4));
    queue_sfx(world, SfxCue::Skill);
}

/// One hit on the player: a block eats it first, then a heart, then mercy
/// frames, then the run's end at zero.
pub fn hurt(world: &mut World, damage: i32) {
    enum Outcome {
        Nothing,
        Blocked,
        Wounded { died: bool },
    }
    let outcome = {
        let mut q = world.query::<&mut Player>();
        let Some(mut player) = q.iter_mut(world).next() else {
            return;
        };
        if player.invuln > 0.0 {
            Outcome::Nothing
        } else if player.shield > 0 {
            player.shield -= 1;
            player.invuln = 1.2;
            Outcome::Blocked
        } else {
            player.hp -= damage;
            player.invuln = super::state::INVULN;
            Outcome::Wounded {
                died: player.hp <= 0,
            }
        }
    };
    match outcome {
        Outcome::Nothing => {}
        Outcome::Blocked => {
            let at = world
                .query::<&Player>()
                .iter(world)
                .next()
                .map(|p| p.pos)
                .unwrap_or(Vec2::ZERO);
            world.resource_mut::<Pops>().bursts.push((at, 0.3));
            queue_sfx(world, SfxCue::Ui);
        }
        Outcome::Wounded { died } => {
            queue_sfx(world, SfxCue::Hurt);
            if died {
                queue_sfx(world, SfxCue::Death);
                super::state::end_run(world);
            }
        }
    }
}

/// Essence on the floor and the weapons that come with it: walking over a
/// drop banks the essence and takes the weapon.
pub fn pickups(world: &mut World) {
    if !world.resource::<RunState>().playing() {
        return;
    }
    let Some(ppos) = world.query::<&Player>().iter(world).next().map(|p| p.pos) else {
        return;
    };
    let near: Vec<(Entity, Vec2, EssencePickup)> = world
        .query::<(Entity, &Essence)>()
        .iter(world)
        .filter(|(_, essence)| essence.pos.distance(ppos) <= 40.0)
        .map(|(entity, essence)| (entity, essence.pos, essence.pickup))
        .collect();
    for (entity, at, pickup) in near {
        world.entity_mut(entity).despawn();
        match pickup {
            EssencePickup::Essence { amount } => {
                world.resource_mut::<RunState>().essence += amount;
                world
                    .resource_mut::<Pops>()
                    .list
                    .push((at, super::state::POP_LIFE * 0.5, amount));
                queue_sfx(world, SfxCue::Pickup);
            }
            EssencePickup::Weapon { id, tier, props } => {
                weapons::grant(world, id, tier, props);
            }
            EssencePickup::Heart => {
                let mut q = world.query::<&mut Player>();
                if let Some(mut player) = q.iter_mut(world).next()
                    && player.hp < super::state::MAX_HP
                {
                    player.hp += 1;
                    queue_sfx(world, SfxCue::Pickup);
                }
            }
        }
    }
}

/// Player movement, dash, fire, auto-aim.
pub fn player_system(world: &mut World) {
    if !world.resource::<RunState>().playing() {
        return;
    }
    let dt = world.resource::<repame_sim::SimTime>().delta_secs;
    let mut input = *world.resource::<InputState>();
    let blocks = world.resource::<Arena>().blocks.clone();
    let Some(entity) = super::state::player_entity(world) else {
        return;
    };
    let (pos, dash_t, dash_cd, dash_dir, speed, wake) = {
        let player = world.get::<Player>(entity).expect("player");
        (
            player.pos,
            player.dash_t,
            player.dash_cd,
            player.dash_dir,
            super::state::PLAYER_SPEED * super::buffs::move_mult(player),
            heroes::dash_wake(player.character),
        )
    };
    if input.auto_aim && input.aim.length_squared() < 0.04 {
        input.aim = auto_aim(world, pos, input.dir);
    }

    let mut pos = pos;
    if dash_t > 0.0 {
        pos += dash_dir * super::state::DASH_SPEED * dt;
    } else {
        pos += if input.dir.length() > 1.0 {
            input.dir.normalize_or_zero() * (speed * dt)
        } else {
            input.dir * (speed * dt)
        };
    }
    pos = push_out(pos, PLAYER_R, &blocks);

    let dash_pressed = input.dash && dash_cd <= 0.0 && dash_t <= 0.0;
    let (dash_t, dash_cd, dash_dir) = if dash_pressed {
        let dir = if input.dir.length_squared() > 0.04 {
            input.dir.normalize_or_zero()
        } else if input.aim.length_squared() > 0.04 {
            input.aim.normalize_or_zero()
        } else {
            Vec2::new(0.0, -1.0)
        };
        (super::state::DASH_TIME, super::state::DASH_CD, dir)
    } else {
        ((dash_t - dt).max(0.0), (dash_cd - dt).max(0.0), dash_dir)
    };

    {
        let mut q = world.query::<&mut Player>();
        let mut player = q.iter_mut(world).next().expect("player");
        player.pos = pos;
        player.dash_t = dash_t;
        player.dash_cd = dash_cd;
        player.dash_dir = dash_dir;
        player.invuln = (player.invuln - dt).max(0.0);
    }
    if dash_pressed {
        if wake {
            shockwave(world, pos, 70.0, 7.0, 240.0);
        }
        queue_sfx(world, SfxCue::Dash);
    }
    if input.firing && input.aim.length_squared() > 0.04 {
        let mut rng = super::rng::Rng::new(0x5EED ^ world.resource::<RunState>().kills as u64);
        super::weapons::fire(world, pos, input.aim.normalize_or_zero(), &mut rng);
    }
    world.resource_mut::<InputState>().dash = false;
}

/// Auto-aim: the nearest enemy, or the nearest one inside the cone the stick
/// is pointing at. This is the control that makes the game work with two
/// thumbs, so it is generous rather than clever.
pub fn auto_aim(world: &mut World, from: Vec2, hint: Vec2) -> Vec2 {
    let mut best: Option<(f32, Vec2)> = None;
    let mut q = world.query::<&Enemy>();
    for enemy in q.iter(world) {
        let delta = enemy.pos - from;
        let dist = delta.length();
        if dist < 24.0 || dist > 620.0 {
            continue;
        }
        if hint.length_squared() > 0.2
            && delta.normalize_or_zero().dot(hint.normalize_or_zero()) < 0.1
        {
            continue;
        }
        if best.is_none_or(|(best_dist, _)| dist < best_dist) {
            best = Some((dist, delta.normalize_or_zero()));
        }
    }
    best.map(|(_, dir)| dir).unwrap_or(hint)
}

/// What is left on the room: the roster still to spawn plus everything alive.
pub fn remaining(world: &mut World) -> u32 {
    let queued = world.resource::<Arena>().queue.len() as u32;
    let live = world.query::<&Enemy>().iter(world).count() as u32;
    queued + live
}
