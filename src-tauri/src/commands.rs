//! Tauri commands. Secrets stay in Rust except where the user explicitly asks
//! to see one (account details QR/secret) or to fill the add form from a QR.

use std::path::PathBuf;

use authenticator_core::{
    Algorithm, Method, OTP, OTPUri,
    backup::{self, ExportFormat, ImportItem, ImportOutcome, ImportResult, RestorableItem},
    db::{self, Db, ProviderPatch, ProviderRow},
};
use base64::Engine;
use serde::{Deserialize, Serialize};
use tauri::State;

use crate::{
    layout, qr,
    state::{AppState, CmdResult, err},
};

const B64: base64::engine::GeneralPurpose = base64::engine::general_purpose::STANDARD;

// ---------------------------------------------------------------- app / db

#[derive(Serialize)]
pub struct AppInfo {
    settings: crate::settings::Settings,
    db_path: Option<PathBuf>,
    db_error: Option<String>,
    db_read_only: bool,
    default_db_path: Option<PathBuf>,
    default_db_exists: bool,
    flatpak_db_path: Option<PathBuf>,
    flatpak_db_exists: bool,
    store_backend: Option<String>,
    store_error: Option<String>,
    has_password: bool,
    locked: bool,
    adopt_available: bool,
    platform: &'static str,
}

#[tauri::command]
pub fn app_info(state: State<'_, AppState>) -> CmdResult<AppInfo> {
    let s = state.0.lock().unwrap();
    let default = db::default_path();
    let flatpak = if cfg!(target_os = "linux") { db::flatpak_path() } else { None };
    // E10: the layout (pins, order, DB paths) is never sent before unlock or to Preferences.
    let mut settings = s.settings.clone();
    settings.layout.clear();
    Ok(AppInfo {
        settings,
        db_path: s.db.as_ref().map(|d| d.path().to_path_buf()),
        db_error: s.db_error.clone(),
        db_read_only: s.db.as_ref().is_some_and(|d| d.is_read_only()),
        default_db_exists: default.as_ref().is_some_and(|p| p.exists()),
        default_db_path: default,
        flatpak_db_exists: flatpak.as_ref().is_some_and(|p| p.exists()),
        flatpak_db_path: flatpak,
        store_backend: s.store.as_ref().map(|st| st.backend_name().to_string()),
        store_error: s.store_error.clone(),
        has_password: s.store.as_ref().is_some_and(|st| st.has_password().unwrap_or(false)),
        locked: s.locked,
        adopt_available: adopt_available(),
        platform: std::env::consts::OS,
    })
}

#[cfg(target_os = "linux")]
fn adopt_available() -> bool {
    authenticator_core::secrets::gnome_flatpak::available()
}
#[cfg(not(target_os = "linux"))]
fn adopt_available() -> bool {
    false
}

/// Select (and optionally create) the DB. Before the first write to an
/// existing file we keep a timestamped backup next to it.
#[tauri::command]
pub fn choose_db(state: State<'_, AppState>, path: String, create: bool) -> CmdResult<()> {
    let path = PathBuf::from(path);
    if create && !path.exists() {
        drop(Db::create(&path).map_err(err)?);
    } else {
        backup_once(&path).map_err(err)?;
        // Validate before switching.
        drop(Db::open(&path).map_err(err)?);
    }
    let mut s = state.0.lock().unwrap();
    s.update_settings(|st| {
        st.db_path = Some(path);
        Ok(())
    })
    .map_err(err)?;
    s.open_db();
    Ok(())
}

fn backup_once(path: &std::path::Path) -> anyhow::Result<()> {
    let marker = path.with_extension("db.altafino-backup-done");
    if path.exists() && !marker.exists() {
        let ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_secs();
        std::fs::copy(path, path.with_extension(format!("db.bak-{ts}")))?;
        std::fs::write(marker, ts.to_string())?;
    }
    Ok(())
}

#[tauri::command]
pub fn save_settings(state: State<'_, AppState>, settings: crate::settings::Settings) -> CmdResult<()> {
    let mut s = state.0.lock().unwrap();
    save_settings_inner(&mut s, settings).map_err(err)
}

/// The UI sends a whole Settings copy taken from `app_info`; keep the fields it
/// doesn't own: `db_path` (choose_db) and `layout` (layout commands, E3).
fn save_settings_inner(s: &mut crate::state::Inner, settings: crate::settings::Settings) -> anyhow::Result<()> {
    s.update_settings(|st| {
        let mut next = settings;
        next.db_path = st.db_path.take();
        next.layout = std::mem::take(&mut st.layout);
        *st = next;
        Ok(())
    })
}

// ---------------------------------------------------------------- lock

#[tauri::command]
pub fn unlock(state: State<'_, AppState>, password: String) -> CmdResult<bool> {
    let mut s = state.0.lock().unwrap();
    let ok = s.store().map_err(err)?.is_current_password(&password).map_err(err)?;
    if ok {
        s.locked = false;
    }
    Ok(ok)
}

#[tauri::command]
pub fn lock(state: State<'_, AppState>) -> CmdResult<()> {
    let mut s = state.0.lock().unwrap();
    if s.store.as_ref().is_some_and(|st| st.has_password().unwrap_or(false)) {
        s.lock();
    }
    Ok(())
}

