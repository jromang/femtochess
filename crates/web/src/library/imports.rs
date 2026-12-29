//! Staging on the card is shared by direct HTTPS imports and local archive readers.
//! Only catalogue identifiers ever name installed files.
use super::{ROMS, install_rom, key};
use crate::api::{RomImport, WebError};
use femtochess_platform::{Http, HttpRequest, Method};
use femtochess_romset::{
    self as rom,
    archive::{Directory, Member},
};
use femtochess_storage::{Folder, FolderFiles, NewFile, Opened};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

const MAX_DOWNLOAD: u64 = 512 << 20;
const MAX_EXPANDED: u64 = 1 << 30;
const MAX_ENTRIES: u32 = 100_000;

/// The URL is supplied by the paired owner. Never put it in a diagnostic or a progress report.
pub fn check_link(url: &str) -> Result<(), WebError> {
    let uri = url
        .parse::<tungstenite::http::Uri>()
        .map_err(|_| WebError::InvalidRomLink)?;
    let host = uri.host().ok_or(WebError::InvalidRomLink)?;
    if url.len() > 2048
        || !url.starts_with("https://")
        || url.contains(['#', '\\'])
        || uri
            .authority()
            .is_none_or(|a| !matches!(a.as_str().strip_prefix(host), Some("" | ":443")))
        || !host.contains('.')
        || !host
            .rsplit('.')
            .next()
            .is_some_and(|t| t.bytes().all(|c| c.is_ascii_alphabetic()) && t.len() >= 2)
        || !host.split('.').all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && label
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || c == b'-')
        })
    {
        return Err(WebError::InvalidRomLink);
    }
    Ok(())
}

#[derive(Debug)]
pub enum Event {
    Progress(RomImport),
    Installed(&'static str),
}

pub fn download(
    http: &dyn Http,
    url: &str,
    card: &FolderFiles,
    stop: &AtomicBool,
    report: impl FnMut(Event),
) -> Result<RomImport, WebError> {
    check_link(url)?;
    let response = http
        .send(&HttpRequest {
            method: Method::Get,
            url,
            headers: &[],
            body: &[],
            silence: Some(Duration::from_secs(20)),
        })
        .map_err(|e| {
            log::warn!("ROM download failed: {:?}", e.kind());
            WebError::DownloadFailed
        })?;
    if response.status != 200 {
        return Err(WebError::DownloadFailed);
    }
    import(response.body, card, stop, report)
}

struct Temp<'a> {
    dir: &'a Folder,
    name: String,
}
impl<'a> Temp<'a> {
    fn create(dir: &'a Folder) -> io::Result<(Self, NewFile)> {
        let name = format!(".{}.part", key()?);
        let file = dir.create_new(&name)?;
        Ok((Self { dir, name }, file))
    }
    fn open(&self) -> io::Result<Opened> {
        self.dir.open(&self.name)
    }
}
impl Drop for Temp<'_> {
    fn drop(&mut self) {
        self.dir.discard(&self.name);
    }
}

fn check(stop: &AtomicBool) -> Result<(), WebError> {
    if stop.load(Ordering::Acquire) {
        Err(WebError::TransferFailed)
    } else {
        Ok(())
    }
}

struct Output<'a> {
    file: &'a mut NewFile,
    stop: &'a AtomicBool,
}
impl Write for Output<'_> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if self.stop.load(Ordering::Acquire) {
            return Err(io::ErrorKind::ConnectionAborted.into());
        }
        self.file.write(buf)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.file.flush()
    }
}

// FAT scans the directory to open a file by name. Keeping one file per chip
// makes a large collection increasingly expensive to install and clean up.
struct Chips<'a> {
    data: Temp<'a>,
    offsets: BTreeMap<[u8; 32], u64>,
}

fn extract(
    member: &Member,
    input: &mut Opened,
    file: &mut NewFile,
    stop: &AtomicBool,
) -> Result<[u8; 32], WebError> {
    member
        .extract(input, &mut Output { file, stop })
        .map_err(|e| match e.kind() {
            io::ErrorKind::InvalidData
            | io::ErrorKind::UnexpectedEof
            | io::ErrorKind::InvalidInput => invalid(e),
            io::ErrorKind::ConnectionAborted => WebError::TransferFailed,
            _ => e.into(),
        })
}

