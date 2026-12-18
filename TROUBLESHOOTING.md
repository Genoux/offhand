# Troubleshooting

## Speech setup looks stuck

After the download reaches 100%, Offhand checks the files before starting
dictation. If you closed the window, reopen Offhand to finish setup. If a
download is still running, let it finish and choose **Try again**. Offhand
resumes partial downloads and reuses complete files that pass verification.

On a fresh Linux profile, setup starts dictation and enables it at login
along with the tray if you use it. Repair preserves your login preferences.
Local dictation works without an AI key. See **Style** for optional cleanup.

## Check the logs

On Linux, start with the daemon log.

```bash
offhand logs          # what the daemon has been saying
offhand retry         # re-run your last dictation: raw, cleaned
offhand logs -f       # watch it live while you reproduce the problem
```

`offhand retry` is the one people forget — and the one that needs turning on
before it can help. Set `record_debug = true` in `~/.config/offhand/config.toml`
and Offhand keeps each dictation's audio, so you can see exactly what the
recogniser heard and what refining did to it rather than guessing from the text
that landed. Audio is stored locally. A retry with cleanup enabled can send the transcript to OpenRouter.

For a temporary diagnostic session, run the daemon by hand. **Debug output includes transcripts.**

```bash
systemctl --user stop offhand.service
OFFHAND_DEBUG=1 offhand daemon
```

Stop the foreground daemon with Ctrl+C and run `systemctl --user start offhand.service` afterwards. Normal logs include timings and outcomes. Use History to read dictations.

## Nothing happens when I hold the key

| Cause | Check | Fix |
|---|---|---|
| Daemon isn't running | `systemctl --user status offhand.service` | `systemctl --user start offhand.service` |
| Keyboard not readable | `offhand logs` says *chord watcher disabled* | Open Offhand and choose **Allow** on Home, or install `packaging/70-offhand.rules` into `/etc/udev/rules.d/` - no logout needed |
| Another app owns the chord | Your compositor's binds | Change `hotkey` in `config.toml` |
| Held under 200 ms | `offhand logs` says *too short to be a deliberate hold* | Hold for at least 200 ms or double-tap for hands-free recording. |
| Another key was pressed during the hold | *another key turned the hold into a shortcut* | Expected. Offhand assumes you meant the shortcut. |

## It recorded, but no text arrived

Check **History** first. A “clipboard only” row means Offhand staged the text but could not send the paste shortcut. Paste it manually if the clipboard is unchanged. For “paste failed”, copy the row from History. If both storage and clipboard access failed, Offhand says so. A sent shortcut cannot guarantee that the focused app accepted it.

| Cause | Check | Fix |
|---|---|---|
| A modifier was still held | *A held key swallowed the paste* | Let go of the chord fully before the text is ready, or just press Ctrl+V |
| Offhand does not recognise your terminal | Paste works elsewhere but not here | Offhand asks the compositor what has focus and sends Ctrl+Shift+V to a terminal. Add your terminal's window class to `TERMINALS` in `src/inject.rs`; `hyprctl activewindow -j` prints it |
| `/dev/uinput` not writable | `offhand logs` shows an inject error | Re-run the udev step printed by `packaging/install.sh` |

## It heard nothing, or the wrong thing

On Linux, open **Settings → Audio → Test microphone** and speak for two
seconds. The test checks the selected input locally and discards the audio.
If the input is muted, silent or too quiet, check the input device and its
level in your system sound settings, then run the test again.

| Symptom | Cause | Fix |
|---|---|---|
| *Offhand heard nothing* | The system default input is not the microphone you spoke into, or it is muted | Check the selected input in Offhand and the system sound settings. |
| *Offhand lost the microphone* | The device was unplugged or a Bluetooth headset dropped | Reconnect it and start a new recording. Offhand reopens a stalled input after three seconds without callbacks. |
| Silence after a mic reconnect | The capture stream was torn down and rebuilt | Handled automatically. If it persists, restart the service. |
| Names come out wrong | The recogniser has no idea what your project is called | Add the terms to `~/.config/offhand/vocabulary.txt`, one per line |
| Vocabulary changes nothing | Vocabulary is applied by the refining model | Choose Polish under Style. Check the connection under Settings → Support. |

## The text is unpunctuated

Open Style. To check the connection or see the models, select the question mark beside the Settings heading. Recognition runs locally. Off and a missing credential leave the transcript unchanged. Polish can make basic local edits during a connection failure. Look for **local polish** in History. Open the row menu to copy the original or retry Polish when the connection returns. Offhand skips a network request for short, already clean phrases.

## It's slow

Run `offhand latency` for the last 100 timed paste shortcuts. Only successful sends count. Older records, failed sends and clipboard recovery are excluded. The timer starts when the daemon handles the stop event and ends when the shortcut has been sent. The receiving application may take longer to show the words.

- **Capture** includes release handling and the last microphone samples.
- **Queue** includes waiting for earlier work and the recognition engine.
- **Recognition** covers final processing after the hold.
- **Cleanup** includes the editor request or local processing.
- **Paste** includes clipboard preparation and any wait for held modifiers.

Each column summarizes its own samples. Adding the stage medians will not necessarily give the total median. These numeric fields live in existing History rows and expire with them.

## It doesn't start with my session

The unit is `WantedBy=graphical-session.target`. Desktops that never activate
that target will never start it, and `systemctl --user enable` will look like
it did nothing.

Check first:

```bash
systemctl --user is-active graphical-session.target
```

If that says `inactive`, start `offhand.service` from your compositor's own
autostart instead of enabling the unit.

## I dictated French and got English

That is a bug, not a setting — the detected language is named in the refining
prompt and a translated result is discarded so the raw transcript survives. If
it still happens, `offhand retry` shows which stage did it, and that output is
worth an issue.
