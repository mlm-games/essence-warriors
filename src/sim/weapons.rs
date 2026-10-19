//! Weapons: a table, one row per gun, not a match arm per gun. Every row carries
//! the numbers the source publishes — damage, energy cost, inaccuracy cone, crit
//! chance — plus the attack-pattern family it belongs to and the element it
//! carries. Adding the hundredth gun is a row, not a new code path.
//!
//! Energy is ammunition and never comes back on its own, so a gun is a spending
//! decision made per room rather than a button held down.

use bevy_ecs::prelude::*;
use glam::Vec2;
use serde::{Deserialize, Serialize};

use super::buffs;
use super::enemies::Enemy;
use super::heroes;
use super::state::{Bullet, POP_LIFE, Player, Pops, RunState, SfxCue, WeaponSlot, queue_sfx};
use super::status::Status;
use repame_sim::rng::{Rng as _, SimRng};

pub const COUNT: usize = ALL.len();

/// A gun's family. This is what an attachment is compatible with, and it is what
/// a player reads off a silhouette long before they read the name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Category {
    Pistol,
    Smg,
    Shotgun,
    Rifle,
    Sniper,
    Laser,
    Bow,
    Staff,
    Launcher,
    Cannon,
    Sword,
    Hammer,
    Spear,
    Claw,
    Throwing,
}

pub const CATEGORIES: [Category; 15] = [
    Category::Pistol,
    Category::Smg,
    Category::Shotgun,
    Category::Rifle,
    Category::Sniper,
    Category::Laser,
    Category::Bow,
    Category::Staff,
    Category::Launcher,
    Category::Cannon,
    Category::Sword,
    Category::Hammer,
    Category::Spear,
    Category::Claw,
    Category::Throwing,
];

impl Category {
    pub fn name(self) -> &'static str {
        match self {
            Self::Pistol => "PISTOL",
            Self::Smg => "SMG",
            Self::Shotgun => "SHOTGUN",
            Self::Rifle => "RIFLE",
            Self::Sniper => "SNIPER",
            Self::Laser => "LASER",
            Self::Bow => "BOW",
            Self::Staff => "STAFF",
            Self::Launcher => "LAUNCHER",
            Self::Cannon => "CANNON",
            Self::Sword => "SWORD",
            Self::Hammer => "HAMMER",
            Self::Spear => "SPEAR",
            Self::Claw => "CLAW",
            Self::Throwing => "THROWING",
        }
    }

    pub fn melee(self) -> bool {
        matches!(self, Self::Sword | Self::Hammer | Self::Spear | Self::Claw)
    }
}

/// The four elements. A gun with one trades its critical damage for the status,
/// which is the whole reason an elemental gun and a plain gun of the same
/// damage number are not the same gun.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Element {
    Fire,
    Ice,
    Poison,
    Shock,
}

impl Element {
    pub fn name(self) -> &'static str {
        match self {
            Self::Fire => "FIRE",
            Self::Ice => "ICE",
            Self::Poison => "POISON",
            Self::Shock => "SHOCK",
        }
    }

    pub fn status(self) -> Status {
        match self {
            Self::Fire => Status::Burn,
            Self::Ice => Status::Freeze,
            Self::Poison => Status::Poison,
            Self::Shock => Status::Electrify,
        }
    }
}

pub const ELEMENTS: [Element; 4] = [Element::Fire, Element::Ice, Element::Poison, Element::Shock];

/// Rarity is a property of the gun, not a roll on top of one: a gun's rarity is
/// the colour its name flashes and, more honestly, its chance of existing at
/// all. Seven tiers, and the top two refuse attachments.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Rarity {
    Common,
    Uncommon,
    Rare,
    VeryRare,
    Epic,
    Legendary,
    Mythical,
}

pub const RARITIES: [Rarity; 7] = [
    Rarity::Common,
    Rarity::Uncommon,
    Rarity::Rare,
    Rarity::VeryRare,
    Rarity::Epic,
    Rarity::Legendary,
    Rarity::Mythical,
];

impl Rarity {
    pub fn name(self) -> &'static str {
        match self {
            Self::Common => "COMMON",
            Self::Uncommon => "UNCOMMON",
            Self::Rare => "RARE",
            Self::VeryRare => "VERY RARE",
            Self::Epic => "EPIC",
            Self::Legendary => "LEGENDARY",
            Self::Mythical => "MYTHICAL",
        }
    }

    /// The colour the name flashes on pickup and switch. Encounter chance, not
    /// viability — the source is explicit about that and it is worth keeping
    /// explicit, because a white gun that carries a run is a real thing.
    pub fn colour(self) -> u32 {
        match self {
            Self::Common => 0xFF_FF_FF,
            Self::Uncommon => 0x3D_E2_5A,
            Self::Rare => 0x0E_A5_FF,
            Self::VeryRare => 0xBE_07_C9,
            Self::Epic => 0xFF_8F_01,
            Self::Legendary => 0xE1_1A_1A,
            Self::Mythical => 0xFF_00_AA,
        }
    }

    /// How much of the table is this tier. A tier that scales damage *and* size
    /// but never behaviour, so a legendary Cleaver still plays like a Cleaver.
    pub fn damage(self) -> f32 {
        match self {
            Self::Common => 1.0,
            Self::Uncommon => 1.15,
            Self::Rare => 1.3,
            Self::VeryRare => 1.5,
            Self::Epic => 1.75,
            Self::Legendary => 2.0,
            Self::Mythical => 2.3,
        }
    }

    pub fn size(self) -> f32 {
        match self {
            Self::Common => 1.0,
            Self::Uncommon => 1.08,
            Self::Rare => 1.16,
            Self::VeryRare => 1.24,
            Self::Epic => 1.34,
            Self::Legendary => 1.46,
            Self::Mythical => 1.6,
        }
    }

    /// The share of the drop table this tier owns. The top two are rare enough
    /// that finding one is an event.
    pub fn weight(self) -> f32 {
        match self {
            Self::Common => 0.30,
            Self::Uncommon => 0.26,
            Self::Rare => 0.20,
            Self::VeryRare => 0.13,
            Self::Epic => 0.07,
            Self::Legendary => 0.03,
            Self::Mythical => 0.01,
        }
    }

    pub fn accepts_prop(self) -> bool {
        matches!(
            self,
            Self::Common | Self::Uncommon | Self::Rare | Self::VeryRare | Self::Epic
        )
    }

    /// How many times the gun has to be picked up before the forge takes it.
    pub fn forge_picks(self) -> u32 {
        match self {
            Self::Common => 2,
            Self::Uncommon => 3,
            Self::Rare => 4,
            Self::VeryRare => 6,
            Self::Epic => 8,
            Self::Legendary | Self::Mythical => 10,
        }
    }
}

/// What a critical hit actually does, which is not one rule. The source is
/// specific about this and getting it wrong makes every elemental gun wrong:
/// a plain solid projectile doubles, an elemental one trades the double for the
/// status, a hammer stuns without doubling, splash cannot crit at all but still
/// rolls its status, and a continuous laser never crits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Crit {
    /// Double damage.
    Double,
    /// Status instead of double damage.
    StatusOnly,
    /// No critical at all; the status rolls per hit instead.
    StatusRandom,
    /// Never.
    Never,
}

impl Crit {
    pub fn multiplier(self) -> f32 {
        match self {
            Self::Double => 2.0,
            _ => 1.0,
        }
    }

    /// Does a hit roll for the status independently of crit?
    pub fn per_hit(self) -> bool {
        matches!(self, Self::StatusRandom)
    }

    /// Does a crit apply the status?
    pub fn on_crit(self) -> bool {
        matches!(self, Self::StatusOnly)
    }
}

/// The shape a trigger pull makes. Everything above this is a number; this is
/// the part that has to be code, and there are thirteen of them rather than one
/// per gun.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pattern {
    /// One round.
    Single,
    /// A fixed number with a gap between them.
    Burst { count: u8, gap: f32 },
    /// A cone of pellets.
    Spray { pellets: u8, arc: f32 },
    /// A shot that punches through bodies.
    Rail,
    /// A shell that falls and splashes.
    Lob,
    /// Hitscan. Cannot crit.
    Beam,
    /// Lightning that leaps between bodies.
    Chain { links: u8 },
    /// Every direction at once.
    Radial { arms: u8 },
    /// Ricochets off walls and bodies.
    Bounce { hops: u8 },
    /// Curves at whatever is nearest.
    Homing,
    /// Comes back to the hand.
    Return,
    /// An arc of steel. Clears bullets.
    Swing { arc: f32 },
    /// Hold for damage and crit.
    Charge,
}

pub struct WeaponDef {
    pub id: WeaponId,
    pub name: &'static str,
    pub blurb: &'static str,
    pub category: Category,
    pub rarity: Rarity,
    pub element: Option<Element>,
    /// Damage per bullet or per swing.
    pub damage: f32,
    /// Energy spent per shot.
    pub essence: f32,
    /// Width of the cone in whole degrees; a bullet lands anywhere in it.
    pub inaccuracy: f32,
    /// Per-bullet critical chance, 0..1.
    pub crit: f32,
    /// Trigger pulls per second.
    pub rps: f32,
    pub pattern: Pattern,
    pub speed: f32,
    pub life: f32,
    pub pierce: u8,
    /// Splash radius. Non-zero means splash, which means no criticals.
    pub aoe: f32,
    /// How hard a landed hit shoves.
    pub knock: f32,
    /// Melee reach, in design units. Only melee families set it.
    pub reach: f32,
}

