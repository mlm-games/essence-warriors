//! Characters: the archetype is the stat line. A knight is six hearts, five
//! armor and no crit; a witch is three hearts, five armor and a deep energy
//! pool. Each carries two skills on separate cooldowns, and both read from the
//! table so the armory and the sim never disagree.

use bevy_ecs::prelude::*;
use glam::Vec2;
use serde::{Deserialize, Serialize};

use super::state::{Player, RunState, SfxCue, player_entity, queue_sfx};
use super::status::{self, Status};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CharacterId {
    /// Six hearts, five armor, no crit. The one everyone starts with.
    Volt,
    /// Five hearts, three armor, ten crit. Rolls out of trouble.
    Rook,
    /// Three hearts, five armor, a deep energy pool.
    Cinder,
    /// Four hearts, four armor, ten crit and a blade.
    Shade,
    /// One heart, nine armor. Dies to nothing, cannot be touched.
    Warden,
    /// Nine hearts, one armor, and it hits harder the closer it is to death.
    Brute,
}

pub const ALL: [CharacterId; 6] = [
    CharacterId::Volt,
    CharacterId::Rook,
    CharacterId::Cinder,
    CharacterId::Shade,
    CharacterId::Warden,
    CharacterId::Brute,
];

/// The two skills a character has. Every skill is an answer to a situation the
/// base kit does not cover.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Skill {
    /// Fire both carried weapons at once, at the cost of a longer cooldown.
    TwinShot,
    /// A roll that passes through every bullet on screen.
    Dodge,
    /// Lightning that chains between bodies and stuns them.
    Storm,
    /// A dash and a slash, immune the whole way.
    Blink,
    /// Absorb every hit for a few seconds.
    Aegis,
    /// The closer to death, the harder the next hit lands.
    Bloodlust,
    /// An immovable object that takes the hits you would have.
    Bastion,
    /// Shots burn and the burn spreads.
    Immolate,
    /// Shots freeze and frozen bodies shatter.
    Winter,
    /// Heal a heart outright.
    Mend,
    /// Everything slows down while you move.
    Surge,
}

impl Skill {
    pub fn name(self) -> &'static str {
        match self {
            Self::TwinShot => "TWIN SHOT",
            Self::Dodge => "DODGE",
            Self::Storm => "STORM",
            Self::Blink => "BLINK",
            Self::Aegis => "AEGIS",
            Self::Bloodlust => "BLOODLUST",
            Self::Bastion => "BASTION",
            Self::Immolate => "IMMOLATE",
            Self::Winter => "WINTER",
            Self::Mend => "MEND",
            Self::Surge => "SURGE",
        }
    }
}

pub struct CharacterDef {
    pub id: CharacterId,
    pub name: &'static str,
    pub role: &'static str,
    pub price: i64,
    pub hp: i32,
    pub armor: i32,
    /// The essence pool. It is ammunition and currency, not a meter.
    pub essence: i32,
    /// Percent, added flatly to every gun picked up.
    pub crit: i32,
    /// The knife, when you are standing in something's face.
    pub melee: i32,
    /// The gun in hand at the start of a run.
    pub weapon: WeaponId,
    pub skill: Skill,
    pub skill_cd: f32,
    pub skill2: Skill,
    pub skill2_cd: f32,
    pub blurb: &'static str,
}

use super::weapons::WeaponId;

