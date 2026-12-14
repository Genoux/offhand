//! Every finished dictation, appended to a file so it outlives the daemon.
//!
//! The console reads this rather than asking the daemon, which means history
//! is there before the daemon starts, survives it restarting, and does not
//! need anything running to look at. One JSON object per line: appending is a
//! single write with no read-modify-write, so a crash mid-dictation can at
//! worst lose the last line rather than the file.

use serde_json::json;
use std::io::Write;
use std::os::unix::fs::{FileExt, OpenOptionsExt, PermissionsExt};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Trim back to this many entries once the file grows past [`LIMIT`]. Keeping
/// a bounded history is the point - this is a record of what you dictated, not
/// an archive, and an unbounded one on a machine used daily is a slow leak.
const KEEP: usize = 500;

/// Rewrite the file once it passes this. Checked by line count rather than
/// bytes so one enormous dictation cannot trigger a rewrite on its own.
const LIMIT: usize = 1_000;

pub fn path() -> PathBuf {
    offhand_paths::history_file()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Delivery {
    Sent,
    Clipboard,
    Failed,
}

#[derive(Clone, Copy, Default)]
pub struct Latency {
    pub total: Duration,
    pub capture: Duration,
    pub queue: Duration,
    pub recognition: Duration,
    pub cleanup: Duration,
}

pub struct Record<'a> {
    pub delivery: Delivery,
    pub text: &'a str,
    /// The transcript before cleanup, which is what makes undoing an edit
    /// possible after the fact. Written only when it differs from `text`, so
    /// the key's presence means exactly "the model rewrote this" - a reader
    /// wanting the original reads `raw` and falls back to `text`.
    pub raw: &'a str,
    pub spoken: f32,
    pub paste_ms: u128,
    pub latency: Latency,
    pub at: u64,
    /// Why `text` looks the way it does. Recorded because `raw`'s absence
    /// cannot say: see [`crate::refine::Outcome`].
    pub outcome: crate::refine::Outcome,
    /// The level `text` was asked for, which `outcome` alone cannot say: an
    /// applied pass is Polish or Prompt, and History offers the others.
    pub level: crate::refine::Cleanup,
}

/// Append one dictation. Best effort in every direction: a full disk or a
/// read-only home must never cost the user the text that is already on its way
/// to their cursor.
pub fn append(record: Record<'_>) -> bool {
    append_to(&path(), record)
}

fn next_id() -> String {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let sequence = NEXT.fetch_add(1, Ordering::Relaxed);
    format!("{nanos:x}-{:x}-{sequence:x}", std::process::id())
}

fn append_to(path: &std::path::Path, record: Record<'_>) -> bool {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }

    let Record {
        delivery,
        text,
        raw,
        spoken,
        paste_ms,
        latency,
        at,
        outcome,
        level,
    } = record;

    let mut line = json!({
        "id": next_id(),
        "delivery": match delivery {
            Delivery::Sent => "sent",
            Delivery::Clipboard => "clipboard",
            Delivery::Failed => "failed",
        },
        "at": at,
        "text": text,
        "spoken": spoken,
        "paste_ms": paste_ms,
        "cleanup": outcome.as_str(),
        "level": level.as_str(),
    });
    if delivery == Delivery::Sent {
        line["latency_ms"] = json!({
            "total": latency.total.as_millis(),
            "capture": latency.capture.as_millis(),
            "queue": latency.queue.as_millis(),
            "recognition": latency.recognition.as_millis(),
            "cleanup": latency.cleanup.as_millis(),
        });
    }
    if raw != text {
        line["raw"] = json!(raw);
    }
    if let Some(reason) = outcome.reason() {
        line["reason"] = json!(reason);
    }

    let appended = std::fs::OpenOptions::new()
        .create(true)
        .read(true)
        .append(true)
        .mode(0o600)
        .open(path)
        .and_then(|mut file| {
            file.set_permissions(std::fs::Permissions::from_mode(0o600))?;
            // A partial last line from a crash would swallow this entry too.
            let mut last = [b'\n'];
            if let Some(offset) = file.metadata()?.len().checked_sub(1) {
                file.read_exact_at(&mut last, offset)?;
            }
            let separator = if last == [b'\n'] { "" } else { "\n" };
            file.write_all(format!("{separator}{line}\n").as_bytes())
        });

    if let Err(err) = appended {
        eprintln!("history not written: {err}");
        return false;
    }

    trim(path);
    true
}

/// Keep the newest [`KEEP`] lines once the file passes [`LIMIT`].
///
/// Writes a sibling file and renames over the original, so a crash halfway
/// through leaves the old history intact rather than a truncated one.
fn trim(path: &std::path::Path) {
    let Ok(bytes) = std::fs::read(path) else {
        return;
    };
    let lines: Vec<_> = bytes.split_inclusive(|&byte| byte == b'\n').collect();
    if lines.len() <= LIMIT {
        return;
    }

    let kept = lines[lines.len() - KEEP..].concat();
    let temporary = path.with_extension("jsonl.trimming");
    let written = std::fs::OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .mode(0o600)
        .open(&temporary)
        .and_then(|mut file| {
            file.set_permissions(std::fs::Permissions::from_mode(0o600))?;
            file.write_all(&kept)
        });
    if written.is_ok() {
        let _ = std::fs::rename(&temporary, path);
    }
}

