//! Weapons: one table per gun, with the four numbers that matter (damage,
//! energy cost, inaccuracy cone, crit chance) plus the shapes a gun makes.
//! Energy is ammunition and never comes back on its own, so a gun is a
//! spending decision made per room rather than a button held down.

use bevy_ecs::prelude::*;
use glam::Vec2;
use serde::{Deserialize, Serialize};

use super::buffs;
use super::enemies::Enemy;
use super::heroes;
use super::rng::Rng;
use super::state::{Bullet, POP_LIFE, Player, Pops, RunState, SfxCue, WeaponSlot, queue_sfx};
use super::status::Status;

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
            Self::Sparks => "The bad pistol. Two damage, one energy, twice a second.",
            Self::Thistle => "Five pellets in a cone. Wide, close, brutal.",
            Self::Lance => "A rail of light that punches through three bodies.",
            Self::ArcRod => "Lightning that leaps between what is standing close.",
            Self::Mortar => "A lobbed shell. Big splash, slow to swing.",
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
    Uncommon,
    Rare,
    VeryRare,
    Epic,
}

pub const TIERS: [Tier; 5] = [
    Tier::Common,
    Tier::Uncommon,
    Tier::Rare,
    Tier::VeryRare,
    Tier::Epic,
];

impl Tier {
    pub fn name(self) -> &'static str {
        match self {
            Self::Common => "COMMON",
            Self::Uncommon => "UNCOMMON",
            Self::Rare => "RARE",
            Self::VeryRare => "VERY RARE",
            Self::Epic => "EPIC",
        }
    }

    pub fn damage(self) -> f32 {
        match self {
            Self::Common => 1.0,
            Self::Uncommon => 1.2,
            Self::Rare => 1.45,
            Self::VeryRare => 1.7,
            Self::Epic => 2.0,
        }
    }

    pub fn size(self) -> f32 {
        match self {
            Self::Common => 1.0,
            Self::Uncommon => 1.1,
            Self::Rare => 1.2,
            Self::VeryRare => 1.3,
            Self::Epic => 1.42,
        }
    }

    /// The chance a rolled weapon lands at this rarity.
    pub fn weight(self) -> f32 {
        match self {
            Self::Common => 0.34,
            Self::Uncommon => 0.28,
            Self::Rare => 0.22,
            Self::VeryRare => 0.12,
            Self::Epic => 0.04,
        }
    }

    /// How many times the weapon has to be picked up before the forge takes
    /// it. Higher rarities are harder to earn, exactly as they should be.
    pub fn forge_picks(self) -> u32 {
        match self {
            Self::Common => 2,
            Self::Uncommon => 3,
            Self::Rare => 4,
            Self::VeryRare => 6,
            Self::Epic => 6,
        }
    }
}

/// The one attachment a weapon can carry. Equipping a second pops the first
/// onto the floor.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Prop {
    /// More damage.
    Cell,
    /// Cheaper shots.
    Reactor,
    /// One more round per pull.
    Clip,
    /// Narrower cone.
    Scope,
    /// Faster.
    Grip,
    /// Crits punch through.
    Spike,
    /// Shots burn.
    Ember,
    /// Shots freeze.
    Frost,
    /// Shots poison.
    Venom,
}

pub const PROPS: [Prop; 9] = [
    Prop::Cell,
    Prop::Reactor,
    Prop::Clip,
    Prop::Scope,
    Prop::Grip,
    Prop::Spike,
    Prop::Ember,
    Prop::Frost,
    Prop::Venom,
];

impl Prop {
    pub fn name(self) -> &'static str {
        match self {
            Self::Cell => "ENERGY CELL",
            Self::Reactor => "MINI REACTOR",
            Self::Clip => "AMMO POUCH",
            Self::Scope => "SCOPE",
            Self::Grip => "PITCHER GLOVE",
            Self::Spike => "SKULL CRACKER",
            Self::Ember => "LAVA STONE",
            Self::Frost => "FROST STONE",
            Self::Venom => "POISON STONE",
        }
    }

    pub fn blurb(self) -> &'static str {
        match self {
            Self::Cell => "+3 damage",
            Self::Reactor => "-2 energy per shot",
            Self::Clip => "+1 projectile",
            Self::Scope => "-8 degrees of spread",
            Self::Grip => "+20% attack speed",
            Self::Spike => "Crits pierce",
            Self::Ember => "Shots burn",
            Self::Frost => "Shots freeze",
            Self::Venom => "Shots poison",
        }
    }
}

pub struct WeaponDef {
    pub id: WeaponId,
    /// Rounds per second.
    pub rps: f32,
    pub damage: f32,
    pub energy: f32,
    /// Half the cone the rounds scatter into, in radians.
    pub spread: f32,
    pub crit: f32,
    pub speed: f32,
    pub life: f32,
    pub pellets: u8,
    pub pierce: u8,
    pub radius: f32,
    pub aoe: f32,
    /// Links of the chain weapon; zero fires a round.
    pub chain: u8,
}

