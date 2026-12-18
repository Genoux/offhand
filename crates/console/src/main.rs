//! Offhand's status and settings window.
//!
//! A separate binary from the daemon on purpose: iced brings wgpu with it, and
//! the daemon has no business carrying that to record audio. The two talk over
//! the status socket the daemon already publishes, and everything else on
//! screen is read from the same files the daemon uses: `settings` edits
//! `config.toml`, `history` reads the transcript log, `vocabulary` edits
//! `vocabulary.txt`.

mod chord;

mod brand;
mod calendar;
mod card;
mod control;
mod daemon;
mod dispatch;
mod format;
mod history;
mod interaction;
mod layout;
mod menu;
mod motion;
mod openrouter;
mod screen;
mod settings;
mod setup;
mod smooth_scroll;
mod storage;
mod system;
mod theme;
mod titlebar;
mod update;
mod vocabulary;

use crate::calendar::{calendar_card, current_streak, longest_streak};
use crate::card::stat_tile;
use crate::control::{action_msg, pip, toggle, value_slider};
use crate::format::{commas, plural, trend};
use crate::layout::{
    entry_list, entry_row, fact_path, fact_row, group, heading, inert, nav, scroll, scroll_inset,
    setting, RowView,
};
use crate::theme::{
    mix, progress, ACCENT, BG, BODY, CALENDAR_DAYS, CARD_RADIUS, CONTENT_RIGHT, COPIED, DISPLAY,
    ENTRY_INSET, ERR, FADE, FAINT, FG, GAP, HAIRLINE, HEAD, LABEL, LABEL_GAP, MICRO, MUTED, OK,
    PAGE_TOP, PANE_INSET, ROW_PAD, STARTING, TITLE_BAR_HEIGHT, WARN,
};
use iced::{Color, Subscription, Task, Theme};

fn main() -> iced::Result {
    if std::env::args().nth(1).as_deref() == Some("--version") {
        println!("offhand-console {}", update::running());
        return Ok(());
    }
    if let Err(err) = offhand_paths::adopt_flow_directories(
        &offhand_paths::config_home(),
        &offhand_paths::data_home(),
    ) {
        eprintln!("could not carry over the Flow config and data: {err}");
    }
    let glass = cfg!(target_os = "macos")
        || theme::wayland_blur(
            std::env::var_os("WAYLAND_DISPLAY").is_some(),
            &std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default(),
        );
    iced::application(Console::new, Console::update, Console::view)
        .title("Offhand")
        .antialiasing(true)
        .font(include_bytes!("../../../assets/NotoSerifDisplay-Regular.ttf").as_slice())
        .default_font(theme::UI_FONT)
        .theme(theme)
        .subscription(subscription)
        .window(iced::window::Settings {
            size: iced::Size::new(1060.0, 694.0),
            transparent: glass,
            blur: glass,
            exit_on_close_request: false,
            position: iced::window::Position::Centered,
            min_size: Some(iced::Size::new(640.0, 460.0)),
            // Without this the Wayland app_id is empty, so compositor window
            // rules, taskbars and .desktop matching have nothing to key on.
            // The field is itself Linux-only - macOS names its window through
            // the bundle, and its PlatformSpecific has different fields
            // entirely, so this cannot be set unconditionally.
            #[cfg(target_os = "linux")]
            platform_specific: iced::window::settings::PlatformSpecific {
                application_id: "offhand-console".to_string(),
                ..Default::default()
            },
            #[cfg(target_os = "macos")]
            platform_specific: iced::window::settings::PlatformSpecific {
                title_hidden: true,
                titlebar_transparent: true,
                fullsize_content_view: true,
            },
            ..Default::default()
        })
        .style(move |_, _| iced::theme::Style {
            background_color: theme::window_background(glass),
            text_color: FG,
        })
        .run()
}

fn theme(_state: &Console) -> Theme {
    Theme::Dark
}

fn subscription(state: &Console) -> Subscription<Message> {
    let daemon =
        Subscription::run(|| iced::futures::StreamExt::map(daemon::stream(), Message::Daemon));
    let mut subs = vec![
        daemon,
        iced::window::close_requests().map(Message::CloseRequested),
        iced::event::listen_with(|event, _, _| {
            matches!(event, iced::Event::Window(iced::window::Event::Focused))
                .then_some(Message::RefreshSettings)
        }),
    ];

    // Escape shuts the dialog. A modal you can only leave with the pointer is
    // a modal somebody gets stuck in, and the listener costs nothing while
    // there is no dialog to shut.
    if matches!(state.picking_input, Some(Picker::Opening(_))) {
        subs.push(iced::event::listen_with(|event, _status, _window| {
            matches!(
                event,
                iced::Event::Keyboard(iced::keyboard::Event::KeyPressed {
                    key: iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape),
                    ..
                })
            )
            .then_some(Message::ClosePicker)
        }));
    }

    // Redrawing every frame forever to animate nothing would be a way to make
    // a settings window cost battery.
    if state.moving() {
        subs.push(iced::window::frames().map(Message::Tick));
    }
    Subscription::batch(subs)
}

/// The longest step any animation may be advanced by in one frame, in seconds.
/// Two frames at 30Hz - long enough that a slow compositor still eases at real
/// time, short enough that the idle gap before an animation starts cannot be
/// spent all at once. See `Message::Tick`.
const FRAME_CAP: f32 = 1.0 / 30.0;

// ---------------------------------------------------------------------------
// Model
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Section {
    Overview,
    History,
    Vocabulary,
    Style,
    Settings,
    Support,
}

impl Section {
    const RAIL: [Self; 5] = [
        Self::Overview,
        Self::History,
        Self::Vocabulary,
        Self::Style,
        Self::Settings,
    ];

    fn parent(self) -> Self {
        match self {
            Self::Support => Self::Settings,
            page => page,
        }
    }

