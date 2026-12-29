//! User PGNs only. Stage uploads beside the destination so a short write never
//! exposes a partial game. The worker serialises transfers and never replaces a game.
use crate::api::{self, Upload, Uploaded, WebError};
use crate::key;
use crate::routes::interrupted;
use femtochess_core::record::{Record, next_game};
use femtochess_core::repertoire::{self, Tree};
use femtochess_storage::{Folder, FolderFiles, NewFile, Opened, Storage as _};
use sha2::{Digest, Sha256};
use std::io::{self, BufReader, Read, Seek, Write};
use std::sync::atomic::{AtomicBool, Ordering};

pub mod imports;

/// The largest file of games.
pub(crate) const MAX_FILE: usize = 16 * 1024 * 1024;
/// The ROMs' folder.
pub(super) const ROMS: &str = "engines/retro";
/// The files of a page of the list.
pub(crate) const PAGE: usize = 64;

/// A folder of the card.
pub(super) fn directory(card: Option<&FolderFiles>, folder: &str) -> Result<Folder, WebError> {
    Ok(card.ok_or(WebError::NoCard)?.folder(folder)?)
}

fn name_on_card(folder: api::Folder) -> &'static str {
    match folder {
        api::Folder::Games => "games",
        api::Folder::Repertoires => "repertoires",
    }
}

fn directory_of(card: Option<&FolderFiles>, folder: api::Folder) -> Result<Folder, WebError> {
    directory(card, name_on_card(folder))
}

/// Puts a file written whole under its name, in the same folder of the card.
fn put_in_place(
    card: Option<&FolderFiles>,
    folder: &str,
    part: &str,
    name: &str,
) -> Result<(), WebError> {
    let mut card = card.ok_or(WebError::NoCard)?.clone();
    Ok(card.put_in_place(&format!("{folder}/{part}"), &format!("{folder}/{name}"))?)
}

/// A plain file of a folder.
pub(super) fn opened(folder: &Folder, name: &str) -> Result<Opened, WebError> {
    folder.open(name).map_err(|error| match error.kind() {
        io::ErrorKind::NotFound => WebError::FileNotFound,
        _ => error.into(),
    })
}

/// What a failed read says: that the content is not `expected`, or that the card fails.
fn unreadable(error: io::Error, expected: WebError) -> WebError {
    match error.kind() {
        io::ErrorKind::InvalidData | io::ErrorKind::UnexpectedEof => expected,
        // A cancelled import interrupts its chip reader just as a browser can disconnect.
        io::ErrorKind::ConnectionAborted | io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock => {
            interrupted(error)
        }
        _ => error.into(),
    }
}

