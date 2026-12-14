use crate::*;
use iced::widget::{column, container, responsive, row, text, text_input, tooltip, Space};
use iced::{Background, Border, Element, Fill};

impl Console {
    pub(super) fn vocabulary_section(&self) -> Element<'_, Message> {
        responsive(move |size| {
            let wide = size.width - CONTENT_RIGHT >= 650.0;
            let entries = vocabulary::matching(&self.terms, &self.term_query);
            let count = if self.term_query.trim().is_empty() {
                self.terms.len().to_string()
            } else {
                format!("{} of {}", entries.len(), self.terms.len())
            };
            let search = crate::interaction::field(|amount| {
                text_input("Find a word…", &self.term_query)
                    .on_input(Message::FilterTerms)
                    .size(LABEL)
                    .padding([7.5, 10.0])
                    .width(if wide { 200 } else { 150 })
                    .style(move |theme, status| {
                        super::editorial::input_style(theme, status, amount.get())
                    })
                    .into()
            });
            let header = row![
                text("Saved words")
                    .font(theme::SEMIBOLD)
                    .size(HEAD)
                    .color(FG),
                Space::new().width(9),
                text(count).size(LABEL).color(MUTED),
                Space::new().width(Fill),
                search,
            ]
            .align_y(iced::Center);

            scroll(column![
                heading("Vocabulary"),
                Space::new().height(theme::HEADER_GAP),
                super::editorial::banner(
                    if wide {
                        "Words that are yours."
                    } else {
                        "Words that\nare yours."
                    },
                    "Names, places, and specialist terms.\nHelp Offhand get the spelling right.",
                    wide,
                    true,
                    super::editorial::Photo::Portrait,
                ),
                Space::new().height(24),
                self.vocabulary_editor(),
                Space::new().height(12),
                header,
                Space::new().height(12),
                self.saved_words(&entries, wide),
            ])
        })
        .into()
    }

    fn vocabulary_editor(&self) -> Element<'_, Message> {
        let error = self.term_error.as_deref();
        let note = error.unwrap_or(if !self.settings.cleanup_configured {
            "Your words are saved. Offhand can use them when text cleanup is available."
        } else if self.settings.effective_cleanup().needs_key() {
            "Offhand uses your vocabulary in Polish and Prompt."
        } else {
            "Your words are saved. Choose Polish or Prompt in Style to use them."
        });
        let field = crate::interaction::field(|amount| {
            text_input("Add a word or phrase…", &self.typing)
                .on_input(Message::TypingTerm)
                .on_submit(Message::AddTerm)
                .id("vocabulary-entry")
                .size(BODY)
                .padding([7, 12])
                .style(move |theme, status| {
                    super::editorial::input_style(theme, status, amount.get())
                })
                .into()
        });
        column![
            row![
                field,
                action_msg(
                    "Add word",
                    true,
                    (!self.typing.trim().is_empty()).then_some(Message::AddTerm)
                ),
            ]
            .spacing(10)
            .align_y(iced::Center),
            Space::new().height(8),
            container(
                text(note)
                    .size(MICRO)
                    .line_height(1.5)
                    .color(if error.is_some() { ERR } else { MUTED })
            )
            .height(36),
        ]
        .into()
    }

    fn saved_words(&self, entries: &[usize], wide: bool) -> Element<'_, Message> {
        if entries.is_empty() {
            let (title, detail) = if self.terms.is_empty() {
                (
                    "No saved words yet.",
                    "Add a name, brand, or phrase above to get started.",
                )
            } else {
                (
                    "No matching words.",
                    "Try a different spelling or a shorter search.",
                )
            };
            return container(
                column![
                    text(title).size(BODY).color(FG),
                    text(detail).size(LABEL).color(MUTED),
                ]
                .spacing(6)
                .align_x(iced::Center),
            )
            .padding([40, 16])
            .width(Fill)
            .align_x(iced::Center)
            .into();
        }

        let columns = if wide { 2 } else { 1 };
        let mut list = column![].spacing(6);
        for pair in entries.chunks(columns) {
            let mut line = row![].spacing(GAP);
            for &index in pair {
                line = line.push(self.vocabulary_word(index));
            }
            if pair.len() < columns {
                line = line.push(Space::new().width(Fill));
            }
            list = list.push(line);
        }
        list.into()
    }

    fn vocabulary_word(&self, index: usize) -> Element<'_, Message> {
        let remove = crate::control::close_btn(Message::RemoveTerm(index), 1.0);
        container(
            row![
                text(&self.terms[index]).size(BODY).color(FG).width(Fill),
                tooltip(
                    remove,
                    container(text("Remove word").size(MICRO))
                        .padding([4, 7])
                        .style(container::dark),
                    tooltip::Position::Top
                ),
            ]
            .spacing(10)
            .align_y(iced::Center),
        )
        .width(Fill)
        .padding(iced::Padding::from(6.0).left(12.0))
        .style(|_| container::Style {
            background: Some(Background::Color(mix(BG, theme::RAISED, 0.42))),
            border: Border {
                radius: theme::RADIUS.into(),
                ..Default::default()
            },
            ..Default::default()
        })
        .into()
    }
}