const BASE: WeaponDef = WeaponDef {
    id: WeaponId::Magpin,
    name: "",
    blurb: "",
    category: Category::Pistol,
    rarity: Rarity::Common,
    element: None,
    damage: 3.0,
    essence: 1.0,
    inaccuracy: 5.0,
    crit: 0.05,
    rps: 2.0,
    pattern: Pattern::Single,
    speed: 800.0,
    life: 0.9,
    pierce: 0,
    aoe: 0.0,
    knock: 60.0,
    reach: 46.0,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WeaponId {
    Magpin,
    Hollowpoint,
    Sparkflint,
    Tinderpin,
    Rimebark,
    SerpentKiss,
    VoltDart,
    Kindling,
    WidowsEcho,
    Foxfire,
    Glassking,
    Cadence,
    Cicada,
    Needle,
    Rattle,
    Sizzle,
    Moth,
    Thread,
    Razorwind,
    CinderCycle,
    Halfcut,
    WaspNest,
    StormLace,
    Thistle,
    ColdFront,
    Breaker,
    BoarsWake,
    Frostbite,
    CinderCage,
    VerdantRoar,
    ThunderBay,
    GiantsSigh,
    Moonbreak,
    Hearthrend,
    KingsBellow,
    Longdrift,
    Ironsong,
    Veldt,
    Grasswalker,
    ReefFang,
    Emberline,
    FrostRose,
    HollowGlory,
    Starthorn,
    Oathskin,
    Lance,
    LongHush,
    WintersEnd,
    Pyre,
    Voidspark,
    Silverwake,
    LastWord,
    Wisp,
    Copperwick,
    Prism,
    Spectra,
    Chroma,
    Helios,
    Frostbeam,
    Plasma,
    Novalance,
    Aurora,
    Greenwhisper,
    Hawkeye,
    AshShot,
    RimeShot,
    BileShot,
    StormShot,
    SevenStrands,
    Crowfoot,
    Sunfall,
    HeavensArch,
    ArcRod,
    EmberStaff,
    FrostStaff,
    BileStaff,
    ThunderStaff,
    CometStaff,
    RiftStaff,
    AstralStaff,
    Voidstaff,
    Dawnstaff,
    Mortar,
    Grenadier,
    Firespit,
    IceCap,
    Miasma,
    StormShell,
    Boulder,
    SunkenBell,
    Cannonade,
    Foundry,
    Rimelock,
    WorldBreaker,
    Shank,
    Cleaver,
    FlameEdge,
    FrostEdge,
    SerpentEdge,
    StormEdge,
    DuskBlade,
    HeavensEdge,
    Tap,
    Split,
    Anvil,
    WardensRam,
    ReedLance,
    IronTusk,
    RimeSpear,
    VoidPike,
    Scraper,
    CinderClaw,
    Frostclaw,
    Nightfang,
    Dagger,
    Javelin,
    Boomerang,
    Kunai,
    Shuriken,
    Chakram,
    Tomahawk,
    Moonblade,
}

pub const ALL: [WeaponId; 122] = [
    WeaponId::Magpin,
    WeaponId::Hollowpoint,
    WeaponId::Sparkflint,
    WeaponId::Tinderpin,
    WeaponId::Rimebark,
    WeaponId::SerpentKiss,
    WeaponId::VoltDart,
    WeaponId::Kindling,
    WeaponId::WidowsEcho,
    WeaponId::Foxfire,
    WeaponId::Glassking,
    WeaponId::Cadence,
    WeaponId::Cicada,
    WeaponId::Needle,
    WeaponId::Rattle,
    WeaponId::Sizzle,
    WeaponId::Moth,
    WeaponId::Thread,
    WeaponId::Razorwind,
    WeaponId::CinderCycle,
    WeaponId::Halfcut,
    WeaponId::WaspNest,
    WeaponId::StormLace,
    WeaponId::Thistle,
    WeaponId::ColdFront,
    WeaponId::Breaker,
    WeaponId::BoarsWake,
    WeaponId::Frostbite,
    WeaponId::CinderCage,
    WeaponId::VerdantRoar,
    WeaponId::ThunderBay,
    WeaponId::GiantsSigh,
    WeaponId::Moonbreak,
    WeaponId::Hearthrend,
    WeaponId::KingsBellow,
    WeaponId::Longdrift,
    WeaponId::Ironsong,
    WeaponId::Veldt,
    WeaponId::Grasswalker,
    WeaponId::ReefFang,
    WeaponId::Emberline,
    WeaponId::FrostRose,
    WeaponId::HollowGlory,
    WeaponId::Starthorn,
    WeaponId::Oathskin,
    WeaponId::Lance,
    WeaponId::LongHush,
    WeaponId::WintersEnd,
    WeaponId::Pyre,
    WeaponId::Voidspark,
    WeaponId::Silverwake,
    WeaponId::LastWord,
    WeaponId::Wisp,
    WeaponId::Copperwick,
    WeaponId::Prism,
    WeaponId::Spectra,
    WeaponId::Chroma,
    WeaponId::Helios,
    WeaponId::Frostbeam,
    WeaponId::Plasma,
    WeaponId::Novalance,
    WeaponId::Aurora,
    WeaponId::Greenwhisper,
    WeaponId::Hawkeye,
    WeaponId::AshShot,
    WeaponId::RimeShot,
    WeaponId::BileShot,
    WeaponId::StormShot,
    WeaponId::SevenStrands,
    WeaponId::Crowfoot,
    WeaponId::Sunfall,
    WeaponId::HeavensArch,
    WeaponId::ArcRod,
    WeaponId::EmberStaff,
    WeaponId::FrostStaff,
    WeaponId::BileStaff,
    WeaponId::ThunderStaff,
    WeaponId::CometStaff,
    WeaponId::RiftStaff,
    WeaponId::AstralStaff,
    WeaponId::Voidstaff,
    WeaponId::Dawnstaff,
    WeaponId::Mortar,
    WeaponId::Grenadier,
    WeaponId::Firespit,
    WeaponId::IceCap,
    WeaponId::Miasma,
    WeaponId::StormShell,
    WeaponId::Boulder,
    WeaponId::SunkenBell,
    WeaponId::Cannonade,
    WeaponId::Foundry,
    WeaponId::Rimelock,
    WeaponId::WorldBreaker,
    WeaponId::Shank,
    WeaponId::Cleaver,
    WeaponId::FlameEdge,
    WeaponId::FrostEdge,
    WeaponId::SerpentEdge,
    WeaponId::StormEdge,
    WeaponId::DuskBlade,
    WeaponId::HeavensEdge,
    WeaponId::Tap,
    WeaponId::Split,
    WeaponId::Anvil,
    WeaponId::WardensRam,
    WeaponId::ReedLance,
    WeaponId::IronTusk,
    WeaponId::RimeSpear,
    WeaponId::VoidPike,
    WeaponId::Scraper,
    WeaponId::CinderClaw,
    WeaponId::Frostclaw,
    WeaponId::Nightfang,
    WeaponId::Dagger,
    WeaponId::Javelin,
    WeaponId::Boomerang,
    WeaponId::Kunai,
    WeaponId::Shuriken,
    WeaponId::Chakram,
    WeaponId::Tomahawk,
    WeaponId::Moonblade,
];

pub const DEFS: [WeaponDef; COUNT] = [
    // ---- Pistols ----
    WeaponDef {
        id: WeaponId::Magpin,
        name: "MAGPIN",
        blurb: "One round, one energy, cheap forever.",
        ..BASE
    },
    WeaponDef {
        id: WeaponId::Hollowpoint,
        name: "HOLLOWPOINT",
        blurb: "Heavier round, sharper bite.",
        damage: 4.0,
        rps: 2.2,
        crit: 0.12,
        ..BASE
    },
    WeaponDef {
        id: WeaponId::Sparkflint,
        name: "SPARKFLINT",
        blurb: "Fast and shallow. Ask for help.",
        element: Some(Element::Fire),
        damage: 3.0,
        ..BASE
    },
    WeaponDef {
        id: WeaponId::Tinderpin,
        name: "TINDERPIN",
        blurb: "Hits set what it touches alight.",
        element: Some(Element::Fire),
        damage: 4.0,
        rps: 2.2,
        ..BASE
    },
    WeaponDef {
        id: WeaponId::Rimebark,
        name: "RIMEBARK",
        blurb: "A cold round that stills a body.",
        element: Some(Element::Ice),
        damage: 4.0,
        rps: 2.2,
        ..BASE
    },
    WeaponDef {
        id: WeaponId::SerpentKiss,
        name: "SERPENT KISS",
        blurb: "Venom underneath the round.",
        element: Some(Element::Poison),
        damage: 4.0,
        rps: 2.2,
        ..BASE
    },
    WeaponDef {
        id: WeaponId::VoltDart,
        name: "VOLT DART",
        blurb: "A short circuit that arcs between what is close.",
        element: Some(Element::Shock),
        damage: 4.0,
        rps: 2.4,
        ..BASE
    },
    WeaponDef {
        id: WeaponId::Kindling,
        name: "KINDLING",
        blurb: "Sets alight and keeps climbing.",
        rarity: Rarity::Rare,
        element: Some(Element::Fire),
        damage: 5.0,
        rps: 2.0,
        crit: 0.15,
        ..BASE
    },
    WeaponDef {
        id: WeaponId::WidowsEcho,
        name: "WIDOWS ECHO",
        blurb: "The round outlives the body it went through.",
        rarity: Rarity::VeryRare,
        damage: 6.0,
        rps: 2.0,
        pierce: 1,
        ..BASE
    },
    WeaponDef {
        id: WeaponId::Foxfire,
        name: "FOXFIRE",
        blurb: "Three in a breath, each one burning.",
        rarity: Rarity::Epic,
        element: Some(Element::Fire),
        damage: 5.0,
        essence: 3.0,
        rps: 2.4,
        pattern: Pattern::Burst {
            count: 3,
            gap: 0.07,
        },
        ..BASE
    },
    WeaponDef {
        id: WeaponId::Glassking,
        name: "GLASS KING",
        blurb: "It has a face. It does not help you.",
        rarity: Rarity::Legendary,
        damage: 11.0,
        rps: 3.0,
        crit: 0.30,
        pierce: 2,
        ..BASE
    },
    // ---- SMGs ----
    WeaponDef {
        id: WeaponId::Cadence,
        name: "CADENCE",
        blurb: "Two a second, all day, if energy lasts.",
        damage: 2.0,
        rps: 7.0,
        inaccuracy: 12.0,
        ..BASE
    },
    WeaponDef {
        id: WeaponId::Cicada,
        name: "CICADA",
        blurb: "A sound you stop hearing, and then you are out of energy.",
        damage: 2.0,
        rps: 8.0,
        inaccuracy: 16.0,
        ..BASE
    },
    WeaponDef {
        id: WeaponId::Needle,
        name: "NEEDLE",
        blurb: "Small, fast, unlovely.",
        damage: 2.0,
        rps: 8.5,
        inaccuracy: 18.0,
        ..BASE
    },
    WeaponDef {
        id: WeaponId::Rattle,
        name: "RATTLE",
        blurb: "Fast enough to read as one long noise.",
        damage: 2.0,
        rps: 9.5,
        inaccuracy: 22.0,
        ..BASE
    },
    WeaponDef {
        id: WeaponId::Sizzle,
        name: "SIZZLE",
        blurb: "Every hit already alight.",
        element: Some(Element::Fire),
        damage: 2.0,
        rps: 9.0,
        inaccuracy: 14.0,
        ..BASE
    },
    WeaponDef {
        id: WeaponId::Moth,
        name: "MOTH",
        blurb: "Flies at whatever is nearest.",
        damage: 2.0,
        rps: 8.0,
        inaccuracy: 20.0,
        pattern: Pattern::Homing,
        ..BASE
    },
    WeaponDef {
        id: WeaponId::Thread,
        name: "THREAD",
        blurb: "Stitches through a line of bodies.",
        rarity: Rarity::Rare,
        damage: 3.0,
        rps: 8.0,
        inaccuracy: 14.0,
        pierce: 1,
        ..BASE
    },
    WeaponDef {
        id: WeaponId::Razorwind,
        name: "RAZORWIND",
        blurb: "Two rounds, and they do not stop at the first body.",
        rarity: Rarity::Rare,
        damage: 3.0,
        rps: 9.0,
        inaccuracy: 10.0,
        pierce: 1,
        ..BASE
    },
    WeaponDef {
        id: WeaponId::CinderCycle,
        name: "CINDER CYCLE",
        blurb: "A rain of small fires.",
        rarity: Rarity::VeryRare,
        element: Some(Element::Fire),
        damage: 3.0,
        rps: 10.0,
        inaccuracy: 18.0,
        ..BASE
    },
    WeaponDef {
        id: WeaponId::Halfcut,
        name: "HALFCUT",
        blurb: "Cuts the room in half, loudly.",
        rarity: Rarity::Epic,
        damage: 4.0,
        essence: 2.0,
        rps: 9.0,
        inaccuracy: 20.0,
        ..BASE
    },
    WeaponDef {
        id: WeaponId::WaspNest,
        name: "WASP NEST",
        blurb: "Angers everything it touches.",
        rarity: Rarity::VeryRare,
        element: Some(Element::Poison),
        damage: 2.0,
        rps: 11.0,
        inaccuracy: 26.0,
        ..BASE
    },
    WeaponDef {
        id: WeaponId::StormLace,
        name: "STORM LACE",
        blurb: "Fast, loud, and electric.",
        rarity: Rarity::Legendary,
        element: Some(Element::Shock),
        damage: 3.0,
        essence: 2.0,
        rps: 12.0,
        inaccuracy: 20.0,
        ..BASE
    },
    // ---- Shotguns ----
    WeaponDef {
        id: WeaponId::Thistle,
        name: "THISTLE",
        blurb: "Six pellets, close, brutal.",
        pattern: Pattern::Spray {
            pellets: 6,
            arc: 26.0,
        },
        damage: 3.0,
        essence: 3.0,
        rps: 1.5,
        inaccuracy: 0.0,
        speed: 760.0,
        life: 0.42,
        ..BASE
    },
    WeaponDef {
        id: WeaponId::ColdFront,
        name: "COLD FRONT",
        blurb: "One wide cold sheet.",
        element: Some(Element::Ice),
        pattern: Pattern::Spray {
            pellets: 5,
            arc: 24.0,
        },
        damage: 3.0,
        essence: 3.0,
        rps: 1.6,
        inaccuracy: 0.0,
        speed: 740.0,
        life: 0.4,
        ..BASE
    },
    WeaponDef {
        id: WeaponId::Breaker,
        name: "BREAKER",
        blurb: "Heads, doors, cover.",
        pattern: Pattern::Spray {
            pellets: 5,
            arc: 22.0,
        },
        damage: 3.0,
        essence: 3.0,
        rps: 1.6,
        inaccuracy: 0.0,
        speed: 760.0,
        life: 0.4,
        ..BASE
    },
    WeaponDef {
        id: WeaponId::BoarsWake,
        name: "BOARS WAKE",
        blurb: "A close argument won quickly.",
        pattern: Pattern::Spray {
            pellets: 6,
            arc: 30.0,
        },
        damage: 3.0,
        essence: 4.0,
        rps: 1.5,
        inaccuracy: 0.0,
        speed: 740.0,
        life: 0.38,
        ..BASE
    },
    WeaponDef {
        id: WeaponId::Frostbite,
        name: "FROSTBITE",
        blurb: "Everything in the cone goes still.",
        element: Some(Element::Ice),
        pattern: Pattern::Spray {
            pellets: 6,
            arc: 26.0,
        },
        damage: 4.0,
        essence: 4.0,
        rps: 1.5,
        inaccuracy: 0.0,
        speed: 760.0,
        life: 0.4,
        ..BASE
    },
    WeaponDef {
        id: WeaponId::CinderCage,
        name: "CINDER CAGE",
        blurb: "A cage of fire that closes fast.",
        element: Some(Element::Fire),
        pattern: Pattern::Spray {
            pellets: 6,
            arc: 26.0,
        },
        damage: 4.0,
        essence: 4.0,
        rps: 1.5,
        inaccuracy: 0.0,
        speed: 760.0,
        life: 0.4,
        ..BASE
    },
    WeaponDef {
        id: WeaponId::VerdantRoar,
        name: "VERDANT ROAR",
        blurb: "Venom sprayed wide and left behind.",
        rarity: Rarity::VeryRare,
        element: Some(Element::Poison),
        pattern: Pattern::Spray {
            pellets: 7,
            arc: 28.0,
        },
        damage: 4.0,
        essence: 5.0,
        rps: 1.5,
        inaccuracy: 0.0,
        speed: 760.0,
        life: 0.4,
        ..BASE
    },
    WeaponDef {
        id: WeaponId::ThunderBay,
        name: "THUNDER BAY",
        blurb: "Shocks whatever it does not kill.",
        rarity: Rarity::VeryRare,
        element: Some(Element::Shock),
        pattern: Pattern::Spray {
            pellets: 7,
            arc: 28.0,
        },
        damage: 5.0,
        essence: 5.0,
        rps: 1.6,
        inaccuracy: 0.0,
        speed: 780.0,
        life: 0.4,
        ..BASE
    },
    WeaponDef {
        id: WeaponId::GiantsSigh,
        name: "GIANTS SIGH",
        blurb: "Does what a giant stepping on you does.",
        rarity: Rarity::Epic,
        pattern: Pattern::Spray {
            pellets: 7,
            arc: 32.0,
        },
        damage: 5.0,
        essence: 6.0,
        rps: 1.4,
        inaccuracy: 0.0,
        speed: 780.0,
        life: 0.4,
        ..BASE
    },
    WeaponDef {
        id: WeaponId::Moonbreak,
        name: "MOONBREAK",
        blurb: "Cold enough to bite.",
        rarity: Rarity::Legendary,
        element: Some(Element::Ice),
        pattern: Pattern::Spray {
            pellets: 8,
            arc: 30.0,
        },
        damage: 6.0,
        essence: 6.0,
        rps: 1.5,
        inaccuracy: 0.0,
        speed: 800.0,
        life: 0.42,
        ..BASE
    },
    WeaponDef {
        id: WeaponId::KingsBellow,
        name: "KINGS BELLOW",
        blurb: "A king's greeting, delivered all at once.",
        rarity: Rarity::Legendary,
        pattern: Pattern::Spray {
            pellets: 9,
            arc: 32.0,
        },
        damage: 7.0,
        essence: 7.0,
        rps: 1.4,
        inaccuracy: 0.0,
        speed: 820.0,
        life: 0.42,
        ..BASE
    },
    WeaponDef {
        id: WeaponId::Hearthrend,
        name: "HEARTHREND",
        blurb: "Warm. Then very warm.",
        rarity: Rarity::Legendary,
        element: Some(Element::Fire),
        pattern: Pattern::Spray {
            pellets: 8,
            arc: 30.0,
        },
        damage: 6.0,
        essence: 6.0,
        rps: 1.5,
        inaccuracy: 0.0,
        speed: 800.0,
        life: 0.42,
        ..BASE
    },
    // ---- Rifles ----
    WeaponDef {
        id: WeaponId::Longdrift,
        name: "LONGDRIFT",
        blurb: "One round that travels.",
        damage: 5.0,
        rps: 3.0,
        inaccuracy: 8.0,
        ..BASE
    },
    WeaponDef {
        id: WeaponId::Ironsong,
        name: "IRONSONG",
        blurb: "Heavier, slower, more honest.",
        damage: 6.0,
        rps: 2.6,
        inaccuracy: 6.0,
        ..BASE
    },
    WeaponDef {
        id: WeaponId::Veldt,
        name: "VELDT",
        blurb: "Steady, patient, expensive in energy.",
        rarity: Rarity::Uncommon,
        damage: 6.0,
        essence: 2.0,
        rps: 3.2,
        inaccuracy: 7.0,
        ..BASE
    },
    WeaponDef {
        id: WeaponId::Grasswalker,
        name: "GRASSWALKER",
        blurb: "Accurate enough to pick a body.",
        rarity: Rarity::Uncommon,
        damage: 7.0,
        essence: 2.0,
        rps: 2.8,
        inaccuracy: 5.0,
        ..BASE
    },
    WeaponDef {
        id: WeaponId::ReefFang,
        name: "REEF FANG",
        blurb: "Venom on the point.",
        rarity: Rarity::Rare,
        element: Some(Element::Poison),
        damage: 7.0,
        essence: 2.0,
        rps: 3.0,
        inaccuracy: 6.0,
        ..BASE
    },
    WeaponDef {
        id: WeaponId::Emberline,
        name: "EMBERLINE",
        blurb: "Traces a burning line.",
        rarity: Rarity::Rare,
        element: Some(Element::Fire),
        damage: 7.0,
        essence: 2.0,
        rps: 3.0,
        inaccuracy: 6.0,
        ..BASE
    },
    WeaponDef {
        id: WeaponId::FrostRose,
        name: "FROST ROSE",
        blurb: "Slow, crystalline, very cold.",
        rarity: Rarity::VeryRare,
        element: Some(Element::Ice),
        damage: 8.0,
        essence: 3.0,
        rps: 2.4,
        inaccuracy: 3.0,
        crit: 0.20,
        ..BASE
    },
    WeaponDef {
        id: WeaponId::HollowGlory,
        name: "HOLLOW GLORY",
        blurb: "Through the first, and the one behind it.",
        rarity: Rarity::VeryRare,
        damage: 9.0,
        essence: 3.0,
        rps: 2.2,
        inaccuracy: 4.0,
        pierce: 2,
        ..BASE
    },
    WeaponDef {
        id: WeaponId::Starthorn,
        name: "STARTHORN",
        blurb: "Three quick shocks.",
        rarity: Rarity::Epic,
        element: Some(Element::Shock),
        damage: 8.0,
        essence: 3.0,
        rps: 3.0,
        inaccuracy: 8.0,
        pattern: Pattern::Burst {
            count: 3,
            gap: 0.08,
        },
        ..BASE
    },
    WeaponDef {
        id: WeaponId::Oathskin,
        name: "OATHSKIN",
        blurb: "Punches through everything you point it at.",
        rarity: Rarity::Legendary,
        damage: 12.0,
        essence: 3.0,
        rps: 2.0,
        inaccuracy: 0.0,
        pierce: 3,
        ..BASE
    },
    // ---- Snipers ----
    WeaponDef {
        id: WeaponId::Lance,
        name: "LANCE",
        blurb: "A rail of light through three bodies.",
        pattern: Pattern::Rail,
        damage: 11.0,
        essence: 4.0,
        rps: 1.0,
        inaccuracy: 0.0,
        speed: 1250.0,
        life: 1.0,
        pierce: 3,
        ..BASE
    },
    WeaponDef {
        id: WeaponId::LongHush,
        name: "LONG HUSH",
        blurb: "The room goes quiet.",
        rarity: Rarity::Uncommon,
        pattern: Pattern::Rail,
        damage: 11.0,
        essence: 4.0,
        rps: 0.9,
        inaccuracy: 0.0,
        speed: 1300.0,
        life: 1.0,
        pierce: 3,
        ..BASE
    },
    WeaponDef {
        id: WeaponId::WintersEnd,
        name: "WINTERS END",
        blurb: "Cold, and it arrives before the body does.",
        rarity: Rarity::Rare,
        element: Some(Element::Ice),
        pattern: Pattern::Rail,
        damage: 12.0,
        essence: 4.0,
        rps: 0.9,
        inaccuracy: 0.0,
        speed: 1350.0,
        life: 1.0,
        pierce: 3,
        ..BASE
    },
    WeaponDef {
        id: WeaponId::Pyre,
        name: "PYRE",
        blurb: "A burning thread.",
        rarity: Rarity::Rare,
        element: Some(Element::Fire),
        pattern: Pattern::Rail,
        damage: 13.0,
        essence: 5.0,
        rps: 0.8,
        inaccuracy: 0.0,
        speed: 1350.0,
        life: 1.0,
        pierce: 2,
        ..BASE
    },
    WeaponDef {
        id: WeaponId::Voidspark,
        name: "VOIDSPARK",
        blurb: "Shock thrown far and hard.",
        rarity: Rarity::VeryRare,
        element: Some(Element::Shock),
        pattern: Pattern::Rail,
        damage: 12.0,
        essence: 5.0,
        rps: 1.0,
        inaccuracy: 0.0,
        speed: 1400.0,
        life: 1.0,
        pierce: 3,
        ..BASE
    },
    WeaponDef {
        id: WeaponId::Silverwake,
        name: "SILVERWAKE",
        blurb: "Four bodies, one pull.",
        rarity: Rarity::Epic,
        pattern: Pattern::Rail,
        damage: 16.0,
        essence: 5.0,
        rps: 0.9,
        inaccuracy: 0.0,
        speed: 1500.0,
        life: 1.1,
        pierce: 4,
        ..BASE
    },
    WeaponDef {
        id: WeaponId::LastWord,
        name: "LAST WORD",
        blurb: "It is the last thing in the room that moves.",
        rarity: Rarity::Legendary,
        pattern: Pattern::Rail,
        damage: 22.0,
        essence: 6.0,
        rps: 0.7,
        inaccuracy: 0.0,
        speed: 1700.0,
        life: 1.2,
        pierce: 5,
        ..BASE
    },
    // ---- Lasers ----
    WeaponDef {
        id: WeaponId::Wisp,
        name: "WISP",
        blurb: "A thread of light. Never crits.",
        category: Category::Laser,
        pattern: Pattern::Beam,
        damage: 1.0,
        essence: 0.0,
        rps: 4.0,
        speed: 0.0,
        life: 0.0,
        ..BASE
    },
    WeaponDef {
        id: WeaponId::Copperwick,
        name: "COPPERWICK",
        blurb: "Cheap light, thin light.",
        category: Category::Laser,
        pattern: Pattern::Beam,
        damage: 1.0,
        essence: 0.0,
        rps: 6.0,
        speed: 0.0,
        life: 0.0,
        ..BASE
    },
    WeaponDef {
        id: WeaponId::Prism,
        name: "PRISM",
        blurb: "Two beams, one pull.",
        rarity: Rarity::Uncommon,
        category: Category::Laser,
        pattern: Pattern::Beam,
        damage: 2.0,
        essence: 0.0,
        rps: 5.0,
        speed: 0.0,
        life: 0.0,
        ..BASE
    },
    WeaponDef {
        id: WeaponId::Spectra,
        name: "SPECTRA",
        blurb: "Light that behaves like a blade.",
        rarity: Rarity::Rare,
        category: Category::Laser,
        pattern: Pattern::Beam,
        damage: 3.0,
        essence: 1.0,
        rps: 5.0,
        speed: 0.0,
        life: 0.0,
        ..BASE
    },
    WeaponDef {
        id: WeaponId::Chroma,
        name: "CHROMA",
        blurb: "Seven colours, all of them hot.",
        rarity: Rarity::VeryRare,
        category: Category::Laser,
        pattern: Pattern::Beam,
        damage: 3.0,
        essence: 1.0,
        rps: 8.0,
        speed: 0.0,
        life: 0.0,
        ..BASE
    },
    WeaponDef {
        id: WeaponId::Helios,
        name: "HELIOS",
        blurb: "A burning beam.",
        rarity: Rarity::Rare,
        category: Category::Laser,
        element: Some(Element::Fire),
        pattern: Pattern::Beam,
        damage: 2.0,
        essence: 1.0,
        rps: 4.0,
        speed: 0.0,
        life: 0.0,
        ..BASE
    },
    WeaponDef {
        id: WeaponId::Frostbeam,
        name: "FROSTBEAM",
        blurb: "A beam that leaves things cold.",
        rarity: Rarity::Rare,
        category: Category::Laser,
        element: Some(Element::Ice),
        pattern: Pattern::Beam,
        damage: 2.0,
        essence: 1.0,
        rps: 4.0,
        speed: 0.0,
        life: 0.0,
        ..BASE
    },
    WeaponDef {
        id: WeaponId::Plasma,
        name: "PLASMA",
        blurb: "Hotter than it has any right to be.",
        rarity: Rarity::Epic,
        category: Category::Laser,
        element: Some(Element::Shock),
        pattern: Pattern::Beam,
        damage: 3.0,
        essence: 1.0,
        rps: 7.0,
        speed: 0.0,
        life: 0.0,
        ..BASE
    },
    WeaponDef {
        id: WeaponId::Novalance,
        name: "NOVA LANCE",
        blurb: "A lance of light with reach.",
        rarity: Rarity::Epic,
        category: Category::Laser,
        pattern: Pattern::Beam,
        damage: 4.0,
        essence: 1.0,
        rps: 5.0,
        speed: 0.0,
        life: 0.0,
        pierce: 2,
        ..BASE
    },
    WeaponDef {
        id: WeaponId::Aurora,
        name: "AURORA",
        blurb: "Sky-wide, room-wide.",
        rarity: Rarity::Legendary,
        category: Category::Laser,
        pattern: Pattern::Beam,
        damage: 5.0,
        essence: 1.0,
        rps: 8.0,
        speed: 0.0,
        life: 0.0,
        pierce: 1,
        ..BASE
    },
    // ---- Bows ----
    WeaponDef {
        id: WeaponId::Greenwhisper,
        name: "GREENWHISPER",
        blurb: "Hold for the far shot.",
        category: Category::Bow,
        pattern: Pattern::Charge,
        damage: 4.0,
        essence: 1.0,
        rps: 1.0,
        inaccuracy: 3.0,
        speed: 900.0,
        life: 1.2,
        ..BASE
    },
    WeaponDef {
        id: WeaponId::Hawkeye,
        name: "HAWKEYE",
        blurb: "Held longer, lands harder.",
        category: Category::Bow,
        pattern: Pattern::Charge,
        damage: 5.0,
        essence: 1.0,
        rps: 1.0,
        inaccuracy: 3.0,
        speed: 900.0,
        life: 1.2,
        crit: 0.10,
        ..BASE
    },
    WeaponDef {
        id: WeaponId::AshShot,
        name: "ASH SHOT",
        blurb: "Arrows that leave fire where they land.",
        rarity: Rarity::Uncommon,
        category: Category::Bow,
        element: Some(Element::Fire),
        pattern: Pattern::Charge,
        damage: 5.0,
        essence: 2.0,
        rps: 1.0,
        inaccuracy: 3.0,
        speed: 900.0,
        life: 1.2,
        ..BASE
    },
    WeaponDef {
        id: WeaponId::RimeShot,
        name: "RIME SHOT",
        blurb: "Arrows that leave ice.",
        rarity: Rarity::Uncommon,
        category: Category::Bow,
        element: Some(Element::Ice),
        pattern: Pattern::Charge,
        damage: 5.0,
        essence: 2.0,
        rps: 1.0,
        inaccuracy: 3.0,
        speed: 900.0,
        life: 1.2,
        ..BASE
    },
    WeaponDef {
        id: WeaponId::BileShot,
        name: "BILE SHOT",
        blurb: "Arrows that leave something worse.",
        rarity: Rarity::Rare,
        category: Category::Bow,
        element: Some(Element::Poison),
        pattern: Pattern::Charge,
        damage: 6.0,
        essence: 2.0,
        rps: 1.0,
        inaccuracy: 3.0,
        speed: 950.0,
        life: 1.3,
        ..BASE
    },
    WeaponDef {
        id: WeaponId::StormShot,
        name: "STORM SHOT",
        blurb: "Arrows that talk to the sky.",
        rarity: Rarity::Rare,
        category: Category::Bow,
        element: Some(Element::Shock),
        pattern: Pattern::Charge,
        damage: 6.0,
        essence: 2.0,
        rps: 1.0,
        inaccuracy: 3.0,
        speed: 950.0,
        life: 1.3,
        ..BASE
    },
    WeaponDef {
        id: WeaponId::SevenStrands,
        name: "SEVEN STRANDS",
        blurb: "Seven arrows, one draw.",
        rarity: Rarity::VeryRare,
        category: Category::Bow,
        pattern: Pattern::Charge,
        damage: 7.0,
        essence: 3.0,
        rps: 0.9,
        inaccuracy: 4.0,
        speed: 950.0,
        life: 1.3,
        ..BASE
    },
    WeaponDef {
        id: WeaponId::Crowfoot,
        name: "CROWFOOT",
        blurb: "A wide, spiteful shot.",
        rarity: Rarity::Epic,
        category: Category::Bow,
        pattern: Pattern::Charge,
        damage: 8.0,
        essence: 3.0,
        rps: 0.9,
        inaccuracy: 5.0,
        speed: 950.0,
        life: 1.3,
        ..BASE
    },
    WeaponDef {
        id: WeaponId::Sunfall,
        name: "SUNFALL",
        blurb: "Falls like light, burns like it too.",
        rarity: Rarity::Epic,
        category: Category::Bow,
        element: Some(Element::Fire),
        pattern: Pattern::Charge,
        damage: 9.0,
        essence: 4.0,
        rps: 0.9,
        inaccuracy: 4.0,
        speed: 1000.0,
        life: 1.3,
        ..BASE
    },
    WeaponDef {
        id: WeaponId::HeavensArch,
        name: "HEAVENS ARCH",
        blurb: "The whole sky in one draw.",
        rarity: Rarity::Legendary,
        category: Category::Bow,
        pattern: Pattern::Charge,
        damage: 12.0,
        essence: 4.0,
        rps: 0.8,
        inaccuracy: 3.0,
        speed: 1100.0,
        life: 1.4,
        ..BASE
    },
    // ---- Staves ----
    WeaponDef {
        id: WeaponId::ArcRod,
        name: "ARC ROD",
        blurb: "Lightning that leaps close to close.",
        rarity: Rarity::Rare,
        category: Category::Staff,
        element: Some(Element::Shock),
        pattern: Pattern::Chain { links: 3 },
        essence: 6.0,
        rps: 1.4,
        ..BASE
    },
    WeaponDef {
        id: WeaponId::EmberStaff,
        name: "EMBER STAFF",
        blurb: "A ring of fire.",
        rarity: Rarity::Uncommon,
        category: Category::Staff,
        element: Some(Element::Fire),
        pattern: Pattern::Radial { arms: 8 },
        damage: 4.0,
        essence: 5.0,
        rps: 1.0,
        speed: 620.0,
        life: 0.9,
        ..BASE
    },
    WeaponDef {
        id: WeaponId::FrostStaff,
        name: "FROST STAFF",
        blurb: "A ring of cold.",
        rarity: Rarity::Uncommon,
        category: Category::Staff,
        element: Some(Element::Ice),
        pattern: Pattern::Radial { arms: 8 },
        damage: 4.0,
        essence: 5.0,
        rps: 1.0,
        speed: 620.0,
        life: 0.9,
        ..BASE
    },
    WeaponDef {
        id: WeaponId::BileStaff,
        name: "BILE STAFF",
        blurb: "A ring of venom.",
        rarity: Rarity::Rare,
        category: Category::Staff,
        element: Some(Element::Poison),
        pattern: Pattern::Radial { arms: 10 },
        damage: 5.0,
        essence: 6.0,
        rps: 1.0,
        speed: 640.0,
        life: 0.9,
        ..BASE
    },
    WeaponDef {
        id: WeaponId::ThunderStaff,
        name: "THUNDER STAFF",
        blurb: "A ring that keeps moving after it lands.",
        rarity: Rarity::Rare,
        category: Category::Staff,
        element: Some(Element::Shock),
        pattern: Pattern::Radial { arms: 10 },
        damage: 5.0,
        essence: 6.0,
        rps: 1.0,
        speed: 640.0,
        life: 0.9,
        ..BASE
    },
    WeaponDef {
        id: WeaponId::CometStaff,
        name: "COMET STAFF",
        blurb: "Three lights that find their own way.",
        rarity: Rarity::VeryRare,
        category: Category::Staff,
        element: Some(Element::Fire),
        pattern: Pattern::Homing,
        damage: 6.0,
        essence: 6.0,
        rps: 1.2,
        speed: 500.0,
        life: 1.6,
        ..BASE
    },
    WeaponDef {
        id: WeaponId::RiftStaff,
        name: "RIFT STAFF",
        blurb: "Leaps four bodies, then closes.",
        rarity: Rarity::VeryRare,
        category: Category::Staff,
        element: Some(Element::Shock),
        pattern: Pattern::Chain { links: 4 },
        essence: 8.0,
        rps: 1.2,
        ..BASE
    },
    WeaponDef {
        id: WeaponId::AstralStaff,
        name: "ASTRAL STAFF",
        blurb: "Orbs that follow the nearest trouble.",
        rarity: Rarity::Epic,
        category: Category::Staff,
        pattern: Pattern::Homing,
        damage: 7.0,
        essence: 7.0,
        rps: 1.2,
        speed: 460.0,
        life: 1.8,
        ..BASE
    },
    WeaponDef {
        id: WeaponId::Voidstaff,
        name: "VOIDSTAFF",
        blurb: "Everything at once, everywhere.",
        rarity: Rarity::Legendary,
        category: Category::Staff,
        pattern: Pattern::Radial { arms: 14 },
        damage: 7.0,
        essence: 8.0,
        rps: 0.9,
        speed: 680.0,
        life: 0.9,
        ..BASE
    },
    WeaponDef {
        id: WeaponId::Dawnstaff,
        name: "DAWNSTAFF",
        blurb: "A blade of light, held out straight.",
        rarity: Rarity::Epic,
        category: Category::Staff,
        pattern: Pattern::Beam,
        damage: 4.0,
        essence: 2.0,
        rps: 4.0,
        speed: 0.0,
        life: 0.0,
        pierce: 1,
        ..BASE
    },
    // ---- Launchers ----
    WeaponDef {
        id: WeaponId::Mortar,
        name: "MORTAR",
        blurb: "A lobbed shell. Big splash, slow swing.",
        category: Category::Launcher,
        pattern: Pattern::Lob,
        damage: 20.0,
        essence: 8.0,
        rps: 0.6,
        inaccuracy: 4.0,
        speed: 520.0,
        life: 1.1,
        aoe: 96.0,
        ..BASE
    },
    WeaponDef {
        id: WeaponId::Grenadier,
        name: "GRENADIER",
        blurb: "Small, hot, everywhere.",
        category: Category::Launcher,
        element: Some(Element::Fire),
        pattern: Pattern::Lob,
        damage: 12.0,
        essence: 5.0,
        rps: 1.0,
        inaccuracy: 8.0,
        speed: 560.0,
        life: 1.0,
        aoe: 72.0,
        ..BASE
    },
    WeaponDef {
        id: WeaponId::Firespit,
        name: "FIRESPIT",
        blurb: "A splash of fire.",
        rarity: Rarity::Uncommon,
        category: Category::Launcher,
        element: Some(Element::Fire),
        pattern: Pattern::Lob,
        damage: 14.0,
        essence: 5.0,
        rps: 0.9,
        inaccuracy: 6.0,
        speed: 580.0,
        life: 1.0,
        aoe: 80.0,
        ..BASE
    },
    WeaponDef {
        id: WeaponId::IceCap,
        name: "ICE CAP",
        blurb: "A splash of cold that stays.",
        rarity: Rarity::Uncommon,
        category: Category::Launcher,
        element: Some(Element::Ice),
        pattern: Pattern::Lob,
        damage: 14.0,
        essence: 5.0,
        rps: 0.9,
        inaccuracy: 6.0,
        speed: 580.0,
        life: 1.0,
        aoe: 80.0,
        ..BASE
    },
    WeaponDef {
        id: WeaponId::Miasma,
        name: "MIASMA",
        blurb: "A splash of something you do not want to stand in.",
        rarity: Rarity::Rare,
        category: Category::Launcher,
        element: Some(Element::Poison),
        pattern: Pattern::Lob,
        damage: 16.0,
        essence: 6.0,
        rps: 0.9,
        inaccuracy: 8.0,
        speed: 580.0,
        life: 1.0,
        aoe: 88.0,
        ..BASE
    },
    WeaponDef {
        id: WeaponId::StormShell,
        name: "STORM SHELL",
        blurb: "A splash of noise.",
        rarity: Rarity::Rare,
        category: Category::Launcher,
        element: Some(Element::Shock),
        pattern: Pattern::Lob,
        damage: 16.0,
        essence: 6.0,
        rps: 0.9,
        inaccuracy: 8.0,
        speed: 580.0,
        life: 1.0,
        aoe: 88.0,
        ..BASE
    },
    WeaponDef {
        id: WeaponId::Boulder,
        name: "BOULDER",
        blurb: "A very large, very slow answer.",
        rarity: Rarity::VeryRare,
        category: Category::Launcher,
        pattern: Pattern::Lob,
        damage: 26.0,
        essence: 8.0,
        rps: 0.7,
        inaccuracy: 6.0,
        speed: 500.0,
        life: 1.2,
        aoe: 110.0,
        ..BASE
    },
    WeaponDef {
        id: WeaponId::SunkenBell,
        name: "SUNKEN BELL",
        blurb: "Rings once, under everything.",
        rarity: Rarity::Epic,
        category: Category::Launcher,
        pattern: Pattern::Lob,
        damage: 30.0,
        essence: 9.0,
        rps: 0.6,
        inaccuracy: 5.0,
        speed: 520.0,
        life: 1.3,
        aoe: 120.0,
        ..BASE
    },
    // ---- Cannons ----
    WeaponDef {
        id: WeaponId::Cannonade,
        name: "CANNONADE",
        blurb: "One enormous argument.",
        category: Category::Cannon,
        pattern: Pattern::Lob,
        damage: 24.0,
        essence: 7.0,
        rps: 0.5,
        inaccuracy: 3.0,
        speed: 540.0,
        life: 1.1,
        aoe: 104.0,
        ..BASE
    },
    WeaponDef {
        id: WeaponId::Foundry,
        name: "FOUNDRY",
        blurb: "It used to be a building.",
        rarity: Rarity::Rare,
        category: Category::Cannon,
        element: Some(Element::Fire),
        pattern: Pattern::Lob,
        damage: 28.0,
        essence: 8.0,
        rps: 0.55,
        inaccuracy: 4.0,
        speed: 540.0,
        life: 1.1,
        aoe: 112.0,
        ..BASE
    },
    WeaponDef {
        id: WeaponId::Rimelock,
        name: "RIMELOCK",
        blurb: "Cold enough to stop a thing mid-step.",
        rarity: Rarity::Rare,
        category: Category::Cannon,
        element: Some(Element::Ice),
        pattern: Pattern::Lob,
        damage: 28.0,
        essence: 8.0,
        rps: 0.55,
        inaccuracy: 4.0,
        speed: 540.0,
        life: 1.1,
        aoe: 112.0,
        ..BASE
    },
    WeaponDef {
        id: WeaponId::WorldBreaker,
        name: "WORLD BREAKER",
        blurb: "Does what it says on it.",
        rarity: Rarity::Legendary,
        category: Category::Cannon,
        pattern: Pattern::Lob,
        damage: 40.0,
        essence: 12.0,
        rps: 0.5,
        inaccuracy: 4.0,
        speed: 560.0,
        life: 1.2,
        aoe: 130.0,
        ..BASE
    },
    // ---- Swords ----
    WeaponDef {
        id: WeaponId::Shank,
        name: "SHANK",
        blurb: "Short, quick, clears bullets.",
        category: Category::Sword,
        pattern: Pattern::Swing { arc: 100.0 },
        damage: 5.0,
        essence: 0.0,
        rps: 3.0,
        reach: 44.0,
        ..BASE
    },
    WeaponDef {
        id: WeaponId::Cleaver,
        name: "CLEAVER",
        blurb: "Wide and unsubtle.",
        category: Category::Sword,
        pattern: Pattern::Swing { arc: 120.0 },
        damage: 6.0,
        essence: 0.0,
        rps: 2.2,
        reach: 50.0,
        ..BASE
    },
    WeaponDef {
        id: WeaponId::FlameEdge,
        name: "FLAME EDGE",
        blurb: "Sets alight what it opens.",
        rarity: Rarity::Uncommon,
        category: Category::Sword,
        element: Some(Element::Fire),
        pattern: Pattern::Swing { arc: 120.0 },
        damage: 7.0,
        essence: 0.0,
        rps: 2.2,
        reach: 52.0,
        ..BASE
    },
    WeaponDef {
        id: WeaponId::FrostEdge,
        name: "FROST EDGE",
        blurb: "Leaves things standing still.",
        rarity: Rarity::Uncommon,
        category: Category::Sword,
        element: Some(Element::Ice),
        pattern: Pattern::Swing { arc: 120.0 },
        damage: 7.0,
        essence: 0.0,
        rps: 2.2,
        reach: 52.0,
        ..BASE
    },
    WeaponDef {
        id: WeaponId::SerpentEdge,
        name: "SERPENT EDGE",
        blurb: "Poison runs down the blade.",
        rarity: Rarity::Rare,
        category: Category::Sword,
        element: Some(Element::Poison),
        pattern: Pattern::Swing { arc: 130.0 },
        damage: 9.0,
        essence: 0.0,
        rps: 2.0,
        reach: 56.0,
        ..BASE
    },
    WeaponDef {
        id: WeaponId::StormEdge,
        name: "STORM EDGE",
        blurb: "Rings, then arcs.",
        rarity: Rarity::Rare,
        category: Category::Sword,
        element: Some(Element::Shock),
        pattern: Pattern::Swing { arc: 130.0 },
        damage: 9.0,
        essence: 0.0,
        rps: 2.0,
        reach: 56.0,
        ..BASE
    },
    WeaponDef {
        id: WeaponId::DuskBlade,
        name: "DUSK BLADE",
        blurb: "Cuts through a line of bodies.",
        rarity: Rarity::Epic,
        category: Category::Sword,
        pattern: Pattern::Swing { arc: 150.0 },
        damage: 11.0,
        essence: 0.0,
        rps: 2.0,
        reach: 62.0,
        pierce: 2,
        ..BASE
    },
    WeaponDef {
        id: WeaponId::HeavensEdge,
        name: "HEAVENS EDGE",
        blurb: "Where it swings, nothing continues.",
        rarity: Rarity::Legendary,
        category: Category::Sword,
        pattern: Pattern::Swing { arc: 180.0 },
        damage: 14.0,
        essence: 0.0,
        rps: 2.0,
        reach: 68.0,
        pierce: 3,
        ..BASE
    },
    // ---- Hammers ----
    WeaponDef {
        id: WeaponId::Tap,
        name: "TAP",
        blurb: "A stiff crit rings a body.",
        category: Category::Hammer,
        pattern: Pattern::Swing { arc: 100.0 },
        damage: 6.0,
        essence: 0.0,
        rps: 1.6,
        reach: 46.0,
        ..BASE
    },
    WeaponDef {
        id: WeaponId::Split,
        name: "SPLIT",
        blurb: "Wide, slow, and it rings.",
        rarity: Rarity::Uncommon,
        category: Category::Hammer,
        pattern: Pattern::Swing { arc: 120.0 },
        damage: 8.0,
        essence: 0.0,
        rps: 1.4,
        reach: 52.0,
        ..BASE
    },
    WeaponDef {
        id: WeaponId::Anvil,
        name: "ANVIL",
        blurb: "Nobody swings this quickly.",
        rarity: Rarity::Rare,
        category: Category::Hammer,
        pattern: Pattern::Swing { arc: 140.0 },
        damage: 12.0,
        essence: 0.0,
        rps: 1.1,
        reach: 58.0,
        ..BASE
    },
    WeaponDef {
        id: WeaponId::WardensRam,
        name: "WARDENS RAM",
        blurb: "One swing, one very long pause.",
        rarity: Rarity::Legendary,
        category: Category::Hammer,
        pattern: Pattern::Swing { arc: 170.0 },
        damage: 18.0,
        essence: 0.0,
        rps: 0.9,
        reach: 66.0,
        ..BASE
    },
    // ---- Spears ----
    WeaponDef {
        id: WeaponId::ReedLance,
        name: "REED LANCE",
        blurb: "Reach first.",
        category: Category::Spear,
        pattern: Pattern::Swing { arc: 60.0 },
        damage: 5.0,
        essence: 0.0,
        rps: 2.6,
        reach: 62.0,
        ..BASE
    },
    WeaponDef {
        id: WeaponId::IronTusk,
        name: "IRON TUSK",
        blurb: "A long line of iron.",
        rarity: Rarity::Uncommon,
        category: Category::Spear,
        pattern: Pattern::Swing { arc: 70.0 },
        damage: 7.0,
        essence: 0.0,
        rps: 2.4,
        reach: 70.0,
        pierce: 1,
        ..BASE
    },
    WeaponDef {
        id: WeaponId::RimeSpear,
        name: "RIME SPEAR",
        blurb: "Long reach, longer cold.",
        rarity: Rarity::Rare,
        category: Category::Spear,
        element: Some(Element::Ice),
        pattern: Pattern::Swing { arc: 70.0 },
        damage: 9.0,
        essence: 0.0,
        rps: 2.2,
        reach: 74.0,
        pierce: 1,
        ..BASE
    },
    WeaponDef {
        id: WeaponId::VoidPike,
        name: "VOID PIKE",
        blurb: "The far end of a very bad idea.",
        rarity: Rarity::Epic,
        category: Category::Spear,
        element: Some(Element::Shock),
        pattern: Pattern::Swing { arc: 90.0 },
        damage: 12.0,
        essence: 0.0,
        rps: 2.2,
        reach: 80.0,
        pierce: 2,
        ..BASE
    },
    // ---- Claws ----
    WeaponDef {
        id: WeaponId::Scraper,
        name: "SCRAPER",
        blurb: "Fast, short, unglamorous.",
        category: Category::Claw,
        pattern: Pattern::Swing { arc: 70.0 },
        damage: 3.0,
        essence: 0.0,
        rps: 4.0,
        reach: 38.0,
        ..BASE
    },
    WeaponDef {
        id: WeaponId::CinderClaw,
        name: "CINDER CLAW",
        blurb: "Leaves a burning smear.",
        rarity: Rarity::Uncommon,
        category: Category::Claw,
        element: Some(Element::Fire),
        pattern: Pattern::Swing { arc: 80.0 },
        damage: 4.0,
        essence: 0.0,
        rps: 4.0,
        reach: 40.0,
        ..BASE
    },
    WeaponDef {
        id: WeaponId::Frostclaw,
        name: "FROSTCLAW",
        blurb: "Grabs cold and leaves it.",
        rarity: Rarity::Rare,
        category: Category::Claw,
        element: Some(Element::Ice),
        pattern: Pattern::Swing { arc: 90.0 },
        damage: 5.0,
        essence: 0.0,
        rps: 4.2,
        reach: 44.0,
        pierce: 1,
        ..BASE
    },
    WeaponDef {
        id: WeaponId::Nightfang,
        name: "NIGHTFANG",
        blurb: "Four fast openings.",
        rarity: Rarity::Legendary,
        category: Category::Claw,
        element: Some(Element::Shock),
        pattern: Pattern::Swing { arc: 90.0 },
        damage: 6.0,
        essence: 0.0,
        rps: 5.0,
        reach: 48.0,
        pierce: 2,
        ..BASE
    },
    // ---- Throwing ----
    WeaponDef {
        id: WeaponId::Dagger,
        name: "DAGGER",
        blurb: "Thrown, and it does not come back.",
        category: Category::Throwing,
        damage: 5.0,
        essence: 0.0,
        rps: 2.5,
        inaccuracy: 6.0,
        speed: 780.0,
        life: 0.7,
        ..BASE
    },
    WeaponDef {
        id: WeaponId::Kunai,
        name: "KUNAI",
        blurb: "Cheap, quick, spendable.",
        rarity: Rarity::Uncommon,
        category: Category::Throwing,
        damage: 5.0,
        essence: 0.0,
        rps: 3.0,
        inaccuracy: 8.0,
        speed: 820.0,
        life: 0.7,
        ..BASE
    },
    WeaponDef {
        id: WeaponId::Shuriken,
        name: "SHURIKEN",
        blurb: "Three at once, in every direction that matters.",
        rarity: Rarity::Uncommon,
        category: Category::Throwing,
        pattern: Pattern::Radial { arms: 3 },
        damage: 4.0,
        essence: 0.0,
        rps: 1.6,
        inaccuracy: 10.0,
        speed: 720.0,
        life: 0.6,
        ..BASE
    },
    WeaponDef {
        id: WeaponId::Javelin,
        name: "JAVELIN",
        blurb: "Pierces what it meets.",
        rarity: Rarity::Rare,
        category: Category::Throwing,
        damage: 9.0,
        essence: 0.0,
        rps: 1.5,
        inaccuracy: 4.0,
        speed: 900.0,
        life: 0.9,
        pierce: 1,
        ..BASE
    },
    WeaponDef {
        id: WeaponId::Boomerang,
        name: "BOOMERANG",
        blurb: "Goes out. Comes back. Both ends bite.",
        rarity: Rarity::Rare,
        category: Category::Throwing,
        pattern: Pattern::Return,
        damage: 8.0,
        essence: 0.0,
        rps: 1.4,
        inaccuracy: 5.0,
        speed: 620.0,
        life: 1.0,
        pierce: 1,
        ..BASE
    },
    WeaponDef {
        id: WeaponId::Chakram,
        name: "CHAKRAM",
        blurb: "Ricochets off the walls on the way.",
        rarity: Rarity::Rare,
        category: Category::Throwing,
        pattern: Pattern::Bounce { hops: 3 },
        damage: 9.0,
        essence: 0.0,
        rps: 1.4,
        inaccuracy: 6.0,
        speed: 640.0,
        life: 1.1,
        pierce: 1,
        ..BASE
    },
    WeaponDef {
        id: WeaponId::Tomahawk,
        name: "TOMAHAWK",
        blurb: "Heavy, straight, unlovely.",
        rarity: Rarity::VeryRare,
        category: Category::Throwing,
        damage: 12.0,
        essence: 0.0,
        rps: 1.2,
        inaccuracy: 5.0,
        speed: 880.0,
        life: 0.9,
        pierce: 2,
        ..BASE
    },
    WeaponDef {
        id: WeaponId::Moonblade,
        name: "MOONBLADE",
        blurb: "Cuts a circle out of the room.",
        rarity: Rarity::Epic,
        category: Category::Throwing,
        pattern: Pattern::Return,
        damage: 14.0,
        essence: 0.0,
        rps: 1.2,
        inaccuracy: 4.0,
        speed: 700.0,
        life: 1.1,
        pierce: 2,
        ..BASE
    },
];

pub fn def(id: WeaponId) -> &'static WeaponDef {
    &DEFS[id as usize]
}

