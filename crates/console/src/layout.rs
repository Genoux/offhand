//! The shapes a page is assembled from: the scroll it lives in, its heading,
//! the rail beside it, and the rows that go in a list.
//!
//! Every settings screen is the same handful of these, which is the point -
//! a row that knows its own padding is a row that cannot be indented by
//! half a step on one screen and not the next.

use crate::control::{menu_item, menu_panel, menu_rule, more_btn};
use crate::format::{clip_tail, display_path};
use crate::theme::{
    dissolve, mix, BG, BODY, CONTENT_RIGHT, ENTRY_INSET, FAINT, FG, GROUP_GAP, HEAD, LABEL_GAP,
    MICRO, MUTED, PAGE_TOP, RADIUS, ROW_PAD, SEMIBOLD, TITLE,
};
use crate::{history, settings, Message, Section};
use iced::widget::{button, column, container, responsive, row, scrollable, text, Space};
use iced::{Background, Border, Color, Element, Fill, Length};

/// How one History row is drawn, beyond the entry itself.
pub(crate) struct RowView {
    pub copied: bool,
    pub warmth: f32,
    /// The menu's fade and whether it still takes clicks, while it is up.
    pub menu: Option<(f32, bool)>,
    /// 0 to 1, how far the version on screen has faded in since it changed.
    pub reveal: f32,
}

// The menu button keeps its slot while its emphasis changes. List-level exit
// tracking avoids flicker when the pointer crosses into it.
pub(crate) fn entry_row<'a>(
    entry: &'a history::Entry,
    index: usize,
    now: u64,
    view: RowView,
) -> Element<'a, Message> {
    let when = history::ago(entry.at, now);
    let when = if when.is_empty() {
        "Undated".to_owned()
    } else {
        when
    };
    let (level, shown) = entry.shown();
    let writing = entry.restyle.writing.as_ref().map(|request| request.level);
    let duration = history::duration(entry.spoken);
    let words = crate::format::plural(shown.split_whitespace().count() as u32, "word");
    let transcript = text(shown).size(BODY).line_height(1.65).color(dissolve(
        FG,
        if writing.is_some() { 0.4 } else { view.reveal },
    ));
    // Small print beside the time, in the same colour: it answers "why does
    // this one still have my stumbles in it", or names the version on screen
    // when it differs from the saved version.
    let failed = entry.restyle.failed.as_ref();
    let (note, detail): (Option<String>, Option<&str>) = if let Some(level) = writing {
        (Some(format!("{}…", history::version_name(level))), None)
    } else if let Some((level, why)) = failed {
        (
            Some(format!("{} failed", history::version_name(*level))),
            Some(why.as_str()),
        )
    } else if let Some(level) = level.filter(|level| Some(*level) != entry.saved) {
        (Some(history::version_name(level).to_owned()), None)
    } else {
        (
            entry
                .cleanup
                .as_ref()
                .map(|cleanup| cleanup.label().to_owned()),
            entry.cleanup.as_ref().and_then(|cleanup| cleanup.detail()),
        )
    };
    let note = note.map(|note| {
        let label = text(format!("· {note}")).size(MICRO).color(FAINT);
        match detail {
            // Why it did not work, which is the whole reason the line exists:
            // "skipped" or "failed" on its own leaves the question it was
            // added to answer.
            Some(why) => Element::from(iced::widget::tooltip(
                label,
                container(text(why).size(MICRO))
                    .padding(8)
                    .style(container::dark),
                iced::widget::tooltip::Position::Top,
            )),
            None => Element::from(label),
        }
    });

    let open = view.menu.is_some_and(|(_, open)| open);
    let menu = view.menu.map(|(fade, _)| {
        let unknown = entry.saved.is_none().then(|| {
            menu_item(
                if entry.delivery == history::Delivery::Sent {
                    "Pasted"
                } else {
                    "Saved"
                },
                "",
                level.is_none(),
                fade,
                Message::ShowAs(entry.id.clone(), None),
            )
        });
        let mut items: Vec<Element<'a, Message>> = unknown
            .into_iter()
            .chain(settings::Cleanup::ALL.into_iter().map(|item| {
                menu_item(
                    history::version_name(item),
                    entry.tag(item),
                    Some(item) == level,
                    fade,
                    Message::ShowAs(entry.id.clone(), Some(item)),
                )
            }))
            .collect();
        items.push(menu_rule(fade));
        items.push(menu_item(
            "Copy",
            "",
            false,
            fade,
            Message::Copy(entry.id.clone()),
        ));
        menu_panel(fade, items)
    });
    let more = crate::menu::anchored(
        more_btn(index, view.copied, view.warmth, open),
        menu,
        open,
        Message::CloseEntryMenu,
    );

    let metadata = row![
        text(when).size(MICRO).color(MUTED),
        text(format!("· {duration} · {words}"))
            .size(MICRO)
            .color(FAINT),
    ]
    .extend(
        entry
            .delivery
            .note()
            .map(|status| Element::from(text(format!("· {status}")).size(MICRO).color(MUTED))),
    )
    .extend(note)
    .spacing(6)
    .align_y(iced::Center)
    .width(Fill);
    let content = column![
        row![metadata, more].spacing(6).align_y(iced::Center),
        transcript,
    ];
    let warmth = view.warmth;
    let body = container(content)
        .padding(iced::Padding::from([10.0, ENTRY_INSET]).top(8.0))
        .width(Fill)
        .style(move |_theme| container::Style {
            background: Some(Background::Color(dissolve(FG, warmth * 0.018))),
            border: Border {
                radius: RADIUS.into(),
                ..Default::default()
            },
            ..Default::default()
        });

    iced::widget::mouse_area(body)
        .on_enter(Message::HoverEntry(Some(index)))
        .into()
}

