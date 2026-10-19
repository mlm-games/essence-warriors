//! Rooms: the run is a chain of rooms, not an endless arena. Each room seals
//! its doors until the roster is dead, then a chest opens and every door shows
//! what it pays, and the player walks into the one they want. Buff rooms hold
//! no enemies at all: they are three cards and a decision.

use bevy_ecs::prelude::*;
use glam::Vec2;

use super::arena;
use super::buffs;
use super::enemies::{self, EnemyKind};
use super::state::{
    Bullet, Chest, Drop, PendingAction, Phase, Pickup, Player, RunState, SfxCue, Shrine, WORLD,
    begin, queue_sfx,
};
use super::weapons::{self, WeaponId};
use repame_sim::rng::{Rng as _, SimRng};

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
pub enum RoomKind {
    Fight,
    /// Every enemy in the room wears the champion shell. Optional: it sits off
    /// the shortest path so a run can walk past it.
    Champion,
    Boss,
}

impl RoomKind {
    pub fn name(self) -> &'static str {
        match self {
            Self::Fight => "ROOM",
            Self::Champion => "CHAMPION ROOM",
            Self::Boss => "BOSS",
        }
    }
}

/// A door is a side and a place, nothing more. The chest pays; the door does
/// not.
#[derive(Clone, Copy, Debug)]
pub struct Door {
    pub side: Side,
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
        SimRng::seeded(0xD00D ^ (floor as u64).wrapping_mul(0x9E37_79B9) ^ ((loop_ as u64) << 32));
    let _ = &mut rng;
    let boss = arena::boss_of(floor);
    // The champion room is a layout decision, not a level decision: a level has
    // one and it hangs off the shortest path. Here the roll is seeded per floor
    // so a given floor is always the same kind of room.
    let champion_room = arena::is_champion_room(floor);
    let kind = if boss.is_some() {
        RoomKind::Boss
    } else if champion_room {
        RoomKind::Champion
    } else {
        RoomKind::Fight
    };
    let cover = arena::cover(floor, loop_);
    let doors: Vec<Door> = SIDES
        .iter()
        .map(|side| Door {
            side: *side,
            pos: side.at(),
        })
        .collect();
    (
        arena::Arena {
            queue: roster(floor, kind),
            ..cover
        },
        Room {
            kind,
            depth: floor,
            doors,
            open: false,
            banner_t: BANNER_TIME,
        },
    )
}

/// What the room holds.
fn roster(floor: u32, kind: RoomKind) -> Vec<EnemyKind> {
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
        SimRng::seeded(0x5057 ^ (floor as u64).wrapping_mul(2_654_435_761) ^ (elite as u64) << 40);
    (0..quota)
        .map(|_| pool[(rng.unit_f32() * pool.len() as f32) as usize % pool.len()])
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
        // Clearing a room is where the run breathes: one chest, in the middle
        // of the floor. That is the whole reward for the fight.
        if kind != RoomKind::Boss {
            spawn_chest(world, Vec2::new(WORLD[0] * 0.5, WORLD[1] * 0.5));
        }
        // The blessing is offered at fixed levels, not at rooms this file
        // rolls: 1-1, 1-3, 1-5, 2-3, 2-5, 3-5. Each level is cleared once per
        // loop, so no extra gate is needed to stop a player farming one room.
        if offers_blessing(depth) {
            open_blessing(world);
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
            .any(|door| pos.distance(door.pos) <= DOOR_REACH)
    };
    if taken {
        {
            let mut input = world.resource_mut::<super::state::InputState>();
            input.firing = false;
            input.dash = false;
            input.skill = false;
            input.skill2 = false;
        }
        begin(world, PendingAction::NextRoom);
    }
}

/// The levels that offer a blessing: 1-1, 1-3, 1-5, 2-3, 2-5, 3-5. Not a
/// property of the room, a property of the level.
pub fn offers_blessing(floor: u32) -> bool {
    matches!(floor, 1 | 3 | 5 | 8 | 10 | 15)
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
pub fn open_chest(world: &mut World, at: Vec2, rng: &mut SimRng) {
    let roll = rng.unit_f32();
    if roll < 0.42 {
        let held = world
            .query::<&Player>()
            .iter(world)
            .next()
            .map(|p| p.weapon().id)
            .unwrap_or(WeaponId::Magpin);
        spawn(world, at, Pickup::Weapon(weapons::roll(rng, held)));
    } else {
        let purse = 2 + (rng.unit_f32() * 3.0) as i32;
        spawn(world, at, Pickup::Essence { amount: purse });
        let orbs = 2 + (rng.unit_f32() * 2.0) as i32;
        for orb in 0..orbs {
            spawn(
                world,
                at + Vec2::new(-20.0 + orb as f32 * 22.0, 18.0),
                Pickup::Essence { amount: 8 },
            );
        }
        if rng.unit_f32() < 0.25 {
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

/// Stand the shrine in the corner of a room. It is the second mouth of the one
/// pool: what a gun cannot buy, bought with what a gun burns. A run meets three
/// or four of them, and each one is a different trade.
pub fn spawn_shrine(world: &mut World, at: Vec2) {
    let run = world.resource::<RunState>();
    let offer = match (run.stage + run.floor + run.loop_) % 4 {
        0 => super::state::ShrineOffer::Pool,
        1 => super::state::ShrineOffer::Heart,
        2 => super::state::ShrineOffer::Armor,
        _ => super::state::ShrineOffer::Blessing,
    };
    world.spawn(Shrine {
        pos: at,
        offer,
        paid: 0,
        cooldown: 0.0,
    });
}

/// Open the three-card offer: the run pauses behind a choice, the choice is
/// banked in a slot, and play resumes.
pub fn open_blessing(world: &mut World) {
    let seed = world.resource::<RunState>().kills as u64
        ^ ((world.resource::<RunState>().floor as u64) << 20)
        ^ 0xB1EF5;
    let offer = buffs::offer(world, seed);
    let mut run = world.resource_mut::<RunState>();
    run.offer = offer;
    run.phase = Phase::Choosing;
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
