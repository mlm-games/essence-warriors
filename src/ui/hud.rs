//! HUD: hearts and the weapon's energy on the left, essence and the stage in
//! the top centre, the corner icon cluster on the right. Both rows hug the
//! top edge: the Row itself carries the absolute rect with the bottom anchor
//! at 0, so the box grows downward from the top instead of centring in a
//! full-height parent (which parks the row in the middle of the screen).

use repose_core::prelude::{Modifier, View};
use repose_core::{AlignItems, Dp};
use repose_ui::{Box as RBox, Row, Spacer, ViewExt as _, ZStack};

use super::palette::*;
use super::{SharedUi, Sink, UiAction};

const HEART: f32 = 30.0;
const PIP: f32 = 13.0;
const BAR_W: f32 = 150.0;

pub fn compose(ui: &SharedUi, s: f32, vp: [f32; 2], sink: &Sink) -> View {
    if !matches!(ui.phase, crate::sim::state::Phase::Playing) {
        return Spacer();
    }
    let cluster_w = 3.0 * ICON_BUTTON + 2.0 * 12.0 + 24.0;
    let left =
        ZStack(Modifier::new().fill_max_size()).child(vec![hearts(ui, s, vp), energy(ui, s, vp)]);
    let centre = Row(rect(
        vp,
        s,
        [0.0, 0.0, 1.0, 0.0],
        [20.0, 10.0, -cluster_w - 20.0, 0.0],
    )
    .gap(Dp(10.0 * s))
    .align_items(AlignItems::START))
    .child(vec![
        chip_view("ESSENCE", &ui.score.to_string(), GOLD, s),
        floor_chip(ui, s),
    ]);
    let cluster = Row(rect(
        vp,
        s,
        [1.0, 0.0, 1.0, 0.0],
        [-(3.0 * ICON_BUTTON + 2.0 * 12.0), 10.0, -12.0, 0.0],
    )
    .gap(Dp(12.0 * s))
    .align_items(AlignItems::START))
    .child((
        icon_button("pause", s, UiAction::Pause, sink, ui.paused),
        icon_button(
            if ui.muted { "volume_off" } else { "volume_up" },
            s,
            UiAction::Mute,
            sink,
            false,
        ),
        icon_button("menu", s, UiAction::Menu, sink, false),
    ));
    ZStack(Modifier::new().fill_max_size()).child(vec![left, centre, cluster, hint(ui, s, vp)])
}

/// The opening-floor control hint: one line, centred low, gone the moment the
/// player has landed two kills.
fn hint(ui: &SharedUi, s: f32, vp: [f32; 2]) -> View {
    if !ui.hint {
        return Spacer();
    }
    RBox(
        rect(
            vp,
            s,
            [0.0; 4],
            [0.0, vp[1] / s - 74.0, vp[0] / s, vp[1] / s - 34.0],
        )
        .hit_passthrough(),
    )
    .child(label(
        Modifier::new().align_self_center(),
        "MOVE WASD · AIM MOUSE · HOLD TO FIRE · SPACE DASH",
        17.0,
        CREAM,
        s,
    ))
}

/// One heart per hit point, filled per hit point, the empty one ink-tinted.
fn hearts(ui: &SharedUi, s: f32, vp: [f32; 2]) -> View {
    let children: Vec<View> = (0..ui.max_hp)
        .map(|i| {
            let fill = if i < ui.hp {
                CORAL
            } else {
                mix(CORAL, INK, 0.45)
            };
            RBox(
                rect(
                    vp,
                    s,
                    [0.0; 4],
                    [
                        20.0 + i as f32 * (HEART + 8.0),
                        10.0,
                        20.0 + i as f32 * (HEART + 8.0) + HEART,
                        10.0 + HEART,
                    ],
                )
                .background(fill)
                .border(Dp(3.0 * s), INK, Dp(12.0 * s)),
            )
            .child(Spacer())
        })
        .collect();
    ZStack(Modifier::new().fill_max_size()).child(children)
}

/// The weapon's energy under the hearts: cream track, cyan fill, coral when
/// it is nearly dry.
fn energy(ui: &SharedUi, s: f32, vp: [f32; 2]) -> View {
    let filled = (BAR_W * ui.energy.clamp(0.0, 1.0)).max(0.0);
    let track = RBox(
        rect(vp, s, [0.0; 4], [20.0, 48.0, 20.0 + BAR_W, 48.0 + 13.0])
            .background(CREAM)
            .border(Dp(2.5 * s), INK, Dp(8.0 * s)),
    )
    .child(Spacer());
    let bar = RBox(
        rect(vp, s, [0.0; 4], [20.0, 48.0, 20.0 + filled, 48.0 + 13.0])
            .background(if ui.energy < 0.25 { CORAL } else { CYAN })
            .clip_rounded(Dp(6.0 * s)),
    )
    .child(Spacer());
    ZStack(Modifier::new().fill_max_size()).child(vec![track, bar])
}

/// Stage and floor: one pip per floor of the stage, gold when reached, plus
/// the loop count once a run has come back around.
fn floor_chip(ui: &SharedUi, s: f32) -> View {
    let pips: Vec<View> = (1..=5)
        .map(|floor| {
            let on = floor <= ui.floor;
            RBox(
                Modifier::new()
                    .size(Dp(PIP * s), Dp(PIP * s))
                    .background(if on { GOLD } else { mix(GOLD, INK, 0.5) })
                    .border(Dp(2.0 * s), INK, Dp(4.0 * s)),
            )
            .child(Spacer())
        })
        .collect();
    RBox(chip(CREAM, s)).child(
        Row(Modifier::new()
            .gap(Dp(7.0 * s))
            .align_items(AlignItems::CENTER))
        .child((
            label(Modifier::new(), "STAGE", 15.0, CREAM, s),
            label(Modifier::new(), &ui.stage.to_string(), 27.0, CREAM, s),
            label(Modifier::new(), "FLOOR", 15.0, CREAM, s),
            Row(Modifier::new()
                .gap(Dp(4.0 * s))
                .align_items(AlignItems::CENTER))
            .child(pips),
            if ui.loop_ > 0 {
                label(
                    Modifier::new(),
                    &format!("LOOP {}", ui.loop_),
                    15.0,
                    CORAL,
                    s,
                )
            } else {
                Spacer()
            },
        )),
    )
}

fn chip_view(label_text: &str, value: &str, bg: repose_core::prelude::Color, s: f32) -> View {
    RBox(chip(bg, s)).child(
        Row(Modifier::new()
            .gap(Dp(7.0 * s))
            .align_items(AlignItems::CENTER))
        .child((
            label(Modifier::new(), label_text, 15.0, CREAM, s),
            label(Modifier::new(), value, 27.0, CREAM, s),
        )),
    )
}
