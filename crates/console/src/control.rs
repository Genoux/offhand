//! Controls and menus.
//!
//! Hand-built rather than iced's own where the difference is motion: a
//! toggle that redraws instantly from its boolean has nowhere to put a
//! position, and the travel is the part that acknowledges the click.

use crate::theme::{
    dissolve, mix, ACCENT, BG, CONTROL_HEIGHT, CONTROL_TEXT, EDGE, FAINT, FG, HAIRLINE,
    ICON_BUTTON, LINE, MICRO, MUTED, ON_ACCENT, RADIUS, RAISED,
};
use crate::Message;
use iced::widget::{button, column, container, row, slider, svg, text, Space};
use iced::{Background, Border, Color, Element, Fill, Length, Theme};

fn control_border(colour: Color) -> Border {
    Border {
        color: colour,
        width: HAIRLINE,
        radius: RADIUS.into(),
    }
}

/// A toggle whose knob travels rather than teleports.
///
/// Built by hand because iced's toggler redraws instantly from its boolean and
/// has nowhere to put a position. The knob is placed by two flexible spaces
/// either side of it, so its travel is just the ratio between them, and the
/// track colour crosses over on the same curve.
///
/// `travel` is 0 at the moment of the click and 1 when it has arrived; the
/// knob moves toward `value` over that, so a toggle flipped back mid-flight
/// simply reverses.
const KNOB_SIZE: f32 = 12.0;
const TRACK_WIDTH: f32 = 32.0;
const TRACK_HEIGHT: f32 = 18.0;

pub(crate) fn toggle(
    value: bool,
    travel: f32,
    on_change: fn(bool) -> Message,
) -> Element<'static, Message> {
    let at = if value { travel } else { 1.0 - travel };
    let left = (at * 1000.0) as u16;

    let knob = container(Space::new())
        .width(Length::Fixed(KNOB_SIZE))
        .height(Length::Fixed(KNOB_SIZE))
        .style(move |_| container::Style {
            background: Some(Background::Color(mix(MUTED, ON_ACCENT, at))),
            border: Border {
                radius: (KNOB_SIZE / 2.0).into(),
                ..Default::default()
            },
            ..Default::default()
        });

    let track = container(
        row![
            Space::new().width(Length::FillPortion(left.max(1))),
            knob,
            Space::new().width(Length::FillPortion((1000 - left).max(1))),
        ]
        .align_y(iced::Center),
    )
    .width(Length::Fixed(TRACK_WIDTH))
    .height(Length::Fixed(TRACK_HEIGHT))
    .padding([3, 3])
    .style(move |_| container::Style {
        background: Some(Background::Color(mix(LINE, ACCENT, at))),
        border: Border {
            radius: (TRACK_HEIGHT / 2.0).into(),
            ..Default::default()
        },
        ..Default::default()
    });

    button(track)
        .padding([(CONTROL_HEIGHT - TRACK_HEIGHT) / 2.0, 0.0])
        .style(ghost)
        .on_press(on_change(!value))
        .into()
}

/// A slider with its value beside it, so the number is always readable rather
/// than something you infer from a handle position.
pub(crate) fn value_slider<'a>(
    range: std::ops::RangeInclusive<u32>,
    value: u32,
    on_change: fn(u32) -> Message,
    label: &str,
) -> Element<'a, Message> {
    row![
        container(crate::interaction::hover(move |amount| slider(
            range, value, on_change
        )
        .height(CONTROL_HEIGHT)
        .style(move |_theme, _status| {
            slider::Style {
                rail: slider::Rail {
                    backgrounds: (Background::Color(ACCENT), Background::Color(LINE)),
                    width: 2.0,
                    border: Border::default(),
                },
                handle: slider::Handle {
                    shape: slider::HandleShape::Circle { radius: 5.0 },
                    background: Background::Color(mix(FG, ACCENT, amount.get() * 0.12)),
                    border_width: 0.0,
                    border_color: Color::TRANSPARENT,
                },
            }
        })
        .into()))
        .width(iced::Fill)
        .max_width(140),
        Space::new().width(12),
        container(text(label.to_string()).size(MICRO).color(MUTED))
            .width(Length::Fixed(56.0))
            .align_x(iced::alignment::Horizontal::Right),
    ]
    .align_y(iced::Center)
    .into()
}

fn selection_check(current: bool, fade: f32) -> Element<'static, Message> {
    if current {
        icon(
            include_bytes!("../icons/check.svg"),
            14.0,
            dissolve(ACCENT, fade),
        )
    } else {
        Space::new().width(14).into()
    }
}

