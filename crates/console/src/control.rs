//! The controls a row can hold, and the rules between rows.
//!
//! Hand-built rather than iced's own where the difference is motion: a
//! toggle that redraws instantly from its boolean has nowhere to put a
//! position, and the travel is the part that acknowledges the click.

use crate::theme::{
    dissolve, mix, ACCENT, BG, BODY, CONTROL_PAD, CONTROL_TEXT, EDGE, FAINT, FG, HAIRLINE, LABEL,
    LINE, MICRO, MUTED, ON_ACCENT, RADIUS, RAIL_ON, RAISED,
};
use crate::Message;
use iced::widget::{button, canvas, column, container, row, slider, text, Canvas, Space};
use iced::{Background, Border, Color, Element, Fill, Font, Length, Point, Theme};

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
/// The switch, in sizes rather than in corners.
///
/// Both radii here are written as half a height because both shapes are round
/// by construction - a circle in a pill - and not because a corner was chosen.
/// They are deliberately *not* `RADIUS`: a later pass unifying the window's
/// corner radii would land on these two `6.0`s and `9.0`s, and squaring off the
/// switch is not what that pass would have meant to do.
const KNOB_SIZE: f32 = 12.0;
const TRACK_WIDTH: f32 = 34.0;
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
        .padding(0)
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
        .height(14)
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
        .width(Length::Fixed(140.0)),
        Space::new().width(12),
        container(text(label.to_string()).size(MICRO).color(MUTED))
            .width(Length::Fixed(56.0))
            .align_x(iced::alignment::Horizontal::Right),
    ]
    .align_y(iced::Center)
    .into()
}

/// One choosable thing on its own line, for the microphone dialog.
///
/// The rail's language, reused: `RAIL_ON` behind the current one, and hover
/// approaching that fill without arriving at it, so "this is the one you are
/// using" and "this is the one you are about to click" never read as the same
/// state. Which is the whole reason this exists instead of a `pick_list` menu -
/// iced's menu has one selection fill and gives it to whatever the pointer is
/// over, so it can only ever show the second of those two things.
///
/// `note` is the second line, and "" means the row has none rather than an
/// empty one - the same rule `setting` follows, for the same reason: a device
/// with nothing to explain should not be taller than its neighbours.
pub(crate) fn option_row(
    title: &str,
    note: String,
    current: bool,
    fade: f32,
    on_press: Message,
) -> Element<'static, Message> {
    let ink = if current { FG } else { MUTED };
    let mut block = column![text(title.to_string())
        .size(BODY)
        .color(dissolve(ink, fade))
        .wrapping(text::Wrapping::None)];
    if !note.is_empty() {
        block = block.push(Space::new().height(3));
        // `MUTED`, not the `FAINT` a second line usually gets. `FAINT` is sized
        // for 11px meta - a timestamp, a month - and it sits at 3.07:1 on the
        // `RAIL_ON` the current row is painted with. A note here says why a row
        // is not what it looks like - that the pinned microphone is unplugged -
        // so it is text rather than decoration and gets a colour that clears
        // the bar: 4.60:1 on that fill, 5.59:1 on the panel.
        block = block.push(text(note).size(MICRO).color(dissolve(MUTED, fade)));
    }

    // The mark, not the fill, is what says which microphone is on. `RAIL_ON`
    // over the panel is 1.23:1, and it is also what hover paints, so state and
    // cursor said the same thing in the same material and every row swept past
    // impersonated the current one. A dot in the accent the toggles and sliders
    // already mean "on" with says it once - and says it as a bright mark rather
    // than a near-black luminance step, which is the first thing a video encoder drops
    // on a streamed desktop. Trailing, so the labels keep the left edge they
    // share with the dialog title, and width-matched when absent so no row
    // shifts as the choice moves.
    let mark: Element<'static, Message> = if current {
        container(Space::new().width(6).height(6))
            .style(move |_theme| container::Style {
                background: Some(Background::Color(dissolve(ACCENT, fade))),
                border: Border {
                    radius: 3.0.into(),
                    ..Default::default()
                },
                ..Default::default()
            })
            .into()
    } else {
        Space::new().width(6).into()
    };

    // `Fill` on the block rather than a spacer between it and the mark. A
    // spacer is only what is left over, so a note wide enough to use the whole
    // row took it to zero and pushed the mark off the edge - which is how the
    // current row became the one row with no mark on it. Bounded, a long note
    // wraps instead, and the mark keeps its 6px whatever the device is called.
    crate::interaction::hover(move |warmth| {
        button(
            row![container(block).width(Fill), mark]
                .spacing(8)
                .align_y(iced::Center),
        )
        .width(Fill)
        .padding([9, 11])
        .style(move |_theme, _status| {
            let fill = if current { 1.0 } else { 0.55 * warmth.get() };
            button::Style {
                // `RAIL_ON` at `fill` alpha over the panel, which is the same
                // colour `mix` gave at rest and nothing at all once the dialog
                // is gone - a row walked to `RAISED` would have stayed a solid
                // bar inside a panel that had already left.
                background: Some(Background::Color(dissolve(RAIL_ON, fill * fade))),
                text_color: dissolve(ink, fade),
                border: Border {
                    radius: RADIUS.into(),
                    ..Default::default()
                },
                ..Default::default()
            }
        })
        .on_press(on_press)
        .into()
    })
}

