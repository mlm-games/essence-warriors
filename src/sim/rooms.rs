//! Rooms: the run is a chain of rooms, not an endless arena. Each room seals
//! its doors until the roster is dead, then a chest opens and every door shows
//! what it pays, and the player walks into the one they want. Buff rooms hold
//! no enemies at all: they are three cards and a decision.

use bevy_ecs::prelude::*;
use glam::Vec2;

use super::arena;
use super::buffs;
use super::enemies::{self, EnemyKind};
use super::rng::Rng;
use super::state::{
    Bullet, Chest, Drop, MAX_FLOOR, PendingAction, Phase, Pickup, Player, RunState, SfxCue, WORLD,
    begin, queue_sfx,
};
use super::weapons::{self, WeaponId};

/// How close the player has to get to a door to take it.
pub const DOOR_REACH: f32 = 54.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    North,
    East,
    South,
    West,
}

pub const SIDES: [Side; 4] = [Side::North, Side::East, Side::South, Side::West];

impl Side {
    pub fn at(self) -> Vec2 {
        match self {
            Self::North => Vec2::new(WORLD[0] * 0.5, 46.0),
            Self::East => Vec2::new(WORLD[0] - 46.0, WORLD[1] * 0.5),
            Self::South => Vec2::new(WORLD[0] * 0.5, WORLD[1] - 46.0),
            Self::West => Vec2::new(46.0, WORLD[1] * 0.5),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reward {
    /// Coins, spent inside the run.
    Cache,
    /// A rolled weapon, tier and attachment included.
    Weapon,
    /// A buff, drawn from the full table.
    Buff,
    /// Energy, the only kind that really matters.
    Energy,
    /// Boss parts: a big payout of both.
    Parts,
}

impl Reward {
    pub fn name(self) -> &'static str {
        match self {
            Self::Cache => "COINS",
            Self::Weapon => "WEAPON",
            Self::Buff => "BUFF",
            Self::Energy => "ENERGY",
            Self::Parts => "PARTS",
        }
    }

    /// The door carries its reward as a letter on the arch, so the choice reads
    /// without a panel.
    pub fn glyph(self) -> &'static str {
        match self {
            Self::Cache => "$",
            Self::Weapon => "W",
            Self::Buff => "B",
            Self::Energy => "E",
            Self::Parts => "P",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RoomKind {
    Fight,
    /// Every enemy in the room is a champion.
    Champion,
    /// No enemies: three buffs, take one.
    Buff,
    Forge,
    Rest,
    Boss,
}

impl RoomKind {
    pub fn name(self) -> &'static str {
        match self {
            Self::Fight => "ROOM",
            Self::Champion => "CHAMPION ROOM",
            Self::Buff => "BLESSING",
            Self::Forge => "FORGE",
            Self::Rest => "REST",
            Self::Boss => "BOSS",
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Door {
    pub side: Side,
    pub reward: Reward,
    pub pos: Vec2,
}

#[derive(Resource, Clone, Debug)]
pub struct Room {
    pub kind: RoomKind,
    pub depth: u32,
    pub doors: Vec<Door>,
    /// The roster is dead: the doors are open and the player chooses.
    pub open: bool,
    /// Banner life left, so the room name reads once on entry.
    pub banner_t: f32,
}

impl Default for Room {
    fn default() -> Self {
        Self {
            kind: RoomKind::Fight,
            depth: 1,
            doors: Vec::new(),
            open: true,
            banner_t: 0.0,
        }
    }
}

pub const BANNER_TIME: f32 = 1.6;

/// The room for a floor: its kind, its cover, its roster and its four doors.
pub fn build(floor: u32, loop_: u32) -> (arena::Arena, Room) {
    let mut rng =
        Rng::new(0xD00D ^ (floor as u64).wrapping_mul(0x9E37_79B9) ^ ((loop_ as u64) << 32));
    let boss = arena::boss_of(floor);
    let kind = if boss.is_some() {
        RoomKind::Boss
    } else {
        match floor {
            1 | 2 => RoomKind::Fight,
            3 | 4 => {
                if rng.randf() < 0.35 {
                    RoomKind::Champion
                } else {
                    RoomKind::Fight
                }
            }
            5..=MAX_FLOOR => {
                let roll = rng.randf();
                if roll < 0.25 {
                    RoomKind::Buff
                } else if roll < 0.45 {
                    RoomKind::Forge
                } else {
                    RoomKind::Fight
                }
            }
            _ => RoomKind::Fight,
        }
    };
    let cover = arena::cover(floor, loop_);
    let mut doors: Vec<Door> = SIDES
        .iter()
        .map(|side| Door {
            side: *side,
            reward: reward_for(kind, &mut rng),
            pos: side.at(),
        })
        .collect();
    if kind == RoomKind::Rest {
        for door in doors.iter_mut() {
            door.reward = Reward::Cache;
        }
    }
    let open = kind == RoomKind::Rest;
    (
        arena::Arena {
            queue: roster(floor, kind),
            ..cover
        },
        Room {
            kind,
            depth: floor,
            doors,
            open,
            banner_t: BANNER_TIME,
        },
    )
}

fn reward_for(kind: RoomKind, rng: &mut Rng) -> Reward {
    let roll = rng.randf();
    match kind {
        RoomKind::Boss => {
            if roll < 0.5 {
                Reward::Weapon
            } else {
                Reward::Parts
            }
        }
        RoomKind::Champion => {
            if roll < 0.45 {
                Reward::Weapon
            } else if roll < 0.75 {
                Reward::Parts
            } else {
                Reward::Buff
            }
        }
        RoomKind::Forge => {
            if roll < 0.6 {
                Reward::Weapon
            } else {
                Reward::Energy
            }
        }
        RoomKind::Buff | RoomKind::Rest => Reward::Energy,
        RoomKind::Fight => {
            if roll < 0.28 {
                Reward::Cache
            } else if roll < 0.48 {
                Reward::Buff
            } else if roll < 0.62 {
                Reward::Energy
            } else {
                Reward::Cache
            }
        }
    }
}

/// What the room holds. Buff rooms are empty by design: they are the choice.
fn roster(floor: u32, kind: RoomKind) -> Vec<EnemyKind> {
    if matches!(kind, RoomKind::Buff | RoomKind::Rest) {
        return Vec::new();
    }
    if let Some(boss) = arena::boss_of(floor) {
        let adds = if floor >= 10 { 3 } else { 2 };
        let mut queue = std::iter::repeat_n(EnemyKind::Grunt, adds).collect::<Vec<_>>();
        queue.push(boss);
        return queue;
    }
    let elite = kind == RoomKind::Champion;
    let quota = (3 + floor * 2) as usize + if elite { 3 } else { 0 };
    let pool: Vec<EnemyKind> = match floor {
        1 => vec![EnemyKind::Grunt],
        2 => vec![EnemyKind::Grunt, EnemyKind::Boar],
        3 | 4 => vec![EnemyKind::Grunt, EnemyKind::Boar, EnemyKind::Shaman],
        6..=8 => vec![
            EnemyKind::Grunt,
            EnemyKind::Boar,
            EnemyKind::Shaman,
            EnemyKind::Cactus,
        ],
        _ => vec![
            EnemyKind::Grunt,
            EnemyKind::Boar,
            EnemyKind::Shaman,
            EnemyKind::Cactus,
            EnemyKind::Flower,
            EnemyKind::Giant,
            EnemyKind::EliteArcher,
        ],
    };
    let mut rng =
        Rng::new(0x5057 ^ (floor as u64).wrapping_mul(2_654_435_761) ^ (elite as u64) << 40);
    (0..quota)
        .map(|_| pool[(rng.randf() * pool.len() as f32) as usize % pool.len()])
        .collect()
}

/// Doors open when the room is empty, a buff room throws its cards, and a
/// player who walks into a door takes its reward and moves on.
pub fn doors(world: &mut World) {
    if !world.resource::<RunState>().playing() {
        return;
    }
    if world.resource::<super::state::Transition>().running() {
        return;
    }
    let dt = world.resource::<repame_sim::SimTime>().delta_secs;
    let queue_left = !world.resource::<arena::Arena>().queue.is_empty();
    let live = world.query::<&enemies::Enemy>().iter(world).count();
    let empty = !queue_left && live == 0;
    let (just_opened, kind, depth) = {
        let mut room = world.resource_mut::<Room>();
        let just_opened = empty && !room.open;
        room.open = room.open || empty;
        room.banner_t = (room.banner_t - dt).max(0.0);
        (just_opened, room.kind, room.depth)
    };
    if just_opened {
        queue_sfx(world, SfxCue::Door);
        // Clearing a room is where the run breathes: a chest drops, and a
        // buff room drops three cards instead.
        if kind == RoomKind::Buff {
            let seed = depth as u64 * 7717 + world.resource::<RunState>().kills as u64;
            let offer = buffs::offer(world, seed);
            let mut run = world.resource_mut::<RunState>();
            run.offer = offer;
            run.phase = Phase::Choosing;
        } else if kind != RoomKind::Rest {
            spawn_chest(world, Vec2::new(WORLD[0] * 0.5, WORLD[1] * 0.5));
        }
    }
    if !empty {
        return;
    }
    let Some(pos) = world.query::<&Player>().iter(world).next().map(|p| p.pos) else {
        return;
    };
    let taken = {
        let room = world.resource::<Room>();
        room.doors
            .iter()
            .find(|door| pos.distance(door.pos) <= DOOR_REACH)
            .map(|door| door.reward)
    };
    if let Some(reward) = taken {
        {
            let mut input = world.resource_mut::<super::state::InputState>();
            input.firing = false;
            input.dash = false;
            input.skill = false;
            input.skill2 = false;
        }
        begin(world, PendingAction::NextRoom(reward));
    }
}

/// Put a chest in the room. Where it lands decides what is inside: the middle
/// of a fight is a weapon, a corner is coins.
pub fn spawn_chest(world: &mut World, at: Vec2) {
    world.spawn(Chest {
        pos: at,
        opened: false,
    });
}

/// Open a chest: coins, energy and occasionally a weapon or a potion. The roll
/// leans on energy, because a dry run cannot finish a room.
pub fn open_chest(world: &mut World, at: Vec2, rng: &mut Rng) {
    let roll = rng.randf();
    if roll < 0.42 {
        let held = world
            .query::<&Player>()
            .iter(world)
            .next()
            .map(|p| p.weapon().id)
            .unwrap_or(WeaponId::Sparks);
        spawn(world, at, Pickup::Weapon(weapons::roll(rng, held)));
    } else {
        let coins = 2 + (rng.randf() * 3.0) as i32;
        spawn(world, at, Pickup::Coin { amount: coins });
        let orbs = 2 + (rng.randf() * 2.0) as i32;
        for orb in 0..orbs {
            spawn(
                world,
                at + Vec2::new(-20.0 + orb as f32 * 22.0, 18.0),
                Pickup::Energy { amount: 8 },
            );
        }
        if rng.randf() < 0.25 {
            spawn(world, at + Vec2::new(24.0, -18.0), Pickup::Heart);
        }
    }
}

fn spawn(world: &mut World, at: Vec2, pickup: Pickup) {
    world.spawn(Drop {
        pos: at,
        bob: at.x * 0.01,
        pickup,
    });
}

/// Pay the door out.
pub fn grant_reward(world: &mut World, reward: Reward, rng: &mut Rng) {
    match reward {
        Reward::Cache => {
            let gained = 6;
            world.resource_mut::<RunState>().coins += gained;
            queue_sfx(world, SfxCue::Pickup);
        }
        Reward::Parts => {
            world.resource_mut::<RunState>().coins += 18;
            world.resource_mut::<RunState>().essence += 6;
            queue_sfx(world, SfxCue::Chest);
        }
        Reward::Energy => {
            let mut q = world.query::<&mut Player>();
            if let Some(mut player) = q.iter_mut(world).next() {
                player.energy = (player.energy + 40.0).min(player.energy_max());
            }
            queue_sfx(world, SfxCue::Pickup);
        }
        Reward::Buff => {
            let pick =
                buffs::ALL[(rng.randf() * buffs::ALL.len() as f32) as usize % buffs::ALL.len()];
            buffs::apply(world, pick);
        }
        Reward::Weapon => {
            let held = world
                .query::<&Player>()
                .iter(world)
                .next()
                .map(|p| p.weapon().id)
                .unwrap_or(weapons::WeaponId::Sparks);
            weapons::grant(world, weapons::roll(rng, held));
        }
    }
}

/// The door a player is standing on, for the renderer to light up.
pub fn hovered(world: &mut World) -> Option<Door> {
    let pos = world.query::<&Player>().iter(world).next()?.pos;
    let room = world.get_resource::<Room>()?;
    room.doors
        .iter()
        .find(|door| pos.distance(door.pos) <= DOOR_REACH)
        .copied()
}

/// Clear the bullets that were in flight when the doors opened, so a run never
/// ends on a corpse's last shot.
pub fn sweep(world: &mut World) {
    for entity in world
        .query_filtered::<Entity, With<Bullet>>()
        .iter(world)
        .collect::<Vec<_>>()
    {
        world.entity_mut(entity).despawn();
    }
}
