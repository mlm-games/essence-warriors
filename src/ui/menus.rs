//! Menu panels: title, warriors, armory, game over, pause, and the blessing
//! cards. A cream card with the ink outline over a scrimmed sky, centred on
//! the design grid. Every card is readable from a phone in landscape.

use repose_core::prelude::{AlignItems, Color, Dp, Modifier, View};
use repose_core::text::TextAlign;
use repose_core::{JustifyContent, PaddingValues, Sp};
use repose_ui::TextStyle as _;
use repose_ui::{Box as RBox, Column, Row, ViewExt as _};

use super::palette::*;
use super::{SharedUi, Sink, UiAction};

pub fn compose_main(ui: &SharedUi, s: f32, vp: [f32; 2], sink: &Sink) -> View {
    let content = Column(
        Modifier::new()
            .gap(Dp(8.0 * s))
            .align_items(AlignItems::CENTER),
    )
    .child((
        centered("ESSENCE WARRIORS", 48.0, s),
        centered("CLEAR THE ROOM. TAKE THE CHEST. PICK A DOOR.", 15.0, s),
        row(
            s,
            vec![
                chip_row("ESSENCE", &ui.bank.to_string(), GOLD, s),
                chip_row("BEST", &ui.best.to_string(), CREAM, s),
            ],
        ),
        button("PLAY", GOLD, 30.0, s, UiAction::Play, sink, false),
        row(
            s,
            vec![
                button("WARRIORS", CYAN, 18.0, s, UiAction::Warriors, sink, false),
                button("ARMORY", GREEN, 18.0, s, UiAction::Armory, sink, false),
            ],
        ),
        button(
            if ui.muted { "SOUND OFF" } else { "SOUND ON" },
            CORAL,
            16.0,
            s,
            UiAction::Mute,
            sink,
            false,
        ),
    ));
    panel(vp, s, content)
}

/// The roster: stats, both skills, and the price. The stat line is the whole
/// argument for a warrior, so it is printed, not implied.
pub fn compose_warriors(ui: &SharedUi, s: f32, vp: [f32; 2], sink: &Sink) -> View {
    let mut cards: Vec<View> = Vec::new();
    for (index, card) in ui.chars.iter().enumerate() {
        let index = index as u8;
        let face = if card.selected {
            GOLD
        } else if card.owned {
            CYAN
        } else {
            mix(CREAM, INK, 0.1)
        };
        let action = if card.owned {
            UiAction::SelectCharacter(index)
        } else {
            UiAction::BuyCharacter(index)
        };
        let caption = if card.selected {
            "SELECTED".to_string()
        } else if card.owned {
            "SELECT".to_string()
        } else {
            format!("{}", card.price)
        };
        cards.push(
            RBox(
                Modifier::new()
                    .size(Dp(196.0 * s), Dp(150.0 * s))
                    .background(face)
                    .border(Dp(3.0 * s), INK, Dp(14.0 * s))
                    .padding_values(PaddingValues {
                        left: Dp(12.0 * s),
                        right: Dp(12.0 * s),
                        top: Dp(8.0 * s),
                        bottom: Dp(8.0 * s),
                    }),
            )
            .child(
                Column(
                    Modifier::new()
                        .gap(Dp(2.0 * s))
                        .align_items(AlignItems::CENTER),
                )
                .child((
                    label_plain(Modifier::new(), card.name, 23.0, INK, s),
                    label_plain(Modifier::new(), card.role, 12.0, INK, s),
                    label_plain(
                        Modifier::new(),
                        &format!(
                            "{} HP  {} ARM  {} NRG  {}% CRIT",
                            card.hp, card.armor, card.essence, card.crit
                        ),
                        12.0,
                        mix(INK, CREAM, 0.2),
                        s,
                    ),
                    label_plain(
                        Modifier::new(),
                        &format!("{} / {}", card.skill, card.skill2),
                        11.0,
                        mix(INK, CREAM, 0.35),
                        s,
                    ),
                    button(&caption, CREAM, 15.0, s, action, sink, false),
                )),
            ),
        );
    }
    let bottom = cards.split_off(3);
    let content = Column(
        Modifier::new()
            .gap(Dp(9.0 * s))
            .align_items(AlignItems::CENTER),
    )
    .child((
        centered("WARRIORS", 34.0, s),
        chip_row("ESSENCE", &ui.bank.to_string(), GOLD, s),
        row(s, cards),
        row(s, bottom),
        button("BACK", CORAL, 18.0, s, UiAction::Back, sink, false),
    ));
    panel(vp, s, content)
}