pub const DEFS: [WeaponDef; 5] = [
    WeaponDef {
        id: WeaponId::Sparks,
        rps: 2.4,
        damage: 5.0,
        energy: 4.0,
        spread: 0.02,
        crit: 0.12,
        speed: 820.0,
        life: 0.9,
        pellets: 1,
        pierce: 0,
        radius: 5.0,
        aoe: 0.0,
        chain: 0,
    },
    WeaponDef {
        id: WeaponId::Thistle,
        rps: 1.1,
        damage: 4.0,
        energy: 12.0,
        spread: 0.35,
        crit: 0.05,
        speed: 720.0,
        life: 0.5,
        pellets: 5,
        pierce: 0,
        radius: 4.0,
        aoe: 0.0,
        chain: 0,
    },
    WeaponDef {
        id: WeaponId::Lance,
        rps: 1.0,
        damage: 11.0,
        energy: 16.0,
        spread: 0.0,
        crit: 0.25,
        speed: 1250.0,
        life: 1.0,
        pellets: 1,
        pierce: 2,
        radius: 6.0,
        aoe: 0.0,
        chain: 0,
    },
    WeaponDef {
        id: WeaponId::ArcRod,
        rps: 0.8,
        damage: 13.0,
        energy: 26.0,
        spread: 0.0,
        crit: 0.1,
        speed: 0.0,
        life: 0.0,
        pellets: 0,
        pierce: 0,
        radius: 0.0,
        aoe: 0.0,
        chain: 3,
    },
    WeaponDef {
        id: WeaponId::Mortar,
        rps: 0.6,
        damage: 20.0,
        energy: 30.0,
        spread: 0.03,
        crit: 0.0,
        speed: 520.0,
        life: 1.1,
        pellets: 1,
        pierce: 0,
        radius: 9.0,
        aoe: 96.0,
        chain: 0,
    },
];

pub fn def(id: WeaponId) -> &'static WeaponDef {
    &DEFS[id as usize]
}

/// Every number a shot needs, folded from the gun, its tier, its attachment,
/// the warrior's passive and the buffs in the slots.
pub struct Shot {
    pub damage: f32,
    pub radius: f32,
    pub aoe: f32,
    pub pierce: u8,
    pub pellets: u8,
    pub spread: f32,
    pub period: f32,
    pub energy: f32,
    pub speed: f32,
    pub life: f32,
    pub crit: f32,
    pub status: Option<Status>,
    pub burn: f32,
    pub slow: f32,
    pub knock: f32,
    pub crit_pierces: bool,
    pub cascade: bool,
    pub heal_on_crit: bool,
}

/// The loadout the player is actually holding.
pub fn loadout(player: &Player, slot: WeaponSlot) -> Shot {
    let spec = def(slot.id);
    let prop = slot.prop;
    let energy = (spec.energy
        - if prop == Some(Prop::Reactor) {
            2.0
        } else {
            0.0
        })
    .max(1.0);
    Shot {
        damage: spec.damage
            * slot.tier.damage()
            * buffs::damage_mult(player)
            * if prop == Some(Prop::Cell) { 1.6 } else { 1.0 },
        radius: spec.radius * slot.tier.size(),
        aoe: spec.aoe + heroes::scorch(player.character),
        pierce: (spec.pierce as i32
            + heroes::pierce_bonus(player.character)
            + buffs::pierce_bonus(player))
        .max(0) as u8,
        pellets: spec.pellets + buffs::pellet_bonus(player) + u8::from(prop == Some(Prop::Clip)),
        spread: (spec.spread - if prop == Some(Prop::Scope) { 0.14 } else { 0.0 }).max(0.0),
        period: (1.0 / spec.rps)
            * heroes::period_scale(player.character)
            * buffs::period_mult(player)
            * if prop == Some(Prop::Grip) { 0.82 } else { 1.0 }
            * if player.overdrive_t > 0.0 { 0.5 } else { 1.0 },
        energy,
        speed: spec.speed,
        life: spec.life,
        crit: spec.crit
            + player.crit
            + heroes::crit_bonus(player.character)
            + buffs::crit_bonus(player),
        status: buffs::element(player).or(match prop {
            Some(Prop::Ember) => Some(Status::Burn),
            Some(Prop::Frost) => Some(Status::Freeze),
            Some(Prop::Venom) => Some(Status::Poison),
            _ => None,
        }),
        burn: 0.0,
        slow: 0.0,
        knock: 70.0,
        crit_pierces: prop == Some(Prop::Spike) || buffs::crit_pierces(player),
        cascade: buffs::cascade(player),
        heal_on_crit: buffs::heal_on_crit(player),
    }
}

