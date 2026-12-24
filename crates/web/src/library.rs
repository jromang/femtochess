//! User PGNs only. Stage uploads beside the destination so a short write never
//! exposes a partial game. The worker serialises transfers and never replaces a game.
use super::*;
use femtochess_core::record::{Record, next_game};
use std::{fs, io::BufReader, path::Path};

fn directory(root: Option<&Path>, folder: &str) -> io::Result<PathBuf> {
    let dir = root.ok_or_else(invalid)?.join(folder);
    if dir.is_symlink() {
        return Err(invalid());
    }
    Ok(dir)
}
fn allowed(name: &str) -> bool {
    name.len() <= 255
        && !name.starts_with('.')
        && !name.contains(['/', '\\', ':', '\0'])
        && name.to_ascii_lowercase().ends_with(".pgn")
}
pub fn list(root: Option<&Path>, offset: usize) -> Value {
    let Ok(dir) = directory(root, "games") else {
        return json!([]);
    };
    let names: Vec<_> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|file| file.file_type().is_ok_and(|t| t.is_file()))
        .filter_map(|file| file.file_name().into_string().ok())
        .filter(|name| allowed(name))
        .skip(offset)
        .take(64)
        .collect();
    json!(names)
}
pub fn download(root: Option<&Path>, name: &str, s: &mut TcpStream) -> io::Result<()> {
    let path = directory(root, "games")?.join(name);
    if !allowed(name) || path.is_symlink() || !path.is_file() {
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
pub fn upload(
    root: Option<&Path>,
    folder: &str,
    name: &str,
    length: usize,
    input: &mut impl Read,
    stop: &AtomicBool,
) -> io::Result<Value> {
    let dir = directory(root, folder)?;
    if !(1..=16 * 1024 * 1024).contains(&length)
        || name.is_empty()
        || name.len() > 96
        || !name
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"_- ".contains(&c))
    {
        return Err(invalid());
    }
    fs::create_dir_all(&dir)?;
    let id = key()?;
    let name = format!("{}-{}.pgn", name, &id[..8]);
    let temp = dir.join(format!(".{id}.part"));
    let dest = dir.join(&name);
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
        if count == 0 || dest.exists() || stop.load(Ordering::Acquire) {
            return Err(invalid());
        }
        fs::rename(&temp, dest)?;
        Ok(json!({"name":name,"games":count}))
    };
    let res = install();
    if res.is_err() {
        let _ = fs::remove_file(temp);
    }
    res
}

pub fn install_rom(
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
    if dest.exists() {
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
        if stop.load(Ordering::Acquire) || dest.exists() {
            return Err(invalid());
        }
        fs::rename(&temp, dest)
    })();
    if result.is_err() {
        let _ = fs::remove_file(temp);
    }
    result
}
