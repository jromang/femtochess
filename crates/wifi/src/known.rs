//! The networks the board remembers, newest first, in the secrets ([`KEY`]): the NVS on a
//! board. Their passwords never reach a log.

use std::fmt;

use femtochess_platform::Secrets;
use log::warn;
use serde::{Deserialize, Serialize};

/// Where the networks are kept among the secrets: a list in JSON.
pub const KEY: &str = "wifi";
/// Where a damaged list goes, once another takes its place.
pub const DAMAGED: &str = "wifi.bad";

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

/// The remembered networks: those that can be read.
pub fn load(secrets: &dyn Secrets) -> Vec<Known> {
    let Some(text) = secrets.get(KEY) else {
        return Vec::new();
    };
    let (known, whole) = read(&text);
    if !whole {
        // Not what is wrong: it may quote a password.
        warn!("Wi-Fi: the networks kept are damaged, {} read", known.len());
    }
    known
}

/// The networks of the list that can be read, and whether they all can.
fn read(text: &str) -> (Vec<Known>, bool) {
    let Ok(entries) = serde_json::from_str::<Vec<serde_json::Value>>(text) else {
        return (Vec::new(), false);
    };
    let count = entries.len();
    let known: Vec<Known> = entries
        .into_iter()
        .filter_map(|entry| serde_json::from_value(entry).ok())
        .collect();
    let whole = known.len() == count;
    (known, whole)
}

/// The networks to change, a damaged list kept aside.
fn take(secrets: &mut dyn Secrets) -> std::io::Result<Vec<Known>> {
    let Some(text) = secrets.get(KEY) else {
        return Ok(Vec::new());
    };
    let (known, whole) = read(&text);
    if !whole {
        warn!("Wi-Fi: the networks kept are damaged, set aside as {DAMAGED}");
        secrets.set(DAMAGED, &text)?;
    }
    Ok(known)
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
    let mut known = take(secrets)?;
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
    let mut known = take(secrets)?;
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

    /// As 0.2.0 and the releases after it wrote it.
    #[test]
    fn the_releases_list_is_read_and_written_the_same() {
        let released =
            r#"[{"ssid":"Café [5G]","password":"a \"b\""},{"ssid":"Open","password":""}]"#;
        let mut secrets = Memory::default();
        secrets.set(KEY, released).expect("stored");
        assert_eq!(load(&secrets).len(), 2);
        remember(&mut secrets, "Café [5G]", "a \"b\"").expect("stored");
        assert_eq!(secrets.get(KEY).as_deref(), Some(released));
    }

    /// The networks that can be read stay, and the damaged list is kept when it is replaced.
    #[test]
    fn a_damaged_list_is_kept_aside() {
        let damaged = r#"[{"ssid":"Home","password":"one"},{"ssid":"Club"}]"#;
        let mut secrets = Memory::default();
        secrets.set(KEY, damaged).expect("stored");
        assert_eq!(load(&secrets).len(), 1);
        assert_eq!(secrets.get(DAMAGED), None);
        remember(&mut secrets, "Work", "two").expect("stored");
        assert_eq!(secrets.get(DAMAGED).as_deref(), Some(damaged));
        let known = load(&secrets);
        let names: Vec<&str> = known.iter().map(|k| k.ssid.as_str()).collect();
        assert_eq!(names, ["Work", "Home"]);
    }
}
