//! HUD: hearts, the weapon's energy and the buffs in hand on the left, essence
//! and the room on the top centre, the corner icon cluster on the right. Both
//! rows hug the top edge: the Row itself carries the absolute rect with the
//! bottom anchor at 0, so the box grows downward from the top instead of
//! centring in a full-height parent.

use repose_core::prelude::{Color, Modifier, View};
use repose_core::{AlignItems, Dp};
use repose_ui::{Box as RBox, Row, Spacer, ViewExt as _, ZStack};

use super::palette::*;
use super::{SharedUi, Sink, UiAction};

const HEART: f32 = 28.0;
const PIP: f32 = 13.0;
const BAR_W: f32 = 150.0;

pub fn compose(ui: &SharedUi, s: f32, vp: [f32; 2], sink: &Sink) -> View {
    if !matches!(ui.phase, crate::sim::state::Phase::Playing) {
        return Spacer();
    }
    let cluster_w = 3.0 * ICON_BUTTON + 2.0 * 12.0 + 24.0;
    let left = ZStack(Modifier::new().fill_max_size()).child(vec![
        hearts(ui, s, vp),
        energy(ui, s, vp),
        buffs(ui, s, vp),
        weapon_chip(ui, s, vp),
    ]);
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
        room_chip(ui, s),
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
            [0.0, vp[1] / s - 120.0, vp[0] / s, vp[1] / s - 86.0],
        )
        .hit_passthrough(),
    )
    .child(label(
        Modifier::new().align_self_center(),
        "MOVE WASD · AIM MOUSE · HOLD TO FIRE · SPACE DASH · E SKILL",
        16.0,
        CREAM,
        s,
    ))
}

/// One heart per hit point and one block per ward, the empty ones ink-tinted.
fn hearts(ui: &SharedUi, s: f32, vp: [f32; 2]) -> View {
    let mut children: Vec<View> = (0..ui.max_hp)
        .map(|i| {
            let fill = if i < ui.hp {
                CORAL
            } else {
                mix(CORAL, INK, 0.45)
            };
            pip(vp, s, 20.0 + i as f32 * (HEART + 8.0), 10.0, HEART, fill)
        })
        .collect();
    for block in 0..ui.shield {
        children.push(pip(
            vp,
            s,
            20.0 + (ui.max_hp + block) as f32 * (HEART + 8.0),
            10.0,
            HEART * 0.8,
            GOLD,
        ));
    }
    ZStack(Modifier::new().fill_max_size()).child(children)
}

fn pip(vp: [f32; 2], s: f32, x: f32, y: f32, size: f32, fill: Color) -> View {
    RBox(
        rect(vp, s, [0.0; 4], [x, y, x + size, y + size])
            .background(fill)
            .clip_rounded(Dp(size * 0.34 * s))
            .border(Dp(3.0 * s), INK, Dp(10.0 * s)),
    )
    .child(Spacer())
}

/// The weapon's energy under the hearts: cream track, cyan fill, coral when
/// it is nearly dry.
fn energy(ui: &SharedUi, s: f32, vp: [f32; 2]) -> View {
    let filled = (BAR_W * ui.energy.clamp(0.0, 1.0)).max(0.0);
    let track = RBox(
        rect(vp, s, [0.0; 4], [20.0, 46.0, 20.0 + BAR_W, 46.0 + 13.0])
            .background(CREAM)
            .border(Dp(2.5 * s), INK, Dp(8.0 * s)),
    )
    .child(Spacer());
    let bar = RBox(
        rect(vp, s, [0.0; 4], [20.0, 46.0, 20.0 + filled, 46.0 + 13.0])
            .background(if ui.energy < 0.25 { CORAL } else { CYAN })
            .clip_rounded(Dp(6.0 * s)),
    )
    .child(Spacer());
    ZStack(Modifier::new().fill_max_size()).child(vec![track, bar])
}

/// The gun in hand and what it rolled with, under the buffs: the build is
/// readable from the corner without pausing.
fn weapon_chip(ui: &SharedUi, s: f32, vp: [f32; 2]) -> View {
    if ui.weapon.is_empty() {
        return Spacer();
    }
    let text = if ui.weapon_props.is_empty() {
        format!("{} {}", ui.weapon, ui.weapon_tier)
    } else {
        format!(
            "{} {} · {}",
            ui.weapon,
            ui.weapon_tier,
            ui.weapon_props.join(" ")
        )
    };
    let width = 20.0 + text.chars().count() as f32 * 7.4 + 18.0;
    RBox(
        rect(vp, s, [0.0; 4], [20.0, 88.0, 20.0 + width, 88.0 + 20.0])
            .background(mix(SKY_DEEP, CREAM, 0.15))
            .clip_rounded(Dp(8.0 * s))
            .border(Dp(2.5 * s), INK, Dp(7.0 * s))
            .hit_passthrough(),
    )
    .child(label(Modifier::new(), &text, 13.0, CREAM, s))
}

/// The two buff slots, so the build is legible without a stat screen.
fn buffs(ui: &SharedUi, s: f32, vp: [f32; 2]) -> View {
    if ui.buffs.is_empty() {
        return Spacer();
    }
    let chips: Vec<View> = ui
        .buffs
        .iter()
        .enumerate()
        .map(|(index, name)| {
            let x = 20.0 + index as f32 * 104.0;
            RBox(
                rect(vp, s, [0.0; 4], [x, 64.0, x + 98.0, 64.0 + 20.0])
                    .background(GREEN)
                    .clip_rounded(Dp(8.0 * s))
                    .border(Dp(2.5 * s), INK, Dp(7.0 * s)),
            )
            .child(label(Modifier::new(), name, 13.0, INK, s))
        })
        .collect();
    ZStack(Modifier::new().fill_max_size()).child(chips)
}

/// Which room, how deep, and how many hostiles are still owed.
fn room_chip(ui: &SharedUi, s: f32) -> View {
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
            label(Modifier::new(), "ROOM", 15.0, CREAM, s),
            Row(Modifier::new()
                .gap(Dp(4.0 * s))
                .align_items(AlignItems::CENTER))
            .child(pips),
            if ui.room_open {
                label(Modifier::new(), "DOORS OPEN", 15.0, GREEN, s)
            } else {
                label(
                    Modifier::new(),
                    &format!("{} LEFT", ui.remaining),
                    15.0,
                    CORAL,
                    s,
                )
            },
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

fn chip_view(label_text: &str, value: &str, bg: Color, s: f32) -> View {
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
