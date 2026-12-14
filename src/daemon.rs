//! The long-running process behind `offhand daemon`: it owns the engine, the
//! chord watcher, and the overlay, and turns a held key into injected text.
//!
//! Lifted out of `main.rs`, which had grown to host both the CLI and this. The
//! split is not only for length: as a library module the daemon is reachable
//! from `tests/`, which it was not while it lived in the binary.

use crate::{
    audio, chime, config, duck, history, hotkey, inject, ipc, notify, overlay, refine, status, stt,
};
use anyhow::Result;
use std::time::{Duration, Instant};

mod worker;

const STREAM_POLL: Duration = Duration::from_millis(40);

/// How often the config is checked for a different microphone. The file itself
/// is only re-read every 400ms, so there is nothing to gain from faster.
#[cfg(target_os = "macos")]
const PIN_POLL: Duration = Duration::from_millis(200);

#[derive(Clone, Default)]
struct StreamProgress {
    generation: u64,
    processed: usize,
    failed: bool,
}

impl StreamProgress {
    fn prepare_job(&mut self, job: &mut Self) {
        if job.generation != self.generation {
            job.failed = true;
            self.clear();
        }
    }

    fn clear(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.processed = 0;
        self.failed = false;
    }
}

/// Two ways in, and the second is deliberately not compositor-specific.
///
/// Offhand watches its own chord on the keyboard, so a fresh install dictates with
/// no setup. Everything else comes through `offhand start` / `offhand stop`, which is
/// just a signal to this process - a compositor bind, a script, a foot pedal and
/// a stream deck are all the same caller as far as the daemon is concerned.
///
/// Only `start` is needed from those callers: Offhand watches the physical chord to
/// find the release itself, because Hyprland's release binds are unreliable with
/// modifier chords.
/// The live config, shared with the file watcher. Read at the point of use so a
/// change lands on the next dictation rather than the next restart.
pub type Live = std::sync::Arc<std::sync::Mutex<config::Config>>;