/// Set or change the password (upstream: current password required when one exists).
#[tauri::command]
pub fn set_password(state: State<'_, AppState>, current: Option<String>, new: String) -> CmdResult<()> {
    let s = state.0.lock().unwrap();
    s.unlocked().map_err(err)?;
    let store = s.store().map_err(err)?;
    if store.has_password().map_err(err)?
        && !store.is_current_password(current.as_deref().unwrap_or("")).map_err(err)?
    {
        return Err("The current password is wrong".into());
    }
    if new.is_empty() {
        return Err("The new password is empty".into());
    }
    store.reset_password().map_err(err)?;
    store.set_password(&new).map_err(err)
}

#[tauri::command]
pub fn remove_password(state: State<'_, AppState>, current: String) -> CmdResult<()> {
    let s = state.0.lock().unwrap();
    let store = s.store().map_err(err)?;
    if !store.is_current_password(&current).map_err(err)? {
        return Err("The current password is wrong".into());
    }
    store.reset_password().map_err(err)
}

// ---------------------------------------------------------------- accounts

#[derive(Serialize, Clone)]
pub struct AccountView {
    id: i64,
    name: String,
    counter: u32,
    provider: ProviderRow,
    has_secret: bool,
    /// Custom per-account icon (this app only), or None to show the provider's.
    icon: Option<String>,
}

#[derive(Serialize)]
pub struct GroupView {
    provider: ProviderRow,
    accounts: Vec<AccountView>,
}

/// The account list, already ordered by the backend (eng decision E4).
#[derive(Serialize)]
pub struct AccountsView {
    /// Echoed back by the layout commands so a stale screen can't touch another DB (E8).
    db_path: String,
    /// Preferences enables "Reset order" from this (E10).
    can_reset_order: bool,
    pinned: Vec<AccountView>,
    groups: Vec<GroupView>,
}

fn layout_key(s: &crate::state::Inner) -> anyhow::Result<String> {
    Ok(s.db()?.path().to_string_lossy().into_owned())
}

fn layout_items(s: &crate::state::Inner) -> anyhow::Result<Vec<layout::Item>> {
    let db = s.db()?;
    let providers = db.providers()?;
    Ok(db
        .accounts()?
        .into_iter()
        .filter_map(|a| {
            let p = providers.iter().find(|p| p.id == a.provider_id)?;
            Some(layout::Item { id: a.id, name: a.name, provider_id: p.id, provider_name: p.name.clone() })
        })
        .collect())
}

#[tauri::command]
pub fn accounts(state: State<'_, AppState>) -> CmdResult<AccountsView> {
    let mut s = state.0.lock().unwrap();
    s.unlocked().map_err(err)?;
    let key = layout_key(&s).map_err(err)?;
    let (accounts, providers) = {
        let db = s.db().map_err(err)?;
        (db.accounts().map_err(err)?, db.providers().map_err(err)?)
    };
    let layout = s.settings.layout.get(&key).cloned().unwrap_or_default();
    let secrets = s.secrets().map_err(err)?;
    let mut items = Vec::new();
    let mut views = std::collections::HashMap::new();
    for a in accounts {
        let Some(provider) = providers.iter().find(|p| p.id == a.provider_id) else {
            continue;
        };
        items.push(layout::Item {
            id: a.id,
            name: a.name.clone(),
            provider_id: provider.id,
            provider_name: provider.name.clone(),
        });
        views.insert(
            a.id,
            AccountView {
                has_secret: secrets.contains_key(&a.token_id),
                icon: layout.icons.get(&a.id.to_string()).cloned(),
                id: a.id,
                name: a.name,
                counter: a.counter,
                provider: provider.clone(),
            },
        );
    }
    let sections = layout::build_sections(&layout, &items);
    let pick = |ids: &[i64]| ids.iter().filter_map(|id| views.get(id).cloned()).collect::<Vec<_>>();
    Ok(AccountsView {
        db_path: key,
        can_reset_order: layout.has_custom_order(),
        pinned: pick(&sections.pinned),
        groups: sections
            .groups
            .iter()
            .filter_map(|(pid, ids)| {
                Some(GroupView { provider: providers.iter().find(|p| p.id == *pid)?.clone(), accounts: pick(ids) })
            })
            .collect(),
    })
}

/// Apply a layout change for the DB the UI rendered. Rejects a stale `db_path`
/// (E8), requires unlock, and writes candidate-then-swap (E7).
fn change_layout(
    state: &State<'_, AppState>,
    db_path: &str,
    f: impl FnOnce(&mut layout::DbLayout, &[layout::Item]) -> Result<(), String>,
) -> CmdResult<()> {
    let mut s = state.0.lock().unwrap();
    change_layout_inner(&mut s, db_path, f)
}

fn change_layout_inner(
    s: &mut crate::state::Inner,
    db_path: &str,
    f: impl FnOnce(&mut layout::DbLayout, &[layout::Item]) -> Result<(), String>,
) -> CmdResult<()> {
    s.unlocked().map_err(err)?;
    let key = layout_key(s).map_err(err)?;
    if key != db_path {
        return Err("The database changed. Reload the list.".into());
    }
    let items = layout_items(s).map_err(err)?;
    s.update_settings(|st| {
        let mut l = st.layout.get(&key).cloned().unwrap_or_default();
        f(&mut l, &items).map_err(anyhow::Error::msg)?;
        if l.is_empty() {
            st.layout.remove(&key);
        } else {
            st.layout.insert(key.clone(), l);
        }
        Ok(())
    })
    .map_err(err)
}

