//! User PGNs only. Stage uploads beside the destination so a short write never
//! exposes a partial game. The worker serialises transfers and never replaces a game.
use crate::api::{Folder, Upload, Uploaded, WebError};
use crate::key;
use crate::routes::interrupted;
use femtochess_core::record::{Record, next_game};
use femtochess_core::repertoire::{self, Tree};
use sha2::{Digest, Sha256};
use std::io::{self, BufReader, Read, Seek, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::{fs, fs::File};

/// The largest file of games.
pub(crate) const MAX_FILE: usize = 16 * 1024 * 1024;
/// The files of a page of the list.
const PAGE: usize = 64;

/// A folder of the card. A link could lead out of it.
pub(super) fn directory(root: Option<&Path>, folder: &str) -> Result<PathBuf, WebError> {
    let dir = root.ok_or(WebError::NoCard)?.join(folder);
    if dir.is_symlink() {
        log::warn!("web: {folder} is a link");
        return Err(WebError::CardFailed);
    }
    Ok(dir)
}

fn directory_of(root: Option<&Path>, folder: Folder) -> Result<PathBuf, WebError> {
    directory(
        root,
        match folder {
            Folder::Games => "games",
            Folder::Repertoires => "repertoires",
        },
    )
}

/// What a failed read says: that the content is not `expected`, or that the card fails.
fn unreadable(error: io::Error, expected: WebError) -> WebError {
    match error.kind() {
        io::ErrorKind::InvalidData | io::ErrorKind::UnexpectedEof => expected,
        // The card is never waited for: a browser is.
        io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock => interrupted(error),
        _ => error.into(),
    }
}

/// Removes a file that is of no more use.
pub(super) fn discard(path: &Path) {
    if let Err(error) = fs::remove_file(path) {
        log::warn!("web: {} stays on the card: {error}", path.display());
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
    root: Option<&Path>,
    folder: Folder,
    offset: usize,
) -> Result<Vec<String>, WebError> {
    if root.is_none() {
        return Ok(Vec::new());
    }
    let entries = match fs::read_dir(directory_of(root, folder)?) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e.into()),
    };
    let mut names = Vec::new();
    let mut skip = offset;
    for entry in entries {
        let entry = entry?;
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        if !allowed(&name) || !entry.file_type()?.is_file() {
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
pub(crate) fn open(root: Option<&Path>, folder: Folder, name: &str) -> Result<File, WebError> {
    if !allowed(name) {
        return Err(WebError::InvalidFileName);
    }
    let path = directory_of(root, folder)?.join(name);
    if path.is_symlink() || !path.is_file() {
        return Err(WebError::FileNotFound);
    }
    Ok(File::open(path)?)
}

// Compare against exactly the bytes opened by this editor. HTTP transfers
// are serialised, but two tabs may be editing different revisions.
fn original(path: &Path, expected: &str) -> Result<File, WebError> {
    if path.is_symlink() || !path.is_file() {
        return Err(WebError::FileNotFound);
    }
    let mut file = File::open(path)?;
    if file.metadata()?.len() >= repertoire::LONGEST {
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

fn complete_tree(file: File) -> Result<Tree, WebError> {
    let tree = Tree::read(BufReader::new(file))
        .map_err(|error| unreadable(error, WebError::InvalidRepertoire))?;
    if tree.is_empty() || tree.cut() || tree.others() != 0 {
        return Err(WebError::InvalidRepertoire);
    }
    Ok(tree)
}
/// The repertoire of this name, if it is still the version with this SHA-256.
pub(super) fn opening(root: Option<&Path>, name: &str, digest: &str) -> Result<Tree, WebError> {
    if !allowed(name) {
        return Err(WebError::InvalidFileName);
    }
    let path = directory_of(root, Folder::Repertoires)?.join(name);
    complete_tree(original(&path, digest)?)
}

fn replace(temp: &Path, dest: &Path) -> io::Result<()> {
    // FatFs cannot rename over an existing entry. Keep the old PGN
    // beside the staged file until the new name is in place.
    #[cfg(target_os = "espidf")]
    {
        let backup = dest.with_extension("pgn.bak");
        if backup.try_exists()? {
            return Err(io::ErrorKind::AlreadyExists.into());
        }
        fs::rename(dest, &backup)?;
        if let Err(e) = fs::rename(temp, dest) {
            fs::rename(backup, dest)?;
            return Err(e);
        }
        discard(&backup);
        Ok(())
    }
    #[cfg(not(target_os = "espidf"))]
    fs::rename(temp, dest)
}

/// The name of the file that an upload makes.
fn name_of(upload: &Upload, folder: Folder, id: &str) -> Result<String, WebError> {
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
        Upload::Replacement { .. } if folder != Folder::Repertoires => Err(WebError::NotUnderstood),
        Upload::Copy { name } | Upload::Replacement { name, .. } if allowed(name) => {
            Ok(name.clone())
        }
        _ => Err(WebError::InvalidFileName),
    }
}
/// Copies what comes to the card.
fn receive(
    file: &mut File,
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
    Ok(file.flush()?)
}
/// How many games a file holds: it must hold nothing else.
fn count_games(path: &Path, stop: &AtomicBool) -> Result<usize, WebError> {
    let mut reader = BufReader::new(File::open(path)?);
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
    root: Option<&Path>,
    folder: Folder,
    upload: &Upload,
    length: usize,
    input: &mut impl Read,
    stop: &AtomicBool,
) -> Result<Uploaded, WebError> {
    let dir = directory_of(root, folder)?;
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
    fs::create_dir_all(&dir)?;
    let temp = dir.join(format!(".{id}.part"));
    let dest = dir.join(&name);
    if replaced.is_some() {
        if dest.is_symlink() || !dest.try_exists()? {
            return Err(WebError::FileNotFound);
        }
    } else if dest.is_symlink() || dest.try_exists()? {
        return Err(WebError::FileExists);
    }
    let mut file = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&temp)?;
    let install = || {
        receive(&mut file, length, input, stop)?;
        drop(file);
        let games = count_games(&temp, stop)?;
        if let Some(digest) = replaced {
            complete_tree(File::open(&temp)?)?;
            original(&dest, digest)?;
        } else if dest.is_symlink() || dest.try_exists()? {
            return Err(WebError::FileExists);
        }
        if stop.load(Ordering::Acquire) {
            return Err(WebError::TransferFailed);
        }
        if replaced.is_some() {
            replace(&temp, &dest)?;
        } else {
            fs::rename(&temp, &dest)?;
        }
        Ok(Uploaded { name, games })
    };
    let result = install();
    if result.is_err() {
        discard(&temp);
    }
    result
}
pub(crate) fn install_rom(
    root: Option<&Path>,
    name: &str,
    length: usize,
    input: &mut impl Read,
    stop: &AtomicBool,
) -> Result<(), WebError> {
    use femtochess_retro::rom;
    if length == 0
        || !rom::KNOWN.iter().any(|r| r.set == name)
        || rom::set_files(name).map(|chip| chip.size).sum::<usize>() != length
    {
        return Err(WebError::InvalidRom);
    }
    let engines = directory(root, "engines")?;
    let dir = directory(Some(&engines), "retro")?;
    fs::create_dir_all(&dir)?;
    let dest = dir.join(format!("{name}.zip"));
    if dest.is_symlink() || dest.try_exists()? {
        return Err(WebError::FileExists);
    }
    let temp = dir.join(format!(".{}.part", key()?));
    let mut file = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&temp)?;
    let result = (|| {
        rom::stream_set(name, input, &mut file)
            .map_err(|error| unreadable(error, WebError::InvalidRom))?;
        file.flush()?;
        drop(file);
        if stop.load(Ordering::Acquire) {
            return Err(WebError::TransferFailed);
        }
        if dest.is_symlink() || dest.try_exists()? {
            return Err(WebError::FileExists);
        }
        Ok(fs::rename(&temp, dest)?)
    })();
    if result.is_err() {
        discard(&temp);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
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
            upload(Some(&root), folder, &replacement, length, &mut body, &stop)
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
        let train = || opening(Some(&root), name, &digest).map(|tree| tree.len());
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
            upload(Some(&root), folder, &copy, length, &mut body, &stop)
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
        assert_eq!(list(Some(&root), Folder::Games, 0), Ok(vec![]));
        assert_eq!(
            list(Some(&root), Folder::Repertoires, 0),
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
            upload(Some(&root), Folder::Games, &copy, length, &mut data, &stop),
            Err(WebError::CardFailed)
        );
        assert_eq!(
            list(Some(&root), Folder::Games, 0),
            Err(WebError::CardFailed)
        );
        assert_eq!(
            fs::read_dir(root.join("config")).expect("intact").count(),
            0
        );
        fs::remove_dir_all(root).expect("cleanup");
    }
}