pub fn run(
    engine: &mut stt::Stt,
    chord: hotkey::Chord,
    live: Live,
    watch_keys: bool,
    reporter: status::Reporter,
) -> Result<()> {
    let input_device = live.lock().expect("config").input_device.clone();
    // The pinned input from the first open: a Mac that opened the default and
    // moved off it would have woken a Bluetooth headset into call mode first.
    let device = audio::open_input(input_device.as_deref())?;
    let source = if cfg!(target_os = "linux") {
        audio::default_source_name()
    } else {
        audio::device_name(&device)
    };
    if let Some(name) = source {
        eprintln!("mic source: {name}");
    }
    let capture = audio::Capture::open(&device)?;
    // Before the warmup, so it listens to the microphone this machine actually
    // dictates with rather than warming the default and then moving off it.
    capture.set_source(input_device.as_deref());
    if capture.warmup(Duration::from_secs(2)) {
        eprintln!("mic is live");
    } else {
        eprintln!("mic is silent - check the source above is unmuted and actually streaming");
    }
    capture.rest();

    let mut injector = inject::Injector::new()?;
    // Made before the overlay: a click on its hands-free buttons is sent into
    // this same channel, so it is the key's own event to the loop.
    let (events, incoming) = std::sync::mpsc::channel();
    let overlay = overlay::Overlay::spawn(capture.monitor(), events.clone());

    duck::restore_stale();

    // Degrades rather than bails, the way a missing refining model does: the signal
    // path is independent, so a machine without /dev/input access should still
    // dictate from a compositor bind instead of refusing to start.
    // Shared with the config watcher, so rebinding the chord in the console
    // reaches this running daemon instead of waiting for a restart.
    let chord = std::sync::Arc::new(std::sync::Mutex::new(chord));
    {
        let chord = std::sync::Arc::clone(&chord);
        let live = std::sync::Arc::clone(&live);
        std::thread::spawn(move || {
            loop {
                std::thread::sleep(Duration::from_millis(400));
                let wanted = live.lock().expect("config").chord.clone();
                let mut current = chord.lock().expect("chord");
                if *current != wanted {
                    *current = wanted;
                }
            }
        });
    }
    // Spawned whichever way the chord is meant to work. Hold and tap are the
    // same key stream read differently, decided per event from the live config
    // below, so that setting no longer decides whether this thread exists - and
    // so no longer needs a restart to change. `--no-ptt` still does: it is the
    // escape hatch for "I have a compositor bind, leave the keys alone".
    let mut watching = watch_keys;
    if watch_keys && let Err(err) = hotkey::spawn(events.clone(), std::sync::Arc::clone(&chord)) {
        // The chord is the only way most people ever start a dictation, so
        // losing it looks exactly like Offhand not running at all. The console
        // sees the same fault and offers to fix it in one click.
        notify::failure(
            "Offhand can't watch your keyboard",
            "Open Offhand and choose Allow.",
        );
        eprintln!("chord watcher disabled: {err}");
        watching = false;
    }

    let signals = events.clone();
    let mut listener = signal_hook::iterator::Signals::new([ipc::START, ipc::STOP])?;
    std::thread::spawn(move || {
        for signal in listener.forever() {
            let event = if signal == ipc::START {
                hotkey::Event::Start
            } else {
                hotkey::Event::Stop
            };
            if signals.send(event).is_err() {
                return;
            }
        }
    });

    ipc::write_pid()?;
    hotkey::warmup_devices();
    eprintln!(
        "\nready - {}\n",
        if watching {
            let chord = chord.lock().expect("chord");
            if live.lock().expect("config").push_to_talk {
                format!("hold {chord}, or trigger `offhand start`")
            } else {
                format!("tap {chord} to start and again to stop, or trigger `offhand start`")
            }
        } else {
            "trigger `offhand start`".to_string()
        }
    );
    // Everything that could still fail has happened by here, so this is the
    // first honest moment to tell a watching console the daemon is up.
    reporter.ready();

    let (jobs, job_rx) = std::sync::mpsc::channel::<Job>();
    let island = &overlay;
    let status = &reporter;
    // Both the job thread and the event loop read the live config, so they
    // share a borrow rather than the Arc being moved into the first one.
    let live = &live;
    // Lock the engine before progress so release waits for the in-flight chunk.
    let engine = std::sync::Mutex::new(engine);
    let stream_progress: std::sync::Mutex<StreamProgress> =
        std::sync::Mutex::new(StreamProgress::default());
    let listening = std::sync::atomic::AtomicBool::new(true);
    let held = Held::default();
    let (engine, stream_progress, listening, held) = (&engine, &stream_progress, &listening, &held);

    std::thread::scope(|scope| {
        scope.spawn(move || {
            while let Ok(job) = job_rx.recv() {
                let id = job.session.id;
                let result = {
                    let mut engine = engine.lock().expect("stt engine");
                    let mut progress = stream_progress.lock().expect("stream progress");
                    let mut job = job;
                    progress.prepare_job(&mut job.progress);
                    drop(progress);
                    let result = worker::recognize(*engine, job, live);
                    engine.release_weights();
                    result
                };
                // A second take can stream while the first waits for the editor.
                let result = match result {
                    Ok(Some(take)) => {
                        take.deliver(|text| injector.deliver(text), history::append, status, live)
                    }
                    Ok(None) => Ok(()),
                    Err(err) => Err(err.context("Could not transcribe audio")),
                };
                if let Err(err) = &result {
                    status.problem(err.to_string());
                    notify::failure("Dictation failed", &err.to_string());
                    eprintln!("dictation failed: {err}");
                }
                // Finish balances Queued for every job. Only the latest owns
                // the volume and can replace live bars with an error.
                let mut current = held.lock().expect("presentation");
                current.complete(id, || {
                    if let Err(err) = result {
                        island.say(err.to_string());
                    }
                    status.ready();
                });
                island.finish();
            }
        });

        // Off the keypress path, so a microphone picked in the console is
        // already open, with pre-roll, by the next press. Only a Mac has
        // anything to do: PipeWire moves the stream on the press instead.
        #[cfg(target_os = "macos")]
        {
            let pinned = &capture;
            scope.spawn(move || {
                let mut seen = live.lock().expect("config").input_device.clone();
                while listening.load(std::sync::atomic::Ordering::Relaxed) {
                    std::thread::sleep(PIN_POLL);
                    let wanted = live.lock().expect("config").input_device.clone();
                    if wanted != seen {
                        pinned.set_source(wanted.as_deref());
                        pinned.follow_input();
                        seen = wanted;
                    }
                }
            });
        }

        let recording = &capture;
        scope.spawn(move || {
            while listening.load(std::sync::atomic::Ordering::Relaxed) {
                std::thread::sleep(STREAM_POLL);
                let mut engine = engine.lock().expect("stt engine");
                let mut progress = stream_progress.lock().expect("stream progress");
                if progress.failed {
                    continue;
                }
                let size = engine.chunk_samples();
                let Some(chunk) = recording.stream_chunk(progress.processed, size) else {
                    continue;
                };
                if progress.processed == 0 {
                    engine.start_stream();
                }
                match engine.stream_chunk(&chunk) {
                    Ok(()) => progress.processed += size,
                    Err(err) => {
                        progress.failed = true;
                        eprintln!("streaming failed, retrying full recording on release: {err}");
                    }
                }
            }
        });

        let mut session: Option<Session> = None;
        let mut chord_watch: Option<hotkey::ChordWatch> = None;
        let mut hold_started: Option<Instant> = None;
        let mut latch = hotkey::Latch::Off;
        // When the loop last finished acting on a tap-to-talk tap. Native press
        // and compositor `offhand start` of the same tap arrive ~25ms apart, but
        // finishing a session waits on the stream lock for up to a chunk, so
        // the echo was read 240-330ms after the key and started a new session.
        // Stamping after the work, not before it, keeps queued echoes inside
        // `TAP_ECHO` however long the work took.
        let mut last_tap: Option<Instant> = None;
        // An event peeked while debouncing a release (see `RELEASE_DEBOUNCE`
        // below) that turned out not to be chatter, and so still needs
        // handling on the next iteration instead of being dropped.
        let mut pending: Option<hotkey::Event> = None;
        loop {
            let event = match pending.take() {
                Some(event) => event,
                None => match incoming.recv() {
                    Ok(event) => event,
                    Err(_) => break,
                },
            };
            let received = Instant::now();
            let was_recording = session.is_some();
            let hold_to_talk = session.as_ref().map_or_else(
                || live.lock().expect("config").push_to_talk,
                |active| active.hold_to_talk,
            );
            let echo = last_tap.is_some_and(|at| at.elapsed() < hotkey::TAP_ECHO);
            let mut tapped = false;
            let finished = match event {
                // Tap to talk: the chord (and `offhand start`) is a switch.
                // Release - including Hyprland's USR2 bind on the same chord -
                // must not end the session, or the setting does nothing.
                event @ (hotkey::Event::Pressed | hotkey::Event::Start) if !hold_to_talk => {
                    latch = hotkey::Latch::Off;
                    if let Some(watch) = chord_watch.take() {
                        watch.disarm();
                    }
                    match hotkey::tap_action(event, session.is_some(), echo) {
                        hotkey::TapAction::Ignore => None,
                        hotkey::TapAction::Finish => {
                            tapped = true;
                            hold_started.take();
                            session
                                .take()
                                .map(|s| s.finish(&capture, capture.tail_target()))
                        }
                        hotkey::TapAction::Begin => {
                            hold_started = None;
                            tapped = begin(
                                &capture,
                                &mut session,
                                hold_to_talk,
                                live,
                                &overlay,
                                &reporter,
                                stream_progress,
                                held,
                                &incoming,
                                &mut latch,
                            )
                            .is_none();
                            if !tapped {
                                last_tap = None;
                            }
                            None
                        }
                    }
                }
                hotkey::Event::Released { .. } | hotkey::Event::Stop if !hold_to_talk => None,
                hotkey::Event::Pressed => {
                    if let Some(watch) = chord_watch.take() {
                        watch.disarm();
                    }
                    if last_tap.is_some_and(|at| at.elapsed() < RELEASE_DEBOUNCE) {
                        None
                    } else if latch == hotkey::Latch::On {
                        // The stopping tap has no chatter guard of its own, so
                        // `last_tap` is what keeps a bounce of this key from
                        // starting a phantom session that outlives MIN_HOLD.
                        tapped = true;
                        latch = hotkey::Latch::Off;
                        hold_started = None;
                        session
                            .take()
                            .map(|s| s.finish(&capture, capture.tail_target()))
                    } else {
                        // A press while a session is already live is the physical
                        // chord catching up with an `offhand start`, or key repeat -
                        // not a new dictation. `Event::Start` has always guarded
                        // this way; this arm did not, so the second begin replaced
                        // the live session and threw away everything said up to
                        // that point. Resetting hold_started was the other half of
                        // the bug: it restarted the clock, so a real hold could
                        // then measure under MIN_HOLD and be discarded as a tap.
                        if session.is_none() {
                            hold_started = Some(Instant::now());
                            if begin(
                                &capture,
                                &mut session,
                                hold_to_talk,
                                live,
                                &overlay,
                                &reporter,
                                stream_progress,
                                held,
                                &incoming,
                                &mut latch,
                            )
                            .is_some()
                            {
                                hold_started = None;
                            }
                        }
                        None
                    }
                }
                hotkey::Event::Start => {
                    // A second start during an active hold is key-repeat - keep
                    // the capture. A quick tap that already released is stopped
                    // by the chord watcher seeing keys already up.
                    if session.is_some() {
                        None
                    } else {
                        hold_started = Some(Instant::now());
                        if begin(
                            &capture,
                            &mut session,
                            hold_to_talk,
                            live,
                            &overlay,
                            &reporter,
                            stream_progress,
                            held,
                            &incoming,
                            &mut latch,
                        )
                        .is_none()
                        {
                            chord_watch = Some(hotkey::ChordWatch::arm(
                                events.clone(),
                                chord.lock().expect("chord").clone(),
                            ));
                        } else {
                            hold_started = None;
                        }
                        None
                    }
                }
                hotkey::Event::Stop | hotkey::Event::Finish => {
                    if let Some(watch) = chord_watch.take() {
                        watch.disarm();
                    }
                    latch = hotkey::Latch::Off;
                    hold_started.take();
                    session
                        .take()
                        .map(|s| s.finish(&capture, capture.tail_target()))
                }
                // A shortcut, not dictation - throw the audio away. Says so:
                // a discard that logs nothing is a dictation that vanished.
                hotkey::Event::Cancelled => {
                    if let Some(watch) = chord_watch.take() {
                        watch.disarm();
                    }
                    hold_started = None;
                    latch = hotkey::Latch::Off;
                    if let Some(session) = session.take() {
                        session.discard(&capture);
                        stream_progress.lock().expect("stream progress").clear();
                        eprintln!("recording cancelled");
                    }
                    None
                }
                hotkey::Event::Released { held } => {
                    if let Some(watch) = chord_watch.take() {
                        watch.disarm();
                    }
                    // A release this close to a re-press is chatter, not a
                    // deliberate let-go: keyd (or the keyboard itself) has
                    // been observed to emit a spurious up/down pair for the
                    // trigger key while it is still physically held, which
                    // used to tear a long, continuous dictation into a burst
                    // of fragments every one of which was short enough to be
                    // thrown away as an accidental tap. Peeking one event
                    // ahead and swallowing the pair keeps the same session -
                    // and the audio already in it - running straight through
                    // the blip instead.
                    // Re-presses abandon this target. A genuine release
                    // counts samples already received during the debounce.
                    let tail = capture.tail_target();
                    let pressed_for = hold_started.map_or(held, |at| at.elapsed());
                    let settled = if session.is_some() {
                        settle_release(&mut latch, pressed_for, held, &incoming)
                    } else {
                        Settled::Ended(None)
                    };
                    if matches!(settled, Settled::Continue) {
                        continue;
                    }
                    if matches!(settled, Settled::Latched) {
                        overlay.latched();
                        None
                    } else {
                        if let Settled::Ended(next) = settled {
                            pending = next;
                        }
                        latch = hotkey::Latch::Off;
                        // Timed at the release, before the window waited for a
                        // re-press: measured after it, every tap passed MIN_HOLD.
                        hold_started = None;
                        let total = pressed_for;
                        match session.take().map(|s| s.finish(&capture, tail)) {
                            Some(samples) if hotkey::was_long_enough(total) => Some(samples),
                            Some(_) => {
                                stream_progress.lock().expect("stream progress").clear();
                                eprintln!(
                                    "discarded: {total:?} is too short to be a deliberate hold"
                                );
                                None
                            }
                            None => None,
                        }
                    }
                }
            };

            match (&finished, session.is_some(), was_recording) {
                (Some(_), _, _) => {
                    overlay.queued();
                    reporter.working();
                }
                // A recording ended with nothing usable - a tap too short to
                // register, or another key turning the hold into a shortcut. End
                // the island here or it would sweep forever. Nothing is said
                // either way: the island opened and closed, which is the whole
                // of what happened.
                (None, false, true) => {
                    overlay.cancel();
                    held.lock().expect("presentation").ducker.take();
                    reporter.ready();
                }
                // Nothing started and nothing ended: a stray `offhand stop`, a
                // duplicate start. The island may be sweeping for a dictation
                // still being transcribed, so it is not ours to take down.
                (None, false, false) => {}
                (None, true, _) => {}
            }

            if let Some((session, samples)) = finished {
                let progress = stream_progress.lock().expect("stream progress").clone();
                if jobs
                    .send(Job {
                        stopped: received,
                        queued: Instant::now(),
                        session,
                        samples,
                        progress,
                    })
                    .is_err()
                {
                    break;
                }
            }
            if tapped {
                last_tap = Some(Instant::now());
            }
        }
        drop(jobs);
        listening.store(false, std::sync::atomic::Ordering::Relaxed);
    });

    ipc::remove_pid();
    status::remove_socket();
    Ok(())
}