/// The list, not the row, owns "pointer left". See `entry_row`.
pub(crate) fn entry_list<'a>(rows: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    iced::widget::mouse_area(rows)
        .on_exit(Message::HoverEntry(None))
        .into()
}

pub(crate) const PANE: &str = "offhand-pane";

/// A scrollable with no bar at all.
///
/// It went from iced's permanent wide rail, to a 4px hairline that appeared on
/// hover, to nothing - each step for the same reason, which is that this window
/// is small and a bar is the one piece of chrome that is never about the page it
/// is on. The wheel does not need it: iced drives scrolling from
/// `cursor_over_scrollable`, so the bar is decoration, and `draw_scrollbar`
/// guards on `bounds.width > 0.0` for both the rail and the scroller - a zero
/// width is genuinely nothing drawn, not a transparent quad still being painted.
///
/// Zero rather than a transparent 4px, which was the other way to do it: a
/// transparent bar is still draggable, so the far right edge would scroll the
/// page when grabbed with nothing there to say why.
///
/// Top and bottom padding is on the content, not the pane: it is the air above
/// the heading and below the last row, and it scrolls with them. The right pad
/// is the page's own margin - it used to be partly for the bar, which iced
/// overlays on top of the content rather than beside it, and it stays because
/// the text still needs a margin.
pub(crate) fn scroll<'a>(content: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    scroll_pad(content, PAGE_TOP)
}

fn scroll_pad<'a>(content: impl Into<Element<'a, Message>>, bottom: f32) -> Element<'a, Message> {
    scroll_inset(content, bottom, CONTENT_RIGHT)
}

pub(crate) fn scroll_inset<'a>(
    content: impl Into<Element<'a, Message>>,
    bottom: f32,
    right: f32,
) -> Element<'a, Message> {
    crate::smooth_scroll::vertical(
        scrollable(
            container(content).padding(
                iced::Padding::default()
                    .top(PAGE_TOP)
                    .bottom(bottom)
                    .right(right),
            ),
        )
        .id(PANE)
        .direction(scrollable::Direction::Vertical(
            scrollable::Scrollbar::new()
                .width(0)
                .margin(0)
                .scroller_width(0),
        ))
        .height(Fill),
    )
}

pub(crate) fn heading(title: &'static str) -> Element<'static, Message> {
    container(text(title).font(SEMIBOLD).size(TITLE).color(FG))
        .height(crate::theme::CONTROL_HEIGHT)
        .align_y(iced::Center)
        .into()
}

pub(crate) fn group<'a>(label: &'a str, rows: Vec<Element<'a, Message>>) -> Element<'a, Message> {
    column![
        text(label).font(SEMIBOLD).size(HEAD).color(FG),
        Space::new().height(GROUP_GAP),
        column(rows),
    ]
    .into()
}

pub(crate) fn nav(
    section: Section,
    selected: bool,
    warmth: f32,
    enabled: bool,
) -> Element<'static, Message> {
    let colour = if !enabled {
        mix(BG, MUTED, 0.45)
    } else if selected {
        crate::theme::ACCENT
    } else {
        mix(MUTED, FG, warmth)
    };
    let fill = if selected { 0.087 } else { 0.037 * warmth };
    let content = row![
        section_icon(section, colour),
        text(section.label()).size(BODY).color(colour)
    ]
    .spacing(10)
    .align_y(iced::Center);
    let item = button(content)
        .width(Fill)
        .padding([8, 12])
        .style(move |_, _| button::Style {
            background: Some(Background::Color(dissolve(FG, fill))),
            text_color: colour,
            border: Border {
                radius: RADIUS.into(),
                ..Default::default()
            },
            ..Default::default()
        });

    if !enabled {
        return item.into();
    }
    iced::widget::mouse_area(item.on_press(Message::Select(section)))
        .on_enter(Message::Hover(Some(section)))
        .on_exit(Message::Hover(None))
        .into()
}

