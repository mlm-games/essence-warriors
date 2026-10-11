mod hud;
pub mod menus;
pub mod palette;
pub mod touch;

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::{Arc, Mutex};

use bevy_ecs::prelude::*;
use glam::Vec2;
use repose_core::Dp;
use repose_core::prelude::{Modifier, View};
use repose_ui::ViewExt as _;
use repose_ui::{Box as RBox, Spacer, ZStack};

use crate::sim::heroes;
use crate::sim::progression;
use crate::sim::rooms;
use crate::sim::save::SaveGame;
use crate::sim::state::{BreakThen, Panel, Phase, Player, Pops, RunState};
use crate::sim::status::Statuses;
use crate::sim::weapons;
use palette::{CORAL, CREAM, GOLD, label, rect};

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
    TakeBuff(u8),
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

/// A tapped action button: the two skills and the weapon swap.
#[derive(Clone, Default)]
pub struct TapButton {
    pub pressed: bool,
}

pub type TapHandle = Rc<RefCell<TapButton>>;

/// One warrior on the roster row.
#[derive(Clone)]
pub struct CharCard {
    pub name: &'static str,
    pub role: &'static str,
    pub blurb: &'static str,
    pub skill: &'static str,
    pub skill2: &'static str,
    pub hp: i32,
    pub armor: i32,
    /// The essence pool. It is ammunition and currency both.
    pub essence: i32,
    pub crit: i32,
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
    pub picks: u32,
    pub needed: u32,
}

/// A door on the arena wall: where it is and whether it is open.
#[derive(Clone, Copy)]
pub struct DoorBadge {
    pub pos: [f32; 2],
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
    pub armor: i32,
    pub max_armor: i32,
    /// The pool: what you can still fire with, and what you can still spend.
    pub essence: f32,
    pub essence_max: f32,
    /// The count, so the HUD reads a number rather than a bar alone.
    pub essence_held: i32,
    pub crit: f32,
    pub floor: u32,
    pub stage: u32,
    pub loop_: u32,
    pub remaining: u32,
    /// The gun in hand, and the one behind it.
    pub weapon: String,
    pub weapon_tier: &'static str,
    pub weapon_props: Vec<&'static str>,
    pub offhand: String,
    pub buffs: Vec<(&'static str, &'static str)>,
    pub buff_free: usize,
    /// Whatever is on the player: burning, frozen, poisoned, stunned, shocked.
    pub statuses: Vec<&'static str>,
    pub character: &'static str,
    pub skill_name: &'static str,
    pub skill_cd: f32,
    pub skill_max: f32,
    pub skill2_name: &'static str,
    pub skill2_cd: f32,
    pub skill2_max: f32,
    /// Banked essence, for the menus.
    pub bank: i64,
    pub chars: Vec<CharCard>,
    pub arms: Vec<ArmCard>,
    pub doors: Vec<DoorBadge>,
    pub banner: Option<(String, f32)>,
    pub room_open: bool,
    /// The buff offer, when one is open: name, blurb, and what it costs out of
    /// the same pool the guns burn.
    pub offer: Vec<(&'static str, &'static str, i32)>,
    /// The price you just could not pay, for as long as it shows.
    pub offer_note: Option<i32>,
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
    pub skill_btn: TapHandle,
    pub skill2_btn: TapHandle,
    pub swap_btn: TapHandle,
    /// Score popups, lifted and faded by the view.
    pub pops: Vec<PopView>,
}

