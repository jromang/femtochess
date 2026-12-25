//! User PGNs only. Stage uploads beside the destination so a short write never
//! exposes a partial game. The worker serialises transfers and never replaces a game.
use super::{
    AtomicBool, Duration, Instant, Ordering, PathBuf, Read, TcpStream, Value, Write, deny, invalid,
    io, json, key,
};
use femtochess_core::record::{Record, next_game};
use femtochess_core::repertoire::{self, Tree};
use sha2::{Digest, Sha256};
use std::io::Seek;
use std::{fs, io::BufReader, path::Path};

pub(super) fn directory(root: Option<&Path>, folder: &str) -> io::Result<PathBuf> {
    let dir = root.ok_or_else(invalid)?.join(folder);
    if dir.is_symlink() {
        return Err(invalid());
    }
    Ok(dir)
}
// Network input can select one of two collections, never a path.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Collection {
    Games,
    Repertoires,
}
impl Collection {
    fn dir(self, root: Option<&Path>) -> io::Result<PathBuf> {
        directory(
            root,
            match self {
                Self::Games => "games",
                Self::Repertoires => "repertoires",
            },
        )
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
    collection: Collection,
    offset: usize,
) -> io::Result<Value> {
    let Some(root) = root else {
        return Ok(json!([]));
    };
    let entries = match fs::read_dir(collection.dir(Some(root))?) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(json!([])),
        Err(e) => return Err(e),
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
        if names.len() == 64 {
            break;
        }
    }
    Ok(json!(names))
}

pub(crate) fn download(
    root: Option<&Path>,
    collection: Collection,
    name: &str,
    s: &mut TcpStream,
) -> io::Result<()> {
    if !allowed(name) {
        return deny(s);
    }
    let path = collection.dir(root)?.join(name);
    if path.is_symlink() || !path.is_file() {
        return deny(s);
    }
    let mut file = fs::File::open(path)?;
    write!(
        s,
        "HTTP/1.1 200 OK\r\nConnection: close\r\nCache-Control: no-store\r\nContent-Type: application/x-chess-pgn\r\nContent-Length: {}\r\n\r\n",
        file.metadata()?.len()
    )?;
    io::copy(&mut file, s)?;
    Ok(())
}
#[derive(Debug)]
pub(crate) enum Upload<'a> {
    Import(&'a str),
    Restore(&'a str),
    Edit(&'a str, &'a str),
}

// Compare against exactly the bytes opened by this editor. HTTP transfers
// are serialised, but two tabs may be editing different revisions.
fn original(path: &Path, expected: &str) -> io::Result<fs::File> {
    if path.is_symlink() || !path.is_file() || expected.len() != 64 {
        return Err(invalid());
    }
    let mut file = fs::File::open(path)?;
    if file.metadata()?.len() >= repertoire::LONGEST {
        return Err(invalid());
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
        return Err(invalid());
    }
    file.rewind()?;
    Ok(file)
}

fn complete_tree(file: fs::File) -> io::Result<Tree> {
    let tree = Tree::read(BufReader::new(file))?;
    if tree.is_empty() || tree.cut() || tree.others() != 0 {
        return Err(invalid());
    }
    Ok(tree)
}

pub(super) fn opening(root: Option<&Path>, action: &Value) -> io::Result<Tree> {
    let name = action["value"]
        .as_str()
        .filter(|n| allowed(n))
        .ok_or_else(invalid)?;
    let path = Collection::Repertoires.dir(root)?.join(name);
    complete_tree(original(
        &path,
        action["digest"].as_str().ok_or_else(invalid)?,
    )?)
}

fn replace(temp: &Path, dest: &Path) -> io::Result<()> {
    // FatFs cannot rename over an existing entry. Keep the old PGN
    // beside the staged file until the new name is in place.
    #[cfg(target_os = "espidf")]
    {
        let backup = dest.with_extension("pgn.bak");
        if backup.try_exists()? {
            return Err(invalid());
        }
        fs::rename(dest, &backup)?;
        if let Err(e) = fs::rename(temp, dest) {
            fs::rename(backup, dest)?;
            return Err(e);
        }
        let _ = fs::remove_file(backup);
        Ok(())
    }
    #[cfg(not(target_os = "espidf"))]
    fs::rename(temp, dest)
}

pub(crate) fn upload(
    root: Option<&Path>,
    collection: Collection,
    target: Upload<'_>,
    length: usize,
    input: &mut impl Read,
    stop: &AtomicBool,
) -> io::Result<Value> {
    let dir = collection.dir(root)?;
    if !(1..=16 * 1024 * 1024).contains(&length) {
        return Err(invalid());
    }
    let id = key()?;
    let edit = matches!(target, Upload::Edit(..));
    let name = match target {
        Upload::Import(stem)
            if !stem.is_empty()
                && stem.len() <= 96
                && stem
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"_- ".contains(&c)) =>
        {
            format!("{}-{}.pgn", stem, &id[..8])
        }
        Upload::Restore(name) if allowed(name) => name.to_owned(),
        Upload::Edit(name, _)
            if matches!(collection, Collection::Repertoires)
                && allowed(name)
                && (length as u64) < repertoire::LONGEST =>
        {
            name.to_owned()
        }
        _ => return Err(invalid()),
    };
    fs::create_dir_all(&dir)?;
    let temp = dir.join(format!(".{id}.part"));
    let dest = dir.join(&name);
    if dest.is_symlink() || dest.try_exists()? != edit {
        return Err(io::ErrorKind::AlreadyExists.into());
    }
    let mut file = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&temp)?;
    let install = || -> io::Result<Value> {
        let mut left = length;
        let mut block = vec![0; 8192];
        let start = Instant::now();
        while left > 0 {
            if stop.load(Ordering::Acquire) || start.elapsed() > Duration::from_secs(90) {
                return Err(invalid());
            }
            let n = left.min(block.len());
            input.read_exact(&mut block[..n])?;
            file.write_all(&block[..n])?;
            left -= n;
        }
        file.flush()?;
        drop(file);
        let mut reader = BufReader::new(fs::File::open(&temp)?);
        let mut count = 0;
        while let Some(game) = next_game(&mut reader)? {
            if stop.load(Ordering::Acquire)
                || game.read as usize > game.text.len()
                || !Record::read(&game.text).is_some_and(|r| r.complete && !r.is_empty())
            {
                return Err(invalid());
            }
            count += 1;
        }
        drop(reader);
        if count == 0 || dest.is_symlink() || stop.load(Ordering::Acquire) {
            return Err(invalid());
        }
        if let Upload::Edit(_, digest) = target {
            complete_tree(fs::File::open(&temp)?)?;
            original(&dest, digest)?;
            if stop.load(Ordering::Acquire) {
                return Err(invalid());
            }
            replace(&temp, &dest)?;
        } else {
            if dest.try_exists()? {
                return Err(invalid());
            }
            fs::rename(&temp, dest)?;
        }
        Ok(json!({"name":name,"games":count}))
    };
    let res = install();
    if res.is_err() {
        let _ = fs::remove_file(temp);
    }
    res
}

