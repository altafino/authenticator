//! Secret storage with GNOME Authenticator's exact item layout.
//!
//! Logic ported from GNOME Authenticator `src/models/keyring.rs`
//! (GPL-3.0-or-later):
//! - token items: attributes `{application, type: "token", token_id}`,
//!   secret = `hex(base32 secret string)`;
//! - `token_id = argon2::hash_encoded(secret, 64 random bytes, Config::default())`;
//! - password item: attributes `{application, type: "password"}`,
//!   secret = argon2 PHC string, checked with `argon2::verify_encoded`.
//!
//! Platform backends only implement attribute-keyed put/search/delete.

use std::collections::BTreeMap;

use anyhow::{Context, Result};
use rand::Rng;

pub mod memory;
#[cfg(target_os = "linux")]
pub mod gnome_flatpak;
#[cfg(target_os = "linux")]
pub mod oo7_backend;
#[cfg(any(target_os = "macos", target_os = "windows"))]
pub mod os_keyring;

/// Upstream's application id; used as the `application` attribute so a host
/// (non-flatpak) GNOME Authenticator and this app see the same items.
pub const GNOME_APP_ID: &str = "com.belmoussaoui.Authenticator";

pub type Attributes = BTreeMap<String, String>;

pub struct Item {
    pub attributes: Attributes,
    pub secret: Vec<u8>,
}

/// Minimal attribute-addressed secret store.
pub trait Backend: Send + Sync {
    /// Create or replace the item with exactly these attributes.
    fn put(&self, label: &str, attributes: &Attributes, secret: &[u8]) -> Result<()>;
    /// All items whose attributes contain every pair in `attributes`.
    fn search(&self, attributes: &Attributes) -> Result<Vec<Item>>;
    fn delete(&self, attributes: &Attributes) -> Result<()>;
    fn name(&self) -> &'static str;
}

pub struct SecretStore {
    backend: Box<dyn Backend>,
    application: String,
}

/// Same as upstream `encode_argon2`: 64-byte random salt, `Config::default()`.
pub fn encode_argon2(secret: &str) -> Result<String> {
    let mut salt = [0u8; 64];
    rand::rng().fill_bytes(&mut salt);
    Ok(argon2::hash_encoded(
        secret.as_bytes(),
        &salt,
        &argon2::Config::default(),
    )?)
}

/// True when `token_id` (an argon2 PHC string) was derived from `secret`.
/// Lets an import re-attach a secret to an existing DB row exactly.
pub fn token_id_matches(token_id: &str, secret: &str) -> bool {
    argon2::verify_encoded(token_id, secret.as_bytes()).unwrap_or(false)
}

impl SecretStore {
    pub fn new(backend: Box<dyn Backend>, application: impl Into<String>) -> Self {
        Self {
            backend,
            application: application.into(),
        }
    }

    /// Platform default: oo7 on Linux (Secret Service on the host, portal +
    /// file keyring inside a flatpak), OS keychain on macOS/Windows.
    pub fn platform_default() -> Result<Self> {
        // Test/automation only: never touch the real OS secret store.
        if std::env::var("AUTHENTICATOR_SECRET_BACKEND").as_deref() == Ok("memory") {
            return Ok(Self::new(Box::new(memory::MemoryBackend::default()), GNOME_APP_ID));
        }
        #[cfg(target_os = "linux")]
        let backend: Box<dyn Backend> = Box::new(oo7_backend::Oo7Backend::new()?);
        #[cfg(any(target_os = "macos", target_os = "windows"))]
        let backend: Box<dyn Backend> = Box::new(os_keyring::OsKeyring::new("com.altafino.authenticator"));
        #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
        let backend: Box<dyn Backend> = anyhow::bail!("no secret store on this platform");
        Ok(Self::new(backend, GNOME_APP_ID))
    }

    /// Platform backend with a custom `application` attribute (CI round-trip tests).
    pub fn platform_with_application(application: &str) -> Result<Self> {
        let mut s = Self::platform_default()?;
        s.application = application.to_owned();
        Ok(s)
    }

