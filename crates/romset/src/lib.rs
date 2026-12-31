//! ROMs from the user's files. FemtoChess knows each machine's program by its hashes
//! ([`KNOWN`], from the manifest `catalogue/` as `tools/installer/roms.json` is), never the ROM
//! itself: it looks for it in
//! whatever the user gives (a MAME set, a collection of sets, zips within zips) and installs it
//! as MAME's set on the card (`engines/retro/rebel5.zip`…), where the machines read it.

use std::io::Read;
use std::path::Path;

use sha2::{Digest, Sha256};

#[rustfmt::skip]
mod catalogue;
mod verified;
mod zip;

use self::catalogue::{ALIASES, FILES};
pub use self::catalogue::{CARTRIDGES, KNOWN, MACHINES};
pub use self::verified::{
    ReadError, SetError, VerifiedSet, check_set, load_set, load_set_with, read_set,
};
use crate::zip::{LARGEST, entries, unpack};
pub use crate::zip::{archive, crc32, from_zip};

/// A ROM file FemtoChess knows: its MAME set, the file's name in it, and its hashes. A set may
/// have several files, listed in the order the machine reads them.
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

/// A machine whose program is on ROMs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KnownMachine {
    /// Its MAME set, or its own identifier when it runs another's program.
    pub set: &'static str,
    /// The set whose ZIP on the card holds its program. Machines that share one differ by their
    /// processor or memory: only `set` tells which.
    pub archive: &'static str,
    /// Its name during a game and in its record.
    pub name: &'static str,
    /// The cartridges it takes, in the picker's order.
    pub cartridges: &'static [&'static str],
}

/// A cartridge, by its set and its name beside a machine's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KnownCartridge {
    pub set: &'static str,
    pub name: &'static str,
}

/// Another name for the program of a machine's set.
#[derive(Clone, Copy, Debug)]
struct Alias {
    name: &'static str,
    set: &'static str,
}

/// The machine's own set for a name that another emulator gives to its program; else the name.
pub fn canonical_set(set: &str) -> &str {
    ALIASES
        .iter()
        .find(|alias| alias.name == set)
        .map_or(set, |alias| alias.set)
}

/// The machine `set`, by any of its names.
pub fn machine(set: &str) -> Option<&'static KnownMachine> {
    let set = canonical_set(set);
    let place = MACHINES.binary_search_by_key(&set, |machine| machine.set);
    place.ok().map(|place| &MACHINES[place])
}

/// The installed ZIP stem for a machine.
pub fn archive_set(set: &str) -> &str {
    machine(set).map_or_else(|| canonical_set(set), |machine| machine.archive)
}

/// The files of a set, in the order the machine reads them.
pub fn set_files(set: &str) -> impl Iterator<Item = &'static KnownRom> + use<> {
    let place = FILES.binary_search_by_key(&archive_set(set), |files| files.0);
    let files: &[KnownRom] = place.map_or(&[], |place| {
        let (_, start, end) = FILES[place];
        &KNOWN[usize::from(start)..usize::from(end)]
    });
    files.iter()
}

/// How deep zips may nest (a collection of MAME sets is a zip of zips).
pub const DEPTH: usize = 4;
/// What the zips within a file may unpack to in all, for each of its bytes and besides: a few
/// kilobytes made on purpose would otherwise hold petabytes.
const UNPACKED: (usize, usize) = (64, 4 * LARGEST);

/// The files of `known` found in `file`: the file itself, or a file of a zip, of a zip in a
/// zip…, each checked by its SHA-256; one copy each.
pub fn scan<'k>(file: &[u8], known: &'k [KnownRom]) -> Vec<(&'k KnownRom, Vec<u8>)> {
    let mut found = Vec::new();
    let (each, besides) = UNPACKED;
    let mut room = file.len().saturating_mul(each).saturating_add(besides);
    look(file, known, DEPTH, &mut room, &mut found);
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

/// The files of `known` found in the files of `dir` and its folders (a download, an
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
            if !kind.is_file() || !(rom_sized || is_zip && u32::try_from(size).is_ok()) {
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

/// Keeps a file found, once: a file several sets share (a clone's and its parent's) counts for
/// them all.
fn keep<'k>(found: &mut Vec<(&'k KnownRom, Vec<u8>)>, rom: &'k KnownRom, bytes: Vec<u8>) {
    if !found.iter().any(|(k, _)| k.sha256 == rom.sha256) {
        found.push((rom, bytes));
    }
}

