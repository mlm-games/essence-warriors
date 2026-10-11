//! Run state machine, the player, and everything the fixed schedule touches.
//! Keep the phase machine and the ad calls: that is the template's contract.
//! The run climbs 3 stages of 5 rooms, then loops forever.

use bevy_ecs::prelude::*;
use glam::Vec2;

use super::arena;
use super::buffs::BuffId;
use super::enemies;
use super::heroes::CharacterId;
use super::platform::Platform;
use super::rooms::{self, RoomKind};
use super::save::SaveGame;
use super::status::Statuses;
use super::weapons::{Prop, WeaponId};

/// The fixed design view, in design units.
pub const WORLD: [f32; 2] = [960.0, 540.0];
pub const MAX_FLOOR: u32 = 5;
/// What a rewarded revive pays back.
pub const REVIVE_SECONDS: f32 = 15.0;
pub const PLAYER_R: f32 = 16.0;
pub const PLAYER_SPEED: f32 = 380.0;
pub const DASH_SPEED: f32 = 940.0;
pub const DASH_TIME: f32 = 0.16;
pub const DASH_CD: f32 = 3.2;
pub const INVULN: f32 = 0.55;
/// A hit costs this much armor before it costs a heart.
pub const ARMOR_REGEN_DELAY: f32 = 3.0;
pub const ARMOR_REGEN_RATE: f32 = 1.0;
/// The knife swipe when you are standing in something's face.
pub const MELEE_RANGE: f32 = 46.0;
pub const MELEE_COOLDOWN: f32 = 0.45;
/// Score popup lifetime, seconds.
pub const POP_LIFE: f32 = 0.7;
/// Pickup burst ring lifetime, seconds.
pub const BURST_LIFE: f32 = 0.32;
/// The revival is offered once per run.
pub const MAX_REVIVES: i32 = 1;
/// How many buffs a run can carry at once.
pub const BUFF_SLOTS: usize = 7;
/// How many the player chooses between.
pub const BUFF_CHOICES: usize = 3;

/// Interstitial placement ids, the keys `playgama-bridge-config.json` maps.
pub const PLACEMENT_GAME_OVER: &str = "game_over";
pub const PLACEMENT_REVIVE: &str = "revive";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Menu,
    Playing,
    /// A buff offer is open: the world is paused behind three cards.
    Choosing,
    Break(BreakThen),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BreakThen {
    GameOver,
    Revive,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Panel {
    Main,
    Death,
    Warriors,
    Armory,
    None,
}

#[derive(Resource, Clone, Debug)]
pub struct RunState {
    pub phase: Phase,
    pub panel: Panel,
    pub paused: bool,
    /// The room within the stage, 1..=MAX_FLOOR.
    pub floor: u32,
    pub stage: u32,
    /// Runs cleared end to end; every one after the first tiers the game up.
    pub loop_: u32,
    /// Kills this room, against `quota`.
    pub kills: u32,
    pub quota: u32,
    /// Enemies still owed on this room: the roster plus everything alive.
    pub remaining: u32,
    /// The room's boss is dead: the gate is open.
    pub boss_down: bool,
    /// Essence is the whole economy. One pool, two mouths: it fires your
    /// weapons and it pays for the buffs and the shrine. Enemies drop it, and
    /// what is still in the pool when the run ends is what you bank.
    pub essence: i32,
    pub best: u32,
    /// The run that just ended set a new best room.
    pub record: bool,
    pub revives_left: i32,
    pub transition: bool,
    pub revive_pending: bool,
    pub break_t: f32,
    /// The warrior this run was started with.
    pub character: CharacterId,
    /// Shots pulled per weapon this run, folded into the forge at the end.
    pub used: [u32; super::weapons::COUNT],
    /// The three buffs on offer while `Phase::Choosing`.
    pub offer: [Option<BuffId>; BUFF_CHOICES],
    /// The price of the card you just could not afford, and how long it shows.
    pub offer_note: Option<i32>,
    pub offer_note_t: f32,
    /// How many buff rooms this run has already paid out.
    pub buffs_taken: u32,
}

impl Default for RunState {
    fn default() -> Self {
        Self {
            phase: Phase::Menu,
            panel: Panel::Main,
            paused: false,
            floor: 1,
            stage: 1,
            loop_: 0,
            kills: 0,
            quota: 10,
            remaining: 0,
            boss_down: false,
            essence: 0,
            best: 0,
            revives_left: MAX_REVIVES,
            transition: false,
            revive_pending: false,
            break_t: 0.0,
            record: false,
            character: CharacterId::Volt,
            used: [0; super::weapons::COUNT],
            offer: [None; BUFF_CHOICES],
            offer_note: None,
            offer_note_t: 0.0,
            buffs_taken: 0,
        }
    }
}

impl RunState {
    pub fn playing(&self) -> bool {
        self.phase == Phase::Playing && !self.paused
    }

    pub fn transitional(&self) -> bool {
        self.modal() || self.transition
    }

    pub fn modal(&self) -> bool {
        matches!(self.phase, Phase::Break(_)) || self.revive_pending
    }
}

/// One carried gun. A run holds two and swaps between them, which is the whole
/// reason a chest full of guns matters.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct WeaponSlot {
    pub id: WeaponId,
    /// The one attachment a weapon can carry.
    pub prop: Option<Prop>,
}