    /// Which section to open on, from `OFFHAND_SECTION`.
    ///
    /// For iterating on one screen: the window restarts on every rebuild, and
    /// landing on Overview each time costs a click back to whatever is being
    /// worked on. Matched against the nav labels rather than a second list of
    /// names, which would drift the first time a section is renamed. An unset
    /// or unrecognised value opens Overview, same as always.
    fn initial() -> Self {
        std::env::var("OFFHAND_SECTION")
            .ok()
            .and_then(|wanted| Self::from_label(&wanted))
            .unwrap_or(Section::Overview)
    }

    fn from_label(name: &str) -> Option<Self> {
        match name.trim().to_ascii_lowercase().as_str() {
            "overview" => Some(Self::Overview),
            "about" | "support" => Some(Self::Support),
            label => Self::RAIL
                .into_iter()
                .find(|page| page.label().eq_ignore_ascii_case(label)),
        }
    }

    fn works_without_models(self) -> bool {
        matches!(
            self,
            Section::Overview | Section::Support | Section::Settings
        )
    }

    fn label(self) -> &'static str {
        match self {
            Section::Overview => "Home",
            Section::History => "History",
            Section::Vocabulary => "Vocabulary",
            Section::Style => "Style",
            Section::Settings => "Settings",
            Section::Support => "Support",
        }
    }
}

/// The microphone dialog's clock, and which way it is running.
///
/// Not a bool, and that is the whole point: a dismissed dialog has to stay in
/// the widget tree until its fade has run out, so `Closing` is a dialog you can
/// still see. It used to be `Option<Instant>` cleared on close, which meant the
/// thing faded in over 200ms and then vanished between two frames - the arrival
/// was animated and the departure was a cut.
#[derive(Debug, Clone, Copy)]
enum Picker {
    Opening(std::time::Instant),
    Closing(std::time::Instant),
}

impl Picker {
    /// 1 when fully open, 0 when it is no longer there.
    ///
    /// Eased on the way in and linear on the way out, which is not a lapse.
    /// `progress` is a quartic ease-out - the right curve for an arrival, since
    /// it settles rather than stops - and the exit was written as `1 - progress`
    /// on the assumption that reversing a good curve gives a good curve. It does
    /// not: inverted, the quartic front-loads the whole fade, so the dialog was
    /// under 7% opacity a quarter of the way through 200ms and then hung there
    /// as a ghost for the rest. Opacity has no position to settle into, so an
    /// exit has nothing to gain from easing and everything to lose from a tail.
    fn lift(self, now: std::time::Instant) -> f32 {
        match self {
            Self::Opening(at) => progress(at, now, FADE),
            Self::Closing(at) => {
                let elapsed = now.saturating_duration_since(at).as_millis() as f32;
                1.0 - (elapsed / FADE as f32).clamp(0.0, 1.0)
            }
        }
    }

    /// Faded out and finished with. `view` stops drawing it; `Tick` drops it.
    fn spent(self, now: std::time::Instant) -> bool {
        matches!(self, Self::Closing(_)) && self.lift(now) <= 0.0
    }

    fn since(self) -> std::time::Instant {
        match self {
            Self::Opening(at) | Self::Closing(at) => at,
        }
    }
}