pub(crate) fn install_rom(
    root: Option<&Path>,
    name: &str,
    length: usize,
    input: &mut impl Read,
    stop: &AtomicBool,
) -> io::Result<()> {
    use femtochess_retro::rom;
    if length == 0
        || !rom::KNOWN.iter().any(|r| r.set == name)
        || rom::set_files(name).map(|chip| chip.size).sum::<usize>() != length
    {
        return Err(invalid());
    }
    let engines = directory(root, "engines")?;
    let dir = directory(Some(&engines), "retro")?;
    fs::create_dir_all(&dir)?;
    let dest = dir.join(format!("{name}.zip"));
    if dest.is_symlink() || dest.try_exists()? {
        return Err(io::ErrorKind::AlreadyExists.into());
    }
    let temp = dir.join(format!(".{}.part", key()?));
    let mut file = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&temp)?;
    let result = (|| {
        rom::stream_set(name, input, &mut file)?;
        file.flush()?;
        drop(file);
        if stop.load(Ordering::Acquire) || dest.is_symlink() || dest.try_exists()? {
            return Err(invalid());
        }
        fs::rename(&temp, dest)
    })();
    if result.is_err() {
        let _ = fs::remove_file(temp);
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
            upload(
                Some(&root),
                folder,
                Upload::Edit(name, &digest),
                body.len(),
                &mut body,
                &stop,
            )
        };
        let valid = b"1. e4 e5 (1... c5 { Sicilian }) 2. Nf3 *";
        assert!(edit(Collection::Games, valid).is_err());
        assert!(edit(Collection::Repertoires, b"1. e4 (1. Ke3) *").is_err());
        assert!(
            edit(
                Collection::Repertoires,
                b"[FEN \"4k3/8/8/8/8/8/4P3/4K3 w - - 0 1\"]\n\n1. e4 *"
            )
            .is_err()
        );
        let action = json!({"value":name,"digest":digest});
        assert_eq!(opening(Some(&root), &action).unwrap().len(), 2);
        assert_eq!(edit(Collection::Repertoires, valid).unwrap()["name"], name);
        assert!(opening(Some(&root), &action).is_err());
        assert!(edit(Collection::Repertoires, source).is_err());
        assert_eq!(fs::read(path).unwrap(), valid);
        assert_eq!(fs::read_dir(dir).unwrap().count(), 1);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn restore_keeps_names_and_rejects_conflicts_and_unsafe_paths() {
        let root = std::env::temp_dir().join(key().expect("folder"));
        let stop = AtomicBool::new(false);
        let restore = |folder, name, mut body: &[u8]| {
            upload(
                Some(&root),
                folder,
                Upload::Restore(name),
                body.len(),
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
            assert!(restore(Collection::Games, bad, first).is_err());
        }
        let name = "Écossaise 1.pgn";
        assert_eq!(
            restore(Collection::Repertoires, name, first).expect("new")["name"],
            name
        );
        assert!(restore(Collection::Repertoires, name, other).is_err());
        assert_eq!(
            fs::read(root.join("repertoires").join(name)).expect("original"),
            first
        );
        assert_eq!(
            list(Some(&root), Collection::Games, 0).expect("empty"),
            json!([])
        );
        assert_eq!(
            list(Some(&root), Collection::Repertoires, 0).expect("repertoires"),
            json!([name])
        );
        restore(Collection::Games, name, other).expect("separate game");
        stop.store(true, Ordering::Release);
        assert!(restore(Collection::Games, "cancel.pgn", first).is_err());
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
        assert!(
            upload(
                Some(&root),
                Collection::Games,
                Upload::Restore("new.pgn"),
                data.len(),
                &mut data,
                &AtomicBool::new(false)
            )
            .is_err()
        );
        assert!(list(Some(&root), Collection::Games, 0).is_err());
        assert_eq!(
            fs::read_dir(root.join("config")).expect("intact").count(),
            0
        );
        fs::remove_dir_all(root).expect("cleanup");
    }
}
