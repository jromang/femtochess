//! What an update changes: the card's record and a newly verified manifest compared.
//!
//! Only the files manifests list are ever downloaded or removed: anything else on the card (the
//! user's ROMs, Syzygy tables, games, settings, and whatever the user put there) is never looked
//! at. Manifests cannot list the folders of [`KEPT_OFF`](crate::KEPT_OFF) at all.

// Outside data: an index is one that was checked.
#![cfg_attr(not(test), warn(clippy::indexing_slicing, clippy::string_slice))]

use std::collections::{HashMap, HashSet};

use crate::{CardRecord, Error, File, Firmware, Item, Manifest, Version};

/// The firmware running: the board it is for (`corep4x`) and its version.
#[derive(Clone, Copy, Debug)]
pub struct Running<'a> {
    pub board: &'a str,
    pub version: &'a Version,
}

/// What the card and the board need to match a new manifest.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Changes<'m> {
    /// The new manifest.
    pub manifest: &'m Manifest,
    /// The files to download, in the manifest's order: those of the items the card will hold
    /// whose path the card's record does not list with the same SHA-256 (new or changed).
    pub download: Vec<&'m File>,
    /// The paths to remove once everything else has succeeded: the files of the card's installed
    /// items that none of the items it will hold lists any more.
    pub remove: Vec<String>,
    /// The items new in this manifest, to offer: never installed unless accepted.
    pub offered: Vec<&'m Item>,
    /// The installed items the new manifest no longer has (their files are in `remove`).
    pub withdrawn: Vec<String>,
    /// The new firmware, when it is for this board and newer than the running one.
    pub firmware: Option<&'m Firmware>,
    /// The items the card holds once it is done, in the manifest's order: the record to write,
    /// last ([`Changes::record`]).
    pub installed: Vec<String>,
    /// The bytes the card needs free: the downloads and the firmware's image. A changed file is
    /// downloaded beside the old one, which goes only once the new one is checked, and removed
    /// files go last: none of them frees room before the end.
    pub bytes: u64,
}

impl Changes<'_> {
    /// Whether there is nothing to install: no file, no firmware (items may still be offered).
    pub fn is_empty(&self) -> bool {
        self.download.is_empty() && self.remove.is_empty() && self.firmware.is_none()
    }

    /// The card's record once everything has succeeded, to write last.
    pub fn record(&self) -> CardRecord {
        CardRecord {
            manifest: self.manifest.clone(),
            installed: self.installed.clone(),
        }
    }
}

