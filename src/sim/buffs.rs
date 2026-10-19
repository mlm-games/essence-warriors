//! Buffs: seven slots, a whole run, offered three at a time at the buff rooms.
//! The set is data, so the cards, the HUD and the damage model all read the
//! same numbers, and a build emerges from choices instead of a stat screen.

use bevy_ecs::prelude::*;
use repame_sim::rng::{Rng as _, SimRng};

use super::state::{BUFF_SLOTS, Player, RunState, SfxCue, queue_sfx};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BuffId {
    /// More hearts.
    Vitality,
    /// More armor, and more of it to come back.
    Ironclad,
    /// More energy. The most valuable thing in the game.
    ManaMight,
    /// Crit on everything.
    Keen,
    /// Crit rounds punch through.
    PiercingCrit,
    /// Faster.
    Swiftfoot,
    /// Shots burn.
    Scorch,
    /// Shots freeze.
    Frost,
    /// Shots poison.
    Venom,
    /// One more round per pull.
    Barrel,
    /// One more pierce.
    Drill,
    /// Damage.
    Might,
    /// Attack speed.
    Rapid,
    /// Skill cooldowns tick down faster.
    Cooldown,
    /// Armor comes back the moment it is gone.
    Resilience,
    /// Critting is worth something.
    Vengeance,
    /// A shot that kills pops.
    Cascade,
    /// Damage taken is less.
    Ward,
    /// Energy comes back, slowly, because someone has to break the rule.
    Ember,
}

pub const ALL: [BuffId; 18] = [
    BuffId::Vitality,
    BuffId::Ironclad,
    BuffId::ManaMight,
    BuffId::Keen,
    BuffId::PiercingCrit,
    BuffId::Swiftfoot,
    BuffId::Scorch,
    BuffId::Frost,
    BuffId::Venom,
    BuffId::Barrel,
    BuffId::Drill,
    BuffId::Might,
    BuffId::Rapid,
    BuffId::Cooldown,
    BuffId::Resilience,
    BuffId::Vengeance,
    BuffId::Cascade,
    BuffId::Ward,
];

impl BuffId {
    pub fn name(self) -> &'static str {
        match self {
            Self::Vitality => "VITALITY",
            Self::Ironclad => "IRONCLAD",
            Self::ManaMight => "MANA MIGHT",
            Self::Keen => "KEEN",
            Self::PiercingCrit => "PIERCING CRIT",
            Self::Swiftfoot => "SWIFTFOOT",
            Self::Scorch => "SCORCH",
            Self::Frost => "FROST",
            Self::Venom => "VENOM",
            Self::Barrel => "BARREL",
            Self::Drill => "DRILL",
            Self::Might => "MIGHT",
            Self::Rapid => "RAPID",
            Self::Cooldown => "COOLDOWN",
            Self::Resilience => "RESILIENCE",
            Self::Vengeance => "VENGEANCE",
            Self::Cascade => "CASCADE",
            Self::Ward => "WARD",
            Self::Ember => "EMBER",
        }
    }

    pub fn blurb(self) -> &'static str {
        match self {
            Self::Vitality => "+2 max hearts",
            Self::Ironclad => "+2 max armor",
            Self::ManaMight => "+60 max energy",
            Self::Keen => "+12% crit",
            Self::PiercingCrit => "Critical shots punch through",
            Self::Swiftfoot => "+15% move speed",
            Self::Scorch => "Your shots burn",
            Self::Frost => "Your shots freeze",
            Self::Venom => "Your shots poison",
            Self::Barrel => "+1 shot per pull",
            Self::Drill => "+1 pierce",
            Self::Might => "+25% damage",
            Self::Rapid => "+20% attack speed",
            Self::Cooldown => "Skills recharge faster",
            Self::Resilience => "Armor returns at once",
            Self::Vengeance => "Crits heal you",
            Self::Cascade => "Kills blow up",
            Self::Ward => "-1 damage taken",
            Self::Ember => "Energy trickles back",
        }
    }
}

