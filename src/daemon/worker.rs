use super::{Job, Live, Session};
use crate::{audio, history, inject, notify, refine, status, stt, wav};
use anyhow::Result;
use std::time::Instant;

pub(super) struct Take {
    session: Session,
    text: String,
    spoken: f32,
    stopped: Instant,
    queued: Instant,
    started: Instant,
}

fn missed_speech(spoken: f32, rms: f32, voice: bool) -> Option<(&'static str, &'static str)> {
    // A tap plus pre-roll and release tail can span half a second without speech.
    if spoken < 0.75 {
        return None;
    }
    Some(if rms == 0.0 {
        (
            "No microphone signal",
            "Check mute and test your microphone in Offhand Settings.",
        )
    } else if rms < audio::SILENCE_RMS {
        (
            "Microphone level is low",
            "Move closer or test the selected input in Offhand Settings.",
        )
    } else if voice {
        (
            "No words recognized",
            "Audio came through. Try speaking again.",
        )
    } else {
        (
            "No speech detected",
            "Check the selected microphone in Offhand Settings.",
        )
    })
}

fn explain_miss(spoken: f32, rms: f32, voice: bool) {
    if let Some((summary, detail)) = missed_speech(spoken, rms, voice) {
        notify::warning(summary, detail);
    }
}

pub(super) fn recognize(engine: &mut stt::Stt, job: Job, live: &Live) -> Result<Option<Take>> {
    let started = Instant::now();
    let Job {
        stopped,
        queued,
        session,
        samples,
        progress: stream_progress,
    } = job;
    let spoken = samples.len() as f32 / audio::SAMPLE_RATE as f32;
    let peak = audio::peak(&samples);
    let rms = audio::rms(&samples);
    let level = format!("peak {peak:.3} rms {rms:.4}");

    if !audio::sounds_like_speech(&samples) {
        explain_miss(spoken, rms, false);
        eprintln!(
            "({spoken:.1}s, {level}, no voice - skipped: swing {:.1}x)",
            audio::swing(&samples)
        );
        return Ok(None);
    }

    let mut streamed = stream_progress.processed > 0 && !stream_progress.failed;
    let text = {
        // Best-effort: a full disk must not lose the dictation. Naming uses a
        // monotonic counter under a start-time root, so files sort by utterance
        // and never collide across a single run.
        if session.debug_allowed(&live.lock().expect("config")) {
            let dir = debug_recording_dir();
            let n = next_recording_index();
            if let Err(err) = wav::write_16k_mono(dir.join(format!("{n:04}_raw.wav")), &samples) {
                eprintln!("record_debug: raw wav write failed: {err:#}");
            }
        }
        if streamed {
            match engine.finish_stream(&samples[stream_progress.processed..]) {
                Ok(text) => text,
                Err(err) => {
                    streamed = false;
                    eprintln!("stream finalisation failed, retrying full recording: {err}");
                    engine.transcribe(samples)?
                }
            }
        } else {
            engine.transcribe(samples)?
        }
    };
    let transcribed = started.elapsed();
    if text.is_empty() || refine::is_only_filler(&text) {
        explain_miss(spoken, rms, true);
        eprintln!("({spoken:.1}s, {level}, no words - skipped)");
        return Ok(None);
    }
    let processed = if streamed {
        stream_progress.processed
    } else {
        0
    };
    eprintln!("{spoken:.1}s {level}, {processed} samples streamed, {transcribed:?} stt");
    Ok(Some(Take {
        session,
        text,
        spoken,
        stopped,
        queued,
        started,
    }))
}

impl Take {
    pub(super) fn deliver(
        self,
        inject: impl FnOnce(&str) -> Result<(), inject::Failure>,
        save: impl FnOnce(history::Record) -> bool,
        reporter: &status::Reporter,
        live: &Live,
    ) -> Result<()> {
        let Self {
            session,
            text,
            spoken,
            stopped,
            queued,
            started,
        } = self;
        let editing = Instant::now();
        let (cleanup, refiner) = {
            let config = live.lock().expect("config");
            (
                session.cleanup(&config),
                refine::Refiner::configured(&config),
            )
        };
        let (final_text, outcome) = edit(&text, cleanup, refiner, reporter);
        let pasting = Instant::now();
        let attempt = inject(&final_text);
        let finished = Instant::now();
        let injected = finished - pasting;
        let latency = history::Latency {
            total: finished - stopped,
            capture: queued - stopped,
            queue: started - queued,
            recognition: editing - started,
            cleanup: pasting - editing,
        };
        let delivery = match &attempt {
            Ok(()) => history::Delivery::Sent,
            Err(inject::Failure::Stage(_)) => history::Delivery::Failed,
            Err(inject::Failure::Paste(_)) => history::Delivery::Clipboard,
        };
        let saved = save(history::Record {
            delivery,
            text: &final_text,
            raw: &text,
            spoken,
            paste_ms: injected.as_millis(),
            latency,
            at: history::now(),
            outcome,
            level: cleanup,
        });
        eprintln!(
            "{:?} refine, {injected:?} paste ({delivery:?}), {:?} total",
            latency.cleanup, latency.total
        );
        crate::verbose!("raw: {text}\nfinal: {final_text}");
        // The console rereads History on the word-count broadcast.
        reporter.finished(status::Dictation {
            text: final_text,
            spoken,
            paste_ms: injected.as_millis(),
        });
        attempt.map_err(|failure| recovery(failure, saved))
    }
}

fn recovery(failure: inject::Failure, saved: bool) -> anyhow::Error {
    match failure {
        inject::Failure::Paste(err) => err.context(format!(
            "Paste failed. Your text is on the clipboard. Press {}.",
            inject::PASTE_SHORTCUT
        )),
        inject::Failure::Stage(err) if saved => err.context("Copy your text from Offhand History."),
        inject::Failure::Stage(err) => {
            err.context("Could not save text to the clipboard or History.")
        }
    }
}