/// What it takes to go from the card's record (none: a card filled before records, or by hand,
/// holds nothing the updates know of) to the new manifest `new`, already verified, for the
/// firmware `running`. The card keeps its installed items that `new` still has and gains the
/// `accepted` ones (ids of `new`, from [`Changes::offered`] or any other the player chose);
/// nothing else is ever installed.
pub fn changes<'m>(
    card: Option<&CardRecord>,
    new: &'m Manifest,
    accepted: &[&str],
    running: Running<'_>,
) -> Result<Changes<'m>, Error> {
    if let Some(unknown) = accepted.iter().find(|id| new.item(id).is_none()) {
        return Err(Error::UnknownItem((*unknown).to_owned()));
    }
    let had: Vec<&Item> = card
        .map(|card| {
            card.installed
                .iter()
                .filter_map(|id| card.manifest.item(id))
                .collect()
        })
        .unwrap_or_default();
    let knew = |id: &str| card.is_some_and(|card| card.manifest.item(id).is_some());
    let installed: Vec<&'m Item> = new
        .items
        .iter()
        .filter(|item| had.iter().any(|old| old.id == item.id) || accepted.contains(&&*item.id))
        .collect();
    // FAT is blind to case: paths are compared without it.
    let on_card: HashMap<String, &str> = had
        .iter()
        .flat_map(|item| &item.files)
        .map(|file| (file.path.to_ascii_lowercase(), file.sha256.as_str()))
        .collect();
    let download: Vec<&'m File> = installed
        .iter()
        .flat_map(|item| &item.files)
        .filter(|file| on_card.get(&file.path.to_ascii_lowercase()) != Some(&file.sha256.as_str()))
        .collect();
    let kept: HashSet<String> = installed
        .iter()
        .flat_map(|item| &item.files)
        .map(|file| file.path.to_ascii_lowercase())
        .collect();
    let mut remove: Vec<String> = Vec::new();
    for file in had.iter().flat_map(|item| &item.files) {
        if !kept.contains(&file.path.to_ascii_lowercase()) && !remove.contains(&file.path) {
            remove.push(file.path.clone());
        }
    }
    let firmware = new
        .firmware
        .as_ref()
        .filter(|firmware| firmware.board == running.board && firmware.version > *running.version);
    let bytes = download
        .iter()
        .map(|file| file.size)
        .chain(firmware.map(|firmware| firmware.size))
        .fold(0u64, u64::saturating_add);
    Ok(Changes {
        manifest: new,
        download,
        remove,
        offered: new
            .items
            .iter()
            .filter(|item| !knew(&item.id) && !installed.iter().any(|i| i.id == item.id))
            .collect(),
        withdrawn: had
            .iter()
            .filter(|old| new.item(&old.id).is_none())
            .map(|old| old.id.clone())
            .collect(),
        firmware,
        installed: installed.iter().map(|item| item.id.clone()).collect(),
        bytes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const BOARD: &str = "corep4x";

    fn version(text: &str) -> Version {
        Version::parse(text).unwrap_or_else(|e| panic!("{e}"))
    }

    /// A file at `path` whose content is told by `sum` (its SHA-256: the digit, 64 times).
    fn file(path: &str, sum: char, size: u64) -> File {
        File {
            path: path.into(),
            url: Some(format!("https://example.org/{path}")),
            join: None,
            parts: Vec::new(),
            size,
            sha256: sum.to_string().repeat(64),
        }
    }

    fn item(id: &str, files: Vec<File>) -> Item {
        Item {
            id: id.into(),
            title: id.into(),
            detail: String::new(),
            default: true,
            files,
        }
    }

    /// A release with the firmware `firmware` (none: card content only).
    fn release(number: &str, firmware: Option<&str>, items: Vec<Item>) -> Manifest {
        let manifest = Manifest {
            schema: 2,
            release: Some(version(number)),
            keys: None,
            comment: None,
            firmware: firmware.map(|v| Firmware {
                board: BOARD.into(),
                version: version(v),
                url: format!("https://example.org/femtochess-{v}.bin"),
                size: 13_000_000,
                sha256: "f".repeat(64),
            }),
            items,
        };
        // As the board gets them: through the JSON, checked.
        Manifest::parse(&manifest.to_json()).unwrap_or_else(|e| panic!("{e}"))
    }

    fn maia(sum: char) -> Item {
        item(
            "maia",
            vec![file(
                "engines/maia3/maia3-5m-int8.safetensors",
                sum,
                5_000_000,
            )],
        )
    }

    fn voices(files: Vec<File>) -> Item {
        item("voice-en", files)
    }

    fn al(sum: char) -> File {
        file("voices/en-al.opus", sum, 800_000)
    }

    fn boris(sum: char) -> File {
        file("voices/en-boris.opus", sum, 700_000)
    }

    fn nl() -> Item {
        item("voice-nl", vec![file("voices/nl-henri.opus", '1', 800_000)])
    }

    /// The card, filled from release 0.1.0 with Maia and the English voices, not the Dutch ones.
    fn card() -> CardRecord {
        let manifest = release(
            "0.1.0",
            Some("0.1.0"),
            vec![maia('1'), voices(vec![al('1'), boris('1')]), nl()],
        );
        CardRecord::new(manifest, &["maia", "voice-en"])
    }

    fn running() -> Version {
        version("0.1.0")
    }

    fn at(version: &Version) -> Running<'_> {
        Running {
            board: BOARD,
            version,
        }
    }

    fn paths(files: &[&File]) -> Vec<String> {
        files.iter().map(|f| f.path.clone()).collect()
    }

    fn ids(items: &[&Item]) -> Vec<String> {
        items.iter().map(|i| i.id.clone()).collect()
    }

    fn compare<'m>(card: &CardRecord, new: &'m Manifest, accepted: &[&str]) -> Changes<'m> {
        let running = running();
        changes(Some(card), new, accepted, at(&running)).unwrap_or_else(|e| panic!("{e}"))
    }

    #[test]
    fn the_same_content_changes_nothing() {
        let card = card();
        let same = card.manifest.clone();
        let changes = compare(&card, &same, &[]);
        assert!(changes.is_empty());
        assert!(
            changes.offered.is_empty(),
            "the Dutch voices were known, and not chosen"
        );
        assert_eq!(changes.installed, ["maia", "voice-en"]);
        assert_eq!(changes.bytes, 0);
        assert_eq!(changes.record(), card);
    }

    #[test]
    fn a_changed_file_of_an_installed_item_is_downloaded() {
        let card = card();
        let new = release(
            "0.1.1",
            Some("0.1.0"),
            vec![maia('2'), voices(vec![al('1'), boris('1')]), nl()],
        );
        let changes = compare(&card, &new, &[]);
        assert_eq!(
            paths(&changes.download),
            ["engines/maia3/maia3-5m-int8.safetensors"]
        );
        assert!(changes.remove.is_empty());
        assert_eq!(changes.firmware, None, "the same firmware");
        assert_eq!(changes.bytes, 5_000_000);
        assert!(!changes.is_empty());
    }

    #[test]
    fn a_changed_file_of_an_item_not_installed_is_left() {
        let card = card();
        let mut dutch = nl();
        dutch.files[0].sha256 = "9".repeat(64);
        let new = release(
            "0.1.1",
            None,
            vec![maia('1'), voices(vec![al('1'), boris('1')]), dutch],
        );
        assert!(compare(&card, &new, &[]).is_empty());
    }

    #[test]
    fn a_file_added_to_an_installed_item_is_downloaded_a_file_gone_is_removed() {
        let card = card();
        let daniel = file("voices/en-daniel.opus", '1', 600_000);
        let new = release(
            "0.2.0",
            None,
            vec![maia('1'), voices(vec![al('1'), daniel]), nl()],
        );
        let changes = compare(&card, &new, &[]);
        assert_eq!(paths(&changes.download), ["voices/en-daniel.opus"]);
        assert_eq!(changes.remove, ["voices/en-boris.opus"]);
        assert_eq!(changes.bytes, 600_000);
    }

    #[test]
    fn gaias_network_offered_then_replaced_by_the_next() {
        let card = card();
        let gaia = |name: &str, sum| {
            item(
                "gaia",
                vec![file(&format!("engines/gaia/{name}"), sum, 3_249_264)],
            )
        };
        let base = || vec![maia('1'), voices(vec![al('1'), boris('1')]), nl()];
        // Released: offered, not installed.
        let mut items = base();
        items.push(gaia("gaianet-p4b-n800.bin", '1'));
        let with_gaia = release("0.2.0", None, items);
        let changes = compare(&card, &with_gaia, &[]);
        assert!(changes.is_empty());
        assert_eq!(ids(&changes.offered), ["gaia"]);
        // Accepted: downloaded, then on the card's record.
        let changes = compare(&card, &with_gaia, &["gaia"]);
        assert_eq!(
            paths(&changes.download),
            ["engines/gaia/gaianet-p4b-n800.bin"]
        );
        assert!(changes.offered.is_empty());
        assert_eq!(changes.installed, ["maia", "voice-en", "gaia"]);
        assert_eq!(changes.bytes, 3_249_264);
        let card = changes.record();
        // A better network, under another name: the new one comes, the old one goes after.
        let mut items = base();
        items.push(gaia("gaianet-p4b-n1600.bin", '2'));
        let next = release("0.3.0", None, items);
        let changes = compare(&card, &next, &[]);
        assert_eq!(
            paths(&changes.download),
            ["engines/gaia/gaianet-p4b-n1600.bin"]
        );
        assert_eq!(changes.remove, ["engines/gaia/gaianet-p4b-n800.bin"]);
        assert!(changes.offered.is_empty());
    }

    #[test]
    fn an_item_known_but_not_installed_is_not_offered_again_but_can_be_chosen() {
        let card = card();
        let new = card.manifest.clone();
        assert!(compare(&card, &new, &[]).offered.is_empty());
        let changes = compare(&card, &new, &["voice-nl"]);
        assert_eq!(paths(&changes.download), ["voices/nl-henri.opus"]);
        assert_eq!(changes.installed, ["maia", "voice-en", "voice-nl"]);
    }

    #[test]
    fn a_withdrawn_item_goes_with_its_files() {
        let card = card();
        let new = release("0.2.0", None, vec![maia('1'), nl()]);
        let changes = compare(&card, &new, &[]);
        assert_eq!(changes.withdrawn, ["voice-en"]);
        assert_eq!(
            changes.remove,
            ["voices/en-al.opus", "voices/en-boris.opus"]
        );
        assert!(changes.download.is_empty());
        assert_eq!(changes.installed, ["maia"]);
    }

    #[test]
    fn a_file_moved_between_installed_items_stays() {
        let card = card();
        let new = release(
            "0.2.0",
            None,
            vec![
                item("maia", vec![maia('1').files[0].clone(), boris('1')]),
                voices(vec![al('1')]),
                nl(),
            ],
        );
        let changes = compare(&card, &new, &[]);
        assert!(changes.is_empty(), "{changes:?}");
    }

    #[test]
    fn a_file_moved_to_an_item_not_installed_goes() {
        let card = card();
        let mut dutch = nl();
        dutch.files.push(boris('1'));
        let new = release("0.2.0", None, vec![maia('1'), voices(vec![al('1')]), dutch]);
        assert_eq!(compare(&card, &new, &[]).remove, ["voices/en-boris.opus"]);
        // Unless that item is chosen too: then it is already there.
        let changes = compare(&card, &new, &["voice-nl"]);
        assert!(changes.remove.is_empty());
        assert_eq!(paths(&changes.download), ["voices/nl-henri.opus"]);
    }

    #[test]
    fn paths_are_compared_as_fat_does_without_case() {
        let card = card();
        let mut upper = al('1');
        upper.path = "voices/EN-AL.opus".into();
        let new = release(
            "0.2.0",
            None,
            vec![maia('1'), voices(vec![upper, boris('1')]), nl()],
        );
        assert!(compare(&card, &new, &[]).is_empty());
    }

    #[test]
    fn only_files_the_manifests_list_are_touched() {
        let card = card();
        let new = release(
            "0.3.0",
            Some("0.3.0"),
            vec![
                maia('2'),
                item(
                    "books",
                    vec![file("books/engine/h-varied.bin", '1', 1_475_664)],
                ),
                nl(),
            ],
        );
        let changes = compare(&card, &new, &["books"]);
        let listed_before: Vec<&str> = card
            .manifest
            .items
            .iter()
            .flat_map(|i| &i.files)
            .map(|f| f.path.as_str())
            .collect();
        for path in &changes.remove {
            assert!(listed_before.contains(&path.as_str()), "{path}");
        }
        for file in &changes.download {
            assert!(new.items.iter().flat_map(|i| &i.files).any(|f| f == *file));
        }
        assert_eq!(
            changes.remove,
            ["voices/en-al.opus", "voices/en-boris.opus"]
        );
        assert_eq!(
            paths(&changes.download),
            [
                "engines/maia3/maia3-5m-int8.safetensors",
                "books/engine/h-varied.bin"
            ]
        );
    }

    #[test]
    fn a_newer_firmware_for_this_board_is_installed() {
        let card = card();
        let items = || vec![maia('1'), voices(vec![al('1'), boris('1')]), nl()];
        let newer = release("0.2.0", Some("0.2.0"), items());
        let changes = compare(&card, &newer, &[]);
        assert_eq!(
            changes.firmware.map(|f| f.version.to_string()),
            Some("0.2.0".into())
        );
        assert_eq!(
            changes.bytes, 13_000_000,
            "the image goes on the card first"
        );
        assert!(changes.download.is_empty() && !changes.is_empty());
        // Older, the same, or a pre-release of the running one: no.
        for old in ["0.0.9", "0.1.0", "0.1.0-rc.2", "0.1.0+other"] {
            let manifest = release("0.2.0", Some(old), items());
            assert_eq!(compare(&card, &manifest, &[]).firmware, None, "{old}");
        }
        let running = version("0.2.0-rc.1");
        let changes = super::changes(Some(&card), &newer, &[], at(&running))
            .unwrap_or_else(|e| panic!("{e}"));
        assert!(
            changes.firmware.is_some(),
            "0.2.0 after its release candidate"
        );
        // Another board's: no.
        let other = Running {
            board: "another",
            version: &running,
        };
        let changes =
            super::changes(Some(&card), &newer, &[], other).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(changes.firmware, None);
    }

    #[test]
    fn a_card_without_record_has_nothing_installed() {
        let new = card().manifest;
        let running = running();
        let changes =
            super::changes(None, &new, &[], at(&running)).unwrap_or_else(|e| panic!("{e}"));
        assert!(changes.is_empty());
        assert_eq!(ids(&changes.offered), ["maia", "voice-en", "voice-nl"]);
        let changes =
            super::changes(None, &new, &["maia"], at(&running)).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(
            paths(&changes.download),
            ["engines/maia3/maia3-5m-int8.safetensors"]
        );
        assert_eq!(ids(&changes.offered), ["voice-en", "voice-nl"]);
    }

    #[test]
    fn an_unknown_item_cannot_be_chosen() {
        let card = card();
        let running = running();
        assert_eq!(
            changes(Some(&card), &card.manifest, &["nowhere"], at(&running)),
            Err(Error::UnknownItem("nowhere".into()))
        );
    }

    #[test]
    fn from_the_installers_pack_to_a_first_release() {
        let pack = Manifest::parse(include_bytes!("../../../tools/installer/sd-pack.json"))
            .unwrap_or_else(|e| panic!("{e}"));
        let defaults: Vec<&str> = pack
            .items
            .iter()
            .filter(|i| i.default)
            .map(|i| i.id.as_str())
            .collect();
        let card = CardRecord::new(pack.clone(), &defaults);
        let first = Manifest {
            schema: 2,
            release: Some(version("0.2.0")),
            keys: None,
            comment: pack.comment.clone(),
            firmware: release("0.2.0", Some("0.2.0"), Vec::new()).firmware,
            items: pack.items.clone(),
        };
        let changes = compare(&card, &first, &[]);
        assert!(changes.download.is_empty() && changes.remove.is_empty());
        assert!(changes.offered.is_empty());
        assert_eq!(changes.installed, defaults);
        assert!(changes.firmware.is_some());
    }
}