struct Job {
    stopped: Instant,
    queued: Instant,
    session: Session,
    samples: Vec<f32>,
    progress: StreamProgress,
}

struct Session {
    id: u64,
    hold_to_talk: bool,
    cleanup: refine::Cleanup,
    record_debug: bool,
}

impl Session {
    fn start(id: u64, hold_to_talk: bool, config: &config::Config) -> Self {
        Self {
            id,
            hold_to_talk,
            cleanup: if config.cleanup_credential().is_some() {
                config.cleanup
            } else {
                refine::Cleanup::None
            },
            record_debug: config.record_debug,
        }
    }

    // A later settings change can revoke permission but cannot grant
    // network or debug recording access to audio already captured.
    fn cleanup(&self, config: &config::Config) -> refine::Cleanup {
        if config.cleanup == refine::Cleanup::None || config.cleanup_credential().is_none() {
            refine::Cleanup::None
        } else {
            self.cleanup
        }
    }

    fn debug_allowed(&self, config: &config::Config) -> bool {
        self.record_debug && config.record_debug
    }

    fn finish(self, capture: &audio::Capture, target: u64) -> (Self, Vec<f32>) {
        let samples = capture.end_at(target);
        capture.rest();
        (self, samples)
    }

    fn discard(self, capture: &audio::Capture) {
        capture.abandon();
        capture.rest();
    }
}