impl WeaponSlot {
    pub const fn new(id: WeaponId) -> Self {
        Self { id, prop: None }
    }

    pub fn same(&self, other: &Self) -> bool {
        self.id == other.id && self.prop == other.prop
    }
}

#[derive(Component, Clone, Copy, Debug)]
pub struct Player {
    pub pos: Vec2,
    pub hp: i32,
    pub max_hp: i32,
    /// Armor absorbs before health does and comes back on its own.
    pub armor: i32,
    pub max_armor: i32,
    /// Counts down after a hit; armor only regrows at zero.
    pub armor_delay: f32,
    /// Flat damage reduction, with the diminishing curve applied on the way in.
    pub defense: i32,
    /// Frames of mercy after a hit.
    pub invuln: f32,
    pub dash_t: f32,
    pub dash_cd: f32,
    pub dash_dir: Vec2,
    /// The two guns, and which one is in hand.
    pub weapons: [WeaponSlot; 2],
    pub active: usize,
    /// Essence is ammunition and it is currency. It never comes back on its
    /// own: every point comes from a corpse, a chest or a shrine, which is
    /// what makes each room a spending decision rather than a button held
    /// down. The same pool pays for buffs, so firing and building compete.
    pub essence: f32,
    /// Extra capacity bought from shrines, on top of the character's pool.
    pub essence_bonus: f32,
    pub fire_cd: f32,
    pub crit: f32,
    pub melee: f32,
    pub melee_cd: f32,
    pub character: CharacterId,
    /// Two skills, two cooldowns, both bought with the character.
    pub skill_cd: f32,
    pub skill2_cd: f32,
    /// Seconds of doubled fire rate left, from Overdrive.
    pub overdrive_t: f32,
    /// The seven buff slots, the build the HUD reads.
    pub buffs: [Option<BuffId>; BUFF_SLOTS],
    /// Rounds left in a burst weapon, and the gap before the next one.
    pub burst: u8,
    pub burst_cd: f32,
    /// How long a bow has been drawn, and the burst it still owes.
    pub charge_t: f32,
}

impl Player {
    pub fn new(pos: Vec2, character: CharacterId) -> Self {
        let def = super::heroes::def(character);
        Self {
            pos,
            hp: def.hp,
            max_hp: def.hp,
            armor: def.armor,
            max_armor: def.armor,
            armor_delay: 0.0,
            defense: 0,
            invuln: 0.0,
            dash_t: 0.0,
            dash_cd: 0.0,
            dash_dir: Vec2::ZERO,
            weapons: [
                WeaponSlot::new(def.weapon),
                WeaponSlot::new(WeaponId::Magpin),
            ],
            active: 0,
            essence: def.essence as f32,
            essence_bonus: 0.0,
            fire_cd: 0.0,
            crit: def.crit as f32 / 100.0,
            melee: def.melee as f32,
            melee_cd: 0.0,
            character,
            skill_cd: 0.0,
            skill2_cd: 0.0,
            overdrive_t: 0.0,
            buffs: [None; BUFF_SLOTS],
            burst: 0,
            burst_cd: 0.0,
            charge_t: 0.0,
        }
    }

    pub fn weapon(&self) -> WeaponSlot {
        self.weapons[self.active]
    }

    pub fn other(&self) -> usize {
        1 - self.active
    }

    /// The essence ceiling: the character's own pool, every blessing that
    /// deepens it, and everything bought at a shrine. There is no regen on top
    /// of this unless the Ember buff says so.
    pub fn essence_max(&self) -> f32 {
        let mana = self
            .buffs
            .iter()
            .flatten()
            .filter(|buff| **buff == BuffId::ManaMight)
            .count() as f32;
        super::heroes::def(self.character).essence as f32 + mana * 60.0 + self.essence_bonus
    }

    pub fn has(&self, buff: BuffId) -> bool {
        self.buffs.contains(&Some(buff))
    }

    pub fn buff_count(&self) -> usize {
        self.buffs.iter().flatten().count()
    }
}

