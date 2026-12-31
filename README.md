<div align="center">

# Authenticator

**Two-factor codes on Linux, macOS and Windows, working on the same data as
[GNOME Authenticator](https://gitlab.gnome.org/World/Authenticator).**

[![Latest release](https://img.shields.io/github/v/release/altafino/authenticator)](https://github.com/altafino/authenticator/releases/latest)
[![CI](https://github.com/altafino/authenticator/actions/workflows/ci.yml/badge.svg?branch=dev)](https://github.com/altafino/authenticator/actions/workflows/ci.yml)
[![License: GPL-3.0-or-later](https://img.shields.io/badge/license-GPL--3.0--or--later-blue)](LICENSE)

<img src="docs/screenshots/list.png" alt="Account list with a pinned account, provider groups and live codes" width="320">
&nbsp;
<img src="docs/screenshots/details.png" alt="Account details with icon options" width="320">

</div>

A Tauri 2 port of GNOME Authenticator 4.6.2. It opens the same `authenticator.db`, stores secrets the same way, and
reads every backup format the GNOME app reads, so you can use both apps on one set of accounts, or take your accounts
to macOS and Windows.

## Features

- **Codes**: TOTP, HOTP and Steam, with SHA-1/256/512, grouped by provider, with a countdown ring showing the seconds
  left. Click a code to copy it, right-click for a copy menu, or select it and press <kbd>Ctrl</kbd>+<kbd>C</kbd>.
- **Pin and reorder**: pin accounts to the top, and drag accounts or whole groups into the order you want.
- **Add accounts** by hand, from an `otpauth://` link, a QR image, a screenshot (Linux), the camera, or a Google
  Authenticator migration QR.
- **Custom icons**: pick an image for one account, or for every account of a provider (the GNOME app shows the
  provider image too). Website icons are fetched automatically.
- **Import** Aegis, andOTP, Bitwarden, FreeOTP, FreeOTP+, Google Authenticator, legacy Authenticator, RaivoOTP,
  Yandex and `otpauth://` lists. **Export** Aegis (plain or encrypted), andOTP and `otpauth://` lists.
- **Privacy**: optional password lock, auto-lock when idle, secrets kept in the system keyring.
- **Themes**: light, dark, or follow the system.

## Install

Download from the [latest release](https://github.com/altafino/authenticator/releases/latest):

| System | File | Notes |
|---|---|---|
| Linux, any | `.AppImage` | `chmod +x` it and run |
| Linux, any | `.flatpak` | `flatpak install --user com.altafino.authenticator.flatpak` |
| Debian, Ubuntu | `.deb` | `sudo apt install ./Authenticator_*_amd64.deb` |
| Fedora, openSUSE | `.rpm` | `sudo dnf install ./Authenticator-*.rpm` |
| macOS (Intel + Apple silicon) | `.dmg` | Not signed: the first time, right-click the app → **Open** |
| Windows | `.msi` | Not signed: SmartScreen may warn → **More info** → **Run anyway** |

**Arch / Manjaro**: build the native package from this repo:

```sh
git clone https://github.com/altafino/authenticator && cd authenticator/packaging/arch
makepkg -si                              # builds the latest tagged version and installs it
sudo pacman -R altafino-authenticator    # uninstall (your accounts and secrets stay)
```

## Using it with GNOME Authenticator

On first start you choose a database: GNOME Authenticator's (when its Flatpak is installed), one at the default
location, or any other file.

- **Bringing your secrets**: on Linux with gnome-keyring the app can **adopt** the GNOME Flatpak's secrets directly.
  Otherwise export a backup from GNOME Authenticator and import it here; accounts already in the database are
  matched, not duplicated.
- **Both apps on one database**: time-based accounts work in both. **Counter-based (HOTP) accounts drift** if both
  apps generate codes, so use one app for those.
- **Safety**: the database schema is never changed, and the file is backed up once (`authenticator.db.bak-<time>`)
  before this app first writes to it.
- **What stays in this app only**: pins, the custom order and per-account icons live in this app's settings. The
  GNOME app keeps its own A–Z list.

### Keyboard shortcuts

| Keys | Action |
|---|---|
| <kbd>Ctrl</kbd>+<kbd>F</kbd> | Search |
| <kbd>Ctrl</kbd>+<kbd>N</kbd> | Add account |
| <kbd>Ctrl</kbd>+<kbd>C</kbd> | Copy the selected code, or the focused account's code |
| <kbd>Ctrl</kbd>+<kbd>D</kbd> | Pin or unpin the focused account |
| <kbd>Alt</kbd>+<kbd>↑</kbd> / <kbd>↓</kbd> | Move the focused account or group |
| <kbd>Ctrl</kbd>+<kbd>L</kbd> | Lock |
| <kbd>Ctrl</kbd>+<kbd>P</kbd> | Providers |
| <kbd>Ctrl</kbd>+<kbd>,</kbd> | Preferences |
| <kbd>Ctrl</kbd>+<kbd>Q</kbd> / <kbd>Ctrl</kbd>+<kbd>W</kbd> | Close |

On macOS use <kbd>Cmd</kbd> instead of <kbd>Ctrl</kbd>.

### Not yet ported

GNOME Shell search provider, remembering the window size, and translations (the app is English only). See
[`docs/parity.md`](docs/parity.md) for the full feature comparison.

## Contributing

Issues and pull requests are welcome. Work happens on the **`dev`** branch; `main` follows releases.

### Set up

You need Rust (stable), Node.js with pnpm, and the
[Tauri prerequisites](https://v2.tauri.app/start/prerequisites/) for your system.

```sh
git clone https://github.com/altafino/authenticator && cd authenticator
make doctor      # checks every tool you need and says how to install what's missing
make setup       # installs the UI dependencies
make dev-safe    # runs the app with a throw-away secret store and data folder
```

Run `make` on its own to list every command.

### Everyday commands

| Command | What it does |
|---|---|
| `make dev-safe` | Run with hot reload and throw-away data. Use this instead of `make dev` unless you mean to touch your real data |
| `make test` | All Rust tests. `make test DB=<copy of a GNOME db>` also runs the DB tests against it |
| `make check` | Type-check the UI (svelte-check) and lint the Rust code (clippy) |
| `make e2e` | End-to-end tests driving the real app through WebKitWebDriver (Linux; needs `webkit2gtk-driver`, `oathtool` and `xclip`) |
| `make fmt` | Format the Rust code |
| `make install` | Build the current commit as a pacman package and install it (Arch/Manjaro) |

The E2E tests use temporary folders and an in-memory secret store, so they never touch your accounts. Close
Authenticator before running them.

### Project layout

| Path | Contents |
|---|---|
| `crates/core` | Database, OTP, secret store, import/export. No UI, well tested |
| `crates/favicon` | Favicon fetching and the icon cache, ported from upstream |
| `crates/spike` | Probes used to verify compatibility with a real GNOME setup (Linux, run on copies only) |
| `src-tauri` | The Tauri shell: commands that connect the UI to `core`, settings, pins and ordering |
| `ui` | Svelte 5 + Vite + TypeScript front end |
| `tests/e2e` | End-to-end tests |
| `packaging` | Arch PKGBUILD, Flatpak manifest, desktop entry and metadata |
| `docs` | Parity audit, upstream notes, design plans |
| `DESIGN.md` | Colours, spacing and component rules for the UI |

### Rules that keep users' data safe

This app shares a database with GNOME Authenticator, so a few rules are not negotiable:

- **Never change the database schema** or add migrations. Anything this app needs beyond GNOME's data goes in its own
  `settings.json`.
- Rows the app writes must match what upstream would write. When porting behaviour, cite the upstream file in a
  comment and list it in `NOTICE`.
- Test against **copies** of a real database, never the original. `make dev-safe` and the E2E harness do this for you.
- Never commit secrets or real account data. Test fixtures come from upstream's test data.

### Releasing (maintainers)

1. Add the release notes under a new heading in [`RELEASE.md`](RELEASE.md).
2. `make release VERSION=x.y.z` bumps every version file, tags it and pushes. GitHub then builds all installers into a
   draft release.
3. Follow the build with `make release-watch`. Rebuild one platform with `make release-rebuild TAG=vx.y.z PLATFORM=linux`.
4. Publish with `make publish`.

## License

[GPL-3.0-or-later](LICENSE). This is a derivative work of
[GNOME Authenticator](https://gitlab.gnome.org/World/Authenticator) by Bilal Elmoussaoui and contributors; see
[`NOTICE`](NOTICE).
