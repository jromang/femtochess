//! ROM transfer staging on the same filesystem as the installed archives.
use std::io::Read;
use std::sync::atomic::{AtomicBool, Ordering};

use femtochess_romset as rom;
use femtochess_storage::{Folder, FolderFiles};
use femtochess_test_support::rom_archive;
use femtochess_web::api::{RomImport, WebError};
use femtochess_web::library::imports::{Event, import};

fn collection() -> Vec<u8> {
    let sets = [
        ("rebel5", "first.zip"),
        ("diablo68", "second.zip"),
        ("nprimo", "last.zip"),
    ];
    let nested = sets.map(|(set, file)| {
        let header = rom::KnownRom {
            file,
            ..*rom::set_files(set).next().expect("each set has a chip")
        };
        (header, rom_archive(set))
    });
    rom::set_zip(
        &nested
            .each_ref()
            .map(|(entry, data)| (entry, data.as_slice())),
    )
}

fn names(folder: &Folder) -> Vec<String> {
    folder
        .names()
        .expect("readable directory")
        .collect::<std::io::Result<_>>()
        .expect("readable names")
}

fn nested_archive(contents: &[u8]) -> Vec<u8> {
    let entry = rom::KnownRom {
        file: "inner.zip",
        ..rom::KNOWN[0]
    };
    rom::set_zip(&[(&entry, contents)])
}

#[test]
fn unrecognised_chips_and_damaged_nested_archives_leave_no_files() {
    let temp = tempfile::tempdir().expect("a temporary card");
    let card = FolderFiles::new(temp.path().into());
    let stop = AtomicBool::new(false);
    let chip = rom::KNOWN[0];
    let unknown = vec![0x42; chip.size];
    let zip = rom::set_zip(&[(&chip, &unknown)]);
    let mut damaged = nested_archive(&zip);
    damaged[45] ^= 1;
    for input in [
        unknown,
        nested_archive(&zip),
        damaged,
        nested_archive(b"invalid"),
    ] {
        let mut received = 0;
        let result = import(input.as_slice(), &card, &stop, |event| {
            if let Event::Progress(RomImport::Downloading(n)) = event {
                received = n;
            }
        });
        assert!(matches!(result, Err(WebError::InvalidRom)), "{result:?}");
        assert_eq!(received as usize, input.len());
        for dir in ["engines", "engines/retro"] {
            assert!(names(&card.folder(dir).expect("staging directory")).is_empty());
        }
    }
}

#[test]
fn nested_collections_stop_at_the_depth_limit_and_clean_up_on_cancellation() {
    let temp = tempfile::tempdir().expect("a temporary card");
    let card = FolderFiles::new(temp.path().into());
    let stop = AtomicBool::new(false);
    let mut archive = rom::set_zip(&[(&rom::KNOWN[0], &[1, 2, 3])]);
    for _ in 0..rom::DEPTH {
        archive = nested_archive(&archive);
    }
    let result = import(archive.as_slice(), &card, &stop, |_| {});
    assert!(matches!(result, Err(WebError::FileTooLarge)));
    let result = import(archive.as_slice(), &card, &stop, |event| {
        if matches!(event, Event::Progress(RomImport::Scanning { .. })) {
            stop.store(true, Ordering::Release);
        }
    });
    assert!(matches!(result, Err(WebError::TransferFailed)));
    assert!(names(&card.folder("engines").expect("staging directory")).is_empty());
}

#[test]
fn a_transfer_cancelled_mid_stream_never_reaches_the_scanner() {
    let temp = tempfile::tempdir().expect("a temporary card");
    let card = FolderFiles::new(temp.path().into());
    let stop = AtomicBool::new(false);
    let input = std::io::repeat(0).take(128 * 1024);
    let result = import(input, &card, &stop, |event| {
        assert!(matches!(
            event,
            Event::Progress(RomImport::Downloading(65536))
        ));
        stop.store(true, Ordering::Release);
    });
    assert!(matches!(result, Err(WebError::TransferFailed)));
    assert!(names(&card.folder("engines").expect("staging directory")).is_empty());
}

#[test]
#[ignore = "needs the rebel5, diablo68 and nprimo ROM archives"]
fn a_collection_uses_one_staging_file_during_installation_and_keeps_chip_boundaries() {
    let temp = tempfile::tempdir().expect("a temporary card");
    let card = FolderFiles::new(temp.path().into());
    let folder = card.folder("engines/retro").expect("plain directory");
    let staging = card.folder("engines").expect("plain directory");
    let data = collection();
    let stop = AtomicBool::new(false);
    let status = import(data.as_slice(), &card, &stop, |event| {
        if let Event::Progress(RomImport::Installing { done, .. }) = event {
            assert_eq!(names(&folder).len(), done as usize);
            assert_eq!(names(&staging).len(), 1);
        }
    })
    .expect("complete collection");
    let RomImport::Finished {
        installed,
        existing,
    } = status
    else {
        panic!("missing installation report")
    };
    assert!(existing.is_empty());
    assert!(names(&staging).is_empty());
    let second = import(data.as_slice(), &card, &stop, |_| {}).expect("repeat import");
    let RomImport::Finished {
        installed: new,
        existing: found,
    } = second
    else {
        panic!("missing repeat import report")
    };
    assert!(new.is_empty());
    assert_eq!(found, installed);
    assert!(names(&staging).is_empty());
    assert_eq!(names(&folder).len(), installed.len());
    for name in ["rebel5", "diablo68", "nprimo"] {
        assert!(installed.iter().any(|set| set == name));
        let mut bytes = Vec::new();
        folder
            .open(&format!("{name}.zip"))
            .expect("installed")
            .take(2 << 20)
            .read_to_end(&mut bytes)
            .expect("readable archive");
        rom::load_set(&bytes, name).expect("verified chips in catalogue order");
    }
}

#[test]
#[ignore = "needs the rebel5, diablo68 and nprimo ROM archives"]
fn cancelling_a_collection_preserves_only_completed_sets() {
    let temp = tempfile::tempdir().expect("a temporary card");
    let card = FolderFiles::new(temp.path().into());
    let folder = card.folder("engines/retro").expect("plain directory");
    let stop = AtomicBool::new(false);
    let mut kept = Vec::new();
    let data = collection();
    let result = import(data.as_slice(), &card, &stop, |event| {
        if let Event::Installed(set) = event {
            kept.push(format!("{set}.zip"));
            stop.store(true, Ordering::Release);
        }
    });
    assert!(matches!(result, Err(WebError::TransferFailed)));
    assert_eq!(kept.len(), 1);
    assert_eq!(names(&folder), kept);
    assert!(names(&card.folder("engines").expect("plain directory")).is_empty());
}

#[test]
#[ignore = "needs the rebel5 ROM archive"]
fn cancelling_at_the_start_of_installation_is_not_a_card_failure() {
    let temp = tempfile::tempdir().expect("a temporary card");
    let card = FolderFiles::new(temp.path().into());
    let folder = card.folder("engines/retro").expect("plain directory");
    let stop = AtomicBool::new(false);
    let data = rom_archive("rebel5");
    let result = import(data.as_slice(), &card, &stop, |event| {
        if matches!(event, Event::Progress(RomImport::Installing { .. })) {
            stop.store(true, Ordering::Release);
        }
    });
    assert!(
        matches!(result, Err(WebError::TransferFailed)),
        "{result:?}"
    );
    assert!(names(&folder).is_empty());
    assert!(names(&card.folder("engines").expect("plain directory")).is_empty());
}