/// A projectile, friendly or not.
#[derive(Component, Clone, Copy, Debug)]
pub struct Bullet {
    pub pos: Vec2,
    pub vel: Vec2,
    pub life: f32,
    pub dmg: f32,
    pub pierce: u8,
    pub hits: u8,
    pub r: f32,
    pub aoe: f32,
    pub friendly: bool,
    /// Damage per second the hit body burns for.
    pub burn: f32,
    /// How long the hit body is slowed, and by how much.
    pub slow: f32,
    /// Applied on a critical hit, and on every hit for an elemental gun.
    pub status: Option<super::status::Status>,
    /// How hard the shot shoves whatever it lands on.
    pub knock: f32,
    /// Homing rounds steer toward the nearest body.
    pub homing: f32,
    /// Downward pull, for lobbed shells.
    pub gravity: f32,
    /// Wall and body ricochets left.
    pub bounces: u8,
    /// A thrown weapon that turns around and comes home.
    pub boomerang: bool,
    /// The element carried, so the art can be tinted by it.
    pub element: Option<super::weapons::Element>,
}

impl Bullet {
    /// A plain shot. Everything else is a builder on top of this, so a new
    /// property never changes the call sites that do not care about it.
    pub fn shot(pos: Vec2, vel: Vec2, life: f32, dmg: f32, r: f32, friendly: bool) -> Self {
        Self {
            pos,
            vel,
            life,
            dmg,
            pierce: 0,
            hits: 0,
            r,
            aoe: 0.0,
            friendly,
            burn: 0.0,
            slow: 0.0,
            status: None,
            knock: 0.0,
            homing: 0.0,
            gravity: 0.0,
            bounces: 0,
            boomerang: false,
            element: None,
        }
    }

    pub fn pierce(mut self, pierce: u8) -> Self {
        self.pierce = pierce;
        self
    }

    pub fn aoe(mut self, aoe: f32) -> Self {
        self.aoe = aoe;
        self
    }

    pub fn burn_slow(mut self, burn: f32, slow: f32) -> Self {
        self.burn = burn;
        self.slow = slow;
        self
    }

    pub fn element_opt(mut self, element: Option<super::weapons::Element>) -> Self {
        self.element = element;
        self
    }

    pub fn gravity(mut self, gravity: f32) -> Self {
        self.gravity = gravity;
        self
    }

    pub fn bounces(mut self, hops: u8) -> Self {
        self.bounces = hops;
        self
    }

    pub fn boomerang(mut self) -> Self {
        self.boomerang = true;
        self
    }

    pub fn status(mut self, status: super::status::Status) -> Self {
        self.status = Some(status);
        self
    }

    pub fn status_opt(mut self, status: Option<super::status::Status>) -> Self {
        self.status = status;
        self
    }

    pub fn knock(mut self, knock: f32) -> Self {
        self.knock = knock;
        self
    }

    pub fn homing(mut self, homing: f32) -> Self {
        self.homing = homing;
        self
    }
}

/// What a pickup on the floor pays out.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pickup {
    /// Essence. One pool, one drop: it is the ammunition and it is the
    /// currency, so nothing on the floor needs a second label.
    Essence {
        amount: i32,
    },
    Weapon(WeaponSlot),
    Heart,
    /// A health or armor potion, drunk on contact.
    Potion {
        healing: i32,
        essence: i32,
    },
}

/// Something lying in the arena waiting to be walked over.
#[derive(Component, Clone, Copy, Debug)]
pub struct Drop {
    pub pos: Vec2,
    pub bob: f32,
    pub pickup: Pickup,
}

/// A closed chest: walk into it to open it and get what is inside.
#[derive(Component, Clone, Copy, Debug)]
pub struct Chest {
    pub pos: Vec2,
    pub opened: bool,
}

/// The shrine: the second mouth. Essence spent here buys what a gun cannot —
/// capacity, hearts, armor. The same pool fires your weapons, so every visit
/// is the whole economy in one decision.
#[derive(Component, Clone, Copy, Debug)]
pub struct Shrine {
    pub pos: Vec2,
    /// What it is offering, and how much essence that costs.
    pub offer: ShrineOffer,
    /// Essence already paid into it; three payments take the offer.
    pub paid: i32,
    /// Seconds between payments, so standing on it is not a faucet.
    pub cooldown: f32,
}

/// What a shrine will trade essence for. The three that matter are the ones
/// that make you choose between shooting and being harder to kill.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShrineOffer {
    /// More capacity to hold essence. Pays for itself the deeper the run goes.
    Pool,
    /// A heart, on top of what the character started with.
    Heart,
    /// Armor, which is the buffer that makes a mistake survivable.
    Armor,
    /// The one thing you cannot buy anywhere: a buff, mid-run.
    Blessing,
}

