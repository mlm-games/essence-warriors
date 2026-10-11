//! Weapons: one data table, energy instead of ammo. Energy drains while
//! firing and refills on its own, so a run never dies to an empty magazine
//! and never turns into a fire button held down.

use bevy_ecs::prelude::*;
use glam::Vec2;

use super::enemies::Enemy;
use super::rng::Rng;
use super::state::{Bullet, POP_LIFE, Player, Pops, RunState, SfxCue, queue_sfx};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum WeaponId {
    Sparks,
    Thistle,
    Lance,
    ArcRod,
    Mortar,
}

pub const ALL: [WeaponId; 5] = [
    WeaponId::Sparks,
    WeaponId::Thistle,
    WeaponId::Lance,
    WeaponId::ArcRod,
    WeaponId::Mortar,
];

impl WeaponId {
    pub fn name(self) -> &'static str {
        match self {
            Self::Sparks => "SPARKS",
            Self::Thistle => "THISTLE",
            Self::Lance => "LANCE",
            Self::ArcRod => "ARC ROD",
            Self::Mortar => "MORTAR",
        }
    }
}

/// Energy is the ammunition: the pool drains while the trigger is held and
/// refills while it is not, so a weapon is a sustained-fire budget rather
/// than a magazine to manage. `regen` sits below the sustained drain rate on
/// purpose: holding the trigger empties the pool in about ten seconds, and
/// standing still refills it in a few.
pub struct WeaponDef {
    pub id: WeaponId,
    pub period: f32,
    pub energy_max: f32,
    pub energy_cost: f32,
    pub regen: f32,
    pub damage: f32,
    pub speed: f32,
    pub life: f32,
    pub pellets: u8,
    pub spread: f32,
    pub pierce: u8,
    pub radius: f32,
    pub aoe: f32,
    /// Links of the chain weapon; zero fires a bullet.
    pub chain: u8,
}

pub const DEFS: [WeaponDef; 5] = [
    WeaponDef {
        id: WeaponId::Sparks,
        period: 0.11,
        energy_max: 100.0,
        energy_cost: 4.0,
        regen: 30.0,
        damage: 7.0,
        speed: 780.0,
        life: 0.9,
        pellets: 1,
        spread: 0.0,
        pierce: 0,
        radius: 5.0,
        aoe: 0.0,
        chain: 0,
    },
    WeaponDef {
        id: WeaponId::Thistle,
        period: 0.55,
        energy_max: 100.0,
        energy_cost: 18.0,
        regen: 26.0,
        damage: 5.0,
        speed: 700.0,
        life: 0.55,
        pellets: 5,
        spread: 0.30,
        pierce: 0,
        radius: 4.0,
        aoe: 0.0,
        chain: 0,
    },
    WeaponDef {
        id: WeaponId::Lance,
        period: 0.22,
        energy_max: 70.0,
        energy_cost: 7.0,
        regen: 28.0,
        damage: 9.0,
        speed: 1150.0,
        life: 1.0,
        pellets: 1,
        spread: 0.0,
        pierce: 2,
        radius: 5.0,
        aoe: 0.0,
        chain: 0,
    },
    WeaponDef {
        id: WeaponId::ArcRod,
        period: 0.7,
        energy_max: 80.0,
        energy_cost: 24.0,
        regen: 22.0,
        damage: 11.0,
        speed: 0.0,
        life: 0.0,
        pellets: 0,
        spread: 0.0,
        pierce: 0,
        radius: 0.0,
        aoe: 0.0,
        chain: 3,
    },
    WeaponDef {
        id: WeaponId::Mortar,
        period: 0.8,
        energy_max: 60.0,
        energy_cost: 22.0,
        regen: 20.0,
        damage: 14.0,
        speed: 460.0,
        life: 1.2,
        pellets: 1,
        spread: 0.0,
        pierce: 0,
        radius: 8.0,
        aoe: 92.0,
        chain: 0,
    },
];

