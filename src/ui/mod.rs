mod hud;
pub mod menus;
pub mod palette;
pub mod touch;

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::{Arc, Mutex};

use bevy_ecs::prelude::*;
use glam::Vec2;
use repose_core::prelude::{Modifier, View};
use repose_ui::ViewExt as _;
use repose_ui::{Box as RBox, Spacer, ZStack};

use crate::sim::save::SaveGame;
use crate::sim::state::{BreakThen, Panel, Phase, Pops, RunState};
use palette::{CREAM, label, rect};

/// The design grid the UI scales against; the world is the same size.
pub const DESIGN: [f32; 2] = crate::sim::state::WORLD;

/// Where UI clicks queue up for the sim to drain at the top of a frame.
pub type Sink = Arc<Mutex<Vec<UiAction>>>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UiAction {
    Play,
    Retry,
    Revive,
    Menu,
    Pause,
    Mute,
}

#[derive(Resource, Clone, Default)]
pub struct UiActions(pub Sink);

impl UiActions {
    pub fn push(&self, action: UiAction) {
        self.0.lock().unwrap().push(action);
    }
}

pub fn drain_actions(world: &mut World) -> Vec<UiAction> {
    match world.get_resource_mut::<UiActions>() {
        Some(slot) => std::mem::take(&mut *slot.0.lock().unwrap()),
        None => Vec::new(),
    }
}

/// Live touch input, shared between the shell and the views.
pub type TouchHandle = Rc<RefCell<touch::TouchState>>;

/// The dash button: held, not clicked.
#[derive(Clone, Default)]
pub struct DashButton {
    pub down: bool,
}

pub type DashHandle = Rc<RefCell<DashButton>>;

#[derive(Clone)]
pub struct SharedUi {
    pub score: i32,
    pub best: u32,
    pub record: bool,
    pub hp: i32,
    pub max_hp: i32,
    pub floor: u32,
    pub stage: u32,
    pub loop_: u32,
    pub quota: u32,
    pub kills: u32,
    pub weapon: String,
    pub energy: f32,
    pub muted: bool,
    pub paused: bool,
    /// A modal covers the run but is not the player's own pause.
    pub modal: bool,
    pub phase: Phase,
    pub panel: Panel,
    pub revive_pending: bool,
    pub revives_left: i32,
    /// Live surface in dp.
    pub viewport: Vec2,
    pub move_stick: TouchHandle,
    pub aim: TouchHandle,
    pub dash_btn: DashHandle,
    /// The desktop cursor in design units, and whether a button is down.
    pub pointer: Rc<RefCell<Option<Vec2>>>,
    pub pointer_down: Rc<RefCell<bool>>,
    /// Score popups, lifted and faded by the view.
    pub pops: Vec<PopView>,
}

impl Default for SharedUi {
    fn default() -> Self {
        Self {
            score: 0,
            best: 0,
            record: false,
            hp: 0,
            max_hp: 3,
            floor: 1,
            stage: 1,
            loop_: 0,
            quota: 0,
            kills: 0,
            weapon: String::new(),
            energy: 0.0,
            muted: false,
            paused: false,
            modal: false,
            phase: Phase::Menu,
            panel: Panel::Main,
            revive_pending: false,
            revives_left: 1,
            viewport: Vec2::new(DESIGN[0], DESIGN[1]),
            move_stick: Default::default(),
            aim: Default::default(),
            dash_btn: Default::default(),
            pointer: Default::default(),
            pointer_down: Default::default(),
            pops: Vec::new(),
        }
    }
}

impl SharedUi {
    /// The grid scale: design units times this equal dp.
    pub fn ui_scale(&self) -> f32 {
        (self.viewport.x / DESIGN[0])
            .min(self.viewport.y / DESIGN[1])
            .max(1e-6)
    }
}

/// Copy the state the views need out of the world.
pub fn sync_shared_ui(world: &mut World, ui: &mut SharedUi) {
    let Some(run) = world.get_resource::<RunState>() else {
        return;
    };
    ui.score = run.essence;
    ui.best = run.best;
    ui.record = run.record;
    ui.floor = run.floor;
    ui.stage = run.stage;
    ui.loop_ = run.loop_;
    ui.quota = run.quota;
    ui.kills = run.kills;
    ui.paused = run.paused;
    ui.modal = run.modal();
    ui.phase = run.phase;
    ui.panel = run.panel;
    ui.revive_pending = run.revive_pending;
    ui.revives_left = run.revives_left;
    if let Some(player) = world
        .query::<&crate::sim::state::Player>()
        .iter(world)
        .next()
    {
        ui.hp = player.hp;
        ui.max_hp = crate::sim::state::MAX_HP;
        ui.weapon = player.weapon.name().to_string();
        ui.energy = player.energy / crate::sim::weapons::def(player.weapon).energy_max;
    }
    if let Some(save) = world.get_resource::<SaveGame>() {
        ui.muted = save.data.muted;
    }
    if let Some(pops) = world.get_resource::<Pops>() {
        ui.pops = pops
            .list
            .iter()
            .map(|(pos, t, amount)| PopView {
                pos: [pos.x, pos.y],
                t: *t,
                amount: *amount,
            })
            .collect();
    }
}

/// One score popup: world position, remaining life and essence gained, in sim
/// terms.
#[derive(Clone, Copy)]
pub struct PopView {
    pub pos: [f32; 2],
    pub t: f32,
    pub amount: i32,
}

/// Score popups, the same cream-on-ink voice as the HUD, lifted as they fade.
fn pops(ui: &SharedUi, s: f32, vp: [f32; 2]) -> View {
    if ui.pops.is_empty() {
        return Spacer();
    }
    let children: Vec<View> = ui
        .pops
        .iter()
        .map(|pop| {
            let frac = (pop.t / crate::sim::state::POP_LIFE).clamp(0.0, 1.0);
            let lift = 18.0 + 28.0 * (1.0 - frac);
            let half = 44.0;
            RBox(
                rect(
                    vp,
                    s,
                    [0.0; 4],
                    [
                        pop.pos[0] - half,
                        pop.pos[1] - lift - half,
                        pop.pos[0] + half,
                        pop.pos[1] - lift + half,
                    ],
                )
                .hit_passthrough(),
            )
            .child(label(
                Modifier::new(),
                &format!("+{}", pop.amount),
                20.0 + 9.0 * (1.0 - frac),
                CREAM,
                s,
            ))
        })
        .collect();
    ZStack(Modifier::new().fill_max_size()).child(children)
}

/// Root view: world viewport, HUD and touch layer, menu panels on top.
pub fn compose_root(ui: &SharedUi, sink: Sink) -> View {
    let s = ui.ui_scale();
    let vp = [ui.viewport.x, ui.viewport.y];
    let base = hud::compose(ui, s, vp, &sink);
    let touch = touch::compose(ui, s, vp);
    let overlay = match ui.phase {
        Phase::Menu => match ui.panel {
            Panel::Main => menus::compose_main(ui, s, vp, &sink),
            Panel::Death => menus::compose_death(ui, s, vp, &sink),
            Panel::None => touch.clone(),
        },
        // The ad is up but the SDK has not answered: the death panel stays
        // with the revive button gone, so the wait reads as loading.
        Phase::Break(BreakThen::Revive) if ui.revive_pending => {
            menus::compose_death(ui, s, vp, &sink)
        }
        Phase::Playing if ui.paused => menus::compose_pause(ui, s, vp, &sink),
        _ => touch.clone(),
    };
    let pops = pops(ui, s, vp);
    repose_ui::ZStack(Modifier::new().fill_max_size()).child((base, pops, touch, overlay))
}
