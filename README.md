# Authenticator (altafino)

A cross-platform (Linux, macOS, Windows) Tauri port of [GNOME Authenticator](https://gitlab.gnome.org/World/Authenticator)
that is **data-compatible** with it:

- It reads and writes the same `authenticator.db`. Same schema, never migrated, and the rows it writes match upstream's
  writes exactly. It can point at the Flathub app's DB.
- It stores secrets with upstream's keyring layout (Secret Service / portal on Linux, Keychain, Windows Credential
  Manager).
- It imports every format upstream supports, and exports Aegis (plain or encrypted), andOTP and otpauth lists.
- On Linux with gnome-keyring it can **adopt** the GNOME flatpak's secrets directly (see `docs/tier2.md`).

## Layout
- `crates/core`: DB, OTP, secret store, import/export. No UI; tested.
- `crates/favicon`: favicon scraper and cache, ported from upstream.
- `crates/spike`: M0 probes (`db_probe`, `keyring_probe`, `real_roundtrip`). Linux only, and run on copies.
- `src-tauri`: the Tauri 2 shell (commands → core).
- `ui`: the Svelte 5 + Vite + TypeScript front end.
- `packaging/flatpak`: the Flatpak manifest (`com.altafino.authenticator`).

## Quick start
Run `make` to see every command, grouped and explained. The common ones:
```sh
make doctor                  # check the tools you need
make install                 # build the current code and install it as a pacman package (Arch/Manjaro)
make dev-safe                # run with a throw-away secret store (never touches real data)
make release VERSION=0.2.0   # bump, tag, push → GitHub builds all installers into a draft release
make release-status          # what's built so far · make download · make publish
```

## Develop
```sh
pnpm --dir ui install
cargo tauri dev            # from src-tauri/ or the repo root
cargo test --workspace     # AUTHENTICATOR_TEST_DB=<copy of a GNOME DB> also runs DB tests on it
```
`AUTHENTICATOR_SECRET_BACKEND=memory` uses an in-memory secret store, for tests and automation only.

## Using it next to GNOME Authenticator
Time-based accounts work in both apps on one DB. **HOTP counters drift if both apps generate codes**, so keep one
app as the primary for counter-based accounts. The DB is backed up once (`authenticator.db.bak-<ts>`) before this
app first writes to it.

## License
GPL-3.0-or-later. This is a derivative work of GNOME Authenticator; see `NOTICE`.

## Install

**Arch / Manjaro (native package)**: from `packaging/arch/`:
```sh
makepkg -si          # builds the v<pkgver> tag from GitHub (SSH) and installs it with pacman
sudo pacman -R altafino-authenticator   # uninstall
```

**Other systems**: download the AppImage, `.deb`, `.rpm`, MSI, dmg or flatpak from the GitHub release
(the release workflow builds them when a `v*` tag is pushed).