pub fn from_index(index: u8) -> Option<WeaponId> {
    ALL.get(index as usize).copied()
}

pub fn id_of(name: &str) -> Option<WeaponId> {
    ALL.iter().copied().find(|id| def(*id).name == name)
}

/// Is the family a melee one? A swing is what clears bullets, and only a melee
/// weapon puts one in your hand.
pub fn is_melee(id: WeaponId) -> bool {
    def(id).category.melee()
}

/// What a critical hit on this gun actually does. Sorted by the rules the
/// source states plainly: splash cannot crit, elemental trades the double for
/// the status, hammers stun without doubling, a beam never crits at all.
pub fn crit_rule(spec: &WeaponDef) -> Crit {
    if matches!(spec.pattern, Pattern::Beam) {
        return Crit::Never;
    }
    if spec.aoe > 0.0 && !spec.category.melee() {
        return Crit::StatusRandom;
    }
    if crit_status(spec).is_some() {
        return Crit::StatusOnly;
    }
    Crit::Double
}

/// The status a hit of this gun can apply, either on a crit or at random.
pub fn crit_status(spec: &WeaponDef) -> Option<Status> {
    if spec.category == Category::Hammer {
        return Some(Status::Stun);
    }
    spec.element.map(Element::status)
}

/// The one attachment a weapon can carry. A second pops the first onto the
/// floor. The top two rarities refuse them entirely.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Prop {
    Cell,
    Reactor,
    Clip,
    Scope,
    Grip,
    Spike,
    Ember,
    Frost,
    Venom,
}

