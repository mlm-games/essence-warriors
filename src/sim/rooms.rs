//! Rooms: the run is a chain of rooms, not an endless arena. Each room locks
//! its doors until the roster is dead, then every door shows what it pays and
//! the player walks into the one they want. That choice is the whole run
//! structure: a route through fifteen rooms, picked one door at a time.

use bevy_ecs::prelude::*;
use glam::Vec2;

use super::arena;
use super::buffs;
use super::enemies::{self, EnemyKind};
use super::rng::Rng;
use super::state::{
    Bullet, Essence, InputState, MAX_FLOOR, MAX_HP, PendingAction, Player, RunState, SfxCue, WORLD,
    begin, queue_sfx,
};
use super::weapons::{self, Tier};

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
    /// Essence on the floor, banking at the end of the run.
    Cache,
    /// A rolled weapon, tier and properties included.
    Weapon,
    Buff,
    /// A heart, if there is room for one.
    Heart,
    /// Boss parts: a big essence payout.
    Parts,
}

impl Reward {
    pub fn name(self) -> &'static str {
        match self {
            Self::Cache => "CACHE",
            Self::Weapon => "WEAPON",
            Self::Buff => "BUFF",
            Self::Heart => "HEART",
            Self::Parts => "PARTS",
        }
    }

    /// The door carries its reward as a letter on the arch, so the choice reads
    /// without a panel.
    pub fn glyph(self) -> &'static str {
        match self {
            Self::Cache => "E",
            Self::Weapon => "W",
            Self::Buff => "B",
            Self::Heart => "H",
            Self::Parts => "P",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RoomKind {
    Fight,
    Elite,
    Forge,
    Rest,
    Cache,
    Boss,
}

impl RoomKind {
    pub fn name(self) -> &'static str {
        match self {
            Self::Fight => "ROOM",
            Self::Elite => "ELITE ROOM",
            Self::Forge => "FORGE ROOM",
            Self::Rest => "REST ROOM",
            Self::Cache => "CACHE ROOM",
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
    /// Rooms cleared this loop, so the seed moves as the run does.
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
                if rng.randf() < 0.5 {
                    RoomKind::Elite
                } else {
                    RoomKind::Fight
                }
            }
            5..=MAX_FLOOR => {
                let roll = rng.randf();
                if roll < 0.2 {
                    RoomKind::Rest
                } else if roll < 0.4 {
                    RoomKind::Forge
                } else if roll < 0.55 {
                    RoomKind::Cache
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
    // A rest room offers a heart on every door: the reward is the room.
    if kind == RoomKind::Rest {
        for door in doors.iter_mut() {
            door.reward = Reward::Heart;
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
        RoomKind::Elite => {
            if roll < 0.4 {
                Reward::Weapon
            } else if roll < 0.7 {
                Reward::Buff
            } else {
                Reward::Cache
            }
        }
        RoomKind::Forge => {
            if roll < 0.55 {
                Reward::Weapon
            } else {
                Reward::Buff
            }
        }
        RoomKind::Cache => Reward::Cache,
        RoomKind::Rest => Reward::Heart,
        RoomKind::Fight => {
            if roll < 0.3 {
                Reward::Cache
            } else if roll < 0.55 {
                Reward::Buff
            } else if roll < 0.65 {
                Reward::Heart
            } else {
                Reward::Cache
            }
        }
    }
}

/// What the room holds. Quiet rooms are quiet: a rest room is empty, a cache
/// room is nearly empty and pays instead.
fn roster(floor: u32, kind: RoomKind) -> Vec<EnemyKind> {
    if kind == RoomKind::Rest {
        return Vec::new();
    }
    if kind == RoomKind::Cache {
        return vec![EnemyKind::Wisp, EnemyKind::Wisp];
    }
    if let Some(boss) = arena::boss_of(floor) {
        let adds = if floor >= 10 { 3 } else { 2 };
        let mut queue = std::iter::repeat_n(EnemyKind::Wisp, adds).collect::<Vec<_>>();
        queue.push(boss);
        return queue;
    }
    let elite = kind == RoomKind::Elite;
    let quota = (4 + floor * 2) as usize + if elite { 3 } else { 0 };
    let pool: Vec<EnemyKind> = match floor {
        1 => vec![EnemyKind::Wisp, EnemyKind::Wisp],
        2 => vec![EnemyKind::Wisp, EnemyKind::Wisp, EnemyKind::Spitter],
        3 | 4 => vec![EnemyKind::Wisp, EnemyKind::Spitter, EnemyKind::Ram],
        6..=8 => vec![
            EnemyKind::Wisp,
            EnemyKind::Spitter,
            EnemyKind::Ram,
            EnemyKind::Bloom,
        ],
        _ => vec![
            EnemyKind::Wisp,
            EnemyKind::Spitter,
            EnemyKind::Ram,
            EnemyKind::Bloom,
            EnemyKind::Weaver,
        ],
    };
    let mut rng =
        Rng::new(0x5057 ^ (floor as u64).wrapping_mul(2_654_435_761) ^ (elite as u64) << 40);
    (0..quota)
        .map(|_| pool[(rng.randf() * pool.len() as f32) as usize % pool.len()])
        .collect()
}

/// Doors open when the room is empty, and a player who walks into one takes
/// its reward and moves to the next room.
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
    let just_opened = {
        let mut room = world.resource_mut::<Room>();
        let just_opened = empty && !room.open;
        room.open = room.open || empty;
        room.banner_t = (room.banner_t - dt).max(0.0);
        just_opened
    };
    if just_opened {
        queue_sfx(world, SfxCue::Door);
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
            let mut input = world.resource_mut::<InputState>();
            input.firing = false;
            input.dash = false;
            input.skill = false;
        }
        begin(world, PendingAction::NextRoom(reward));
    }
}

/// Pay the door out. Weapons roll fresh, buffs go in a free slot, a heart
/// lands if there is room and a cache is worth taking to the grave.
pub fn grant_reward(world: &mut World, reward: Reward, rng: &mut Rng) {
    match reward {
        Reward::Cache => {
            let gained = 6;
            world.resource_mut::<RunState>().essence += gained;
            queue_sfx(world, SfxCue::Pickup);
        }
        Reward::Parts => {
            let gained = 18;
            world.resource_mut::<RunState>().essence += gained;
            queue_sfx(world, SfxCue::Chest);
        }
        Reward::Heart => {
            let mut q = world.query::<&mut Player>();
            if let Some(mut player) = q.iter_mut(world).next()
                && player.hp < MAX_HP
            {
                player.hp += 1;
                queue_sfx(world, SfxCue::Pickup);
            }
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
                .map(|p| p.weapon)
                .unwrap_or(weapons::WeaponId::Sparks);
            let (id, tier, props) = weapons::roll(rng, held);
            weapons::grant(world, id, tier, props);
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

/// Spawn a weapon on the floor, the drop a killed elite or a boss leaves.
pub fn scatter(world: &mut World, at: Vec2, fixed: Option<(weapons::WeaponId, Tier)>) {
    let mut rng = Rng::new((at.x * 31.0) as u64 ^ 0x9E37_79B9);
    let (id, tier, props) = match fixed {
        Some((id, tier)) => (id, tier, [None, None]),
        None => {
            let held = world
                .query::<&Player>()
                .iter(world)
                .next()
                .map(|p| p.weapon)
                .unwrap_or(weapons::WeaponId::Sparks);
            weapons::roll(&mut rng, held)
        }
    };
    world.spawn(Essence {
        pos: at,
        bob: at.x * 0.01,
        pickup: super::state::EssencePickup::Weapon { id, tier, props },
    });
}
