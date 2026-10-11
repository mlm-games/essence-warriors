//! Combat: rounds fly, rounds land, bodies touch. The damage model is the one
//! that makes a run about armor: raw damage meets defense (with diminishing
//! returns), armor soaks what is left, health takes the spill. Bodies bumping
//! you do nothing; only telegraphed attacks hurt.

use bevy_ecs::prelude::*;
use glam::Vec2;

use super::arena::{Arena, push_out};
use super::buffs;
use super::enemies::{self, Enemy, EnemyKind, def};
use super::state::{
    ARMOR_REGEN_DELAY, ARMOR_REGEN_RATE, Bullet, Chest, Drop, MELEE_RANGE, PLAYER_R, Pickup,
    Player, Pops, RunState, SfxCue, Shrine, WORLD, queue_sfx,
};
use super::status::{self, Status, Statuses};
use super::weapons::{self, Shot};

pub fn bullets(world: &mut World) {
    if !world.resource::<RunState>().playing() {
        return;
    }
    let dt = world.resource::<repame_sim::SimTime>().delta_secs;
    let blocks = world.resource::<Arena>().blocks.clone();
    let mut gone: Vec<Entity> = Vec::new();
    let mut bursts: Vec<(Vec2, f32, f32, bool)> = Vec::new();

    // Homing rounds steer toward the nearest body: the boomerang and any
    // tagged shot curve rather than fly straight.
    let targets: Vec<Vec2> = world
        .query::<&Enemy>()
        .iter(world)
        .map(|enemy| enemy.pos)
        .collect();

    let player = world
        .query::<&Player>()
        .iter(world)
        .next()
        .map(|p| p.pos)
        .unwrap_or(Vec2::ZERO);

    let live: Vec<(Entity, Vec2, Vec2, f32, f32, f32, f32, bool, f32)> = world
        .query::<(Entity, &Bullet)>()
        .iter(world)
        .map(|(entity, bullet)| {
            let mut vel = bullet.vel;
            if bullet.gravity != 0.0 {
                vel.y += bullet.gravity * dt;
            }
            if bullet.homing > 0.0 && !targets.is_empty() {
                let best = targets
                    .iter()
                    .min_by(|a, b| {
                        a.distance_squared(bullet.pos)
                            .partial_cmp(&b.distance_squared(bullet.pos))
                            .unwrap_or(std::cmp::Ordering::Equal)
                    })
                    .copied();
                if let Some(target) = best {
                    let want = (target - bullet.pos).normalize_or_zero() * bullet.vel.length();
                    vel = vel.lerp(want, (bullet.homing * dt).clamp(0.0, 1.0));
                }
            }
            // A thrown weapon turns around at the end of its arc and comes
            // home, where it is caught and gone.
            if bullet.boomerang {
                let home = player - bullet.pos;
                let speed = bullet.vel.length().max(260.0);
                if bullet.life < 0.55 {
                    vel = home.normalize_or_zero() * speed;
                }
            }
            (
                entity,
                bullet.pos + vel * dt,
                vel,
                bullet.life - dt,
                bullet.r,
                bullet.aoe,
                bullet.dmg,
                bullet.friendly,
                bullet.homing,
            )
        })
        .collect();

    for (entity, next, vel, life, r, aoe, dmg, friendly, homing) in live {
        let wall = next.x < r || next.y < r || next.x > WORLD[0] - r || next.y > WORLD[1] - r;
        let cover = blocks.iter().any(|block| {
            next.x > block.min.x
                && next.x < block.max.x
                && next.y > block.min.y
                && next.y < block.max.y
        });
        // A round with ricochets left turns round instead of ending.
        let ricochet = (wall || cover)
            && world
                .entity(entity)
                .get::<Bullet>()
                .map(|b| b.bounces > 0)
                .unwrap_or(false);
        if ricochet {
            let mut reflected = vel;
            if next.x < r || next.x > WORLD[0] - r {
                reflected.x = -reflected.x;
            }
            if next.y < r || next.y > WORLD[1] - r {
                reflected.y = -reflected.y;
            }
            if cover {
                let mut hit = Vec2::ZERO;
                let centre = next;
                for block in blocks.iter() {
                    if next.x > block.min.x
                        && next.x < block.max.x
                        && next.y > block.min.y
                        && next.y < block.max.y
                    {
                        hit = block.centre();
                        break;
                    }
                }
                let to = centre - hit;
                if to.length_squared() > 0.0 {
                    reflected = reflected - to.normalize() * 2.0 * reflected.dot(to.normalize());
                }
            }
            if let Ok(mut entity_ref) = world.get_entity_mut(entity)
                && let Some(mut bullet) = entity_ref.get_mut::<Bullet>()
            {
                bullet.vel = reflected;
                bullet.bounces -= 1;
            }
            continue;
        }
        // A thrown weapon caught on the way home is gone.
        let caught = world
            .entity(entity)
            .get::<Bullet>()
            .map(|b| b.boomerang && b.life < 0.3)
            .unwrap_or(false)
            && (next - player).length() < 34.0;
        let expiry = life <= 0.0 || wall || cover || caught;
        if expiry {
            if !friendly && aoe > 0.0 {
                explode(world, next, aoe, dmg, false);
            }
            bursts.push((next, aoe, dmg, friendly));
            gone.push(entity);
            continue;
        }
        if let Ok(mut entity_ref) = world.get_entity_mut(entity)
            && let Some(mut bullet) = entity_ref.get_mut::<Bullet>()
        {
            bullet.pos = next;
            bullet.vel = vel;
            bullet.life = life;
            bullet.homing = homing;
        }
    }

    for (at, aoe, dmg, friendly) in bursts {
        if aoe > 0.0 && friendly {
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

    let mut spent_friendly: Vec<(Entity, Vec2, f32, u8, f32)> = Vec::new();
    let mut wounded: Vec<(Entity, Vec2, Vec2, f32, Option<Status>, f32)> = Vec::new();
    let mut spent_hostile: Vec<Entity> = Vec::new();

    let bullets: Vec<(Entity, Bullet)> = world
        .query::<(Entity, &Bullet)>()
        .iter(world)
        .map(|(entity, bullet)| (entity, *bullet))
        .collect();

    for (bullet_entity_id, bullet) in bullets {
        if bullet.friendly {
            let enemies: Vec<(Entity, Vec2, f32)> = world
                .query::<(Entity, &Enemy)>()
                .iter(world)
                .map(|(id, enemy)| (id, enemy.pos, def(enemy.kind).radius))
                .collect();
            let mut spent = bullet.hits;
            for (enemy_entity, epos, er) in enemies {
                if spent as i32 > bullet.pierce as i32 {
                    break;
                }
                if bullet.pos.distance(epos) > bullet.r + er {
                    continue;
                }
                let push = if bullet.vel.length_squared() > 1.0 {
                    bullet.vel.normalize()
                } else {
                    (epos - bullet.pos).normalize_or_zero()
                };
                wounded.push((
                    enemy_entity,
                    epos,
                    push,
                    bullet.dmg,
                    bullet.status,
                    bullet.knock,
                ));
                spent += 1;
            }
            if spent > bullet.hits {
                spent_friendly.push((
                    bullet_entity_id,
                    bullet.pos,
                    bullet.aoe,
                    bullet.pierce,
                    bullet.dmg,
                ));
            }
        } else if let Some((ppos, invuln)) = player
            && invuln <= 0.0
            && bullet.pos.distance(ppos) <= bullet.r + PLAYER_R
        {
            spent_hostile.push(bullet_entity_id);
            hurt_raw(world, bullet.dmg);
        }
    }

    for (entity, _at, push, dmg, status, knock) in wounded {
        if let Ok(mut entity_ref) = world.get_entity_mut(entity) {
            let weak = entity_ref
                .get::<Statuses>()
                .map(|statuses| statuses.weak_t > 0.0)
                .unwrap_or(false);
            if let Some(mut enemy) = entity_ref.get_mut::<Enemy>() {
                enemy.hp -= dmg * if weak { 1.5 } else { 1.0 };
                enemy.hit_flash = 0.1;
                enemy.push = push * knock;
            }
            if let Some(status) = status {
                enemies::apply_status(world, entity, status);
            }
        }
    }
    // A round that has spent its pierce leaves the field; one that still has
    // pierce left keeps going with the count bumped.
    for (entity, at, aoe, pierce, dmg) in spent_friendly {
        let spent_out = {
            let Ok(mut entity_ref) = world.get_entity_mut(entity) else {
                continue;
            };
            let Some(mut bullet) = entity_ref.get_mut::<Bullet>() else {
                continue;
            };
            bullet.hits += 1;
            bullet.hits as i32 > pierce as i32
        };
        if spent_out {
            if aoe > 0.0 {
                explode(world, at, aoe, dmg, true);
            }
            world.entity_mut(entity).despawn();
        }
    }
    for entity in spent_hostile {
        world.entity_mut(entity).despawn();
    }
}

/// Splash damage. Enemy splashes (the shaman's stars, the giant's clumps) hurt
/// the player; friendly splashes hurt enemies.
fn explode(world: &mut World, at: Vec2, radius: f32, dmg: f32, friendly: bool) {
    if friendly {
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
                e.push = (epos - at).normalize_or_zero() * 180.0;
            }
        }
    } else if let Some(player) = world.query::<&Player>().iter(world).next()
        && player.invuln <= 0.0
        && player.pos.distance(at) <= radius + PLAYER_R
    {
        hurt_raw(world, dmg);
    }
    world.resource_mut::<Pops>().bursts.push((at, 0.32));
}