#[tauri::command]
pub fn set_pinned(state: State<'_, AppState>, db_path: String, id: i64, pinned: bool) -> CmdResult<()> {
    change_layout(&state, &db_path, |l, items| layout::set_pinned(l, items, id, pinned))
}

#[tauri::command]
pub fn set_order(state: State<'_, AppState>, db_path: String, section: layout::Section, ids: Vec<i64>) -> CmdResult<()> {
    change_layout(&state, &db_path, |l, items| layout::set_order(l, items, section, &ids))
}

#[tauri::command]
pub fn reset_order(state: State<'_, AppState>, db_path: String) -> CmdResult<()> {
    change_layout(&state, &db_path, |l, items| {
        layout::reset_order(l, items);
        Ok(())
    })
}

#[derive(Serialize)]
pub struct Code {
    id: i64,
    code: Option<String>,
    /// TOTP/Steam: unix seconds at which this code expires.
    valid_until: Option<u64>,
    period: u32,
    error: Option<String>,
}

fn code_for(secret: &str, p: &ProviderRow, counter: u32, now: u64) -> anyhow::Result<(String, Option<u64>)> {
    Ok(match p.method {
        Method::TOTP => {
            let otp = OTP::from_str(secret, p.algorithm, p.digits)?;
            let period = p.period.max(1);
            let c = OTP::time_based_counter_at(now, period);
            (otp.hotp_formatted(c)?, Some((c + 1) * period as u64))
        }
        Method::Steam => {
            let otp = OTP::from_str_steam(secret)?;
            let period = OTP::STEAM_DEFAULT_PERIOD;
            let c = OTP::time_based_counter_at(now, period);
            (otp.steam(Some(c))?, Some((c + 1) * period as u64))
        }
        Method::HOTP => {
            let otp = OTP::from_str(secret, p.algorithm, p.digits)?;
            (otp.hotp_formatted(counter as u64)?, None)
        }
    })
}

#[tauri::command]
pub fn codes(state: State<'_, AppState>) -> CmdResult<Vec<Code>> {
    let mut s = state.0.lock().unwrap();
    s.unlocked().map_err(err)?;
    let (accounts, providers) = {
        let db = s.db().map_err(err)?;
        (db.accounts().map_err(err)?, db.providers().map_err(err)?)
    };
    let secrets = s.secrets().map_err(err)?;
    let now = OTP::now();
    Ok(accounts
        .iter()
        .filter_map(|a| {
            let p = providers.iter().find(|p| p.id == a.provider_id)?;
            let period = if p.method == Method::Steam { OTP::STEAM_DEFAULT_PERIOD } else { p.period };
            Some(match secrets.get(&a.token_id) {
                None => Code { id: a.id, code: None, valid_until: None, period, error: Some("secret missing".into()) },
                Some(sec) => match code_for(sec, p, a.counter, now) {
                    Ok((code, valid_until)) => Code { id: a.id, code: Some(code), valid_until, period, error: None },
                    Err(e) => Code { id: a.id, code: None, valid_until: None, period, error: Some(err(e)) },
                },
            })
        })
        .collect())
}

/// Upstream copies the HOTP code, then increments the counter.
#[tauri::command]
pub fn hotp_advance(state: State<'_, AppState>, id: i64) -> CmdResult<u32> {
    let s = state.0.lock().unwrap();
    s.unlocked().map_err(err)?;
    s.db().map_err(err)?.increment_counter(id).map_err(err)
}

#[derive(Deserialize)]
pub struct NewAccount {
    issuer: String,
    name: String,
    secret: String,
    method: Method,
    algorithm: Algorithm,
    digits: Option<u32>,
    period: Option<u32>,
    counter: Option<u32>,
    website: Option<String>,
}

/// Upstream add flow: provider via find_or_create (by name), validate base32,
/// store secret, create account.
#[tauri::command]
pub fn add_account(state: State<'_, AppState>, account: NewAccount) -> CmdResult<i64> {
    let mut s = state.0.lock().unwrap();
    s.unlocked().map_err(err)?;
    let token = account.secret.trim().replace(' ', "");
    let token = token.trim_end_matches('=').to_string();
    if !OTP::is_valid(&token) {
        return Err("Invalid Token: not a valid Base32 secret".into());
    }
    if account.issuer.trim().is_empty() {
        return Err("Provider is required".into());
    }
    let store = s.store().map_err(err)?;
    let id = {
        let db = s.db().map_err(err)?;
        let provider = db
            .find_or_create_provider(
                account.issuer.trim(),
                account.period,
                account.method,
                account.website.filter(|w| !w.is_empty()),
                account.algorithm,
                account.digits,
                account.counter,
                None,
                None,
            )
            .map_err(err)?;
        let label = format!("{} - {}", provider.name, account.name);
        let token_id = store.store_token(&label, &token).map_err(err)?;
        match db.create_account(&account.name, &token_id, account.counter, &provider) {
            Ok(a) => a.id,
            Err(e) => {
                let _ = store.remove_token(&token_id);
                return Err(err(e));
            }
        }
    };
    s.invalidate();
    Ok(id)
}

#[derive(Deserialize)]
pub struct AccountEdit {
    id: i64,
    name: String,
    /// Move to another provider (by name; created with defaults if new).
    provider_name: String,
    counter: Option<u32>,
}