pub const DEFS: [CharacterDef; 6] = [
    CharacterDef {
        id: CharacterId::Volt,
        name: "VOLT",
        role: "SENTINEL",
        price: 0,
        hp: 6,
        armor: 5,
        essence: 180,
        crit: 5,
        melee: 4,
        weapon: WeaponId::Magpin,
        skill: Skill::Aegis,
        skill_cd: 12.0,
        skill2: Skill::TwinShot,
        skill2_cd: 16.0,
        blurb: "Six hearts, five armor. Skill: eat every hit for a few seconds.",
    },
    CharacterDef {
        id: CharacterId::Rook,
        name: "ROOK",
        role: "ROLLER",
        price: 2_000,
        hp: 5,
        armor: 3,
        essence: 180,
        crit: 10,
        melee: 5,
        weapon: WeaponId::Magpin,
        skill: Skill::Dodge,
        skill_cd: 2.5,
        skill2: Skill::Blink,
        skill2_cd: 9.0,
        blurb: "Ten crit, three armor. Skill: a roll through every bullet.",
    },
    CharacterDef {
        id: CharacterId::Cinder,
        name: "CINDER",
        role: "PYROMANCER",
        price: 3_000,
        hp: 3,
        armor: 5,
        essence: 240,
        crit: 0,
        melee: 3,
        weapon: WeaponId::Magpin,
        skill: Skill::Immolate,
        skill_cd: 6.0,
        skill2: Skill::Mend,
        skill2_cd: 22.0,
        blurb: "Three hearts, a deep pool. Skill: everything you touch burns.",
    },
    CharacterDef {
        id: CharacterId::Shade,
        name: "SHADE",
        role: "BLADE",
        price: 4_000,
        hp: 4,
        armor: 4,
        essence: 180,
        crit: 10,
        melee: 5,
        weapon: WeaponId::Thistle,
        skill: Skill::Blink,
        skill_cd: 10.0,
        skill2: Skill::Surge,
        skill2_cd: 12.0,
        blurb: "Kills pay the skill back. Skill: a dash that cannot be hit.",
    },
    CharacterDef {
        id: CharacterId::Warden,
        name: "WARDEN",
        role: "PALISADE",
        price: 12_000,
        hp: 1,
        armor: 9,
        essence: 120,
        crit: 0,
        melee: 4,
        weapon: WeaponId::Lance,
        skill: Skill::Aegis,
        skill_cd: 12.0,
        skill2: Skill::Bastion,
        skill2_cd: 14.0,
        blurb: "One heart, nine armor. Skill: nothing touches you.",
    },
    CharacterDef {
        id: CharacterId::Brute,
        name: "BRUTE",
        role: "BERSERKER",
        price: 12_000,
        hp: 9,
        armor: 1,
        essence: 120,
        crit: 10,
        melee: 5,
        weapon: WeaponId::Magpin,
        skill: Skill::Bloodlust,
        skill_cd: 12.0,
        skill2: Skill::Mend,
        skill2_cd: 20.0,
        blurb: "Nine hearts, one armor. Skill: the closer to death, the harder.",
    },
];

pub fn def(id: CharacterId) -> &'static CharacterDef {
    &DEFS[id as usize]
}

pub fn from_index(index: u8) -> Option<CharacterId> {
    ALL.get(index as usize).copied()
}

/// The starter is always carried; everything else is bought.
pub fn owns(data: &super::save::SaveData, id: CharacterId) -> bool {
    def(id).price == 0 || data.characters.contains(&id)
}

/// Fire period multiplier from the character's own passive.
pub fn period_scale(id: CharacterId) -> f32 {
    match id {
        CharacterId::Rook => 0.92,
        _ => 1.0,
    }
}

/// Energy a kill hands back, so a scavenger runs dry far less often.
pub fn kill_energy(id: CharacterId) -> f32 {
    match id {
        CharacterId::Rook => 6.0,
        CharacterId::Brute => 4.0,
        _ => 0.0,
    }
}

/// Extra splash on every shot.
pub fn scorch(id: CharacterId) -> f32 {
    match id {
        CharacterId::Cinder => 30.0,
        _ => 0.0,
    }
}

/// Extra pierce on every shot.
pub fn pierce_bonus(id: CharacterId) -> i32 {
    match id {
        CharacterId::Warden => 1,
        _ => 0,
    }
}

/// Blocks granted when a room opens. Nobody starts with one: armor is earned
/// from the Warden archetype or bought as a blessing.
pub fn room_shield(_id: CharacterId) -> i32 {
    0
}

/// The dash leaves a damaging wake.
pub fn dash_wake(id: CharacterId) -> bool {
    matches!(id, CharacterId::Shade)
}

/// Crit bonuses from the character's passive.
pub fn crit_bonus(id: CharacterId) -> f32 {
    match id {
        CharacterId::Rook | CharacterId::Shade => 0.10,
        _ => 0.0,
    }
}

/// Spend skill one. The press edge is consumed here, so one tap is one cast.
pub fn use_skill(world: &mut World) {
    if !world.resource::<RunState>().playing() {
        return;
    }
    if !world.resource::<super::state::InputState>().skill {
        return;
    }
    world.resource_mut::<super::state::InputState>().skill = false;
    let Some(entity) = player_entity(world) else {
        return;
    };
    let (character, cd, pos, facing) = {
        let player = world.get::<Player>(entity).expect("player");
        (
            player.character,
            player.skill_cd,
            player.pos,
            player.facing(aim_of(world), dir_of(world)),
        )
    };
    if cd > 0.0 {
        return;
    }
    cast(world, def(character).skill, pos, facing);
    let cd = def(character).skill_cd * super::buffs::cooldown_scale(world);
    with_player(world, |p| p.skill_cd = cd);
    queue_sfx(world, SfxCue::Skill);
}