/// Damage over time on the player, and the slow that comes with the poison.
/// Freeze and stun hold both cooldowns: a frozen warrior does not recover
/// while frozen.
pub fn armor_and_burn(world: &mut World) {
    if !world.resource::<RunState>().playing() {
        return;
    }
    let dt = world.resource::<repame_sim::SimTime>().delta_secs;
    let mut damage = 0.0;
    {
        let mut q = world.query::<(&mut Statuses, &mut Player)>();
        let Some((mut statuses, mut player)) = q.iter_mut(world).next() else {
            return;
        };
        statuses.burn_t = (statuses.burn_t - dt).max(0.0);
        statuses.poison_t = (statuses.poison_t - dt).max(0.0);
        statuses.freeze_t = (statuses.freeze_t - dt).max(0.0);
        statuses.stun_t = (statuses.stun_t - dt).max(0.0);
        statuses.shock_t = (statuses.shock_t - dt).max(0.0);
        statuses.weak_t = (statuses.weak_t - dt).max(0.0);
        statuses.tick += dt;
        if statuses.burn_t > 0.0 && statuses.tick >= 1.0 {
            statuses.tick -= 1.0;
            damage += 1.0;
        }
        // Armor trickles back once the room has left you alone.
        if player.armor_delay > 0.0 {
            player.armor_delay = (player.armor_delay - dt).max(0.0);
        } else if (player.armor as f32) < player.max_armor as f32 {
            player.armor =
                (player.armor as f32 + ARMOR_REGEN_RATE * dt).min(player.max_armor as f32) as i32;
        }
    }
    if damage > 0.0 {
        hurt_raw(world, damage);
    }
}

