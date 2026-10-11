//! Run state machine, the player, and everything the fixed schedule touches.
//! Keep the phase machine and the ad calls: that is the template's contract.
//! The run climbs 3 stages of 5 floors, then loops forever.

use bevy_ecs::prelude::*;
use glam::Vec2;

use super::arena;
use super::enemies;
use super::platform::Platform;
use super::save::SaveGame;
use super::weapons::{self, WeaponId};

/// The fixed design view, in design units.
pub const WORLD: [f32; 2] = [960.0, 540.0];
pub const MAX_FLOOR: u32 = 5;
/// What a rewarded revive pays back.
pub const REVIVE_SECONDS: f32 = 15.0;
pub const PLAYER_R: f32 = 17.0;
pub const PLAYER_SPEED: f32 = 360.0;
pub const DASH_SPEED: f32 = 940.0;
pub const DASH_TIME: f32 = 0.16;
pub const DASH_CD: f32 = 7.0;
pub const INVULN: f32 = 0.6;
pub const MAX_HP: i32 = 3;
/// Score popup lifetime, seconds.
pub const POP_LIFE: f32 = 0.7;
/// Pickup burst ring lifetime, seconds.
pub const BURST_LIFE: f32 = 0.32;
/// The revival is offered once per run.
pub const MAX_REVIVES: i32 = 1;

/// Interstitial placement ids, the keys `playgama-bridge-config.json` maps.
pub const PLACEMENT_GAME_OVER: &str = "game_over";
pub const PLACEMENT_REVIVE: &str = "revive";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Menu,
    Playing,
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
    None,
}

#[derive(Resource, Clone, Debug)]
pub struct RunState {
    pub phase: Phase,
    pub panel: Panel,
    pub paused: bool,
    /// The floor within the stage, 1..=MAX_FLOOR.
    pub floor: u32,
    pub stage: u32,
    /// Runs cleared end to end; every one after the first tiers the game up.
    pub loop_: u32,
    /// Kills this floor, against `quota`.
    pub kills: u32,
    pub quota: u32,
    /// The floor's boss is dead: the gate is open.
    pub boss_down: bool,
    pub essence: i32,
    pub best: u32,
    /// The run that just ended set a new best floor.
    pub record: bool,
    pub revives_left: i32,
    pub transition: bool,
    pub revive_pending: bool,
    pub break_t: f32,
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
            boss_down: false,
            essence: 0,
            best: 0,
            revives_left: MAX_REVIVES,
            transition: false,
            revive_pending: false,
            break_t: 0.0,
            record: false,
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

    /// Boss floors clear on the boss, everything else on the kill quota.
    pub fn floor_cleared(&self) -> bool {
        if arena::boss_of(self.floor).is_some() {
            self.boss_down && self.kills >= self.quota
        } else {
            self.kills >= self.quota
        }
    }
}

#[derive(Component, Clone, Copy, Debug)]
pub struct Player {
    pub pos: Vec2,
    pub hp: i32,
    /// Frames of mercy after a hit.
    pub invuln: f32,
    pub dash_t: f32,
    pub dash_cd: f32,
    pub dash_dir: Vec2,
    pub weapon: WeaponId,
    pub energy: f32,
    pub fire_cd: f32,
}

impl Player {
    pub fn new(pos: Vec2) -> Self {
        Self {
            pos,
            hp: MAX_HP,
            invuln: 0.0,
            dash_t: 0.0,
            dash_cd: 0.0,
            dash_dir: Vec2::ZERO,
            weapon: WeaponId::Sparks,
            energy: weapons::def(WeaponId::Sparks).energy_max,
            fire_cd: 0.0,
        }
    }
}

/// A projectile, friendly or not. `aoe` explodes on expiry or first hit;
/// `hits` counts the bodies it has already gone through, against `pierce`.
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
}

impl Bullet {
    pub fn new(
        pos: Vec2,
        vel: Vec2,
        life: f32,
        dmg: f32,
        pierce: u8,
        r: f32,
        aoe: f32,
        friendly: bool,
    ) -> Self {
        Self {
            pos,
            vel,
            life,
            dmg,
            pierce,
            hits: 0,
            r,
            aoe,
            friendly,
        }
    }
}

/// Essence on the floor, and the weapon a drop carries.
#[derive(Component, Clone, Copy, Debug)]
pub struct Essence {
    pub pos: Vec2,
    pub bob: f32,
    pub weapon: Option<WeaponId>,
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
}

/// Scene changes run through a gold-disc iris wipe: the disc closes, the scene
/// swaps unseen, the disc opens on the incoming scene. While it runs the
/// schedule is gated and input is dropped.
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
    /// The floor's quota is met: rebuild the arena one floor down.
    NextFloor,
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
        Some(PendingAction::NextFloor) => next_floor(world),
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
}