/// Looks in a file, and in the zips within it as long as there is `room` for what they unpack to.
fn look<'k>(
    file: &[u8],
    known: &'k [KnownRom],
    depth: usize,
    room: &mut usize,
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
        if is_zip && entry.size <= LARGEST {
            let Some(left) = room.checked_sub(entry.size) else {
                return;
            };
            *room = left;
            if let Some(inner) = unpack(file, &entry) {
                look(&inner, known, depth - 1, room, found);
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

/// The sets whose files were all found, each as MAME's set to put on the card as
/// `engines/retro/<set>.zip`: (set, zip).
pub fn complete_sets(found: &[(&KnownRom, Vec<u8>)]) -> Vec<(&'static str, Vec<u8>)> {
    let mut sets: Vec<&'static str> = KNOWN.iter().map(|k| k.set).collect();
    sets.dedup();
    sets.into_iter()
        .filter_map(|set| {
            let files: Option<Vec<(&KnownRom, &[u8])>> = set_files(set)
                .map(|k| {
                    found
                        .iter()
                        .find(|(f, _)| f.sha256 == k.sha256)
                        .map(|(_, bytes)| (k, bytes.as_slice()))
                })
                .collect();
            Some((set, set_zip(&files?)))
        })
        .collect()
}

/// A MAME set: its files, stored.
pub fn set_zip(files: &[(&KnownRom, &[u8])]) -> Vec<u8> {
    let mut zip = Vec::new();
    write_zip(
        &mut zip,
        files.iter().map(|(r, b)| (*r, b.len(), crc32(b))),
        |i, out| std::io::Write::write_all(out, files[i].1),
    )
    .expect("writing to a Vec cannot fail");
    zip
}

/// Assemble a canonical MAME archive directly from consecutive verified chips.
/// The caller stages the file until all chips have passed SHA-256 verification.
pub fn stream_set(
    set: &str,
    input: &mut impl Read,
    out: &mut impl std::io::Write,
) -> std::io::Result<()> {
    stream_chips(&set_files(set).collect::<Vec<_>>(), input, out)
}

fn stream_chips(
    chips: &[&KnownRom],
    input: &mut impl Read,
    out: &mut impl std::io::Write,
) -> std::io::Result<()> {
    if chips.is_empty() {
        return Err(std::io::ErrorKind::InvalidInput.into());
    }
    let mut buffer = vec![0; 8192];
    write_zip(
        out,
        chips.iter().map(|&r| (r, r.size, r.crc32)),
        |i, out| {
            let chip = chips[i];
            let mut hash = Sha256::new();
            let mut left = chip.size;
            while left > 0 {
                let n = left.min(buffer.len());
                input.read_exact(&mut buffer[..n])?;
                hash.update(&buffer[..n]);
                out.write_all(&buffer[..n])?;
                left -= n;
            }
            if hash.finalize().as_slice() != chip.sha256 {
                return Err(std::io::ErrorKind::InvalidData.into());
            }
            Ok(())
        },
    )
}

#[test]
fn streamed_set_matches_the_installer_and_rejects_bad_chips() {
    let a = vec![3; 9000];
    let b = vec![4; 32];
    let chip = |file, bytes: &[u8]| KnownRom {
        file,
        set: "fixture",
        name: "test",
        size: bytes.len(),
        crc32: crc32(bytes),
        sha256: Sha256::digest(bytes).into(),
    };
    let first = chip("a", &a);
    let second = chip("b", &b);
    let chips = [&first, &second];
    let mut input = [a.as_slice(), b.as_slice()].concat();
    let mut zip = Vec::new();
    stream_chips(&chips, &mut input.as_slice(), &mut zip).expect("valid");
    assert_eq!(zip, set_zip(&[(&first, &a), (&second, &b)]));
    assert!(stream_chips(&chips, &mut a.as_slice(), &mut Vec::new()).is_err());
    input[a.len()] ^= 1;
    assert!(stream_chips(&chips, &mut input.as_slice(), &mut Vec::new()).is_err());
}

fn write_zip<'a, W: std::io::Write>(
    zip: &mut W,
    files: impl ExactSizeIterator<Item = (&'a KnownRom, usize, u32)>,
    mut write: impl FnMut(usize, &mut W) -> std::io::Result<()>,
) -> std::io::Result<()> {
    let mut central = Vec::new();
    let mut offset = 0u32;
    let count = files.len() as u16;
    for (i, (rom, size, crc)) in files.enumerate() {
        let name = rom.file.as_bytes();
        let size = size as u32;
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
        central.extend(0x0201_4b50u32.to_le_bytes());
        central.extend(20u16.to_le_bytes()); // made by
        central.extend(&shared);
        central.extend([0; 10]); // comment, disk, attributes
        central.extend(offset.to_le_bytes()); // the local header's offset
        central.extend(name);
        zip.write_all(&0x0403_4b50u32.to_le_bytes())?;
        zip.write_all(&shared)?;
        zip.write_all(name)?;
        write(i, zip)?;
        offset += 30 + name.len() as u32 + size;
    }
    let directory = offset;
    zip.write_all(&central)?;
    zip.write_all(&0x0605_4b50u32.to_le_bytes())?;
    zip.write_all(&[0; 4])?;
    zip.write_all(&count.to_le_bytes())?;
    zip.write_all(&count.to_le_bytes())?;
    zip.write_all(&(central.len() as u32).to_le_bytes())?;
    zip.write_all(&directory.to_le_bytes())?;
    zip.write_all(&0u16.to_le_bytes())?;
    Ok(())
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

    /// Each set gives its own files, in their order, and each machine is found by its set.
    #[test]
    fn every_set_has_its_files() {
        for known in &KNOWN {
            let files: Vec<_> = KNOWN.iter().filter(|k| k.set == known.set).collect();
            if archive_set(known.set) == known.set {
                assert_eq!(set_files(known.set).collect::<Vec<_>>(), files);
            }
        }
        for wanted in &MACHINES {
            assert_eq!(machine(wanted.set), Some(wanted));
            assert!(set_files(wanted.set).next().is_some(), "{}", wanted.set);
        }
        assert_eq!(set_files("nothing").count(), 0);
        assert_eq!(machine("nothing"), None);
    }

    #[test]
    fn a_directory_crc_is_only_a_lookup_hint_for_the_chip_hash() {
        let chip = set_files("rebel5").next().expect("single chip");
        let data = vec![0x5a; chip.size];
        for deflate in [false, true] {
            let mut zip = zip_of(&[("test.bin", &data)], deflate);
            let at = zip.len() - 6;
            let dir = u32::from_le_bytes(zip[at..at + 4].try_into().expect("four bytes")) as usize;
            zip[dir + 16..dir + 20].copy_from_slice(&chip.crc32.to_le_bytes());
            assert!(matches!(
                read_set(&mut std::io::Cursor::new(&zip), chip.set),
                Err(ReadError::Extract { .. })
            ));
            assert!(matches!(
                check_set(&mut std::io::Cursor::new(&zip), chip.set),
                Err(ReadError::Extract { .. })
            ));
            let error = |sha256: fn(&[u8]) -> Option<[u8; 32]>| {
                load_set_with(&zip, chip.set, sha256).map(|_| "a set")
            };
            assert_eq!(
                load_set(&zip, chip.set).map(|_| "a set"),
                Err(SetError::Other(chip.file))
            );
            assert_eq!(error(|_| None), Err(SetError::Unchecked(chip.file)));
            let loaded = load_set_with(&zip, chip.set, |bytes| {
                assert_eq!(bytes, data);
                Some(chip.sha256)
            });
            let loaded = loaded.expect("the fake verifier accepted the chip");
            assert_eq!(loaded.set(), chip.set);
            let shared = loaded.shared_bytes();
            assert_eq!(loaded.bytes().as_ptr(), shared.as_ptr());
            assert_eq!(loaded.into_bytes(), data);
            assert_eq!(shared.as_ref(), data);
            zip[dir + 24..dir + 28].copy_from_slice(&1u32.to_le_bytes());
            assert_eq!(
                load_set_with(&zip, chip.set, |_| panic!("wrong size")).map(|_| "a set"),
                Err(SetError::Missing(chip.file))
            );
        }
    }

    #[test]
    fn card_readers_distinguish_unknown_sets_missing_chips_and_invalid_archives() {
        use std::io::Cursor;

        let zip = zip_of(&[("readme.txt", b"unrelated")], false);
        let chip = set_files("kgambit").next().expect("Gambit has files");
        for result in [
            read_set(&mut Cursor::new(&zip), chip.set).map(drop),
            check_set(&mut Cursor::new(&zip), chip.set),
        ] {
            assert!(
                matches!(result, Err(ReadError::Set(SetError::Missing(file))) if file == chip.file)
            );
        }
        for result in [
            read_set(&mut Cursor::new(&zip), "unknown").map(drop),
            check_set(&mut Cursor::new(&zip), "unknown"),
        ] {
            assert!(matches!(result, Err(ReadError::Set(SetError::Unknown))));
        }
        for result in [
            read_set(&mut Cursor::new([]), chip.set).map(drop),
            check_set(&mut Cursor::new([]), chip.set),
        ] {
            assert!(matches!(result, Err(ReadError::Archive(_))));
        }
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
    fn card_archives_verify_stored_and_deflated_nested_zips_before_descent() {
        use std::io::Cursor;
        let payload = vec![0x52; 3 * 1024 * 1024];
        for deflate in [false, true] {
            let nested = zip_of(&[("part.bin", &payload)], false);
            let zip = zip_of(&[("../../fake.zip", &nested), ("empty", &[])], deflate);
            let mut reader = Cursor::new(&zip);
            let mut index = archive::Directory::open(&mut reader).expect("a ZIP32 collection");
            let item = index
                .next_member(&mut reader)
                .expect("directory")
                .expect("first member");
            assert!(item.nested);
            let mut copy = Vec::new();
            let digest = item.extract(&mut reader, &mut copy).expect("valid CRC");
            assert_eq!(copy, nested);
            assert_eq!(digest, <[u8; 32]>::from(Sha256::digest(&nested)));
            assert_eq!(
                index
                    .next_member(&mut reader)
                    .expect("directory")
                    .expect("empty entry")
                    .size,
                0
            );
            assert!(index.next_member(&mut reader).expect("end").is_none());
            let mut damaged = zip;
            damaged[56] ^= 1;
            assert!(
                item.extract(&mut Cursor::new(&damaged), &mut std::io::sink())
                    .is_err()
            );
            damaged.pop();
            assert!(archive::Directory::open(&mut Cursor::new(&damaged)).is_err());
        }
    }

    #[test]
    fn finds_known_programs_in_zips_within_zips() {
        let (rom, known) = fake();
        let set = zip_of(
            &[("renamed.rom", &rom), ("other.bin", &vec![7; 32768])],
            true,
        );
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

    /// Every size and offset of an archive at its most, in turn: no program, and no gigabytes
    /// asked for.
    #[test]
    fn an_archive_that_claims_too_much() {
        let (rom, known) = fake();
        let zip = zip_of(&[("fake.bin", &rom)], true);
        let end = zip.len() - 22;
        let directory = end - (46 + "fake.bin".len());
        let names = [28, 30, 32].map(|field| (directory + field, 2));
        let sizes = [20, 24, 42].map(|field| (directory + field, 4));
        let others = [(end + 16, 4), (26, 2), (28, 2)];
        for (at, length) in names.into_iter().chain(sizes).chain(others) {
            let mut zip = zip.clone();
            zip[at..at + length].fill(0xff);
            assert_eq!(from_zip(&zip, known.crc32), None, "at {at}");
        }
        // More entries than there are: those that are there.
        let mut zip = zip;
        zip[end + 10..end + 12].fill(0xff);
        assert_eq!(from_zip(&zip, known.crc32), Some(rom));
    }

    /// An archive of archives, all of them the same few bytes: given up before long.
    #[test]
    fn archives_that_unpack_without_end() {
        let zeros = vec![0; 1 << 20];
        let bomb = zip_of(&[("a.zip", &zeros)], true);
        // The directory's one entry, a thousand times.
        let end = bomb.len() - 22;
        let entry = end - (46 + "a.zip".len());
        let mut many = bomb[..entry].to_vec();
        for _ in 0..1000 {
            many.extend(&bomb[entry..end]);
        }
        many.extend(&bomb[end..]);
        let end = many.len() - 22;
        many[end + 10..end + 12].copy_from_slice(&1000u16.to_le_bytes());
        let (_, known) = fake();
        let mut room = 3 * zeros.len();
        look(&many, &[known], DEPTH, &mut room, &mut Vec::new());
        assert_eq!(room, 0);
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
        let other: Vec<u8> = rom.iter().map(|b| b ^ 0x55).collect();
        let second = KnownRom {
            file: "fake2.bin",
            crc32: crc32(&other),
            sha256: Sha256::digest(&other).into(),
            ..known
        };
        let zip = set_zip(&[(&known, &rom), (&second, &other)]);
        assert_eq!(from_zip(&zip, known.crc32), Some(rom.clone()));
        assert_eq!(from_zip(&zip, second.crc32), Some(other.clone()));
        assert_eq!(scan(&zip, &[known, second]).len(), 2);
    }

    #[test]
    fn a_set_goes_on_the_card_only_whole() {
        let low = vec![0x11; 32768];
        let rows: Vec<&KnownRom> = set_files("supercon").collect();
        assert_eq!(rows.len(), 2);
        let found = vec![(rows[0], low.clone())];
        assert!(complete_sets(&found).is_empty(), "half a set");
        let high = vec![0x22; 32768];
        let found = vec![(rows[1], high.clone()), (rows[0], low.clone())];
        let sets = complete_sets(&found);
        assert_eq!(sets.len(), 1);
        assert_eq!(sets[0].0, "supercon");
        // Both files, in the machine's order whatever the order found.
        let zip = &sets[0].1;
        assert_eq!(from_zip(zip, crc32(&low)), Some(low));
        assert_eq!(from_zip(zip, crc32(&high)), Some(high));
        let names: Vec<&[u8]> = entries(zip).iter().map(|e| e.name).collect();
        assert_eq!(names, [&b"novag_8443"[..], b"novag_8442"]);
    }

    /// A clone's file its parent has too, found once, completes both sets.
    #[test]
    fn a_file_two_sets_share_completes_both() {
        let shared = |a: &&KnownRom| KNOWN.iter().any(|b| b.set != a.set && b.sha256 == a.sha256);
        let first = KNOWN.iter().find(shared).expect("a shared file");
        let second = KNOWN
            .iter()
            .find(|b| b.set != first.set && b.sha256 == first.sha256)
            .expect("its other set");
        let mut found = Vec::new();
        for k in set_files(first.set).chain(set_files(second.set)) {
            keep(&mut found, k, vec![0; k.size]);
        }
        let complete: Vec<&str> = complete_sets(&found).into_iter().map(|(s, _)| s).collect();
        assert!(complete.contains(&first.set) && complete.contains(&second.set));
    }
}