/// Upstream details page: rename, move provider, set HOTP counter.
#[tauri::command]
pub fn update_account(state: State<'_, AppState>, edit: AccountEdit) -> CmdResult<()> {
    let s = state.0.lock().unwrap();
    s.unlocked().map_err(err)?;
    let db = s.db().map_err(err)?;
    let current = db.account(edit.id).map_err(err)?.ok_or("account not found")?;
    if edit.name.trim().is_empty() {
        return Err("Name is required".into());
    }
    if edit.name != current.name {
        db.rename_account(edit.id, edit.name.trim()).map_err(err)?;
    }
    let cur_provider = db.provider(current.provider_id).map_err(err)?.ok_or("provider not found")?;
    if edit.provider_name.trim() != cur_provider.name {
        let target = match db.find_provider_by_name(edit.provider_name.trim()).map_err(err)? {
            Some(p) => p,
            None => db
                .create_provider(
                    edit.provider_name.trim(),
                    cur_provider.period,
                    cur_provider.algorithm,
                    None,
                    cur_provider.method,
                    cur_provider.digits,
                    cur_provider.default_counter,
                    None,
                    None,
                )
                .map_err(err)?,
        };
        db.set_account_provider(edit.id, target.id).map_err(err)?;
    }
    if let Some(c) = edit.counter {
        if c != current.counter {
            db.set_counter(edit.id, c).map_err(err)?;
        }
    }
    Ok(())
}

#[tauri::command]
pub fn delete_account(state: State<'_, AppState>, id: i64) -> CmdResult<()> {
    let mut s = state.0.lock().unwrap();
    s.unlocked().map_err(err)?;
    let store = s.store().map_err(err)?;
    {
        let db = s.db().map_err(err)?;
        let a = db.account(id).map_err(err)?.ok_or("account not found")?;
        // upstream removes the keyring item, then the row
        if let Err(e) = store.remove_token(&a.token_id) {
            eprintln!("failed to remove token: {e:#}");
        }
        db.delete_account(id).map_err(err)?;
    }
    s.invalidate();
    Ok(())
}

#[derive(Serialize)]
pub struct AccountSecret {
    secret: String,
    uri: String,
    qr_svg: String,
}

/// Details page: QR code + secret of one account (explicit user action).
#[tauri::command]
pub fn account_secret(state: State<'_, AppState>, id: i64) -> CmdResult<AccountSecret> {
    let mut s = state.0.lock().unwrap();
    s.unlocked().map_err(err)?;
    let (a, p) = {
        let db = s.db().map_err(err)?;
        let a = db.account(id).map_err(err)?.ok_or("account not found")?;
        let p = db.provider(a.provider_id).map_err(err)?.ok_or("provider not found")?;
        (a, p)
    };
    let secret = s
        .secrets()
        .map_err(err)?
        .get(&a.token_id)
        .ok_or("secret missing in the secret store")?
        .to_string();
    let uri: String = OTPUri::from_parts(p.method, a.name, secret.clone(), p.name, p.algorithm, p.digits, p.period, a.counter).into();
    Ok(AccountSecret {
        qr_svg: qr::to_svg(&uri).map_err(err)?,
        secret,
        uri,
    })
}

// ---------------------------------------------------------------- providers

#[tauri::command]
pub fn providers(state: State<'_, AppState>) -> CmdResult<Vec<ProviderRow>> {
    let s = state.0.lock().unwrap();
    s.unlocked().map_err(err)?;
    s.db().map_err(err)?.providers().map_err(err)
}

#[derive(Deserialize)]
pub struct ProviderEdit {
    id: Option<i64>,
    name: String,
    website: Option<String>,
    help_url: Option<String>,
    period: u32,
    digits: u32,
    default_counter: u32,
    algorithm: Algorithm,
    method: Method,
}

/// Upstream provider page save (create or update with is_backup_restore=false).
#[tauri::command]
pub fn save_provider(state: State<'_, AppState>, provider: ProviderEdit) -> CmdResult<ProviderRow> {
    let s = state.0.lock().unwrap();
    s.unlocked().map_err(err)?;
    let db = s.db().map_err(err)?;
    if provider.name.trim().is_empty() {
        return Err("Name is required".into());
    }
    for u in [&provider.website, &provider.help_url].into_iter().flatten() {
        if !u.is_empty() && url::Url::parse(u).is_err() {
            return Err(format!("Invalid URL: {u}"));
        }
    }
    match provider.id {
        Some(id) => {
            let cur = db.provider(id).map_err(err)?.ok_or("provider not found")?;
            db.update_provider(
                id,
                &ProviderPatch {
                    name: provider.name.trim().into(),
                    website: provider.website,
                    help_url: provider.help_url,
                    image_uri: cur.image_uri,
                    period: provider.period,
                    digits: provider.digits,
                    default_counter: provider.default_counter,
                    algorithm: provider.algorithm,
                    method: provider.method,
                    is_backup_restore: false,
                },
            )
            .map_err(err)
        }
        None => db
            .create_provider(
                provider.name.trim(),
                provider.period,
                provider.algorithm,
                provider.website,
                provider.method,
                provider.digits,
                provider.default_counter,
                provider.help_url,
                None,
            )
            .map_err(err),
    }
}

#[tauri::command]
pub fn delete_provider(state: State<'_, AppState>, id: i64) -> CmdResult<()> {
    let s = state.0.lock().unwrap();
    s.unlocked().map_err(err)?;
    s.db()
        .map_err(err)?
        .delete_provider(id)
        .map_err(|_| "The provider has accounts assigned to it, please remove them first".to_string())
}

