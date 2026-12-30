# RustTV

**Make every Android TV faster, safely, for free.**

RustTV is an open-source, rootless toolkit for stock Android TVs: a fast Rust + Slint launcher, a safe ADB-based optimizer, and CLI/MCP tools for humans and AI agents. The same launcher is also a TV home screen for Linux boxes (see [RustTV on Linux](#rusttv-on-linux)). Local-first, no telemetry, and every performance claim backed by published benchmarks.

> **Status: 0.3.1.** Tested on one real TV, the Philips 65OLED818 (Google TV, Android 14); [compat/devices/](compat/devices/) lists what was tested there. The launcher is also developed on the Google TV emulator. Other TVs are untested: RustTV refuses changes a device's profile doesn't record as tested unless you pass `--allow-untested`. See [CHANGELOG.md](CHANGELOG.md) for what each version does and [ROADMAP.md](ROADMAP.md) for what comes next.

**To install and use RustTV, follow [GETTING_STARTED.md](GETTING_STARTED.md).**

## This fork

This is a fork of [damienmiheev/rusttv](https://github.com/damienmiheev/rusttv). Its branch `profiles-pin` adds the parts below. The profiles, the PIN, the settings page, the screensaver and the air alarm are off until you turn them on.

### Kids' profile and adult PIN ([PROFILES.md](PROFILES.md))

- **"Who is watching?"** before Home. The kids' Home shows only the apps that you chose, without Settings and menus.
- **An adult PIN** of four digits, with or without the kids' profile. You type it with the number keys or on a wheel that doesn't show which digit you chose. A recovery code or `rusttv launcher pin-reset` helps when it is forgotten.
- **Time for the kids:** a daily limit and allowed hours for each day of the week, and signs on the screen 5 minutes, 1 minute and 15 seconds before the end.
- **"Ask for more":** an adult gets a letter with links that add time or refuse. The PIN adds time on the TV, too.
- **A lock** from the settings page, now or in 5 minutes.
- **Other apps follow the profile:** Kodi changes to its own kids' profile, and SmartTube can open in place of YouTube.
- **For home automations:** `GET /kids` on the TV says whether the kids' profile is in use.

### Settings in a browser ([PROFILES.md § 8](PROFILES.md#8-the-tvs-name-https-and-settings-in-a-browser))

- **A page on the TV** for all of this, from a phone or a computer. You sign in with the adult PIN. HTTPS uses a certificate from your own home certificate authority.
- **While the TV is off** the same page can work on a home server, and the TV takes the changes when it is on again ([NAS_PAGE.md](NAS_PAGE.md)). The service for the server is not in this repository; the document says what it must do.
- **Settings of other apps:** an app can bring a form in its APK and gets a tab on the page ([APPS.md](APPS.md)). LocalTube TV, the owner's own build of SmartTube, has a tab with rules for each profile ([LOCALTUBE_TV.md](LOCALTUBE_TV.md)).

### Screensaver and Home

- **A photo screensaver** with the clock, the date and the weather. The photos come from the Chromecast Ambient list or from your own lists. The settings page or `rusttv screensaver set` chooses it, and `rusttv screensaver restore` puts the one before back ([SCREENSAVER.md](SCREENSAVER.md)).
- **Backgrounds for Home:** colours, gradients and photos, with a different one for the kids ([WALLPAPER.md](WALLPAPER.md)).
- **The clock** is on every Home and on the profile choice, and it stays when the tiles scroll.

### For Ukraine

- **The air alarm** from your own Gotify server or directly from the Ukraine Alarm service with an API key. A red alarm from Gotify shows a red rocket over any app ([ALARM.md](ALARM.md)).
- **The weather** from meteo.gov.ua, without an account. Home Assistant can give it instead ([SCREENSAVER.md § 3a](SCREENSAVER.md#3a-the-weather-from-meteogovua)).
- **A dashboard app** with the date, the weather, the alarm, the power and the year on one screen, in Ukrainian only ([DASHBOARD.md](DASHBOARD.md)).

### Good to know

- **Build it yourself:** there are no release files here. `android/build.sh` builds the launcher and the dashboard. The guides and the update checks still point to upstream's releases, which do not have these changes.
- **Tests:** the owner's TV is a Philips Google TV TA5, with a new [compatibility profile](compat/devices/tpv-ph1m-ww-9972-20.toml). Many parts were checked only on a computer or in the Android emulator; each document and [CHANGELOG.md](CHANGELOG.md) say what was tested.
- **Over other apps** the signs before the end and the rocket need the RustTV Pointer accessibility service, which you turn on once on the TV. SmartTube on the remote's YouTube key needs it, too.
- **Languages:** the new texts are in English and Ukrainian only.
- **New addresses on the internet:** `www.meteo.gov.ua` and `get.geojs.io` (the weather, and the city of the TV's address), `raw.githubusercontent.com` and `*.googleusercontent.com` (Ambient photos), `api.ukrainealarm.com` (the alarm without Gotify), and the mail server that you set up. Only the parts that use them connect to them.
- **Addresses under `example.lan`** are examples: use the names of your own home network.

## What it is

| Component | What it does | Runs on |
|---|---|---|
| `rusttv` CLI | Inspect devices, run benchmarks, install the launcher and make it your Home screen, disable telemetry and ads packages, reduce animations, sync and restore the TV's history, update RustTV: every change planned, approved and reversible | Your computer (macOS, Linux) |
| RustTV Launcher | Minimal, fast home screen built with Rust + Slint: app row, D-pad navigation, move and hide apps, Settings with a history of changes approved on the TV, English and 20 other languages | The TV (Android 8+), or (experimental) a Linux box in a Wayland compositor |
| RustTV MCP | The CLI's capabilities as structured tools for AI agents | Your computer |
| Compatibility data | Community-maintained, versioned device profiles | This repo |

## RustTV on Linux

With the `linux` feature, the launcher is the home screen of a Linux TV box: run `rusttv-launcher-linux` full screen as the first program of a Wayland session (labwc, cage or another wlroots compositor). It is experimental and developed on one ARM projector running Debian.

- **Apps:** every `Type=Application` desktop entry (system packages and Flatpaks), with icons from the icon themes. Apps start as child processes and cover the home screen; when one ends, Home is back. At most `max_apps` run at once and background apps close when memory runs low (`~/.config/rusttv/linux.toml`; freezing background apps, `freeze_background`, is off unless turned on).
- **Every input:** remote (IR or Bluetooth), mouse and air mouse (hover focuses, click is OK, the wheel scrolls), trackpad, keyboard, and game controllers over USB or Bluetooth (D-pad and left stick are the arrows, A is OK, B is Back, Guide is Home). While an app is in front, games and Kodi keep the pad and only Home is taken; an app that reads no controller still gets the arrows, OK and Back, and so do the on-screen keyboard and the overlays.
- **On-screen keyboard** for text fields in any app (`input-method-unstable-v2`); typing on a real keyboard, or a phone's, passes straight through.
- **Top-right menu:** Search, Modify (move and hide tiles), Settings, a RustTV panel (About, RustTV Remote, History), and quick panels for what the device has: Audio, Network, KDE Connect, Power.
- **Device settings** through the system's own tools, each only where it is installed: `wpctl` (PipeWire) for audio, `nmcli` (NetworkManager) for Wi-Fi and Ethernet, `bluetoothctl` for Bluetooth, `systemctl` to restart or power off. About shows facts from `/etc/os-release`, `/proc` and `/sys`.
- **Over apps:** holding Home opens a panel at the right edge (app size, volume, close the app) and the volume keys show a volume bar, both as layer-shell overlays.
- **Phone as remote:** `rusttv-portal`, a remote desktop portal backend for compositors without one, gives remote input only to KDE Connect (the phone as touchpad and keyboard) and refuses every other app.
- **Updates** are the package manager's job: the launcher's updater does nothing on Linux.

Build and run (on the Linux machine):

```bash
cargo build --release -p rusttv-launcher --features linux --bin rusttv-launcher-linux --bin rusttv-portal
```

Bind the remote's keys in the compositor: Home to `rusttv-launcher-linux --home` (plus raising the window titled `RustTV`), held Home (`XF86Launch1`) to `--app-menu`, Power to `--power`, and the volume keys to `--volume up|down|mute`. Tile order, hidden apps and history live in `$XDG_STATE_HOME/rusttv` (default `~/.local/state/rusttv`); `RUSTTV_LANG=<tag>` overrides the language. Details: [`src/bin/linux.rs`](crates/rusttv-launcher/src/bin/linux.rs) (the binary, its flags and `linux.toml`) and [`src/linux.rs`](crates/rusttv-launcher/src/linux.rs) (apps, input, device settings, the portal).

## Principles

- **Rootless.** No root, no bootloader unlocking, no firmware flashing, no system-partition changes.
- **Safety first.** The stock launcher is never uninstalled, and only disabled if you opt in to making RustTV your Home screen (with one-command restore). Every change is planned, shown as a dry run, approved by a human, recorded, and reversible where possible. See [SECURITY.md](SECURITY.md).
- **Measured, not claimed.** No "X% faster" without reproducible data. See [BENCHMARK_PLAN.md](BENCHMARK_PLAN.md).
- **Local-first, no telemetry.** Nothing leaves your machine unless you export it yourself.
- **Agent-native, LLM-independent.** Everything is scriptable with stable `--json` output; no AI model is needed for normal use.

## Documentation

| Doc | Contents |
|---|---|
| [GETTING_STARTED.md](GETTING_STARTED.md) | Install, connect, use, update and remove RustTV (release files or a build from source); notes for AI agents |
| [PROJECT_VISION.md](PROJECT_VISION.md) | Mission, scope, product decisions, non-goals |
| [CLI.md](CLI.md) | Commands, `--json` output contract, exit and error codes |
| [MCP.md](MCP.md) | MCP server for AI agents: tools, results, setup |
| [ARCHITECTURE.md](ARCHITECTURE.md) | Repo layout, crates, Android bridge, decision log |
| [SECURITY.md](SECURITY.md) | Safety rules, risk classes, recovery, vulnerability reporting |
| [BENCHMARK_PLAN.md](BENCHMARK_PLAN.md) | How performance is measured and reported |
| [RESEARCH.md](RESEARCH.md) | Prior art and technology evaluation |
| [RISKS.md](RISKS.md) | Risks and open technical questions |
| [ROADMAP.md](ROADMAP.md) | Phases, milestones, success criteria |
| [RELEASE.md](RELEASE.md) | Versioning, APK signing, release checklist |
| [CHANGELOG.md](CHANGELOG.md) | Changes per release |
| [CLAUDE.md](CLAUDE.md) | Rules for AI coding agents working on this repo |

## Development

Installing and using RustTV: [GETTING_STARTED.md](GETTING_STARTED.md). For working on the code:

Requirements: [Rust via rustup](https://rustup.rs) (the pinned toolchain in `rust-toolchain.toml` installs automatically) and Android platform-tools (`adb`) for the device commands.

```bash
cargo run -p rusttv-cli -- device list                 # devices known to adb
cargo run -p rusttv-cli -- device connect 192.168.1.20 # connect over Wi-Fi (port 5555 by default)
cargo run -p rusttv-cli -- device inspect               # model, Android version, CPU, memory, storage (read-only)
cargo run -p rusttv-cli -- apps list                    # installed packages: system/third-party, enabled/disabled
cargo run -p rusttv-cli -- performance snapshot         # CPU, memory, launcher memory, biggest processes
cargo run -p rusttv-cli -- compat profile               # compatibility profile for compat/devices/
cargo run -p rusttv-cli -- launcher status              # which launcher the Home button opens, and why
cargo run -p rusttv-cli -- performance benchmark --app <package/.Activity> --app <other> --json > results.json
cargo run -p rusttv-cli -- device list --json          # machine-readable output
```

Launcher, without a TV (desktop dev mode with made-up apps; arrows move, Return is OK, hold it for a tile menu to move or hide it, Escape is Back):

```bash
cargo run -p rusttv-launcher --features test-util --bin rusttv-launcher-desktop
```

Launcher APKs (arm64-v8a, armeabi-v7a, x86_64): `android/build.sh`. Needs the Android SDK (platform 34), NDK 30, JDK 17, `cargo install cargo-ndk` and `cargo install cargo-about --version 0.9.2 --locked --features cli` (for the third-party notices packed into the APK).

To connect over the network, first enable Developer options and network/wireless debugging on the TV. The first connection shows a prompt on the TV asking you to allow this computer. If `adb` is not on your `PATH`, set `RUSTTV_ADB=/path/to/adb`.

Before sending a change, run the same checks as CI:

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace
cargo deny check   # cargo install --locked cargo-deny
```

## Contributing

The project is at an early stage. The most useful contributions right now are feedback on the design docs (open an issue) and a compatibility profile for your TV (see [compat/README.md](compat/README.md)). Please report security issues privately via GitHub Security Advisories, not public issues.

## Contributors

[![Contributors](https://contrib.rocks/image?repo=damienmiheev/rusttv)](https://github.com/damienmiheev/rusttv/graphs/contributors)

## Acknowledgements

- [CleanYourTV / tv-vibehack](https://github.com/Gathin23/tv-vibehack) (MIT) — inspiration for the safety and recovery design and the launcher's hero backdrop.
- [material-color-utilities](https://github.com/material-foundation/material-color-utilities) via the Rust port [material-colors](https://crates.io/crates/material-colors) — backdrop colour extraction.
- [Slint](https://slint.dev) — UI toolkit for the launcher.

## License

Dual-licensed under either of [Apache License 2.0](LICENSE-APACHE) or [MIT](LICENSE-MIT), at your option.

RustTV is an independent project. It is not affiliated with or endorsed by the Rust Foundation, the Rust Project or Google. Rust is a trademark of the Rust Foundation; Android TV and Google TV are trademarks of Google LLC.
