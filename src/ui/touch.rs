//! Virtual sticks: the move stick on the left of the screen, the aim stick on
//! the right, each floating where the pointer lands. The dash button sits
//! between them and the skill button above it, so both thumbs keep their own
//! controls: left hand moves, right hand aims, fires, dashes and casts.

use glam::Vec2;
use repose_core::input::{PointerEvent, PointerKind};
use repose_core::prelude::{AlignItems, JustifyContent, Modifier, View};
use repose_core::{Vec2 as CoreVec2, locals};
use repose_ui::{Box as RBox, Spacer, ViewExt as _, ZStack};

use super::{SharedUi, TapHandle, palette};
use palette::{
    CORAL, CYAN, GOLD, INK, TOUCH_BG, TOUCH_CENTER, TOUCH_KNOB, TOUCH_KNOB_DARK, TOUCH_RING,
    TOUCH_SHADOW, mix,
};

/// How far the knob travels from the origin, in design units.
const MAX_R: f32 = 46.0;
/// The move stick claims the left of the screen, the aim stick the rest below
/// the HUD row so the corner icons stay reachable. Anchors, not pixels.
const MOVE_ZONE: [f32; 4] = [0.0, 0.0, 0.45, 1.0];
const AIM_ZONE: [f32; 4] = [0.55, 0.16, 1.0, 1.0];

#[derive(Default)]
pub struct TouchState {
    /// Stick deflection in `-1..=1`, the same analog value the keyboard reads
    /// as a unit vector.
    pub value: Vec2,
    /// Where the ring sits, in design units.
    pub origin: Vec2,
    pub active: bool,
    /// The pointer currently holding the stick, so a second finger cannot
    /// steal the origin out from under the first. Touch ids start at zero and
    /// the mouse is always zero, so the kind is part of the identity.
    owner: Option<Owner>,
    /// dp per design unit, republished every frame: the gesture outlives the
    /// closure that started it, and a resized window moves the grid.
    scale: f32,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Owner {
    kind: PointerKind,
    id: u64,
}

impl TouchState {
    /// Let go of the stick: `value` clears when the touch ends.
    pub fn release(&mut self) {
        self.value = Vec2::ZERO;
        self.active = false;
        self.owner = None;
    }
}

fn owner_of(event: &PointerEvent) -> Owner {
    Owner {
        kind: event.kind,
        id: event.id.0,
    }
}

/// Pointer position in design units: the widget tree lays out in dp.
fn design_pos(px: CoreVec2, scale: f32) -> Vec2 {
    let density = locals::effective_density_scale().max(1e-6);
    let scale = density * scale.max(1e-6);
    Vec2::new(px.x / scale, px.y / scale)
}

pub fn compose(ui: &SharedUi, s: f32, vp: [f32; 2]) -> View {
    if !matches!(ui.phase, crate::sim::state::Phase::Playing) || ui.paused || ui.modal {
        ui.move_stick.borrow_mut().release();
        ui.aim.borrow_mut().release();
        ui.dash_btn.borrow_mut().down = false;
        ui.skill_btn.borrow_mut().pressed = false;
        ui.skill2_btn.borrow_mut().pressed = false;
        ui.swap_btn.borrow_mut().pressed = false;
        return Spacer();
    }
    let move_zone = stick_zone(ui.move_stick.clone(), s, vp, MOVE_ZONE, false);
    let aim_zone = stick_zone(ui.aim.clone(), s, vp, AIM_ZONE, true);
    let dash = dash_button(ui, s, vp);
    let skill = tap_button(
        ui.skill_btn.clone(),
        1,
        ui.skill_cd,
        ui.skill_max,
        GOLD,
        "E",
        s,
        vp,
    );
    let skill2 = tap_button(
        ui.skill2_btn.clone(),
        0,
        ui.skill2_cd,
        ui.skill2_max,
        CYAN,
        "Q",
        s,
        vp,
    );
    let swap = tap_button(ui.swap_btn.clone(), 2, 0.0, 1.0, CORAL, "\u{21C4}", s, vp);
    ZStack(Modifier::new().fill_max_size()).child(vec![
        RBox(move_zone).child(Spacer()),
        RBox(aim_zone).child(Spacer()),
        dash,
        skill,
        skill2,
        swap,
        ring(ui.move_stick.clone(), s, vp),
        ring(ui.aim.clone(), s, vp),
    ])
}

/// A stick zone. `consumes` is what separates the two: the aim stick takes
/// the pointer, the move stick leaves a mouse press unconsumed so the arena
/// below still sees it and the player keeps shooting while steering. A finger
/// owns its pointer either way, or one thumb would aim with the hand that is
/// moving.
fn stick_zone(
    handle: super::TouchHandle,
    s: f32,
    vp: [f32; 2],
    anchors: [f32; 4],
    consumes: bool,
) -> Modifier {
    handle.borrow_mut().scale = s;
    palette::rect(vp, s, anchors, [0.0; 4])
        .on_pointer_down({
            let handle = handle.clone();
            move |e: PointerEvent| {
                let mut touch = handle.borrow_mut();
                if touch.owner.is_some() {
                    return;
                }
                touch.owner = Some(owner_of(&e));
                touch.active = true;
                touch.value = Vec2::ZERO;
                touch.origin = design_pos(e.window_position, touch.scale);
                if consumes {
                    e.consume();
                }
            }
        })
        .on_pointer_move({
            let handle = handle.clone();
            move |e: PointerEvent| {
                let mut touch = handle.borrow_mut();
                if touch.owner != Some(owner_of(&e)) {
                    return;
                }
                let here = design_pos(e.window_position, touch.scale);
                let mut delta = here - touch.origin;
                if delta.length() > MAX_R {
                    // The ring slides along with the finger rather than
                    // pinning to where the drag began.
                    touch.origin = here - delta.normalize_or_zero() * MAX_R;
                    delta = delta.normalize_or_zero() * MAX_R;
                }
                touch.value = delta / MAX_R;
                if consumes {
                    e.consume();
                }
            }
        })
        .on_pointer_up(release_for(&handle))
        .on_pointer_cancel(release_for(&handle))
}

fn release_for(handle: &super::TouchHandle) -> impl Fn(PointerEvent) + 'static {
    let handle = handle.clone();
    move |e: PointerEvent| {
        let mut touch = handle.borrow_mut();
        if touch.owner != Some(owner_of(&e)) {
            return;
        }
        touch.release();
    }
}

