//! The app shell: sim, platform host, audio, frame loop. Desktop and web
//! run the same shell; only the platform host differs.

mod audio;
mod platform;

use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;

use bevy_ecs::schedule::Schedule;
use glam::Vec2;
use repame_shell::{
    SharedEdges, Staging, install_game_shortcuts, shared_edges, take_shortcut_edges,
};
use repame_sim::Sim;
use repose_core::Dp;
use repose_core::input::PhysicalKey;
use repose_core::prelude::{FocusRequester, Modifier, View};
use repose_core::{RenderContext, Scheduler, request_frame};
use repose_ui::{Box as RBox, Spacer, ViewExt as _};
use web_time::{Duration, Instant};

use crate::rigs::Rigs;
use crate::sim::save::SaveGame;
use crate::sim::state::{
    InputState, Intents, Pops, RunState, SfxQueue, Transition, apply_intents, break_system,
    spawn_world,
};
use crate::sim::{platform as sim_platform, state};
use crate::ui::palette;
use crate::ui::{
    DashHandle, SharedUi, Sink, TapHandle, TouchHandle, UiAction, UiActions, compose_root,
    drain_actions, sync_shared_ui,
};

use self::audio::AudioDirector;
use self::platform::PlatformHost;

const FREDOKA_BOLD: &[u8] = include_bytes!("../../assets/fonts/Fredoka-Bold.ttf");

const SHORTCUT_PAUSE: &str = "essence-warriors.pause";
const SHORTCUT_RESTART: &str = "essence-warriors.restart";
const SHORTCUT_CONFIRM: &str = "essence-warriors.confirm";

fn ensure_fonts() {
    static ONCE: std::sync::OnceLock<()> = std::sync::OnceLock::new();
    ONCE.get_or_init(|| {
        repose_text::register_font_data(FREDOKA_BOLD);
    });
}

pub struct App {
    sim: Sim,
    platform: PlatformHost,
    schedule: Schedule,
    staging: Rc<RefCell<Staging>>,
    shortcut_edges: SharedEdges,
    ui: SharedUi,
    rigs: Rigs,
    audio: AudioDirector,
    held: HashSet<PhysicalKey>,
    /// Last frame's held keys, for one-shot edges the schedule must see.
    was_held: HashSet<PhysicalKey>,
    viewport_dp: [f32; 2],
}

impl App {
    /// The desktop build: no platform behind the game.
    pub fn new() -> Self {
        Self::with_host(PlatformHost::offline())
    }

    /// The web build, wired to the Playgama bridge.
    pub fn with_bridge(bridge: playgama_bridge::Bridge) -> Self {
        platform::watch_foreground();
        Self::with_host(PlatformHost::web(bridge))
    }

    fn with_host(host: PlatformHost) -> Self {
        ensure_fonts();
        let mut sim = Sim::with_default_step();
        let save = SaveGame::new();
        let muted = save.data.muted;
        let best = save.data.best_floor;
        let character = save.data.character();
        sim.world.insert_resource(save);
        sim.world.init_resource::<UiActions>();
        sim.world.insert_resource(RunState {
            best,
            ..RunState::default()
        });
        sim.world.insert_resource(InputState::default());
        sim.world.insert_resource(Intents::default());
        sim.world.insert_resource(Pops::default());
        sim.world.insert_resource(SfxQueue::default());
        sim.world.insert_resource(sim_platform::Platform::default());
        sim.world.insert_resource(Transition::default());
        spawn_world(&mut sim.world);
        sim.world.resource_mut::<RunState>().character = character;
        let touch: TouchHandle = Default::default();
        let aim: TouchHandle = Default::default();
        let dash: DashHandle = Default::default();
        let skill: TapHandle = Default::default();
        let skill2: TapHandle = Default::default();
        let swap: TapHandle = Default::default();
        Self {
            sim,
            platform: host,
            schedule: crate::sim::build_schedule(),
            staging: Staging::shared(),
            shortcut_edges: shared_edges(),
            ui: SharedUi {
                move_stick: touch,
                aim,
                dash_btn: dash,
                skill_btn: skill,
                skill2_btn: skill2,
                swap_btn: swap,
                ..SharedUi::default()
            },
            rigs: Rigs::new(),
            audio: AudioDirector::new(muted),
            held: HashSet::new(),
            was_held: HashSet::new(),
            viewport_dp: state::WORLD,
        }
    }

