//! Gameplay schedule, fixed 60 Hz ticks. The shell skips it while paused,
//! during an ad, or while the host has the game suspended.

pub mod arena;
pub mod buffs;
pub mod combat;
pub mod enemies;
pub mod heroes;
pub mod platform;
pub mod progression;
pub mod rng;
pub mod rooms;
pub mod save;
pub mod state;
pub mod status;
pub mod weapons;

use bevy_ecs::prelude::*;

pub fn build_schedule() -> Schedule {
    let mut s = Schedule::default();
    s.add_systems(
        (
            heroes::use_skill,
            heroes::use_skill2,
            combat::player_system,
            weapons::energy_system,
            weapons::burst_system,
            enemies::spawner,
            enemies::ai,
            combat::bullets,
            combat::hits,
            combat::contact,
            combat::armor_and_burn,
            enemies::deaths,
            combat::pickups,
            enemies::count,
            rooms::doors,
            state::pop_system,
        )
            .chain(),
    );
    s
}
