//! HUD: the three bars the run is actually about (health, armor, energy) on
//! the left, coins and the room across the top, the corner cluster on the
//! right. Armor is its own bar because armor is the resource that decides
//! whether a mistake is survivable.

use repose_core::prelude::{Color, Modifier, View};
use repose_core::{AlignItems, Dp};
use repose_ui::{Box as RBox, Row, Spacer, ViewExt as _, ZStack};

use super::palette::*;
use super::{SharedUi, Sink, UiAction};

const BAR_W: f32 = 168.0;
const BAR_H: f32 = 13.0;
const TOP: f32 = 10.0;

pub fn compose(ui: &SharedUi, s: f32, vp: [f32; 2], sink: &Sink) -> View {
    if !matches!(
        ui.phase,
        crate::sim::state::Phase::Playing | crate::sim::state::Phase::Choosing
    ) {
        return Spacer();
    }
    let cluster_w = 3.0 * ICON_BUTTON + 2.0 * 12.0 + 24.0;
    let left = ZStack(Modifier::new().fill_max_size()).child(vec![
        bar(ui.hp, ui.max_hp, vp, s, TOP),
        bar(ui.armor, ui.max_armor, vp, s, TOP + 17.0),
        energy(ui, s, vp),
        weapon_chip(ui, s, vp),
        statuses(ui, s, vp),
        buffs(ui, s, vp),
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
        chip_view("ESSENCE", &ui.essence_held.to_string(), GOLD, s),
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

/// The opening-floor control hint, gone the moment the player has landed two
/// kills. A first run should never be guessing which key does what.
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
        "WASD MOVE · MOUSE AIM · HOLD TO FIRE · SPACE DASH · E SKILL · TAB SWAP",
        15.0,
        CREAM,
        s,
    ))
}

/// A pips-and-track bar: health as hearts, armor as blocks. One row each, so
/// three hearts of six reads at a glance on a phone.
fn bar(value: i32, max: i32, vp: [f32; 2], s: f32, y: f32) -> View {
    let mut children: Vec<View> = Vec::new();
    if y == TOP {
        for i in 0..max {
            children.push(pip(
                vp,
                s,
                20.0 + i as f32 * 22.0,
                y,
                18.0,
                if i < value {
                    CORAL
                } else {
                    mix(CORAL, INK, 0.55)
                },
            ));
        }
    } else {
        let track_w = BAR_W * 0.62;
        children.push(
            RBox(
                rect(vp, s, [0.0; 4], [20.0, y, 20.0 + track_w, y + BAR_H])
                    .background(mix(INK, CREAM, 0.18))
                    .clip_rounded(Dp(6.0 * s))
                    .hit_passthrough(),
            )
            .child(Spacer()),
        );
        let filled = track_w * (value as f32 / max.max(1) as f32).clamp(0.0, 1.0);
        if filled > 1.0 {
            children.push(
                RBox(
                    rect(vp, s, [0.0; 4], [20.0, y, 20.0 + filled, y + BAR_H])
                        .background(CYAN)
                        .clip_rounded(Dp(6.0 * s))
                        .hit_passthrough(),
                )
                .child(Spacer()),
            );
        }
    }
    ZStack(Modifier::new().fill_max_size()).child(children)
}

fn pip(vp: [f32; 2], s: f32, x: f32, y: f32, size: f32, fill: Color) -> View {
    RBox(
        rect(vp, s, [0.0; 4], [x, y, x + size, y + size])
            .background(fill)
            .clip_rounded(Dp(size * 0.3 * s))
            .hit_passthrough(),
    )
    .child(Spacer())
}

/// Essence as a track under the bars: the ammunition, the currency, and the
/// thing that runs out. One bar for both, because it is one pool.
fn energy(ui: &SharedUi, s: f32, vp: [f32; 2]) -> View {
    let y = TOP + 40.0;
    let frac = ui.essence.clamp(0.0, 1.0);
    let filled = BAR_W * frac;
    let track = RBox(
        rect(vp, s, [0.0; 4], [20.0, y, 20.0 + BAR_W, y + BAR_H])
            .background(mix(INK, CREAM, 0.18))
            .clip_rounded(Dp(6.0 * s))
            .hit_passthrough(),
    )
    .child(Spacer());
    let fill = RBox(
        rect(
            vp,
            s,
            [0.0; 4],
            [20.0, y, 20.0 + filled.max(2.0), y + BAR_H],
        )
        .background(if frac < 0.25 { CORAL } else { CYAN })
        .clip_rounded(Dp(6.0 * s))
        .hit_passthrough(),
    )
    .child(Spacer());
    let readout = label(
        Modifier::new(),
        &format!("{}/{}", ui.essence_held, ui.essence_max.round() as i32),
        12.0,
        CREAM,
        s,
    );
    ZStack(Modifier::new().fill_max_size()).child(vec![track, fill, readout])
}