// ---------------------------------------------------------------- QR / URI

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Scanned {
    /// A single otpauth:// account → prefill the add form.
    Account {
        issuer: String,
        name: String,
        secret: String,
        method: Method,
        algorithm: Algorithm,
        digits: Option<u32>,
        period: Option<u32>,
        counter: Option<u32>,
    },
    /// A Google Authenticator export (otpauth-migration://) → import all.
    Migration { count: usize, data: String },
}

fn interpret(text: &str) -> CmdResult<Scanned> {
    let text = text.trim();
    if text.starts_with("otpauth-migration://") {
        let items = backup::parse("google", text.as_bytes(), None).map_err(err)?;
        return Ok(Scanned::Migration { count: items.len(), data: text.to_string() });
    }
    let u: OTPUri = text.parse().map_err(err)?;
    Ok(Scanned::Account {
        issuer: u.issuer(),
        name: u.account(),
        secret: u.secret(),
        method: u.method(),
        algorithm: u.algorithm(),
        digits: u.digits(),
        period: u.period(),
        counter: u.counter(),
    })
}

fn first_valid(found: Vec<String>) -> CmdResult<Scanned> {
    if found.is_empty() {
        return Err("No QR code found".into());
    }
    let mut last = String::new();
    for f in found {
        match interpret(&f) {
            Ok(s) => return Ok(s),
            Err(e) => last = e,
        }
    }
    Err(format!("The QR code is not an OTP code: {last}"))
}

#[tauri::command]
pub fn parse_uri(uri: String) -> CmdResult<Scanned> {
    interpret(&uri)
}

#[tauri::command]
pub fn scan_image_file(path: String) -> CmdResult<Scanned> {
    let bytes = std::fs::read(path).map_err(err)?;
    first_valid(qr::scan_image(&bytes).map_err(err)?)
}

/// Encoded image bytes (e.g. clipboard image as PNG), base64.
#[tauri::command]
pub fn scan_image_bytes(b64: String) -> CmdResult<Scanned> {
    let bytes = B64.decode(b64).map_err(err)?;
    first_valid(qr::scan_image(&bytes).map_err(err)?)
}

/// Raw RGBA frame from the clipboard plugin.
#[tauri::command]
pub fn scan_rgba(width: u32, height: u32, rgba: Vec<u8>) -> CmdResult<Scanned> {
    let luma: Vec<u8> = rgba
        .chunks_exact(4)
        .map(|p| ((p[0] as u32 * 299 + p[1] as u32 * 587 + p[2] as u32 * 114) / 1000) as u8)
        .collect();
    first_valid(qr::scan_luma(width as usize, height as usize, &luma).map_err(err)?)
}

/// Grayscale camera frame from the webview; Ok(None) when nothing found yet.
#[tauri::command]
pub fn scan_frame(width: u32, height: u32, b64: String) -> CmdResult<Option<Scanned>> {
    let luma = B64.decode(b64).map_err(err)?;
    let found = qr::scan_luma(width as usize, height as usize, &luma).map_err(err)?;
    if found.is_empty() {
        return Ok(None);
    }
    first_valid(found).map(Some)
}

/// Upstream "scan from screenshot" via the xdg screenshot portal (Linux).
#[tauri::command]
pub async fn scan_screenshot() -> CmdResult<Scanned> {
    #[cfg(target_os = "linux")]
    {
        use ashpd::desktop::screenshot::Screenshot;
        let response = Screenshot::request()
            .interactive(true)
            .modal(true)
            .send()
            .await
            .map_err(err)?
            .response()
            .map_err(err)?;
        let path = url::Url::parse(response.uri().as_str())
            .map_err(err)?
            .to_file_path()
            .map_err(|_| "screenshot is not a local file".to_string())?;
        let bytes = std::fs::read(&path).map_err(err)?;
        let _ = std::fs::remove_file(&path);
        first_valid(qr::scan_image(&bytes).map_err(err)?)
    }
    #[cfg(not(target_os = "linux"))]
    {
        Err("Screenshots are only supported on Linux; copy the QR image to the clipboard and use \"Paste image\" instead".into())
    }
}

// ---------------------------------------------------------------- backup

#[tauri::command]
pub fn restore_formats() -> Vec<backup::FormatInfo> {
    backup::restore_formats()
}

#[derive(Serialize)]
pub struct ImportSummary {
    format: String,
    results: Vec<ImportResult>,
    adopted: usize,
    created: usize,
    skipped: usize,
    failed: usize,
}

fn summarize(format: String, results: Vec<ImportResult>) -> ImportSummary {
    let n = |o| results.iter().filter(|r| r.outcome == o).count();
    ImportSummary {
        adopted: n(ImportOutcome::Adopted),
        created: n(ImportOutcome::Created),
        skipped: n(ImportOutcome::Skipped),
        failed: n(ImportOutcome::Failed),
        format,
        results,
    }
}

fn run_import(state: &State<'_, AppState>, format: String, items: Vec<ImportItem>) -> CmdResult<ImportSummary> {
    let mut s = state.0.lock().unwrap();
    s.unlocked().map_err(err)?;
    let store = s.store().map_err(err)?;
    let results = backup::import(s.db().map_err(err)?, &store, &items).map_err(err)?;
    s.invalidate();
    Ok(summarize(format, results))
}

