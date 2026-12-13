//! ROMs from the user's files. FemtoChess knows each machine's program by its hashes
//! ([`KNOWN`], the same as `tools/installer/roms.json`), never the ROM itself: it looks for it in
//! whatever the user gives (a MAME set, a collection of sets, zips within zips) and installs it
//! as MAME's set on the card (`engines/retro/rebel5.zip`…), where the machines read it.

use std::io::Read;
use std::path::Path;

use sha2::{Digest, Sha256};

/// A program FemtoChess knows: its MAME set, the file's name in it, and its hashes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KnownRom {
    pub set: &'static str,
    /// The machine, for the screens.
    pub name: &'static str,
    pub file: &'static str,
    pub size: usize,
    pub crc32: u32,
    pub sha256: [u8; 32],
}

const fn hex32(text: &str) -> [u8; 32] {
    let b = text.as_bytes();
    let mut out = [0u8; 32];
    let mut i = 0;
    while i < 32 {
        out[i] = (nibble(b[2 * i]) << 4) | nibble(b[2 * i + 1]);
        i += 1;
    }
    out
}

const fn nibble(c: u8) -> u8 {
    match c {
        b'0'..=b'9' => c - b'0',
        b'a'..=b'f' => c - b'a' + 10,
        _ => 0,
    }
}

/// The programs FemtoChess knows (`tools/installer/roms.json`).
pub const KNOWN: [KnownRom; 3] = [
    KnownRom {
        set: "rebel5",
        name: "Rebel 5.0 1986",
        file: "rebel5.bin",
        size: 32768,
        crc32: 0x1723_2752,
        sha256: hex32("89d1854f1b2a46a8e5cfc3d1c781dd17060cfb5a33e61d955ebaf889b75a002e"),
    },
    KnownRom {
        set: "mm4",
        name: "MM IV 1987",
        file: "710",
        size: 32768,
        crc32: 0xf68a_4124,
        sha256: hex32("5baa777949f1ab84865b50e88550db6d49e64b4b95f02ff4d2e489cc47aefd54"),
    },
    KnownRom {
        set: "mm5",
        name: "MM V 1990",
        file: "mm5.bin",
        size: 32768,
        crc32: 0x89c3_d9d2,
        sha256: hex32("0db6454d3ae2d7e8c6b43134ed3e63cb53cf05a76141544093d10539b040ad34"),
    },
];

/// A file in a zip archive, from its central directory.
struct Entry<'a> {
    name: &'a [u8],
    method: u16,
    crc: u32,
    packed: usize,
    size: usize,
    local: usize,
}

fn u16_at(bytes: &[u8], at: usize) -> Option<u16> {
    bytes
        .get(at..at + 2)
        .map(|b| u16::from_le_bytes([b[0], b[1]]))
}

fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    bytes
        .get(at..at + 4)
        .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

/// The entries of a zip archive; none if it is not one.
fn entries(zip: &[u8]) -> Vec<Entry<'_>> {
    // The end of the central directory: its signature, searched from the end (past a comment).
    let Some(end) = (0..zip.len().saturating_sub(21))
        .rev()
        .take(0x1_0000 + 22)
        .find(|&at| u32_at(zip, at) == Some(0x0605_4b50))
    else {
        return Vec::new();
    };
    let (Some(count), Some(start)) = (u16_at(zip, end + 10), u32_at(zip, end + 16)) else {
        return Vec::new();
    };
    let mut at = start as usize;
    let mut out = Vec::new();
    for _ in 0..count {
        let Some((entry, next)) = entry_at(zip, at) else {
            break;
        };
        out.push(entry);
        at = next;
    }
    out
}

/// The central directory's entry at `at`, and where the next one starts.
fn entry_at(zip: &[u8], at: usize) -> Option<(Entry<'_>, usize)> {
    if u32_at(zip, at)? != 0x0201_4b50 {
        return None;
    }
    let name_len = usize::from(u16_at(zip, at + 28)?);
    let next = at
        + 46
        + name_len
        + usize::from(u16_at(zip, at + 30)?)
        + usize::from(u16_at(zip, at + 32)?);
    Some((
        Entry {
            name: zip.get(at + 46..at + 46 + name_len)?,
            method: u16_at(zip, at + 10)?,
            crc: u32_at(zip, at + 16)?,
            packed: u32_at(zip, at + 20)? as usize,
            size: u32_at(zip, at + 24)? as usize,
            local: u32_at(zip, at + 42)? as usize,
        },
        next,
    ))
}