    /// One frame. `dt` is wall time; the sim banks it and steps at its fixed
    /// rate. Rendering is the tail: `tick` is the whole game loop minus the
    /// view tree, so a headless harness can drive real frames.
    pub fn view(&mut self, sched: &mut Scheduler, ctx: &RenderContext, dt: Duration) -> View {
        request_frame();
        install_game_shortcuts(
            &self.shortcut_edges,
            SHORTCUT_PAUSE,
            SHORTCUT_RESTART,
            SHORTCUT_CONFIRM,
        );
        self.tick(sched, dt);
        sync_shared_ui(&mut self.sim.world, &mut self.ui);
        self.compose(ctx)
    }

    /// Everything a frame does before it draws: poll hardware, feed input,
    /// fold in the platform, drain the UI's intents, step the sim and the
    /// rigs, and sync the audio director.
    pub fn tick(&mut self, sched: &Scheduler, dt: Duration) {
        self.staging.borrow_mut().feed_polled(sched);
        // Held state comes off the polled set, which the engine owns and
        // repairs; the staging's copy only ever sees key events, so a press
        // that arrives while the window is rebuilding its focus would be
        // missing from it. Edges (pause, restart, confirm) still come through
        // the staging, which is where the platform feeds them.
        self.held = sched.held_keys.clone();
        self.viewport_dp = prepare_viewport(sched);
        self.ui.viewport = Vec2::new(self.viewport_dp[0], self.viewport_dp[1]);
        self.feed_shortcuts();
        self.feed_input(sched);
        // The platform folds in ads, pause and cloud saves. The rigs are
        // parsed at boot, so the first frame is playable and `game_ready` may
        // go out.
        self.platform
            .update(&mut self.sim.world, dt.as_secs_f32(), true);
        if !self.platform.suspends_gameplay() {
            for action in drain_actions(&mut self.sim.world) {
                self.apply_action(action);
            }
            apply_intents(&mut self.sim.world);
        }
        let steps = self.advance(dt);
        self.rigs.tick(steps);
        self.sync_audio(dt);
    }

    /// The sim world, for a harness that wants to assert on it.
    pub fn world(&mut self) -> &mut bevy_ecs::world::World {
        &mut self.sim.world
    }

    /// Shortcut edges (Escape / R / Enter) become sim intents, the same route
    /// the on-screen buttons take.
    fn feed_shortcuts(&mut self) {
        let (pause, restart, confirm) = take_shortcut_edges(&self.shortcut_edges);
        let mut intents = self.sim.world.resource_mut::<Intents>();
        if pause {
            intents.toggle_pause = true;
        }
        if restart {
            intents.retry = true;
        }
        if confirm {
            intents.play = true;
        }
    }

    /// One input frame, merged from four sources: keys and the polled mouse
    /// on desktop, the two sticks and the dash button on touch. Mouse aim
    /// comes off the scheduler's pointer position rather than a view
    /// callback, so no overlay between the cursor and the arena can swallow
    /// it; touch aim comes from the aim stick, which auto-fires while held.
    pub fn feed_input(&mut self, sched: &Scheduler) {
        let x = i32::from(self.key(PhysicalKey::KeyD) || self.key(PhysicalKey::ArrowRight))
            - i32::from(self.key(PhysicalKey::KeyA) || self.key(PhysicalKey::ArrowLeft));
        let y = i32::from(self.key(PhysicalKey::KeyS) || self.key(PhysicalKey::ArrowDown))
            - i32::from(self.key(PhysicalKey::KeyW) || self.key(PhysicalKey::ArrowUp));
        let mut dir = Vec2::new(x as f32, y as f32) + self.ui.move_stick.borrow().value;
        if dir.length() > 1.0 {
            dir = dir.normalize();
        }

        let aim_stick = self.ui.aim.borrow().value;
        let player_pos = self
            .sim
            .world
            .query::<&crate::sim::state::Player>()
            .iter(&self.sim.world)
            .next()
            .map(|p| p.pos);
        // A cursor aims where it points; a thumb has no cursor, so the sim
        // picks the target instead and the stick only nudges the choice.
        let cursor = self.cursor_in_design(sched);
        let mut aim = if aim_stick.length_squared() > 0.02 {
            aim_stick.normalize_or_zero()
        } else {
            match (player_pos, cursor) {
                (Some(pos), Some(at)) => {
                    let delta = at - pos;
                    if delta.length_squared() > 4.0 {
                        delta.normalize_or_zero()
                    } else {
                        Vec2::ZERO
                    }
                }
                _ => Vec2::ZERO,
            }
        };
        let auto_aim = cursor.is_none();
        // Nothing to aim at yet: shoot where you walk, so the first room never
        // feels like a dead stick.
        if aim.length_squared() < 0.02 && dir.length_squared() > 0.02 {
            aim = dir.normalize_or_zero();
        }

        let firing =
            self.ui.aim.borrow().active || sched.mouse_primary || self.key(PhysicalKey::KeyJ);
        let dash = self.ui.dash_btn.borrow().down
            || sched.mouse_secondary
            || self.pressed(PhysicalKey::Space);
        let skill = self.ui.skill_btn.borrow().pressed || self.pressed(PhysicalKey::KeyE);
        let skill2 = self.ui.skill2_btn.borrow().pressed || self.pressed(PhysicalKey::KeyQ);
        let swap = self.ui.swap_btn.borrow().pressed || self.pressed(PhysicalKey::Tab);

        let playing = self.sim.world.resource::<RunState>().playing();
        // A finger that is still down when the run ends must not keep walking
        // the player through the menu.
        if !playing {
            self.ui.move_stick.borrow_mut().release();
            self.ui.aim.borrow_mut().release();
            self.ui.dash_btn.borrow_mut().down = false;
            self.ui.skill_btn.borrow_mut().pressed = false;
            self.ui.skill2_btn.borrow_mut().pressed = false;
            self.ui.swap_btn.borrow_mut().pressed = false;
        }
        {
            let mut input = self.sim.world.resource_mut::<state::InputState>();
            input.dir = dir;
            input.aim = aim;
            input.firing = firing;
            input.dash = dash;
            input.skill = skill;
            input.skill2 = skill2;
            input.swap = swap;
            input.auto_aim = auto_aim;
        }
        self.was_held = self.held.clone();
    }