#[derive(Debug, Clone)]
enum Message {
    ShowUpdates,
    /// Switch which build runs on the next restart.
    SetChannel(bool),
    ChannelInstalled(Result<(), String>),
    RestartApp,
    AppRestarted(Result<(), String>),
    TestKey,
    KeyTested(Option<openrouter::Outcome>),
    Select(Section),
    BannersAllocated(Vec<Result<iced::advanced::image::Allocation, iced::advanced::image::Error>>),
    PushToTalk(bool),
    RefreshSettings,
    SettingsSaved(Result<settings::Settings, String>),
    CloseRequested(iced::window::Id),
    /// A cleanup card on the Style screen. Picking a level is the whole of that
    /// screen, so it saves immediately rather than behind a confirm.
    SetCleanup(settings::Cleanup),
    /// Which microphone to record from. `None` is Auto-detect - follow whatever
    /// the system default is, now and whenever it changes. Picking one also
    /// closes the dialog it was picked in: the choice takes effect on the next
    /// press, so there is nothing left to confirm.
    InputDevice(Option<String>),
    /// Open the microphone dialog. See `mic_dialog`.
    PickInput,
    #[cfg(target_os = "linux")]
    CheckInput,
    #[cfg(target_os = "linux")]
    InputChecked(Option<String>, String),
    /// Dismiss it without choosing - the close button, or a click on the veil.
    ClosePicker,
    Sound(bool),
    ShowTray(bool),
    TrayStarted(Result<(), String>),
    Autostart(bool),
    AutostartFinished(Result<Option<bool>, String>),
    PathOpened(Result<(), String>),
    HistoryLoaded(Vec<history::Entry>, Vec<history::Day>),
    Duck(u32),
    OpenConfig,
    /// Reveal a support file in the file manager.
    OpenPath(std::path::PathBuf),
    /// systemctl --user <verb> offhand.service
    Service(&'static str),
    /// A service command finished away from the UI thread.
    ServiceFinished(&'static str, Result<(), String>),
    /// Launch-time reads that may wait on PipeWire or an input device finished
    /// away from the UI thread.
    PeripheralsLoaded(Peripherals),
    /// Start listening for the next chord the user presses.
    CaptureChord,
    /// A key arrived while capturing.
    Captured(u64, Result<Option<String>, String>),
    CancelCapture,
    /// Put the chord back to what a fresh install uses.
    ResetChord,
    TypingTerm(String),
    FilterTerms(String),
    HoverCleanup(Option<settings::Cleanup>),
    AddTerm,
    RemoveTerm(usize),
    Daemon(daemon::Event),
    /// A frame went by; only delivered while something is moving.
    Tick(std::time::Instant),
    Hover(Option<Section>),
    /// Which transcript the pointer is over, so History can light the row and
    /// offer copy without those being permanent chrome.
    HoverEntry(Option<usize>),
    /// Put one transcript, in the version on screen, on the clipboard.
    Copy(history::Id),
    /// Open or close one transcript's menu.
    EntryMenu(usize),
    /// A click outside the open menu, or Escape.
    CloseEntryMenu,
    /// Show one transcript at a level, asking for it if it was never written;
    /// `None` is the saved text.
    ShowAs(history::Id, Option<settings::Cleanup>),
    Restyled(std::sync::Arc<history::Rewrite>, Result<String, String>),
    /// The Home banner offers repair or keyboard access.
    BeginSetup,
    /// The udev rule went in and the daemon restarted, or why not.
    KeyboardGranted(Result<(), String>),
    /// One line from `offhand install --porcelain`.
    SetupEvent(setup::Event),
    /// Automatic startup, or a retry from setup, finished.
    SetupStarted(Result<(), String>),
    /// Whether the installed speech model is whole, asked of the daemon
    /// binary at launch and again whenever setup ends.
    InstallChecked(Option<system::Health>),
    CheckUpdate,
    UpdateChecked(update::Status),
    InstallUpdate,
    UpdateInstalled(Result<String, String>),
}

/// Machine state that informs controls but does not decide the page's shape.
/// It is deliberately loaded after construction: PipeWire and evdev are
/// external systems, and neither gets to hold the window's first frame.
#[derive(Debug, Clone)]
struct Peripherals {
    input: Option<String>,
    sources: Vec<(String, String)>,
    can_capture: bool,
}

impl Peripherals {
    fn read() -> Self {
        Self {
            input: system::default_input(),
            sources: system::input_sources(),
            can_capture: chord::available(),
        }
    }
}

struct Console {
    section: Section,
    banner_allocations: Vec<iced::advanced::image::Allocation>,
    banners_ready: bool,
    page_motion: motion::PageTransition,
    daemon: daemon::State,
    settings: settings::Settings,
    save_pending: bool,
    pending_edits: Vec<settings::Edit>,
    closing_window: Option<iced::window::Id>,
    /// Set when a save fails, so a read-only config or a full disk is visible
    /// rather than a control that silently springs back.
    save_error: Option<String>,
    /// A service failure belongs on Overview, beside the control that caused
    /// it, instead of in the settings-only save status.
    service_error: Option<String>,
    /// The service verb currently running. Kept separate from daemon activity:
    /// the socket may still report Offline while systemd is starting it.
    service_pending: Option<&'static str>,
    /// None when systemd cannot answer - the control is hidden rather than
    /// shown in a state we cannot vouch for.
    autostart: Option<bool>,
    autostart_pending: bool,
    peripherals_pending: bool,
    history_pending: bool,
    history_dirty: bool,
    /// The description of the system default source, which is what Auto-detect
    /// resolves to.
    input: Option<String>,
    /// Every microphone that can be picked, as (source name, description).
    sources: Vec<(String, String)>,
    /// The microphone dialog while it is on screen or on its way off, `None`
    /// once it is gone. See [`Picker`].
    picking_input: Option<Picker>,
    #[cfg(target_os = "linux")]
    input_check: Option<String>,
    #[cfg(target_os = "linux")]
    checking_input: bool,
    fresh_install: bool,
    entries: Vec<history::Entry>,
    /// Which row was last copied and when, so its button can say so and then
    /// go back to saying what it does.
    copied: Option<(usize, std::time::Instant)>,
    /// The transcript whose menu is open or fading out, by index.
    entry_menu: Option<(usize, Picker)>,
    /// Per-day rollup for the Overview's calendar and week numbers, oldest
    /// day first.
    days: Vec<history::Day>,
    /// Result of the last update check. Starts Unknown: opening a settings
    /// window should not put a network call in the path of flipping a switch.
    update: update::Status,
    /// True while the release tarball is downloading and installing.
    updating: bool,
    restart_pending: bool,
    /// True while the keyboard grant's password prompt is up.
    granting_keyboard: bool,
    /// Which installed files are missing or the wrong length, and whether the
    /// keyboard is in reach, asked of the daemon binary at launch and again
    /// whenever setup ends. `None` when
    /// nothing could answer - `offhand` not on PATH, or it did not reply inside
    /// the launch budget.
    health: Option<system::Health>,
    /// The one model download that can be in flight: first run's, or a repair
    /// started from Overview's banner.
    download: Option<setup::State>,
    /// True while the setup screen owns the whole window - no rail, no
    /// sections.
    showing_setup: bool,
    /// Seconds into setup dissolving away, once its work is done. `None` the
    /// rest of the time.
    fading: Option<f32>,
    session: String,
    terms: Vec<String>,
    typing: String,
    term_query: String,
    term_error: Option<String>,
    /// True while a Test request is in flight, so a second click cannot start
    /// another one on top of it.
    testing_key: bool,
    key_test: Option<openrouter::Outcome>,
    /// Which build the `offhand` symlink points at, read at launch. The link is
    /// the source of truth; this is only what the switch renders.
    channel: system::Channel,
    /// True while waiting for the user to press a new chord.
    capturing: bool,
    /// False when /dev/input cannot be read, so the chord cannot be captured.
    can_capture: bool,
    capture_id: u64,
    cancel_capture: std::sync::Arc<std::sync::atomic::AtomicBool>,
    /// Why the last attempted chord was rejected, shown in place of the hint.
    chord_error: Option<String>,

    now: std::time::Instant,
    nav_motion: [motion::Transition; Section::RAIL.len()],
    cleanup_selection: [motion::Transition; settings::Cleanup::ALL.len()],
    cleanup_hover: [motion::Transition; settings::Cleanup::ALL.len()],
    entry_motion: std::collections::HashMap<usize, motion::Transition>,
    /// When each toggle last flipped, so its knob can travel rather than jump.
    toggle_motion: std::collections::HashMap<&'static str, motion::Transition>,
}

impl Console {
    fn new() -> (Self, Task<Message>) {
        let entries = history::recent();

        let settings = settings::Settings::load().unwrap_or_default();
        let health = system::startup_health();
        let pending = setup::pending_file().is_file();
        let first_run = pending || model_is_broken(health);
        let cleanup_selection = settings::Cleanup::ALL.map(|level| {
            motion::Transition::new(if settings.effective_cleanup() == level {
                1.0
            } else {
                0.0
            })
        });

        (
            Self {
                section: Section::initial(),
                banner_allocations: Vec::new(),
                banners_ready: false,
                page_motion: motion::PageTransition::default(),
                daemon: daemon::State::default(),
                settings,
                save_pending: false,
                pending_edits: Vec::new(),
                closing_window: None,
                save_error: None,
                service_error: None,
                service_pending: None,
                autostart: system::startup_autostart_enabled(),
                autostart_pending: false,
                peripherals_pending: true,
                history_pending: false,
                history_dirty: false,
                input: None,
                sources: Vec::new(),
                picking_input: None,
                #[cfg(target_os = "linux")]
                input_check: None,
                #[cfg(target_os = "linux")]
                checking_input: false,
                fresh_install: pending
                    || (first_run
                        && !settings::config_path().exists()
                        && !offhand_paths::history_file().exists()),
                entries,
                copied: None,
                entry_menu: None,
                days: history::daily(CALENDAR_DAYS),
                // Already checking, because it is: the check goes out with
                // this window. Left at Unknown, Settings would read "not checked
                // yet" while a check was in flight and its button would fire a
                // second one.
                update: update::Status::Checking,
                updating: false,
                restart_pending: false,
                granting_keyboard: false,
                health,
                download: None,
                showing_setup: first_run,
                fading: None,
                session: system::session(),
                terms: vocabulary::load(),
                typing: String::new(),
                term_query: String::new(),
                term_error: None,
                testing_key: false,
                key_test: None,
                channel: system::channel(),
                capturing: false,
                can_capture: false,
                capture_id: 0,
                cancel_capture: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
                chord_error: None,
                now: std::time::Instant::now(),
                nav_motion: Section::RAIL.map(|_| motion::Transition::new(0.0)),
                cleanup_selection,
                cleanup_hover: settings::Cleanup::ALL.map(|_| motion::Transition::new(0.0)),
                entry_motion: std::collections::HashMap::new(),
                toggle_motion: std::collections::HashMap::new(),
            },
            // Setup starts itself. Launching Offhand with nothing installed is
            // already the request; a Begin button in front of it would only be
            // asking the same question twice.
            Task::batch([
                titlebar::unify(),
                screen::preload_images(),
                // PipeWire can stall while devices are being relinked (remote
                // desktop connections do exactly that), and closing even one
                // evdev descriptor can wait on the kernel. Neither answer is
                // needed to draw the window, so let the first frame win.
                Task::perform(async { Peripherals::read() }, Message::PeripheralsLoaded),
                if first_run {
                    Task::done(Message::BeginSetup)
                } else {
                    // Opening an installed Offhand is also asking it to be ready.
                    // `start` is harmless when the daemon is already up, and
                    // gives a stopped daemon its expected default behaviour.
                    Task::perform(async { system::service("start") }, |result| {
                        Message::ServiceFinished("start", result)
                    })
                },
                // The tray is independent of dictation. Restore its lightweight
                // service whenever the window opens, even if dictation cannot
                // start or the user has chosen to leave it stopped.
                Task::perform(async { system::start_tray() }, Message::TrayStarted),
                Task::done(Message::TestKey),
                // Whether there is a newer Offhand, asked without being asked.
                // A release nobody knows about is a release nobody installs,
                // and the answer belongs on screen before the question occurs
                // to anyone - the Overview names an available version among
                // its notes, so opening the window is enough to hear about it.
                //
                // Quiet when it goes wrong: a check that fails says so on the
                // Settings screen, so a laptop with no network
                // opens on exactly the window it opened on before.
                Task::perform(async { update::latest() }, Message::UpdateChecked),
            ]),
        )
    }

    fn animate_toggle(&mut self, key: &'static str, previous: bool, target: bool) {
        self.toggle_motion
            .entry(key)
            .or_insert_with(|| motion::Transition::new(u8::from(previous) as f32))
            .set(u8::from(target) as f32, std::time::Instant::now());
    }

    fn travel(&self, key: &str) -> f32 {
        let on = match key {
            "push_to_talk" => self.settings.push_to_talk,
            "sound" => self.settings.sound,
            "show_tray" => self.settings.show_tray,
            "channel" => self.channel == system::Channel::Experimental,
            "autostart" => self.autostart.unwrap_or(false),
            _ => return 1.0,
        };
        let position = self
            .toggle_motion
            .get(key)
            .map(|motion| motion.value(self.now))
            .unwrap_or(u8::from(on) as f32);
        if on {
            position
        } else {
            1.0 - position
        }
    }

    /// True while any motion is still running, which is what decides whether
    /// to ask for frames at all.
    fn moving(&self) -> bool {
        let running = |since: std::time::Instant, ms: u64| {
            self.now.saturating_duration_since(since).as_millis() < ms as u128
        };
        self.nav_motion
            .iter()
            .chain(&self.cleanup_selection)
            .chain(&self.cleanup_hover)
            .any(|motion| motion.moving(self.now))
            || self.page_motion.moving()
            || self
                .entry_motion
                .values()
                .any(|motion| motion.moving(self.now))
            || self.copied.is_some_and(|(_, at)| running(at, COPIED))
            || self
                .entry_menu
                .is_some_and(|(_, menu)| running(menu.since(), FADE))
            || self
                .entries
                .iter()
                .filter_map(|entry| entry.restyle.since)
                .any(|since| running(since, FADE))
            || self
                .toggle_motion
                .values()
                .any(|motion| motion.moving(self.now))
            || self
                .picking_input
                .is_some_and(|picker| running(picker.since(), FADE))
            || self.fading.is_some()
            // The only motion in the product driven by something outside it:
            // the ring is chasing a download, so it moves until it catches up
            // rather than for a fixed duration.
            || self.download.as_ref().is_some_and(setup::State::running)
    }

    /// True while this row's copy button should still be saying so.
    fn just_copied(&self, index: usize) -> bool {
        self.copied.is_some_and(|(i, at)| {
            i == index && self.now.saturating_duration_since(at).as_millis() < COPIED as u128
        })
    }

    /// 0 to 1, how far this transcript's hover has settled. Same easing and
    /// duration as the rail (`progress`, `FADE`), just its own clock.
    fn entry_warmth(&self, index: usize) -> f32 {
        self.entry_motion
            .get(&index)
            .map(|motion| motion.value(self.now))
            .unwrap_or(0.0)
    }

    fn sync_selection(&mut self) {
        let now = std::time::Instant::now();
        let level = self.settings.effective_cleanup();
        for (index, item) in settings::Cleanup::ALL.into_iter().enumerate() {
            self.cleanup_selection[index].set(if level == item { 1.0 } else { 0.0 }, now);
            self.cleanup_hover[index].set(0.0, now);
        }
    }

    fn refresh_settings(&mut self) {
        if !self.save_pending {
            match settings::Settings::load() {
                Ok(latest) => self.accept_settings(latest),
                Err(error) => self.save_error = Some(error.to_string()),
            }
        }
    }

    fn accept_settings(&mut self, latest: settings::Settings) {
        if self.settings != latest {
            self.settings = latest;
            self.sync_selection();
            for key in ["push_to_talk", "sound", "show_tray"] {
                self.toggle_motion.remove(key);
            }
        }
    }

    fn edit(&mut self, edit: settings::Edit) -> Task<Message> {
        self.settings.apply(&edit);
        if matches!(edit, settings::Edit::Cleanup(_)) {
            self.sync_selection();
        }
        self.pending_edits.push(edit);
        self.persist()
    }

    fn persist(&mut self) -> Task<Message> {
        if self.save_pending {
            return Task::none();
        }
        self.save_pending = true;
        let edits = std::mem::take(&mut self.pending_edits);
        Task::perform(
            async move {
                settings::Settings::save(&settings::config_path(), &edits)
                    .map_err(|error| error.to_string())
            },
            Message::SettingsSaved,
        )
    }

    /// Spawn `offhand install` once the intro has landed. Hashing during the
    /// fade is what made the motion hitch.
    fn launch_install(&mut self) -> Task<Message> {
        let Some(state) = self.download.as_mut() else {
            return Task::none();
        };
        if state.spawned || !state.intro_over() {
            return Task::none();
        }
        state.spawned = true;
        Task::run(setup::install(self.fresh_install), Message::SetupEvent)
    }

    fn setup_usable(&mut self) -> Task<Message> {
        let Some(state) = self.download.as_mut() else {
            return Task::none();
        };
        if state.phase != setup::Phase::Done || state.starting_daemon || state.start_error.is_some()
        {
            return Task::none();
        }

        // Start as soon as verification succeeds, even if the compositor has
        // paused frames. Only the fade needs to wait for the ring.
        if !state.daemon_started {
            let activity = self.daemon.activity;
            if !self.fresh_install && !state.fetching && activity != daemon::Activity::Offline {
                state.daemon_started = true;
            } else if matches!(
                activity,
                daemon::Activity::Listening | daemon::Activity::Working
            ) {
                return Task::none();
            } else {
                state.starting_daemon = true;
                // A fresh socket snapshot can arrive before the restart returns.
                self.daemon.activity = daemon::Activity::Starting;
                let fresh = self.fresh_install;
                let tray = self.settings.show_tray;
                return Task::perform(
                    async move { system::finish_setup(fresh, tray) },
                    Message::SetupStarted,
                );
            }
        }
        if state.finished() && self.fading.is_none() {
            self.fading = Some(-setup::HOLD);
        }
        Task::none()
    }

    /// Setup is over: the window becomes the console it was standing in for.
    fn leave_setup(&mut self) -> Task<Message> {
        self.showing_setup = false;
        self.fading = None;
        self.download = None;
        self.autostart_pending = true;
        Task::batch([
            self.refresh_peripherals(),
            self.refresh_history(),
            Task::perform(async { system::health() }, Message::InstallChecked),
            Task::perform(
                async { Ok(system::autostart_enabled()) },
                Message::AutostartFinished,
            ),
        ])
    }

    fn incomplete(&self) -> bool {
        self.install_problem().is_some_and(InstallProblem::blocks)
    }

    fn install_problem(&self) -> Option<InstallProblem> {
        if model_is_broken(self.health) {
            let model_installed = offhand_paths::speech_model_dir().is_dir();
            return Some(if model_installed {
                InstallProblem::ModelDamaged
            } else {
                InstallProblem::ModelMissing
            });
        }
        // A missing key is NOT an install problem. Dictation is on-device, so
        // Offhand works without one at `cleanup = none` - and treating the key as
        // unfinished setup put "Setup unfinished" over a working product,
        // disabled History, Vocabulary and Style in the nav, and hid the
        // start/stop control. What the key gates is refining, which is said in
        // the Style cards, Vocabulary and Support.
        self.health
            .is_some_and(|health| !health.keyboard_granted)
            .then_some(InstallProblem::KeyboardDenied)
    }
}

/// "No socket yet" is what a start looks like from the outside: systemd has
/// forked the process, but Ready is only published after the models load and
/// the mic warms. Believing that gap used to flash "isn't running" for a
/// second in the middle of Starting.
fn believe_disconnect(activity: daemon::Activity) -> bool {
    activity != daemon::Activity::Starting
}

/// The line and dot colour for each activity the daemon can report. Offline
/// and Ready both read as calm (no accent) - the accent is reserved for the
/// two states where Offhand is actually doing something with your voice.
///
fn activity_label(activity: daemon::Activity, reachable: Option<bool>) -> (&'static str, Color) {
    match activity {
        daemon::Activity::Offline => ("Not running", FAINT),
        daemon::Activity::Starting => ("Starting…", STARTING),
        // Unknown is not a failure and must not be coloured like one: the
        // daemon is up and has simply not had a dictation to send yet.
        daemon::Activity::Ready => match reachable {
            Some(true) => ("Cleanup connected", OK),
            Some(false) => ("Cleanup failed", ERR),
            None => ("Running", OK),
        },
        daemon::Activity::Listening => ("Listening", OK),
        daemon::Activity::Working => ("Refining", OK),
    }
}

/// The one thing to do to the service, which is whichever of its two states
/// it is not in. Restart used to live here, and a control that reads the same
/// whether Offhand is up or down says nothing about which it is; Start and Stop
/// are the status told twice, once as a word and once as an offer.
fn service_action_label(running: bool) -> &'static str {
    if running {
        "Stop"
    } else {
        "Start"
    }
}

/// The dot's colour and the line beside it, for each thing an update check can
/// come back with. The dot is the glance - green nothing to do, accent
/// something to install, red something went wrong - and the line is the detail
/// for whoever looks closer.
fn update_state(status: &update::Status) -> (Color, String) {
    match status {
        update::Status::Unknown => (FAINT, "Not checked yet".into()),
        update::Status::Checking => (MUTED, "Checking…".into()),
        update::Status::Current => (OK, "Up to date".into()),
        update::Status::Available(tag) => (ACCENT, format!("{tag} is available")),
        update::Status::Installed(tag) => (OK, format!("{tag} installed - restart Offhand")),
        update::Status::Failed(why) => (ERR, format!("Update check failed. {why}")),
    }
}

/// Whether the speech model on disk can be trusted.
///
/// `None` is no verdict from the daemon binary - a wedged or older `offhand` - so
/// the window falls back to the one thing it can see for itself.
fn model_is_broken(health: Option<system::Health>) -> bool {
    match health {
        Some(health) => health.damaged > 0,
        None => setup::needed(),
    }
}

/// Why the Overview is showing a banner. See `Console::install_problem`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum InstallProblem {
    /// Nothing installed: setup was never finished, or was stopped.
    ModelMissing,
    /// Installed, then a file went missing or came back the wrong length.
    ModelDamaged,
    /// The daemon cannot type or read a keyboard, so the shortcut does nothing.
    KeyboardDenied,
}