pub const PROPS: [Prop; 9] = [
    Prop::Cell,
    Prop::Reactor,
    Prop::Clip,
    Prop::Scope,
    Prop::Grip,
    Prop::Spike,
    Prop::Ember,
    Prop::Frost,
    Prop::Venom,
];

impl Prop {
    pub fn name(self) -> &'static str {
        match self {
            Self::Cell => "ENERGY CELL",
            Self::Reactor => "MINI REACTOR",
            Self::Clip => "AMMO POUCH",
            Self::Scope => "SCOPE",
            Self::Grip => "PITCHER GLOVE",
            Self::Spike => "SKULL CRACKER",
            Self::Ember => "LAVA STONE",
            Self::Frost => "FROST STONE",
            Self::Venom => "POISON STONE",
        }
    }

    pub fn blurb(self) -> &'static str {
        match self {
            Self::Cell => "+3 damage",
            Self::Reactor => "-2 energy per shot",
            Self::Clip => "+1 projectile",
            Self::Scope => "-8 degrees of spread",
            Self::Grip => "+20% attack speed",
            Self::Spike => "Crits punch through",
            Self::Ember => "Shots burn",
            Self::Frost => "Shots freeze",
            Self::Venom => "Shots poison",
        }
    }

    pub fn fits(self, slot: &WeaponSlot) -> bool {
        slot.rarity().accepts_prop()
            && (self != Prop::Ember && self != Prop::Frost && self != Prop::Venom
                || def(slot.id).element.is_none())
    }
}

