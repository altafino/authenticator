# Parity audit: GNOME Authenticator 4.6.2 → altafino/authenticator 0.1.0

Upstream reference: gitlab.gnome.org/World/Authenticator @ c1939280 (version 4.6.2).
"Verified" means a test I ran covers it or I observed it in the real app through the WebDriver E2E run.

| Upstream feature (source) | Status | Notes / evidence |
|---|---|---|
| TOTP / HOTP / Steam codes, SHA1/256/512, digit grouping (`models/otp.rs`) | ✅ verified | upstream vectors copied verbatim; `oathtool` cross-check; E2E |
| Shared SQLite DB, same schema, no new migrations (`models/database.rs`, `migrations/`) | ✅ verified | `db_compat` tests on a fresh DB and a real-DB copy; fingerprint unchanged after writes |
| Keyring layout `{application,type,token_id}`, argon2 token ids (`models/keyring.rs`) | ✅ verified | unit tests; same `rust-argon2` config |
| Account list grouped by provider, live codes, progress ring | ✅ verified | E2E screenshot |
| Search (all terms must match account or provider) | ✅ verified | E2E |
| Copy code; HOTP increments counter after copy (`account.rs::copy_otp`) | ✅ | `hotp_advance` |
| Add account: manual, otpauth link, QR image, screenshot (portal), camera | ✅ | camera runs in the webview (getUserMedia) and decodes in Rust with rqrr. Screenshot is Linux-only (xdg portal); macOS/Windows get "Paste image" from the clipboard instead |
| Google Authenticator migration QR (`backup/google.rs`) | ✅ | a scanned or pasted `otpauth-migration://` imports every account |
| Account details: rename, move provider, set counter, QR + secret, delete (`accounts/details.rs`) | ✅ verified | E2E (QR shown) |
| Provider management: list, create, edit, delete-if-empty (`providers/*`) | ✅ | including a custom provider image (below) |
| `find_or_create` provider semantics (match by name, patch in place) | ✅ verified | `db_compat` |
| Favicons, same cache names, `image_uri` = name or `"invalid"`, reuses the flatpak's cache | ✅ | `authenticator-favicon` crate (ported); live fetch tested |
| Password lock, unlock on start, change/remove (`preferences/password_page.rs`) | ✅ verified | E2E (wrong password rejected) |
| Auto-lock on idle + timeout (gschema `auto-lock*`) | ✅ | idle timer in the UI → `lock` |
| Download favicons on/off | ✅ | metered-connection setting deferred (no portable API) |
| Dark mode / follow system | ✅ | |
| Backup restore: aegis (plain + encrypted), andotp (plain + encrypted), bitwarden, freeotp, freeotp_json, google, legacy, raivootp, yandex | ✅ verified | all upstream fixtures pass |
| Backup export: Aegis (plain + encrypted), andOTP, otpauth list | ✅ verified | round-trip tests; real data: 53/53 |
| Restore dedupe by secret (`backup/mod.rs`) | ✅ verified | plus **adopt**: re-attach to an existing row via argon2 verify (new) |
| Keyboard shortcuts Ctrl+N/F/L/P/,/Q/W | ✅ | |
| Keyring error dialog (`keyring_error_dialog.rs`) | ✅ | onboarding/preferences show the store error |
| GNOME Shell search provider (`models/search_provider.rs`, D-Bus) | ⏸ deferred | GNOME-only D-Bus service; out of scope for v1 per brief |
| Custom provider image upload (`providers/page.rs::set_image`) | ✅ verified | same layout: `{name}_32x32`/`_96x96` PNGs in the favicon cache (plus the flatpak's cache when present), name in `image_uri`; centre-cropped instead of stretched. E2E |
| Metered-connection favicon setting | ⏸ deferred | no cross-platform network-metered API in Tauri |
| Window size/maximized persistence (gschema) | ⏸ deferred | add `tauri-plugin-window-state` |
| Translations (`po/`) | ⏸ deferred | UI strings are English only |
| Mobile builds | ⏸ deferred | per brief |

## New beyond upstream
- **Per-account icons**: an account can have its own image, overriding its provider's. Stored only in this app
  (`<config>/account-icons/` plus the per-DB layout in settings.json), so GNOME Authenticator does not see it.
- **Adopt from the GNOME flatpak** (Linux, gnome-keyring portal): no export file needed. See `docs/tier2.md`.
- **Adopt on import**: importing the GNOME app's own export onto the shared DB attaches the secrets to the existing
  rows (argon2 match on `token_id`) instead of duplicating them.
- Rows whose secret is missing are shown as "secret missing". Upstream hides them.
