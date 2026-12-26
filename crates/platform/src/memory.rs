//! What needs no hardware: kept in memory, for the runs that leave the real ones alone and for the
//! tests.

use std::collections::BTreeMap;
use std::fmt;
use std::io;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use crate::Secrets;

/// Secrets in memory, which their clones share: gone with the last of them.
#[derive(Clone, Default)]
pub struct MemorySecrets(Arc<Mutex<BTreeMap<String, String>>>);

impl MemorySecrets {
    fn kept(&self) -> MutexGuard<'_, BTreeMap<String, String>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Whether nothing is kept.
    pub fn is_empty(&self) -> bool {
        self.kept().is_empty()
    }
}

/// Their names only.
impl fmt::Debug for MemorySecrets {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_set().entries(self.kept().keys()).finish()
    }
}

impl Secrets for MemorySecrets {
    fn get(&self, key: &str) -> Option<String> {
        self.kept().get(key).cloned()
    }

    fn set(&mut self, key: &str, value: &str) -> io::Result<()> {
        self.kept().insert(key.into(), value.into());
        Ok(())
    }

    fn remove(&mut self, key: &str) -> io::Result<()> {
        self.kept().remove(key);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clones_share_the_secrets_and_debug_hides_them() {
        let mut secrets = MemorySecrets::default();
        secrets.clone().set("token", "lio_new").expect("kept");
        assert_eq!(secrets.get("token").as_deref(), Some("lio_new"));
        assert_eq!(format!("{secrets:?}"), r#"{"token"}"#);
        secrets.remove("token").expect("removed");
        assert!(secrets.is_empty());
    }
}
