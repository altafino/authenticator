# Release notes

## v0.4.1 (2026-12-31)

### Fixed
- **Empty paste after "Code copied" (Linux).** Copies were offered in three text formats, but only one of them could be
  pasted, so it depended on the program you pasted into. Codes, secrets, links and the About details now paste in all of
  them.
- **Copying on Wayland without X11**, which is how the Flatpak runs there: clicking a code could not copy at all.
- **Clicks that did nothing.** If the mouse moved slightly while clicking a code, the click was taken for a text
  selection and nothing was copied (since v0.4.0). Movement of up to 5 pixels now counts as a click.

## v0.4.0 (2026-12-22)

### Added
- **Codes can be selected.** Drag over a code, or double-click it, and copy it with the usual shortcut
  (Ctrl+C, Cmd+C on macOS). The clipboard gets the digits without the space shown in the middle.
- **Ctrl+C on an account.** With nothing selected, it copies the code of the focused account.
- **Right-click menu** with "Copy code" on every account and in Account Details. The Menu key and Shift+F10 open it too.

Clicking a code still copies it. For HOTP accounts, copying the whole code moves the counter on, whichever way it is
copied; selecting it does not. (The click at the start of a double-click still counts as a copy.)

## v0.3.0 (2026-12-21)

### Added
- **New About dialog.** Shows the app icon, version with commit and date, how the app was installed (AppImage,
  Flatpak, Arch package, `.deb`, `.rpm`, macOS, Windows), the system, database and secret store, and links to the
  release notes, source code and issue tracker. **Copy details** copies version, install type and system for bug
  reports (no file paths).
- **Check for updates** in About: asks GitHub for the latest release and says whether a newer version is out, with a
  link to its release page. It sends one anonymous request; nothing about you or your accounts is sent.

## v0.2.0 (2026-12-21)

### Added
- **Custom icons.** In Account Details, choose an image for *this account only* (kept in this app) or for *all
  accounts of the provider*. The provider image is saved the way GNOME Authenticator saves it, so the GNOME app shows
  it too. It can also be set in Providers → edit. PNG, JPEG, WebP, GIF, BMP and ICO are accepted; images are
  centre-cropped to a square. "Reset" goes back to the website's icon.

### Docs
- README rewritten: features, install table per system, and screenshots.

## v0.1.1 (2026-12-01)

### Fixed
- **Pin to Dash / dock (GNOME):** the Arch package and the Flatpak can now be pinned. Their desktop entry was missing
  `StartupWMClass`, so GNOME could not match the window (`altafino-authenticator`) to the app entry
  (`com.altafino.authenticator`) and showed it as an unknown window. The `.deb`, `.rpm` and AppImage were not affected.

### Build
- The release workflow pre-downloads Tauri's GStreamer asset plugin and checks its hash itself; Tauri's own download
  of it failed its hash check on CI and blocked the Linux packages.

## v0.1.0 (2026-12-01)

First release. A cross-platform (Linux, macOS, Windows) Tauri port of
[GNOME Authenticator](https://gitlab.gnome.org/World/Authenticator) 4.6.2 that works on the same data.

### Works with your GNOME Authenticator data
- Reads and writes the same `authenticator.db`: same schema, never migrated, rows written the way upstream writes
  them. It can point at the Flathub app's database.
- Stores secrets with upstream's keyring layout (Secret Service / portal on Linux, Keychain on macOS, Credential
  Manager on Windows).
- On Linux with gnome-keyring it can **adopt** the GNOME flatpak's secrets directly, no export file needed.
- The database is backed up once (`authenticator.db.bak-<timestamp>`) before the app first writes to it.

### Codes and accounts
- TOTP, HOTP and Steam codes with SHA1/256/512, grouped by provider, with a countdown ring that shows the seconds left.
- Click a code to copy it; HOTP counters advance after a copy.
- Search across accounts and providers.
- Add accounts by hand, from an `otpauth://` link, a QR image, a screenshot (Linux), the camera, or a Google
  Authenticator migration QR.
- Account details: rename, move to another provider, set the counter, show the setup QR, delete.
- Provider management and favicons (shares the GNOME app's favicon cache).

### Pin and reorder
- Pin accounts to a **Pinned** section at the top (pin button, Account Details, or Ctrl+D).
- Drag pinned accounts, accounts inside a group, and whole groups into the order you want, or use Alt+↑/↓.
- Order and pins are kept per database in this app's own settings; the shared database is never changed for this.
- Preferences → **Reset order to alphabetical** (pins are kept).

### Import and export
- Imports every format upstream supports: Aegis (plain and encrypted), andOTP (plain and encrypted), Bitwarden,
  FreeOTP, FreeOTP+ JSON, Google Authenticator, legacy Authenticator, RaivoOTP, Yandex, and `otpauth://` lists.
- Duplicates are skipped by secret.
- Exports Aegis (plain or encrypted), andOTP and `otpauth://` lists.

### Privacy and app
- Optional password lock, unlock on start, auto-lock when idle.
- Light, dark or follow-system theme.
- Opening the app a second time focuses the running window.
- **About** dialog with release, author and repository.

### Known limitations
- If both apps generate codes for the same **HOTP** account, their counters drift. Keep one app as the primary for
  counter-based accounts. Time-based accounts are fine in both.
- Not yet ported: GNOME Shell search provider, custom provider image upload, metered-connection setting, window size
  memory, translations (English only). See `docs/parity.md`.

### Downloads
AppImage, `.deb`, `.rpm` and Flatpak for Linux; `.dmg` (universal) for macOS; `.msi` for Windows. Arch/Manjaro users
can build `packaging/arch/PKGBUILD`. The macOS and Windows builds are not code-signed.