/// Take the buff into the first free slot. Taking one already held is a no-op,
/// and a full hand simply takes the offer anyway: a choice you did not want is
/// better than no choice.
pub fn apply(world: &mut World, id: BuffId) {
    let taken = {
        let mut q = world.query::<&mut Player>();
        let Some(mut player) = q.iter_mut(world).next() else {
            return;
        };
        if player.has(id) {
            false
        } else {
            match player.buffs.iter().position(|slot| slot.is_none()) {
                Some(slot) => player.buffs[slot] = Some(id),
                None => player.buffs[0] = Some(id),
            }
            match id {
                BuffId::Vitality => {
                    player.max_hp += 2;
                    player.hp += 2;
                }
                BuffId::Ironclad => {
                    player.max_armor += 2;
                    player.armor += 2;
                }
                BuffId::ManaMight => player.essence += 60.0,
                _ => {}
            }
            true
        }
    };
    if taken {
        queue_sfx(world, SfxCue::Buff);
    }
}

/// The three on offer, drawn without repeats from what the run is not already
/// carrying, so an offer is never three of the same idea.
/// What a buff costs. The whole point of one pool is that this number competes
/// with the guns: the dearest buff is most of a full magazine of a good rifle,
/// and the player has to want it more than they want to shoot.
pub fn price(id: BuffId) -> i32 {
    match id {
        BuffId::Vitality | BuffId::Ironclad | BuffId::ManaMight => 70,
        BuffId::Keen | BuffId::PiercingCrit | BuffId::Swiftfoot | BuffId::Rapid => 45,
        BuffId::Scorch | BuffId::Frost | BuffId::Venom | BuffId::Barrel | BuffId::Drill => 55,
        BuffId::Might | BuffId::Cooldown | BuffId::Resilience | BuffId::Ward => 85,
        BuffId::Vengeance | BuffId::Cascade | BuffId::Ember => 110,
    }
}

/// Take a random buff the player does not already hold, paying for it. This is
/// the shrine's Blessing offer, and the only way to get an eighth slot.
pub fn offer_one(world: &mut World) {
    let held: Vec<BuffId> = world
        .query::<&Player>()
        .iter(world)
        .next()
        .map(|player| player.buffs.iter().flatten().copied().collect())
        .unwrap_or_default();
    let pool: Vec<BuffId> = ALL.into_iter().filter(|id| !held.contains(id)).collect();
    if pool.is_empty() {
        return;
    }
    let seed = world.resource::<RunState>().kills as u64 ^ 0x0FFE12;
    let mut rng = SimRng::seeded(seed);
    let id = pool[(rng.unit_f32() * pool.len() as f32) as usize % pool.len()];
    apply(world, id);
}

pub fn offer(world: &mut World, seed: u64) -> [Option<BuffId>; 3] {
    let held: Vec<BuffId> = world
        .query::<&Player>()
        .iter(world)
        .next()
        .map(|player| player.buffs.iter().flatten().copied().collect())
        .unwrap_or_default();
    let pool: Vec<BuffId> = ALL.into_iter().filter(|id| !held.contains(id)).collect();
    let mut out = [None; 3];
    if pool.is_empty() {
        return out;
    }
    let mut rng = SimRng::seeded(seed);
    let mut bag = pool;
    for slot in out.iter_mut() {
        let index = (rng.unit_f32() * bag.len() as f32) as usize % bag.len();
        *slot = Some(bag.remove(index));
    }
    out
}

/// Cooldown reduction, in the same shape the source game uses: the reduction
/// approaches a third no matter how much is stacked.
pub fn cooldown_scale(world: &mut World) -> f32 {
    let cdr = stacks(world, BuffId::Cooldown) as f32 * 25.0;
    1.0 - cdr / (cdr + 100.0)
}

fn stacks(world: &mut World, id: BuffId) -> usize {
    world
        .query::<&Player>()
        .iter(world)
        .next()
        .map(|player| {
            player
                .buffs
                .iter()
                .flatten()
                .filter(|held| **held == id)
                .count()
        })
        .unwrap_or(0)
}