fn menu_hover(amount: f32) -> button::Style {
    button::Style {
        background: Some(Background::Color(dissolve(FG, 0.055 * amount))),
        border: Border {
            radius: 5.0.into(),
            ..Default::default()
        },
        ..Default::default()
    }
}

pub(crate) fn option_row(
    title: &str,
    note: String,
    current: bool,
    fade: f32,
    on_press: Message,
) -> Element<'static, Message> {
    let ink = if current { FG } else { MUTED };
    let mut block = column![text(title.to_string())
        .size(CONTROL_TEXT)
        .color(dissolve(ink, fade))
        .wrapping(text::Wrapping::None)];
    if !note.is_empty() {
        block = block.push(Space::new().height(3));
        block = block.push(text(note).size(MICRO).color(dissolve(MUTED, fade)));
    }

    // A long device note must wrap before it can push the checkmark off the edge.
    crate::interaction::hover(move |warmth| {
        button(
            row![container(block).width(Fill), selection_check(current, fade)]
                .spacing(8)
                .align_y(iced::Center),
        )
        .width(Fill)
        .padding([7, 11])
        .style(move |_, _| menu_hover(warmth.get() * fade))
        .on_press(on_press)
        .into()
    })
}

pub(crate) fn icon(glyph: &'static [u8], size: f32, colour: Color) -> Element<'static, Message> {
    iced::widget::Svg::new(svg::Handle::from_memory(glyph))
        .width(size)
        .height(size)
        .opacity(colour.a)
        .style(move |_, _| svg::Style {
            color: Some(Color { a: 1.0, ..colour }),
        })
        .into()
}

pub(crate) fn icon_button(
    glyph: Element<'static, Message>,
    message: Message,
    fade: f32,
    active: bool,
) -> Element<'static, Message> {
    crate::interaction::hover(move |hover| {
        button(container(glyph).center(ICON_BUTTON))
            .padding(0)
            .style(move |_, status| {
                let fill = if active || status == button::Status::Pressed {
                    0.055
                } else {
                    0.035 * hover.get()
                };
                button::Style {
                    background: Some(Background::Color(dissolve(FG, fill * fade))),
                    border: Border {
                        radius: RADIUS.into(),
                        ..Default::default()
                    },
                    ..Default::default()
                }
            })
            .on_press(message)
            .into()
    })
}

pub(crate) fn close_btn(message: Message, fade: f32) -> Element<'static, Message> {
    icon_button(
        icon(
            include_bytes!("../icons/close.svg"),
            14.0,
            dissolve(FAINT, fade),
        ),
        message,
        fade,
        false,
    )
}

/// A 7px dot. The only place the accent appears besides a primary button.
pub(crate) fn pip(colour: Color) -> Element<'static, Message> {
    container(Space::new().width(0))
        .width(Length::Fixed(7.0))
        .height(Length::Fixed(7.0))
        .style(move |_| container::Style {
            background: Some(Background::Color(colour)),
            border: Border {
                radius: 3.5.into(),
                ..Default::default()
            },
            ..Default::default()
        })
        .into()
}

fn rule(colour: Color) -> Element<'static, Message> {
    container(Space::new().width(Fill))
        .height(Length::Fixed(1.0))
        .style(move |_| container::Style {
            background: Some(Background::Color(colour)),
            ..Default::default()
        })
        .into()
}

pub(crate) fn action_msg(
    label: &str,
    primary: bool,
    on_press: impl Into<Option<Message>>,
) -> Element<'static, Message> {
    action_faded(label, primary, 1.0, on_press)
}

pub(crate) fn action_faded(
    label: &str,
    primary: bool,
    fade: f32,
    on_press: impl Into<Option<Message>>,
) -> Element<'static, Message> {
    action_padded(label, primary, fade, 11.0, on_press)
}

