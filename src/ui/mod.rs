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

use crate::sim::heroes;
use crate::sim::progression;
use crate::sim::rooms::{self, Reward};
use crate::sim::save::SaveGame;
use crate::sim::state::{BreakThen, Panel, Phase, Pops, RunState};
use crate::sim::weapons;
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
    Warriors,
    Armory,
    Back,
    SelectCharacter(u8),
    BuyCharacter(u8),
    BuyWeapon(u8),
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

/// The skill button: pressed, because a skill is a tap.
#[derive(Clone, Default)]
pub struct SkillButton {
    pub pressed: bool,
}

pub type SkillHandle = Rc<RefCell<SkillButton>>;

/// One warrior on the roster row.
#[derive(Clone)]
pub struct CharCard {
    pub name: &'static str,
    pub role: &'static str,
    pub blurb: &'static str,
    pub skill: &'static str,
    pub price: i64,
    pub owned: bool,
    pub selected: bool,
}

/// One weapon in the armory.
#[derive(Clone)]
pub struct ArmCard {
    pub name: &'static str,
    pub blurb: &'static str,
    pub price: i64,
    pub owned: bool,
    pub forge: u32,
}

/// A door on the arena wall, and what it pays.
#[derive(Clone, Copy)]
pub struct DoorBadge {
    pub pos: [f32; 2],
    pub reward: Reward,
    pub open: bool,
    pub hot: bool,
}

#[derive(Clone)]
pub struct SharedUi {
    pub score: i32,
    pub best: u32,
    pub record: bool,
    pub hp: i32,
    pub max_hp: i32,
    pub shield: i32,
    pub floor: u32,
    pub stage: u32,
    pub loop_: u32,
    pub remaining: u32,
    pub weapon: String,
    pub weapon_tier: &'static str,
    pub weapon_props: Vec<&'static str>,
    pub energy: f32,
    /// The buffs in the two slots, in the order the HUD shows them.
    pub buffs: Vec<&'static str>,
    pub character: &'static str,
    pub skill_name: &'static str,
    /// Seconds left on the skill cooldown.
    pub skill_cd: f32,
    pub skill_max: f32,
    /// Banked essence, for the menus.
    pub bank: i64,
    pub chars: Vec<CharCard>,
    pub arms: Vec<ArmCard>,
    pub doors: Vec<DoorBadge>,
    pub banner: Option<(String, f32)>,
    pub room_open: bool,
    /// The opening-floor control hint, up until the player has the idea.
    pub hint: bool,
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
    pub skill_btn: SkillHandle,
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
            shield: 0,
            floor: 1,
            stage: 1,
            loop_: 0,
            remaining: 0,
            weapon: String::new(),
            weapon_tier: "COMMON",
            weapon_props: Vec::new(),
            energy: 0.0,
            buffs: Vec::new(),
            character: "VOLT",
            skill_name: "OVERDRIVE",
            skill_cd: 0.0,
            skill_max: 1.0,
            bank: 0,
            chars: Vec::new(),
            arms: Vec::new(),
            doors: Vec::new(),
            banner: None,
            room_open: false,
            hint: false,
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
            skill_btn: Default::default(),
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
    let Some(run) = world.get_resource::<RunState>().cloned() else {
        return;
    };
    ui.score = run.essence;
    ui.best = run.best;
    ui.record = run.record;
    ui.floor = run.floor;
    ui.stage = run.stage;
    ui.loop_ = run.loop_;
    ui.remaining = run.remaining;
    ui.paused = run.paused;
    ui.modal = run.modal();
    ui.phase = run.phase;
    ui.panel = run.panel;
    ui.revive_pending = run.revive_pending;
    ui.revives_left = run.revives_left;
    ui.hint = run.floor == 1 && run.remaining > 0 && run.loop_ == 0 && run.kills < 2;

    if let Some(player) = world
        .query::<&crate::sim::state::Player>()
        .iter(world)
        .next()
        .copied()
    {
        ui.hp = player.hp;
        ui.max_hp = crate::sim::state::MAX_HP;
        ui.shield = player.shield;
        ui.weapon = player.weapon.name().to_string();
        ui.weapon_tier = player.tier.name();
        ui.weapon_props = player
            .props
            .iter()
            .flatten()
            .map(|prop| prop.name())
            .collect();
        ui.energy = player.energy / weapons::def(player.weapon).energy_max;
        ui.buffs = player
            .buffs
            .iter()
            .flatten()
            .map(|buff| buff.name())
            .collect();
        ui.character = heroes::def(player.character).name;
        ui.skill_name = heroes::def(player.character).skill_name;
        ui.skill_max = heroes::def(player.character).skill_cd;
        ui.skill_cd = player.skill_cd;
    } else {
        let character = heroes::def(run.character);
        ui.hp = crate::sim::state::MAX_HP;
        ui.max_hp = crate::sim::state::MAX_HP;
        ui.character = character.name;
        ui.skill_name = character.skill_name;
        ui.skill_max = character.skill_cd;
        ui.skill_cd = 0.0;
    }

    let (bank, chars, arms) = {
        let Some(save) = world.get_resource::<SaveGame>() else {
            return;
        };
        ui.muted = save.data.muted;
        let selected = save.data.character();
        let chars: Vec<CharCard> = heroes::ALL
            .iter()
            .map(|id| {
                let def = heroes::def(*id);
                CharCard {
                    name: def.name,
                    role: def.role,
                    blurb: def.blurb,
                    skill: def.skill_name,
                    price: def.price,
                    owned: progression::owns_character(&save.data, *id),
                    selected: *id == selected,
                }
            })
            .collect();
        let arms: Vec<ArmCard> = weapons::ALL
            .iter()
            .map(|id| ArmCard {
                name: id.name(),
                blurb: id.blurb(),
                price: progression::weapon_price(*id),
                owned: progression::owns_weapon(&save.data, *id),
                forge: progression::forge_progress(&save.data, *id),
            })
            .collect();
        (save.data.essence, chars, arms)
    };
    ui.bank = bank;
    ui.chars = chars;
    ui.arms = arms;

    let hot = rooms::hovered(world);
    let room = world.get_resource::<rooms::Room>().cloned();
    ui.doors = room
        .as_ref()
        .map(|room| {
            room.doors
                .iter()
                .map(|door| DoorBadge {
                    pos: door.pos.to_array(),
                    reward: door.reward,
                    open: room.open,
                    hot: hot.map(|taken| taken.side == door.side).unwrap_or(false),
                })
                .collect()
        })
        .unwrap_or_default();
    ui.room_open = room.as_ref().map(|room| room.open).unwrap_or(false);
    ui.banner = room
        .as_ref()
        .filter(|room| room.banner_t > 0.0)
        .map(|room| (room.kind.name().to_string(), room.banner_t));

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
            Panel::Warriors => menus::compose_warriors(ui, s, vp, &sink),
            Panel::Armory => menus::compose_armory(ui, s, vp, &sink),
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