pub fn has(player: &Player, id: BuffId) -> bool {
    player.has(id)
}

pub fn damage_mult(player: &Player) -> f32 {
    1.0 + 0.25
        * player
            .buffs
            .iter()
            .flatten()
            .filter(|buff| **buff == BuffId::Might)
            .count() as f32
}

pub fn period_mult(player: &Player) -> f32 {
    let rapid = player
        .buffs
        .iter()
        .flatten()
        .filter(|buff| **buff == BuffId::Rapid)
        .count() as f32;
    1.0 / (1.0 + 0.20 * rapid)
}

pub fn move_mult(player: &Player) -> f32 {
    1.0 + 0.15
        * player
            .buffs
            .iter()
            .flatten()
            .filter(|buff| **buff == BuffId::Swiftfoot)
            .count() as f32
}

pub fn crit_bonus(player: &Player) -> f32 {
    0.12 * player
        .buffs
        .iter()
        .flatten()
        .filter(|buff| **buff == BuffId::Keen)
        .count() as f32
}

pub fn pellet_bonus(player: &Player) -> u8 {
    player
        .buffs
        .iter()
        .flatten()
        .filter(|buff| **buff == BuffId::Barrel)
        .count() as u8
}

pub fn pierce_bonus(player: &Player) -> i32 {
    player
        .buffs
        .iter()
        .flatten()
        .filter(|buff| **buff == BuffId::Drill)
        .count() as i32
}

pub fn defense(player: &Player) -> i32 {
    player
        .buffs
        .iter()
        .flatten()
        .filter(|buff| **buff == BuffId::Ward)
        .count() as i32
}

/// The elemental buff a build has settled on, if any. Only one bites: a gun
/// cannot burn and freeze the same target usefully.
pub fn element(player: &Player) -> Option<super::status::Status> {
    let has = |id: BuffId| player.has(id);
    if has(BuffId::Scorch) {
        Some(super::status::Status::Burn)
    } else if has(BuffId::Frost) {
        Some(super::status::Status::Freeze)
    } else if has(BuffId::Venom) {
        Some(super::status::Status::Poison)
    } else {
        None
    }
}

/// The energy trickle, the one rule the game otherwise never breaks.
/// Tighter cone. The source gives the Accuracy buff a floor of zero inaccuracy,
/// and the leftover degrees roll into crit, so the two are paid for with each
/// other rather than both being free.
pub fn spread_bonus(player: &Player) -> f32 {
    const ACCURACY: f32 = 10.0;
    if player.buffs.iter().flatten().any(|b| *b == BuffId::Keen) {
        return ACCURACY * buff_scale(player);
    }
    0.0
}

/// Longer arms. Melee range scales with it, which is the only reason a spear
/// ever beats a fist.
pub fn reach_mult(player: &Player) -> f32 {
    if player.buffs.iter().flatten().any(|b| *b == BuffId::Drill) {
        1.5
    } else {
        1.0
    }
}

fn buff_scale(player: &Player) -> f32 {
    if player.buffs.iter().flatten().count() > 3 {
        1.25
    } else {
        1.0
    }
}

pub fn energy_regen(player: &Player, dt: f32) -> f32 {
    if player.has(BuffId::Ember) {
        6.0 * dt
    } else {
        0.0
    }
}

pub fn heal_on_crit(player: &Player) -> bool {
    player.has(BuffId::Vengeance)
}

pub fn cascade(player: &Player) -> bool {
    player.has(BuffId::Cascade)
}

pub fn crit_pierces(player: &Player) -> bool {
    player.has(BuffId::PiercingCrit)
}

pub fn instant_armor(player: &Player) -> bool {
    player.has(BuffId::Resilience)
}

/// Every held buff, for the HUD.
pub fn held(player: &Player) -> Vec<BuffId> {
    player.buffs.iter().flatten().copied().collect()
}

/// How many slots are left to fill.
pub fn free_slots(player: &Player) -> usize {
    BUFF_SLOTS - player.buff_count()
}