/// Every number a shot needs, folded from the gun, its rarity, its attachment,
/// the warrior's passive and the buffs in the slots.
pub struct Shot {
    pub damage: f32,
    pub essence: f32,
    pub inaccuracy: f32,
    pub crit: f32,
    pub period: f32,
    pub speed: f32,
    pub life: f32,
    pub pellets: u8,
    pub pierce: u8,
    pub aoe: f32,
    pub knock: f32,
    pub radius: f32,
    pub reach: f32,
    pub pattern: Pattern,
    pub crit_rule: Crit,
    pub status: Option<Status>,
    pub element: Option<Element>,
    pub crit_pierces: bool,
    pub cascade: bool,
    pub heal_on_crit: bool,
}

impl WeaponSlot {
    pub fn rarity(&self) -> Rarity {
        def(self.id).rarity
    }

    pub fn spec(&self) -> &'static WeaponDef {
        def(self.id)
    }
}

pub fn loadout(player: &Player, slot: WeaponSlot) -> Shot {
    let spec = def(slot.id);
    let prop = slot.prop;
    let prop_element = match prop {
        Some(Prop::Ember) => Some(Element::Fire),
        Some(Prop::Frost) => Some(Element::Ice),
        Some(Prop::Venom) => Some(Element::Poison),
        _ => None,
    };
    let element = spec.element.or(prop_element);
    let status = element.map(Element::status).or(match prop {
        Some(Prop::Ember) => Some(Status::Burn),
        Some(Prop::Frost) => Some(Status::Freeze),
        Some(Prop::Venom) => Some(Status::Poison),
        _ => None,
    });
    let essence = (spec.essence
        - if prop == Some(Prop::Reactor) {
            2.0
        } else {
            0.0
        })
    .max(0.0);
    let mut spread = spec.inaccuracy - if prop == Some(Prop::Scope) { 8.0 } else { 0.0 };
    spread = (spread - buffs::spread_bonus(player)).max(0.0);
    let pellets = match spec.pattern {
        Pattern::Spray { pellets, .. } => pellets,
        _ if prop == Some(Prop::Clip) => 1,
        _ => 1,
    } + buffs::pellet_bonus(player);
    Shot {
        damage: spec.damage
            * spec.rarity.damage()
            * buffs::damage_mult(player)
            * if prop == Some(Prop::Cell) { 1.6 } else { 1.0 },
        essence,
        inaccuracy: spread,
        crit: (spec.crit
            + player.crit
            + heroes::crit_bonus(player.character)
            + buffs::crit_bonus(player))
        .clamp(0.0, 1.0),
        period: (1.0 / spec.rps)
            * heroes::period_scale(player.character)
            * buffs::period_mult(player)
            * if prop == Some(Prop::Grip) { 0.82 } else { 1.0 }
            * if player.overdrive_t > 0.0 { 0.5 } else { 1.0 },
        speed: spec.speed,
        life: spec.life,
        pellets,
        pierce: (spec.pierce as i32
            + heroes::pierce_bonus(player.character)
            + buffs::pierce_bonus(player))
        .max(0) as u8,
        aoe: spec.aoe + heroes::scorch(player.character),
        knock: spec.knock,
        radius: 5.0 * spec.rarity.size(),
        reach: spec.reach * buffs::reach_mult(player),
        pattern: spec.pattern,
        crit_rule: if element.is_some() && spec.element.is_none() {
            // An attachment that adds an element trades the double for the
            // status, exactly as a native elemental gun does.
            match crit_rule(spec) {
                Crit::Double | Crit::StatusOnly => Crit::StatusOnly,
                other => other,
            }
        } else {
            crit_rule(spec)
        },
        status,
        element,
        crit_pierces: prop == Some(Prop::Spike) || buffs::crit_pierces(player),
        cascade: buffs::cascade(player),
        heal_on_crit: buffs::heal_on_crit(player),
    }
}