/// Roll a weapon drop: a rarity from the weights, then maybe an attachment.
pub fn roll(rng: &mut Rng, not: WeaponId) -> WeaponSlot {
    let roll = rng.randf();
    let mut acc = 0.0;
    let mut tier = Tier::Common;
    for candidate in TIERS {
        acc += candidate.weight();
        if roll < acc {
            tier = candidate;
            break;
        }
    }
    let pool: Vec<WeaponId> = ALL.iter().copied().filter(|id| *id != not).collect();
    let id = pool[(rng.randf() * pool.len() as f32) as usize % pool.len()];
    // Only the good guns come with something attached.
    let rare = matches!(tier, Tier::Rare | Tier::VeryRare | Tier::Epic);
    let prop = if rare && rng.randf() < 0.45 {
        Some(PROPS[(rng.randf() * PROPS.len() as f32) as usize % PROPS.len()])
    } else {
        None
    };
    WeaponSlot { id, tier, prop }
}

/// Put a weapon in hand. A run carries two: the gun in the off hand is pushed
/// to the floor rather than silently destroyed.
pub fn grant(world: &mut World, slot: WeaponSlot) {
    let at = world
        .query::<&Player>()
        .iter(world)
        .next()
        .map(|player| player.pos)
        .unwrap_or(Vec2::ZERO);
    let replaced = {
        let mut q = world.query::<&mut Player>();
        let Some(mut player) = q.iter_mut(world).next() else {
            return;
        };
        if player.weapon().same(&slot) {
            return;
        }
        let off = player.other();
        let old = player.weapons[off];
        let in_hand = player.active;
        player.weapons[in_hand] = slot;
        (old.id != slot.id).then_some(old)
    };
    if let Some(old) = replaced {
        // The gun that was in the off hand goes on the floor, where it can be
        // picked up again: a swap is not a deletion.
        world.spawn(super::state::Drop {
            pos: at + Vec2::new(0.0, 26.0),
            bob: 0.0,
            pickup: super::state::Pickup::Weapon(old),
        });
    }
    world.resource_mut::<RunState>().used[slot.id as usize] += 1;
    queue_sfx(world, SfxCue::Pickup);
}

/// Swap the two guns, keeping the off hand's own state.
pub fn swap(world: &mut World) {
    let mut q = world.query::<&mut Player>();
    let Some(mut player) = q.iter_mut(world).next() else {
        return;
    };
    player.active = player.other();
    player.fire_cd = player.fire_cd.max(0.12);
}

/// Fire the held weapon along `aim`. Returns whether a shot left the barrel.
pub fn fire(world: &mut World, pos: Vec2, aim: Vec2, rng: &mut Rng) -> bool {
    let (shot, chain, weapon) = {
        let mut q = world.query::<&mut Player>();
        let Some(mut player) = q.iter_mut(world).next() else {
            return false;
        };
        let slot = player.weapon();
        let shot = loadout(&player, slot);
        let chain = def(slot.id).chain;
        if player.fire_cd > 0.0 || player.energy < shot.energy {
            return false;
        }
        player.fire_cd = shot.period;
        player.energy -= shot.energy;
        (shot, chain, slot.id)
    };
    world.resource_mut::<RunState>().used[weapon as usize] += 1;
    if chain > 0 {
        chain_lightning(world, pos, &shot, chain);
    } else {
        let crit = rng.randf() < shot.crit;
        for _ in 0..shot.pellets {
            let jitter = if shot.spread > 0.0 {
                rng.range(-shot.spread, shot.spread)
            } else {
                0.0
            };
            let dir = rotate(aim, jitter);
            let damage = if crit { shot.damage * 2.0 } else { shot.damage };
            let pierce = if crit && shot.crit_pierces {
                shot.pierce + 1
            } else {
                shot.pierce
            };
            world.spawn(
                Bullet::shot(
                    pos + dir * 18.0,
                    dir * shot.speed,
                    shot.life,
                    damage,
                    shot.radius,
                    true,
                )
                .pierce(pierce)
                .aoe(shot.aoe)
                .element(shot.burn, shot.slow)
                .status_opt(shot.status)
                .knock(shot.knock),
            );
        }
        if crit && shot.heal_on_crit {
            let mut q = world.query::<&mut Player>();
            if let Some(mut player) = q.iter_mut(world).next() {
                player.hp = (player.hp + 1).min(player.max_hp);
            }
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
        let reach = if link == 0 { 300.0 } else { 190.0 };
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
            e.push = (e.pos - cursor).normalize_or_zero() * 200.0;
        }
        if let Some(status) = shot.status {
            super::enemies::apply_status(world, *entity, status);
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

/// Energy trickles back only if a buff says so. The base character has no
/// regen at all: every point of ammunition is something the room gave you.
pub fn energy_system(world: &mut World) {
    if !world.resource::<RunState>().playing() {
        return;
    }
    let dt = world.resource::<repame_sim::SimTime>().delta_secs;
    let mut q = world.query::<&mut Player>();
    for mut player in q.iter_mut(world) {
        let max = player.energy_max();
        let regen = buffs::energy_regen(&player, dt);
        player.energy = (player.energy + regen).min(max);
        player.fire_cd = (player.fire_cd - dt).max(0.0);
    }
}