fn receive<'a>(
    mut input: impl Read,
    dir: &'a Folder,
    stop: &AtomicBool,
    report: &mut impl FnMut(RomImport),
) -> Result<Temp<'a>, WebError> {
    let (temp, mut file) = Temp::create(dir)?;
    let mut buffer = vec![0; 8192];
    let mut bytes = 0u64;
    loop {
        check(stop)?;
        let n = input.read(&mut buffer).map_err(|e| {
            log::warn!("ROM transfer: {:?}", e.kind());
            WebError::TransferFailed
        })?;
        if n == 0 {
            break;
        }
        bytes = bytes
            .checked_add(n as u64)
            .filter(|v| *v <= MAX_DOWNLOAD)
            .ok_or(WebError::FileTooLarge)?;
        file.write_all(&buffer[..n])?;
        if bytes >> 16 != (bytes - n as u64) >> 16 {
            report(RomImport::Downloading(bytes as u32));
        }
    }
    file.finish()?;
    report(RomImport::Downloading(bytes as u32));
    Ok(temp)
}

fn digest(input: &mut Opened, stop: &AtomicBool) -> Result<[u8; 32], WebError> {
    let mut hash = Sha256::new();
    let mut buf = vec![0; 8192];
    let mut left = input.length();
    while left != 0 {
        check(stop)?;
        let n = left.min(buf.len() as u64) as usize;
        input.read_exact(&mut buf[..n])?;
        hash.update(&buf[..n]);
        left -= n as u64;
    }
    Ok(hash.finalize().into())
}

fn scan<'a>(
    root: Temp<'a>,
    stop: &AtomicBool,
    report: &mut impl FnMut(RomImport),
) -> Result<Chips<'a>, WebError> {
    let dir = root.dir;
    // Drop the current reader before the temporary files, even on cancellation. FAT may
    // refuse to remove a file if it is still open.
    let mut stack = Vec::new();
    let mut input = root.open()?;
    let mut offsets = BTreeMap::new();
    if rom::KNOWN.iter().any(|r| r.size as u64 == input.length()) {
        let size = input.length();
        let digest = digest(&mut input, stop)?;
        if rom::KNOWN
            .iter()
            .any(|r| r.size as u64 == size && r.sha256 == digest)
        {
            offsets.insert(digest, 0);
            return Ok(Chips {
                data: root,
                offsets,
            });
        }
    }
    let directory = Directory::open(&mut input).map_err(invalid)?;
    stack.push((root, directory));
    let (data, mut file) = Temp::create(dir)?;
    let mut offset = 0u64;
    let mut entries = 0;
    let mut room = MAX_EXPANDED;
    while let Some((_, cursor)) = stack.last_mut() {
        check(stop)?;
        let Some(member) = cursor.next_member(&mut input).map_err(invalid)? else {
            drop(input);
            stack.pop();
            let Some((parent, _)) = stack.last() else {
                break;
            };
            input = parent.open()?;
            continue;
        };
        entries += 1;
        if entries > MAX_ENTRIES {
            return Err(WebError::FileTooLarge);
        }
        if entries % 32 == 1 {
            report(RomImport::Scanning {
                entries,
                chips: offsets.len() as u32,
            });
        }
        let candidate = |r: &&rom::KnownRom| r.size == member.size && r.crc32 == member.crc;
        if !member.nested
            && !rom::KNOWN
                .iter()
                .filter(candidate)
                .any(|r| !offsets.contains_key(&r.sha256))
        {
            continue;
        }
        if member.nested && stack.len() >= rom::DEPTH {
            return Err(WebError::FileTooLarge);
        }
        room = room
            .checked_sub(member.size as u64)
            .ok_or(WebError::FileTooLarge)?;
        if member.nested {
            let (temp, mut child_file) = Temp::create(dir)?;
            extract(&member, &mut input, &mut child_file, stop)?;
            child_file.finish()?;
            let mut child = temp.open()?;
            let next = Directory::open(&mut child).map_err(invalid)?;
            input = child;
            stack.push((temp, next));
            continue;
        }
        let digest = extract(&member, &mut input, &mut file, stop)?;
        if !rom::KNOWN
            .iter()
            .filter(candidate)
            .any(|r| r.sha256 == digest)
        {
            return Err(WebError::InvalidRom);
        }
        offsets.entry(digest).or_insert(offset);
        offset = offset
            .checked_add(member.size as u64)
            .ok_or(WebError::FileTooLarge)?;
    }
    file.finish()?;
    Ok(Chips { data, offsets })
}

