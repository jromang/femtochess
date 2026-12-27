//! The record of a card without one: filled before the cards had records, or by hand.

use std::io::{ErrorKind, Read, Seek, SeekFrom};

use femtochess_platform::Files;
use femtochess_sdpack::hash::Sha256;
use femtochess_sdpack::{CardRecord, Item, Manifest, hex};
use log::warn;

/// What the card's files say it holds, as a record to compare `new` with: the items of `new` of
/// which a file is on the card, each with those of its files that are there as they are (their
/// SHA-256 computed, for the files of the size `new` gives; one of another size is another file,
/// to download, like one missing). `None` when none of `new`'s items is there: every item is then
/// offered. Hashing reads the files (with the board's SHA-256 when it installed one): a second on
/// the PC for a full card, as long as the card takes to read them on a board, once (the record is
/// written with the first update).
pub(crate) fn record(new: &Manifest, files: &dyn Files) -> Option<CardRecord> {
    let items: Vec<Item> = new
        .items
        .iter()
        .filter_map(|item| {
            let present: Vec<_> = item
                .files
                .iter()
                .filter(|file| files.exists(&file.path))
                .collect();
            if present.is_empty() {
                return None;
            }
            let files = present
                .into_iter()
                .filter_map(|file| {
                    let sha256 = sha256_of(files, &file.path, file.size)?;
                    Some(femtochess_sdpack::File {
                        sha256,
                        ..file.clone()
                    })
                })
                .collect();
            Some(Item {
                files,
                ..item.clone()
            })
        })
        .collect();
    if items.is_empty() {
        return None;
    }
    let installed: Vec<String> = items.iter().map(|item| item.id.clone()).collect();
    let manifest = Manifest {
        schema: new.schema,
        release: new.release.clone(),
        keys: None,
        comment: None,
        firmware: None,
        items,
    };
    Some(CardRecord::new(manifest, &installed))
}

/// The SHA-256 of the card's file at `path` when it is `size` bytes long; `None` otherwise (or
/// unread, or its hash failed): the file is then downloaded.
fn sha256_of(files: &dyn Files, path: &str, size: u64) -> Option<String> {
    let hash = read_sha256(files, path, size);
    hash.unwrap_or_else(|e| {
        if e.kind() != ErrorKind::NotFound {
            warn!("updates: {path} not checked: {e}");
        }
        None
    })
}

pub(crate) fn read_sha256(
    files: &dyn Files,
    path: &str,
    size: u64,
) -> std::io::Result<Option<String>> {
    let mut file = files.open(path)?;
    // Another size: another file, not read.
    if file.seek(SeekFrom::End(0))? != size {
        return Ok(None);
    }
    file.seek(SeekFrom::Start(0))?;
    let mut hash = Sha256::new();
    let mut buffer = vec![0u8; 16 * 1024];
    let mut read = 0u64;
    loop {
        match file.read(&mut buffer) {
            Ok(0) => break,
            Ok(n) => {
                read += n as u64;
                if read > size {
                    return Ok(None);
                }
                hash.update(&buffer[..n]);
            }
            Err(e) if e.kind() == ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    if read != size {
        return Ok(None);
    }
    Ok(hash.finalize().map(|sum| hex(&sum)))
}
