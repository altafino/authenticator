//! Import/export formats.
//!
//! Traits and format modules ported from GNOME Authenticator `src/backup/`
//! (GPL-3.0-or-later). GTK/gettext dependencies were replaced with plain
//! strings, and `ProvidersModel` with [`ExportEntry`] slices.

use anyhow::Result;
use serde::Serialize;

use crate::{
    Algorithm, Method, OTP,
    db::{Db, ProviderRow},
    secrets::{SecretStore, token_id_matches},
};

pub trait Restorable: Sized {
    /// Indicates that the GUI might need to prompt for a password.
    const ENCRYPTABLE: bool = false;
    /// Indicates that the GUI needs to show a QR code scanner.
    const SCANNABLE: bool = false;
    const IDENTIFIER: &'static str;

    type Item: RestorableItem;

    fn title() -> String;
    fn subtitle() -> String;

    /// Restore many items from a slice of data, optionally using a key to
    /// unencrypt it. If `key` is `None`, the slice is assumed unencrypted.
    fn restore_from_data(from: &[u8], key: Option<&str>) -> Result<Vec<Self::Item>>;
}

pub trait RestorableItem {
    fn account(&self) -> String;
    fn issuer(&self) -> String;
    fn secret(&self) -> String;
    fn period(&self) -> Option<u32>;
    fn method(&self) -> Method;
    fn algorithm(&self) -> Algorithm;
    fn digits(&self) -> Option<u32>;
    fn counter(&self) -> Option<u32>;
}

/// One stored account with its secret, the input to every exporter.
#[derive(Debug, Clone)]
pub struct ExportEntry {
    pub name: String,
    pub secret: String,
    pub counter: u32,
    pub provider: ProviderRow,
}

impl ExportEntry {
    pub fn otp_uri(&self) -> crate::OTPUri {
        crate::OTPUri::from_parts(
            self.provider.method,
            self.name.clone(),
            self.secret.clone(),
            self.provider.name.clone(),
            self.provider.algorithm,
            self.provider.digits,
            self.provider.period,
            self.counter,
        )
    }
}

pub trait Backupable: Sized {
    const ENCRYPTABLE: bool = false;
    const IDENTIFIER: &'static str;

    fn title() -> String;
    fn subtitle() -> String;
    /// If no key is provided the backup is written as plain text.
    fn backup(entries: &[ExportEntry], key: Option<&str>) -> Result<Vec<u8>>;
}

mod aegis;
mod andotp;
mod bitwarden;
mod freeotp;
mod freeotp_json;
mod google;
mod legacy;
mod raivootp;
mod yandex;
pub use self::{
    aegis::Aegis, andotp::AndOTP, bitwarden::Bitwarden, freeotp::FreeOTP,
    freeotp_json::FreeOTPJSON, google::Google, legacy::LegacyAuthenticator, raivootp::RaivoOTP,
    yandex::Yandex,
};

/// A parsed, format-independent import item.
#[derive(Debug, Clone, Serialize)]
pub struct ImportItem {
    pub account: String,
    pub issuer: String,
    #[serde(skip)]
    pub secret: String,
    pub period: Option<u32>,
    pub method: Method,
    pub algorithm: Algorithm,
    pub digits: Option<u32>,
    pub counter: Option<u32>,
}

impl<T: RestorableItem> From<&T> for ImportItem {
    fn from(i: &T) -> Self {
        Self {
            account: i.account(),
            issuer: i.issuer(),
            secret: i.secret(),
            period: i.period(),
            method: i.method(),
            algorithm: i.algorithm(),
            digits: i.digits(),
            counter: i.counter(),
        }
    }
}

/// Format descriptor for the UI.
#[derive(Debug, Clone, Serialize)]
pub struct FormatInfo {
    pub id: &'static str,
    pub title: String,
    pub subtitle: String,
    pub encryptable: bool,
    pub scannable: bool,
}

fn info<R: Restorable>() -> FormatInfo {
    FormatInfo {
        id: R::IDENTIFIER,
        title: R::title(),
        subtitle: R::subtitle(),
        encryptable: R::ENCRYPTABLE,
        scannable: R::SCANNABLE,
    }
}