/// The × that shuts a dialog. `ghost`, because a close button is the one
/// control in a dialog that should not compete with what the dialog is asking.
pub(crate) fn close_btn(fade: f32) -> Element<'static, Message> {
    crate::interaction::hover(move |warmth| {
        button(text("\u{00d7}").size(17))
            .padding([0, 4])
            .style(move |_theme, status| button::Style {
                text_color: dissolve(mix(MUTED, FG, warmth.get()), fade),
                ..ghost(&Theme::Dark, status)
            })
            .on_press(Message::ClosePicker)
            .into()
    })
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

pub(crate) fn vertical_hairline() -> Element<'static, Message> {
    container(Space::new().height(Fill))
        .width(Length::Fixed(1.0))
        .height(Fill)
        .style(|_| container::Style {
            background: Some(Background::Color(LINE)),
            ..Default::default()
        })
        .into()
}

pub(crate) fn hairline() -> Element<'static, Message> {
    rule(LINE)
}

/// The same rule, in the only colour that is visible on a card.
pub(crate) fn card_rule() -> Element<'static, Message> {
    rule(EDGE)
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
    action_padded(label, primary, fade, CONTROL_PAD, on_press)
}

pub(crate) fn action_padded(
    label: &str,
    primary: bool,
    fade: f32,
    padding: [f32; 2],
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
    let face = Font {
        weight: if enabled {
            iced::font::Weight::Semibold
        } else {
            iced::font::Weight::Normal
        },
        ..crate::theme::UI_FONT
    };
    crate::interaction::hover(move |warmth| {
        button(
            text(label.to_string())
                .size(CONTROL_TEXT)
                .font(face)
                .color(crate::theme::emerge(ink, fade))
                // A button is as wide as its label, full stop. Left to wrap, a
                // "Download" beside a long path folded onto two lines and then
                // clipped, because the row had already given the path every pixel
                // it asked for.
                .wrapping(text::Wrapping::None),
        )
        .padding(padding)
        .style(move |_theme, status| {
            let paint = |colour: Color| crate::theme::emerge(colour, fade);
            if matches!(status, button::Status::Disabled) {
                let fill = paint(crate::theme::RAISED);
                return button::Style {
                    background: Some(Background::Color(fill)),
                    text_color: paint(MUTED),
                    border: control_border(fill),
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
                    paint(mix(
                        BG,
                        crate::theme::RAISED,
                        (0.65 + hovered * 0.35) * (1.0 - sink),
                    ))
                })),
                text_color: paint(if primary { ON_ACCENT } else { FG }),
                border: control_border(if primary {
                    primary_fill
                } else {
                    paint(mix(BG, EDGE, 0.35 + hovered * 0.35))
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
/// The slot the row's menu button sits in, on the meta line of a transcript.
/// Fixed size at every warmth so hovering never changes the row's height (see
/// `entry_row`); only the glyph's opacity moves, using the row's own fade so
/// it settles in lockstep with the highlight rather than snapping in on top
/// of it. The grey behind it is its own hover, so the row's highlight and
/// "this is what you are about to click" stay two different things.
///
/// Drawn rather than picked from a font so it matches the rest of the chrome
/// instead of arriving as someone else's glyph. Copied swaps it for a tick in
/// the accent for as long as `COPIED`, because the menu that held Copy has
/// already gone and the row is the only place left to say it worked.
const MORE_SLOT: f32 = 22.0;
const MORE_GLYPH: f32 = 13.0;

pub(crate) fn more_btn(
    index: usize,
    copied: bool,
    warmth: f32,
    open: bool,
) -> Element<'static, Message> {
    let opacity = if copied || open { 1.0 } else { warmth };
    crate::interaction::hover(move |hover| {
        button(
            container(
                Canvas::new(Glyph {
                    colour: dissolve(if copied { ACCENT } else { MUTED }, opacity),
                    copied,
                })
                .width(Length::Fixed(MORE_GLYPH))
                .height(Length::Fixed(MORE_GLYPH)),
            )
            .center(Length::Fixed(MORE_SLOT)),
        )
        .on_press(Message::EntryMenu(index))
        .padding(0)
        .style(move |_, _| button::Style {
            background: Some(Background::Color(dissolve(
                RAIL_ON,
                if open { 1.0 } else { hover.get() },
            ))),
            border: Border {
                radius: RADIUS.into(),
                ..Default::default()
            },
            ..Default::default()
        })
        .into()
    })
}

/// The surface a menu is drawn on: the microphone dialog's material, at menu
/// scale, with a deeper shadow because it floats over the rows rather than
/// over a scrim.
pub(crate) fn menu_panel<'a>(fade: f32, items: Vec<Element<'a, Message>>) -> Element<'a, Message> {
    container(column(items).spacing(1))
        .padding(4)
        .width(Length::Fixed(MENU_WIDTH))
        .style(move |_theme| container::Style {
            background: Some(Background::Color(dissolve(RAISED, fade))),
            border: control_border(dissolve(EDGE, fade)),
            shadow: iced::Shadow {
                color: dissolve(Color::BLACK, 0.45 * fade),
                offset: iced::Vector::new(0.0, 8.0),
                blur_radius: 24.0,
            },
            ..Default::default()
        })
        .into()
}

const MENU_WIDTH: f32 = 184.0;

/// One line of a menu. The same two states as `option_row`, for the same
/// reason: `RAIL_ON` follows the pointer, and the accent dot, not a fill, says
/// which one is current. `tag` is small print on the right ("pasted").
pub(crate) fn menu_item(
    label: &'static str,
    tag: &'static str,
    current: bool,
    fade: f32,
    on_press: Message,
) -> Element<'static, Message> {
    let ink = if current { FG } else { MUTED };
    let mark: Element<'static, Message> = if current {
        container(Space::new().width(5).height(5))
            .style(move |_theme| container::Style {
                background: Some(Background::Color(dissolve(ACCENT, fade))),
                border: Border {
                    radius: 2.5.into(),
                    ..Default::default()
                },
                ..Default::default()
            })
            .into()
    } else {
        Space::new().width(5).into()
    };
    crate::interaction::hover(move |hover| {
        button(
            row![
                text(label).size(LABEL).color(dissolve(ink, fade)),
                Space::new().width(Fill),
                text(tag).size(MICRO).color(dissolve(FAINT, fade)),
                mark,
            ]
            .spacing(8)
            .align_y(iced::Center),
        )
        .width(Fill)
        .padding([6, 8])
        .style(move |_theme, _status| button::Style {
            background: Some(Background::Color(dissolve(RAIL_ON, hover.get() * fade))),
            border: Border {
                radius: (RADIUS - 2.0).into(),
                ..Default::default()
            },
            ..Default::default()
        })
        .on_press(on_press)
        .into()
    })
}

/// A rule between groups of menu items, inset from the panel's edge.
pub(crate) fn menu_rule(fade: f32) -> Element<'static, Message> {
    container(rule(dissolve(EDGE, fade))).padding([3, 4]).into()
}