    /// The polled cursor on the design grid: physical px to dp by the density
    /// scale, then to design units by the grid scale.
    fn cursor_in_design(&self, sched: &Scheduler) -> Option<Vec2> {
        let (x, y) = sched.pointer_pos_px?;
        let density = repose_core::locals::effective_density_scale().max(1e-6);
        let s = self.ui.ui_scale();
        if s <= 0.0 {
            return None;
        }
        Some(Vec2::new(x / density, y / density) / s)
    }

    fn key(&self, key: PhysicalKey) -> bool {
        self.held.contains(&key)
    }

    /// The edge of a press, so a dash is one dash.
    fn pressed(&self, key: PhysicalKey) -> bool {
        self.held.contains(&key) && !self.was_held.contains(&key)
    }

    fn apply_action(&mut self, action: UiAction) {
        let mut intents = self.sim.world.resource_mut::<Intents>();
        match action {
            UiAction::Play => intents.play = true,
            UiAction::Retry => intents.retry = true,
            UiAction::Revive => intents.revive = true,
            UiAction::Menu => intents.menu = true,
            UiAction::Pause => intents.toggle_pause = true,
            UiAction::Mute => intents.toggle_mute = true,
            UiAction::Warriors => intents.warriors = true,
            UiAction::Armory => intents.armory = true,
            UiAction::Back => intents.back = true,
            UiAction::TakeBuff(index) => intents.take_buff = Some(index),
            UiAction::SelectCharacter(index) => intents.select_character = Some(index),
            UiAction::BuyCharacter(index) => intents.buy_character = Some(index),
            UiAction::BuyWeapon(index) => intents.buy_weapon = Some(index),
        }
    }

    /// The sim always banks wall time: the break watchdog needs ticks while an
    /// ad is up, and only the gameplay schedule itself is gated on the run
    /// being live. That is the Godot original's `PAUSABLE` gate: the schedule
    /// stops, the shell keeps running.
    pub fn advance(&mut self, dt: Duration) -> u32 {
        let run = self.sim.world.resource::<RunState>();
        let live = run.playing() && !run.transitional();
        let suspended = self.platform.suspends_gameplay() && !run.transitional();
        self.sim.time_scale = if suspended { 0.0 } else { 1.0 };
        let schedule = &mut self.schedule;
        self.sim.step_with(dt, |world| {
            break_system(world);
            // The wipe runs outside the gameplay schedule: it owns the
            // screen while nothing else is live.
            crate::sim::state::transition_system(world);
            if live {
                schedule.run(world);
            }
        })
    }

    fn sync_audio(&mut self, dt: Duration) {
        let muted = self.sim.world.resource::<SaveGame>().data.muted || self.platform.silenced();
        if self.audio.muted() != muted {
            self.audio.set_muted(muted);
        }
        let cues = std::mem::take(&mut self.sim.world.resource_mut::<state::SfxQueue>().events);
        for cue in cues {
            self.audio.play(cue);
        }
        self.audio.update(dt.as_secs_f32());
    }

