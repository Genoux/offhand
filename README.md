<img src="branding/offhand/offhand-icon-256.png" width="80" alt="">

# Offhand

Hold a key, talk, let go. Offhand types what you said where your cursor was.

Speech is transcribed on-device. An optional cleanup pass adds punctuation and
removes filler words through an [OpenRouter](https://openrouter.ai) key. Offhand
runs on macOS and on Linux with a wlroots compositor such as Hyprland or Sway.
Audio stays local. With cleanup Off, dictation sends no text to OpenRouter.

![Offhand's overview, with words dictated this week and daily activity](.github/assets/screenshot-overview.png)

![The vocabulary page, with words Offhand should spell right](.github/assets/screenshot-vocabulary.png)

![The style page, choosing between raw and polished text](.github/assets/screenshot-style.png)

![The history page, with recent dictations grouped by day](.github/assets/screenshot-history.png)

## Install

```sh
curl -fsSL https://raw.githubusercontent.com/Genoux/offhand/main/packaging/get.sh | bash
```

Open Offhand from your launcher once to download the speech model. Then hold
`Super+Shift+D` on Linux or `Fn` on macOS and talk. If something doesn't work, see
[TROUBLESHOOTING.md](TROUBLESHOOTING.md).

## Speech and cleanup

Offhand downloads and verifies about 2.6 GB of speech files on first launch. Recognition runs locally. If files go missing, choose **Repair** on Home or run `offhand install`. Existing verified files are reused.

**Off** keeps new dictations local. **Polish**, **Prompt** and explicit History rewrites send text and vocabulary to OpenAI through OpenRouter. Choose a cleanup level in **Style** in the sidebar. If the connection fails, Polish can remove leading hesitations, restore listed spellings and add simple sentence punctuation locally. History labels these edits **local polish** and keeps the original available. Prompt and rejected edits fall back to the transcript.

Short phrases that already have punctuation can use vocabulary without a network request. For example, adding `GitHub` or `Élodie` can fix “Use git hub.” or “Merci Elodie.” Off always preserves the original.

Run `offhand latency` for local median and 90th-percentile timings from the stop event to sending the paste shortcut. The report contains no text.

To enable paid cleanup, set `openrouter_key = YOUR_KEY` in `~/.config/offhand/config.toml`. Replace `YOUR_KEY` with your own OpenRouter key without quotes. Keep the file private (mode 0600). The console preserves the key when saving settings. Without a key, dictation runs locally with cleanup off.

## Develop

```sh
./dev
scripts/check
```

## License

MIT
