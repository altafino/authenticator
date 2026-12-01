//! macOS Keychain / Windows Credential Manager backend via the `keyring` crate.
//!
//! These stores are addressed by (service, user) only, so each item is keyed
//! by a stable string derived from its attributes, and an index entry keeps the
//! attribute sets so `search` can enumerate (needed for upstream's
//! `token_exists` dedupe and for export).

use std::sync::Mutex;

use anyhow::Result;

use super::{Attributes, Backend, Item};

const INDEX_USER: &str = "__index__";

pub struct OsKeyring {
    service: String,
    lock: Mutex<()>,
}

impl OsKeyring {
    pub fn new(service: &str) -> Self {
        Self {
            service: service.to_owned(),
            lock: Mutex::new(()),
        }
    }

    fn user_for(attributes: &Attributes) -> String {
        // token items: the token_id (argon2 PHC string) is unique; password: "password".
        match (attributes.get("type").map(String::as_str), attributes.get("token_id")) {
            (Some("token"), Some(id)) => format!("token:{id}"),
            (Some(t), _) => t.to_owned(),
            _ => serde_json::to_string(attributes).unwrap_or_default(),
        }
    }

    fn entry(&self, user: &str) -> Result<keyring::Entry> {
        Ok(keyring::Entry::new(&self.service, user)?)
    }

    fn read_index(&self) -> Result<Vec<Attributes>> {
        match self.entry(INDEX_USER)?.get_password() {
            Ok(s) => Ok(serde_json::from_str(&s)?),
            Err(keyring::Error::NoEntry) => Ok(vec![]),
            Err(e) => Err(e.into()),
        }
    }

    fn write_index(&self, index: &[Attributes]) -> Result<()> {
        self.entry(INDEX_USER)?
            .set_password(&serde_json::to_string(index)?)?;
        Ok(())
    }
}

fn matches(item: &Attributes, query: &Attributes) -> bool {
    query.iter().all(|(k, v)| item.get(k) == Some(v))
}

impl Backend for OsKeyring {
    fn put(&self, _label: &str, attributes: &Attributes, secret: &[u8]) -> Result<()> {
        let _g = self.lock.lock().unwrap();
        self.entry(&Self::user_for(attributes))?.set_secret(secret)?;
        let mut index = self.read_index()?;
        if !index.contains(attributes) {
            index.push(attributes.clone());
            self.write_index(&index)?;
        }
        Ok(())
    }

    fn search(&self, attributes: &Attributes) -> Result<Vec<Item>> {
        let _g = self.lock.lock().unwrap();
        let mut out = Vec::new();
        for attrs in self.read_index()?.into_iter().filter(|a| matches(a, attributes)) {
            match self.entry(&Self::user_for(&attrs))?.get_secret() {
                Ok(secret) => out.push(Item {
                    attributes: attrs,
                    secret,
                }),
                Err(keyring::Error::NoEntry) => {}
                Err(e) => return Err(e.into()),
            }
        }
        Ok(out)
    }

    fn delete(&self, attributes: &Attributes) -> Result<()> {
        let _g = self.lock.lock().unwrap();
        let mut index = self.read_index()?;
        for attrs in index.iter().filter(|a| matches(a, attributes)) {
            match self.entry(&Self::user_for(attrs))?.delete_credential() {
                Ok(()) | Err(keyring::Error::NoEntry) => {}
                Err(e) => return Err(e.into()),
            }
        }
        index.retain(|a| !matches(a, attributes));
        self.write_index(&index)
    }

    fn name(&self) -> &'static str {
        if cfg!(target_os = "macos") {
            "macOS Keychain"
        } else {
            "Windows Credential Manager"
        }
    }
}
