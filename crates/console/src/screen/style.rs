use crate::*;
use iced::widget::{button, column, container, responsive, row, text, Space};
use iced::{Background, Border, Element, Fill};

impl Console {
    pub(super) fn style_section(&self) -> Element<'_, Message> {
        responsive(move |size| {
            let width = size.width - CONTENT_RIGHT;
            let wide = width >= 752.0;
            let choices = settings::Cleanup::ALL.map(|level| self.cleanup_card(level, wide));
            let cards: Element<'_, Message> = if wide {
                row(choices).spacing(GAP).into()
            } else {
                column(choices).spacing(GAP).into()
            };

            let banner = super::editorial::banner(
                "A little polish.\nStill your voice.",
                "Keep your words as spoken, smooth out stumbles, or turn them into a prompt.",
                wide,
                false,
                super::editorial::Photo::Woodland,
            );

            let notice = text(if !self.settings.cleanup_configured {
                "No OpenRouter key. Dictation stays local. For optional paid cleanup, set openrouter_key in your private config.toml."
            } else {
                "Polish and Prompt send text and vocabulary to OpenAI via OpenRouter. Audio stays on this device."
            })
            .size(MICRO)
            .color(MUTED);
            let comparison = if wide && self.settings.cleanup_configured {
                column![cards, notice]
            } else {
                column![notice, cards]
            };
            scroll(column![
                heading("Style"),
                Space::new().height(theme::HEADER_GAP),
                banner,
                Space::new().height(24),
                comparison.spacing(18),
            ])
        })
        .into()
    }

    fn cleanup_card(&self, level: settings::Cleanup, wide: bool) -> Element<'_, Message> {
        let (title, blurb) = level.describe();
        let chosen = self.settings.effective_cleanup() == level;
        let locked = level.needs_key() && !self.settings.cleanup_configured;
        let selected = self.cleanup_selection[level as usize].value(self.now);
        // A card that cannot be picked must not light up under the pointer:
        // the glow is the only thing on it that claims it is pressable.
        let warmth = if chosen || locked {
            0.0
        } else {
            self.cleanup_hover[level as usize].value(self.now)
        };
        let base = BG;
        let surface = mix(base, ACCENT, 0.026 * selected + 0.014 * warmth);
        let tone = mix(MUTED, ACCENT, selected);
        // A fixed height clips the last line when a fallback font wraps earlier.
        let min_lines = |lines: f32, size: f32| {
            Space::new().height(if wide { lines * size * 1.5 } else { 0.0 })
        };

        let body = column![
            row![
                text(title)
                    .size(DISPLAY)
                    .color(if locked { MUTED } else { FG }),
                Space::new().width(10),
                experimental_tag(level.experimental()),
                Space::new().width(Fill),
                selection_mark(selected, warmth, locked),
            ]
            .align_y(iced::Center),
            Space::new().height(8),
            row![
                min_lines(2.0, LABEL),
                text(blurb).size(LABEL).line_height(1.5).color(MUTED),
            ],
            Space::new().height(16),
            text(if locked { "" } else { "“" })
                .font(iced::Font::with_name("Noto Serif Display"))
                .size(36)
                .line_height(0.55)
                .color(tone),
            row![
                min_lines(5.0, BODY),
                text(if locked {
                    "Unavailable on this device."
                } else {
                    level.example()
                })
                .size(BODY)
                .line_height(1.5)
                .color(if locked { MUTED } else { FG }),
            ],
        ];

        iced::widget::mouse_area(
            button(container(body).padding(20).width(Fill))
                .padding(0)
                .width(Fill)
                .on_press_maybe((!locked).then_some(Message::SetCleanup(level)))
                .style(move |_, status| button::Style {
                    background: Some(Background::Color(if status == button::Status::Pressed {
                        mix(base, ACCENT, 0.035)
                    } else {
                        surface
                    })),
                    border: Border {
                        radius: CARD_RADIUS.into(),
                        width: HAIRLINE,
                        color: mix(theme::LINE, ACCENT, 0.11 * selected + 0.05 * warmth),
                    },
                    ..Default::default()
                }),
        )
        .on_enter(Message::HoverCleanup(Some(level)))
        .on_exit(Message::HoverCleanup(None))
        .into()
    }
}

fn selection_mark(selected: f32, warmth: f32, locked: bool) -> Element<'static, Message> {
    let outline = if locked {
        theme::EDGE
    } else {
        mix(FAINT, ACCENT, selected + 0.5 * warmth)
    };
    container(Space::new())
        .center(16)
        .style(move |_| container::Style {
            border: Border {
                radius: 8.0.into(),
                width: HAIRLINE + 4.0 * selected,
                color: outline,
            },
            ..Default::default()
        })
        .into()
}

fn experimental_tag(shown: bool) -> Element<'static, Message> {
    if !shown {
        return Space::new().into();
    }
    text("Experimental").size(MICRO).color(MUTED).into()
}