/// Seconds since the epoch, for stamping an entry. Zero if the clock is
/// unreadable, which only costs the entry its timestamp.
pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|since| since.as_secs())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record<'a>(text: &'a str, raw: &'a str) -> Record<'a> {
        Record {
            delivery: Delivery::Sent,
            text,
            raw,
            spoken: 1.0,
            paste_ms: 0,
            latency: Latency::default(),
            at: 0,
            outcome: crate::refine::Outcome::Applied,
            level: crate::refine::Cleanup::Light,
        }
    }

    #[test]
    fn same_second_deliveries_keep_distinct_ids_and_recoverable_words() {
        let path =
            std::env::temp_dir().join(format!("offhand-history-delivery-{}", std::process::id()));
        let _ = std::fs::remove_file(&path);
        for delivery in [Delivery::Sent, Delivery::Clipboard, Delivery::Failed] {
            assert!(append_to(
                &path,
                Record {
                    delivery,
                    ..record("My words.", "my words")
                }
            ));
        }
        let written = std::fs::read_to_string(&path).unwrap();
        let mut ids = std::collections::HashSet::new();
        let mut lines = written.lines();
        for delivery in ["sent", "clipboard", "failed"] {
            let entry: serde_json::Value = serde_json::from_str(lines.next().unwrap()).unwrap();
            assert!(ids.insert(entry["id"].as_str().unwrap().to_owned()));
            assert_eq!(entry["at"], 0);
            assert_eq!(entry["delivery"], delivery);
            assert_eq!(entry.get("latency_ms").is_some(), delivery == "sent");
            assert_eq!(entry["text"], "My words.");
            assert_eq!(entry["raw"], "my words");
        }
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn a_failed_append_cannot_promise_recovery_from_history() {
        assert!(!append_to(&std::env::temp_dir(), record("words", "words")));
    }

    #[test]
    fn a_partial_last_line_cannot_swallow_the_next_recovery() {
        let path =
            std::env::temp_dir().join(format!("offhand-history-partial-{}", std::process::id()));
        std::fs::write(&path, b"{\"text\":\"partial").unwrap();
        assert!(append_to(
            &path,
            Record {
                delivery: Delivery::Failed,
                ..record("Recover me", "Recover me")
            }
        ));
        let written = std::fs::read_to_string(&path).unwrap();
        let entry: serde_json::Value =
            serde_json::from_str(written.lines().next_back().unwrap()).unwrap();
        assert_eq!(entry["text"], "Recover me");
        assert_eq!(entry["delivery"], "failed");
        std::fs::remove_file(path).unwrap();
    }

    /// A fallback and a dictation that needed no cleanup both leave `raw` out,
    /// which is why the outcome is written down separately.
    #[test]
    fn the_record_says_why_the_text_looks_like_that() {
        let path =
            std::env::temp_dir().join(format!("offhand-history-outcome-{}", std::process::id()));
        let _ = std::fs::remove_file(&path);
        append_to(
            &path,
            Record {
                outcome: crate::refine::Outcome::FellBack("refining exceeded 2.5s".into()),
                ..record("um the build broke", "um the build broke")
            },
        );
        append_to(&path, record("Yeah.", "Yeah."));

        let written = std::fs::read_to_string(&path).unwrap();
        let mut lines = written.lines();
        let first: serde_json::Value = serde_json::from_str(lines.next().unwrap()).unwrap();
        assert_eq!(first["cleanup"], "fell_back");
        assert_eq!(first["reason"], "refining exceeded 2.5s");
        let second: serde_json::Value = serde_json::from_str(lines.next().unwrap()).unwrap();
        assert_eq!(second["cleanup"], "applied");
        assert_eq!(second["level"], "light");
        assert!(second.get("reason").is_none());
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn history_stays_private_after_append_and_trim() {
        let path = std::env::temp_dir().join(format!(
            "offhand-history-permissions-{}",
            std::process::id()
        ));
        append_to(&path, record("private words", "private raw"));
        assert_eq!(
            std::fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
        std::fs::write(&path, "{}\n".repeat(LIMIT)).unwrap();
        let temporary = path.with_extension("jsonl.trimming");
        std::fs::write(&temporary, "old temporary file").unwrap();
        std::fs::set_permissions(&temporary, std::fs::Permissions::from_mode(0o644)).unwrap();
        append_to(&path, record("latest", "latest"));
        assert_eq!(
            std::fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
        assert_eq!(
            std::fs::read_to_string(&path).unwrap().lines().count(),
            KEEP
        );
        std::fs::remove_file(path).unwrap();
    }
}