impl InstallProblem {
    /// The line, the button, and the colour the banner is drawn in.
    fn banner(self) -> (&'static str, &'static str, Color) {
        match self {
            Self::ModelMissing => ("Setup isn't finished.", "Finish setup", ACCENT),
            Self::ModelDamaged => ("A speech model file is missing or damaged.", "Repair", WARN),
            Self::KeyboardDenied => ("Offhand can't read your keyboard yet.", "Allow", WARN),
        }
    }

    /// Whether the rest of the window has to wait for this. A model fault
    /// does: nothing can be transcribed. Keyboard access does not, because a
    /// compositor bind still dictates and History has nothing to do with it.
    fn blocks(self) -> bool {
        !matches!(self, Self::KeyboardDenied)
    }
}

/// The three states the Overview can report, and the only three there are.
///
/// `NeedsSetup` wins over whatever the socket says. A daemon left running from
/// before the models went missing still answers it, and reporting that as
/// Running would put "Offhand is running" over a product that cannot dictate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Status {
    /// Setup unfinished. No start, no stop - the banner owns the way out.
    NeedsSetup,
    /// Up, and can be stopped.
    Running,
    /// Down, and can be started.
    Stopped,
}

fn status_of(incomplete: bool, activity: daemon::Activity) -> Status {
    if incomplete {
        Status::NeedsSetup
    } else if activity == daemon::Activity::Offline {
        Status::Stopped
    } else {
        Status::Running
    }
}