/// Roll a weapon drop. Rarity is a property of the gun, so this weights the
/// table by rarity and lets the gun fall out of it.
pub fn roll(rng: &mut SimRng, not: WeaponId) -> WeaponSlot {
    let roll = rng.unit_f32();
    let mut acc = 0.0;
    let mut rarity = Rarity::Common;
    for candidate in RARITIES {
        acc += candidate.weight();
        if roll < acc {
            rarity = candidate;
            break;
        }
    }
    let pool: Vec<WeaponId> = ALL
        .iter()
        .copied()
        .filter(|id| def(*id).rarity == rarity && *id != not)
        .collect();
    let id = if pool.is_empty() {
        ALL[(rng.unit_f32() * ALL.len() as f32) as usize % ALL.len()]
    } else {
        pool[(rng.unit_f32() * pool.len() as f32) as usize % pool.len()]
    };
    let prop = if rarity.accepts_prop() && rng.unit_f32() < 0.4 {
        let pick = PROPS[(rng.unit_f32() * PROPS.len() as f32) as usize % PROPS.len()];
        pick.fits(&WeaponSlot::new(id)).then_some(pick)
    } else {
        None
    };
    WeaponSlot { id, prop }
}

/// Put a weapon in hand. A run carries two: the gun in the off hand is pushed
/// to the floor rather than silently destroyed, because a swap is not a deletion.
pub fn grant(world: &mut World, slot: WeaponSlot) {
    let at = world
        .query::<&Player>()
        .iter(world)
        .next()
        .map(|player| player.pos)
        .unwrap_or(Vec2::ZERO);
    let replaced = {
        let mut q = world.query::<&mut Player>();
        let Some(mut player) = q.iter_mut(world).next() else {
            return;
        };
        if player.weapon().same(&slot) {
            return;
        }
        let off = player.other();
        let old = player.weapons[off];
        let in_hand = player.active;
        player.weapons[in_hand] = slot;
        (old.id != slot.id).then_some(old)
    };
    if let Some(old) = replaced {
        world.spawn(super::state::Drop {
            pos: at + Vec2::new(0.0, 26.0),
            bob: 0.0,
            pickup: super::state::Pickup::Weapon(old),
        });
    }
    world.resource_mut::<RunState>().used[slot.id as usize] += 1;
    queue_sfx(world, SfxCue::Pickup);
}