    fn compose(&mut self, ctx: &RenderContext) -> View {
        let world = self
            .rigs
            .world_view(&mut self.sim.world, ctx, self.viewport_dp);
        let wipe = self.wipe_layer();
        let actions = self
            .sim
            .world
            .get_resource::<UiActions>()
            .cloned()
            .unwrap_or_default();
        let sink: Sink = actions.0.clone();
        let root = compose_root(&self.ui, sink);

        let focus = repose_core::remember(FocusRequester::new);
        let focus_trigger = (*focus).clone();
        let staging = self.staging.clone();
        let key_staging = self.staging.clone();
        repose_ui::ZStack(
            Modifier::new()
                .fill_max_size()
                .focusable(true)
                .focus_requester((*focus).clone())
                .on_globally_positioned(move |_| focus_trigger.request_focus())
                .on_focus_changed(move |focused| {
                    staging.borrow_mut().set_window_focused(focused);
                })
                .on_key_event(move |ke| {
                    key_staging.borrow_mut().handle_key(&ke);
                    false
                }),
        )
        .child((world, root, wipe))
    }

    /// The gold disc of the scene wipe. It is a square box pinned by
    /// `.size()` + a single corner offset and rounded to half its side, so
    /// it stays a true circle centred on the viewport at any window shape;
    /// a four-sided offset stretch would skew it and drag it off centre. Its
    /// radius is a fraction of the viewport's half diagonal, so full cover
    /// always hides the scene swap.
    fn wipe_layer(&self) -> View {
        let Some(frac) = self.sim.world.resource::<Transition>().disc() else {
            return Spacer();
        };
        let vp = self.ui.viewport;
        // A hair past the half diagonal, so at full cover the anti-aliased
        // edge is off-screen and no corner peeks through at the swap.
        let cover = (vp.x * vp.x + vp.y * vp.y).sqrt() * 0.5 * 1.02 * frac;
        let side = cover * 2.0;
        let x = vp.x * 0.5 - cover;
        let y = vp.y * 0.5 - cover;
        RBox(
            Modifier::new()
                .absolute()
                .offset_left(Dp(x))
                .offset_top(Dp(y))
                .size(Dp(side), Dp(side))
                .background(palette::GOLD)
                .clip_rounded(Dp(cover)),
        )
        .child(Spacer())
    }
}

/// The design view in dp: the polled surface divided by the density scale, so
/// a phone and a desktop window lay out the same grid.
fn prepare_viewport(sched: &Scheduler) -> [f32; 2] {
    let density = repose_core::locals::effective_density_scale().max(1e-6);
    if sched.size.0 == 0 || sched.size.1 == 0 {
        state::WORLD
    } else {
        [sched.size.0 as f32 / density, sched.size.1 as f32 / density]
    }
}

impl Default for App {
    fn default() -> Self {
        Self::new()
    }
}

/// Wall-clock driver: `dt` capped so a backgrounded tab does not resume with
/// a catch-up burst.
struct AppRuntime {
    app: App,
    previous: Instant,
}

impl AppRuntime {
    fn view(&mut self, sched: &mut Scheduler, ctx: &RenderContext) -> View {
        let now = Instant::now();
        let dt = now
            .duration_since(self.previous)
            .min(Duration::from_millis(250));
        self.previous = now;
        self.app.view(sched, ctx, dt)
    }
}

/// Desktop entry: window, renderer and platform stand-ins.
#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
pub fn run_desktop() -> anyhow::Result<()> {
    let _ = env_logger::try_init();
    let mut runtime = AppRuntime {
        app: App::new(),
        previous: Instant::now(),
    };
    repame_shell::run_desktop("Essence Warriors", (1280, 720), move |sched, ctx| {
        runtime.view(sched, ctx)
    })
}

/// Web entry: the bridge is handed over by `lib.rs` once the page has it.
#[cfg(target_arch = "wasm32")]
pub fn run_web(bridge: Option<playgama_bridge::Bridge>) -> Result<(), wasm_bindgen::JsValue> {
    let app = match bridge {
        Some(bridge) => App::with_bridge(bridge),
        None => App::new(),
    };
    let mut runtime = AppRuntime {
        app,
        previous: Instant::now(),
    };
    repame_shell::run_web(move |sched, ctx| runtime.view(sched, ctx))
}
