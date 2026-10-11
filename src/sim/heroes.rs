//! Characters: six warriors, one passive and one active skill each. The whole
//! roster is a table, so the armory screen and the sim read the same numbers
//! and a new warrior costs one row.

use bevy_ecs::prelude::*;
use glam::Vec2;
use serde::{Deserialize, Serialize};

use super::state::{InputState, MAX_HP, Player, RunState, SfxCue, player_entity, queue_sfx};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CharacterId {
    Volt,
    Bramble,
    Cinder,
    Tide,
    Quartz,
    Null,
}

pub const ALL: [CharacterId; 6] = [
    CharacterId::Volt,
    CharacterId::Bramble,
    CharacterId::Cinder,
    CharacterId::Tide,
    CharacterId::Quartz,
    CharacterId::Null,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Skill {
    /// Half the fire period for three seconds.
    Overdrive,
    /// One heart back.
    Root,
    /// A scalding ring that hurts and shoves everything close.
    Emberburst,
    /// A shock that shoves the room back and buys mercy frames.
    Tidewall,
    /// Mercy frames, paid for with a long cooldown.
    Bulwark,
    /// A free dash, cooldown refunded.
    PhaseStep,
}

pub struct CharacterDef {
    pub id: CharacterId,
    pub name: &'static str,
    pub role: &'static str,
    pub price: i64,
    pub skill: Skill,
    pub skill_name: &'static str,
    pub skill_cd: f32,
    pub blurb: &'static str,
}

pub const DEFS: [CharacterDef; 6] = [
    CharacterDef {
        id: CharacterId::Volt,
        name: "VOLT",
        role: "GUNNER",
        price: 0,
        skill: Skill::Overdrive,
        skill_name: "OVERDRIVE",
        skill_cd: 12.0,
        blurb: "Fires a fifth faster. Skill: double rate for 3s.",
    },
    CharacterDef {
        id: CharacterId::Bramble,
        name: "BRAMBLE",
        role: "SCAVENGER",
        price: 150,
        skill: Skill::Root,
        skill_name: "ROOT",
        skill_cd: 20.0,
        blurb: "Every kill feeds the weapon back. Skill: heal a heart.",
    },
    CharacterDef {
        id: CharacterId::Cinder,
        name: "CINDER",
        role: "PYROMANCER",
        price: 260,
        skill: Skill::Emberburst,
        skill_name: "EMBERBURST",
        skill_cd: 10.0,
        blurb: "Shots scorch on impact. Skill: a burning ring.",
    },
    CharacterDef {
        id: CharacterId::Tide,
        name: "TIDE",
        role: "SURFER",
        price: 400,
        skill: Skill::Tidewall,
        skill_name: "TIDEWALL",
        skill_cd: 11.0,
        blurb: "The dash drags a wave. Skill: shove and mercy.",
    },
    CharacterDef {
        id: CharacterId::Quartz,
        name: "QUARTZ",
        role: "WARDEN",
        price: 600,
        skill: Skill::Bulwark,
        skill_name: "BULWARK",
        skill_cd: 14.0,
        blurb: "Starts every room with a block. Skill: 2.5s mercy.",
    },
    CharacterDef {
        id: CharacterId::Null,
        name: "NULL",
        role: "PHASE",
        price: 850,
        skill: Skill::PhaseStep,
        skill_name: "PHASE STEP",
        skill_cd: 10.0,
        blurb: "Shots pierce one more. Skill: free dash.",
    },
];

pub fn def(id: CharacterId) -> &'static CharacterDef {
    &DEFS[id as usize]
}

pub fn from_index(index: u8) -> Option<CharacterId> {
    ALL.get(index as usize).copied()
}

/// The passive a weapon build reads: fire period multiplier.
pub fn period_scale(id: CharacterId) -> f32 {
    match id {
        CharacterId::Volt => 0.8,
        _ => 1.0,
    }
}

/// Energy a kill hands back, so a scavenger runs dry far less often.
pub fn kill_energy(id: CharacterId) -> f32 {
    match id {
        CharacterId::Bramble => 14.0,
        _ => 0.0,
    }
}

/// Extra splash on every shot, the scorch a pyromancer leaves behind.
pub fn scorch(id: CharacterId) -> f32 {
    match id {
        CharacterId::Cinder => 34.0,
        _ => 0.0,
    }
}

/// Extra pierce on every shot.
pub fn pierce_bonus(id: CharacterId) -> i32 {
    match id {
        CharacterId::Null => 1,
        _ => 0,
    }
}

/// Blocks granted when a room opens.
pub fn room_shield(id: CharacterId) -> i32 {
    match id {
        CharacterId::Quartz => 1,
        _ => 0,
    }
}

/// The dash leaves a damaging wake.
pub fn dash_wake(id: CharacterId) -> bool {
    matches!(id, CharacterId::Tide)
}

/// Spend the skill. The press edge is consumed here, so one tap is one cast.
pub fn use_skill(world: &mut World) {
    if !world.resource::<RunState>().playing() {
        return;
    }
    if !world.resource::<InputState>().skill {
        return;
    }
    world.resource_mut::<InputState>().skill = false;
    let Some(entity) = player_entity(world) else {
        return;
    };
    let (character, cd, pos, dash_dir) = {
        let player = world.get::<Player>(entity).expect("player");
        (
            player.character,
            player.skill_cd,
            player.pos,
            player.dash_dir,
        )
    };
    if cd > 0.0 {
        return;
    }
    let input = *world.resource::<InputState>();
    let facing = if input.aim.length_squared() > 0.04 {
        input.aim.normalize_or_zero()
    } else if input.dir.length_squared() > 0.04 {
        input.dir.normalize_or_zero()
    } else {
        dash_dir
    };
    match def(character).skill {
        Skill::Overdrive => with_player(world, |p| p.overdrive_t = 3.0),
        Skill::Root => with_player(world, |p| p.hp = (p.hp + 1).min(MAX_HP)),
        Skill::Emberburst => {
            super::combat::shockwave(world, pos, 155.0, 20.0, 520.0);
            with_player(world, |p| p.invuln = p.invuln.max(0.35));
        }
        Skill::Tidewall => {
            super::combat::shockwave(world, pos, 205.0, 9.0, 720.0);
            with_player(world, |p| p.invuln = p.invuln.max(1.2));
        }
        Skill::Bulwark => with_player(world, |p| p.invuln = p.invuln.max(2.5)),
        Skill::PhaseStep => with_player(world, |p| {
            p.dash_dir = if facing.length_squared() > 0.04 {
                facing
            } else {
                Vec2::new(0.0, -1.0)
            };
            p.dash_t = super::state::DASH_TIME;
            p.dash_cd = 0.0;
            p.invuln = p.invuln.max(0.45);
        }),
    }
    with_player(world, |p| p.skill_cd = def(character).skill_cd);
    queue_sfx(world, SfxCue::Skill);
}

fn with_player(world: &mut World, edit: impl FnOnce(&mut Player)) {
    let mut q = world.query::<&mut Player>();
    if let Some(mut player) = q.iter_mut(world).next() {
        edit(&mut player);
    }
}

/// The cooldown ticking down, and the overdrive window running out.
pub fn skill_system(world: &mut World) {
    if !world.resource::<RunState>().playing() {
        return;
    }
    let dt = world.resource::<repame_sim::SimTime>().delta_secs;
    with_player(world, |p| {
        p.skill_cd = (p.skill_cd - dt).max(0.0);
        p.overdrive_t = (p.overdrive_t - dt).max(0.0);
    });
}
