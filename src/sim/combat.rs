//! Combat: bullets fly, bullets land, bodies touch. Friendly and hostile fire
//! share one step so a bullet never behaves differently because of who shot it.

use bevy_ecs::prelude::*;
use glam::Vec2;

use super::arena::{Arena, push_out};
use super::enemies::{Enemy, def};
use super::state::{
    Bullet, Essence, InputState, PLAYER_R, Player, Pops, RunState, SfxCue, WORLD, queue_sfx,
};
use super::weapons::WeaponId;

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
                bullet.aoe,
                bullet.dmg,
                bullet.r,
                bullet.friendly,
            )
        })
        .collect();

    for (entity, next, life, aoe, dmg, r, friendly) in live {
        let wall = next.x < r || next.y < r || next.x > WORLD[0] - r || next.y > WORLD[1] - r;
        let cover = blocks.iter().any(|block| {
            next.x > block.min.x
                && next.x < block.max.x
                && next.y > block.min.y
                && next.y < block.max.y
        });
        let expiry = life <= 0.0 || wall || cover;
        if expiry {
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
        .map(|p| (p.pos, p.invuln));
    let bullets: Vec<(Entity, Vec2, f32, f32, u8, u8, f32, bool)> = world
        .query::<(Entity, &Bullet)>()
        .iter(world)
        .map(|(entity, bullet)| {
            (
                entity,
                bullet.pos,
                bullet.r,
                bullet.dmg,
                bullet.pierce,
                bullet.hits,
                bullet.aoe,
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
    let mut wounded: Vec<(Entity, f32)> = Vec::new();
    for (entity, pos, r, dmg, pierce, hits, aoe, friendly) in bullets {
        if friendly {
            let mut spent = hits;
            for (enemy_entity, epos, er) in enemies.iter() {
                if spent as i32 > pierce as i32 {
                    break;
                }
                if pos.distance(*epos) > r + *er {
                    continue;
                }
                wounded.push((*enemy_entity, dmg));
                spent += 1;
            }
            if spent > hits {
                if spent as i32 > pierce as i32 {
                    dead.push((entity, pos, aoe, dmg, friendly));
                } else if let Ok(mut entity_ref) = world.get_entity_mut(entity)
                    && let Some(mut b) = entity_ref.get_mut::<Bullet>()
                {
                    b.hits = spent;
                }
            }
        } else if let Some((ppos, invuln)) = player
            && invuln <= 0.0
            && pos.distance(ppos) <= r + PLAYER_R
        {
            dead.push((entity, pos, aoe, dmg, friendly));
            hurt(world, 1);
        }
    }

    for (entity, dmg) in wounded {
        if let Ok(mut entity_ref) = world.get_entity_mut(entity)
            && let Some(mut e) = entity_ref.get_mut::<Enemy>()
        {
            e.hp -= dmg;
            e.hit_flash = 0.1;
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
    let Some((ppos, invuln, hp)) = world
        .query::<&Player>()
        .iter(world)
        .next()
        .map(|p| (p.pos, p.invuln, p.hp))
    else {
        return;
    };
    if invuln > 0.0 || hp <= 0 {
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
    let victims: Vec<Entity> = world
        .query::<(Entity, &Enemy)>()
        .iter(world)
        .filter(|(_, enemy)| enemy.pos.distance(at) <= radius + def(enemy.kind).radius)
        .map(|(entity, _)| entity)
        .collect();
    for entity in victims {
        if let Ok(mut entity_ref) = world.get_entity_mut(entity)
            && let Some(mut e) = entity_ref.get_mut::<Enemy>()
        {
            e.hp -= dmg;
            e.hit_flash = 0.12;
        }
    }
    world.resource_mut::<Pops>().bursts.push((at, 0.32));
}

/// One hit on the player: a heart, mercy frames, and the run's end at zero.
pub fn hurt(world: &mut World, damage: i32) {
    let died = {
        let mut q = world.query::<&mut Player>();
        let Some(mut player) = q.iter_mut(world).next() else {
            return;
        };
        if player.invuln > 0.0 {
            return;
        }
        player.hp -= damage;
        player.invuln = super::state::INVULN;
        player.hp <= 0
    };
    queue_sfx(world, SfxCue::Hurt);
    if died {
        queue_sfx(world, SfxCue::Death);
        super::state::end_run(world);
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
    let near: Vec<(Entity, Vec2, Option<WeaponId>)> = world
        .query::<(Entity, &Essence)>()
        .iter(world)
        .filter(|(_, essence)| essence.pos.distance(ppos) <= 34.0)
        .map(|(entity, essence)| (entity, essence.pos, essence.weapon))
        .collect();
    for (entity, at, weapon) in near {
        world.entity_mut(entity).despawn();
        if let Some(weapon) = weapon {
            super::weapons::grant(world, weapon);
        } else {
            world.resource_mut::<RunState>().essence += 1;
            world
                .resource_mut::<Pops>()
                .list
                .push((at, super::state::POP_LIFE * 0.5, 1));
            queue_sfx(world, SfxCue::Pickup);
        }
    }
}

/// The floor's quota is met: wipe out and rebuild one floor down. The wipe
/// must not re-arm while it is already running, or it resets its own clock
/// every tick and the floor never opens.
pub fn floors(world: &mut World) {
    if !world.resource::<RunState>().playing() {
        return;
    }
    if world.resource::<super::state::Transition>().running() {
        return;
    }
    if world.resource::<RunState>().floor_cleared() {
        let mut input = world.resource_mut::<InputState>();
        input.firing = false;
        input.dash = false;
        super::state::begin(world, super::state::PendingAction::NextFloor);
    }
}

/// Player movement, dash, fire.
pub fn player_system(world: &mut World) {
    if !world.resource::<RunState>().playing() {
        return;
    }
    let dt = world.resource::<repame_sim::SimTime>().delta_secs;
    let input = *world.resource::<InputState>();
    let blocks = world.resource::<Arena>().blocks.clone();
    let Some(entity) = super::state::player_entity(world) else {
        return;
    };
    let (pos, dash_t, dash_cd, dash_dir) = {
        let player = world.get::<Player>(entity).expect("player");
        (player.pos, player.dash_t, player.dash_cd, player.dash_dir)
    };

    let mut pos = pos;
    if dash_t > 0.0 {
        pos += dash_dir * super::state::DASH_SPEED * dt;
    } else {
        let speed = super::state::PLAYER_SPEED;
        pos += if input.dir.length_squared() > 1.0 {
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
        queue_sfx(world, SfxCue::Dash);
    }
    if input.firing && input.aim.length_squared() > 0.04 {
        let mut rng = super::rng::Rng::new(0x5EED ^ world.resource::<RunState>().kills as u64);
        super::weapons::fire(world, pos, input.aim.normalize_or_zero(), &mut rng);
    }
    world.resource_mut::<InputState>().dash = false;
}