/// Read the keyboard until a chord arrives, on whatever thread the runtime
/// gives us. Split out so the async block above stays a one-liner.
fn tokio_free_capture(
    cancelled: std::sync::Arc<std::sync::atomic::AtomicBool>,
) -> Result<Option<String>, String> {
    chord::capture(&|| cancelled.load(std::sync::atomic::Ordering::Relaxed))
}

#[cfg(test)]
mod tests {
    use super::{
        activity_label, believe_disconnect, service_action_label, status_of, Section, Status,
    };
    use crate::daemon;
    use crate::theme::STARTING;

    #[cfg(target_os = "linux")]
    #[test]
    fn a_previous_microphone_cannot_replace_the_new_inputs_result() {
        use super::{Console, Message};
        let (mut console, _) = Console::new();
        console.settings.input_device = Some("before".into());
        assert!(console.update(Message::CheckInput).units() > 0);
        assert_eq!(console.update(Message::CheckInput).units(), 0);
        let _ = console.update(Message::InputDevice(Some("after".into())));
        let _ = console.update(Message::InputChecked(Some("before".into()), "stale".into()));
        assert!(console.input_check.is_none());
        assert!(!console.checking_input);
    }

    #[test]
    fn reopening_a_finished_background_download_completes_first_setup() {
        use super::{system, Console, Message};
        let (mut console, _) = Console::new();
        console.fresh_install = true;
        console.showing_setup = true;
        console.download = None;
        console.health = Some(system::Health {
            damaged: 0,
            keyboard_granted: false,
        });
        let _ = console.update(Message::BeginSetup);
        assert!(console.download.is_some());
        assert!(!console.granting_keyboard);
    }

