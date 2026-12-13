//! The networks the board remembers, newest first, in the secrets ([`KEY`]): the encrypted NVS
//! on a board. Their passwords never reach a log.

use std::fmt;

use femtochess_platform::Secrets;
use serde::{Deserialize, Serialize};

/// Where the networks are kept among the secrets.
pub const KEY: &str = "wifi";

/// At most this many networks are remembered (home, a club…).
const MAX: usize = 5;

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Known {
    pub ssid: String,
    pub password: String,
}

impl fmt::Debug for Known {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Known")
            .field("ssid", &self.ssid)
            .finish_non_exhaustive()
    }
}

/// The remembered networks; none if the secret is missing or unreadable.
pub fn load(secrets: &dyn Secrets) -> Vec<Known> {
    secrets
        .get(KEY)
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

fn store(secrets: &mut dyn Secrets, known: &[Known]) -> std::io::Result<()> {
    if known.is_empty() {
        return secrets.remove(KEY);
    }
    let text = serde_json::to_string(known).map_err(std::io::Error::other)?;
    secrets.set(KEY, &text)
}

/// Remembers a network first, with its new password.
pub fn remember(secrets: &mut dyn Secrets, ssid: &str, password: &str) -> std::io::Result<()> {
    let mut known = load(secrets);
    known.retain(|k| k.ssid != ssid);
    known.insert(
        0,
        Known {
            ssid: ssid.to_string(),
            password: password.to_string(),
        },
    );
    known.truncate(MAX);
    store(secrets, &known)
}

pub fn forget(secrets: &mut dyn Secrets, ssid: &str) -> std::io::Result<()> {
    let mut known = load(secrets);
    known.retain(|k| k.ssid != ssid);
    store(secrets, &known)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::collections::HashMap;

    #[derive(Default)]
    pub(crate) struct Memory(pub(crate) HashMap<String, String>);

    impl Secrets for Memory {
        fn get(&self, key: &str) -> Option<String> {
            self.0.get(key).cloned()
        }
        fn set(&mut self, key: &str, value: &str) -> std::io::Result<()> {
            self.0.insert(key.into(), value.into());
            Ok(())
        }
        fn remove(&mut self, key: &str) -> std::io::Result<()> {
            self.0.remove(key);
            Ok(())
        }
    }

    #[test]
    fn remembers_the_newest_first_and_forgets() {
        let mut secrets = Memory::default();
        assert!(load(&secrets).is_empty());
        for (ssid, password) in [("Home", "one"), ("Club", "two"), ("Home", "three")] {
            remember(&mut secrets, ssid, password).expect("stored");
        }
        let known = load(&secrets);
        assert_eq!(
            known
                .iter()
                .map(|k| (k.ssid.as_str(), k.password.as_str()))
                .collect::<Vec<_>>(),
            [("Home", "three"), ("Club", "two")]
        );
        assert!(
            !format!("{known:?}").contains("three"),
            "no password in logs"
        );
        forget(&mut secrets, "Home").expect("stored");
        forget(&mut secrets, "Club").expect("stored");
        assert!(secrets.0.is_empty());
    }
}