/// The armory: what the forge has taken and what is still for sale. A gun has
/// to be picked up a set number of times before it counts, and a rarer gun
/// needs more.
pub fn compose_armory(ui: &SharedUi, s: f32, vp: [f32; 2], sink: &Sink) -> View {
    let mut cards: Vec<View> = Vec::new();
    for (index, card) in ui.arms.iter().enumerate() {
        let caption = if card.owned {
            "OWNED".to_string()
        } else if card.picks > 0 {
            format!("{}/{}", card.picks, card.needed)
        } else {
            format!("{}", card.price)
        };
        let action = if card.owned {
            UiAction::Back
        } else {
            UiAction::BuyWeapon(index as u8)
        };
        cards.push(
            RBox(
                Modifier::new()
                    .size(Dp(268.0 * s), Dp(94.0 * s))
                    .background(if card.owned { CYAN } else { CREAM })
                    .border(Dp(3.0 * s), INK, Dp(12.0 * s))
                    .padding_values(PaddingValues {
                        left: Dp(14.0 * s),
                        right: Dp(14.0 * s),
                        top: Dp(8.0 * s),
                        bottom: Dp(8.0 * s),
                    }),
            )
            .child(Row(Modifier::new().align_items(AlignItems::CENTER)).child((
                Column(Modifier::new().gap(Dp(2.0 * s))).child((
                    label_plain(Modifier::new(), card.name, 21.0, INK, s),
                    wrapped(card.blurb, 11.0, s),
                )),
                spacer(s, 10.0),
                button(&caption, GOLD, 13.0, s, action, sink, !card.owned),
            ))),
        );
    }
    let bottom = cards.split_off(3);
    let content = Column(
        Modifier::new()
            .gap(Dp(8.0 * s))
            .align_items(AlignItems::CENTER),
    )
    .child((
        centered("ARMORY", 34.0, s),
        chip_row("ESSENCE", &ui.bank.to_string(), GOLD, s),
        Column(Modifier::new().gap(Dp(8.0 * s)))
            .child(row(s, cards))
            .child(row(s, bottom)),
        button("BACK", CORAL, 18.0, s, UiAction::Back, sink, false),
    ));
    panel(vp, s, content)
}

/// One blessing card. The same card in the room and in the offer.
/// A blessing card. It is a purchase, so it carries its price, and a card you
/// cannot afford is dimmed and silent: the second mouth of the pool is the
/// whole point, and a choice you are allowed to make for free is not one.
pub fn buff_card(
    ui: &SharedUi,
    s: f32,
    _vp: [f32; 2],
    name: &'static str,
    blurb: &'static str,
    cost: i32,
    index: u8,
    sink: &Sink,
) -> View {
    let held = ui.essence_held;
    let affordable = held >= cost;
    RBox(
        Modifier::new()
            .size(Dp(224.0 * s), Dp(142.0 * s))
            .background(if affordable {
                GREEN
            } else {
                mix(GREEN, CREAM, 0.55)
            })
            .border(Dp(3.0 * s), INK, Dp(16.0 * s))
            .on_click({
                let sink = sink.clone();
                move || {
                    if affordable {
                        sink.lock().unwrap().push(UiAction::TakeBuff(index))
                    }
                }
            }),
    )
    .child(
        Column(
            Modifier::new()
                .gap(Dp(5.0 * s))
                .align_items(AlignItems::CENTER),
        )
        .child((
            label_plain(Modifier::new(), name, 23.0, INK, s),
            wrapped(blurb, 13.0, s),
            label_plain(Modifier::new(), &format!("{} ESSENCE", cost), 17.0, INK, s),
        )),
    )
}