pub(crate) fn section_icon(section: Section, colour: Color) -> Element<'static, Message> {
    let glyph = match section {
        Section::Overview => include_bytes!("../icons/home.svg").as_slice(),
        Section::History => include_bytes!("../icons/history.svg").as_slice(),
        Section::Vocabulary => include_bytes!("../icons/book.svg").as_slice(),
        Section::Style => include_bytes!("../icons/pen.svg").as_slice(),
        Section::Settings => include_bytes!("../icons/settings.svg").as_slice(),
        Section::Support => include_bytes!("../icons/support.svg").as_slice(),
    };
    crate::control::icon(glyph, crate::theme::ICON_SIZE, colour)
}

/// A label and its explanation on the left, the control on the right.
///
/// The description is optional, and passing "" means the row has none rather
/// than an empty one: a title is the setting, and a line under it is only
/// written where the title cannot carry the whole meaning. Held open, the gap
/// made a row with nothing to explain taller than the rows either side of it.
pub(crate) fn setting<'a>(
    label: &'a str,
    description: impl Into<String>,
    control: Element<'a, Message>,
) -> Element<'a, Message> {
    setting_toned(label, description, MUTED, control)
}

/// `setting`, with the description carrying a colour.
///
/// A refused save and a rejected key are read in the description slot, and a
/// warning drawn in the same grey as every other subtitle is a warning nobody
/// sees - which is the whole failure this screen was fixed for.
pub(crate) fn setting_toned<'a>(
    label: &'a str,
    description: impl Into<String>,
    tone: Color,
    control: Element<'a, Message>,
) -> Element<'a, Message> {
    let description = description.into();
    let padding = if description.is_empty() { 3.0 } else { ROW_PAD };
    let mut text_block = column![text(label).size(BODY).color(FG)];
    if !description.is_empty() {
        text_block = text_block.push(Space::new().height(LABEL_GAP));
        text_block = text_block.push(text(description).size(MICRO).color(tone));
    }

    container(
        row![
            text_block.width(Length::FillPortion(3)),
            Space::new().width(20),
            container(control)
                .width(Length::FillPortion(2))
                .align_x(iced::alignment::Horizontal::Right),
        ]
        .align_y(iced::Center),
    )
    .padding([padding, 0.0])
    .into()
}

