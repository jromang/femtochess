//! The manifest: what a release holds (the firmware, the card's items and their files), read and
//! written as JSON, checked as it is read.

// Outside data: an index is one that was checked.
#![cfg_attr(not(test), warn(clippy::indexing_slicing, clippy::string_slice))]

use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use crate::{Error, Trusted, Version, keys};

/// The newest schema this build reads and writes.
pub const SCHEMA: u32 = 2;

/// The longest manifest read, and the longest record of a card: the releases' are some 30 KB.
pub const LONGEST: usize = 1 << 20;

/// The card's folders an update never touches: the user's (settings, games, openings, Syzygy tables, the
/// vintage machines' ROMs) and the updater's own (the card's record, the firmware's download). A
/// manifest listing a file there is refused.
pub const KEPT_OFF: [&str; 7] = [
    "config/",
    "games/",
    "repertoires/",
    "tablebases/",
    "engines/retro/",
    "femtochess/",
    "update/",
];

/// A release (schema 2), or the installer's first `sd-pack.json` (schema 1, card content only).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Manifest {
    pub schema: u32,
    /// The release's version; none in schema 1.
    pub release: Option<Version>,
    /// The set of release keys it is signed with ([`keys::KEY_SET`]); the first without it.
    pub keys: Option<u32>,
    pub comment: Option<String>,
    /// The application image, when the release has one.
    pub firmware: Option<Firmware>,
    pub items: Vec<Item>,
}

/// A board's application image.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Firmware {
    /// The board it is for (`corep4x`).
    pub board: String,
    pub version: Version,
    pub url: String,
    pub size: u64,
    /// In lowercase hexadecimal.
    pub sha256: String,
}

/// What the card can hold, chosen as a whole: Maia's weights, the books, a language's voices…
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Item {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub detail: String,
    /// Chosen by default in the installer.
    #[serde(default)]
    pub default: bool,
    pub files: Vec<File>,
}

/// A file of the card, at its path from the card's root, downloaded from one URL or joined from
/// parts.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct File {
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub join: Option<Join>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parts: Vec<String>,
    pub size: u64,
    /// In lowercase hexadecimal.
    pub sha256: String,
}

/// How a file's parts are joined.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Join {
    /// Tab-separated lists: the first part's header line once, then each part without its own
    /// (the installer's `joinTsv`, `tools/installer/fill-card.py`).
    Tsv,
}

/// Where a file comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source<'a> {
    Url(&'a str),
    Parts { join: Join, parts: &'a [String] },
}

impl File {
    pub fn source(&self) -> Source<'_> {
        match (&self.url, self.join) {
            (Some(url), _) => Source::Url(url),
            (None, Some(join)) => Source::Parts {
                join,
                parts: &self.parts,
            },
            // Refused when the manifest is read.
            (None, None) => Source::Parts {
                join: Join::Tsv,
                parts: &[],
            },
        }
    }
}

/// The JSON as it is: both schemas' fields, unknown ones ignored (a later schema 2 may add some).
#[derive(Serialize, Deserialize)]
pub(crate) struct Raw {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    schema: Option<u32>,
    /// Schema 1's name for it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    version: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    release: Option<Version>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    keys: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    comment: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    firmware: Option<Firmware>,
    items: Vec<Item>,
}

impl Manifest {
    /// Reads and checks a manifest (`latest.json`, `sd-pack.json`). Unsigned: a manifest from the
    /// network goes through [`Manifest::verified`].
    pub fn parse(json: &[u8]) -> Result<Manifest, Error> {
        Manifest::from_raw(from_json(json)?)
    }

    /// Checks `signature` (`latest.json.sig`: 64 raw bytes) over `json`'s exact bytes with the
    /// keys `trusted`, then reads it: the manifest and whose key signed it.
    pub fn verified(
        json: &[u8],
        signature: &[u8],
        trusted: Trusted,
    ) -> Result<(Manifest, keys::Signer), Error> {
        let signer = keys::verify(json, signature, trusted).map_err(|e| later_keys(json, e))?;
        Ok((Manifest::parse(json)?, signer))
    }