/// An entry's bytes, unpacked (stored or deflated) and checked against its CRC-32.
fn unpack(zip: &[u8], entry: &Entry<'_>) -> Option<Vec<u8>> {
    if u32_at(zip, entry.local)? != 0x0403_4b50 {
        return None;
    }
    let data = entry.local
        + 30
        + usize::from(u16_at(zip, entry.local + 26)?)
        + usize::from(u16_at(zip, entry.local + 28)?);
    let bytes = zip.get(data..data.checked_add(entry.packed)?)?;
    let unpacked = match entry.method {
        0 => bytes.to_vec(),
        8 => {
            let mut out = Vec::with_capacity(entry.size);
            flate2::read::DeflateDecoder::new(bytes)
                .take(entry.size as u64 + 1)
                .read_to_end(&mut out)
                .ok()?;
            out
        }
        _ => return None,
    };
    (unpacked.len() == entry.size && crc32(&unpacked) == entry.crc).then_some(unpacked)
}

/// The file in a zip archive whose CRC-32 is `crc`, unpacked and checked.
pub fn from_zip(zip: &[u8], crc: u32) -> Option<Vec<u8>> {
    entries(zip)
        .iter()
        .find(|e| e.crc == crc)
        .and_then(|e| unpack(zip, e))
}

/// The CRC-32 of zip files.
pub fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = flate2::Crc::new();
    crc.update(bytes);
    crc.sum()
}

/// How deep zips may nest (a collection of MAME sets is a zip of zips).
const DEPTH: usize = 4;
/// The largest zip unpacked from another to be searched.
const LARGEST_INNER: usize = 64 << 20;

/// The programs of `known` found in `file`: the file itself, or a file of a zip, of a zip in a
/// zip…, each checked by its SHA-256; one copy each.
pub fn scan<'k>(file: &[u8], known: &'k [KnownRom]) -> Vec<(&'k KnownRom, Vec<u8>)> {
    let mut found = Vec::new();
    look(file, known, DEPTH, &mut found);
    found
}

/// The program of `known` these bytes are, by their SHA-256.
fn matches<'k>(bytes: &[u8], known: &'k [KnownRom]) -> Option<&'k KnownRom> {
    let candidates: Vec<&KnownRom> = known.iter().filter(|k| k.size == bytes.len()).collect();
    if candidates.is_empty() {
        return None;
    }
    let sum: [u8; 32] = Sha256::digest(bytes).into();
    candidates.into_iter().find(|k| k.sha256 == sum)
}

/// How deep a folder's folders are searched.
const FOLDERS: usize = 16;

/// The programs of `known` found in the files of `dir` and its folders (a download, an
/// emulator's ROMs): ROM-sized files and zips, each searched as [`scan`] does; one copy each.
/// Files that cannot be read are passed over.
pub fn scan_dir<'k>(
    dir: &Path,
    known: &'k [KnownRom],
) -> std::io::Result<Vec<(&'k KnownRom, Vec<u8>)>> {
    let mut found = Vec::new();
    let mut folders = vec![(std::fs::read_dir(dir)?, 0)];
    while let Some((folder, depth)) = folders.pop() {
        for entry in folder.flatten() {
            // Symbolic links are not followed: they may loop.
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            let path = entry.path();
            if kind.is_dir() && depth < FOLDERS {
                if let Ok(inner) = std::fs::read_dir(&path) {
                    folders.push((inner, depth + 1));
                }
                continue;
            }
            let size = entry.metadata().map_or(0, |m| m.len());
            let is_zip = path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("zip"));
            let rom_sized = known.iter().any(|k| k.size as u64 == size);
            if !kind.is_file() || !(rom_sized || is_zip && size <= u64::from(u32::MAX)) {
                continue;
            }
            if let Ok(bytes) = std::fs::read(&path) {
                for (rom, rom_bytes) in scan(&bytes, known) {
                    keep(&mut found, rom, rom_bytes);
                }
            }
            if found.len() == known.len() {
                return Ok(found);
            }
        }
    }
    Ok(found)
}

