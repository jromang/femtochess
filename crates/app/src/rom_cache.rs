//! An availability hint for the menu. A game always verifies the actual ROMs again.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{self, Read};
use std::path::Path;
use std::time::{Instant, UNIX_EPOCH};

use femtochess_retro::rom::{archive_set, set_files};
use femtochess_sdpack::hash::Sha256;
use log::{info, warn};

use crate::engines::{machine_rom, rom_programs};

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

fn read_index(path: &Path, max: usize) -> io::Result<BTreeSet<Key>> {
    let mut data = Vec::new();
    fs::File::open(path)?
        .take((max * 32 + 1) as u64)
        .read_to_end(&mut data)?;
    if !data.len().is_multiple_of(32) {
        return Ok(BTreeSet::new());
    }
    Ok(data.as_chunks::<32>().0.iter().copied().collect())
}

fn stamp(path: &Path) -> Option<(u64, u64)> {
    let metadata = path.metadata().ok()?;
    let time = metadata.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
    Some((metadata.len(), time.as_nanos().try_into().ok()?))
}

pub(crate) fn vintages(
    sd: &Path,
    directory: Option<fn() -> Option<RomDirectory>>,
    scripted: bool,
    progress: impl FnMut(usize, usize),
) -> Vec<String> {
    scan(sd, directory, scripted, progress, |set| {
        machine_rom(sd, set).is_some()
    })
}

fn scan(
    sd: &Path,
    directory: Option<fn() -> Option<RomDirectory>>,
    scripted: bool,
    mut progress: impl FnMut(usize, usize),
    mut verify: impl FnMut(&str) -> bool,
) -> Vec<String> {
    let start = Instant::now();
    let mut names = vec!["turochamp".to_string(), "microchess".to_string()];
    let programs = rom_programs();
    progress(0, programs.len());
    let dir = sd.join("engines/retro");
    let path = dir.join("femtochess.idx");
    // Scripted simulator runs leave the card untouched. Never follow a host
    // symlink when writing the cache beside imported archives.
    let cache = !scripted
        && (cfg!(target_os = "espidf")
            || match fs::symlink_metadata(&path) {
                Ok(meta) => meta.is_file(),
                Err(e) => e.kind() == io::ErrorKind::NotFound,
            });
    let old = if cache {
        read_index(&path, programs.len()).unwrap_or_default()
    } else {
        BTreeSet::new()
    };
    let files = directory.and_then(|list| list());
    let mut next = BTreeSet::new();
    let mut hits = 0;
    let mut checked = 0;
    for (index, &set) in programs.iter().enumerate() {
        let archive = archive_set(set);
        let metadata = match &files {
            Some(entries) => entries.get(archive).copied(),
            None => stamp(&dir.join(format!("{archive}.zip"))),
        };
        let id = metadata.filter(|_| cache).and_then(|m| key(archive, m));
        let present = if id.is_some_and(|k| old.contains(&k) || next.contains(&k)) {
            hits += 1;
            true
        } else if files.is_some() && metadata.is_none() {
            false
        } else {
            checked += 1;
            verify(set)
        };
        if present {
            names.push(set.to_string());
            if let Some(id) = id {
                next.insert(id);
            }
        }
        progress(index + 1, programs.len());
    }
    // Only whole keys can match. A short write can cost a rescan, never a
    // wrong program at launch. Leave an unchanged card completely unwritten.
    if cache && old != next {
        let data = next.into_iter().collect::<Vec<_>>();
        if let Err(e) = fs::write(&path, data.as_flattened()) {
            warn!("ROM cache write failed ({e})");
        }
    }
    info!(
        "ROM scan in {:?}, {hits} cached, {checked} checked",
        start.elapsed()
    );
    names
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn card(test: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!("fc-rom-{test}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(path.join("engines/retro")).expect("ROM directory");
        path
    }

    fn two() -> Option<RomDirectory> {
        Some(RomDirectory::from([
            ("rebel5".into(), (200, 1)),
            ("chmate".into(), (100, 2)),
        ]))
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
        let names = scan(
            &sd,
            Some(files),
            false,
            |_, _| {},
            |set| {
                verified.push(set.to_owned());
                true
            },
        );
        assert_eq!(
            names,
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
            names,
            scan(&sd, Some(files), false, |_, _| {}, |_| panic!("cache hit"))
        );
        fs::remove_dir_all(sd).expect("cleanup");
    }

    #[test]
    fn only_added_or_changed_sets_are_verified_in_catalogue_order() {
        let sd = card("changes");
        let index = sd.join("engines/retro/femtochess.idx");
        let initial = scan(&sd, Some(two), false, |_, _| {}, |_| true);
        assert_eq!(initial, ["turochamp", "microchess", "chmate", "rebel5"]);
        assert_eq!(fs::metadata(&index).expect("index").len(), 64);
        assert_eq!(
            initial,
            scan(&sd, Some(two), false, |_, _| {}, |_| panic!("cache hit"))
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
            &sd,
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
            &sd,
            Some(resized),
            false,
            |_, _| {},
            |set| {
                assert_eq!(set, "chmate");
                true
            },
        );
        assert_eq!(only, ["turochamp", "microchess", "chmate"]);
        assert_eq!(fs::metadata(&index).expect("one record").len(), 32);
        fs::remove_dir_all(sd).expect("cleanup");
    }

    #[test]
    fn corrupt_index_failed_verification_and_scripted_runs() {
        let sd = card("damage");
        let index = sd.join("engines/retro/femtochess.idx");
        fs::write(&index, b"torn write").expect("corrupt index");
        let offered = scan(&sd, Some(two), false, |_, _| {}, |set| set == "rebel5");
        assert_eq!(offered, ["turochamp", "microchess", "rebel5"]);
        let saved = fs::read(&index).expect("rebuilt");
        assert_eq!(saved.len(), 32);
        let mut verified = 0;
        scan(
            &sd,
            Some(two),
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
            &sd,
            Some(two),
            false,
            |_, _| {},
            |set| {
                assert_eq!(set, "chmate");
                true
            },
        );
        assert_eq!(offered.len(), 4);
        fs::remove_dir_all(sd).expect("cleanup");
    }

    #[test]
    fn a_cached_menu_entry_never_authorises_a_rom_at_launch() {
        let sd = card("launch");
        let zip = sd.join("engines/retro/rebel5.zip");
        fs::write(&zip, b"damaged").expect("fake archive");
        let index = sd.join("engines/retro/femtochess.idx");
        let id = key("rebel5", stamp(&zip).expect("metadata")).expect("key");
        fs::write(&index, id).expect("index");
        let names = vintages(&sd, None, false, |_, _| {});
        assert_eq!(names, ["turochamp", "microchess", "rebel5"]);
        assert!(machine_rom(&sd, "rebel5").is_none());
        fs::remove_file(zip).expect("remove");
        assert_eq!(
            vintages(&sd, None, false, |_, _| {}),
            ["turochamp", "microchess"]
        );
        fs::remove_dir_all(sd).expect("cleanup");
    }
}