pub fn restore_formats() -> Vec<FormatInfo> {
    vec![
        info::<FreeOTP>(),
        info::<Aegis>(),
        info::<AndOTP>(),
        info::<Bitwarden>(),
        info::<FreeOTPJSON>(),
        info::<Google>(),
        info::<LegacyAuthenticator>(),
        info::<RaivoOTP>(),
        info::<Yandex>(),
    ]
}

fn parse_with<R: Restorable>(data: &[u8], key: Option<&str>) -> Result<Vec<ImportItem>> {
    Ok(R::restore_from_data(data, key)?
        .iter()
        .map(ImportItem::from)
        .collect())
}

/// Parse `data` as the format `id` (one of [`restore_formats`]).
pub fn parse(id: &str, data: &[u8], key: Option<&str>) -> Result<Vec<ImportItem>> {
    match id {
        <FreeOTP as Restorable>::IDENTIFIER => parse_with::<FreeOTP>(data, key),
        <Aegis as Restorable>::IDENTIFIER => parse_with::<Aegis>(data, key),
        <AndOTP as Restorable>::IDENTIFIER => parse_with::<AndOTP>(data, key),
        <Bitwarden as Restorable>::IDENTIFIER => parse_with::<Bitwarden>(data, key),
        <FreeOTPJSON as Restorable>::IDENTIFIER => parse_with::<FreeOTPJSON>(data, key),
        <Google as Restorable>::IDENTIFIER => parse_with::<Google>(data, key),
        <LegacyAuthenticator as Restorable>::IDENTIFIER => parse_with::<LegacyAuthenticator>(data, key),
        <RaivoOTP as Restorable>::IDENTIFIER => parse_with::<RaivoOTP>(data, key),
        <Yandex as Restorable>::IDENTIFIER => parse_with::<Yandex>(data, key),
        other => anyhow::bail!("unknown format {other}"),
    }
}

