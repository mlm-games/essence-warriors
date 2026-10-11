//! Weapons: one table per gun, energy instead of ammo, and a roll of tier and
//! properties on every weapon that drops. Energy is the ammunition: the pool
//! drains while firing and refills when the trigger is loose, so a run never
//! dies to an empty magazine and never becomes a held button.

use bevy_ecs::prelude::*;
use glam::Vec2;
use serde::{Deserialize, Serialize};

use super::buffs;
use super::enemies::Enemy;
use super::heroes;
use super::rng::Rng;
use super::state::{Bullet, POP_LIFE, Player, Pops, RunState, SfxCue, queue_sfx};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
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

    pub fn blurb(self) -> &'static str {
        match self {
            Self::Sparks => "Fast single shot. Cheap, never dry.",
            Self::Thistle => "Five-shot cone at close range.",
            Self::Lance => "Hard beam, punches through three.",
            Self::ArcRod => "Lightning that chains between bodies.",
            Self::Mortar => "Lobbed shell, big splash.",
        }
    }
}

pub fn from_index(index: u8) -> Option<WeaponId> {
    ALL.get(index as usize).copied()
}

/// Rarity. A tier scales damage and size only, never behaviour, so a rare
/// Lance still plays like a Lance.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tier {
    Common,
    Rare,
    Epic,
}

impl Tier {
    pub fn name(self) -> &'static str {
        match self {
            Self::Common => "COMMON",
            Self::Rare => "RARE",
            Self::Epic => "EPIC",
        }
    }

    pub fn damage(self) -> f32 {
        match self {
            Self::Common => 1.0,
            Self::Rare => 1.45,
            Self::Epic => 2.0,
        }
    }

    pub fn size(self) -> f32 {
        match self {
            Self::Common => 1.0,
            Self::Rare => 1.18,
            Self::Epic => 1.36,
        }
    }

    /// The chance a rolled weapon lands at this rarity, given the tier.
    pub fn weight(self) -> f32 {
        match self {
            Self::Common => 0.62,
            Self::Rare => 0.29,
            Self::Epic => 0.09,
        }
    }
}

/// Weapon properties: the modifiers a dropped gun carries. Two at a time.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Prop {
    Pierce,
    Rapid,
    Heavy,
    Split,
    Blaze,
    Venom,
    Greedy,
}

pub const PROPS: [Prop; 7] = [
    Prop::Pierce,
    Prop::Rapid,
    Prop::Heavy,
    Prop::Split,
    Prop::Blaze,
    Prop::Venom,
    Prop::Greedy,
];

impl Prop {
    pub fn name(self) -> &'static str {
        match self {
            Self::Pierce => "PIERCE",
            Self::Rapid => "RAPID",
            Self::Heavy => "HEAVY",
            Self::Split => "SPLIT",
            Self::Blaze => "BLAZE",
            Self::Venom => "VENOM",
            Self::Greedy => "GREEDY",
        }
    }

    pub fn blurb(self) -> &'static str {
        match self {
            Self::Pierce => "+1 pierce",
            Self::Rapid => "-20% fire period",
            Self::Heavy => "+50% damage, bigger and slower",
            Self::Split => "+2 shots, -20% damage each",
            Self::Blaze => "Shots set the target alight",
            Self::Venom => "Shots slow what they hit",
            Self::Greedy => "+35% essence",
        }
    }
}