/// Whatever is on the player right now, above the buff slots: burning, frozen,
/// poisoned, stunned, shocked.
fn statuses(ui: &SharedUi, s: f32, vp: [f32; 2]) -> View {
    if ui.statuses.is_empty() {
        return Spacer();
    }
    let mut children: Vec<View> = ui
        .statuses
        .iter()
        .enumerate()
        .map(|(index, name)| {
            let x = 20.0 + index as f32 * 96.0;
            RBox(
                rect(vp, s, [0.0; 4], [x, 74.0, x + 90.0, 74.0 + 19.0])
                    .background(CORAL)
                    .clip_rounded(Dp(7.0 * s))
                    .border(Dp(2.0 * s), INK, Dp(6.0 * s))
                    .hit_passthrough(),
            )
            .child(label(Modifier::new(), name, 11.0, CREAM, s))
        })
        .collect();
    if children.len() > 4 {
        children.truncate(4);
    }
    ZStack(Modifier::new().fill_max_size()).child(children)
}

/// The gun in hand and the one behind it, so the swap is never a guess.
fn weapon_chip(ui: &SharedUi, s: f32, vp: [f32; 2]) -> View {
    if ui.weapon.is_empty() {
        return Spacer();
    }
    let props = if ui.weapon_props.is_empty() {
        String::new()
    } else {
        format!(" · {}", ui.weapon_props.join(" "))
    };
    let text = format!("{} {}{}", ui.weapon, ui.weapon_tier, props);
    let width = 24.0 + text.chars().count() as f32 * 7.0;
    RBox(
        rect(vp, s, [0.0; 4], [20.0, 72.0, 20.0 + width, 72.0 + 20.0])
            .background(mix(SKY_DEEP, CREAM, 0.12))
            .clip_rounded(Dp(8.0 * s))
            .border(Dp(2.5 * s), INK, Dp(7.0 * s))
            .hit_passthrough(),
    )
    .child(label(Modifier::new(), &text, 13.0, CREAM, s))
}

/// The buffs in hand, so the build is readable without pausing.
fn buffs(ui: &SharedUi, s: f32, vp: [f32; 2]) -> View {
    if ui.buffs.is_empty() {
        return Spacer();
    }
    let mut children: Vec<View> = ui
        .buffs
        .iter()
        .enumerate()
        .map(|(index, (name, _))| {
            let x = 20.0 + (index % 4) as f32 * 96.0;
            let y = 96.0 + (index / 4) as f32 * 22.0;
            RBox(
                rect(vp, s, [0.0; 4], [x, y, x + 90.0, y + 19.0])
                    .background(GREEN)
                    .clip_rounded(Dp(7.0 * s))
                    .border(Dp(2.0 * s), INK, Dp(6.0 * s))
                    .hit_passthrough(),
            )
            .child(label(Modifier::new(), name, 11.0, INK, s))
        })
        .collect();
    // Free slots, so the player knows there is room to build.
    for index in ui.buffs.len()..4 {
        let x = 20.0 + index as f32 * 96.0;
        children.push(
            RBox(
                rect(vp, s, [0.0; 4], [x, 96.0, x + 90.0, 96.0 + 19.0])
                    .background(mix(SKY_DEEP, INK, 0.4))
                    .clip_rounded(Dp(7.0 * s))
                    .border(Dp(2.0 * s), INK, Dp(6.0 * s))
                    .hit_passthrough(),
            )
            .child(Spacer()),
        );
    }
    ZStack(Modifier::new().fill_max_size()).child(children)
}

/// Which room, how deep, and how many hostiles are still owed.
fn room_chip(ui: &SharedUi, s: f32) -> View {
    RBox(chip(CREAM, s)).child(
        Row(Modifier::new()
            .gap(Dp(7.0 * s))
            .align_items(AlignItems::CENTER))
        .child((
            label(Modifier::new(), "STAGE", 15.0, CREAM, s),
            label(Modifier::new(), &ui.stage.to_string(), 27.0, CREAM, s),
            label(Modifier::new(), "ROOM", 15.0, CREAM, s),
            label(
                Modifier::new(),
                &format!("{}/{}", ui.floor, crate::sim::state::MAX_FLOOR),
                27.0,
                CREAM,
                s,
            ),
            if ui.room_open {
                label(Modifier::new(), "GO", 15.0, GREEN, s)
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
