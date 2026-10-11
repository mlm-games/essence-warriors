//! Status effects, the shared vocabulary for both sides. A status is a timer
//! plus whatever it does to the body carrying it; the rules that differ per
//! side (who burns, who freezes) live in the two appliers below rather than in
//! every caller.

use bevy_ecs::prelude::*;
use glam::Vec2;

use super::state::{Bullet, Player, RunState};

/// The statuses that exist. Burning and freezing are the elemental pair,
/// poison and stun are the control pair, electrify and vulnerable are the
/// amplifiers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Status {
    Burn,
    Freeze,
    Poison,
    Stun,
    Electrify,
    Vulnerable,
}

impl Status {
    pub fn name(self) -> &'static str {
        match self {
            Self::Burn => "BURN",
            Self::Freeze => "FREEZE",
            Self::Poison => "POISON",
            Self::Stun => "STUN",
            Self::Electrify => "SHOCK",
            Self::Vulnerable => "WEAK",
        }
    }
}

/// Statuses on any body: the player wears this too.
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct Statuses {
    pub burn_t: f32,
    pub poison_t: f32,
    pub freeze_t: f32,
    pub stun_t: f32,
    pub shock_t: f32,
    pub weak_t: f32,
    /// Accumulator so the burn and poison ticks land on a fixed cadence
    /// rather than on whatever the frame length was.
    pub tick: f32,
}

impl Statuses {
    /// Frozen and stunned both stop the body acting; they never stack, they
    /// take the longer of the two.
    pub const fn held(&self) -> bool {
        self.freeze_t > 0.0 || self.stun_t > 0.0
    }

    pub const fn active(&self) -> bool {
        self.held() || self.burn_t > 0.0 || self.poison_t > 0.0 || self.shock_t > 0.0
    }
}

/// The player's copy of the table. Moving is halved by poison and stopped by
/// freeze or stun; the fire button does nothing while held.
pub const PLAYER_BURN_TICK: f32 = 1.0;
pub const PLAYER_FREEZE_T: f32 = 2.0;
pub const PLAYER_POISON_T: f32 = 4.0;
pub const PLAYER_POISON_SLOW: f32 = 0.5;
pub const PLAYER_STUN_T: f32 = 2.0;

/// The enemy's copy. Same names, harsher numbers, because the player has three
/// hearts and an enemy has one bar.
pub const ENEMY_BURN_TICK: f32 = 1.5;
pub const ENEMY_FREEZE_T: f32 = 2.8;
pub const ENEMY_POISON_T: f32 = 5.5;
pub const ENEMY_STUN_T: f32 = 2.0;
pub const ENEMY_SHOCK_T: f32 = 2.5;

pub fn apply_to_player(world: &mut World, status: Status) {
    let mut q = world.query::<(&mut Statuses, &mut Player)>();
    let Some((mut statuses, _)) = q.iter_mut(world).next() else {
        return;
    };
    match status {
        Status::Burn => statuses.burn_t = statuses.burn_t.max(PLAYER_BURN_TICK),
        Status::Freeze => statuses.freeze_t = statuses.freeze_t.max(PLAYER_FREEZE_T),
        Status::Poison => statuses.poison_t = statuses.poison_t.max(PLAYER_POISON_T),
        Status::Stun => statuses.stun_t = statuses.stun_t.max(PLAYER_STUN_T),
        Status::Electrify => statuses.shock_t = 2.0,
        Status::Vulnerable => statuses.weak_t = 3.0,
    }
}

/// Clear one status, the way a Priestess antidote does.
pub fn cleanse_player(world: &mut World, status: Status) {
    let mut q = world.query::<&mut Statuses>();
    let Some(mut statuses) = q.iter_mut(world).next() else {
        return;
    };
    match status {
        Status::Burn => statuses.burn_t = 0.0,
        Status::Freeze => statuses.freeze_t = 0.0,
        Status::Poison => statuses.poison_t = 0.0,
        Status::Stun => statuses.stun_t = 0.0,
        Status::Electrify => statuses.shock_t = 0.0,
        Status::Vulnerable => statuses.weak_t = 0.0,
    }
}

pub fn player_held(world: &mut World) -> bool {
    world
        .query::<&Statuses>()
        .iter(world)
        .next()
        .map(|statuses| statuses.held())
        .unwrap_or(false)
}

/// Damage over time on the player, and the slow that comes with the poison.
/// Freeze and stun hold both cooldowns: a frozen warrior does not recover
/// while frozen.
pub fn player_status_system(world: &mut World) {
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
        if !statuses.held() {
            player.skill_cd = (player.skill_cd - dt).max(0.0);
            player.skill2_cd = (player.skill2_cd - dt).max(0.0);
        }
        player.overdrive_t = (player.overdrive_t - dt).max(0.0);
    }
    if damage > 0.0 {
        super::combat::hurt_raw(world, damage);
    }
}

/// Movement multiplier from whatever is on the player right now.
pub fn player_move_scale(world: &mut World) -> f32 {
    let held = world
        .query::<&Statuses>()
        .iter(world)
        .next()
        .map(|statuses| (statuses.held(), statuses.poison_t > 0.0))
        .unwrap_or((false, false));
    match held {
        (true, _) => 0.0,
        (false, true) => 1.0 - PLAYER_POISON_SLOW,
        (false, false) => 1.0,
    }
}

/// An electrified body takes two more from everything, and a hurt one drags
/// the shock to whatever is nearest.
pub fn electrify_chains(world: &mut World, from: Vec2) {
    let struck: Vec<(Entity, Vec2)> = world
        .query::<(Entity, &super::enemies::Enemy)>()
        .iter(world)
        .filter(|(_, enemy)| {
            enemy.pos.distance(from) < 150.0 && !world.resource::<RunState>().paused
        })
        .map(|(entity, enemy)| (entity, enemy.pos))
        .take(2)
        .collect();
    for (entity, _) in struck {
        super::enemies::apply_status(world, entity, Status::Electrify);
    }
}

/// Every hostile bullet on screen is a fair target for a skill that eats
/// projectiles, which is what makes those skills feel like answers rather than
/// damage.
pub fn clear_bullets(world: &mut World, hostile_only: bool) {
    let doomed: Vec<Entity> = world
        .query::<(Entity, &Bullet)>()
        .iter(world)
        .filter(|(_, bullet)| !hostile_only || !bullet.friendly)
        .map(|(entity, _)| entity)
        .collect();
    for entity in doomed {
        world.entity_mut(entity).despawn();
    }
}