fn ring(handle: super::TouchHandle, s: f32, vp: [f32; 2]) -> View {
    let touch = handle.borrow();
    if !touch.active {
        return Spacer();
    }
    let at = touch.origin.to_array();
    let knob = (touch.origin + touch.value * MAX_R).to_array();
    ZStack(Modifier::new().fill_max_size()).child(vec![
        palette::disc(vp, s, at, MAX_R + 13.0, TOUCH_SHADOW),
        palette::disc(vp, s, at, MAX_R + 3.0, TOUCH_BG),
        palette::disc(vp, s, at, MAX_R + 3.0, TOUCH_RING),
        palette::disc(vp, s, at, 4.0, TOUCH_CENTER),
        palette::disc(vp, s, knob, 16.0, TOUCH_KNOB_DARK),
        palette::disc(vp, s, knob, 13.0, TOUCH_KNOB),
    ])
}

/// The dash button: held, not clicked, so the shell can see the press.
fn dash_button(ui: &SharedUi, s: f32, vp: [f32; 2]) -> View {
    let side = 58.0;
    let x = vp[0] - side - 22.0;
    let y = vp[1] - side - 22.0;
    let handle = ui.dash_btn.clone();
    RBox(
        palette::rect(vp, s, [0.0; 4], [x, y, x + side, y + side])
            .background(palette::CORAL)
            .border(
                repose_core::Dp(3.0 * s),
                palette::INK,
                repose_core::Dp(16.0 * s),
            )
            .on_pointer_down({
                let handle = handle.clone();
                move |e: PointerEvent| {
                    handle.borrow_mut().down = true;
                    e.consume();
                }
            })
            .on_pointer_up({
                let handle = handle.clone();
                move |e: PointerEvent| {
                    handle.borrow_mut().down = false;
                    e.consume();
                }
            })
            .on_pointer_cancel({
                let handle = handle.clone();
                move |e: PointerEvent| {
                    handle.borrow_mut().down = false;
                    e.consume();
                }
            }),
    )
    .child(palette::icon("bolt", 30.0, s))
}

/// A tapped action button: the two skills and the weapon swap. Dimmed while
/// it is on cooldown, with the remaining time swept off the face like a clock.
fn tap_button(
    handle: TapHandle,
    slot: usize,
    cd: f32,
    max: f32,
    face: repose_core::prelude::Color,
    glyph: &str,
    s: f32,
    vp: [f32; 2],
) -> View {
    let side = 46.0;
    // Skills sit in a column above the dash; the swap sits to their left.
    let (x, y) = match slot {
        0 => (vp[0] - 2.0 * side - 34.0, vp[1] - 2.0 * side - 34.0),
        1 => (vp[0] - 2.0 * side - 34.0, vp[1] - side - 22.0),
        _ => (vp[0] - 3.0 * side - 44.0, vp[1] - side - 22.0),
    };
    let mid = [x + side * 0.5, y + side * 0.5];
    let radius = side * 0.5;
    let ready = cd <= 0.0;
    let frac = if max > 0.0 {
        (cd / max).clamp(0.0, 1.0)
    } else {
        0.0
    };
    ZStack(Modifier::new().fill_max_size()).child(vec![
        palette::disc(vp, s, mid, radius + 4.0, INK),
        palette::disc(
            vp,
            s,
            mid,
            radius,
            if ready { face } else { mix(face, INK, 0.5) },
        ),
        palette::disc(
            vp,
            s,
            [mid[0], mid[1] - (1.0 - frac) * radius],
            radius,
            mix(face, INK, 0.6),
        ),
        RBox(
            palette::rect(vp, s, [0.0; 4], [x, y, x + side, y + side])
                .align_items(AlignItems::CENTER)
                .justify_content(JustifyContent::CENTER)
                .hit_passthrough(),
        )
        .child(palette::label(Modifier::new(), glyph, 20.0, INK, s)),
        RBox(
            palette::rect(vp, s, [0.0; 4], [x, y, x + side, y + side])
                .on_pointer_down({
                    let handle = handle.clone();
                    move |e: PointerEvent| {
                        handle.borrow_mut().pressed = true;
                        e.consume();
                    }
                })
                .on_pointer_up({
                    let handle = handle.clone();
                    move |e: PointerEvent| {
                        handle.borrow_mut().pressed = false;
                        e.consume();
                    }
                })
                .on_pointer_cancel({
                    let handle = handle.clone();
                    move |e: PointerEvent| {
                        handle.borrow_mut().pressed = false;
                        e.consume();
                    }
                }),
        )
        .child(Spacer()),
    ])
}