/// Score popups and pickup bursts.
#[derive(Resource, Clone, Debug, Default)]
pub struct Pops {
    /// Position, life left, essence gained.
    pub list: Vec<(Vec2, f32, i32)>,
    pub bursts: Vec<(Vec2, f32)>,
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
}

/// Menu -> run.
pub fn start_run(world: &mut World) {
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
    }
    build_floor(world, 1);
    let mut player = Player::new(Vec2::new(WORLD[0] * 0.5, WORLD[1] * 0.62));
    player.invuln = 1.2;
    world.spawn(player);
    world.resource_mut::<Platform>().gameplay_start();
    world.resource_mut::<Pops>().list.clear();
    queue_sfx(world, SfxCue::Ui);
}

/// The quota is met: the wipe closes, the arena rebuilds one floor down.
pub fn next_floor(world: &mut World) {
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
    build_floor(world, floor);
    let mut q = world.query::<&mut Player>();
    if let Some(mut player) = q.iter_mut(world).next() {
        let spec = weapons::def(player.weapon);
        player.pos = Vec2::new(WORLD[0] * 0.5, WORLD[1] * 0.62);
        player.energy = spec.energy_max;
        player.dash_t = 0.0;
        player.dash_cd = 0.0;
        player.invuln = 1.2;
        // A boss floor pays a heart back, so a long run stays sustainable.
        if cleared_boss_floor {
            player.hp = (player.hp + 1).min(MAX_HP);
        }
    }
    queue_sfx(world, SfxCue::Floor);
}

/// Build the arena for the floor the run is on and queue its roster.
fn build_floor(world: &mut World, floor: u32) {
    let loop_ = world.resource::<RunState>().loop_;
    let arena = arena::build(floor, loop_);
    let quota = arena.queue.len() as u32;
    let mut run = world.resource_mut::<RunState>();
    run.quota = quota;
    world.insert_resource(arena);
}

/// The run ends: bank the essence, then show the interstitial.
pub fn end_run(world: &mut World) {
    let run = world.resource::<RunState>();
    let gained = run.essence as i64;
    let floor = run.floor;
    let loop_ = run.loop_;
    let before_best = world.resource::<SaveGame>().data.best_floor;
    let (essence, best) = {
        let mut save = world.resource_mut::<SaveGame>();
        save.data.essence += gained;
        save.data.total_runs += 1;
        save.data.best_floor = save.data.best_floor.max(floor);
        if floor >= MAX_FLOOR {
            save.data.wins += 1;
        }
        if loop_ > 0 {
            save.data.loops = save.data.loops.max(loop_);
        }
        save.data.best_run_essence = save.data.best_run_essence.max(gained as i32);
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

/// The rewarded ad paid out: keep the floor going.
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
        player.hp = MAX_HP;
        player.invuln = 1.6;
        player.dash_t = 0.0;
        player.dash_cd = 0.0;
        player.pos = Vec2::new(WORLD[0] * 0.5, WORLD[1] * 0.62);
    }
    // The room that killed the player empties out: bullets go, enemies stay so
    // the revive is a fight and not a free floor.
    let bullets: Vec<bevy_ecs::entity::Entity> = world
        .query_filtered::<bevy_ecs::entity::Entity, With<Bullet>>()
        .iter(world)
        .collect();
    for entity in bullets {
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
    build_floor(world, world.resource::<RunState>().floor);
    world.spawn(Player::new(Vec2::new(WORLD[0] * 0.5, WORLD[1] * 0.62)));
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

pub fn player_entity(world: &mut World) -> Option<Entity> {
    let mut q = world.query_filtered::<Entity, With<Player>>();
    q.iter(world).next()
}

/// The menu backdrop: an arena and a player standing in it.
pub fn spawn_world(world: &mut World) {
    clear_entities(world);
    let floor = world.resource::<RunState>().floor;
    build_floor(world, floor);
    world.spawn(Player::new(Vec2::new(WORLD[0] * 0.5, WORLD[1] * 0.62)));
}

/// Empty the floor: enemies, bullets, juice, input. The player survives.
pub fn clear_arena(world: &mut World) {
    for entity in world
        .query_filtered::<Entity, Or<(With<enemies::Enemy>, With<Bullet>)>>()
        .iter(world)
        .collect::<Vec<_>>()
    {
        world.entity_mut(entity).despawn();
    }
    clear_juice(world);
}

/// Empty everything the run owns, the player included.
pub fn clear_entities(world: &mut World) {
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
    world.resource_mut::<SfxQueue>().events.clear();
    let mut input = world.resource_mut::<InputState>();
    input.dir = Vec2::ZERO;
    input.aim = Vec2::ZERO;
    input.firing = false;
    input.dash = false;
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