#[derive(Default)]
struct Presentation {
    latest: u64,
    ducker: Option<duck::Ducker>,
}

impl Presentation {
    fn claim(&mut self) -> u64 {
        self.latest = self.latest.wrapping_add(1);
        self.latest
    }

    fn complete(&mut self, id: u64, on_current: impl FnOnce()) {
        if self.latest == id {
            self.ducker.take();
            on_current();
        }
    }
}

type Held = std::sync::Mutex<Presentation>;

/// How often to check whether the duck has settled while waiting to open the
/// mic. Cheap - just an atomic load - so this can be short without cost.
const ARM_POLL: Duration = Duration::from_millis(5);

/// How long a release is given to prove itself deliberate before the session
/// is actually torn down. Keyd - or the keyboard itself - has been observed
/// emitting a spurious release/re-press of the trigger key while it is still
/// physically held, in bursts 45-215ms apart; a real, considered re-press
/// (a new dictation right after the last one) does not happen anywhere near
/// that fast. Above the observed range with room to spare, still far under
/// the pause someone would actually leave between two separate holds.
const RELEASE_DEBOUNCE: Duration = Duration::from_millis(250);

enum Settled {
    /// Chatter: the release was followed by a re-press, the session goes on.
    Continue,
    Latched,
    /// A real let-go. Carries the event that cut the debounce short, if any.
    Ended(Option<hotkey::Event>),
}

