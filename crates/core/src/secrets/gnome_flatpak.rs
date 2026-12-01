//! "Adopt existing install" (Linux, host builds only): copy the secrets of the
//! Flathub GNOME Authenticator into our store, keyed by their existing
//! token_ids, so the shared DB needs no change at all.
//!
//! Works when the secret portal backend is gnome-keyring, which keeps the
//! per-app master key in the host login keyring (see docs/tier2.md).
//! The flatpak's keyring file is copied to a temp dir first and only read.

use std::{collections::HashMap, path::PathBuf};

use anyhow::{Context, Result};
use serde::Serialize;

use super::{SecretStore, token_id_matches};
use crate::db::Db;

pub const FLATPAK_APP_ID: &str = "com.belmoussaoui.Authenticator";

pub fn flatpak_keyring_path() -> Option<PathBuf> {
    std::env::var_os("HOME").map(|h| {
        PathBuf::from(h).join(".var/app/com.belmoussaoui.Authenticator/data/keyrings/default.keyring")
    })
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct AdoptReport {
    pub keyring_items: usize,
    pub adopted: usize,
    pub already_present: usize,
    /// DB rows for which the flatpak keyring had no (valid) secret.
    pub missing: usize,
    /// Tokens in the keyring with no DB row (not imported).
    pub orphan_tokens: usize,
    pub password_adopted: bool,
}

/// Is adoption possible here? (keyring file exists + portal key present)
pub fn available() -> bool {
    flatpak_keyring_path().is_some_and(|p| p.exists())
        && portal_key().map(|k| k.is_some()).unwrap_or(false)
}

fn rt() -> Result<tokio::runtime::Runtime> {
    Ok(tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?)
}

/// The gnome-keyring portal's per-app master key for the flatpak.
fn portal_key() -> Result<Option<oo7::Secret>> {
    rt()?.block_on(async {
        let service = oo7::dbus::Service::new().await?;
        let collection = service.default_collection().await?;
        let items = collection
            .search_items(&HashMap::from([("app_id", FLATPAK_APP_ID)]))
            .await?;
        match items.first() {
            Some(item) => {
                if item.is_locked().await? {
                    item.unlock(None).await?;
                }
                Ok(Some(item.secret().await?))
            }
            None => Ok(None),
        }
    })
}

/// Copy every token whose token_id appears in `db` into `store`; optionally
/// the lock password too (only if we do not have one yet).
pub fn adopt(db: &Db, store: &SecretStore, adopt_password: bool) -> Result<AdoptReport> {
    let src = flatpak_keyring_path().context("no HOME")?;
    let key = portal_key()?.context("portal key for the GNOME Authenticator flatpak not found in the host keyring")?;
    let tmp = tempfile_copy(&src)?;
    let items = rt()?.block_on(async {
        let k = oo7::file::UnlockedKeyring::load(&tmp.0, key)
            .await
            .context("could not unlock the flatpak keyring copy")?;
        let items = k.items().await?;
        Ok::<_, anyhow::Error>(
            items
                .into_iter()
                .filter_map(|r| r.ok())
                .map(|i| {
                    let u = i.as_unlocked();
                    (u.label().to_owned(), u.attributes().clone(), u.secret().to_vec())
                })
                .collect::<Vec<_>>(),
        )
    })?;

    let mut report = AdoptReport {
        keyring_items: items.len(),
        ..Default::default()
    };
    let have: std::collections::HashSet<String> =
        store.all_tokens()?.into_iter().map(|(id, _)| id).collect();
    let rows = db.accounts()?;
    let mut used = std::collections::HashSet::new();
    for row in &rows {
        if have.contains(&row.token_id) {
            report.already_present += 1;
            continue;
        }
        let hit = items.iter().find(|(_, a, _)| {
            a.get("type").map(String::as_str) == Some("token") && a.get("token_id") == Some(&row.token_id)
        });
        match hit {
            Some((label, _, secret)) => {
                let token = String::from_utf8(hex::decode(secret)?)?;
                if !token_id_matches(&row.token_id, &token) {
                    report.missing += 1;
                    continue;
                }
                store.store_token_with_id(label, &row.token_id, &token)?;
                used.insert(row.token_id.clone());
                report.adopted += 1;
            }
            None => report.missing += 1,
        }
    }
    report.orphan_tokens = items
        .iter()
        .filter(|(_, a, _)| a.get("type").map(String::as_str) == Some("token"))
        .filter(|(_, a, _)| {
            a.get("token_id").is_none_or(|id| !used.contains(id) && !have.contains(id))
        })
        .count();
    if adopt_password && !store.has_password()? {
        if let Some((_, _, hash)) = items
            .iter()
            .find(|(_, a, _)| a.get("type").map(String::as_str) == Some("password"))
        {
            store.put_raw_password_hash(std::str::from_utf8(hash)?)?;
            report.password_adopted = true;
        }
    }
    Ok(report)
}

struct TempCopy(PathBuf);
impl Drop for TempCopy {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn tempfile_copy(src: &std::path::Path) -> Result<TempCopy> {
    let dir = std::env::temp_dir().join(format!("authenticator-adopt-{}", std::process::id()));
    std::fs::create_dir_all(&dir)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700))?;
    }
    let dst = dir.join("default.keyring");
    std::fs::copy(src, &dst).with_context(|| format!("copying {}", src.display()))?;
    Ok(TempCopy(dst))
}