/// Keeps the first copy of each program.
fn keep<'k>(found: &mut Vec<(&'k KnownRom, Vec<u8>)>, rom: &'k KnownRom, bytes: Vec<u8>) {
    if !found.iter().any(|(k, _)| k.set == rom.set) {
        found.push((rom, bytes));
    }
}

fn look<'k>(
    file: &[u8],
    known: &'k [KnownRom],
    depth: usize,
    found: &mut Vec<(&'k KnownRom, Vec<u8>)>,
) {
    if let Some(rom) = matches(file, known) {
        keep(found, rom, file.to_vec());
        return;
    }
    if depth == 0 {
        return;
    }
    for entry in entries(file) {
        let is_zip = entry.name.len() > 4
            && entry.name[entry.name.len() - 4..].eq_ignore_ascii_case(b".zip");
        if is_zip && entry.size <= LARGEST_INNER {
            if let Some(inner) = unpack(file, &entry) {
                look(&inner, known, depth - 1, found);
            }
        } else if known
            .iter()
            .any(|k| k.size == entry.size && k.crc32 == entry.crc)
            && let Some(bytes) = unpack(file, &entry)
            && let Some(rom) = matches(&bytes, known)
        {
            keep(found, rom, bytes);
        }
    }
}

/// A MAME set of one file, stored: what goes on the card as `engines/retro/<set>.zip`.
pub fn set_zip(rom: &KnownRom, bytes: &[u8]) -> Vec<u8> {
    let name = rom.file.as_bytes();
    let crc = crc32(bytes);
    let size = bytes.len() as u32;
    // The fields shared by the local header and the directory's entry.
    let mut shared = Vec::new();
    shared.extend(20u16.to_le_bytes()); // version needed
    shared.extend(0u16.to_le_bytes()); // flags
    shared.extend(0u16.to_le_bytes()); // stored
    shared.extend([0; 4]); // time and date
    shared.extend(crc.to_le_bytes());
    shared.extend(size.to_le_bytes());
    shared.extend(size.to_le_bytes());
    shared.extend((name.len() as u16).to_le_bytes());
    shared.extend(0u16.to_le_bytes()); // extra
    let mut zip = Vec::new();
    zip.extend(0x0403_4b50u32.to_le_bytes());
    zip.extend(&shared);
    zip.extend(name);
    zip.extend(bytes);
    let directory = zip.len() as u32;
    let mut central = Vec::new();
    central.extend(0x0201_4b50u32.to_le_bytes());
    central.extend(20u16.to_le_bytes()); // made by
    central.extend(&shared);
    central.extend([0; 10]); // comment, disk, attributes
    central.extend(0u32.to_le_bytes()); // the local header's offset
    central.extend(name);
    zip.extend(&central);
    zip.extend(0x0605_4b50u32.to_le_bytes());
    zip.extend([0; 4]);
    zip.extend(1u16.to_le_bytes());
    zip.extend(1u16.to_le_bytes());
    zip.extend((central.len() as u32).to_le_bytes());
    zip.extend(directory.to_le_bytes());
    zip.extend(0u16.to_le_bytes());
    zip
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    /// A zip of files, deflated or stored, as archives come.
    fn zip_of(files: &[(&str, &[u8])], deflate: bool) -> Vec<u8> {
        let mut zip = Vec::new();
        let mut central = Vec::new();
        for &(name, data) in files {
            let packed = if deflate {
                let mut out = Vec::new();
                let mut encoder =
                    flate2::write::DeflateEncoder::new(&mut out, flate2::Compression::default());
                encoder.write_all(data).expect("deflate");
                encoder.finish().expect("deflate");
                out
            } else {
                data.to_vec()
            };
            let offset = zip.len() as u32;
            let mut header = Vec::new();
            header.extend(20u16.to_le_bytes());
            header.extend(0u16.to_le_bytes());
            header.extend((if deflate { 8u16 } else { 0 }).to_le_bytes());
            header.extend([0; 4]);
            header.extend(crc32(data).to_le_bytes());
            header.extend((packed.len() as u32).to_le_bytes());
            header.extend((data.len() as u32).to_le_bytes());
            header.extend((name.len() as u16).to_le_bytes());
            header.extend(0u16.to_le_bytes());
            zip.extend(0x0403_4b50u32.to_le_bytes());
            zip.extend(&header);
            zip.extend(name.as_bytes());
            zip.extend(&packed);
            central.extend(0x0201_4b50u32.to_le_bytes());
            central.extend(20u16.to_le_bytes());
            central.extend(&header);
            central.extend([0; 10]);
            central.extend(offset.to_le_bytes());
            central.extend(name.as_bytes());
        }
        let directory = zip.len() as u32;
        zip.extend(&central);
        zip.extend(0x0605_4b50u32.to_le_bytes());
        zip.extend([0; 4]);
        zip.extend((files.len() as u16).to_le_bytes());
        zip.extend((files.len() as u16).to_le_bytes());
        zip.extend((central.len() as u32).to_le_bytes());
        zip.extend(directory.to_le_bytes());
        zip.extend(0u16.to_le_bytes());
        zip
    }

    /// A made-up program and the table row that knows it.
    fn fake() -> (Vec<u8>, KnownRom) {
        let rom: Vec<u8> = (0..32768u32).map(|i| (i * 13 % 251) as u8).collect();
        let known = KnownRom {
            set: "fake",
            name: "Fake 1999",
            file: "fake.bin",
            size: rom.len(),
            crc32: crc32(&rom),
            sha256: Sha256::digest(&rom).into(),
        };
        (rom, known)
    }

    #[test]
    fn finds_the_file_by_its_crc() {
        let (rom, known) = fake();
        let zip = zip_of(&[("readme.txt", b"hello"), ("fake.bin", &rom)], true);
        assert_eq!(from_zip(&zip, known.crc32), Some(rom));
        assert_eq!(from_zip(&zip, 0x1234_5678), None);
        assert_eq!(crc32(b"123456789"), 0xcbf4_3926);
    }

    #[test]
    fn finds_known_programs_in_zips_within_zips() {
        let (rom, known) = fake();
        let set = zip_of(&[("renamed.rom", &rom), ("other.bin", &[7; 32768])], true);
        let collection = zip_of(
            &[("emu/roms/fake.zip", &set), ("emu/readme.txt", b"x")],
            false,
        );
        let outer = zip_of(&[("pack/collection.zip", &collection)], true);
        let found = scan(&outer, std::slice::from_ref(&known));
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].1, rom);
        // The file alone; and a file that only looks like it (same size and CRC, another
        // SHA-256 in the table) is refused.
        assert_eq!(scan(&rom, std::slice::from_ref(&known)).len(), 1);
        let mut liar = known;
        liar.sha256[0] ^= 1;
        assert!(scan(&outer, &[liar]).is_empty());
    }

    #[test]
    fn finds_known_programs_in_a_folder() {
        let (rom, known) = fake();
        let dir = std::env::temp_dir().join(format!("femtochess-rom-{}", std::process::id()));
        let deep = dir.join("download/roms");
        std::fs::create_dir_all(&deep).expect("folders");
        std::fs::write(dir.join("readme.txt"), b"hello").expect("write");
        std::fs::write(dir.join("damaged.zip"), [1, 2, 3]).expect("write");
        std::fs::write(deep.join("fake.zip"), zip_of(&[("a.bin", &rom)], true)).expect("write");
        let found = scan_dir(&dir, std::slice::from_ref(&known)).expect("a folder");
        std::fs::remove_dir_all(&dir).expect("clean");
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].1, rom);
        assert!(scan_dir(&dir, &[known]).is_err(), "no such folder");
    }

    #[test]
    fn writes_a_set_the_machines_read() {
        let (rom, known) = fake();
        let zip = set_zip(&known, &rom);
        assert_eq!(from_zip(&zip, known.crc32), Some(rom.clone()));
        assert_eq!(scan(&zip, &[known]).len(), 1);
    }

    #[test]
    fn the_table_is_the_installers() {
        let json: serde_json::Value =
            serde_json::from_str(include_str!("../../../tools/installer/roms.json")).expect("json");
        let roms = json["roms"].as_array().expect("roms");
        assert_eq!(roms.len(), KNOWN.len());
        for (row, known) in roms.iter().zip(KNOWN) {
            assert_eq!(row["set"], known.set);
            assert_eq!(row["name"], known.name);
            assert_eq!(row["file"], known.file);
            assert_eq!(row["size"], known.size);
            assert_eq!(row["crc32"], format!("{:08x}", known.crc32));
            let sha: String = known.sha256.iter().map(|b| format!("{b:02x}")).collect();
            assert_eq!(row["sha256"], sha);
        }
    }
}