/// The damage model: defense with diminishing returns, then armor, then
/// health. This is why a Warden can stand in a hail of arrows and a Brute
/// cannot.
pub fn hurt_raw(world: &mut World, raw: f32) {
    let shock = world
        .query::<&Statuses>()
        .iter(world)
        .next()
        .map(|statuses| statuses.shock_t > 0.0)
        .unwrap_or(false);
    let died = {
        let mut q = world.query::<&mut Player>();
        let Some(mut player) = q.iter_mut(world).next() else {
            return;
        };
        if player.invuln > 0.0 {
            return;
        }
        let defense = effective_defense(player.defense + buffs::defense(&player));
        let mut dmg = (raw - defense as f32).max(0.0);
        if shock {
            dmg += 2.0;
        }
        // Armor soaks first; the spill goes to health.
        let soaked = (player.armor as f32).min(dmg);
        player.armor -= soaked as i32;
        dmg -= soaked;
        if dmg > 0.0 {
            // Health floors at zero: a run ends at nothing, never below it.
            player.hp = (player.hp - dmg.ceil() as i32).max(0);
        }
        player.invuln = super::state::INVULN;
        player.armor_delay = ARMOR_REGEN_DELAY;
        if buffs::instant_armor(&player) && player.armor == 0 {
            player.armor = (player.max_armor as f32 * 0.5) as i32;
        }
        player.hp <= 0
    };
    queue_sfx(world, SfxCue::Hurt);
    if died {
        queue_sfx(world, SfxCue::Death);
        super::state::end_run(world);
    }
}