/// Decides what a release means, shared by the main loop and the duck-settle
/// wait in `begin` so a double-tap is read the same wherever it lands. Handing
/// the `Released` back to the main loop instead was rejected: it would measure
/// the hold at processing time, after the duck wait and the peek, so a stray
/// tap would read as 200ms or more and be transcribed.
fn settle_release(
    latch: &mut hotkey::Latch,
    pressed_for: Duration,
    held: Duration,
    incoming: &std::sync::mpsc::Receiver<hotkey::Event>,
) -> Settled {
    match incoming.recv_timeout(hotkey::release_window(pressed_for, RELEASE_DEBOUNCE)) {
        Ok(hotkey::Event::Pressed | hotkey::Event::Start) => {
            *latch = latch.repressed(pressed_for);
            Settled::Continue
        }
        Ok(other) => Settled::Ended(Some(other)),
        Err(_) => {
            *latch = latch.released(held);
            if *latch == hotkey::Latch::On {
                eprintln!("latched: recording until the next tap");
                Settled::Latched
            } else {
                Settled::Ended(None)
            }
        }
    }
}

/// Arms a recording, or - if the hold ends before the duck has actually
/// settled - aborts before the microphone ever opens. Returns the elapsed
/// hold when it aborted, so the caller logs a normal (if very short) release
/// rather than treating it as a completed dictation.
///
/// Waiting used to be a blind `sleep(duck_settle_ms)`, a value with no
/// principled setting: the ramp itself (`FADE_OUT` in duck.rs) always takes
/// the same fixed time, so guessing a number to sleep for was pure noise, and
/// a release that landed inside that sleep queued silently - the mic opened
/// anyway, capturing whatever the room sounded like after the user had
/// already let go. Polling `Ducker::settled` waits for the one real
/// condition, and reacts to a release on the spot instead of after the fact.
// Same reason as `handle` below: every one of these is a distinct collaborator,
// so a context struct would move the list rather than shorten it.
#[allow(clippy::too_many_arguments)]
fn begin(
    capture: &audio::Capture,
    slot: &mut Option<Session>,
    hold_to_talk: bool,
    live: &Live,
    overlay: &overlay::Overlay,
    reporter: &status::Reporter,
    stream_progress: &std::sync::Mutex<StreamProgress>,
    held: &Held,
    incoming: &std::sync::mpsc::Receiver<hotkey::Event>,
    latch: &mut hotkey::Latch,
) -> Option<Duration> {
    let id = held.lock().expect("presentation").claim();
    let (ducking, sound, input_device) = {
        let config = live.lock().expect("config");
        *slot = Some(Session::start(id, hold_to_talk, &config));
        (config.ducking(), config.sound, config.input_device.clone())
    };
    // Before the island is asked for, since arming it is what makes the sound.
    // Read per dictation so the console's switch lands on the next chord rather
    // than the next restart, the same way the chord itself does.
    chime::set_enabled(sound);

    // Up immediately so the key press is acknowledged, but armed rather than
    // listening: the microphone is not open until the ducking has settled, and
    // an island showing live bars that cannot move reads as a dead mic. It
    // spins until there is something to hear.
    overlay.arm();
    reporter.listening();
    capture.abandon();
    capture.resume();
    stream_progress.lock().expect("stream progress").clear();
    eprintln!("recording...");

    // After the island is up, and outside the config lock: asking whether the
    // output can be lowered is a call into the audio system, and the key press
    // must not wait on one.
    let duck = ducking.filter(|_| duck::available());

    let started = Instant::now();
    // A chord pressed while the last island is still up inherits its duck
    // instead of building a second one. `Ducker::duck` takes the volumes it
    // finds as the originals to restore, and the volumes it would find now are
    // the lowered ones - snapshotting those is how music comes back at half.
    // Inheriting also means the mic opens at once: the ramp already landed.
    let mut ducker = held
        .lock()
        .expect("presentation")
        .ducker
        .take()
        .filter(|_| duck.is_some());
    if ducker.is_none()
        && let Some(percent) = duck
    {
        match duck::Ducker::duck(percent) {
            Ok(d) => ducker = Some(d),
            Err(err) => eprintln!("could not duck other apps: {err}"),
        }
    }

    while ducker.as_ref().is_some_and(|d| !d.settled()) {
        match incoming.recv_timeout(ARM_POLL) {
            // Only a hold can be released too early. In tap mode the key is
            // let go a moment after the tap that started this, and treating
            // that as an abort would cancel every dictation before the mic
            // ever opened.
            Ok(hotkey::Event::Released { held }) if hold_to_talk => {
                match settle_release(latch, started.elapsed(), held, incoming) {
                    Settled::Continue | Settled::Latched => {}
                    Settled::Ended(_) => {
                        *latch = hotkey::Latch::Off;
                        *slot = None;
                        capture.rest();
                        overlay.cancel();
                        reporter.ready();
                        eprintln!("released before the mic opened ({held:?}) - nothing recorded");
                        return Some(held);
                    }
                }
            }
            Ok(hotkey::Event::Stop) if hold_to_talk => {
                *latch = hotkey::Latch::Off;
                *slot = None;
                capture.rest();
                overlay.cancel();
                reporter.ready();
                eprintln!("discarded: the hold ended before the mic opened");
                return Some(started.elapsed());
            }
            Ok(hotkey::Event::Cancelled) => {
                *latch = hotkey::Latch::Off;
                *slot = None;
                capture.rest();
                overlay.cancel();
                reporter.ready();
                eprintln!("discarded: the hold ended before the mic opened");
                return Some(started.elapsed());
            }
            // Key-repeat or a duplicate start while already arming - the same
            // thing the top-level loop already ignores once a session exists.
            Ok(_) | Err(_) => {}
        }
    }

    held.lock().expect("presentation").ducker = ducker;

    // Ducking used to happen *after* capture started, so the opening moments of
    // every recording held whatever was playing at full volume - and the
    // pre-roll ring, being the 200ms before the key went down, could never be
    // anything else. Both are dropped here: turn the room down, wait for the
    // ramp to land, then start listening.
    // Covers both ways of starting below, and costs a string compare in the
    // steady state - the stream is only ever moved when the answer changed.
    capture.set_source(input_device.as_deref());

    if duck.is_some() {
        capture.begin_without_pre_roll();
    } else {
        // Nothing was turned down, so there is nothing to wait for and the
        // pre-roll is pure gain: it catches a first word spoken on the press.
        capture.begin();
    }

    // The microphone is open. This is the moment the bars stop breathing and
    // start answering, which is the only honest signal that speaking will be
    // heard - and it lands here rather than on the keypress precisely because
    // that is when it became true.
    overlay.record(hold_to_talk);
    // Not at the latch itself: a stop click during the duck wait would hit the
    // abort arm above and discard, where a latched stop must finish. A tapped
    // recording is hands-free from the first tap, so it gets the buttons too.
    if !hold_to_talk || *latch == hotkey::Latch::On {
        overlay.latched();
    }
    None
}