/// Import a backup file. `format` = a restore format id, or None to auto-detect.
#[tauri::command]
pub async fn import_file(
    state: State<'_, AppState>,
    path: String,
    format: Option<String>,
    password: Option<String>,
) -> CmdResult<ImportSummary> {
    let data = std::fs::read(&path).map_err(err)?;
    let key = password.as_deref().filter(|p| !p.is_empty());
    let (fmt, items) = match format {
        Some(f) => {
            let items = backup::parse(&f, &data, key).map_err(err)?;
            (f, items)
        }
        None => backup::parse_auto(&data, key).map_err(err)?,
    };
    run_import(&state, fmt, items)
}

/// Import from pasted text: otpauth:// lines or an otpauth-migration:// URI.
#[tauri::command]
pub fn import_text(state: State<'_, AppState>, text: String) -> CmdResult<ImportSummary> {
    let (fmt, items) = if text.trim_start().starts_with("otpauth-migration://") {
        ("google".to_string(), backup::parse("google", text.trim().as_bytes(), None).map_err(err)?)
    } else {
        ("authenticator".to_string(), backup::parse("authenticator", text.as_bytes(), None).map_err(err)?)
    };
    run_import(&state, fmt, items)
}

#[cfg(target_os = "linux")]
#[tauri::command]
pub fn adopt_flatpak(
    state: State<'_, AppState>,
    adopt_password: bool,
) -> CmdResult<authenticator_core::secrets::gnome_flatpak::AdoptReport> {
    let mut s = state.0.lock().unwrap();
    s.unlocked().map_err(err)?;
    let store = s.store().map_err(err)?;
    let report = authenticator_core::secrets::gnome_flatpak::adopt(s.db().map_err(err)?, &store, adopt_password)
        .map_err(err)?;
    s.invalidate();
    Ok(report)
}

#[cfg(not(target_os = "linux"))]
#[tauri::command]
pub fn adopt_flatpak(_adopt_password: bool) -> CmdResult<()> {
    Err("only available on Linux".into())
}

#[derive(Serialize)]
pub struct ExportSummary {
    exported: usize,
    missing: Vec<String>,
}

#[tauri::command]
pub fn export_file(
    state: State<'_, AppState>,
    path: String,
    format: ExportFormat,
    password: Option<String>,
) -> CmdResult<ExportSummary> {
    let s = state.0.lock().unwrap();
    s.unlocked().map_err(err)?;
    let store = s.store().map_err(err)?;
    let (entries, missing) = backup::export_entries(s.db().map_err(err)?, &store).map_err(err)?;
    let key = password.as_deref().filter(|p| !p.is_empty());
    let data = backup::export(format, &entries, key).map_err(err)?;
    write_private(&path, &data).map_err(err)?;
    Ok(ExportSummary { exported: entries.len(), missing })
}

fn write_private(path: &str, data: &[u8]) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::{io::Write, os::unix::fs::OpenOptionsExt};
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(path)?;
        f.write_all(data)
    }
    #[cfg(not(unix))]
    std::fs::write(path, data)
}

// ---------------------------------------------------------------- favicons

fn icon_dirs() -> Vec<PathBuf> {
    let mut d = Vec::new();
    d.extend(authenticator_favicon::default_cache_dir());
    #[cfg(target_os = "linux")]
    d.extend(authenticator_favicon::flatpak_cache_dir());
    d
}

fn data_url(path: &std::path::Path) -> Option<String> {
    let bytes = std::fs::read(path).ok()?;
    let mime = if bytes.starts_with(b"\x89PNG") {
        "image/png"
    } else if bytes.windows(4).take(512).any(|w| w == b"<svg") {
        "image/svg+xml"
    } else {
        "image/png"
    };
    Some(format!("data:{mime};base64,{}", B64.encode(bytes)))
}

/// Icon for a provider as a data URL, using upstream's cache (ours, then the
/// GNOME flatpak's). If missing and downloads are enabled, fetch it and record
/// the result in `image_uri` exactly like upstream (cache name or "invalid").
#[tauri::command]
pub async fn provider_icon(state: State<'_, AppState>, id: i64, size: u32) -> CmdResult<Option<String>> {
    let size = if size >= 96 { 96 } else { 32 };
    let (provider, download) = {
        let s = state.0.lock().unwrap();
        s.unlocked().map_err(err)?;
        let p = s.db().map_err(err)?.provider(id).map_err(err)?.ok_or("provider not found")?;
        (p, s.settings.download_favicons && !s.db().map(|d| d.is_read_only()).unwrap_or(true))
    };
    let dirs = icon_dirs();
    if let Some(uri) = provider.image_uri.as_deref() {
        if uri == authenticator_favicon::INVALID_IMAGE_URI {
            return Ok(None);
        }
        if let Some(path) = authenticator_favicon::cached_icon(uri, size, &dirs) {
            return Ok(data_url(&path));
        }
    }
    let Some(website) = provider.website.clone().filter(|w| !w.is_empty()) else {
        return Ok(None);
    };
    if !download {
        return Ok(None);
    }
    let Some(cache_dir) = authenticator_favicon::default_cache_dir() else {
        return Ok(None);
    };
    std::fs::create_dir_all(&cache_dir).map_err(err)?;
    let image_uri = match authenticator_favicon::fetch_and_cache(&website, provider.id, &provider.name, &cache_dir).await {
        Ok(name) => name,
        Err(_) => authenticator_favicon::INVALID_IMAGE_URI.to_string(),
    };
    {
        let s = state.0.lock().unwrap();
        if let Ok(db) = s.db() {
            let _ = db.set_provider_image_uri(provider.id, Some(&image_uri));
        }
    }
    Ok(authenticator_favicon::cached_icon(&image_uri, size, &dirs).and_then(|p| data_url(&p)))
}

