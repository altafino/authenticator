//! Linux backend via `oo7` (same library upstream uses): host Secret Service
//! over D-Bus, or the portal-unlocked file keyring when running in a flatpak.

use anyhow::Result;

use super::{Attributes, Backend, Item};

pub struct Oo7Backend {
    rt: tokio::runtime::Runtime,
    keyring: oo7::Keyring,
}

impl Oo7Backend {
    pub fn new() -> Result<Self> {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        let keyring = rt.block_on(async {
            let k = oo7::Keyring::new().await?;
            k.unlock().await?;
            Ok::<_, oo7::Error>(k)
        })?;
        Ok(Self { rt, keyring })
    }

    /// Load a specific file keyring (used by the Tier 2 spike on copies).
    pub fn from_keyring(keyring: oo7::Keyring) -> Result<Self> {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        Ok(Self { rt, keyring })
    }
}

impl Backend for Oo7Backend {
    fn put(&self, label: &str, attributes: &Attributes, secret: &[u8]) -> Result<()> {
        self.rt.block_on(
            self.keyring
                .create_item(label, attributes, secret.to_vec(), true),
        )?;
        Ok(())
    }

    fn search(&self, attributes: &Attributes) -> Result<Vec<Item>> {
        self.rt.block_on(async {
            let mut out = Vec::new();
            for item in self.keyring.search_items(attributes).await? {
                if item.is_locked().await? {
                    item.unlock().await?;
                }
                out.push(Item {
                    attributes: item.attributes().await?.into_iter().collect(),
                    secret: item.secret().await?.to_vec(),
                });
            }
            Ok(out)
        })
    }

    fn delete(&self, attributes: &Attributes) -> Result<()> {
        self.rt.block_on(self.keyring.delete(attributes))?;
        Ok(())
    }

    fn name(&self) -> &'static str {
        match self.keyring {
            oo7::Keyring::File(_) => "oo7 file keyring (portal)",
            oo7::Keyring::DBus(_) => "Secret Service (D-Bus)",
        }
    }
}
