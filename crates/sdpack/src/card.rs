//! The card's own record of its content, `femtochess/pack.json`: plain and unsigned, written by
//! the web installer and, after an update, by the board.

// Outside data: an index is one that was checked.
#![cfg_attr(not(test), warn(clippy::indexing_slicing, clippy::string_slice))]

use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use crate::Error;
use crate::manifest::{Manifest, Raw, from_json, to_json};

/// Where the card keeps its record, from its root.
pub const CARD_RECORD: &str = "femtochess/pack.json";

/// The card's record: the manifest it was filled from, and the items of it the card holds. As
/// JSON, the manifest's own fields with `"installed": [item ids]` next to them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CardRecord {
    pub manifest: Manifest,
    /// The ids of the manifest's items on the card, in the manifest's order.
    pub installed: Vec<String>,
}

#[derive(Serialize, Deserialize)]
struct RawRecord {
    #[serde(flatten)]
    manifest: Raw,
    #[serde(default)]
    installed: Vec<String>,
}

impl CardRecord {
    /// The record of a card filled with `installed`, items of `manifest` (any others are left
    /// out: the manifest knows nothing of them).
    pub fn new<S: AsRef<str>>(manifest: Manifest, installed: &[S]) -> CardRecord {
        let installed: HashSet<&str> = installed.iter().map(AsRef::as_ref).collect();
        let installed = manifest
            .items
            .iter()
            .filter(|item| installed.contains(item.id.as_str()))
            .map(|item| item.id.clone())
            .collect();
        CardRecord {
            manifest,
            installed,
        }
    }

    /// Reads the card's record. Ids its manifest does not have are dropped: the record describes
    /// the card, it does not command it.
    pub fn parse(json: &[u8]) -> Result<CardRecord, Error> {
        let raw: RawRecord = from_json(json)?;
        let manifest = Manifest::from_raw(raw.manifest)?;
        Ok(CardRecord::new(manifest, &raw.installed))
    }

    /// The record as JSON, as the installer writes it.
    pub fn to_json(&self) -> Vec<u8> {
        to_json(&RawRecord {
            manifest: self.manifest.to_raw(),
            installed: self.installed.clone(),
        })
    }

    pub fn is_installed(&self, id: &str) -> bool {
        self.installed.iter().any(|installed| installed == id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SD_PACK: &str = include_str!("../../../tools/installer/sd-pack.json");

    #[test]
    fn reads_and_writes_the_record() {
        let manifest = Manifest::parse(SD_PACK.as_bytes()).unwrap_or_else(|e| panic!("{e}"));
        let record = CardRecord::new(manifest.clone(), &["voice-fr", "openings", "nowhere"]);
        assert_eq!(
            record.installed,
            ["openings", "voice-fr"],
            "the manifest's order, its ids"
        );
        let json = record.to_json();
        let text = String::from_utf8_lossy(&json);
        assert!(text.starts_with("{\n  \"version\": 1,\n"), "{text}");
        assert!(
            text.ends_with("  \"installed\": [\n    \"openings\",\n    \"voice-fr\"\n  ]\n}\n")
        );
        let back = CardRecord::parse(&json).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(back, record);
        assert_eq!(back.manifest, manifest);
        assert!(back.is_installed("voice-fr") && !back.is_installed("voice-de"));
    }

    #[test]
    fn reads_the_installers_record() {
        // As the installer's JavaScript writes it: `{ ...manifest, installed }`.
        let mut value: serde_json::Value =
            serde_json::from_str(SD_PACK).unwrap_or_else(|e| panic!("{e}"));
        if let Some(object) = value.as_object_mut() {
            object.insert(
                "installed".into(),
                serde_json::json!(["books", "gone", "books"]),
            );
        }
        let record =
            CardRecord::parse(value.to_string().as_bytes()).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(record.installed, ["books"], "once, and only the manifest's");
        assert_eq!(record.manifest.schema, 1);
    }

    #[test]
    fn a_manifest_alone_is_a_record_of_nothing_installed() {
        let record = CardRecord::parse(SD_PACK.as_bytes()).unwrap_or_else(|e| panic!("{e}"));
        assert!(record.installed.is_empty());
    }

    #[test]
    fn refuses_a_record_that_is_not_one() {
        assert!(matches!(CardRecord::parse(b"{}"), Err(Error::Json(_))));
        assert!(matches!(
            CardRecord::parse(b"not json"),
            Err(Error::Json(_))
        ));
        let newer = SD_PACK.replacen("\"version\": 1", "\"schema\": 9", 1);
        assert_eq!(CardRecord::parse(newer.as_bytes()), Err(Error::Schema(9)));
    }
}
