//! Shared app state: DB, secret store, lock state, in-memory secret cache.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

use anyhow::{Context, Result, anyhow};
use authenticator_core::{db::Db, secrets::SecretStore};
use zeroize::Zeroizing;

use crate::settings::Settings;

pub struct Inner {
    pub settings: Settings,
    pub settings_path: PathBuf,
    pub db: Option<Db>,
    pub db_error: Option<String>,
    pub store: Option<Arc<SecretStore>>,
    pub store_error: Option<String>,
    pub locked: bool,
    /// token_id -> base32 secret; filled after unlock, wiped on lock.
    pub cache: Option<HashMap<String, Zeroizing<String>>>,
}

pub struct AppState(pub Mutex<Inner>);

pub type CmdResult<T> = std::result::Result<T, String>;

pub fn err<E: std::fmt::Display>(e: E) -> String {
    format!("{e:#}")
}

impl AppState {
    pub fn new(config_dir: &Path) -> Self {
        let settings_path = config_dir.join("settings.json");
        let settings = Settings::load(&settings_path);
        let (store, store_error) = match SecretStore::platform_default() {
            Ok(s) => (Some(Arc::new(s)), None),
            Err(e) => (None, Some(format!("{e:#}"))),
        };
        let locked = store
            .as_ref()
            .map(|s| s.has_password().unwrap_or(false))
            .unwrap_or(false);
        let mut inner = Inner {
            settings,
            settings_path,
            db: None,
            db_error: None,
            store,
            store_error,
            locked,
            cache: None,
        };
        inner.open_db();
        Self(Mutex::new(inner))
    }
}

impl Inner {
    pub fn open_db(&mut self) {
        self.db = None;
        self.db_error = None;
        self.cache = None;
        if let Some(p) = self.settings.db_path.clone() {
            match Db::open(&p) {
                Ok(db) => self.db = Some(db),
                Err(e) => self.db_error = Some(format!("{e:#}")),
            }
        }
    }

    /// Change settings atomically: apply `f` to a copy, write the copy to disk,
    /// and only then replace the in-memory settings. A failed write leaves both
    /// memory and disk unchanged (eng decision E7).
    pub fn update_settings<T>(&mut self, f: impl FnOnce(&mut Settings) -> Result<T>) -> Result<T> {
        let mut candidate = self.settings.clone();
        let out = f(&mut candidate)?;
        candidate.save(&self.settings_path)?;
        self.settings = candidate;
        Ok(out)
    }

    pub fn store(&self) -> Result<Arc<SecretStore>> {
        self.store
            .clone()
            .ok_or_else(|| anyhow!("secret store unavailable: {}", self.store_error.clone().unwrap_or_default()))
    }

    pub fn db(&self) -> Result<&Db> {
        self.db.as_ref().context("no database selected")
    }

    pub fn unlocked(&self) -> Result<()> {
        if self.locked {
            anyhow::bail!("locked");
        }
        Ok(())
    }

    /// Secrets for all tokens (one secret-store search, then cached).
    pub fn secrets(&mut self) -> Result<&HashMap<String, Zeroizing<String>>> {
        self.unlocked()?;
        if self.cache.is_none() {
            let store = self.store()?;
            let map = store
                .all_tokens()?
                .into_iter()
                .map(|(id, s)| (id, Zeroizing::new(s)))
                .collect();
            self.cache = Some(map);
        }
        Ok(self.cache.as_ref().unwrap())
    }

    pub fn invalidate(&mut self) {
        self.cache = None;
    }

    pub fn lock(&mut self) {
        self.locked = true;
        self.cache = None;
    }
}