/// A read-only pair for Support. Same rhythm as `setting` without a control.
pub(crate) fn fact_row(label: &'static str, value: impl Into<String>) -> Element<'static, Message> {
    container(
        row![
            text(label).size(BODY).color(FG),
            Space::new().width(Fill),
            text(value.into()).size(MICRO).color(MUTED),
        ]
        .align_y(iced::Center),
    )
    .padding([ROW_PAD, 0.0])
    .into()
}

/// Like `fact_row`, but the value is a path you can click to open in the
/// file manager. The type is the affordance; a second "Open" button would
/// repeat what the path already is.
///
/// The path is the shrinking half of the row: a long directory must not sit
/// on the label the way a short Session value can sit on a Fill. `~/…` is
/// what we draw; the real file is what a click reveals.
pub(crate) fn fact_path(label: &'static str, path: &std::path::Path) -> Element<'static, Message> {
    let real = path.to_path_buf();
    let shown = display_path(path);
    container(
        row![
            text(label).size(BODY).color(FG),
            Space::new().width(20),
            responsive(move |size| {
                // 8px per character is wider than the proportional face
                // actually draws at 12px, deliberately: the estimate has to
                // clip early rather than late, so a custom XDG path keeps the
                // filename instead of running off the pane.
                let chars = (size.width / 8.0).floor().max(8.0) as usize;
                container(text_link(
                    clip_tail(&shown, chars),
                    Message::OpenPath(real.clone()),
                ))
                .width(Fill)
                .align_x(iced::alignment::Horizontal::Right)
                .into()
            })
            .height(Length::Shrink),
        ]
        .align_y(iced::Center),
    )
    .padding([ROW_PAD, 0.0])
    .into()
}

fn text_link(shown: String, message: Message) -> Element<'static, Message> {
    crate::interaction::hover(move |amount| {
        button(text(shown).size(MICRO).wrapping(text::Wrapping::None))
            .padding([5, 0])
            .on_press(message)
            .style(move |_, _| button::Style {
                text_color: mix(MUTED, FG, amount.get()),
                ..Default::default()
            })
            .into()
    })
}

/// A layer the pointer cannot reach.
///
/// `stack!` paints the setup overlay above the console, but iced keeps routing
/// the pointer to everything underneath it. Two things showed through: the rail
/// lit its rows under the veil, and the calendar's tooltip - an overlay, so
/// raised above the veil rather than hidden behind it - appeared over a screen
/// the console was not even showing.
///
/// iced's own `opaque` is the wrong tool for it. That captures button presses
/// and forwards everything else, including `overlay`, so it stops the clicks
/// and leaves the hover - and hover is the half that was visible.
///
/// So this swallows mouse events instead of forwarding them, draws and measures
/// its content as though the pointer were off the window entirely, and raises no
/// overlay of its own. Keyboard and window events still pass, because a layer
/// that cannot be clicked is not the same as one that has stopped existing.
pub(crate) fn inert<'a>(content: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    use iced::advanced::widget::{tree, Operation, Tree};
    use iced::advanced::{layout, mouse, overlay, renderer, Clipboard, Layout, Shell, Widget};
    use iced::{Event, Rectangle, Size, Vector};

    struct Inert<'a> {
        content: Element<'a, Message>,
    }

    impl Widget<Message, iced::Theme, iced::Renderer> for Inert<'_> {
        fn tag(&self) -> tree::Tag {
            self.content.as_widget().tag()
        }

        fn state(&self) -> tree::State {
            self.content.as_widget().state()
        }

        fn children(&self) -> Vec<Tree> {
            self.content.as_widget().children()
        }

        fn diff(&self, tree: &mut Tree) {
            self.content.as_widget().diff(tree);
        }

        fn size(&self) -> Size<Length> {
            self.content.as_widget().size()
        }

        fn size_hint(&self) -> Size<Length> {
            self.content.as_widget().size_hint()
        }

        fn layout(
            &mut self,
            tree: &mut Tree,
            renderer: &iced::Renderer,
            limits: &layout::Limits,
        ) -> layout::Node {
            self.content.as_widget_mut().layout(tree, renderer, limits)
        }

        fn draw(
            &self,
            tree: &Tree,
            renderer: &mut iced::Renderer,
            theme: &iced::Theme,
            style: &renderer::Style,
            layout: Layout<'_>,
            _cursor: mouse::Cursor,
            viewport: &Rectangle,
        ) {
            self.content.as_widget().draw(
                tree,
                renderer,
                theme,
                style,
                layout,
                mouse::Cursor::Unavailable,
                viewport,
            );
        }

        fn operate(
            &mut self,
            tree: &mut Tree,
            layout: Layout<'_>,
            renderer: &iced::Renderer,
            operation: &mut dyn Operation,
        ) {
            self.content
                .as_widget_mut()
                .operate(tree, layout, renderer, operation);
        }

        fn update(
            &mut self,
            tree: &mut Tree,
            event: &Event,
            layout: Layout<'_>,
            _cursor: mouse::Cursor,
            renderer: &iced::Renderer,
            clipboard: &mut dyn Clipboard,
            shell: &mut Shell<'_, Message>,
            viewport: &Rectangle,
        ) {
            if matches!(event, Event::Mouse(_) | Event::Touch(_)) {
                return;
            }
            self.content.as_widget_mut().update(
                tree,
                event,
                layout,
                mouse::Cursor::Unavailable,
                renderer,
                clipboard,
                shell,
                viewport,
            );
        }

        fn mouse_interaction(
            &self,
            _tree: &Tree,
            _layout: Layout<'_>,
            _cursor: mouse::Cursor,
            _viewport: &Rectangle,
            _renderer: &iced::Renderer,
        ) -> mouse::Interaction {
            mouse::Interaction::None
        }

        fn overlay<'b>(
            &'b mut self,
            _tree: &'b mut Tree,
            _layout: Layout<'b>,
            _renderer: &iced::Renderer,
            _viewport: &Rectangle,
            _translation: Vector,
        ) -> Option<overlay::Element<'b, Message, iced::Theme, iced::Renderer>> {
            None
        }
    }

    Element::new(Inert {
        content: content.into(),
    })
}