    pub fn backend_name(&self) -> &'static str {
        self.backend.name()
    }

    fn attrs(&self, pairs: &[(&str, &str)]) -> Attributes {
        let mut a = Attributes::new();
        a.insert("application".into(), self.application.clone());
        for (k, v) in pairs {
            a.insert((*k).into(), (*v).into());
        }
        a
    }

    fn token_attrs(&self, token_id: &str) -> Attributes {
        self.attrs(&[("type", "token"), ("token_id", token_id)])
    }

    /// Store a base32 secret; returns the new token_id (upstream `store`).
    pub fn store_token(&self, label: &str, token: &str) -> Result<String> {
        let token_id = encode_argon2(token)?;
        self.store_token_with_id(label, &token_id, token)?;
        Ok(token_id)
    }

    /// Store a secret under an existing token_id (used to adopt DB rows).
    pub fn store_token_with_id(&self, label: &str, token_id: &str, token: &str) -> Result<()> {
        self.backend.put(
            label,
            &self.token_attrs(token_id),
            hex::encode(token.as_bytes()).as_bytes(),
        )
    }

    pub fn token(&self, token_id: &str) -> Result<Option<String>> {
        let items = self.backend.search(&self.token_attrs(token_id))?;
        match items.first() {
            Some(item) => Ok(Some(decode_token(&item.secret)?)),
            None => Ok(None),
        }
    }

    pub fn remove_token(&self, token_id: &str) -> Result<()> {
        self.backend.delete(&self.token_attrs(token_id))
    }

    /// Upstream `token_exists`: exact string compare against every stored token.
    pub fn token_exists(&self, token: &str) -> Result<bool> {
        for item in self.backend.search(&self.attrs(&[("type", "token")]))? {
            if decode_token(&item.secret)? == token {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// All stored tokens as (token_id, secret). Used for dedupe and export.
    pub fn all_tokens(&self) -> Result<Vec<(String, String)>> {
        let mut out = Vec::new();
        for item in self.backend.search(&self.attrs(&[("type", "token")]))? {
            if let Some(id) = item.attributes.get("token_id") {
                out.push((id.clone(), decode_token(&item.secret)?));
            }
        }
        Ok(out)
    }

    pub fn has_password(&self) -> Result<bool> {
        Ok(!self
            .backend
            .search(&self.attrs(&[("type", "password")]))
            .unwrap_or_default()
            .is_empty())
    }

    pub fn set_password(&self, password: &str) -> Result<()> {
        let encoded = encode_argon2(password)?;
        self.backend.put(
            "Authenticator password",
            &self.attrs(&[("type", "password")]),
            encoded.as_bytes(),
        )
    }

    /// Store an already-hashed (argon2 PHC) password, e.g. adopted from GNOME Authenticator.
    pub fn put_raw_password_hash(&self, encoded: &str) -> Result<()> {
        if !encoded.starts_with("$argon2") {
            anyhow::bail!("not an argon2 PHC string");
        }
        self.backend.put(
            "Authenticator password",
            &self.attrs(&[("type", "password")]),
            encoded.as_bytes(),
        )
    }

    pub fn reset_password(&self) -> Result<()> {
        self.backend.delete(&self.attrs(&[("type", "password")]))
    }

    pub fn is_current_password(&self, password: &str) -> Result<bool> {
        let items = self.backend.search(&self.attrs(&[("type", "password")]))?;
        match items.first() {
            Some(item) => {
                let encoded = std::str::from_utf8(&item.secret).context("password not utf-8")?;
                Ok(argon2::verify_encoded(encoded, password.as_bytes())?)
            }
            None => Ok(false),
        }
    }
}

fn decode_token(secret: &[u8]) -> Result<String> {
    Ok(String::from_utf8(hex::decode(secret)?)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store() -> SecretStore {
        SecretStore::new(Box::new(memory::MemoryBackend::default()), GNOME_APP_ID)
    }

    #[test]
    fn token_roundtrip_and_layout() {
        let s = store();
        let id = s.store_token("Example - alice", "JBSWY3DPEHPK3PXP").unwrap();
        assert!(id.starts_with("$argon2id$v=19$m=19456,t=2,p=1$"), "{id}");
        assert!(token_id_matches(&id, "JBSWY3DPEHPK3PXP"));
        assert!(!token_id_matches(&id, "JBSWY3DPEHPK3PXQ"));
        assert_eq!(s.token(&id).unwrap().as_deref(), Some("JBSWY3DPEHPK3PXP"));
        assert!(s.token_exists("JBSWY3DPEHPK3PXP").unwrap());
        s.remove_token(&id).unwrap();
        assert_eq!(s.token(&id).unwrap(), None);
    }

    #[test]
    fn password() {
        let s = store();
        assert!(!s.has_password().unwrap());
        s.set_password("hunter2").unwrap();
        assert!(s.has_password().unwrap());
        assert!(s.is_current_password("hunter2").unwrap());
        assert!(!s.is_current_password("nope").unwrap());
        s.reset_password().unwrap();
        assert!(!s.has_password().unwrap());
    }
}