#[cfg(test)]
mod streaming_tests {
    use super::{Presentation, Session, StreamProgress, config, refine::Cleanup};

    #[test]
    fn queued_work_cannot_gain_network_or_recording_access() {
        let mut cfg = config::Config {
            cleanup: Cleanup::None,
            record_debug: false,
            push_to_talk: true,
            openrouter_key: Some("key".into()),
            ..Default::default()
        };
        let first = Session::start(1, cfg.push_to_talk, &cfg);
        cfg.cleanup = Cleanup::Light;
        cfg.record_debug = true;
        cfg.push_to_talk = false;
        assert!(first.hold_to_talk);
        assert_eq!(first.cleanup(&cfg), Cleanup::None);
        assert!(!first.debug_allowed(&cfg));
        let second = Session::start(2, cfg.push_to_talk, &cfg);
        cfg.cleanup = Cleanup::Prompt;
        assert_eq!(second.cleanup(&cfg), Cleanup::Light);
        cfg.cleanup = Cleanup::None;
        cfg.record_debug = false;
        assert_eq!(second.cleanup(&cfg), Cleanup::None);
        assert!(!second.debug_allowed(&cfg));
        cfg.cleanup = Cleanup::Light;
        cfg.openrouter_key = None;
        assert_eq!(second.cleanup(&cfg), Cleanup::None);
        let missing = Session::start(3, false, &cfg);
        cfg.openrouter_key = Some("new".into());
        assert_eq!(missing.cleanup(&cfg), Cleanup::None);
    }