    #[test]
    fn completed_install_starts_without_frames_and_preserves_a_fast_ready_snapshot() {
        use super::{setup, Console, Message};
        use daemon::Activity;
        let (mut console, _) = Console::new();
        console.showing_setup = true;
        console.download = Some(setup::State {
            spawned: true,
            ..setup::State::new()
        });
        console.daemon.activity = Activity::Listening;
        for event in [
            setup::Event::Total(100),
            setup::Event::Fetching("weights".into()),
            setup::Event::Finished,
        ] {
            let _ = console.update(Message::SetupEvent(event));
        }
        assert!(!console.download.as_ref().unwrap().starting_daemon);
        let _ = console.update(Message::Daemon(daemon::Event::Line(
            r#"{"activity":"ready"}"#.into(),
        )));
        assert!(console.download.as_ref().unwrap().starting_daemon);
        console.daemon.activity = Activity::Ready;
        let _ = console.update(Message::SetupStarted(Ok(())));
        assert_eq!(console.daemon.activity, Activity::Ready);
        for _ in 0..300 {
            if !console.moving() {
                break;
            }
            let _ = console.update(Message::Tick(
                console.now + std::time::Duration::from_millis(40),
            ));
        }
        assert!(!console.showing_setup);
        assert!(console.download.is_none());
    }

