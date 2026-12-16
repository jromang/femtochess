//! Secrets kept in memory only.

use std::collections::HashMap;

/// Secrets kept in memory: the scripted runs leave the real ones alone.
#[derive(Debug, Default)]
pub struct MemorySecrets(HashMap<String, String>);

impl femtochess_platform::Secrets for MemorySecrets {
    fn get(&self, key: &str) -> Option<String> {
        self.0.get(key).cloned()
    }

    fn set(&mut self, key: &str, value: &str) -> std::io::Result<()> {
        self.0.insert(key.to_string(), value.to_string());
        Ok(())
    }

    fn remove(&mut self, key: &str) -> std::io::Result<()> {
        self.0.remove(key);
        Ok(())
    }
}