    #[test]
    fn only_the_latest_take_can_restore_volume_or_change_the_pill() {
        let mut current = Presentation::default();
        let a = current.claim();
        let b = current.claim();
        current.complete(a, || panic!("old completion reached the active recording"));
        let mut finished = false;
        current.complete(b, || finished = true);
        assert!(finished);
    }

    #[test]
    fn queued_recordings_cannot_reuse_another_recordings_decoder() {
        let mut progress = StreamProgress {
            processed: 8960,
            ..StreamProgress::default()
        };
        let mut old_job = progress.clone();
        progress.clear();
        progress.processed = 17920;
        let mut new_job = progress.clone();
        progress.prepare_job(&mut old_job);
        assert!(old_job.failed);
        assert_eq!(progress.processed, 0);
        progress.prepare_job(&mut new_job);
        assert!(new_job.failed);
    }

    #[test]
    fn release_reuses_its_own_decoder_and_cancellation_clears_failure() {
        let mut progress = StreamProgress {
            processed: 8960,
            ..StreamProgress::default()
        };
        let mut job = progress.clone();
        progress.prepare_job(&mut job);
        assert!(!job.failed);
        assert_eq!(progress.processed, 8960);
        progress.failed = true;
        progress.clear();
        assert!(!progress.failed);
        assert_eq!(progress.processed, 0);
    }
}