fn edit(
    text: &str,
    cleanup: refine::Cleanup,
    refiner: refine::Refiner,
    reporter: &status::Reporter,
) -> (String, refine::Outcome) {
    use refine::Outcome;
    if cleanup == refine::Cleanup::None {
        return (text.to_owned(), Outcome::Off);
    }
    let style = refine::Style::current(cleanup);
    let result = refiner.refine_observed(text, &style, |ok| reporter.reachable(ok));
    resolve(text, &style, result)
}

fn resolve(text: &str, style: &refine::Style, result: Result<String>) -> (String, refine::Outcome) {
    use refine::Outcome;
    match result {
        Ok(refined) if refined.trim().is_empty() => {
            (text.to_owned(), Outcome::FellBack("came back empty".into()))
        }
        Ok(refined) if refined == text => (refined, Outcome::Unchanged),
        Ok(refined) => (refined, Outcome::Applied),
        Err(err) => {
            if crate::router::is_transport_failure(&err) {
                let local = refine::local::offline(text, style);
                if local != text {
                    eprintln!("cleanup unreachable, using local polish");
                    return (local, Outcome::Local);
                }
            }
            eprintln!("refining failed, using raw transcript");
            crate::verbose!("refining failed: {err}");
            (text.to_owned(), Outcome::FellBack(err.to_string()))
        }
    }
}

/// Where `record_debug` dumps its A/B pairs. A fresh directory per daemon
/// start (`recordings/{unix_ts}/`) keeps runs from interleaving in the same
/// folder and makes it obvious which pair belongs to which session.
fn debug_recording_dir() -> std::path::PathBuf {
    use std::sync::OnceLock;
    static DIR: OnceLock<std::path::PathBuf> = OnceLock::new();
    DIR.get_or_init(|| {
        let ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        offhand_paths::recordings_dir().join(ts.to_string())
    })
    .clone()
}

/// Monotonic per-utterance index for filenames. Reset per daemon start
/// alongside the directory, so pairs stay grouped inside their folder.
fn next_recording_index() -> u32 {
    use std::sync::atomic::{AtomicU32, Ordering};
    static COUNTER: AtomicU32 = AtomicU32::new(0);
    COUNTER.fetch_add(1, Ordering::Relaxed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use history::Delivery;
    use inject::Failure;

    #[test]
    fn skipped_dictations_explain_silence_low_levels_and_missing_words() {
        assert!(missed_speech(0.3, 0.0, false).is_none());
        assert_eq!(
            missed_speech(1.0, 0.0, false).unwrap().0,
            "No microphone signal"
        );
        assert_eq!(
            missed_speech(1.0, 0.001, true).unwrap().0,
            "Microphone level is low"
        );
        assert_eq!(
            missed_speech(1.0, 0.04, false).unwrap().0,
            "No speech detected"
        );
        assert_eq!(
            missed_speech(1.0, 0.04, true).unwrap().0,
            "No words recognized"
        );
    }

    #[test]
    fn only_connection_failures_use_local_polish() {
        let raw = "um send the report";
        for (level, why, expected) in [
            (
                refine::Cleanup::Light,
                "could not reach OpenRouter",
                "Send the report.",
            ),
            (refine::Cleanup::Prompt, "could not reach OpenRouter", raw),
            (
                refine::Cleanup::Light,
                "the model did not preserve the question",
                raw,
            ),
        ] {
            let (text, outcome) =
                resolve(raw, &refine::Style::new(level), Err(anyhow::anyhow!(why)));
            assert_eq!(text, expected);
            assert_eq!(outcome == refine::Outcome::Local, expected != raw);
        }
    }

    #[test]
    fn recovery_matches_what_actually_survived() {
        for (attempt, expected, saved, message) in [
            (
                Err(Failure::Stage(anyhow::anyhow!("no display"))),
                Delivery::Failed,
                true,
                "from Offhand History",
            ),
            (
                Err(Failure::Stage(anyhow::anyhow!("no display"))),
                Delivery::Failed,
                false,
                "Could not save",
            ),
            (
                Err(Failure::Paste(anyhow::anyhow!("no keyboard"))),
                Delivery::Clipboard,
                false,
                "on the clipboard",
            ),
            (Ok(()), Delivery::Sent, false, ""),
        ] {
            let live = Live::default();
            let reporter = status::Reporter::detached();
            reporter.listening();
            let mut wrote = false;
            let started = Instant::now();
            let take = Take {
                session: Session::start(1, true, &live.lock().unwrap()),
                text: "Test words".into(),
                spoken: 1.0,
                stopped: started - std::time::Duration::from_millis(350),
                queued: started - std::time::Duration::from_millis(100),
                started,
            };
            let result = take.deliver(
                |text| {
                    assert_eq!(text, "Test words");
                    attempt
                },
                |record| {
                    assert_eq!(record.text, "Test words");
                    assert_eq!(record.delivery, expected);
                    assert_eq!(record.latency.capture.as_millis(), 250);
                    assert_eq!(record.latency.queue.as_millis(), 100);
                    assert!(record.latency.total.as_millis() >= 350 + record.paste_ms);
                    assert_eq!(reporter.word_count(), 0);
                    wrote = true;
                    saved
                },
                &reporter,
                &live,
            );
            assert!(wrote);
            assert_eq!(reporter.word_count(), 2);
            if message.is_empty() {
                result.unwrap()
            } else {
                assert!(result.unwrap_err().to_string().contains(message));
            }
        }
    }
}