/// Swap the two guns, keeping the off hand's own state.
pub fn swap(world: &mut World) {
    let mut q = world.query::<&mut Player>();
    let Some(mut player) = q.iter_mut(world).next() else {
        return;
    };
    player.active = player.other();
    player.fire_cd = player.fire_cd.max(0.12);
}

/// Fire the held weapon along `aim`. Returns whether a shot left the barrel.
pub fn fire(world: &mut World, pos: Vec2, aim: Vec2, rng: &mut SimRng) -> bool {
    let Some(shot) = ({
        let mut q = world.query::<&mut Player>();
        let Some(mut player) = q.iter_mut(world).next() else {
            return false;
        };
        let slot = player.weapon();
        let shot = loadout(&player, slot);
        if player.fire_cd > 0.0 || player.essence < shot.essence {
            None
        } else {
            player.fire_cd = shot.period;
            player.essence -= shot.essence;
            Some(shot)
        }
    }) else {
        return false;
    };
    let spec = def(world
        .query::<&Player>()
        .iter(world)
        .next()
        .map(|p| p.weapon().id)
        .unwrap_or(WeaponId::Magpin));
    world.resource_mut::<RunState>().used[spec.id as usize] += 1;
    match shot.pattern {
        Pattern::Swing { .. } => {
            super::combat::swing(world, pos, aim, &shot);
        }
        Pattern::Beam => {
            beam(world, pos, aim, &shot, spec);
        }
        Pattern::Chain { links } => {
            super::combat::chain_storm(world, pos, links, shot.damage, shot.status);
        }
        Pattern::Radial { arms } => radial(world, pos, &shot, arms, rng),
        Pattern::Bounce { .. } | Pattern::Return => {
            let mut vel = rotate(aim, jitter(rng, &shot));
            if matches!(shot.pattern, Pattern::Return) {
                vel = aim * shot.speed;
            }
            let (dmg, status) = resolve_hit(rng, &shot);
            let bullet = Bullet::shot(pos + aim * 18.0, vel, shot.life, dmg, shot.radius, true)
                .pierce(shot.pierce)
                .aoe(shot.aoe)
                .status_opt(status)
                .element_opt(shot.element)
                .knock(shot.knock);
            let built = if let Pattern::Bounce { hops } = shot.pattern {
                bullet.bounces(hops.max(1))
            } else {
                bullet.boomerang()
            };
            world.spawn(built);
        }
        Pattern::Lob => lob(world, pos, aim, &shot, rng),
        Pattern::Burst { count, .. } => {
            fire_volley(world, pos, aim, &shot, 1, rng, 1.0);
            let mut q = world.query::<&mut Player>();
            if let Some(mut player) = q.iter_mut(world).next() {
                player.burst = count.saturating_sub(1);
            }
        }
        // A drawn bow lands for what it was drawn to, and the draw is spent on
        // release. The bonus is folded into the round before it exists, never
        // into every round already in the air.
        Pattern::Charge => {
            let held = world
                .query::<&Player>()
                .iter(world)
                .next()
                .map(|p| p.charge_t)
                .unwrap_or(0.0);
            let power = (held / 0.7).clamp(0.0, 1.0);
            {
                let mut q = world.query::<&mut Player>();
                if let Some(mut player) = q.iter_mut(world).next() {
                    player.charge_t = 0.0;
                }
            }
            fire_volley(world, pos, aim, &shot, shot.pellets, rng, 1.0 + power * 1.6);
        }
        _ => fire_volley(world, pos, aim, &shot, shot.pellets, rng, 1.0),
    }
    queue_sfx(world, SfxCue::Shoot);
    true
}

