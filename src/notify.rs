//! Desktop notifications are best effort. Always write the reason to the journal too.

#[cfg(target_os = "linux")]
use std::process::{Command, Stdio};

pub fn failure(summary: &str, body: &str) {
    eprintln!("{summary}: {body}");
    send(summary, body, "critical");
}

pub fn warning(summary: &str, body: &str) {
    eprintln!("{summary}: {body}");
    send(summary, body, "normal");
}

#[cfg(target_os = "linux")]
fn notifier(summary: &str, body: &str, urgency: &str) -> Command {
    let mut command = Command::new("notify-send");
    command.args([
        "--app-name=offhand",
        &format!("--urgency={urgency}"),
        "--icon=audio-input-microphone",
        summary,
        body,
    ]);
    command
}

#[cfg(target_os = "macos")]
mod macos;

#[cfg(target_os = "macos")]
fn send(summary: &str, body: &str, _urgency: &str) {
    macos::post(summary, body);
}

#[cfg(target_os = "linux")]
fn send(summary: &str, body: &str, urgency: &'static str) {
    let summary = summary.to_string();
    let body = body.to_string();

    // On its own thread, and waited on there. Two reasons, and both are about
    // the daemon outliving the notification: `notify-send` with critical
    // urgency does not return until the notification is dismissed on some
    // bars, so waiting inline would hang the dictation behind a popup about
    // the dictation - and spawning without ever waiting would leave a zombie
    // per failure in a process that runs for weeks.
    std::thread::spawn(move || {
        let mut command = notifier(&summary, &body, urgency);
        let finished = command.stdout(Stdio::null()).stderr(Stdio::null()).status();

        if let Err(err) = finished {
            let program = command.get_program().to_string_lossy();
            eprintln!("notification not shown ({err}) - is {program} installed?");
        }
    });
}