// ---------------------------------------------------------------- custom icons

/// Per-account icons live next to settings.json: `<config>/account-icons/{name}_{32|96}x..`.
fn account_icon_dir(s: &crate::state::Inner) -> PathBuf {
    s.settings_path.parent().map(|p| p.join("account-icons")).unwrap_or_else(|| PathBuf::from("account-icons"))
}

fn unix_millis() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or_default()
}

/// Account icon names are ours (`{id}-{millis}`); reject anything else before touching the disk.
fn valid_account_icon_name(name: &str) -> bool {
    !name.is_empty() && name.len() <= 64 && name.chars().all(|c| c.is_ascii_digit() || c == '-')
}

/// Decode an image on a worker thread and write the 32/96 PNG variants as `name` into `dirs[0]`
/// (required) and the other dirs (best effort).
async fn store_image(src: String, name: String, dirs: Vec<PathBuf>) -> CmdResult<()> {
    tauri::async_runtime::spawn_blocking(move || {
        let src = PathBuf::from(src);
        let (first, rest) = dirs.split_first().ok_or_else(|| anyhow::anyhow!("no cache directory"))?;
        authenticator_favicon::store_custom_image(&src, &name, first)?;
        for d in rest {
            let _ = authenticator_favicon::store_custom_image(&src, &name, d);
        }
        anyhow::Ok(())
    })
    .await
    .map_err(err)?
    .map_err(err)
}

/// Set a provider's image from an image file, the way upstream's provider page does: two PNG
/// variants in the favicon cache, and the cache name in `providers.image_uri`, so GNOME
/// Authenticator shows it too. `path: None` clears it; the website favicon is fetched again.
#[tauri::command]
pub async fn set_provider_image(state: State<'_, AppState>, id: i64, path: Option<String>) -> CmdResult<()> {
    {
        let s = state.0.lock().unwrap();
        s.unlocked().map_err(err)?;
        let db = s.db().map_err(err)?;
        if db.is_read_only() {
            return Err("The database is open read-only".into());
        }
        db.provider(id).map_err(err)?.ok_or("This provider no longer exists")?;
    }
    let (name, dirs) = match path {
        Some(src) => {
            let name = authenticator_favicon::custom_image_name(&format!("custom_{id}_{}", unix_millis()));
            let mut dirs: Vec<PathBuf> = authenticator_favicon::default_cache_dir().into_iter().collect();
            // Sharing the GNOME flatpak's DB: it only looks in its own cache, so put a copy there too.
            #[cfg(target_os = "linux")]
            dirs.extend(authenticator_favicon::flatpak_cache_dir().filter(|d| d.is_dir()));
            store_image(src, name.clone(), dirs.clone()).await?;
            (Some(name), dirs)
        }
        None => (None, Vec::new()),
    };
    let s = state.0.lock().unwrap();
    let res = s.db().and_then(|db| db.set_provider_image_uri(id, name.as_deref())).map_err(err);
    if let (Err(_), Some(n)) = (&res, &name) {
        dirs.iter().for_each(|d| authenticator_favicon::remove_cached(n, d));
    }
    res
}

/// Set (`path`) or remove (`None`) an account's own icon. Stored only in this app (the shared
/// DB has no per-account image); the provider image stays the fallback.
#[tauri::command]
pub async fn set_account_icon(state: State<'_, AppState>, db_path: String, id: i64, path: Option<String>) -> CmdResult<()> {
    let dir = {
        let s = state.0.lock().unwrap();
        s.unlocked().map_err(err)?;
        account_icon_dir(&s)
    };
    let name = match path {
        Some(src) => {
            let name = format!("{id}-{}", unix_millis());
            store_image(src, name.clone(), vec![dir.clone()]).await?;
            Some(name)
        }
        None => None,
    };
    let mut old = None;
    let res = {
        let mut s = state.0.lock().unwrap();
        change_layout_inner(&mut s, &db_path, |l, items| {
            old = layout::set_icon(l, items, id, name.clone())?;
            Ok(())
        })
    };
    match res {
        Ok(()) => {
            if let Some(o) = old.filter(|o| valid_account_icon_name(o)) {
                authenticator_favicon::remove_cached(&o, &dir);
            }
            Ok(())
        }
        Err(e) => {
            if let Some(n) = &name {
                authenticator_favicon::remove_cached(n, &dir);
            }
            Err(e)
        }
    }
}

/// An account's own icon as a data URL.
#[tauri::command]
pub fn account_icon(state: State<'_, AppState>, name: String, size: u32) -> CmdResult<Option<String>> {
    if !valid_account_icon_name(&name) {
        return Err("invalid icon name".into());
    }
    let s = state.0.lock().unwrap();
    s.unlocked().map_err(err)?;
    let size = if size >= 96 { 96 } else { 32 };
    Ok(authenticator_favicon::cached_icon(&name, size, &[account_icon_dir(&s)]).and_then(|p| data_url(&p)))
}

#[cfg(test)]
mod layout_command_tests {
    use super::*;
    use crate::{settings::Settings, state::Inner};
    use authenticator_core::Algorithm;