impl ShrineOffer {
    pub fn name(self) -> &'static str {
        match self {
            Self::Pool => "+30 ESSENCE",
            Self::Heart => "+1 HEART",
            Self::Armor => "+2 ARMOR",
            Self::Blessing => "A BLESSING",
        }
    }

    pub fn blurb(self) -> &'static str {
        match self {
            Self::Pool => "Hold more, fire longer, bank more.",
            Self::Heart => "One more mistake before the run ends.",
            Self::Armor => "A buffer that comes back on its own.",
            Self::Blessing => "One of the three, chosen at random.",
        }
    }

    pub fn cost(floor: u32) -> i32 {
        match floor % 4 {
            0 => 30,
            1 => 45,
            2 => 60,
            _ => 80,
        }
    }
}

/// Live input, fed by the shell from the keyboard, the sticks and the mouse.
#[derive(Resource, Clone, Copy, Debug, Default)]
pub struct InputState {
    pub dir: Vec2,
    /// Where the player shoots, normalised; zero means "no aim yet".
    pub aim: Vec2,
    pub firing: bool,
    /// A dash was requested this frame; the schedule clears it.
    pub dash: bool,
    /// A skill press edge; the skill system clears it.
    pub skill: bool,
    /// The second skill.
    pub skill2: bool,
    /// Swap guns this frame.
    pub swap: bool,
    /// No pointer and no stick: pick the target instead of the direction.
    pub auto_aim: bool,
}

