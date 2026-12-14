use crate::*;
use iced::widget::{column, container, row, text, Space};
use iced::{Element, Fill};

impl Console {
    pub(super) fn history_section(&self) -> Element<'_, Message> {
        let now = crate::history::now();
        let header = container(column![
            row![
                heading("History"),
                Space::new().width(Fill),
                text(plural(self.entries.len() as u32, "dictation"))
                    .size(MICRO)
                    .color(MUTED),
            ]
            .align_y(iced::Center),
            Space::new().height(10),
            text("Saved on this device. Edits marked OpenRouter send text and vocabulary for cleanup.")
                .size(LABEL).color(MUTED),
            Space::new().height(theme::HEADER_GAP),
        ])
        .padding([0.0, ENTRY_INSET])
        .width(Fill);

        let list: Element<'_, Message> = if self.entries.is_empty() {
            container(column![
                text("Your first thought starts here.")
                    .size(DISPLAY)
                    .color(FG),
                Space::new().height(10),
                text("Dictate anywhere. Your words will be here when you need them.")
                    .size(BODY)
                    .line_height(1.5)
                    .color(MUTED),
            ])
            .padding(
                iced::Padding::default()
                    .top(24)
                    .left(ENTRY_INSET)
                    .right(ENTRY_INSET),
            )
            .width(Fill)
            .into()
        } else {
            let mut rows = column![];
            let mut previous = "";
            for (index, entry) in self.entries.iter().enumerate() {
                let period = crate::history::period(entry.at, now);
                if period != previous {
                    if index > 0 {
                        rows = rows.push(Space::new().height(28));
                    }
                    rows = rows.push(
                        container(text(period).font(theme::SEMIBOLD).size(HEAD).color(FG))
                            .padding(iced::Padding::default().left(ENTRY_INSET).bottom(8)),
                    );
                    previous = period;
                }
                let menu = self
                    .entry_menu
                    .filter(|(open, _)| *open == index)
                    .map(|(_, menu)| (menu.lift(self.now), matches!(menu, Picker::Opening(_))));
                rows = rows.push(entry_row(
                    entry,
                    index,
                    now,
                    RowView {
                        copied: self.just_copied(index),
                        // A row stays lit while its menu is up, or the menu
                        // would hang off a row that looks unrelated to it.
                        warmth: self
                            .entry_warmth(index)
                            .max(menu.map_or(0.0, |(lift, _)| lift)),
                        menu,
                        reveal: entry
                            .restyle
                            .since
                            .map_or(1.0, |since| progress(since, self.now, FADE)),
                    },
                ));
            }
            entry_list(rows)
        };

        scroll_inset(column![header, list], PAGE_TOP, CONTENT_RIGHT - ENTRY_INSET)
    }
}