/// Defense with the diminishing curve. Every point is worth less than the last
/// and the steps get wider: one point removes one, four removes three, eight
/// removes five, and a hundred still only removes twelve. This is why armor
/// and hearts matter more than a defense stack, and why a boss is a boss.
pub fn effective_defense(raw: i32) -> i32 {
    const THRESHOLDS: [(i32, i32); 12] = [
        (100, 12),
        (71, 11),
        (50, 10),
        (35, 9),
        (24, 8),
        (17, 7),
        (12, 6),
        (8, 5),
        (5, 4),
        (3, 3),
        (2, 2),
        (1, 1),
    ];
    let net = raw.max(0);
    for (needed, reduction) in THRESHOLDS {
        if net >= needed {
            return reduction;
        }
    }
    0
}

/// Contact damage only from a body whose archetype actually hurts by touching
/// (the boars and the bosses). A grunt walking into you is not a hit.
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
    let touching: Vec<(Entity, Vec2, EnemyKind, i32)> = world
        .query::<(Entity, &Enemy)>()
        .iter(world)
        .filter(|(_, enemy)| {
            let contact = def(enemy.kind).contact;
            contact > 0 && enemy.pos.distance(ppos) <= def(enemy.kind).radius + PLAYER_R
        })
        .map(|(entity, enemy)| (entity, enemy.pos, enemy.kind, def(enemy.kind).contact))
        .collect();
    let Some((toucher, epos, _kind, damage)) = touching.first().copied() else {
        return;
    };
    let away = (ppos - epos).normalize_or_zero();
    hurt_raw(world, damage as f32);
    if let Ok(mut entity_ref) = world.get_entity_mut(toucher)
        && let Some(mut enemy) = entity_ref.get_mut::<Enemy>()
    {
        // A real stagger, not a nudge: the toucher has to cross the gap again.
        let gap = def(enemy.kind).radius + PLAYER_R + 90.0;
        enemy.pos = epos + away * gap;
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
}

/// Everything inside a radius, for skills that then apply a status.
pub fn in_radius(world: &mut World, at: Vec2, radius: f32) -> Vec<(Entity, Vec2)> {
    world
        .query::<(Entity, &Enemy)>()
        .iter(world)
        .filter(|(_, enemy)| enemy.pos.distance(at) <= radius + def(enemy.kind).radius)
        .map(|(entity, enemy)| (entity, enemy.pos))
        .collect()
}