/// Scene changes run through a gold-disc iris wipe.
#[derive(Resource, Clone, Debug, Default)]
pub struct Transition {
    pub phase: TransitionPhase,
    pub t: f32,
    pub pending: Option<PendingAction>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TransitionPhase {
    #[default]
    None,
    Filling,
    Holding,
    Revealing,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PendingAction {
    Start,
    Menu,
    /// A door was taken: build the room on the other side.
    NextRoom,
    /// The run is over, floor 15 included: bank and leave for the menu.
    RunOver,
}

pub const FILL_TIME: f32 = 0.22;
pub const HOLD_TIME: f32 = 0.08;
pub const REVEAL_TIME: f32 = 0.35;

impl Transition {
    pub fn running(&self) -> bool {
        self.phase != TransitionPhase::None
    }

    pub fn disc(&self) -> Option<f32> {
        match self.phase {
            TransitionPhase::None => None,
            TransitionPhase::Filling => Some((self.t / FILL_TIME).clamp(0.0, 1.0)),
            TransitionPhase::Holding => Some(1.0),
            TransitionPhase::Revealing => Some(1.0 - (self.t / REVEAL_TIME).clamp(0.0, 1.0)),
        }
    }
}

pub fn begin(world: &mut World, action: PendingAction) {
    {
        let mut transition = world.resource_mut::<Transition>();
        transition.phase = TransitionPhase::Filling;
        transition.t = 0.0;
        transition.pending = Some(action);
    }
    world.resource_mut::<RunState>().transition = true;
}

pub fn transition_system(world: &mut World) {
    let phase = world.resource::<Transition>().phase;
    if phase == TransitionPhase::None {
        return;
    }
    let dt = world.resource::<repame_sim::SimTime>().delta_secs;
    let action = {
        let mut transition = world.resource_mut::<Transition>();
        transition.t += dt;
        let mut covered = false;
        match phase {
            TransitionPhase::Filling if transition.t >= FILL_TIME => {
                transition.phase = TransitionPhase::Holding;
                transition.t = 0.0;
                covered = true;
            }
            TransitionPhase::Holding if transition.t >= HOLD_TIME => {
                transition.phase = TransitionPhase::Revealing;
                transition.t = 0.0;
            }
            TransitionPhase::Revealing if transition.t >= REVEAL_TIME => {
                transition.phase = TransitionPhase::None;
                transition.t = 0.0;
            }
            _ => {}
        }
        if covered {
            transition.pending.take()
        } else {
            None
        }
    };
    world.resource_mut::<RunState>().transition = world.resource::<Transition>().running();
    match action {
        Some(PendingAction::Start) => start_run(world),
        Some(PendingAction::Menu) => to_menu(world),
        Some(PendingAction::NextRoom) => next_room(world),
        Some(PendingAction::RunOver) => to_menu(world),
        None => {}
    }
}

/// One-frame actions queued by UI buttons, menus and the game shortcuts.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct Intents {
    pub play: bool,
    pub retry: bool,
    pub revive: bool,
    pub menu: bool,
    pub toggle_pause: bool,
    pub toggle_mute: bool,
    pub warriors: bool,
    pub armory: bool,
    pub back: bool,
    /// Pick a buff out of the offer.
    pub take_buff: Option<u8>,
    /// Pick a warrior by table index.
    pub select_character: Option<u8>,
    /// Pay essence for a warrior by table index.
    pub buy_character: Option<u8>,
    /// Pay essence for a weapon by table index.
    pub buy_weapon: Option<u8>,
}

/// Score popups and pickup bursts.
#[derive(Resource, Clone, Debug, Default)]
pub struct Pops {
    /// Position, life left, essence gained.
    pub list: Vec<(Vec2, f32, i32)>,
    pub bursts: Vec<(Vec2, f32)>,
    /// Start and end of a hitscan beam drawn for a single frame.
    pub beams: Vec<(Vec2, Vec2)>,
    /// Origin, aim, reach and arc width of a melee swing, drawn for a beat.
    pub swings: Vec<(Vec2, Vec2, f32, f32)>,
}

#[derive(Resource, Clone, Debug, Default)]
pub struct SfxQueue {
    pub events: Vec<SfxCue>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SfxCue {
    Shoot,
    Hit,
    Hurt,
    Dash,
    Floor,
    Boss,
    Pickup,
    Ui,
    Death,
    Revive,
    Skill,
    Buff,
    Chest,
    Door,
    /// The refusal: a price you cannot pay.
    Denied,
}

impl SfxCue {
    pub const ALL: [SfxCue; 15] = [
        SfxCue::Shoot,
        SfxCue::Hit,
        SfxCue::Hurt,
        SfxCue::Dash,
        SfxCue::Floor,
        SfxCue::Boss,
        SfxCue::Pickup,
        SfxCue::Ui,
        SfxCue::Death,
        SfxCue::Revive,
        SfxCue::Skill,
        SfxCue::Buff,
        SfxCue::Chest,
        SfxCue::Door,
        SfxCue::Denied,
    ];
}

/// Menu -> run.
pub fn start_run(world: &mut World) {
    let character = {
        let save = world.resource::<SaveGame>();
        super::progression::playable(&save.data, world.resource::<RunState>().character)
    };
    clear_entities(world);
    {
        let mut run = world.resource_mut::<RunState>();
        run.phase = Phase::Playing;
        run.panel = Panel::None;
        run.paused = false;
        run.floor = 1;
        run.stage = 1;
        run.loop_ = 0;
        run.kills = 0;
        run.boss_down = false;
        run.essence = 0;
        run.record = false;
        run.revives_left = MAX_REVIVES;
        run.revive_pending = false;
        run.character = character;
        run.used = [0; super::weapons::COUNT];
        run.buffs_taken = 0;
    }
    build_room(world, 1);
    let mut player = Player::new(spawn_point(), character);
    player.invuln = 1.2;
    world.spawn((player, Statuses::default()));
    world.resource_mut::<Platform>().gameplay_start();
    world.resource_mut::<Pops>().list.clear();
    queue_sfx(world, SfxCue::Ui);
}

/// A door was taken: build the room on the other side.
pub fn next_room(world: &mut World) {
    let cleared_boss_floor = arena::boss_of(world.resource::<RunState>().floor).is_some();
    let floor = {
        let mut run = world.resource_mut::<RunState>();
        if run.floor >= MAX_FLOOR {
            run.floor = 1;
            run.stage = 1;
            run.loop_ += 1;
        } else {
            run.floor += 1;
            run.stage = (run.floor - 1) / MAX_FLOOR + 1;
        }
        run.kills = 0;
        run.boss_down = false;
        run.best = run.best.max(run.floor);
        run.floor
    };
    clear_arena(world);
    build_room(world, floor);
    let mut q = world.query::<&mut Player>();
    if let Some(mut player) = q.iter_mut(world).next() {
        player.pos = spawn_point();
        player.dash_t = 0.0;
        player.dash_cd = 0.0;
        player.invuln = 1.0;
        player.skill_cd = 0.0;
        player.skill2_cd = 0.0;
        player.armor = player.max_armor;
        player.armor_delay = 0.0;
        // A boss room pays a heart back, so a long run stays sustainable.
        if cleared_boss_floor {
            player.hp = (player.hp + 1).min(player.max_hp);
        }
    }
    queue_sfx(world, SfxCue::Floor);
}

fn spawn_point() -> Vec2 {
    Vec2::new(WORLD[0] * 0.5, WORLD[1] * 0.62)
}

/// Build the room for the floor the run is on: cover, roster and doors.
fn build_room(world: &mut World, floor: u32) {
    let loop_ = world.resource::<RunState>().loop_;
    let (arena, room) = rooms::build(floor, loop_);
    let quota = arena.queue.len() as u32;
    world.insert_resource(arena);
    world.insert_resource(room);
    world.resource_mut::<RunState>().quota = quota;
    // The shrine stands in a corner of every room but a boss's, so coins have
    // somewhere to go from the first fight of a run.
    if arena::boss_of(floor).is_none() {
        rooms::spawn_shrine(world, Vec2::new(WORLD[0] * 0.12, WORLD[1] * 0.16));
    }
}

/// The run ends: bank the essence, then show the interstitial.
pub fn end_run(world: &mut World) {
    let run = world.resource::<RunState>();
    // What is still in the pool when the run ends is what you bank. Essence you
    // spent on guns and blessings is gone, so a run that spent everything ends
    // with nothing except the floor it reached.
    let gained = run.essence.max(0) as i64;
    let floor = run.floor;
    let loop_ = run.loop_;
    let character = run.character;
    let used = run.used;
    let before_best = world.resource::<SaveGame>().data.best_floor;
    let (essence, best) = {
        let mut save = world.resource_mut::<SaveGame>();
        super::progression::bank(&mut save.data, gained, floor, loop_, character, &used);
        save.save_data();
        (save.data.essence, save.data.best_floor)
    };
    {
        let mut run = world.resource_mut::<RunState>();
        run.essence = essence as i32;
        run.best = best;
        run.record = floor > before_best;
        run.paused = false;
        run.revive_pending = false;
    }
    world
        .resource_mut::<Platform>()
        .commercial_break(PLACEMENT_GAME_OVER);
    let mut run = world.resource_mut::<RunState>();
    run.phase = Phase::Break(BreakThen::GameOver);
    run.break_t = super::platform::BREAK_TIMEOUT;
}

pub fn request_revive(world: &mut World) {
    let run = world.resource::<RunState>();
    if run.phase != Phase::Menu
        || run.panel != Panel::Death
        || run.revive_pending
        || run.revives_left <= 0
    {
        return;
    }
    if !world
        .resource_mut::<Platform>()
        .rewarded_break(PLACEMENT_REVIVE)
    {
        return;
    }
    let mut run = world.resource_mut::<RunState>();
    run.revive_pending = true;
    run.phase = Phase::Break(BreakThen::Revive);
    run.break_t = super::platform::REWARD_TIMEOUT;
}

/// The rewarded ad paid out: keep the room going.
fn apply_revive(world: &mut World) {
    world.resource_mut::<Platform>().gameplay_start();
    {
        let mut run = world.resource_mut::<RunState>();
        run.phase = Phase::Playing;
        run.panel = Panel::None;
        run.revives_left -= 1;
        run.revive_pending = false;
    }
    let mut q = world.query::<&mut Player>();
    if let Some(mut player) = q.iter_mut(world).next() {
        player.hp = player.max_hp;
        player.armor = player.max_armor;
        player.invuln = 1.6;
        player.dash_t = 0.0;
        player.dash_cd = 0.0;
        player.pos = spawn_point();
    }
    // The room that killed the player empties out: bullets go, enemies stay so
    // the revive is a fight and not a free floor.
    for entity in world
        .query_filtered::<Entity, With<Bullet>>()
        .iter(world)
        .collect::<Vec<_>>()
    {
        world.entity_mut(entity).despawn();
    }
    queue_sfx(world, SfxCue::Revive);
}

fn deny_revive(world: &mut World) {
    let mut run = world.resource_mut::<RunState>();
    run.phase = Phase::Menu;
    run.panel = Panel::Death;
    run.revives_left = 0;
    run.revive_pending = false;
}

pub fn to_menu(world: &mut World) {
    world.resource_mut::<Platform>().gameplay_stop();
    clear_entities(world);
    let character = world.resource::<RunState>().character;
    build_room(world, 1);
    world.spawn((Player::new(spawn_point(), character), Statuses::default()));
    let mut run = world.resource_mut::<RunState>();
    run.phase = Phase::Menu;
    run.panel = Panel::Main;
    run.paused = false;
    run.revive_pending = false;
}

fn to_death_panel(world: &mut World) {
    world.resource_mut::<Platform>().gameplay_stop();
    world.resource_mut::<Pops>().list.clear();
    let mut run = world.resource_mut::<RunState>();
    run.phase = Phase::Menu;
    run.panel = Panel::Death;
    run.paused = false;
    run.revive_pending = false;
}

pub fn apply_intents(world: &mut World) {
    let intents = *world.resource::<Intents>();
    if intents == Intents::default() {
        return;
    }
    *world.resource_mut::<Intents>() = Intents::default();
    let phase = world.resource::<RunState>().phase;
    let panel = world.resource::<RunState>().panel;
    if intents.toggle_pause && phase == Phase::Playing && !world.resource::<RunState>().modal() {
        world.resource_mut::<RunState>().paused ^= true;
        queue_sfx(world, SfxCue::Ui);
    }
    if intents.toggle_mute {
        let muted = {
            let mut save = world.resource_mut::<SaveGame>();
            save.data.muted = !save.data.muted;
            save.save_data();
            save.data.muted
        };
        log::info!("essence-warriors: muted {muted}");
    }
    let transitioning = world.resource::<Transition>().running();
    if phase == Phase::Choosing
        && let Some(index) = intents.take_buff
    {
        let card = world.resource::<RunState>().offer[index as usize];
        if let Some(buff) = card {
            let price = super::buffs::price(buff);
            let afforded = world.resource::<RunState>().essence >= price;
            // The second mouth. A card you cannot pay for stays on the table,
            // because a blessing you can take for free is not a decision.
            if !afforded {
                queue_sfx(world, SfxCue::Denied);
                let mut run = world.resource_mut::<RunState>();
                run.offer_note = Some(price);
                run.offer_note_t = 1.6;
            } else {
                world.resource_mut::<RunState>().essence -= price;
                super::buffs::apply(world, buff);
                let mut run = world.resource_mut::<RunState>();
                run.phase = Phase::Playing;
                run.offer = [None; BUFF_CHOICES];
                run.buffs_taken += 1;
                queue_sfx(world, SfxCue::Buff);
            }
        }
    }
    if phase == Phase::Menu {
        super::progression::apply(world, &intents);
    }
    if intents.warriors && phase == Phase::Menu && !transitioning {
        set_panel(world, Panel::Warriors);
    }
    if intents.armory && phase == Phase::Menu && !transitioning {
        set_panel(world, Panel::Armory);
    }
    if intents.back && phase == Phase::Menu && !transitioning {
        set_panel(world, Panel::Main);
    }
    if intents.play && phase == Phase::Menu && panel != Panel::None && !transitioning {
        begin(world, PendingAction::Start);
    }
    if intents.retry && phase == Phase::Menu && !transitioning {
        begin(world, PendingAction::Start);
    }
    if intents.revive && !transitioning {
        request_revive(world);
    }
    if intents.menu && (phase != Phase::Menu || panel == Panel::Death) && !transitioning {
        begin(world, PendingAction::RunOver);
    }
}

fn set_panel(world: &mut World, panel: Panel) {
    world.resource_mut::<RunState>().panel = panel;
    queue_sfx(world, SfxCue::Ui);
}

pub fn player_entity(world: &mut World) -> Option<Entity> {
    let mut q = world.query_filtered::<Entity, With<Player>>();
    q.iter(world).next()
}

/// The menu backdrop: a room and a player standing in it.
pub fn spawn_world(world: &mut World) {
    clear_entities(world);
    let character = world.resource::<RunState>().character;
    build_room(world, 1);
    world.spawn((Player::new(spawn_point(), character), Statuses::default()));
}

/// Empty the room: enemies, bullets, juice, input. The player survives.
pub fn clear_arena(world: &mut World) {
    for entity in world
        .query_filtered::<Entity, Or<(
            With<enemies::Enemy>,
            With<Bullet>,
            With<Drop>,
            With<Chest>,
            With<Statuses>,
        )>>()
        .iter(world)
        .collect::<Vec<_>>()
    {
        world.entity_mut(entity).despawn();
    }
    clear_juice(world);
}

/// Empty everything the run owns, the player included.
pub fn clear_entities(world: &mut World) {
    for entity in world
        .query_filtered::<Entity, With<enemies::Enemy>>()
        .iter(world)
        .collect::<Vec<_>>()
    {
        world.entity_mut(entity).despawn();
    }
    clear_arena(world);
    for entity in world
        .query_filtered::<Entity, With<Player>>()
        .iter(world)
        .collect::<Vec<_>>()
    {
        world.entity_mut(entity).despawn();
    }
}

fn clear_juice(world: &mut World) {
    world.resource_mut::<Pops>().list.clear();
    world.resource_mut::<Pops>().bursts.clear();
    world.resource_mut::<Pops>().beams.clear();
    world.resource_mut::<Pops>().swings.clear();
    world.resource_mut::<SfxQueue>().events.clear();
    let mut input = world.resource_mut::<InputState>();
    input.dir = Vec2::ZERO;
    input.aim = Vec2::ZERO;
    input.firing = false;
    input.dash = false;
    input.skill = false;
    input.skill2 = false;
    input.swap = false;
}

pub fn queue_sfx(world: &mut World, cue: SfxCue) {
    world.resource_mut::<SfxQueue>().events.push(cue);
}

/// Popups and burst rings age out.
pub fn pop_system(world: &mut World) {
    let dt = world.resource::<repame_sim::SimTime>().delta_secs;
    let mut pops = world.resource_mut::<Pops>();
    for pop in pops.list.iter_mut() {
        pop.1 -= dt;
    }
    pops.list.retain(|pop| pop.1 > 0.0);
    for burst in pops.bursts.iter_mut() {
        burst.1 -= dt;
    }
    pops.bursts.retain(|burst| burst.1 > 0.0);
    pops.beams.clear();
    for swing in pops.swings.iter_mut() {
        swing.2 = (swing.2 - dt * 240.0).max(0.0);
    }
    pops.swings.retain(|swing| swing.2 > 0.0);
}

/// The break watchdog and the ad verdict. Wall time, so an ad that never
/// reports back still ends the wait.
pub fn break_system(world: &mut World) {
    let wall = world.resource::<repame_sim::SimTime>().delta_secs;
    let (phase, break_t) = {
        let run = world.resource::<RunState>();
        (run.phase, run.break_t)
    };
    let Phase::Break(then) = phase else {
        return;
    };
    let still_pending = world
        .get_resource::<Platform>()
        .and_then(Platform::pending)
        .is_some();
    if !still_pending {
        resolve_break(world, then);
        return;
    }
    if break_t - wall <= 0.0 {
        world.resource_mut::<Platform>().break_finished();
        resolve_break(world, then);
        return;
    }
    world.resource_mut::<RunState>().break_t = break_t - wall;
}

fn resolve_break(world: &mut World, then: BreakThen) {
    let granted = world.resource::<Platform>().reward_granted();
    {
        let mut run = world.resource_mut::<RunState>();
        run.break_t = 0.0;
        run.revive_pending = false;
        run.phase = Phase::Menu;
        run.panel = Panel::Main;
        run.paused = false;
    }
    match then {
        BreakThen::GameOver => to_death_panel(world),
        BreakThen::Revive => {
            if granted {
                apply_revive(world);
            } else {
                deny_revive(world);
            }
        }
    }
}

/// The room name, for the banner that reads on entry.
pub fn room_kind(world: &World) -> RoomKind {
    world
        .get_resource::<rooms::Room>()
        .map(|room| room.kind)
        .unwrap_or(RoomKind::Fight)
}

#[cfg(test)]
mod wipe_tests {
    use super::*;

