//! The window's chrome and the one screen inside it.
//!
//! `view` is the shell, `rail` the left-hand nav, and `pane` the dispatcher
//! that turns the selected `Section` into its own module below. Sections live
//! in sibling files so that editing the Audio page means opening audio.rs, and
//! so this file stays the map rather than the territory.

use crate::*;
use iced::widget::{column, container, responsive, row, stack, Space};
use iced::{Background, Element, Fill, Padding};

fn rail_width(window: f32) -> f32 {
    (window * 0.19).round().clamp(176.0, 200.0)
}

mod editorial;
mod history;
mod overview;
mod preferences;
mod style;
mod support;
mod vocabulary;

pub(crate) fn preload_images() -> Task<Message> {
    editorial::preload_images()
}

impl Console {
    pub(crate) fn view(&self) -> Element<'_, Message> {
        // Setup takes the whole window, rail included. The rail is a way to
        // move between sections that have nothing on them yet, and offering
        // it here would be offering the user several ways to watch the same
        // download from somewhere it cannot be seen.
        let section = if self.incomplete() && !self.section.works_without_models() {
            Section::Overview
        } else {
            self.section
        };
        let console = responsive(move |size| {
            row![
                self.rail(section.parent(), rail_width(size.width) - HAIRLINE),
                container(Space::new().width(HAIRLINE).height(Fill)).style(|_| container::Style {
                    background: Some(Background::Color(theme::LINE)),
                    ..Default::default()
                }),
                self.pane(section)
            ]
            .into()
        });

        let Some(state) = self.download.as_ref().filter(|_| self.showing_setup) else {
            // A dialog is the only other thing in this window allowed to sit on
            // top of the console, and it goes on top the same way setup does:
            // the page underneath stays visible and stops taking clicks.
            return match self.mic_dialog() {
                Some(dialog) => stack![inert(console), dialog].into(),
                None => console.into(),
            };
        };

        // Setup dissolves into the console rather than being replaced by it.
        // The console sits underneath so the veil has something to fade over -
        // to be looked at, and nothing else. `inert` is what stops the pointer
        // reaching a page that is behind a full-screen overlay.
        let fade = match self.fading {
            Some(elapsed) => 1.0 - (elapsed / setup::FADE).clamp(0.0, 1.0),
            None => 1.0,
        };
        stack![inert(console), setup::view(state, fade)].into()
    }

    // -- rail ---------------------------------------------------------------

    fn rail(&self, current: Section, width: f32) -> Element<'_, Message> {
        let compact = width < 196.0;
        let inset = if compact { 12.0 } else { 14.0 };
        let top = if cfg!(target_os = "macos") {
            TITLE_BAR_HEIGHT
        } else {
            36.0
        };
        let logo_height = if compact { 22.0 } else { 24.0 };
        let title = container(crate::brand::lockup(logo_height, ACCENT)).padding([0, 12]);
        let mut items = column![title, Space::new().height(20)].spacing(4);

        for (section, hover) in Section::RAIL.into_iter().zip(&self.nav_motion) {
            if section == Section::Settings {
                items = items.push(Space::new().height(Fill));
            }
            let enabled = !self.incomplete() || section.works_without_models();
            items = items.push(nav(
                section,
                section == current,
                hover.value(self.now),
                enabled,
            ));
        }

        container(items.height(Fill))
            .width(width)
            .height(Fill)
            .padding(Padding::from([20.0, inset]).top(top))
            .into()
    }

    // -- pane ---------------------------------------------------------------

    fn pane(&self, section: Section) -> Element<'_, Message> {
        let content = match section {
            Section::Overview => self.overview_section(),
            Section::History => self.history_section(),
            Section::Settings => self.preferences_section(),
            Section::Vocabulary => self.vocabulary_section(),
            Section::Style => self.style_section(),
            Section::Support => self.support_section(),
        };

        // Left only, not both sides: a right pad here would sit outside the
        // scrollable and push its whole viewport away from the window edge,
        // floating the scrollbar in a dead gutter instead of letting it run
        // where every other app puts one - flush against the edge it scrolls.
        // `scroll_pad` owns the right side, on the content, so the bar can
        // sit at the edge while the text keeps its own margin from it.
        let left = if matches!(section, Section::History) {
            PANE_INSET - ENTRY_INSET
        } else {
            PANE_INSET
        };

        let opacity = 1.0 - self.page_motion.value();
        let mut layers = stack![content];
        if opacity > 0.0 {
            let veil = container(Space::new().width(Fill).height(Fill))
                .width(Fill)
                .height(Fill)
                .style(move |_| container::Style {
                    background: Some(iced::Background::Color(iced::Color { a: opacity, ..BG })),
                    ..Default::default()
                });

            layers = layers.push(veil);
        }

        container(layers)
            .width(Fill)
            .height(Fill)
            .padding(iced::Padding::default().left(left))
            .style(|_| container::Style {
                background: Some(Background::Color(BG)),
                ..Default::default()
            })
            .into()
    }
}