    #[test]
    fn retry_after_startup_failure_keeps_verified_files() {
        use super::{setup, Console, Message};
        let (mut console, _) = Console::new();
        console.showing_setup = true;
        console.download = Some(setup::State {
            spawned: true,
            phase: setup::Phase::Done,
            fetching: true,
            starting_daemon: true,
            ..setup::State::new()
        });
        let _ = console.update(Message::SetupStarted(Err("no service".into())));
        assert_eq!(
            console.download.as_ref().unwrap().failed(),
            Some("no service")
        );
        let _ = console.update(Message::BeginSetup);
        let state = console.download.as_ref().unwrap();
        assert!(state.starting_daemon && state.spawned);
        assert_eq!(state.phase, setup::Phase::Done);
    }

    #[test]
    fn cancelled_capture_cannot_overwrite_a_new_shortcut() {
        use super::{Console, Message};
        let (mut console, _) = Console::new();
        let original = console.settings.hotkey.clone();
        let _ = console.update(Message::CaptureChord);
        let first = console.capture_id;
        let cancelled = console.cancel_capture.clone();
        let _ = console.update(Message::CancelCapture);
        let _ = console.update(Message::CaptureChord);
        assert!(cancelled.load(std::sync::atomic::Ordering::Relaxed));
        let _ = console.update(Message::Captured(first, Ok(Some("ctrl+a".into()))));
        assert!(console.capturing);
        assert_eq!(console.settings.hotkey, original);
        let saved = console.update(Message::Captured(
            console.capture_id,
            Ok(Some("rightctrl".into())),
        ));
        assert!(saved.units() > 0);
        assert_eq!(console.settings.hotkey, "rightctrl");
        assert!(!console.capturing);
    }

    #[test]
    fn leaving_settings_cancels_capture_and_errors_are_visible() {
        use super::{Console, Message};
        let (mut console, _) = Console::new();
        let _ = console.update(Message::CaptureChord);
        let _ = console.update(Message::Captured(
            console.capture_id,
            Err("Keyboard disconnected".into()),
        ));
        assert_eq!(
            console.chord_error.as_deref(),
            Some("Keyboard disconnected")
        );
        assert!(!console.capturing);
        let _ = console.update(Message::CaptureChord);
        let _ = console.update(Message::Select(Section::Overview));
        assert!(!console.capturing);
        assert!(console
            .cancel_capture
            .load(std::sync::atomic::Ordering::Relaxed));
    }

    #[test]
    fn a_stale_polish_card_can_reassert_polish_and_follow_an_external_change() {
        use super::{settings::Cleanup, Console, Message};
        let (mut console, _) = Console::new();
        console.settings.cleanup_configured = true;
        console.settings.cleanup = Cleanup::Light;
        let mut external = console.settings.clone();
        external.cleanup = Cleanup::Prompt;
        console.accept_settings(external.clone());
        assert_eq!(console.settings.effective_cleanup(), Cleanup::Prompt);
        let settled = std::time::Instant::now() + std::time::Duration::from_secs(1);
        assert_eq!(
            console.cleanup_selection[Cleanup::Prompt as usize].value(settled),
            1.0
        );
        let _ = console.update(Message::SetCleanup(Cleanup::Light));
        let _ = console.update(Message::RefreshSettings);
        assert_eq!(console.settings.effective_cleanup(), Cleanup::Light);
        let saved = console.settings.clone();
        let _ = console.update(Message::SettingsSaved(Ok(saved)));
        assert!(console.update(Message::SetCleanup(Cleanup::Light)).units() > 0);
    }

    #[test]
    fn closing_waits_for_the_latest_settings_save() {
        use super::{Console, Message};
        let (mut console, _) = Console::new();
        let first = console.update(Message::Duck(10));
        assert!(first.units() > 0);
        assert_eq!(console.update(Message::Duck(20)).units(), 0);
        let window = iced::window::Id::unique();
        assert_eq!(console.update(Message::CloseRequested(window)).units(), 0);
        let mut first_save = console.settings.clone();
        first_save.duck = 10;
        assert!(
            console
                .update(Message::SettingsSaved(Ok(first_save)))
                .units()
                > 0
        );
        assert!(console.save_pending);
        assert_eq!(console.closing_window, Some(window));
        assert_eq!(console.settings.duck, 20);
        let final_save = console.settings.clone();
        assert!(
            console
                .update(Message::SettingsSaved(Ok(final_save)))
                .units()
                > 0
        );
        assert!(!console.save_pending);
        assert!(console.closing_window.is_none());
    }