/// How many shots a weapon must be carried through before the forge takes it.
pub const FORGE_USES: u32 = 8;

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
        period: 0.5,
        energy_max: 100.0,
        energy_cost: 16.0,
        regen: 27.0,
        damage: 5.0,
        speed: 700.0,
        life: 0.55,
        pellets: 5,
        spread: 0.3,
        pierce: 0,
        radius: 4.0,
        aoe: 0.0,
        chain: 0,
    },
    WeaponDef {
        id: WeaponId::Lance,
        period: 0.24,
        energy_max: 70.0,
        energy_cost: 8.0,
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

pub fn has_prop(props: &[Option<Prop>; 2], prop: Prop) -> bool {
    props.contains(&Some(prop))
}

/// Roll a weapon drop: a rarity from the weights, then up to two properties.
pub fn roll(rng: &mut Rng, not: WeaponId) -> (WeaponId, Tier, [Option<Prop>; 2]) {
    let roll = rng.randf();
    let tier = if roll < Tier::Rare.weight() {
        Tier::Rare
    } else if roll < Tier::Rare.weight() + Tier::Epic.weight() {
        Tier::Epic
    } else {
        Tier::Common
    };
    let pool: Vec<WeaponId> = ALL.iter().copied().filter(|id| *id != not).collect();
    let id = pool[(rng.randf() * pool.len() as f32) as usize % pool.len()];
    let count = if tier == Tier::Common && rng.randf() < 0.45 {
        1
    } else {
        2
    };
    let mut props = [None, None];
    let mut bag: Vec<Prop> = PROPS.to_vec();
    for slot in props.iter_mut().take(count) {
        if bag.is_empty() {
            break;
        }
        let index = (rng.randf() * bag.len() as f32) as usize % bag.len();
        *slot = Some(bag.remove(index));
    }
    (id, tier, props)
}

/// Pick up a weapon: the run keeps it until death or another drop.
pub fn grant(world: &mut World, id: WeaponId, tier: Tier, props: [Option<Prop>; 2]) {
    let changed = {
        let mut q = world.query::<&mut Player>();
        let Some(mut player) = q.iter_mut(world).next() else {
            return;
        };
        let changed = player.weapon != id || player.tier != tier || player.props != props;
        player.weapon = id;
        player.tier = tier;
        player.props = props;
        player.energy = def(id).energy_max;
        player.fire_cd = 0.0;
        changed
    };
    if changed {
        queue_sfx(world, SfxCue::Pickup);
    }
}

/// Every number a shot needs, folded from the gun, its tier, its properties,
/// the warrior's passive and the buffs in the slots.
pub struct Shot {
    pub damage: f32,
    pub radius: f32,
    pub aoe: f32,
    pub pierce: u8,
    pub pellets: u8,
    pub spread: f32,
    pub period: f32,
    pub speed: f32,
    pub life: f32,
    pub burn: f32,
    pub slow: f32,
    pub knock: f32,
}

/// The loadout the player is actually holding.
pub fn loadout(player: &Player) -> Shot {
    let spec = def(player.weapon);
    let props = player.props;
    let heavy = has_prop(&props, Prop::Heavy);
    let split = has_prop(&props, Prop::Split);
    let damage = spec.damage
        * player.tier.damage()
        * buffs::damage_mult(player)
        * if heavy { 1.5 } else { 1.0 }
        * if split { 0.8 } else { 1.0 };
    let pellets = spec.pellets + if split { 2 } else { 0 } + buffs::pellet_bonus(player);
    Shot {
        damage,
        radius: spec.radius * player.tier.size() * if heavy { 1.3 } else { 1.0 },
        aoe: spec.aoe + heroes::scorch(player.character),
        pierce: (spec.pierce as i32
            + heroes::pierce_bonus(player.character)
            + if has_prop(&props, Prop::Pierce) { 1 } else { 0 }
            + buffs::pierce_bonus(player))
        .max(0) as u8,
        pellets,
        spread: if spec.spread > 0.0 || split {
            if split { 0.28 } else { spec.spread }
        } else {
            0.0
        },
        period: spec.period
            * if has_prop(&props, Prop::Rapid) {
                0.8
            } else {
                1.0
            }
            * heroes::period_scale(player.character)
            * buffs::period_mult(player)
            * if player.overdrive_t > 0.0 { 0.5 } else { 1.0 },
        speed: spec.speed * if heavy { 0.9 } else { 1.0 },
        life: spec.life,
        burn: if has_prop(&props, Prop::Blaze) {
            7.0
        } else {
            0.0
        },
        slow: if has_prop(&props, Prop::Venom) {
            1.0
        } else {
            0.0
        },
        knock: if heavy { 130.0 } else { 60.0 },
    }
}

pub fn essence_mult(player: &Player) -> f32 {
    buffs::essence_mult(player)
        * if has_prop(&player.props, Prop::Greedy) {
            1.35
        } else {
            1.0
        }
}

/// Fire the held weapon along `aim`. Returns whether a shot left the barrel.
pub fn fire(world: &mut World, pos: Vec2, aim: Vec2, rng: &mut Rng) -> bool {
    let (shot, chain, weapon) = {
        let mut q = world.query::<&mut Player>();
        let Some(mut player) = q.iter_mut(world).next() else {
            return false;
        };
        let shot = loadout(&player);
        let chain = def(player.weapon).chain;
        if player.fire_cd > 0.0 || player.energy < def(player.weapon).energy_cost {
            return false;
        }
        player.fire_cd = shot.period;
        player.energy -= def(player.weapon).energy_cost;
        (shot, chain, player.weapon)
    };
    world.resource_mut::<RunState>().used[weapon as usize] += 1;
    if chain > 0 {
        chain_lightning(world, pos, &shot, chain);
    } else {
        for _ in 0..shot.pellets {
            let jitter = if shot.pellets > 1 {
                rng.range(-shot.spread, shot.spread)
            } else {
                0.0
            };
            let dir = rotate(aim, jitter);
            world.spawn(
                Bullet::shot(
                    pos + dir * 18.0,
                    dir * shot.speed,
                    shot.life,
                    shot.damage,
                    shot.radius,
                    true,
                )
                .pierce(shot.pierce)
                .aoe(shot.aoe)
                .element(shot.burn, shot.slow)
                .knock(shot.knock),
            );
        }
    }
    queue_sfx(world, SfxCue::Shoot);
    true
}

fn chain_lightning(world: &mut World, from: Vec2, shot: &Shot, links: u8) {
    let mut targets: Vec<(Vec2, Entity)> = world
        .query::<(Entity, &Enemy)>()
        .iter(world)
        .map(|(entity, enemy)| (enemy.pos, entity))
        .collect();
    let mut cursor = from;
    let mut used: Vec<Entity> = Vec::new();
    for link in 0..links {
        let reach = if link == 0 { 280.0 } else { 190.0 };
        let best = targets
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
            e.hp -= shot.damage * (1.0 - 0.15 * link as f32);
            e.hit_flash = 0.12;
            e.push = (e.pos - cursor).normalize_or_zero() * 180.0;
        }
        world
            .resource_mut::<Pops>()
            .list
            .push((*at, POP_LIFE, shot.damage as i32));
        cursor = *at;
    }
    targets.clear();
}

fn rotate(dir: Vec2, radians: f32) -> Vec2 {
    let (sin, cos) = radians.sin_cos();
    Vec2::new(dir.x * cos - dir.y * sin, dir.x * sin + dir.y * cos)
}

/// Energy refills while the weapon is not firing, and the fire cooldown runs
/// down whether or not the trigger is held.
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