    fn test_world() -> World {
        let mut world = World::new();
        world.init_resource::<Transition>();
        world.init_resource::<RunState>();
        world.init_resource::<Pops>();
        world.init_resource::<Platform>();
        world.init_resource::<SaveGame>();
        world.init_resource::<SfxQueue>();
        world.init_resource::<repame_sim::SimTime>();
        world.init_resource::<Intents>();
        world.init_resource::<InputState>();
        world
    }

    fn advance(world: &mut World, secs: f32) {
        world.resource_mut::<repame_sim::SimTime>().delta_secs = secs;
        transition_system(world);
    }

    #[test]
    fn the_scene_swaps_on_the_tick_the_disc_closes() {
        let mut world = test_world();
        begin(&mut world, PendingAction::Start);
        assert!(world.resource::<RunState>().transitional());

        advance(&mut world, FILL_TIME * 0.5);
        assert_eq!(world.resource::<RunState>().phase, Phase::Menu);
        assert!(world.resource::<Transition>().running());

        advance(&mut world, FILL_TIME * 0.5);
        assert_eq!(
            world.resource::<Transition>().phase,
            TransitionPhase::Holding
        );
        assert_eq!(world.resource::<Transition>().disc(), Some(1.0));

        advance(&mut world, HOLD_TIME);
        assert_eq!(world.resource::<RunState>().phase, Phase::Playing);
        assert!(world.resource::<Transition>().pending.is_none());

        advance(&mut world, REVEAL_TIME * 0.5);
        let mid = world.resource::<Transition>().disc().unwrap();
        assert!((0.0..1.0).contains(&mid), "disc half open, got {mid}");

        advance(&mut world, REVEAL_TIME * 0.5);
        assert_eq!(world.resource::<Transition>().disc(), None);
        assert!(!world.resource::<RunState>().transitional());
    }

    #[test]
    fn the_swap_is_never_visible() {
        let mut world = test_world();
        world.resource_mut::<RunState>().phase = Phase::Playing;
        begin(&mut world, PendingAction::Menu);

        advance(&mut world, FILL_TIME * 0.9);
        assert_eq!(
            world.resource::<Transition>().phase,
            TransitionPhase::Filling
        );
        assert_eq!(world.resource::<RunState>().phase, Phase::Playing);

        advance(&mut world, FILL_TIME * 0.1);
        assert_eq!(world.resource::<Transition>().disc(), Some(1.0));
        assert_eq!(world.resource::<RunState>().phase, Phase::Menu);
        assert_eq!(world.resource::<RunState>().panel, Panel::Main);
    }

    #[test]
    fn intents_wait_for_the_wipe_instead_of_restarting_it() {
        let mut world = test_world();
        begin(&mut world, PendingAction::Start);
        world.resource_mut::<Intents>().retry = true;
        apply_intents(&mut world);
        advance(&mut world, FILL_TIME);
        assert_eq!(world.resource::<RunState>().phase, Phase::Playing);
        assert_eq!(
            world.resource::<Transition>().phase,
            TransitionPhase::Holding
        );
    }
}