    /// A fresh DB with Google(a, b) and Hetzner(srv); settings file in `dir`.
    fn inner(dir: &std::path::Path) -> Inner {
        let db_path = dir.join("authenticator.db");
        let db = Db::create(&db_path).unwrap();
        let google = db
            .create_provider("Google", 30, Algorithm::SHA1, None, Method::TOTP, 6, 1, None, None)
            .unwrap();
        let hetzner = db
            .create_provider("Hetzner", 30, Algorithm::SHA1, None, Method::TOTP, 6, 1, None, None)
            .unwrap();
        db.create_account("a", "t1", None, &google).unwrap();
        db.create_account("b", "t2", None, &google).unwrap();
        db.create_account("srv", "t3", None, &hetzner).unwrap();
        let settings = Settings { db_path: Some(db_path), ..Settings::default() };
        Inner {
            settings,
            settings_path: dir.join("settings.json"),
            db: Some(db),
            db_error: None,
            store: None,
            store_error: None,
            locked: false,
            cache: None,
        }
    }

    fn key(s: &Inner) -> String {
        layout_key(s).unwrap()
    }

    fn id_of(s: &Inner, name: &str) -> i64 {
        s.db().unwrap().accounts().unwrap().into_iter().find(|a| a.name == name).unwrap().id
    }

    #[test]
    fn pin_persists_and_db_file_is_untouched() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = inner(dir.path());
        let db_file = dir.path().join("authenticator.db");
        let before = std::fs::read(&db_file).unwrap();
        let (k, a) = (key(&s), id_of(&s, "a"));
        change_layout_inner(&mut s, &k, |l, items| layout::set_pinned(l, items, a, true)).unwrap();
        change_layout_inner(&mut s, &k, |l, items| layout::set_order(l, items, layout::Section::Groups, &[2, 1])).unwrap();
        assert_eq!(std::fs::read(&db_file).unwrap(), before, "layout must never write the shared DB");
        let on_disk = Settings::load(&s.settings_path);
        assert_eq!(on_disk.layout[&k].pinned, vec![a]);
        assert_eq!(on_disk.layout, s.settings.layout);
    }

    #[test]
    fn save_settings_keeps_stored_layout() {
        // E3: Preferences sends a snapshot taken before the pin.
        let dir = tempfile::tempdir().unwrap();
        let mut s = inner(dir.path());
        let stale_ui_copy = s.settings.clone();
        let (k, a) = (key(&s), id_of(&s, "a"));
        change_layout_inner(&mut s, &k, |l, items| layout::set_pinned(l, items, a, true)).unwrap();
        let mut theme_change = stale_ui_copy;
        theme_change.theme = "dark".into();
        theme_change.db_path = None;
        save_settings_inner(&mut s, theme_change).unwrap();
        assert_eq!(s.settings.theme, "dark");
        assert_eq!(s.settings.layout[&k].pinned, vec![a]);
        assert!(s.settings.db_path.is_some());
        assert_eq!(Settings::load(&s.settings_path).layout[&k].pinned, vec![a]);
    }

    #[test]
    fn failed_write_leaves_memory_unchanged() {
        // E7: the settings path is a directory, so the write fails.
        let dir = tempfile::tempdir().unwrap();
        let mut s = inner(dir.path());
        s.settings_path = dir.path().join("blocked");
        std::fs::create_dir(&s.settings_path).unwrap();
        let (k, a) = (key(&s), id_of(&s, "a"));
        let before = s.settings.layout.clone();
        assert!(change_layout_inner(&mut s, &k, |l, items| layout::set_pinned(l, items, a, true)).is_err());
        assert_eq!(s.settings.layout, before);
        let mut prefs = s.settings.clone();
        prefs.theme = "dark".into();
        assert!(save_settings_inner(&mut s, prefs).is_err());
        assert_eq!(s.settings.theme, "system");
    }

    #[test]
    fn stale_db_path_is_rejected_and_layouts_are_per_db() {
        // E8: two DBs with overlapping account ids.
        let d1 = tempfile::tempdir().unwrap();
        let d2 = tempfile::tempdir().unwrap();
        let mut s = inner(d1.path());
        let first = key(&s);
        let a = id_of(&s, "a");
        change_layout_inner(&mut s, &first, |l, items| layout::set_pinned(l, items, a, true)).unwrap();
        let other = inner(d2.path());
        assert_eq!(id_of(&other, "a"), a, "test needs overlapping ids");
        s.db = other.db;
        s.settings.db_path = other.settings.db_path;
        let second = key(&s);
        let e = change_layout_inner(&mut s, &first, |l, items| layout::set_pinned(l, items, a, false)).unwrap_err();
        assert!(e.contains("database changed"), "{e}");
        assert_eq!(s.settings.layout[&first].pinned, vec![a]);
        assert!(!s.settings.layout.contains_key(&second));
    }

    #[test]
    fn locked_app_rejects_layout_changes() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = inner(dir.path());
        s.locked = true;
        let k = key(&s);
        assert!(change_layout_inner(&mut s, &k, |l, items| {
            layout::reset_order(l, items);
            Ok(())
        })
        .is_err());
    }

    #[test]
    fn app_info_settings_never_carry_layout() {
        // E10: AppInfo clears layout; an empty layout is not serialized at all.
        let mut st = Settings::default();
        st.layout.insert("x".into(), layout::DbLayout { pinned: vec![1], ..Default::default() });
        st.layout.clear();
        let json = serde_json::to_string(&st).unwrap();
        assert!(!json.contains("layout"), "{json}");
    }
}