/// Spend skill two.
pub fn use_skill2(world: &mut World) {
    if !world.resource::<RunState>().playing() {
        return;
    }
    if !world.resource::<super::state::InputState>().skill2 {
        return;
    }
    world.resource_mut::<super::state::InputState>().skill2 = false;
    let Some(entity) = player_entity(world) else {
        return;
    };
    let (character, cd, pos, facing) = {
        let player = world.get::<Player>(entity).expect("player");
        (
            player.character,
            player.skill2_cd,
            player.pos,
            player.facing(aim_of(world), dir_of(world)),
        )
    };
    if cd > 0.0 {
        return;
    }
    cast(world, def(character).skill2, pos, facing);
    let cd = def(character).skill2_cd * super::buffs::cooldown_scale(world);
    with_player(world, |p| p.skill2_cd = cd);
    queue_sfx(world, SfxCue::Skill);
}

/// The two cooldowns tick down, along with the fire rate window.
pub fn skill_system(world: &mut World) {
    if !world.resource::<RunState>().playing() {
        return;
    }
    let dt = world.resource::<repame_sim::SimTime>().delta_secs;
    with_player(world, |p| {
        p.skill_cd = (p.skill_cd - dt).max(0.0);
        p.skill2_cd = (p.skill2_cd - dt).max(0.0);
        p.overdrive_t = (p.overdrive_t - dt).max(0.0);
        p.melee_cd = (p.melee_cd - dt).max(0.0);
    });
}

fn aim_of(world: &World) -> Vec2 {
    world.resource::<super::state::InputState>().aim
}

fn dir_of(world: &World) -> Vec2 {
    world.resource::<super::state::InputState>().dir
}

/// Every skill lands here, so they all read the same way on screen.
fn cast(world: &mut World, skill: Skill, pos: Vec2, facing: Vec2) {
    match skill {
        Skill::Aegis => with_player(world, |p| p.invuln = p.invuln.max(2.0)),
        Skill::TwinShot => {
            with_player(world, |p| p.overdrive_t = 3.0);
        }
        Skill::Dodge => {
            with_player(world, |p| {
                p.dash_dir = facing;
                p.dash_t = 0.2;
                p.invuln = p.invuln.max(0.35);
            });
            status::clear_bullets(world, true);
        }
        Skill::Blink => {
            with_player(world, |p| {
                p.dash_dir = facing;
                p.dash_t = 0.2;
                p.invuln = p.invuln.max(0.5);
            });
            super::combat::shockwave(world, pos, 60.0, 16.0, 420.0);
        }
        Skill::Storm => {
            super::combat::chain_storm(world, pos, 4, 14.0, Some(Status::Stun));
        }
        Skill::Bastion => {
            with_player(world, |p| p.armor = p.max_armor);
            status::clear_bullets(world, true);
        }
        Skill::Immolate => {
            super::combat::shockwave(world, pos, 150.0, 18.0, 420.0);
            for (entity, _) in super::combat::in_radius(world, pos, 150.0) {
                super::enemies::apply_status(world, entity, Status::Burn);
            }
        }
        Skill::Winter => {
            for (entity, _) in super::combat::in_radius(world, pos, 180.0) {
                super::enemies::apply_status(world, entity, Status::Freeze);
            }
            status::clear_bullets(world, true);
        }
        Skill::Bloodlust => {
            with_player(world, |p| p.overdrive_t = 4.0);
        }
        Skill::Mend => {
            with_player(world, |p| p.hp = (p.hp + 2).min(p.max_hp));
        }
        Skill::Surge => {
            with_player(world, |p| p.overdrive_t = 2.5);
            super::combat::shockwave(world, pos, 90.0, 6.0, 300.0);
        }
    }
}

fn with_player(world: &mut World, edit: impl FnOnce(&mut Player)) {
    let mut q = world.query::<&mut Player>();
    if let Some(mut player) = q.iter_mut(world).next() {
        edit(&mut player);
    }
}

impl Player {
    /// The direction the warrior is looking: the aim if there is one, the walk
    /// if not, so a skill cast while standing still still goes somewhere.
    pub fn facing(&self, aim: Vec2, dir: Vec2) -> Vec2 {
        if aim.length_squared() > 0.04 {
            aim.normalize_or_zero()
        } else if dir.length_squared() > 0.04 {
            dir.normalize_or_zero()
        } else {
            Vec2::new(0.0, -1.0)
        }
    }
}