    /// The manifest as JSON, indented by two spaces as `sd-pack.json` is, ending with a newline.
    pub fn to_json(&self) -> Vec<u8> {
        to_json(&self.to_raw())
    }

    pub fn item(&self, id: &str) -> Option<&Item> {
        self.items.iter().find(|item| item.id == id)
    }

    pub(crate) fn from_raw(raw: Raw) -> Result<Manifest, Error> {
        let schema = match (raw.schema, raw.version) {
            (Some(schema), _) => schema,
            (None, Some(1)) => 1,
            (None, Some(other)) => return Err(Error::Schema(other)),
            (None, None) => return Err(Error::Invalid("no schema".into())),
        };
        match schema {
            1 if raw.release.is_some() || raw.firmware.is_some() => {
                return Err(Error::Invalid(
                    "schema 1 has neither release nor firmware".into(),
                ));
            }
            1 => {}
            2 if raw.release.is_none() => {
                return Err(Error::Invalid("schema 2 without a release".into()));
            }
            2 => {}
            other => return Err(Error::Schema(other)),
        }
        let manifest = Manifest {
            schema,
            release: raw.release,
            keys: raw.keys,
            comment: raw.comment,
            firmware: raw.firmware,
            items: raw.items,
        };
        manifest.check()?;
        Ok(manifest)
    }

    pub(crate) fn to_raw(&self) -> Raw {
        let (schema, version) = match self.schema {
            1 => (None, Some(1)),
            schema => (Some(schema), None),
        };
        Raw {
            schema,
            version,
            release: self.release.clone(),
            keys: self.keys,
            comment: self.comment.clone(),
            firmware: self.firmware.clone(),
            items: self.items.clone(),
        }
    }

    /// What the JSON's shape cannot say: hashes, URLs, paths, one of each id and path.
    fn check(&self) -> Result<(), Error> {
        let invalid = |what: String| Err(Error::Invalid(what));
        if let Some(firmware) = &self.firmware {
            if firmware.board.is_empty() {
                return invalid("the firmware has no board".into());
            }
            if !url(&firmware.url) {
                return invalid(format!("the firmware's URL {:?}", firmware.url));
            }
            if !sha256(&firmware.sha256) {
                return invalid(format!("the firmware's SHA-256 {:?}", firmware.sha256));
            }
        }
        let mut ids = HashSet::new();
        // FAT is blind to case: two paths that differ only by it are the same file.
        let mut paths = HashSet::new();
        for item in &self.items {
            if item.id.is_empty() || !ids.insert(item.id.as_str()) {
                return invalid(format!("item id {:?} empty or twice", item.id));
            }
            for file in &item.files {
                let path = &file.path;
                if let Some(why) = bad_path(path) {
                    return invalid(format!("{}: {path:?} {why}", item.id));
                }
                if !paths.insert(path.to_ascii_lowercase()) {
                    return invalid(format!("{path} twice"));
                }
                let sourced = match (&file.url, file.join) {
                    (Some(link), None) => file.parts.is_empty() && url(link),
                    (None, Some(_)) => !file.parts.is_empty() && file.parts.iter().all(|p| url(p)),
                    _ => false,
                };
                if !sourced {
                    return invalid(format!("{path}: a URL, or parts and their join"));
                }
                if !sha256(&file.sha256) {
                    return invalid(format!("{path}: SHA-256 {:?}", file.sha256));
                }
            }
        }
        Ok(())
    }
}

/// Why a manifest's signature is refused, `refused` unless it says that a later set of keys made it.
/// Nobody vouches for what it says: it only changes what the player is told.
fn later_keys(json: &[u8], refused: Error) -> Error {
    #[derive(Deserialize)]
    struct Signed {
        keys: Option<u32>,
    }
    match from_json(json) {
        Ok(Signed { keys: Some(set) }) if set > keys::KEY_SET => Error::Keys(set),
        _ => refused,
    }
}

/// Reads JSON of a length a manifest may have.
pub(crate) fn from_json<T: serde::de::DeserializeOwned>(json: &[u8]) -> Result<T, Error> {
    if json.len() > LONGEST {
        return Err(Error::TooLong(json.len()));
    }
    serde_json::from_slice(json).map_err(|e| Error::Json(e.to_string()))
}