    /// Running and Stopped are states of a product that is installed. Neither
    /// may be reported while a model is missing - a daemon left over from
    /// before that happened still answers the socket, and believing it would
    /// put "Offhand is running" over something that cannot dictate a word.
    #[test]
    fn an_unfinished_setup_outranks_whatever_the_socket_says() {
        for activity in [
            daemon::Activity::Offline,
            daemon::Activity::Starting,
            daemon::Activity::Ready,
            daemon::Activity::Listening,
            daemon::Activity::Working,
        ] {
            assert_eq!(
                status_of(true, activity),
                Status::NeedsSetup,
                "{activity:?} was reported as something other than needing setup"
            );
        }
    }

    #[test]
    fn a_finished_setup_reports_the_daemon() {
        assert_eq!(status_of(false, daemon::Activity::Offline), Status::Stopped);
        assert_eq!(status_of(false, daemon::Activity::Ready), Status::Running);
        assert_eq!(status_of(false, daemon::Activity::Working), Status::Running);
    }

    /// The lookup reads the nav labels, so renaming a section would otherwise
    /// silently turn OFFHAND_SECTION into "open Overview" with nothing to say so.
    #[test]
    fn style_has_its_own_rail_item_and_support_belongs_to_settings() {
        assert_eq!(Section::from_label("about"), Some(Section::Support));
        assert_eq!(Section::from_label("overview"), Some(Section::Overview));
        assert!(Section::RAIL.contains(&Section::Style));
        for page in Section::RAIL {
            assert_eq!(page.parent(), page);
        }
        assert_eq!(Section::Support.parent(), Section::Settings);
        assert!(!Section::RAIL.contains(&Section::Support));
    }

    #[test]
    fn every_section_can_be_named() {
        for section in Section::RAIL {
            assert_eq!(
                Section::from_label(section.label()),
                Some(section),
                "{} cannot be reached by name",
                section.label()
            );
        }
    }

    #[test]
    fn the_name_is_forgiving_but_not_a_guess() {
        assert_eq!(Section::from_label("  settings "), Some(Section::Settings));
        assert_eq!(Section::from_label("SETTINGS"), Some(Section::Settings));
        assert_eq!(Section::from_label("set"), None);
        assert_eq!(Section::from_label(""), None);
    }

    #[test]
    fn startup_is_named_once_in_the_status() {
        assert_eq!(
            activity_label(daemon::Activity::Starting, None),
            ("Starting…", STARTING)
        );
        assert_eq!(service_action_label(false), "Start");
        // The action is the state it is not in - never a word that reads the
        // same either way.
        assert_eq!(service_action_label(true), "Stop");
    }

    #[test]
    fn ready_reports_the_connection_rather_than_the_process() {
        assert_eq!(
            activity_label(daemon::Activity::Ready, Some(true)).0,
            "Cleanup connected"
        );
        assert_eq!(
            activity_label(daemon::Activity::Ready, Some(false)).0,
            "Cleanup failed"
        );
        // Nothing has been sent yet, so there is nothing to claim either way.
        assert_eq!(activity_label(daemon::Activity::Ready, None).0, "Running");
        // A daemon that is down is down, whatever the network is doing.
        assert_eq!(
            activity_label(daemon::Activity::Offline, Some(true)).0,
            "Not running"
        );
    }

    #[test]
    fn a_missing_socket_during_startup_is_not_offline() {
        assert!(!believe_disconnect(daemon::Activity::Starting));
        assert!(believe_disconnect(daemon::Activity::Ready));
        assert!(believe_disconnect(daemon::Activity::Offline));
        assert!(believe_disconnect(daemon::Activity::Listening));
    }
}

#[cfg(test)]
mod install_banner {
    use super::*;

    #[test]
    fn a_missing_model_reads_as_an_invitation_not_a_fault() {
        let (_, _, tone) = InstallProblem::ModelMissing.banner();
        assert_eq!(tone, ACCENT, "nothing is broken - setup just has not run");
    }

    #[test]
    fn a_damaged_model_reads_as_a_fault_offering_a_repair() {
        let (line, offer, tone) = InstallProblem::ModelDamaged.banner();
        assert_eq!(tone, WARN, "something that was working broke");
        assert!(line.contains("missing or damaged"), "{line}");
        assert_eq!(offer, "Repair");
    }

    /// The regression that made the whole nav look broken: dictation is
    /// on-device, so a machine with no key is a working machine with one
    /// feature unconfigured - not an unfinished install.
    #[test]
    fn no_banner_ever_asks_for_a_key() {
        for problem in [InstallProblem::ModelMissing, InstallProblem::ModelDamaged] {
            let (line, offer, _) = problem.banner();
            assert!(
                !line.to_lowercase().contains("key"),
                "a banner gates the nav and the start control; the key gates neither: {line}"
            );
            assert!(!offer.to_lowercase().contains("settings"), "{offer}");
        }
    }

    /// The fault that used to slip through: a file inside an existing model
    /// directory came back the wrong length, so the directory check said fine.
    #[test]
    fn a_wrong_length_file_counts_as_broken() {
        let health = |damaged| {
            Some(system::Health {
                damaged,
                keyboard_granted: true,
            })
        };
        assert!(model_is_broken(health(1)));
        assert!(!model_is_broken(health(0)));
    }

    /// Keyboard access is a banner, not a gate: History, Vocabulary and Style
    /// still work, and a compositor bind still dictates.
    #[test]
    fn missing_keyboard_access_offers_allow_without_blocking_the_window() {
        let (_, offer, tone) = InstallProblem::KeyboardDenied.banner();
        assert_eq!(offer, "Allow");
        assert_eq!(tone, WARN);
        assert!(!InstallProblem::KeyboardDenied.blocks());
        assert!(InstallProblem::ModelMissing.blocks());
        assert!(InstallProblem::ModelDamaged.blocks());
    }
}
