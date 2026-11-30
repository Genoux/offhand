<img src="branding/offhand/offhand-icon-256.png" width="80" alt="">

# Offhand

Hold a key, talk, let go. Offhand types what you said where your cursor was.

Speech is transcribed on-device. An optional cleanup pass adds punctuation and
removes filler words through an [OpenRouter](https://openrouter.ai) key. Offhand
runs on Linux with a wlroots compositor such as Hyprland or Sway.

![Offhand's overview, with words dictated this week and daily activity](.github/assets/screenshot-overview.png)

![The vocabulary page, with words Offhand should spell right](.github/assets/screenshot-vocabulary.png)

![The style page, choosing between raw and polished text](.github/assets/screenshot-style.png)

![The history page, with recent dictations grouped by day](.github/assets/screenshot-history.png)

## Install

```sh
curl -fsSL https://raw.githubusercontent.com/Genoux/offhand/main/packaging/get.sh | bash
```

Open Offhand from your launcher once to download the speech model. Then hold
`Super+Shift+D` and talk. If something doesn't work, see
[TROUBLESHOOTING.md](TROUBLESHOOTING.md).

## Develop

```sh
./dev
scripts/check
```

## License

MIT
