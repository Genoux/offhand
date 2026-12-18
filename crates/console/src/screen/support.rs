//! Release controls in Settings and the separate Support view.

use crate::*;
use iced::widget::{column, container, row, text, Space};
use iced::{Element, Fill};

impl Console {
    pub(super) fn support_section(&self) -> Element<'_, Message> {
        use openrouter::Outcome;
        let status = match &self.key_test {
            _ if self.testing_key => "Checking connection…",
            _ if !self.settings.cleanup_configured => "Local dictation only. No OpenRouter key.",
            Some(Outcome::Accepted) => "Connected",
            Some(Outcome::Rejected(reason) | Outcome::Unreachable(reason)) => reason.as_str(),
            Some(Outcome::NoKey) => "Local dictation only",
            None => "Connection not verified",
        };
        let experimental = self.channel == system::Channel::Experimental;
        let note = if self.updating {
            "Downloading and verifying the release…"
        } else if matches!(self.update, update::Status::Installed(_)) {
            "Restart Offhand to apply."
        } else {
            "Try upcoming changes before they reach the stable release."
        };
        let mut version = format!("{}  ·  {}", update::running(), self.channel.label());
        if let Some(note) = update::dev_note() {
            version.push_str("  ·  ");
            version.push_str(&note);
        }
        scroll(column![
            row![
                heading("Support"),
                Space::new().width(Fill),
                action_msg(
                    "Back to Settings",
                    false,
                    Message::Select(Section::Settings)
                )
            ]
            .align_y(iced::Center),
            Space::new().height(theme::HEADER_GAP),
            column![
                fact_row("Version", version),
                fact_row("Session", self.session.clone()),
                Space::new().height(GAP),
                fact_row("Speech model", "Nemotron 3.5 ASR · On device"),
                fact_row(
                    "Cleanup model",
                    if self.settings.effective_cleanup().needs_key() {
                        "GPT-6 Luna · OpenRouter"
                    } else {
                        "Off"
                    },
                ),
                setting(
                    "Cleanup connection",
                    status,
                    action_msg(
                        "Check",
                        false,
                        (self.settings.cleanup_configured && !self.testing_key)
                            .then_some(Message::TestKey),
                    ),
                ),
                Space::new().height(GAP),
                fact_path("Config", &settings::config_path()),
                fact_path("History", &crate::history::path()),
                Space::new().height(GAP),
                setting(
                    "Experimental build",
                    note,
                    toggle(experimental, self.travel("channel"), Message::SetChannel),
                ),
            ],
        ])
    }

    pub(super) fn version_row(&self) -> Element<'_, Message> {
        let (dot, note) = update_state(&self.update);

        let action = if self.updating {
            let label = if matches!(self.update, update::Status::Installed(_)) {
                "Restarting…"
            } else {
                "Updating…"
            };
            action_msg(label, true, None)
        } else if matches!(self.update, update::Status::Installed(_)) {
            action_msg("Restart Offhand", true, Message::RestartApp)
        } else if let update::Status::Available(tag) = &self.update {
            action_msg(&format!("Update to {tag}"), true, Message::InstallUpdate)
        } else if self.update == update::Status::Checking {
            action_msg("Checking…", false, None)
        } else {
            action_msg("Check for updates", false, Message::CheckUpdate)
        };

        container(
            row![
                column![
                    text(format!(
                        "Offhand {}  ·  {}",
                        update::running(),
                        self.channel.label()
                    ))
                    .size(BODY)
                    .color(FG),
                    Space::new().height(LABEL_GAP),
                    row![
                        pip(dot),
                        Space::new().width(7),
                        text(note).size(MICRO).color(MUTED)
                    ]
                    .align_y(iced::Center),
                ]
                .width(Fill),
                Space::new().width(12),
                action,
            ]
            .align_y(iced::Center),
        )
        .padding([ROW_PAD, 0.0])
        .into()
    }
}
