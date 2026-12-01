# Upstream behaviour this port mirrors (read from source, GNOME Authenticator 4.6.2 / master c1939280)

| Topic | Upstream source | What it does | Our implementation |
|---|---|---|---|
| DB location | `src/models/database.rs` | `glib::user_data_dir()/authenticator/authenticator.db`; runs diesel `run_pending_migrations` on every start | `db::default_path`, `db::flatpak_path`; we **never** run migrations on an existing DB |
| Schema | `migrations/*/up.sql`, `src/schema.rs` | 7 migrations; no foreign keys; `providers` seeded with ~1147 rows | migrations embedded verbatim, only used by `Db::create` for a brand-new file |
| method/algorithm text | `src/models/algorithm.rs` | `FromStr` lowercases; `Display` writes `totp/hotp/steam`, `sha1/sha256/sha512`. Seed data has `TOTP`/`SHA1`, so the DB mixes cases | same |
| Provider match on add/restore | `src/models/providers.rs::find_or_create` | **by exact name only**; existing provider gets period/digits/counter/algorithm/method patched in place (`is_backup_restore`: website/help/image untouched) | `Db::find_or_create_provider` (no custom-provider row, unlike the brief's suggestion) |
| Provider update | `src/models/provider.rs::update` | no-op when nothing changed | `Db::update_provider` |
| Account create | `src/models/account.rs::create` | store secret first → token_id, label `"{provider} - {name}"`; counter = given or provider.default_counter | `Db::create_account` + `SecretStore::store_token` |
| HOTP | `account.rs::increment_counter`, `copy_otp` | counter +1 after copy | `Db::increment_counter` (single UPDATE) |
| Missing secret | `account.rs::load` | logs and **skips** the account | UI shows such rows as "secret missing" instead of hiding them |
| Keyring layout | `src/models/keyring.rs` | `{application, type=token, token_id}`, secret = `hex(base32 string)`; token_id = `rust-argon2` `hash_encoded` with 64-byte salt, default config | `secrets::SecretStore` (same crate, same config) |
| Lock password | `keyring.rs::set_password/is_current_password` | `{application, type=password}`, argon2 PHC | same |
| Restore dedupe | `src/backup/mod.rs::RestorableItem::restore` | skip if the exact secret string exists in the keyring | same, plus **adopt**: re-attach a secret to an existing row whose token_id is its argon2 hash |
| Export formats | `src/backup/{aegis,andotp,freeotp}.rs` (`Backupable`) | Aegis (plain/encrypted), andOTP (plain), "Authenticator" (`otpauth://` list) | `backup::export` |
| Import formats | `src/backup/*.rs` (`Restorable`) | aegis, andotp (plain+enc), bitwarden, freeotp (otpauth list), freeotp_json, google (QR migration), legacy, raivootp (zip), yandex | all ported, upstream fixture tests pass |
| OTP | `src/models/otp.rs` | RFC 4226/6238, Steam alphabet, grouping in 3s | `otp.rs`, upstream vectors copied verbatim |
| Favicons | `favicon-scrapper/`, `src/models/provider.rs` | cached under `$XDG_CACHE_HOME/authenticator/favicons/`, `image_uri` set on the provider row | see `src-tauri` favicon module |
