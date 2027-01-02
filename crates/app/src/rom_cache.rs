//! An availability hint for the menu. A game always verifies the actual ROMs again.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{self, Read};
use std::time::Instant;

use femtochess_platform::Files as _;
use femtochess_retro::cartridge;
use femtochess_romset::{archive_set, set_files};
use femtochess_sdpack::hash::Sha256;
use femtochess_storage::FolderFiles;
use log::{info, warn};

use crate::engines::{card_set_present, rom_programs};

/// Set name to archive length and modification stamp, from one FAT directory walk.
pub type RomDirectory = BTreeMap<String, (u64, u64)>;

type Key = [u8; 32];

// A record is the digest of the file identity and the expected chips in order.
// No paths or program bytes are trusted from the cache. A damaged record misses.
fn key(set: &str, (size, modified): (u64, u64)) -> Option<Key> {
    let mut hash = Sha256::new();
    hash.update(b"FemtoChess ROM index v1\0");
    hash.update(set.as_bytes());
    hash.update(&size.to_le_bytes());
    hash.update(&modified.to_le_bytes());
    for chip in set_files(set) {
        hash.update(&chip.sha256);
    }
    hash.finalize()
}

/// What the last scan found, beside the archives.
const INDEX: &str = "engines/retro/femtochess.idx";

fn archive_path(archive: &str) -> String {
    format!("engines/retro/{archive}.zip")
}

fn read_index(card: &FolderFiles, max: usize) -> io::Result<BTreeSet<Key>> {
    let mut data = Vec::new();
    card.open(INDEX)?
        .take((max * 32 + 1) as u64)
        .read_to_end(&mut data)?;
    if !data.len().is_multiple_of(32) {
        return Ok(BTreeSet::new());
    }
    Ok(data.as_chunks::<32>().0.iter().copied().collect())
}

/// What the card offers: the programs, and the cartridges of those machines (their sets).
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Offered {
    pub programs: Vec<String>,
    pub modules: BTreeSet<&'static str>,
    pub incomplete: BTreeSet<&'static str>,
}

pub(crate) fn vintages(
    card: &FolderFiles,
    directory: Option<fn() -> Option<RomDirectory>>,
    scripted: bool,
    progress: impl FnMut(usize, usize),
) -> Offered {
    scan(card, directory, scripted, progress, |set| {
        // A program's archive, or a cartridge's.
        card_set_present(card, set)
    })
}