pub(crate) fn to_json<T: Serialize>(value: &T) -> Vec<u8> {
    let mut json = serde_json::to_vec_pretty(value).unwrap_or_default();
    json.push(b'\n');
    json
}

/// What is wrong with a file's path, if anything: it must be relative, in `/`-separated folders
/// FAT can hold, outside [`KEPT_OFF`].
fn bad_path(path: &str) -> Option<&'static str> {
    if path.is_empty() || path.len() > 240 {
        return Some("is empty or too long");
    }
    if path
        .chars()
        .any(|c| c.is_control() || matches!(c, '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|'))
    {
        return Some("has a character FAT refuses");
    }
    if path
        .split('/')
        .any(|name| name.is_empty() || name == "." || name == ".." || name.ends_with([' ', '.']))
    {
        return Some("is not a plain relative path");
    }
    let lower = path.to_ascii_lowercase();
    if KEPT_OFF.iter().any(|folder| lower.starts_with(folder)) {
        return Some("is in a folder updates never touch");
    }
    None
}

fn url(text: &str) -> bool {
    let rest = text
        .strip_prefix("https://")
        .or_else(|| text.strip_prefix("http://"));
    rest.is_some_and(|rest| !rest.is_empty() && !rest.contains(char::is_whitespace))
}

fn sha256(text: &str) -> bool {
    text.len() == 64 && text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The installer's file, as it is in the repository.
    const SD_PACK: &str = include_str!("../../../tools/installer/sd-pack.json");

    fn release() -> &'static str {
        r#"{
  "schema": 2,
  "release": "0.2.0",
  "firmware": {
    "board": "corep4x",
    "version": "0.2.0",
    "url": "https://example.org/femtochess-0.2.0.bin",
    "size": 13885488,
    "sha256": "1111111111111111111111111111111111111111111111111111111111111111"
  },
  "items": [
    {
      "id": "openings",
      "title": "Opening names",
      "detail": "ECO codes",
      "default": true,
      "files": [
        {
          "path": "books/openings.tsv",
          "join": "tsv",
          "parts": [
            "https://example.org/a.tsv",
            "https://example.org/b.tsv"
          ],
          "size": 395025,
          "sha256": "2222222222222222222222222222222222222222222222222222222222222222"
        }
      ]
    },
    {
      "id": "gaia",
      "title": "Gaia's network",
      "detail": "the strong engine",
      "default": true,
      "files": [
        {
          "path": "engines/gaia/gaianet-p4b-n800.bin",
          "url": "https://example.org/gaianet-p4b-n800.bin",
          "size": 3249264,
          "sha256": "3333333333333333333333333333333333333333333333333333333333333333"
        }
      ]
    }
  ]
}
"#
    }

    #[test]
    fn a_manifest_of_megabytes_is_not_read() {
        let mut json = release().as_bytes().to_vec();
        json.resize(LONGEST, b' ');
        assert!(Manifest::parse(&json).is_ok());
        json.push(b' ');
        assert_eq!(Manifest::parse(&json), Err(Error::TooLong(LONGEST + 1)));
    }

    #[test]
    fn reads_the_installers_file_schema_1() {
        let pack = Manifest::parse(SD_PACK.as_bytes()).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(pack.schema, 1);
        assert_eq!(pack.release, None);
        assert_eq!(pack.firmware, None);
        let int8 = pack.item("maia3-5m-int8").expect("Maia in int8");
        assert!(int8.default);
        assert_eq!(
            int8.files[0].path,
            "engines/maia3/maia3-5m-int8.safetensors"
        );
        assert!(matches!(int8.files[0].source(), Source::Url(u) if u.starts_with("https://")));
        let openings = &pack.item("openings").expect("opening names").files[0];
        assert!(matches!(
            openings.source(),
            Source::Parts { join: Join::Tsv, parts } if parts.len() == 5
        ));
        assert!(!pack.item("voice-nl").expect("Dutch voices").default);
        let gaia = pack.item("gaia").expect("Gaia's network");
        assert!(gaia.default);
        assert_eq!(gaia.files[0].path, "engines/gaia/gaianet-p4b-n3200.bin");
    }

    #[test]
    fn writes_the_installers_file_back_unchanged() {
        let pack = Manifest::parse(SD_PACK.as_bytes()).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(String::from_utf8_lossy(&pack.to_json()), SD_PACK);
    }

    #[test]
    fn reads_and_writes_a_release_schema_2() {
        let manifest = Manifest::parse(release().as_bytes()).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(manifest.schema, 2);
        assert_eq!(manifest.release, Version::parse("0.2.0").ok());
        let firmware = manifest.firmware.as_ref().expect("a firmware");
        assert_eq!(firmware.board, "corep4x");
        assert_eq!(firmware.version.to_string(), "0.2.0");
        assert_eq!(firmware.size, 13885488);
        assert_eq!(manifest.items.len(), 2);
        assert_eq!(String::from_utf8_lossy(&manifest.to_json()), release());
    }

    #[test]
    fn a_release_without_firmware_is_card_content_only() {
        let mut value: serde_json::Value =
            serde_json::from_str(release()).unwrap_or_else(|e| panic!("{e}"));
        if let Some(object) = value.as_object_mut() {
            object.remove("firmware");
        }
        let manifest =
            Manifest::parse(value.to_string().as_bytes()).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(manifest.firmware, None);
        assert_eq!(manifest.items.len(), 2);
    }

    #[cfg(feature = "software-sha512")]
    #[test]
    fn a_manifest_is_read_once_its_signature_is_good() {
        use ed25519_dalek::{Signer as _, SigningKey};
        let seed = keys::parse_key(include_bytes!("../keys/test.key")).expect("keys/test.key");
        let json = release().as_bytes();
        let signature = SigningKey::from_bytes(&seed).sign(json).to_bytes();
        let (manifest, signer) = Manifest::verified(json, &signature, Trusted::ReleaseAndTest)
            .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(signer, keys::Signer::Test);
        assert_eq!(manifest.items.len(), 2);
        assert_eq!(
            Manifest::verified(json, &signature, Trusted::Release),
            Err(Error::Signature)
        );
        let edited = release().replacen("13885488", "13885489", 1);
        assert_eq!(
            Manifest::verified(edited.as_bytes(), &signature, Trusted::ReleaseAndTest),
            Err(Error::Signature),
            "a modified byte"
        );
        // Signed, but not a manifest this build reads: refused all the same.
        let later = release().replacen("\"schema\": 2", "\"schema\": 3", 1);
        let signature = SigningKey::from_bytes(&seed)
            .sign(later.as_bytes())
            .to_bytes();
        assert_eq!(
            Manifest::verified(later.as_bytes(), &signature, Trusted::ReleaseAndTest),
            Err(Error::Schema(3))
        );
    }

    /// A build whose keys were replaced since tells the player to update by hand, not that the
    /// release is a forgery.
    #[cfg(feature = "software-sha512")]
    #[test]
    fn a_later_set_of_keys_is_told() {
        let refused = |keys: &str| {
            let json = release().replacen("\"schema\": 2,", &format!("\"schema\": 2, {keys}"), 1);
            Manifest::verified(json.as_bytes(), &[7; 64], Trusted::Release)
        };
        assert_eq!(refused("\"keys\": 2,"), Err(Error::Keys(2)));
        for keys in ["", "\"keys\": 1,", "\"keys\": 0,", "\"keys\": \"2\","] {
            assert_eq!(refused(keys), Err(Error::Signature), "{keys}");
        }
    }

    #[test]
    fn unknown_fields_are_ignored() {
        let json = release().replacen("\"schema\": 2,", "\"schema\": 2, \"later\": [1, 2],", 1);
        let manifest = Manifest::parse(json.as_bytes()).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(manifest.items.len(), 2);
    }

    /// The release, changed by `edit` as text: what reading it says.
    fn read_edited(from: &str, to: &str) -> Result<Manifest, Error> {
        let json = release().replacen(from, to, 1);
        assert_ne!(json, release(), "{from:?} is in the test's release");
        Manifest::parse(json.as_bytes())
    }

    #[test]
    fn refuses_other_schemas() {
        assert_eq!(
            read_edited("\"schema\": 2", "\"schema\": 3").err(),
            Some(Error::Schema(3))
        );
        assert_eq!(
            read_edited("\"schema\": 2", "\"schema\": 0").err(),
            Some(Error::Schema(0))
        );
        // `version` is schema 1's: any other number there is not ours.
        assert_eq!(
            read_edited("\"schema\": 2", "\"version\": 2").err(),
            Some(Error::Schema(2))
        );
        assert!(matches!(
            read_edited("\"schema\": 2,", "").err(),
            Some(Error::Invalid(_))
        ));
        assert!(matches!(
            read_edited("\"release\": \"0.2.0\",", "").err(),
            Some(Error::Invalid(_))
        ));
        let v1_with_firmware = release().replacen("\"schema\": 2", "\"version\": 1", 1);
        assert!(matches!(
            Manifest::parse(v1_with_firmware.as_bytes()),
            Err(Error::Invalid(_))
        ));
    }

    #[test]
    fn refuses_what_is_not_json_or_not_a_manifest() {
        for json in [
            "",
            "{",
            "[]",
            "{\"schema\": 2}",
            "{\"schema\": \"2\", \"items\": []}",
        ] {
            assert!(
                matches!(Manifest::parse(json.as_bytes()), Err(Error::Json(_))),
                "{json}"
            );
        }
        assert!(matches!(
            read_edited("\"release\": \"0.2.0\"", "\"release\": \"v0.2\""),
            Err(Error::Json(_))
        ));
        assert!(matches!(
            read_edited("\"join\": \"tsv\"", "\"join\": \"zip\""),
            Err(Error::Json(_))
        ));
    }

    #[test]
    fn refuses_bad_files() {
        let bad = [
            ("\"sha256\": \"2222", "\"sha256\": \"G222"),
            (
                "\"sha256\": \"3333333333333333333333333333333333333333333333333333333333333333\"",
                "\"sha256\": \"33\"",
            ),
            (
                "\"url\": \"https://example.org/gaianet",
                "\"url\": \"ftp://example.org/gaianet",
            ),
            (
                "\"url\": \"https://example.org/femtochess",
                "\"url\": \"example.org/femtochess",
            ),
            ("\"board\": \"corep4x\"", "\"board\": \"\""),
            ("\"join\": \"tsv\",", ""),
            ("\"id\": \"gaia\"", "\"id\": \"openings\""),
            ("\"id\": \"gaia\"", "\"id\": \"\""),
            ("engines/gaia/gaianet-p4b-n800.bin", "BOOKS/Openings.TSV"),
            ("engines/gaia/gaianet-p4b-n800.bin", "/engines/gaia/net.bin"),
            (
                "engines/gaia/gaianet-p4b-n800.bin",
                "engines/../games/x.pgn",
            ),
            ("engines/gaia/gaianet-p4b-n800.bin", "engines//net.bin"),
            (
                "engines/gaia/gaianet-p4b-n800.bin",
                "engines\\\\gaia\\\\net.bin",
            ),
            ("engines/gaia/gaianet-p4b-n800.bin", "C:/net.bin"),
            ("engines/gaia/gaianet-p4b-n800.bin", "engines/gaia/"),
        ];
        for (from, to) in bad {
            assert!(
                matches!(read_edited(from, to), Err(Error::Invalid(_))),
                "{to}"
            );
        }
    }

    #[test]
    fn never_lists_the_users_folders_or_the_updaters() {
        for path in [
            "engines/retro/rebel5.zip",
            "Engines/Retro/rebel5.zip",
            "tablebases/syzygy/KQvK.rtbw",
            "games/game-0001.pgn",
            "repertoires/italian.pgn",
            "config/settings.toml",
            "femtochess/pack.json",
            "update/femtochess.bin",
        ] {
            let edited = read_edited("engines/gaia/gaianet-p4b-n800.bin", path);
            assert!(matches!(edited, Err(Error::Invalid(_))), "{path}");
        }
        // Next to them is fine.
        assert!(
            read_edited(
                "engines/gaia/gaianet-p4b-n800.bin",
                "engines/retrospective.bin"
            )
            .is_ok()
        );
    }
}