pub(crate) fn action_padded(
    label: &str,
    primary: bool,
    fade: f32,
    padding: f32,
    on_press: impl Into<Option<Message>>,
) -> Element<'static, Message> {
    let on_press = on_press.into();
    let enabled = on_press.is_some();
    let ink = if !enabled {
        MUTED
    } else if primary {
        ON_ACCENT
    } else {
        FG
    };
    // An enabled control carries more weight than a disabled one: at 13px the
    // regular face reads as greyed-out even when it is coloured full strength.
    let face = if enabled {
        crate::theme::SEMIBOLD
    } else {
        crate::theme::UI_FONT
    };
    crate::interaction::hover(move |warmth| {
        button(
            text(label.to_string())
                .size(CONTROL_TEXT)
                .height(CONTROL_HEIGHT)
                .align_y(iced::Center)
                .font(face)
                .color(crate::theme::emerge(ink, fade))
                // A button is as wide as its label, full stop. Left to wrap, a
                // "Download" beside a long path folded onto two lines and then
                // clipped, because the row had already given the path every pixel
                // it asked for.
                .wrapping(text::Wrapping::None),
        )
        .padding([0.0, padding])
        .style(move |_theme, status| {
            let paint = |colour: Color| crate::theme::emerge(colour, fade);
            if matches!(status, button::Status::Disabled) {
                let fill = paint(BG);
                return button::Style {
                    background: Some(Background::Color(fill)),
                    text_color: paint(MUTED),
                    border: control_border(paint(LINE)),
                    ..Default::default()
                };
            }
            let pressed = matches!(status, button::Status::Pressed);
            let hovered = if pressed { 1.0 } else { warmth.get() };
            // Press pulls the fill towards the background rather than adding a
            // travel offset: the label is centred, and moving it a pixel down
            // reflows the row it sits in.
            let sink = if pressed { 0.18 } else { 0.0 };
            let primary_fill = paint(mix(mix(ACCENT, FG, hovered * 0.12), BG, sink));
            button::Style {
                background: Some(Background::Color(if primary {
                    primary_fill
                } else {
                    dissolve(FG, 0.045 * hovered * fade)
                })),
                text_color: paint(if primary { ON_ACCENT } else { FG }),
                border: control_border(if primary {
                    primary_fill
                } else {
                    paint(mix(EDGE, FG, 0.06 * hovered))
                }),
                ..Default::default()
            }
        })
        .on_press_maybe(if fade > 0.5 { on_press } else { None })
        .into()
    })
}

/// Text that behaves like a link: no chrome at all, just the label.
fn ghost(_theme: &Theme, _status: button::Status) -> button::Style {
    button::Style {
        background: None,
        text_color: FG,
        border: Border::default(),
        ..Default::default()
    }
}

pub(crate) fn more_btn(
    index: usize,
    copied: bool,
    warmth: f32,
    open: bool,
) -> Element<'static, Message> {
    let glyph = if copied {
        icon(include_bytes!("../icons/check.svg"), 16.0, ACCENT)
    } else {
        let tone = if open { FG } else { dissolve(MUTED, warmth) };
        icon(include_bytes!("../icons/more.svg"), 16.0, tone)
    };
    icon_button(glyph, Message::EntryMenu(index), 1.0, open)
}

/// The surface a menu is drawn on: the microphone dialog's material, at menu
/// scale, with a deeper shadow because it floats over the rows rather than
/// over a scrim.
pub(crate) fn menu_panel<'a>(fade: f32, items: Vec<Element<'a, Message>>) -> Element<'a, Message> {
    container(column(items))
        .padding(5)
        .width(Length::Fixed(MENU_WIDTH))
        .style(move |_theme| container::Style {
            background: Some(Background::Color(dissolve(mix(BG, RAISED, 0.66), fade))),
            border: control_border(dissolve(EDGE, fade)),
            shadow: iced::Shadow {
                color: dissolve(Color::BLACK, 0.28 * fade),
                offset: iced::Vector::new(0.0, 4.0),
                blur_radius: 14.0,
            },
            ..Default::default()
        })
        .into()
}

const MENU_WIDTH: f32 = 180.0;

pub(crate) fn menu_item(
    label: &'static str,
    tag: &'static str,
    current: bool,
    fade: f32,
    on_press: Message,
) -> Element<'static, Message> {
    let ink = if current { FG } else { MUTED };
    crate::interaction::hover(move |hover| {
        button(
            row![
                selection_check(current, fade),
                text(label)
                    .size(CONTROL_TEXT)
                    .height(ICON_BUTTON)
                    .align_y(iced::Center)
                    .color(dissolve(ink, fade)),
                Space::new().width(Fill),
                text(tag).size(MICRO).color(dissolve(FAINT, fade)),
            ]
            .spacing(6)
            .align_y(iced::Center),
        )
        .width(Fill)
        .padding([0, 8])
        .style(move |_, _| menu_hover(hover.get() * fade))
        .on_press(on_press)
        .into()
    })
}

pub(crate) fn menu_rule(fade: f32) -> Element<'static, Message> {
    container(rule(dissolve(EDGE, fade))).padding([4, 8]).into()
}
