//! Gameplay schedule, fixed 60 Hz ticks. The shell skips it while paused,
//! during an ad, or while the host has the game suspended.

pub mod arena;
pub mod combat;
pub mod enemies;
pub mod platform;
pub mod rng;
pub mod save;
pub mod state;
pub mod weapons;

use bevy_ecs::prelude::*;

pub fn build_schedule() -> Schedule {
    let mut s = Schedule::default();
    s.add_systems(
        (
            combat::player_system,
            weapons::energy_system,
            enemies::spawner,
            enemies::ai,
            combat::bullets,
            combat::hits,
            combat::contact,
            enemies::deaths,
            combat::pickups,
            combat::floors,
            state::pop_system,
        )
            .chain(),
    );
    s
}