fn scan(
    card: &FolderFiles,
    directory: Option<fn() -> Option<RomDirectory>>,
    scripted: bool,
    mut progress: impl FnMut(usize, usize),
    mut verify: impl FnMut(&str) -> bool,
) -> Offered {
    let start = Instant::now();
    let mut names: Vec<_> = femtochess_core::vintage::PROGRAMS
        .iter()
        .filter(|machine| machine.built_in)
        .map(|machine| machine.set.to_owned())
        .collect();
    let mut incomplete = BTreeSet::new();
    let programs = rom_programs();
    progress(0, programs.len());
    // Scripted simulator runs leave the card untouched. Never follow a host
    // symlink when writing the cache beside imported archives.
    let cache = !scripted && (cfg!(target_os = "espidf") || card.is_plain_or_free(INDEX));
    let old = if cache {
        // Its programs and their cartridges.
        read_index(card, 2 * programs.len()).unwrap_or_else(|e| {
            // The first start with this card.
            if e.kind() != io::ErrorKind::NotFound {
                warn!("ROM cache not read ({e}): every archive is checked");
            }
            BTreeSet::new()
        })
    } else {
        BTreeSet::new()
    };
    let files = directory.and_then(|list| list());
    let mut next = BTreeSet::new();
    let mut hits = 0;
    let mut checked = 0;
    let mut on_card = |set: &'static str| {
        let archive = archive_set(set);
        let metadata = match &files {
            Some(entries) => entries.get(archive).copied(),
            None => card.stamp(&archive_path(archive)),
        };
        let id = metadata.filter(|_| cache).and_then(|m| key(archive, m));
        if let Some(id) = id
            && (old.contains(&id) || next.contains(&id))
        {
            hits += 1;
            next.insert(id);
            return true;
        }
        if files.is_some() && metadata.is_none() {
            return false;
        }
        checked += 1;
        let present = verify(set);
        if !present && metadata.is_some() {
            incomplete.insert(archive);
        }
        if let Some(id) = id.filter(|_| present) {
            next.insert(id);
        }
        present
    };
    for (index, &set) in programs.iter().enumerate() {
        if on_card(set) {
            names.push(set.to_string());
        }
        progress(index + 1, programs.len());
    }
    // The cartridges of the machines there: their archives indexed as the programs' are.
    let sockets: BTreeSet<&str> = names
        .iter()
        .flat_map(|host| cartridge::options(host).iter().copied())
        .collect();
    let modules = sockets.into_iter().filter(|set| on_card(set)).collect();
    // Only whole keys can match. A short write can cost a rescan, never a
    // wrong program at launch. Leave an unchanged card completely unwritten.
    if cache && old != next {
        let data = next.into_iter().collect::<Vec<_>>();
        if let Err(e) = card.clone().write(INDEX, data.as_flattened()) {
            warn!("ROM cache write failed ({e})");
        }
    }
    info!(
        "ROM scan in {:?}, {hits} cached, {checked} checked",
        start.elapsed()
    );
    Offered {
        programs: names,
        modules,
        incomplete,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engines::machine_rom;
    use std::fs;
    use std::path::{Path, PathBuf};

    fn on(root: &Path) -> FolderFiles {
        FolderFiles::new(root.to_path_buf())
    }

    fn card(test: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!("fc-rom-{test}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(path.join("engines/retro")).expect("ROM directory");
        path
    }

    /// Progress counts checked sets, even if the card is missing all of them.
    #[test]
    fn rom_scan_completes_on_an_empty_card() {
        let mut next = 0;
        let offered = vintages(&on(&card("rom-scan")), None, false, |checked, total| {
            assert_eq!(total, rom_programs().len());
            assert_eq!(checked, next);
            next += 1;
        });
        assert_eq!(next, rom_programs().len() + 1);
        assert_eq!(offered.programs, ["turochamp", "microchess"]);
        assert!(offered.modules.is_empty());
    }

    fn two() -> RomDirectory {
        RomDirectory::from([("rebel5".into(), (200, 1)), ("chmate".into(), (100, 2))])
    }

    #[test]
    fn shared_archives_enable_all_profiles_with_one_verification_each() {
        let sd = card("shared");
        let files = || {
            Some(RomDirectory::from([
                ("tascr30b".into(), (200, 1)),
                ("osa_maestroc1".into(), (300, 2)),
                ("osa_analyst".into(), (400, 3)),
                ("gen32a".into(), (500, 4)),
                ("feagv4a".into(), (600, 5)),
                ("feagv7b".into(), (800, 7)),
                ("feagv4b".into(), (700, 6)),
            ]))
        };
        let mut verified = Vec::new();
        let offered = scan(
            &on(&sd),
            Some(files),
            false,
            |_, _| {},
            |set| {
                verified.push(set.to_owned());
                true
            },
        );
        assert_eq!(
            offered.programs,
            [
                "turochamp",
                "microchess",
                "osa_analyst",
                "feagv4a",
                "feagv4b",
                "feagv7b",
                "gen32a",
                "tascr30b",
                "tascr40b",
                "osa_maestroc1",
                "osa_maestrod2",
                "osa_analystc1",
                "gen32a_oc",
                "feagv2",
                "feagv3",
                "feagv6",
                "feagv6_oc",
                "feagv9b",
                "feagv9b_oc",
            ]
        );
        assert_eq!(
            verified,
            [
                "osa_analyst",
                "feagv4a",
                "feagv4b",
                "feagv7b",
                "gen32a",
                "tascr30b",
                "osa_maestroc1"
            ]
        );
        assert_eq!(
            offered,
            scan(
                &on(&sd),
                Some(files),
                false,
                |_, _| {},
                |_| panic!("cache hit")
            )
        );
        fs::remove_dir_all(sd).expect("cleanup");
    }

    #[test]
    fn only_added_or_changed_sets_are_verified_in_catalogue_order() {
        let sd = card("changes");
        let index = sd.join("engines/retro/femtochess.idx");
        let initial = scan(&on(&sd), Some(|| Some(two())), false, |_, _| {}, |_| true);
        assert_eq!(
            initial.programs,
            ["turochamp", "microchess", "chmate", "rebel5"]
        );
        assert_eq!(fs::metadata(&index).expect("index").len(), 64);
        assert_eq!(
            initial,
            scan(
                &on(&sd),
                Some(|| Some(two())),
                false,
                |_, _| {},
                |_| panic!("cache hit")
            )
        );

        let changed = || {
            Some(RomDirectory::from([
                ("chmate".into(), (100, 3)),
                ("cmpchess".into(), (80, 1)),
                ("rebel5".into(), (200, 1)),
            ]))
        };
        let mut verified = Vec::new();
        scan(
            &on(&sd),
            Some(changed),
            false,
            |_, _| {},
            |set| {
                verified.push(set.to_owned());
                true
            },
        );
        assert_eq!(verified, ["chmate", "cmpchess"]);
        let resized = || Some(RomDirectory::from([("chmate".into(), (101, 3))]));
        let only = scan(
            &on(&sd),
            Some(resized),
            false,
            |_, _| {},
            |set| {
                assert_eq!(set, "chmate");
                true
            },
        );
        assert_eq!(only.programs, ["turochamp", "microchess", "chmate"]);
        assert_eq!(fs::metadata(&index).expect("one record").len(), 32);
        fs::remove_dir_all(sd).expect("cleanup");
    }

    /// A machine's cartridges are indexed too: verified once, read again only when they change,
    /// and not looked for without their machine.
    #[test]
    fn cartridges_are_verified_once() {
        let sd = card("cartridges");
        let files = || {
            Some(RomDirectory::from([
                ("mm4".into(), (100, 1)),
                ("hg440".into(), (200, 2)),
                ("hg550".into(), (300, 3)),
            ]))
        };
        let mut verified = Vec::new();
        let offered = scan(
            &on(&sd),
            Some(files),
            false,
            |_, _| {},
            |set| {
                verified.push(set.to_owned());
                true
            },
        );
        assert!(offered.programs.iter().any(|name| name == "mm4"));
        assert_eq!(offered.modules, BTreeSet::from(["hg440"]));
        assert_eq!(verified, ["mm4", "hg440"]);
        assert_eq!(
            offered,
            scan(
                &on(&sd),
                Some(files),
                false,
                |_, _| {},
                |_| panic!("cache hit")
            )
        );
        let replaced = || {
            Some(RomDirectory::from([
                ("mm4".into(), (100, 1)),
                ("hg440".into(), (200, 9)),
            ]))
        };
        let damaged = scan(
            &on(&sd),
            Some(replaced),
            false,
            |_, _| {},
            |set| {
                assert_eq!(set, "hg440");
                false
            },
        );
        assert!(damaged.modules.is_empty());
        fs::remove_dir_all(sd).expect("cleanup");
    }

    /// With the real archives: the cartridge is found with its machine, then from the index.
    #[test]
    #[ignore = "needs the ROMs"]
    fn a_real_cartridge_is_offered_with_its_machine() {
        let roms = femtochess_test_support::roms();
        let sd = card("real-cartridge");
        for file in ["mm4.zip", "hg440.zip"] {
            fs::copy(roms.join(file), sd.join("engines/retro").join(file)).expect("copy");
        }
        let offered = vintages(&on(&sd), None, false, |_, _| {});
        assert!(offered.programs.iter().any(|name| name == "mm4"));
        assert_eq!(offered.modules, BTreeSet::from(["hg440"]));
        assert_eq!(
            offered,
            scan(
                &on(&sd),
                None,
                false,
                |_, _| {},
                |set| {
                    assert!(!["mm4", "hg440"].contains(&set), "cache hit");
                    false
                }
            )
        );
        fs::remove_dir_all(sd).expect("cleanup");
    }

    #[test]
    fn corrupt_index_failed_verification_and_scripted_runs() {
        let sd = card("damage");
        let index = sd.join("engines/retro/femtochess.idx");
        fs::write(&index, b"torn write").expect("corrupt index");
        let offered = scan(
            &on(&sd),
            Some(|| Some(two())),
            false,
            |_, _| {},
            |set| set == "rebel5",
        );
        assert_eq!(offered.programs, ["turochamp", "microchess", "rebel5"]);
        let saved = fs::read(&index).expect("rebuilt");
        assert_eq!(saved.len(), 32);
        let mut verified = 0;
        scan(
            &on(&sd),
            Some(|| Some(two())),
            true,
            |_, _| {},
            |_| {
                verified += 1;
                true
            },
        );
        assert_eq!(verified, 2);
        assert_eq!(fs::read(&index).expect("untouched"), saved);
        let offered = scan(
            &on(&sd),
            Some(|| Some(two())),
            false,
            |_, _| {},
            |set| {
                assert_eq!(set, "chmate");
                true
            },
        );
        assert_eq!(offered.programs.len(), 4);
        fs::remove_dir_all(sd).expect("cleanup");
    }

    #[test]
    fn a_cached_menu_entry_never_authorises_a_rom_at_launch() {
        let sd = card("launch");
        let zip = sd.join("engines/retro/rebel5.zip");
        fs::write(&zip, b"damaged").expect("fake archive");
        let index = sd.join("engines/retro/femtochess.idx");
        let id = key(
            "rebel5",
            on(&sd).stamp(&archive_path("rebel5")).expect("metadata"),
        )
        .expect("key");
        fs::write(&index, id).expect("index");
        let names = vintages(&on(&sd), None, false, |_, _| {}).programs;
        assert_eq!(names, ["turochamp", "microchess", "rebel5"]);
        assert!(machine_rom(&on(&sd), "rebel5").is_none());
        fs::remove_file(zip).expect("remove");
        assert_eq!(
            vintages(&on(&sd), None, false, |_, _| {}).programs,
            ["turochamp", "microchess"]
        );
        fs::remove_dir_all(sd).expect("cleanup");
    }
}
