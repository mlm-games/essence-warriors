//! Floor buffs: one of two slots, so a run's build is legible from the HUD
//! and never a stat screen. The table is data; every effect is a multiplier
//! some other system already reads.

use bevy_ecs::prelude::*;
use serde::{Deserialize, Serialize};

use super::state::{Player, SfxCue, queue_sfx};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BuffId {
    Might,
    Swift,
    Volley,
    Pierce,
    Aegis,
    Fleet,
    Greed,
}

pub const ALL: [BuffId; 7] = [
    BuffId::Might,
    BuffId::Swift,
    BuffId::Volley,
    BuffId::Pierce,
    BuffId::Aegis,
    BuffId::Fleet,
    BuffId::Greed,
];

/// Two at a time. A third replaces the older one, never stacks.
pub const SLOTS: usize = 2;

impl BuffId {
    pub fn name(self) -> &'static str {
        match self {
            Self::Might => "MIGHT",
            Self::Swift => "SWIFT",
            Self::Volley => "VOLLEY",
            Self::Pierce => "PIERCE",
            Self::Aegis => "AEGIS",
            Self::Fleet => "FLEET",
            Self::Greed => "GREED",
        }
    }
}

pub fn from_index(index: u8) -> Option<BuffId> {
    ALL.get(index as usize).copied()
}

pub fn def(id: BuffId) -> &'static BuffDef {
    &DEFS[id as usize]
}

pub struct BuffDef {
    pub id: BuffId,
    pub blurb: &'static str,
}

pub const DEFS: [BuffDef; 7] = [
    BuffDef {
        id: BuffId::Might,
        blurb: "+35% damage",
    },
    BuffDef {
        id: BuffId::Swift,
        blurb: "-22% fire period",
    },
    BuffDef {
        id: BuffId::Volley,
        blurb: "+2 shots per pull",
    },
    BuffDef {
        id: BuffId::Pierce,
        blurb: "+1 pierce",
    },
    BuffDef {
        id: BuffId::Aegis,
        blurb: "+1 block",
    },
    BuffDef {
        id: BuffId::Fleet,
        blurb: "+18% move speed",
    },
    BuffDef {
        id: BuffId::Greed,
        blurb: "+60% essence",
    },
];

/// Take the buff. Taking one already held refreshes nothing and says so by
/// leaving the slot alone.
pub fn apply(world: &mut World, id: BuffId) {
    let taken = {
        let mut q = world.query::<&mut Player>();
        let Some(mut player) = q.iter_mut(world).next() else {
            return;
        };
        if player.buffs.iter().flatten().any(|held| *held == id) {
            false
        } else {
            match player.buffs.iter().position(|slot| slot.is_none()) {
                Some(slot) => player.buffs[slot] = Some(id),
                None => player.buffs[0] = Some(id),
            }
            if id == BuffId::Aegis {
                player.shield += 1;
            }
            true
        }
    };
    if taken {
        queue_sfx(world, SfxCue::Buff);
    }
}

pub fn has(player: &Player, id: BuffId) -> bool {
    player.buffs.iter().flatten().any(|held| *held == id)
}

pub fn damage_mult(player: &Player) -> f32 {
    if has(player, BuffId::Might) {
        1.35
    } else {
        1.0
    }
}

pub fn period_mult(player: &Player) -> f32 {
    if has(player, BuffId::Swift) {
        0.78
    } else {
        1.0
    }
}

pub fn pellet_bonus(player: &Player) -> u8 {
    if has(player, BuffId::Volley) { 2 } else { 0 }
}

pub fn pierce_bonus(player: &Player) -> i32 {
    if has(player, BuffId::Pierce) { 1 } else { 0 }
}

pub fn move_mult(player: &Player) -> f32 {
    if has(player, BuffId::Fleet) {
        1.18
    } else {
        1.0
    }
}

pub fn essence_mult(player: &Player) -> f32 {
    if has(player, BuffId::Greed) { 1.6 } else { 1.0 }
}