pub fn def(id: WeaponId) -> &'static WeaponDef {
    &DEFS[id as usize]
}

/// Pick up a weapon: the run keeps it until death or another pickup.
pub fn grant(world: &mut World, id: WeaponId) {
    let mut q = world.query::<&mut Player>();
    let Some(mut player) = q.iter_mut(world).next() else {
        return;
    };
    if player.weapon == id {
        player.energy = def(id).energy_max;
        return;
    }
    player.weapon = id;
    player.energy = def(id).energy_max;
    player.fire_cd = 0.0;
    queue_sfx(world, SfxCue::Pickup);
}

/// Fire the held weapon along `aim`. Returns whether a shot left the barrel.
pub fn fire(world: &mut World, pos: Vec2, aim: Vec2, rng: &mut Rng) -> bool {
    let spec = {
        let mut q = world.query::<&mut Player>();
        let Some(mut player) = q.iter_mut(world).next() else {
            return false;
        };
        if player.fire_cd > 0.0 || player.energy < def(player.weapon).energy_cost {
            return false;
        }
        player.fire_cd = def(player.weapon).period;
        player.energy -= def(player.weapon).energy_cost;
        def(player.weapon)
    };
    if spec.chain > 0 {
        chain_lightning(world, pos, spec);
    } else {
        for i in 0..spec.pellets {
            let jitter = if spec.pellets > 1 {
                rng.range(-spec.spread, spec.spread)
            } else {
                0.0
            };
            let dir = rotate(aim, jitter);
            world.spawn(Bullet::new(
                pos + dir * 18.0,
                dir * spec.speed,
                spec.life,
                spec.damage,
                spec.pierce,
                spec.radius,
                spec.aoe,
                true,
            ));
            let _ = i;
        }
    }
    queue_sfx(world, SfxCue::Shoot);
    true
}

fn chain_lightning(world: &mut World, from: Vec2, spec: &'static WeaponDef) {
    let mut links: Vec<(Vec2, Entity)> = world
        .query::<(Entity, &Enemy)>()
        .iter(world)
        .map(|(entity, enemy)| (enemy.pos, entity))
        .collect();
    let mut cursor = from;
    let mut used: Vec<Entity> = Vec::new();
    for link in 0..spec.chain {
        let reach = if link == 0 { 280.0 } else { 190.0 };
        let best = links
            .iter()
            .filter(|(_, entity)| !used.contains(entity))
            .min_by(|(a, _), (b, _)| {
                a.distance_squared(cursor)
                    .partial_cmp(&b.distance_squared(cursor))
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .filter(|(pos, _)| pos.distance(cursor) <= reach);
        let Some((at, entity)) = best else {
            break;
        };
        used.push(*entity);
        if let Ok(mut entity_ref) = world.get_entity_mut(*entity)
            && let Some(mut e) = entity_ref.get_mut::<Enemy>()
        {
            e.hp -= spec.damage * (1.0 - 0.15 * link as f32);
            e.hit_flash = 0.12;
        }
        world
            .resource_mut::<Pops>()
            .list
            .push((*at, POP_LIFE, spec.damage as i32));
        cursor = *at;
    }
    links.clear();
}

fn rotate(dir: Vec2, radians: f32) -> Vec2 {
    let (sin, cos) = radians.sin_cos();
    Vec2::new(dir.x * cos - dir.y * sin, dir.x * sin + dir.y * cos)
}

/// Energy refills while the weapon is not firing.
pub fn energy_system(world: &mut World) {
    if !world.resource::<RunState>().playing() {
        return;
    }
    let dt = world.resource::<repame_sim::SimTime>().delta_secs;
    let mut q = world.query::<&mut Player>();
    for mut player in q.iter_mut(world) {
        let spec = def(player.weapon);
        player.energy = (player.energy + spec.regen * dt).min(spec.energy_max);
        player.fire_cd = (player.fire_cd - dt).max(0.0);
    }
}