/// The rest of a burst, one round per gap. Without the gap a three-round burst
/// is a single frame of three rounds, which reads as a louder single shot
/// rather than a burst.
pub fn burst_system(world: &mut World) {
    let owed = {
        let mut q = world.query::<&mut Player>();
        let Some(mut player) = q.iter_mut(world).next() else {
            return;
        };
        if player.burst == 0 || player.burst_cd > 0.0 {
            return;
        }
        let owed = player.burst;
        player.burst -= 1;
        if player.burst > 0 {
            player.burst_cd = 0.08;
        }
        owed
    };
    if owed == 0 {
        return;
    }
    let Some(shot) = world
        .query::<&Player>()
        .iter(world)
        .next()
        .map(|p| loadout(p, p.weapon()))
    else {
        return;
    };
    let at = world
        .query::<&Player>()
        .iter(world)
        .next()
        .map(|p| p.pos)
        .unwrap_or(Vec2::ZERO);
    let aim = world
        .resource::<super::state::InputState>()
        .aim
        .normalize_or_zero();
    let seed = world
        .resource::<repame_sim::SimTime>()
        .elapsed_secs
        .to_bits();
    let mut rng = SimRng::seeded(seed ^ 0x5DEE_CE1D);
    fire_volley(world, at, aim, &shot, 1, &mut rng, 1.0);
}

/// One round's damage and status after the weapon's crit rule. Every weapon
/// identity depends on which rule it uses, so this is where a plain gun and an
/// elemental gun of the same damage number stop being the same gun.
pub fn resolve_hit(rng: &mut SimRng, shot: &Shot) -> (f32, Option<Status>) {
    match shot.crit_rule {
        // A plain solid projectile doubles.
        Crit::Double => {
            let crit = rng.unit_f32() < shot.crit;
            (shot.damage * if crit { 2.0 } else { 1.0 }, shot.status)
        }
        // An elemental gun trades the double for the status, at the same
        // damage. A hammer does the same, which is why it stuns instead.
        Crit::StatusOnly => {
            let crit = rng.unit_f32() < shot.crit;
            (shot.damage, if crit { shot.status } else { None })
        }
        // Splash cannot crit at all; the status rolls per hit instead.
        Crit::StatusRandom => (
            shot.damage,
            if rng.unit_f32() < 0.35 {
                shot.status
            } else {
                None
            },
        ),
        // A beam never crits, but it still carries its element.
        Crit::Never => (shot.damage, shot.status),
    }
}

fn fire_volley(
    world: &mut World,
    pos: Vec2,
    aim: Vec2,
    shot: &Shot,
    count: u8,
    rng: &mut SimRng,
    mult: f32,
) {
    for _ in 0..count.max(1) {
        let (dmg, status) = resolve_hit(rng, shot);
        let dir = rotate(aim, jitter(rng, shot));
        let mut bullet = Bullet::shot(
            pos + dir * 18.0,
            dir * shot.speed,
            shot.life,
            dmg * mult,
            shot.radius,
            true,
        )
        .pierce(shot.pierce)
        .aoe(shot.aoe)
        .status_opt(status)
        .element_opt(shot.element)
        .knock(shot.knock);
        if matches!(shot.pattern, Pattern::Homing) {
            bullet = bullet.homing(1.6);
        }
        world.spawn(bullet);
    }
}

fn radial(world: &mut World, pos: Vec2, shot: &Shot, arms: u8, rng: &mut SimRng) {
    let step = std::f32::consts::TAU / arms as f32;
    for i in 0..arms {
        let (dmg, status) = resolve_hit(rng, shot);
        let dir = rotate(Vec2::X, step * i as f32 + rng.random_range(-0.05f32..0.05));
        world.spawn(
            Bullet::shot(
                pos + dir * 18.0,
                dir * shot.speed,
                shot.life,
                dmg,
                shot.radius,
                true,
            )
            .aoe(shot.aoe)
            .status_opt(status)
            .element_opt(shot.element)
            .knock(shot.knock),
        );
    }
}

fn lob(world: &mut World, pos: Vec2, aim: Vec2, shot: &Shot, rng: &mut SimRng) {
    let dir = rotate(aim, jitter(rng, shot));
    let (dmg, status) = resolve_hit(rng, shot);
    world.spawn(
        Bullet::shot(
            pos + dir * 18.0,
            dir * shot.speed,
            shot.life,
            dmg,
            shot.radius,
            true,
        )
        .aoe(shot.aoe)
        .status_opt(status)
        .element_opt(shot.element)
        .knock(shot.knock)
        .gravity(300.0),
    );
}

/// A beam is hitscan, so it lands this frame and leaves a line rather than a
/// travelling round. It cannot crit, which is the whole reason a beam and a rail
/// of the same damage are not the same weapon.
fn beam(world: &mut World, pos: Vec2, aim: Vec2, shot: &Shot, _spec: &WeaponDef) {
    let reach = 420.0 + 24.0 * shot.pierce as f32;
    let hits: Vec<(Entity, Vec2)> = world
        .query::<(Entity, &Enemy)>()
        .iter(world)
        .filter(|(_, enemy)| {
            let to = enemy.pos - pos;
            let along = to.dot(aim);
            along > 0.0 && along <= reach && to.perp_dot(aim).abs() <= 22.0
        })
        .map(|(entity, enemy)| (entity, enemy.pos))
        .collect();
    for (entity, at) in hits.iter().take(shot.pierce as usize + 1) {
        if let Ok(mut entity_ref) = world.get_entity_mut(*entity)
            && let Some(mut e) = entity_ref.get_mut::<Enemy>()
        {
            e.hp -= shot.damage;
            e.hit_flash = 0.1;
        }
        if let Some(status) = shot.status {
            super::enemies::apply_status(world, *entity, status);
        }
        world
            .resource_mut::<Pops>()
            .list
            .push((*at, POP_LIFE, shot.damage as i32));
    }
    world
        .resource_mut::<Pops>()
        .beams
        .push((pos, pos + aim * reach));
}

fn jitter(rng: &mut SimRng, shot: &Shot) -> f32 {
    if shot.inaccuracy <= 0.0 {
        return 0.0;
    }
    // Inaccuracy is the width of the whole cone, and every bullet lands
    // anywhere in it. Half the cone, in radians.
    let half = (shot.inaccuracy * 0.5) * std::f32::consts::PI / 180.0;
    rng.random_range(-half..half)
}

fn rotate(dir: Vec2, radians: f32) -> Vec2 {
    let (sin, cos) = radians.sin_cos();
    Vec2::new(dir.x * cos - dir.y * sin, dir.x * sin + dir.y * cos)
}

/// Energy trickles back only if a buff says so. The base character has no regen
/// at all: every point of ammunition is something the room gave you.
pub fn energy_system(world: &mut World) {
    if !world.resource::<RunState>().playing() {
        return;
    }
    let dt = world.resource::<repame_sim::SimTime>().delta_secs;
    let mut q = world.query::<&mut Player>();
    for mut player in q.iter_mut(world) {
        let max = player.essence_max();
        let regen = buffs::energy_regen(&player, dt);
        player.essence = (player.essence + regen).min(max);
        player.fire_cd = (player.fire_cd - dt).max(0.0);
        player.charge_t = (player.charge_t - dt).max(0.0);
        player.burst_cd = (player.burst_cd - dt).max(0.0);
    }
}