impl Default for SharedUi {
    fn default() -> Self {
        Self {
            score: 0,
            best: 0,
            record: false,
            hp: 6,
            max_hp: 6,
            armor: 5,
            max_armor: 5,
            essence: 1.0,
            essence_max: 1.0,
            essence_held: 0,
            crit: 0.05,
            floor: 1,
            stage: 1,
            loop_: 0,
            remaining: 0,
            weapon: String::new(),
            weapon_tier: "COMMON",
            weapon_props: Vec::new(),
            offhand: String::new(),
            buffs: Vec::new(),
            statuses: Vec::new(),
            buff_free: crate::sim::state::BUFF_SLOTS,
            character: "VOLT",
            skill_name: "AEGIS",
            skill_cd: 0.0,
            skill_max: 1.0,
            skill2_name: "TWIN SHOT",
            skill2_cd: 0.0,
            skill2_max: 1.0,
            bank: 0,
            chars: Vec::new(),
            arms: Vec::new(),
            doors: Vec::new(),
            banner: None,
            room_open: false,
            offer: Vec::new(),
            offer_note: None,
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
            skill2_btn: Default::default(),
            swap_btn: Default::default(),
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
    ui.offer_note = run.offer_note;
    ui.offer = run
        .offer
        .iter()
        .flatten()
        .map(|buff| (buff.name(), buff.blurb(), crate::sim::buffs::price(*buff)))
        .collect();

    if let Some(player) = world.query::<&Player>().iter(world).next().copied() {
        let slot = player.weapon();
        ui.hp = player.hp;
        ui.max_hp = player.max_hp;
        ui.armor = player.armor;
        ui.max_armor = player.max_armor;
        ui.essence = player.essence / player.essence_max().max(1.0);
        ui.essence_max = player.essence_max();
        ui.essence_held = (run.essence as f32).max(0.0) as i32;
        ui.crit = player.crit;
        ui.weapon = crate::sim::weapons::def(slot.id).name.to_string();
        ui.weapon_tier = slot.rarity().name();
        ui.weapon_props = slot.prop.iter().map(|prop| prop.name()).collect();
        let off = player.weapons[player.other()];
        ui.offhand = crate::sim::weapons::def(off.id).name.to_string();
        ui.buffs = player
            .buffs
            .iter()
            .flatten()
            .map(|buff| (buff.name(), buff.blurb()))
            .collect();
        ui.buff_free = crate::sim::state::BUFF_SLOTS - player.buff_count();
        ui.statuses = world
            .query::<&Statuses>()
            .iter(world)
            .next()
            .map(|statuses| {
                let mut names = Vec::new();
                if statuses.burn_t > 0.0 {
                    names.push("BURN");
                }
                if statuses.poison_t > 0.0 {
                    names.push("POISON");
                }
                if statuses.freeze_t > 0.0 {
                    names.push("FROZEN");
                }
                if statuses.stun_t > 0.0 {
                    names.push("STUNNED");
                }
                if statuses.shock_t > 0.0 {
                    names.push("SHOCKED");
                }
                names
            })
            .unwrap_or_default();
        let def = heroes::def(player.character);
        ui.character = def.name;
        ui.skill_name = def.skill.name();
        ui.skill_cd = player.skill_cd;
        ui.skill_max = def.skill_cd;
        ui.skill2_name = def.skill2.name();
        ui.skill2_cd = player.skill2_cd;
        ui.skill2_max = def.skill2_cd;
    } else {
        let def = heroes::def(run.character);
        ui.hp = def.hp;
        ui.max_hp = def.hp;
        ui.armor = def.armor;
        ui.max_armor = def.armor;
        ui.essence = 1.0;
        ui.essence_max = def.essence as f32;
        ui.essence_held = 0;
        ui.crit = def.crit as f32 / 100.0;
        ui.character = def.name;
        ui.skill_name = def.skill.name();
        ui.skill_max = def.skill_cd;
        ui.skill2_name = def.skill2.name();
        ui.skill2_max = def.skill2_cd;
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
                    skill: def.skill.name(),
                    skill2: def.skill2.name(),
                    hp: def.hp,
                    armor: def.armor,
                    essence: def.essence,
                    crit: def.crit,
                    price: def.price,
                    owned: heroes::owns(&save.data, *id),
                    selected: *id == selected,
                }
            })
            .collect();
        let arms: Vec<ArmCard> = weapons::ALL
            .iter()
            .map(|id| ArmCard {
                name: crate::sim::weapons::def(*id).name,
                blurb: crate::sim::weapons::def(*id).blurb,
                price: progression::weapon_price(*id),
                owned: progression::owns_weapon(&save.data, *id),
                picks: progression::forge_progress(&save.data, *id),
                needed: weapons::RARITIES[2].forge_picks(),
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

/// One score popup: world position, remaining life and essence gained.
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

/// The three cards a blessing room puts in front of the player.
pub fn compose_buff_offer(ui: &SharedUi, s: f32, vp: [f32; 2], sink: &Sink) -> View {
    let cards: Vec<View> = ui
        .offer
        .iter()
        .enumerate()
        .map(|(index, (name, blurb, cost))| {
            menus::buff_card(ui, s, vp, name, blurb, *cost, index as u8, sink)
        })
        .collect();
    RBox(
        Modifier::new()
            .fill_max_size()
            .background(palette::SCRIM)
            .input_blocker(),
    )
    .child(
        RBox(Modifier::new().align_self_center()).child(
            repose_ui::Column(
                Modifier::new()
                    .gap(Dp(14.0 * s))
                    .align_items(repose_core::prelude::AlignItems::CENTER),
            )
            .child((
                label(Modifier::new(), "TAKE A BLESSING", 32.0, CREAM, s),
                // The pool is on the table with the price, because the whole
                // decision is what it costs to fire.
                label(
                    Modifier::new(),
                    &format!("{} ESSENCE IN THE POOL", ui.essence_held),
                    17.0,
                    GOLD,
                    s,
                ),
                if let Some(price) = ui.offer_note {
                    label(
                        Modifier::new(),
                        &format!("NOT ENOUGH — {} SHORT", price),
                        17.0,
                        CORAL,
                        s,
                    )
                } else {
                    Spacer()
                },
                repose_ui::Row(
                    Modifier::new()
                        .gap(Dp(14.0 * s))
                        .align_items(repose_core::prelude::AlignItems::CENTER),
                )
                .child(cards),
            )),
        ),
    )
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
        Phase::Choosing => compose_buff_offer(ui, s, vp, &sink),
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