/// Three dots for "more"; a single tick for "copied".
struct Glyph {
    colour: Color,
    copied: bool,
}

impl canvas::Program<Message> for Glyph {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &iced::Renderer,
        _theme: &Theme,
        bounds: iced::Rectangle,
        _cursor: iced::mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        // Built from the canvas's own size, as fractions, rather than points
        // tuned by eye for one fixed box, so the glyph stays centred whatever
        // `MORE_GLYPH` becomes.
        let (w, h) = (bounds.width, bounds.height);
        if self.copied {
            let mut check = canvas::path::Builder::new();
            check.move_to(Point::new(0.127 * w, 0.527 * h));
            check.line_to(Point::new(0.382 * w, 0.800 * h));
            check.line_to(Point::new(0.873 * w, 0.200 * h));
            frame.stroke(
                &check.build(),
                canvas::Stroke::default()
                    .with_width(0.85)
                    .with_color(self.colour)
                    .with_line_cap(canvas::LineCap::Round)
                    .with_line_join(canvas::LineJoin::Round),
            );
        } else {
            let radius = 0.09 * w;
            for x in [0.18, 0.5, 0.82] {
                frame.fill(
                    &canvas::Path::circle(Point::new(x * w, h / 2.0), radius),
                    self.colour,
                );
            }
        }
        vec![frame.into_geometry()]
    }
}
