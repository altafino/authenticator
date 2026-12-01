# Tier 2 spike: adopting the GNOME flatpak's keyring

**Verdict: WORKS on this machine (GNOME + gnome-keyring), from a host process. No same-id flatpak is needed.**
Run on 2026-12-01 against *copies* of the DB and `default.keyring`. No secrets were printed.

## How the flatpak stores secrets
- GNOME Authenticator (Flathub) uses `oo7`. Inside the sandbox, `oo7::Keyring::new()` asks the
  `org.freedesktop.portal.Secret` portal for a per-app master secret. It then unlocks
  `~/.var/app/com.belmoussaoui.Authenticator/data/keyrings/default.keyring` with that secret
  (oo7-0.6.0 `src/keyring.rs`).
- With the **gnome-keyring** portal backend, that master secret is an ordinary item in the host login keyring:
  label `Application key for com.belmoussaoui.Authenticator`, attributes `{xdg:schema, app_id}`, 64 bytes.

## Probe (`crates/spike/src/bin/keyring_probe.rs`)
```
host items with app_id=com.belmoussaoui.Authenticator: 1
portal key: label="Application key for com.belmoussaoui.Authenticator" attribute keys=["xdg:schema", "app_id"] secret_len=64
file keyring items: 54 (54 decrypted OK)
DB accounts: 53, tokens found + argon2-verified: 53
VERDICT(b): WORKS — all secrets adoptable from host process
```
54 items = 53 tokens + 1 `type=password` item (the GNOME app has a lock password set).

## Consequences
- Ship an **"Adopt from GNOME Authenticator (flatpak)"** mode for Linux host builds (AppImage, native packages).
  It reads the portal key, opens a temporary copy of the file keyring, and stores each secret in our store
  under its **existing** `token_id`. The shared DB is not modified at all.
- Limits:
  - It needs gnome-keyring as the portal backend. KDE's kwallet portal stores the key differently and is untested.
  - It needs an unsandboxed app with Secret Service access. Our own flatpak build does not offer this mode.
- Hypothesis (a) (a throwaway same-id flatpak) was not run: (b) answers the question more cheaply and needs no
  `flatpak-builder`.
- Tier 1 (import from an export file) stays the portable, primary path. Tier 2 is an extra.