/// Lightning that leaps between bodies, chaining and stunning.
pub fn chain_storm(world: &mut World, from: Vec2, links: u8, dmg: f32, status: Option<Status>) {
    let mut targets: Vec<(Vec2, Entity)> = world
        .query::<(Entity, &Enemy)>()
        .iter(world)
        .map(|(entity, enemy)| (enemy.pos, entity))
        .collect();
    let mut cursor = from;
    let mut used: Vec<Entity> = Vec::new();
    for _link in 0..links {
        let best = targets
            .iter()
            .filter(|(_, entity)| !used.contains(entity))
            .min_by(|(a, _), (b, _)| {
                a.distance_squared(cursor)
                    .partial_cmp(&b.distance_squared(cursor))
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .filter(|(pos, _)| pos.distance(cursor) <= 320.0);
        let Some((at, entity)) = best else {
            break;
        };
        used.push(*entity);
        if let Ok(mut entity_ref) = world.get_entity_mut(*entity)
            && let Some(mut e) = entity_ref.get_mut::<Enemy>()
        {
            e.hp -= dmg;
            e.hit_flash = 0.12;
            e.push = (e.pos - cursor).normalize_or_zero() * 200.0;
        }
        if let Some(status) = status {
            enemies::apply_status(world, *entity, status);
        }
        world
            .resource_mut::<Pops>()
            .list
            .push((*at, 0.4, dmg as i32));
        cursor = *at;
    }
    targets.clear();
}

/// The knife: standing in something's face with a gun in hand, the attack
/// button becomes a swipe. It costs nothing, so it is the panic button.
/// A melee weapon's swing. It reaches as far as the weapon says, hits
/// everything inside its arc in front of you, and clears whatever the enemy
/// fired into that arc. That last part is the whole reason to carry a sword:
/// the source lets a swing destroy incoming rounds, so melee is a defensive
/// answer and not just a damage number.
pub fn swing(world: &mut World, pos: Vec2, aim: Vec2, shot: &Shot) {
    let reach = shot.reach;
    let arc = match shot.pattern {
        weapons::Pattern::Swing { arc } => arc,
        _ => 90.0,
    };
    let half = (arc * 0.5) * std::f32::consts::PI / 180.0;
    // A swing covers a cone in front of you, plus everything already touching
    // you: the source lets a blade stop what is already at your face.
    let within =
        |to: Vec2| to.length() < 34.0 || (aim.angle_to(to).abs() <= half && to.dot(aim) > 0.0);

    let hit: Vec<(Entity, Vec2)> = world
        .query::<(Entity, &Enemy)>()
        .iter(world)
        .filter(|(_, enemy)| {
            let to = enemy.pos - pos;
            within(to) && to.length() <= reach + def(enemy.kind).radius
        })
        .map(|(entity, enemy)| (entity, enemy.pos))
        .collect();
    for (i, (entity, epos)) in hit.iter().enumerate() {
        if i > shot.pierce as usize {
            continue;
        }
        if let Ok(mut entity_ref) = world.get_entity_mut(*entity)
            && let Some(mut e) = entity_ref.get_mut::<Enemy>()
        {
            e.hp -= shot.damage;
            e.hit_flash = 0.12;
            e.push = (epos - pos).normalize_or_zero() * shot.knock * 4.0;
        }
        if let Some(status) = shot.status {
            super::enemies::apply_status(world, *entity, status);
        }
        world
            .resource_mut::<Pops>()
            .list
            .push((*epos, super::state::POP_LIFE, shot.damage as i32));
    }

    // The arc clears enemy fire. This is what a sword is for.
    let cleared: Vec<(Entity, Vec2)> = world
        .query::<(Entity, &Bullet)>()
        .iter(world)
        .filter(|(_, b)| !b.friendly && within(b.pos - pos) && (b.pos - pos).length() <= reach)
        .take(24)
        .map(|(entity, b)| (entity, b.pos))
        .collect();
    for (entity, at) in cleared {
        world.resource_mut::<Pops>().bursts.push((at, 0.16));
        world.entity_mut(entity).despawn();
    }

    world
        .resource_mut::<Pops>()
        .bursts
        .push((pos + aim * reach * 0.5, 0.2));
    world
        .resource_mut::<Pops>()
        .swings
        .push((pos, aim, reach, arc));
    queue_sfx(world, SfxCue::Hit);
}

/// The bare-handed swipe: no weapon in your hand, or a gun you cannot swing.
/// Shorter, weaker, and it still clears what is in front of you.
pub fn melee(world: &mut World, pos: Vec2, aim: Vec2) {
    let Some((dmg, reach)) = world
        .query::<&Player>()
        .iter(world)
        .next()
        .map(|p| (p.melee, MELEE_RANGE))
    else {
        return;
    };
    let hit: Vec<(Entity, Vec2)> = world
        .query::<(Entity, &Enemy)>()
        .iter(world)
        .filter(|(_, enemy)| enemy.pos.distance(pos) <= reach + def(enemy.kind).radius)
        .map(|(entity, enemy)| (entity, enemy.pos))
        .collect();
    for (entity, epos) in hit {
        if let Ok(mut entity_ref) = world.get_entity_mut(entity)
            && let Some(mut e) = entity_ref.get_mut::<Enemy>()
        {
            e.hp -= dmg;
            e.hit_flash = 0.1;
            e.push = (epos - pos).normalize_or_zero() * 260.0;
        }
    }
    let cleared: Vec<Entity> = world
        .query::<(Entity, &Bullet)>()
        .iter(world)
        .filter(|(_, b)| !b.friendly && (b.pos - pos).length() <= reach + 24.0)
        .map(|(entity, _)| entity)
        .collect();
    for entity in cleared {
        world.entity_mut(entity).despawn();
    }
    world
        .resource_mut::<Pops>()
        .bursts
        .push((pos + aim * reach * 0.5, 0.2));
    queue_sfx(world, SfxCue::Hit);
}

pub fn melee_target_in_reach(world: &mut World, pos: Vec2) -> bool {
    world
        .query::<&Enemy>()
        .iter(world)
        .any(|enemy| enemy.pos.distance(pos) <= MELEE_RANGE + def(enemy.kind).radius)
}

/// Coins, energy orbs, weapons and potions on the floor, the chest that holds
/// the room's reward, and the shrine that spends what you earned.
pub fn pickups(world: &mut World) {
    if !world.resource::<RunState>().playing() {
        return;
    }
    let Some(ppos) = world.query::<&Player>().iter(world).next().map(|p| p.pos) else {
        return;
    };

    // The chest: walk into it and it opens.
    let chests: Vec<(Entity, Vec2, bool)> = world
        .query::<(Entity, &Chest)>()
        .iter(world)
        .map(|(entity, chest)| (entity, chest.pos, chest.opened))
        .collect();
    for (entity, at, opened) in chests {
        if opened {
            continue;
        }
        if at.distance(ppos) > 40.0 {
            continue;
        }
        if let Ok(mut entity_ref) = world.get_entity_mut(entity)
            && let Some(mut chest) = entity_ref.get_mut::<Chest>()
        {
            chest.opened = true;
        }
        let mut rng = super::rng::Rng::new((at.x * 13.0) as u64 ^ at.y as u64 ^ 0xC4E57);
        super::rooms::open_chest(world, at, &mut rng);
        queue_sfx(world, SfxCue::Chest);
    }

    // The shrine: the same essence your guns burn buys what guns cannot. Pay
    // the price and the offer is yours; the pool does not care which mouth it
    // left through, which is the whole point of there being one pool.
    let shrines: Vec<(Entity, Vec2, super::state::ShrineOffer, i32, f32)> = world
        .query::<(Entity, &Shrine)>()
        .iter(world)
        .map(|(entity, shrine)| {
            (
                entity,
                shrine.pos,
                shrine.offer,
                super::state::ShrineOffer::cost(world.resource::<RunState>().floor),
                shrine.cooldown,
            )
        })
        .collect();
    for (entity, at, offer, price, cooldown) in shrines {
        if cooldown > 0.0 || at.distance(ppos) > 46.0 {
            continue;
        }
        if world.resource::<RunState>().essence < price {
            continue;
        }
        world.resource_mut::<RunState>().essence -= price;
        {
            let mut q = world.query::<&mut Player>();
            if let Some(mut player) = q.iter_mut(world).next() {
                match offer {
                    super::state::ShrineOffer::Pool => {
                        player.essence_bonus += 30.0;
                        player.essence = (player.essence + 30.0).min(player.essence_max());
                    }
                    super::state::ShrineOffer::Heart => {
                        player.max_hp += 1;
                        player.hp += 1;
                    }
                    super::state::ShrineOffer::Armor => {
                        player.max_armor += 2;
                        player.armor += 2;
                    }
                    super::state::ShrineOffer::Blessing => {
                        super::buffs::offer_one(world);
                    }
                }
            }
        }
        if let Ok(mut entity_ref) = world.get_entity_mut(entity)
            && let Some(mut shrine) = entity_ref.get_mut::<Shrine>()
        {
            shrine.cooldown = 0.8;
        }
        world
            .resource_mut::<Pops>()
            .list
            .push((at, super::state::POP_LIFE, -price));
        queue_sfx(world, SfxCue::Chest);
    }
    let dt = world.resource::<repame_sim::SimTime>().delta_secs;
    for entity in world
        .query_filtered::<Entity, With<Shrine>>()
        .iter(world)
        .collect::<Vec<_>>()
    {
        if let Ok(mut entity_ref) = world.get_entity_mut(entity)
            && let Some(mut shrine) = entity_ref.get_mut::<Shrine>()
        {
            shrine.cooldown = (shrine.cooldown - dt).max(0.0);
        }
    }

    let near: Vec<(Entity, Vec2, Pickup)> = world
        .query::<(Entity, &Drop)>()
        .iter(world)
        .filter(|(_, drop)| drop.pos.distance(ppos) <= 38.0)
        .map(|(entity, drop)| (entity, drop.pos, drop.pickup))
        .collect();
    for (entity, at, pickup) in near {
        world.entity_mut(entity).despawn();
        match pickup {
            // One pool. What is on the floor and what is in your hands are the
            // same resource, so there is only one thing a pickup can do.
            Pickup::Essence { amount } => {
                let mut q = world.query::<&mut Player>();
                if let Some(mut player) = q.iter_mut(world).next() {
                    let room = player.essence_max();
                    player.essence = (player.essence + amount as f32).min(room);
                }
                world
                    .resource_mut::<Pops>()
                    .list
                    .push((at, super::state::POP_LIFE * 0.5, amount));
                queue_sfx(world, SfxCue::Pickup);
            }
            Pickup::Weapon(slot) => {
                weapons::grant(world, slot);
            }
            Pickup::Heart => {
                let mut q = world.query::<&mut Player>();
                if let Some(mut player) = q.iter_mut(world).next() {
                    player.hp = (player.hp + 1).min(player.max_hp);
                    queue_sfx(world, SfxCue::Pickup);
                }
            }
            Pickup::Potion { healing, essence } => {
                let mut q = world.query::<&mut Player>();
                if let Some(mut player) = q.iter_mut(world).next() {
                    player.hp = (player.hp + healing).min(player.max_hp);
                    player.essence = (player.essence + essence as f32).min(player.essence_max());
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
    let mut input = *world.resource::<super::state::InputState>();
    let blocks = world.resource::<Arena>().blocks.clone();
    let Some(entity) = super::state::player_entity(world) else {
        return;
    };
    let (pos, dash_t, dash_cd, dash_dir, speed_mult, wake) = {
        let player = world.get::<Player>(entity).expect("player");
        (
            player.pos,
            player.dash_t,
            player.dash_cd,
            player.dash_dir,
            buffs::move_mult(player),
            super::heroes::dash_wake(player.character),
        )
    };
    if input.auto_aim && input.aim.length_squared() < 0.04 {
        input.aim = auto_aim(world, pos, input.dir);
    }
    let frozen = status::player_held(world);
    let poison_scale = status::player_move_scale(world);

    let mut pos = pos;
    if dash_t > 0.0 {
        pos += dash_dir * super::state::DASH_SPEED * dt;
    } else {
        let speed = super::state::PLAYER_SPEED * speed_mult * poison_scale;
        pos += if input.dir.length() > 1.0 {
            input.dir.normalize_or_zero() * (speed * dt)
        } else {
            input.dir * (speed * dt)
        };
    }
    pos = push_out(pos, PLAYER_R, &blocks);

    let dash_pressed = input.dash && dash_cd <= 0.0 && dash_t <= 0.0 && !frozen;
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

    let melee_ready;
    {
        let mut q = world.query::<&mut Player>();
        let mut player = q.iter_mut(world).next().expect("player");
        player.pos = pos;
        player.dash_t = dash_t;
        player.dash_cd = dash_cd;
        player.dash_dir = dash_dir;
        player.invuln = (player.invuln - dt).max(0.0);
        melee_ready = player.melee_cd <= 0.0 && !frozen;
    }
    if input.swap {
        weapons::swap(world);
    }
    if dash_pressed {
        if wake {
            shockwave(world, pos, 70.0, 7.0, 240.0);
        }
        queue_sfx(world, SfxCue::Dash);
    }
    if input.firing && !frozen {
        let held = world
            .query::<&Player>()
            .iter(world)
            .next()
            .map(|p| p.weapon().id)
            .unwrap_or(super::weapons::WeaponId::Magpin);
        if weapons::is_melee(held) {
            // A melee weapon is the attack button. It swings, and it clears
            // whatever is in the arc rather than trading with it.
            if melee_ready {
                {
                    let mut q = world.query::<&mut Player>();
                    if let Some(mut player) = q.iter_mut(world).next() {
                        player.melee_cd = weapons::loadout(&player, player.weapon()).period;
                    }
                }
                let mut rng =
                    super::rng::Rng::new(0x5EED ^ world.resource::<RunState>().kills as u64);
                weapons::fire(world, pos, input.aim.normalize_or_zero(), &mut rng);
            }
        } else if melee_ready && melee_target_in_reach(world, pos) {
            // The attack button becomes a knife when something is in your face.
            let mut q = world.query::<&mut Player>();
            if let Some(mut player) = q.iter_mut(world).next() {
                player.melee_cd = super::state::MELEE_COOLDOWN;
            }
            melee(world, pos, input.aim.normalize_or_zero());
        } else if input.aim.length_squared() > 0.04 {
            let mut rng = super::rng::Rng::new(0x5EED ^ world.resource::<RunState>().kills as u64);
            weapons::fire(world, pos, input.aim.normalize_or_zero(), &mut rng);
        }
    }
    // A drawn bow keeps drawing while the button is held.
    let charging = world
        .query::<&Player>()
        .iter(world)
        .next()
        .map(|p| matches!(p.weapon().spec().pattern, super::weapons::Pattern::Charge))
        .unwrap_or(false);
    if charging {
        let mut q = world.query::<&mut Player>();
        if let Some(mut player) = q.iter_mut(world).next() {
            player.charge_t = (player.charge_t + dt).min(1.2);
        }
    }
    world.resource_mut::<super::state::InputState>().dash = false;
    world.resource_mut::<super::state::InputState>().swap = false;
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

/// The lines a telegraphing archer is drawing, from its bow to the player. The
/// archer is the enemy whose warning has to be a line, not a ring, because the
/// thing you are dodging is the shot that comes down that line.
pub fn telegraph_lines(world: &mut World) -> Vec<(Vec2, Vec2)> {
    let Some(player) = world.query::<&Player>().iter(world).next().map(|p| p.pos) else {
        return Vec::new();
    };
    world
        .query::<&Enemy>()
        .iter(world)
        .filter(|enemy| enemy.kind == EnemyKind::EliteArcher && enemy.teleg > 0.0)
        .map(|enemy| (enemy.pos, player))
        .collect()
}

/// The body auto-aim would pick, so the view can ring it.
pub fn auto_aim_target(world: &mut World, from: Vec2, hint: Vec2) -> Option<Vec2> {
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
            best = Some((dist, enemy.pos));
        }
    }
    best.map(|(_, pos)| pos)
}