fn invalid(error: impl std::fmt::Display) -> WebError {
    log::warn!("ROM archive: {error}");
    WebError::InvalidRom
}

struct Segment {
    offset: u64,
    length: u64,
}

/// A set's chips may be shared or appear out of order in the collection.
struct Sequence<'a> {
    remaining: std::vec::IntoIter<Segment>,
    input: io::Take<&'a mut Opened>,
    stop: &'a AtomicBool,
}
impl Read for Sequence<'_> {
    fn read(&mut self, bytes: &mut [u8]) -> io::Result<usize> {
        if self.stop.load(Ordering::Acquire) {
            return Err(io::ErrorKind::ConnectionAborted.into());
        }
        while self.input.limit() == 0 {
            let Some(next) = self.remaining.next() else {
                return Ok(0);
            };
            self.input.get_mut().seek(SeekFrom::Start(next.offset))?;
            self.input.set_limit(next.length);
        }
        self.input.read(bytes)
    }
}

/// A collection is validated in full before the first set can be installed. An installed set
/// is immutable. Cancelling leaves completed sets usable and drops every staging file.
pub fn import(
    input: impl Read,
    card: &FolderFiles,
    stop: &AtomicBool,
    mut report: impl FnMut(Event),
) -> Result<RomImport, WebError> {
    card.folder(ROMS)?.create()?;
    // FAT scans a directory for each temporary file. The parent stays small
    // even when the owner imports a collection a second time.
    let parent = ROMS.rsplit_once('/').map_or(ROMS, |(parent, _)| parent);
    let staging = card.folder(parent)?;
    let mut progress = |value| report(Event::Progress(value));
    let root = receive(input, &staging, stop, &mut progress)?;
    let chips = scan(root, stop, &mut progress)?;
    let mut sets = rom::KNOWN
        .iter()
        .filter(|r| chips.offsets.contains_key(&r.sha256))
        .map(|r| r.set)
        .collect::<Vec<_>>();
    sets.sort_unstable();
    sets.dedup();
    sets.retain(|name| rom::set_files(name).all(|r| chips.offsets.contains_key(&r.sha256)));
    if sets.is_empty() {
        return Err(WebError::InvalidRom);
    }
    let mut data = chips.data.open()?;
    let total = sets.len() as u32;
    let mut installed = Vec::new();
    let mut existing = Vec::new();
    for (done, set) in sets.into_iter().enumerate() {
        check(stop)?;
        report(Event::Progress(RomImport::Installing {
            done: done as u32,
            total,
        }));
        let parts: Option<Vec<_>> = rom::set_files(set)
            .map(|r| {
                let offset = *chips.offsets.get(&r.sha256)?;
                Some(Segment {
                    offset,
                    length: r.size as u64,
                })
            })
            .collect();
        let mut source = Sequence {
            remaining: parts.ok_or(WebError::InvalidRom)?.into_iter(),
            input: (&mut data).take(0),
            stop,
        };
        let size = rom::set_files(set).map(|r| r.size).sum();
        match install_rom(Some(card), set, size, &mut source, stop) {
            Ok(()) => {
                installed.push(set.to_owned());
                report(Event::Installed(set));
            }
            Err(WebError::FileExists) => existing.push(set.to_owned()),
            Err(e) => return Err(e),
        }
    }
    Ok(RomImport::Finished {
        installed,
        existing,
    })
}
