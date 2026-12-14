# Product

<!-- impeccable:product-schema 1 -->

## Platform

Linux (Wayland) and macOS

## Users

People who dictate into a focused field. Holding the shortcut starts a recording and releasing it sends the text. A double-tap starts hands-free recording. Tap-to-talk is also available in Settings.

## Product Purpose

Hold a key, talk, let go. The text appears where the cursor already was.

## Positioning

Offhand recognizes speech locally on the CPU. Audio stays on the machine. With cleanup Off, dictation requires no account or API key. Polish and experimental Prompt edit text through a paid OpenRouter account. The current single-user installation gets its credential from the local config. A missing key leaves cleanup off. On connection failures Polish can make conservative local edits, and the original remains available in History.

## Operating Context

- The **island** shows recording and processing. Stop and Cancel appear for hands-free recordings.
- The **console** manages the daemon, history, vocabulary, microphone, shortcut and cleanup settings. The console uses iced and wgpu in a separate process.
- Offhand manages speech recognition and cleanup models with each release. Setup downloads and verifies speech files automatically. Users choose how much to edit under Style. The question mark beside the Settings heading opens Support for model and connection details.
- The daemon runs under systemd on Linux and launchd on macOS. The default shortcut is `super+shift+d` on Linux and Fn on macOS. A compositor binding can still start and stop a recording if native keyboard access is unavailable.
- The microphone follows the system default unless a device is pinned. Automatic selection on macOS prefers the built-in mic over a Bluetooth default to avoid switching headsets into call mode.

## Capabilities and Constraints

- Stream recognition during recording, retain the tail on release and retry locally if streaming fails.
- Preserve the spoken language. Discard an edit that changes the reliably detected language.
- Apply vocabulary during remote editing. History can explicitly request another edit through OpenRouter.
- Keep transcripts in local History, including the text to recover after a failed paste. Saving audio is opt-in.
- Keep the current recording in control of the island and volume even if an older edit finishes.

## Brand Commitments

Name: **Offhand**. MIT.

Voice is the product's own copy: short, concrete, spoken as sentences. The one-line claim is "Push-to-talk dictation with on-device speech recognition." The one-line use is "Hold a key, talk, let go."

The brand files live in `branding/offhand/`: the name Offhand, a wordmark in Funnel Display bold lowercase, a mark of three flat bars, and ink `#16181b` with bone `#f3efe6`. The island and the console must read as one product.

## Evidence on Hand

- README and TROUBLESHOOTING at the repo root; config keys in `packaging/config.template.toml`.
- Island implementation: `src/overlay.rs`.
- Console: `crates/console/` (iced).
- Desktop entry: `packaging/offhand-console.desktop`.

No testimonials, customers, benchmarks for marketing, or press. Future work must not invent them. Model speed and hardware notes in the repo are engineering measurements, not claims to quote as social proof.

## Product Principles

1. The cursor is the interface. Dictation must not ask for a window.
2. Audio stays on the machine. Tell people when text goes to OpenRouter.
3. Release ends a hold. Hands-free recording has visible controls.
4. The island and the console are one product.
5. Keep Linux and macOS behavior consistent where their desktop APIs allow.