pub(super) fn allowed(name: &str) -> bool {
    let stem = name
        .split('.')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_uppercase();
    !stem.is_empty()
        && !matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        && !((stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.len() == 4
            && stem.as_bytes()[3].is_ascii_digit())
        && name.len() <= 255
        && !name.chars().any(char::is_control)
        && !name.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|'])
        && name.to_ascii_lowercase().ends_with(".pgn")
}

pub(crate) fn list(
    card: Option<&FolderFiles>,
    folder: api::Folder,
    offset: usize,
) -> Result<Vec<String>, WebError> {
    if card.is_none() {
        return Ok(Vec::new());
    }
    let mut names = Vec::new();
    let mut skip = offset;
    for name in directory_of(card, folder)?.names()? {
        let name = name?;
        if !allowed(&name) {
            continue;
        }
        if skip > 0 {
            skip -= 1;
            continue;
        }
        names.push(name);
        if names.len() == PAGE {
            break;
        }
    }
    Ok(names)
}
pub(crate) fn open(
    card: Option<&FolderFiles>,
    folder: api::Folder,
    name: &str,
) -> Result<Opened, WebError> {
    if !allowed(name) {
        return Err(WebError::InvalidFileName);
    }
    opened(&directory_of(card, folder)?, name)
}

// Compare against exactly the bytes opened by this editor. HTTP transfers
// are serialised, but two tabs may be editing different revisions.
fn original(folder: &Folder, name: &str, expected: &str) -> Result<Opened, WebError> {
    let mut file = opened(folder, name)?;
    if file.length() >= repertoire::LONGEST {
        return Err(WebError::FileTooLarge);
    }
    let mut digest = Sha256::new();
    let mut block = vec![0; 8192];
    loop {
        let n = file.read(&mut block)?;
        if n == 0 {
            break;
        }
        digest.update(&block[..n]);
    }
    let actual: String = digest
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    if actual != expected {
        return Err(WebError::FileChanged);
    }
    file.rewind()?;
    Ok(file)
}

fn complete_tree(file: Opened) -> Result<Tree, WebError> {
    let tree = Tree::read(BufReader::new(file))
        .map_err(|error| unreadable(error, WebError::InvalidRepertoire))?;
    if tree.is_empty() || tree.cut() || tree.others() != 0 {
        return Err(WebError::InvalidRepertoire);
    }
    Ok(tree)
}
/// The repertoire of this name, if it is still the version with this SHA-256.
pub(super) fn opening(
    card: Option<&FolderFiles>,
    name: &str,
    digest: &str,
) -> Result<Tree, WebError> {
    if !allowed(name) {
        return Err(WebError::InvalidFileName);
    }
    let folder = directory_of(card, api::Folder::Repertoires)?;
    complete_tree(original(&folder, name, digest)?)
}

/// The name of the file that an upload makes.
fn name_of(upload: &Upload, folder: api::Folder, id: &str) -> Result<String, WebError> {
    match upload {
        Upload::Import { name }
            if !name.is_empty()
                && name.len() <= 96
                && name
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"_- ".contains(&c)) =>
        {
            Ok(format!("{name}-{}.pgn", id.get(..8).unwrap_or(id)))
        }
        // Only repertoires are edited: a game is never replaced.
        Upload::Replacement { .. } if folder != api::Folder::Repertoires => {
            Err(WebError::NotUnderstood)
        }
        Upload::Copy { name } | Upload::Replacement { name, .. } if allowed(name) => {
            Ok(name.clone())
        }
        _ => Err(WebError::InvalidFileName),
    }
}
/// Copies what comes to the card.
fn receive(
    file: &mut NewFile,
    length: usize,
    input: &mut impl Read,
    stop: &AtomicBool,
) -> Result<(), WebError> {
    let mut left = length;
    let mut block = vec![0; 8192];
    while left > 0 {
        if stop.load(Ordering::Acquire) {
            return Err(WebError::TransferFailed);
        }
        let n = left.min(block.len());
        input.read_exact(&mut block[..n]).map_err(interrupted)?;
        file.write_all(&block[..n])?;
        left -= n;
    }
    Ok(())
}
/// How many games a file holds: it must hold nothing else.
fn count_games(file: Opened, stop: &AtomicBool) -> Result<usize, WebError> {
    let mut reader = BufReader::new(file);
    let mut count = 0;
    while let Some(game) =
        next_game(&mut reader).map_err(|error| unreadable(error, WebError::InvalidGames))?
    {
        if stop.load(Ordering::Acquire) {
            return Err(WebError::TransferFailed);
        }
        if game.read as usize > game.text.len()
            || !Record::read(&game.text).is_some_and(|r| r.complete && !r.is_empty())
        {
            return Err(WebError::InvalidGames);
        }
        count += 1;
    }
    if count == 0 {
        return Err(WebError::InvalidGames);
    }
    Ok(count)
}
pub(crate) fn upload(
    card: Option<&FolderFiles>,
    folder: api::Folder,
    upload: &Upload,
    length: usize,
    input: &mut impl Read,
    stop: &AtomicBool,
) -> Result<Uploaded, WebError> {
    let dir = directory_of(card, folder)?;
    let replaced = match upload {
        Upload::Replacement { original, .. } => Some(original.as_str()),
        Upload::Import { .. } | Upload::Copy { .. } => None,
    };
    if !(1..=MAX_FILE).contains(&length)
        || (replaced.is_some() && length as u64 >= repertoire::LONGEST)
    {
        return Err(WebError::FileTooLarge);
    }
    let id = key()?;
    let name = name_of(upload, folder, &id)?;
    dir.create()?;
    let part = format!(".{id}.part");
    if replaced.is_some() {
        opened(&dir, &name)?;
    } else if !dir.is_free(&name)? {
        return Err(WebError::FileExists);
    }
    let mut file = dir.create_new(&part)?;
    let install = || {
        receive(&mut file, length, input, stop)?;
        file.finish()?;
        let games = count_games(opened(&dir, &part)?, stop)?;
        if let Some(digest) = replaced {
            complete_tree(opened(&dir, &part)?)?;
            original(&dir, &name, digest)?;
        } else if !dir.is_free(&name)? {
            return Err(WebError::FileExists);
        }
        if stop.load(Ordering::Acquire) {
            return Err(WebError::TransferFailed);
        }
        put_in_place(card, name_on_card(folder), &part, &name)?;
        Ok(Uploaded { name, games })
    };
    let result = install();
    if result.is_err() {
        dir.discard(&part);
    }
    result
}
pub(crate) fn install_rom(
    card: Option<&FolderFiles>,
    name: &str,
    length: usize,
    input: &mut impl Read,
    stop: &AtomicBool,
) -> Result<(), WebError> {
    use femtochess_romset as rom;
    if length == 0
        || !rom::KNOWN.iter().any(|r| r.set == name)
        || rom::set_files(name).map(|chip| chip.size).sum::<usize>() != length
    {
        return Err(WebError::InvalidRom);
    }
    let dir = directory(card, ROMS)?;
    dir.create()?;
    let archive = format!("{name}.zip");
    if !dir.is_free(&archive)? {
        return Err(WebError::FileExists);
    }
    let part = format!(".{}.part", key()?);
    let mut file = dir.create_new(&part)?;
    let result = (|| {
        rom::stream_set(name, input, &mut file)
            .map_err(|error| unreadable(error, WebError::InvalidRom))?;
        file.finish()?;
        if stop.load(Ordering::Acquire) {
            return Err(WebError::TransferFailed);
        }
        if !dir.is_free(&archive)? {
            return Err(WebError::FileExists);
        }
        put_in_place(card, ROMS, &part, &archive)
    })();
    if result.is_err() {
        dir.discard(&part);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::Folder;
    use std::fs;
    #[test]
    fn editing_checks_the_exact_revision_and_the_entire_tree() {
        let root = std::env::temp_dir().join(key().unwrap());
        let dir = root.join("repertoires");
        fs::create_dir_all(&dir).unwrap();
        let name = "Écossaise.pgn";
        let path = dir.join(name);
        let source = b"1. e4 e5 *";
        fs::write(&path, source).unwrap();
        let digest = Sha256::digest(source)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>();
        let stop = AtomicBool::new(false);
        let edit = |folder, mut body: &[u8]| {
            let replacement = Upload::Replacement {
                name: name.into(),
                original: digest.clone(),
            };
            let length = body.len();
            upload(
                Some(&FolderFiles::new(root.clone())),
                folder,
                &replacement,
                length,
                &mut body,
                &stop,
            )
        };
        let valid = b"1. e4 e5 (1... c5 { Sicilian }) 2. Nf3 *";
        assert_eq!(edit(Folder::Games, valid), Err(WebError::NotUnderstood));
        for (bad, code) in [
            (&b"no game"[..], WebError::InvalidGames),
            (b"1. e4 (1. Ke3) *", WebError::InvalidRepertoire),
            (
                b"[FEN \"4k3/8/8/8/8/8/4P3/4K3 w - - 0 1\"]\n\n1. e4 *",
                WebError::InvalidRepertoire,
            ),
        ] {
            assert_eq!(edit(Folder::Repertoires, bad), Err(code));
        }
        let train =
            || opening(Some(&FolderFiles::new(root.clone())), name, &digest).map(|tree| tree.len());
        assert_eq!(train(), Ok(2));
        assert_eq!(edit(Folder::Repertoires, valid).unwrap().name, name);
        assert_eq!(train(), Err(WebError::FileChanged));
        assert_eq!(
            edit(Folder::Repertoires, source),
            Err(WebError::FileChanged)
        );
        assert_eq!(fs::read(path).unwrap(), valid);
        assert_eq!(fs::read_dir(dir).unwrap().count(), 1);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn restore_keeps_names_and_rejects_conflicts_and_unsafe_paths() {
        let root = std::env::temp_dir().join(key().expect("folder"));
        let stop = AtomicBool::new(false);
        let restore = |folder, name: &str, mut body: &[u8]| {
            let copy = Upload::Copy { name: name.into() };
            let length = body.len();
            upload(
                Some(&FolderFiles::new(root.clone())),
                folder,
                &copy,
                length,
                &mut body,
                &stop,
            )
        };
        let first = b"[White \"Alice\"]\n\n1. e4 {notes} (1. d4) e5 *";
        let other = b"[White \"Bob\"]\n\n1. d4 *";
        for bad in [
            "../bad.pgn",
            "..\\bad.pgn",
            "/bad.pgn",
            "bad.pgn:extra.pgn",
            "AUX.pgn",
            "con.pgn",
            ".pgn",
            "file.txt",
            "file.pgn\nheader.pgn",
        ] {
            assert_eq!(
                restore(Folder::Games, bad, first),
                Err(WebError::InvalidFileName),
                "{bad}"
            );
        }
        let name = "Écossaise 1.pgn";
        assert_eq!(
            restore(Folder::Repertoires, name, first).expect("new").name,
            name
        );
        assert_eq!(
            restore(Folder::Repertoires, name, other),
            Err(WebError::FileExists)
        );
        assert_eq!(
            fs::read(root.join("repertoires").join(name)).expect("original"),
            first
        );
        assert_eq!(
            list(Some(&FolderFiles::new(root.clone())), Folder::Games, 0),
            Ok(vec![])
        );
        assert_eq!(
            list(
                Some(&FolderFiles::new(root.clone())),
                Folder::Repertoires,
                0
            ),
            Ok(vec![name.to_owned()])
        );
        restore(Folder::Games, name, other).expect("separate game");
        stop.store(true, Ordering::Release);
        assert_eq!(
            restore(Folder::Games, "cancel.pgn", first),
            Err(WebError::TransferFailed)
        );
        assert_eq!(fs::read_dir(root.join("games")).expect("clean").count(), 1);
        fs::remove_dir_all(root).expect("cleanup");
    }

    #[cfg(unix)]
    #[test]
    fn restore_cannot_follow_a_symlink_to_another_folder() {
        let root = std::env::temp_dir().join(key().expect("folder"));
        fs::create_dir_all(root.join("config")).expect("folder");
        std::os::unix::fs::symlink(root.join("config"), root.join("games")).expect("link");
        let mut data = b"1. e4 *".as_slice();
        let copy = Upload::Copy {
            name: "new.pgn".into(),
        };
        let (length, stop) = (data.len(), AtomicBool::new(false));
        assert_eq!(
            upload(
                Some(&FolderFiles::new(root.clone())),
                Folder::Games,
                &copy,
                length,
                &mut data,
                &stop
            ),
            Err(WebError::CardFailed)
        );
        assert_eq!(
            list(Some(&FolderFiles::new(root.clone())), Folder::Games, 0),
            Err(WebError::CardFailed)
        );
        assert_eq!(
            fs::read_dir(root.join("config")).expect("intact").count(),
            0
        );
        fs::remove_dir_all(root).expect("cleanup");
    }
}