pub fn compose_death(ui: &SharedUi, s: f32, vp: [f32; 2], sink: &Sink) -> View {
    let can_revive = ui.revives_left > 0 && !ui.revive_pending;
    let content = Column(
        Modifier::new()
            .gap(Dp(8.0 * s))
            .align_items(AlignItems::CENTER),
    )
    .child((
        centered("THE HOLLOW KEEPS YOU", 34.0, s),
        row(
            s,
            vec![
                chip_row("ESSENCE", &ui.score.to_string(), GOLD, s),
                chip_row("BEST", &ui.best.to_string(), CREAM, s),
            ],
        ),
        if ui.record {
            centered("NEW BEST ROOM", 19.0, s)
        } else {
            centered(" ", 19.0, s)
        },
        button(
            if ui.revive_pending {
                "LOADING…"
            } else {
                "REVIVE (AD)"
            },
            GOLD,
            23.0,
            s,
            UiAction::Revive,
            sink,
            !can_revive,
        ),
        button("RETRY", CYAN, 23.0, s, UiAction::Retry, sink, false),
        button("MENU", CORAL, 17.0, s, UiAction::Menu, sink, false),
    ));
    panel(vp, s, content)
}

pub fn compose_pause(ui: &SharedUi, s: f32, vp: [f32; 2], sink: &Sink) -> View {
    let content = Column(
        Modifier::new()
            .gap(Dp(8.0 * s))
            .align_items(AlignItems::CENTER),
    )
    .child((
        centered("PAUSED", 42.0, s),
        chip_row("ROOM", &format!("{}-{}", ui.stage, ui.floor), GOLD, s),
        chip_row("ESSENCE", &ui.essence_held.to_string(), CREAM, s),
        button("RESUME", GREEN, 24.0, s, UiAction::Pause, sink, false),
        button("MENU", CORAL, 17.0, s, UiAction::Menu, sink, false),
    ));
    panel(vp, s, content)
}

/// The scrim over the whole surface, the cream card centred in it.
fn panel(_vp: [f32; 2], s: f32, content: View) -> View {
    let card = RBox(
        Modifier::new()
            .align_self_center()
            .background(CREAM)
            .border(Dp(4.0 * s), INK, Dp(20.0 * s))
            .shadow_with_color(Dp(0.0), Dp(6.0 * s), BUTTON_SHADOW)
            .padding_values(PaddingValues {
                left: Dp(26.0 * s),
                right: Dp(26.0 * s),
                top: Dp(18.0 * s),
                bottom: Dp(20.0 * s),
            }),
    )
    .child(content);
    RBox(
        Modifier::new()
            .fill_max_size()
            .background(SCRIM)
            .align_items(AlignItems::CENTER)
            .justify_content(JustifyContent::CENTER)
            .input_blocker(),
    )
    .child(card)
}

fn row(s: f32, children: Vec<View>) -> View {
    Row(Modifier::new()
        .gap(Dp(10.0 * s))
        .align_items(AlignItems::CENTER))
    .child(children)
}

fn spacer(s: f32, side: f32) -> View {
    RBox(Modifier::new().size(Dp(side * s), Dp(1.0 * s))).child(repose_ui::Spacer())
}

fn centered(text: &str, size: f32, s: f32) -> View {
    label_plain(Modifier::new(), text, size, INK, s)
}

/// A blurb that has to wrap inside a card rather than run off its edge.
fn wrapped(text: &str, size: f32, s: f32) -> View {
    repose_ui::Text(text.to_string())
        .size(Sp(size * s))
        .text_align(TextAlign::Center)
        .font_family(FONT)
        .color(INK)
        .line_height(Sp(size * s * 1.15))
        .modifier(Modifier::new())
}

fn chip_row(label_text: &str, value: &str, bg: Color, s: f32) -> View {
    RBox(chip(bg, s)).child(label_plain(
        Modifier::new(),
        &format!("{label_text}: {value}"),
        20.0,
        INK,
        s,
    ))
}

fn button(
    text: &str,
    bg: Color,
    font_size: f32,
    s: f32,
    action: UiAction,
    sink: &Sink,
    disabled: bool,
) -> View {
    let mut m = chunky(bg, 14.0, 7.0, s);
    if disabled {
        m = m.disabled();
    } else {
        m = m.on_click({
            let sink = sink.clone();
            move || sink.lock().unwrap().push(action)
        });
    }
    RBox(m).child(label_plain(Modifier::new(), text, font_size, INK, s))
}