/// Try every format; returns the first that yields at least one item.
/// Encrypted formats are only tried when a key is given.
pub fn parse_auto(data: &[u8], key: Option<&str>) -> Result<(String, Vec<ImportItem>)> {
    let mut errors = Vec::new();
    // Most specific first; the line-based formats last.
    let order = [
        <Aegis as Restorable>::IDENTIFIER,
        <AndOTP as Restorable>::IDENTIFIER,
        <Bitwarden as Restorable>::IDENTIFIER,
        <FreeOTPJSON as Restorable>::IDENTIFIER,
        <LegacyAuthenticator as Restorable>::IDENTIFIER,
        <RaivoOTP as Restorable>::IDENTIFIER,
        <FreeOTP as Restorable>::IDENTIFIER,
        <Google as Restorable>::IDENTIFIER,
        <Yandex as Restorable>::IDENTIFIER,
    ];
    for id in order {
        match std::panic::catch_unwind(|| parse(id, data, key)) {
            Ok(Ok(items)) if !items.is_empty() => return Ok((id.to_string(), items)),
            Ok(Ok(_)) => errors.push(format!("{id}: no items")),
            Ok(Err(e)) => errors.push(format!("{id}: {e:#}")),
            Err(_) => errors.push(format!("{id}: parser panicked")),
        }
    }
    anyhow::bail!("unrecognised backup file:\n{}", errors.join("\n"))
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ImportOutcome {
    /// Secret re-attached to an existing DB row whose token_id it hashes to.
    Adopted,
    /// New provider/account rows written (upstream `RestorableItem::restore`).
    Created,
    /// Secret already present in the secret store (upstream dedupe).
    Skipped,
    Failed,
}

#[derive(Debug, Clone, Serialize)]
pub struct ImportResult {
    pub account: String,
    pub issuer: String,
    pub outcome: ImportOutcome,
    pub error: Option<String>,
}

/// Import items into `db` + `secrets`.
///
/// For each item, in order:
/// 1. If an existing account row's `token_id` is the argon2 hash of this
///    secret and our store lacks that token, store the secret under that
///    token_id (**adopt**). This lets an export from GNOME Authenticator
///    re-attach to the shared DB without duplicate rows.
/// 2. Else, if the secret already exists in our store, skip (upstream dedupe).
/// 3. Else, upstream restore: `find_or_create` provider, store secret, insert account.
pub fn import(db: &Db, secrets: &SecretStore, items: &[ImportItem]) -> Result<Vec<ImportResult>> {
    let accounts = db.accounts()?;
    let providers = db.providers()?;
    let provider_name = |id: i64| {
        providers
            .iter()
            .find(|p| p.id == id)
            .map(|p| p.name.as_str())
            .unwrap_or("")
    };
    let mut have: std::collections::HashSet<String> =
        secrets.all_tokens()?.into_iter().map(|(id, _)| id).collect();
    let mut known_secrets: std::collections::HashSet<String> = secrets
        .all_tokens()?
        .into_iter()
        .map(|(_, s)| s)
        .collect();
    let mut results = Vec::with_capacity(items.len());

    for item in items {
        let r = (|| -> Result<ImportOutcome> {
            if !OTP::is_valid(&item.secret) {
                anyhow::bail!("invalid base32 secret");
            }
            // Candidate rows lacking a secret; same name/provider first to keep
            // the number of argon2 verifications low.
            let mut candidates: Vec<_> = accounts
                .iter()
                .filter(|a| !have.contains(&a.token_id) && a.token_id.starts_with("$argon2"))
                .collect();
            candidates.sort_by_key(|a| {
                let same_name = a.name == item.account;
                let same_provider = provider_name(a.provider_id) == item.issuer;
                (!same_name, !same_provider)
            });
            for row in candidates {
                if token_id_matches(&row.token_id, &item.secret) {
                    let label = format!("{} - {}", provider_name(row.provider_id), row.name);
                    secrets.store_token_with_id(&label, &row.token_id, &item.secret)?;
                    have.insert(row.token_id.clone());
                    known_secrets.insert(item.secret.clone());
                    return Ok(ImportOutcome::Adopted);
                }
            }
            if known_secrets.contains(&item.secret) {
                return Ok(ImportOutcome::Skipped);
            }
            let provider = db.find_or_create_provider(
                &item.issuer,
                item.period,
                item.method,
                None,
                item.algorithm,
                item.digits,
                item.counter,
                None,
                None,
            )?;
            let label = format!("{} - {}", provider.name, item.account);
            let token_id = secrets.store_token(&label, &item.secret)?;
            if let Err(e) = db.create_account(&item.account, &token_id, item.counter, &provider) {
                let _ = secrets.remove_token(&token_id);
                return Err(e);
            }
            have.insert(token_id);
            known_secrets.insert(item.secret.clone());
            Ok(ImportOutcome::Created)
        })();
        results.push(match r {
            Ok(outcome) => ImportResult {
                account: item.account.clone(),
                issuer: item.issuer.clone(),
                outcome,
                error: None,
            },
            Err(e) => ImportResult {
                account: item.account.clone(),
                issuer: item.issuer.clone(),
                outcome: ImportOutcome::Failed,
                error: Some(format!("{e:#}")),
            },
        });
    }
    Ok(results)
}

/// Collect every account that has a secret in our store, for export.
/// Accounts without a secret are returned separately (they cannot be exported).
pub fn export_entries(db: &Db, secrets: &SecretStore) -> Result<(Vec<ExportEntry>, Vec<String>)> {
    let providers = db.providers()?;
    let tokens: std::collections::HashMap<String, String> =
        secrets.all_tokens()?.into_iter().collect();
    let mut entries = Vec::new();
    let mut missing = Vec::new();
    for a in db.accounts()? {
        let Some(provider) = providers.iter().find(|p| p.id == a.provider_id) else {
            missing.push(a.name);
            continue;
        };
        match tokens.get(&a.token_id) {
            Some(secret) => entries.push(ExportEntry {
                name: a.name,
                secret: secret.clone(),
                counter: a.counter,
                provider: provider.clone(),
            }),
            None => missing.push(format!("{} / {}", provider.name, a.name)),
        }
    }
    Ok((entries, missing))
}

#[derive(Debug, Clone, Copy, Serialize, serde::Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ExportFormat {
    Aegis,
    AndOtp,
    /// Plain-text `otpauth://` list (upstream calls it "Authenticator", FreeOTP+ compatible).
    OtpauthList,
}

pub fn export(format: ExportFormat, entries: &[ExportEntry], key: Option<&str>) -> Result<Vec<u8>> {
    match format {
        ExportFormat::Aegis => Aegis::backup(entries, key),
        ExportFormat::AndOtp => AndOTP::backup(entries, None),
        ExportFormat::OtpauthList => FreeOTP::backup(entries, None),
    }
}
