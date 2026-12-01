//! In-memory backend for tests.

use std::sync::Mutex;

use anyhow::Result;

use super::{Attributes, Backend, Item};

#[derive(Default)]
pub struct MemoryBackend {
    items: Mutex<Vec<(Attributes, Vec<u8>)>>,
}

fn matches(item: &Attributes, query: &Attributes) -> bool {
    query.iter().all(|(k, v)| item.get(k) == Some(v))
}

impl Backend for MemoryBackend {
    fn put(&self, _label: &str, attributes: &Attributes, secret: &[u8]) -> Result<()> {
        let mut items = self.items.lock().unwrap();
        items.retain(|(a, _)| a != attributes);
        items.push((attributes.clone(), secret.to_vec()));
        Ok(())
    }

    fn search(&self, attributes: &Attributes) -> Result<Vec<Item>> {
        Ok(self
            .items
            .lock()
            .unwrap()
            .iter()
            .filter(|(a, _)| matches(a, attributes))
            .map(|(a, s)| Item {
                attributes: a.clone(),
                secret: s.clone(),
            })
            .collect())
    }

    fn delete(&self, attributes: &Attributes) -> Result<()> {
        self.items
            .lock()
            .unwrap()
            .retain(|(a, _)| !matches(a, attributes));
        Ok(())
    }

    fn name(&self) -> &'static str {
        "memory"
    }
}
