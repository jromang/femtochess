//! Makes and checks FemtoChess's signed releases (`crates/sdpack`): the manifest `latest.json`,
//! from the installer's `sd-pack.json` and the firmware's application image; its detached
//! signature; the key pair that signs it.
//!
//!     femtochess-pack keygen --out ~/.config/femtochess/release.key
//!     femtochess-pack release --pack tools/installer/sd-pack.json --firmware app.bin \
//!         --board corep4x --version 0.2.0 --firmware-url URL [--firmware-version 0.2.0] \
//!         --out latest.json
//!     femtochess-pack sign --key ~/.config/femtochess/release.key latest.json
//!     femtochess-pack verify [--test-key] latest.json
//!     femtochess-pack check-image --bootloader bootloader.bin [--version 0.2.0] app.bin
//!
//! - `keygen` writes the private key (readable by its owner only, never over a file; its folder
//!   is made readable by its owner only if it is missing) and the public key beside it (`.pub`),
//!   and prints the public key alone.
//! - `release` fills in the firmware's size and SHA-256 (`espflash save-image`'s application
//!   image); its version is the release's unless `--firmware-version` says otherwise. Without
//!   `--firmware`, the release is card content only.
//! - `sign` writes `FILE.sig`, the 64 raw bytes of the Ed25519 signature of FILE's bytes.
//! - `verify` checks it as the boards do: with the release key, and with the test key too after
//!   `--test-key` (`crates/sdpack/keys/test.key`, for tests and local servers only).
//! - `check-image` checks an application image (`espflash save-image`) as a board's install mode
//!   does before it writes one (`boards/corep4x/src/install.rs`): ESP-IDF's image header, its
//!   segments, checksum and appended SHA-256, its application description; and that the chips the
//!   bootloader of the same build starts start it too: the same chip, the same chip revisions in
//!   the header (an image saved without that bootloader takes espflash's own bootloader's, which
//!   the boards refuse). With `--version`, the description's version must be that one.

use std::fs::{DirBuilder, OpenOptions};
use std::io::Write;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

use ed25519_dalek::{Signer as _, SigningKey};
use femtochess_sdpack::{
    Firmware, Manifest, RELEASE_KEY, SCHEMA, Signer, TEST_KEY, Trusted, Version, hex, parse_key,
};
use sha2::{Digest, Sha256};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

const USAGE: &str = "usage:
  femtochess-pack keygen --out PATH
  femtochess-pack release --pack sd-pack.json [--firmware IMAGE --board BOARD --firmware-url URL \
[--firmware-version X.Y.Z]] --version X.Y.Z --out latest.json
  femtochess-pack sign --key PATH FILE
  femtochess-pack verify [--test-key] FILE
  femtochess-pack check-image --bootloader BOOTLOADER [--version X.Y.Z] IMAGE";

/// The public key's file beside the private key's: the same name, `.pub`.
fn public_path(private: &Path) -> Result<PathBuf> {
    let public = private.with_extension("pub");
    if public == private {
        return Err(format!(
            "{}: give the private key another extension",
            private.display()
        )
        .into());
    }
    Ok(public)
}

/// A key file: a comment, then the key in hexadecimal (`femtochess_sdpack::parse_key` reads it).
fn key_text(comment: &str, key: &[u8; 32]) -> String {
    format!("# {comment}\n{}\n", hex(key))
}

/// Makes a key pair: the private key at `out`, readable by its owner only, the public key beside
/// it. Never over an existing file. The public key, in hexadecimal.
fn keygen(out: &Path) -> Result<String> {
    let public = public_path(out)?;
    for path in [out, public.as_path()] {
        if path.symlink_metadata().is_ok() {
            return Err(format!("{} exists: it is not overwritten", path.display()).into());
        }
    }
    if let Some(folder) = out
        .parent()
        .filter(|f| !f.as_os_str().is_empty() && !f.exists())
    {
        DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(folder)?;
    }
    let mut seed = [0u8; 32];
    getrandom::fill(&mut seed).map_err(|e| format!("no randomness: {e}"))?;
    let key = SigningKey::from_bytes(&seed);
    let public_key = key.verifying_key().to_bytes();
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(out)?;
    file.write_all(
        key_text(
            "Ed25519 private key (its seed), made by femtochess-pack keygen: never share it",
            key.as_bytes(),
        )
        .as_bytes(),
    )?;
    file.sync_all()?;
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o644)
        .open(&public)?
        .write_all(
            key_text(
                "Ed25519 public key, made by femtochess-pack keygen",
                &public_key,
            )
            .as_bytes(),
        )?;
    Ok(hex(&public_key))
}

/// The private key of a key file. What the file holds never goes into an error.
fn read_signing_key(path: &Path) -> Result<SigningKey> {
    let text = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let seed = parse_key(&text).ok_or_else(|| format!("{}: not a key file", path.display()))?;
    let key = SigningKey::from_bytes(&seed);
    // The test key is public anyway.
    if let Ok(meta) = path.metadata()
        && meta.permissions().mode() & 0o077 != 0
        && key.verifying_key().to_bytes() != TEST_KEY
    {
        eprintln!(
            "warning: {} can be read by others than its owner",
            path.display()
        );
    }
    Ok(key)
}

/// Whether `bytes` are an ESP-IDF application image (`espflash save-image`): the image's magic
/// byte, then its application description first.
fn is_application_image(bytes: &[u8]) -> bool {
    bytes.first() == Some(&0xe9) && bytes.get(32..36) == Some(&0xabcd_5432u32.to_le_bytes()[..])
}

/// ESP-IDF's image format (`esp_image_format.h`, `esp_app_desc.h`): the header's magic byte and
/// size, a segment's header, the most segments, the checksum's seed, the application
/// description's magic word, and where its fields are.
const IMAGE_MAGIC: u8 = 0xe9;
const IMAGE_HEADER: usize = 24;
const SEGMENT_HEADER: usize = 8;
const MAX_SEGMENTS: u8 = 16;
const CHECKSUM_SEED: u8 = 0xef;
const APP_DESC_MAGIC: u32 = 0xabcd_5432;
const APP_DESC: usize = IMAGE_HEADER + SEGMENT_HEADER;
/// In the description: its version, project's name, build time and date, ESP-IDF's version, the
/// eFuse block revisions it accepts.
const DESC_VERSION: usize = 16;
const DESC_PROJECT: usize = 48;
const DESC_TIME: usize = 80;
const DESC_DATE: usize = 96;
const DESC_IDF: usize = 112;
const DESC_EFUSE_BLOCKS: usize = 176;
/// A full chip revision that says "any" (`max_chip_rev_full`, `max_efuse_blk_rev_full`).
const ANY_REVISION: u16 = 0xffff;

/// What an image's header says: the chip it is for, the chip revisions it runs on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Header {
    chip: u16,
    min_rev: u16,
    max_rev: u16,
}

impl Header {
    /// The header of an ESP-IDF image (an application or a bootloader).
    fn read(bytes: &[u8]) -> Result<Header> {
        if bytes.len() < IMAGE_HEADER || bytes[0] != IMAGE_MAGIC {
            return Err("not an ESP-IDF image (its magic byte)".into());
        }
        let word = |at: usize| u16::from_le_bytes([bytes[at], bytes[at + 1]]);
        Ok(Header {
            chip: word(12),
            min_rev: word(15),
            max_rev: word(17),
        })
    }
}

/// A full revision (major × 100 + minor) as ESP-IDF writes it: `v3.1`; 0xFFFF is any.
fn revision(full: u16) -> String {
    if full == ANY_REVISION {
        "any".into()
    } else {
        format!("v{}.{}", full / 100, full % 100)
    }
}

/// A zero-ended text field of the description.
fn text_field(bytes: &[u8]) -> String {
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    String::from_utf8_lossy(&bytes[..end]).into_owned()
}

/// What `check-image` found in an application image.
#[derive(Debug)]
struct AppImage {
    header: Header,
    /// The bootloader's.
    bootloader: Header,
    segments: u8,
    /// Its bytes up to its checksum and appended SHA-256.
    len: usize,
    hash_appended: bool,
    efuse_blocks: (u16, u16),
    version: String,
    project: String,
    built: String,
    idf: String,
}

/// Checks an application image as a board's install mode does, against the bootloader of the
/// same build: ESP-IDF's header for that bootloader's chip and its chip revisions (all of them:
/// `espflash save-image --bootloader` writes the range from 0 to the bootloader's highest), its
/// segments up to its checksum, the checksum, the SHA-256 appended, nothing after them but
/// padding, the application description.
fn check_image(image: &[u8], bootloader: &[u8]) -> Result<AppImage> {
    let header = Header::read(image)?;
    let theirs = Header::read(bootloader).map_err(|e| format!("the bootloader: {e}"))?;
    if header.chip != theirs.chip {
        return Err(format!(
            "an image for chip 0x{:04x}, the bootloader's is 0x{:04x}",
            header.chip, theirs.chip
        )
        .into());
    }
    // ESP-IDF's bootloader starts an application on a chip of revision `min_rev` or above, up to
    // `max_rev` (`bootloader_common_check_chip_validity`): every revision the bootloader runs on
    // must be in the image's range.
    let covers = header.min_rev <= theirs.min_rev
        && (header.max_rev == ANY_REVISION
            || (theirs.max_rev != ANY_REVISION && header.max_rev >= theirs.max_rev));
    if !covers {
        return Err(format!(
            "its header says chip revisions {} to {}, which leaves out some of the bootloader's, \
             {} to {}: the boards would not start it (save it with this bootloader: espflash \
             save-image --bootloader)",
            revision(header.min_rev),
            revision(header.max_rev),
            revision(theirs.min_rev),
            revision(theirs.max_rev)
        )
        .into());
    }
    let segments = image[1];
    if segments == 0 || segments > MAX_SEGMENTS {
        return Err(format!("{segments} segments").into());
    }
    let mut at = IMAGE_HEADER;
    let mut checksum = CHECKSUM_SEED;
    for n in 0..segments {
        let segment = image
            .get(at..at + SEGMENT_HEADER)
            .ok_or_else(|| format!("segment {n}'s header past the image's end"))?;
        let len = u32::from_le_bytes([segment[4], segment[5], segment[6], segment[7]]) as usize;
        let data = image
            .get(at + SEGMENT_HEADER..at + SEGMENT_HEADER + len)
            .ok_or_else(|| format!("segment {n} past the image's end"))?;
        checksum = data.iter().fold(checksum, |sum, b| sum ^ b);
        at += SEGMENT_HEADER + len;
    }
    // The checksum byte ends the image, padded to 16 bytes; then the SHA-256 if appended.
    let end = (at + 1).next_multiple_of(16);
    if image.get(end - 1) != Some(&checksum) {
        return Err("its checksum is not its segments'".into());
    }
    let hash_appended = image[23] == 1;
    let len = end + if hash_appended { 32 } else { 0 };
    if image.len() < len {
        return Err(format!("its segments say {len} bytes, the file has {}", image.len()).into());
    }
    if image[len..].iter().any(|&b| b != 0xff && b != 0) {
        return Err(format!("bytes after its end ({len} bytes)").into());
    }
    if hash_appended && Sha256::digest(&image[..end]).as_slice() != &image[end..len] {
        return Err("its appended SHA-256 is not its content's".into());
    }
    let desc = image
        .get(APP_DESC..APP_DESC + DESC_EFUSE_BLOCKS + 4)
        .filter(|d| d[..4] == APP_DESC_MAGIC.to_le_bytes())
        .ok_or("no application description in its first segment")?;
    let word = |at: usize| u16::from_le_bytes([desc[at], desc[at + 1]]);
    let efuse_blocks = (word(DESC_EFUSE_BLOCKS), word(DESC_EFUSE_BLOCKS + 2));
    if efuse_blocks.1 != ANY_REVISION && efuse_blocks.0 > efuse_blocks.1 {
        return Err(format!(
            "eFuse block revisions {} to {}",
            revision(efuse_blocks.0),
            revision(efuse_blocks.1)
        )
        .into());
    }
    Ok(AppImage {
        header,
        bootloader: theirs,
        segments,
        len,
        hash_appended,
        efuse_blocks,
        version: text_field(&desc[DESC_VERSION..DESC_PROJECT]),
        project: text_field(&desc[DESC_PROJECT..DESC_TIME]),
        built: format!(
            "{} {}",
            text_field(&desc[DESC_DATE..DESC_IDF]),
            text_field(&desc[DESC_TIME..DESC_DATE])
        ),
        idf: text_field(&desc[DESC_IDF..DESC_IDF + 32]),
    })
}

/// A chip's name, from its id in ESP-IDF's images (`esp_chip_id_t`).
fn chip_name(chip: u16) -> String {
    match chip {
        0x0012 => "ESP32-P4".into(),
        other => format!("chip 0x{other:04x}"),
    }
}

/// The firmware a release names.
struct Image<'a> {
    bytes: &'a [u8],
    board: &'a str,
    url: &'a str,
    /// None: the release's.
    version: Option<&'a str>,
}

/// The manifest of release `version`: the card content of `pack` (a manifest, schema 1 or 2)
/// and the firmware `image`, if any, its size and SHA-256 filled in. Checked as the boards read
/// it.
fn release(pack: &[u8], version: &str, image: Option<Image<'_>>) -> Result<Manifest> {
    let pack = Manifest::parse(pack)?;
    let release = Version::parse(version)?;
    let firmware = match image {
        None => None,
        Some(image) => {
            if !is_application_image(image.bytes) {
                return Err(
                    "the firmware is not an application image (espflash save-image)".into(),
                );
            }
            Some(Firmware {
                board: image.board.to_owned(),
                version: match image.version {
                    Some(version) => Version::parse(version)?,
                    None => release.clone(),
                },
                url: image.url.to_owned(),
                size: u64::try_from(image.bytes.len())?,
                sha256: hex(&Sha256::digest(image.bytes)),
            })
        }
    };
    let manifest = Manifest {
        schema: SCHEMA,
        release: Some(release),
        comment: pack.comment,
        firmware,
        items: pack.items,
    };
    Ok(Manifest::parse(&manifest.to_json())?)
}

/// The detached signature's file: `FILE.sig`.
fn signature_path(file: &Path) -> PathBuf {
    let mut name = file.as_os_str().to_owned();
    name.push(".sig");
    PathBuf::from(name)
}

/// Signs the manifest `file` with the key in `key`: the signature's file and the public key.
fn sign(key: &Path, file: &Path) -> Result<(PathBuf, [u8; 32])> {
    let key = read_signing_key(key)?;
    let data = std::fs::read(file).map_err(|e| format!("{}: {e}", file.display()))?;
    Manifest::parse(&data).map_err(|e| format!("{}: {e}", file.display()))?;
    let signature = key.sign(&data).to_bytes();
    let path = signature_path(file);
    std::fs::write(&path, signature)?;
    Ok((path, key.verifying_key().to_bytes()))
}

/// Checks the manifest `file` with its signature as the boards do.
fn verify(file: &Path, trusted: Trusted) -> Result<(Manifest, Signer)> {
    let data = std::fs::read(file).map_err(|e| format!("{}: {e}", file.display()))?;
    let path = signature_path(file);
    let signature = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(Manifest::verified(&data, &signature, trusted)?)
}

fn whose(public: &[u8; 32]) -> &'static str {
    if *public == RELEASE_KEY {
        "the release key"
    } else if *public == TEST_KEY {
        "the test key"
    } else {
        "a key FemtoChess does not trust"
    }
}

fn megabytes(bytes: u64) -> String {
    format!("{:.1} MB", bytes as f64 / 1e6)
}

fn main() -> std::process::ExitCode {
    match run() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("femtochess-pack: {error}");
            std::process::ExitCode::FAILURE
        }
    }
}

fn run() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let command = args.next().ok_or(USAGE)?;
    let mut options = std::collections::HashMap::new();
    let mut files = Vec::new();
    let mut test_key = false;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--test-key" => test_key = true,
            "--help" | "-h" => {
                println!("{USAGE}");
                return Ok(());
            }
            flag if flag.starts_with("--") => {
                let value = args
                    .next()
                    .ok_or_else(|| format!("{flag} needs a value\n{USAGE}"))?;
                options.insert(flag.to_owned(), value);
            }
            _ => files.push(PathBuf::from(arg)),
        }
    }
    let option = |name: &str| {
        options
            .get(name)
            .map(String::as_str)
            .ok_or_else(|| format!("{name} is missing\n{USAGE}"))
    };
    match command.as_str() {
        "keygen" => {
            let out = PathBuf::from(option("--out")?);
            let public = keygen(&out)?;
            println!(
                "private key: {} (readable by you only: never share it)",
                out.display()
            );
            println!("public key:  {}", public_path(&out)?.display());
            println!("{public}");
        }
        "release" => {
            let pack = std::fs::read(option("--pack")?)?;
            let image_bytes = match options.get("--firmware") {
                Some(path) => Some(std::fs::read(path).map_err(|e| format!("{path}: {e}"))?),
                None => None,
            };
            let image = match &image_bytes {
                Some(bytes) => Some(Image {
                    bytes,
                    board: option("--board")?,
                    url: option("--firmware-url")?,
                    version: options.get("--firmware-version").map(String::as_str),
                }),
                None => None,
            };
            let manifest = release(&pack, option("--version")?, image)?;
            let out = option("--out")?;
            std::fs::write(out, manifest.to_json())?;
            let files: u64 = manifest.items.iter().map(|i| i.files.len() as u64).sum();
            let bytes: u64 = manifest
                .items
                .iter()
                .flat_map(|i| &i.files)
                .map(|f| f.size)
                .sum();
            println!(
                "{out}: release {}, {} items, {files} files ({})",
                manifest
                    .release
                    .as_ref()
                    .map(ToString::to_string)
                    .unwrap_or_default(),
                manifest.items.len(),
                megabytes(bytes)
            );
            match &manifest.firmware {
                Some(f) => println!(
                    "firmware {} {}: {}, SHA-256 {}",
                    f.board,
                    f.version,
                    megabytes(f.size),
                    f.sha256
                ),
                None => println!("no firmware: card content only"),
            }
        }
        "sign" => {
            let [file] = files.as_slice() else {
                return Err(USAGE.into());
            };
            let (signature, public) = sign(Path::new(option("--key")?), file)?;
            println!(
                "{}: signed with {} ({})",
                signature.display(),
                whose(&public),
                hex(&public)
            );
        }
        "verify" => {
            let [file] = files.as_slice() else {
                return Err(USAGE.into());
            };
            let trusted = if test_key {
                Trusted::ReleaseAndTest
            } else {
                Trusted::Release
            };
            let (manifest, signer) = verify(file, trusted)?;
            let signer = match signer {
                Signer::Release => "the release key",
                Signer::Test => "the test key",
            };
            println!(
                "{}: good signature, by {signer}; release {}, {}, {} items",
                file.display(),
                manifest
                    .release
                    .as_ref()
                    .map(ToString::to_string)
                    .unwrap_or_else(|| "none".into()),
                match &manifest.firmware {
                    Some(f) => format!("firmware {} {}", f.board, f.version),
                    None => "no firmware".into(),
                },
                manifest.items.len()
            );
        }
        "check-image" => {
            let [file] = files.as_slice() else {
                return Err(USAGE.into());
            };
            let read =
                |path: &Path| std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()));
            let image = read(file)?;
            let bootloader_path = Path::new(option("--bootloader")?);
            let found = check_image(&image, &read(bootloader_path)?)
                .map_err(|e| format!("{}: {e}", file.display()))?;
            if let Some(version) = options.get("--version")
                && found.version != *version
            {
                return Err(format!(
                    "{}: version {}, not {version}",
                    file.display(),
                    found.version
                )
                .into());
            }
            println!(
                "{}: an application image for the {}, chip revisions {} to {} (those of {}: {} \
                 to {}), eFuse blocks {} to {}; {} bytes, {} segments, checksum good{}; {} {}, \
                 ESP-IDF {}, built {}",
                file.display(),
                chip_name(found.header.chip),
                revision(found.header.min_rev),
                revision(found.header.max_rev),
                bootloader_path.display(),
                revision(found.bootloader.min_rev),
                revision(found.bootloader.max_rev),
                revision(found.efuse_blocks.0),
                revision(found.efuse_blocks.1),
                found.len,
                found.segments,
                if found.hash_appended {
                    ", SHA-256 appended and good"
                } else {
                    ""
                },
                found.project,
                found.version,
                found.idf,
                found.built
            );
        }
        _ => return Err(USAGE.into()),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const SD_PACK: &[u8] = include_bytes!("../../../tools/installer/sd-pack.json");
    const TEST_PRIVATE_KEY: &str = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../crates/sdpack/keys/test.key"
    );

    fn folder(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("femtochess-pack-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    /// An application image's first bytes, and some more.
    fn image() -> Vec<u8> {
        let mut bytes = vec![0u8; 4096];
        bytes[0] = 0xe9;
        bytes[32..36].copy_from_slice(&0xabcd_5432u32.to_le_bytes());
        for (i, b) in bytes.iter_mut().enumerate().skip(36) {
            *b = (i * 31 % 251) as u8;
        }
        bytes
    }

    /// An ESP-IDF image's header: one segment, for the ESP32-P4, chip revisions `min` to `max`.
    fn header(chip: u16, min: u16, max: u16) -> Vec<u8> {
        let mut header = vec![0u8; IMAGE_HEADER];
        header[0] = IMAGE_MAGIC;
        header[1] = 1;
        header[12..14].copy_from_slice(&chip.to_le_bytes());
        header[15..17].copy_from_slice(&min.to_le_bytes());
        header[17..19].copy_from_slice(&max.to_le_bytes());
        header[23] = 1;
        header
    }

    /// A whole application image as `espflash save-image` writes one: its header, one segment
    /// holding the application description and some code, the checksum, the SHA-256.
    fn app_image(min: u16, max: u16) -> Vec<u8> {
        let mut data = vec![0u8; 256 + 64];
        data[..4].copy_from_slice(&APP_DESC_MAGIC.to_le_bytes());
        data[DESC_VERSION..DESC_VERSION + 5].copy_from_slice(b"0.2.0");
        data[DESC_PROJECT..DESC_PROJECT + 10].copy_from_slice(b"femtochess");
        data[DESC_TIME..DESC_TIME + 8].copy_from_slice(b"15:00:00");
        data[DESC_DATE..DESC_DATE + 11].copy_from_slice(b"Dec 18 2026");
        data[DESC_IDF..DESC_IDF + 6].copy_from_slice(b"v6.1.1");
        data[DESC_EFUSE_BLOCKS + 2..DESC_EFUSE_BLOCKS + 4].copy_from_slice(&99u16.to_le_bytes());
        for (i, b) in data.iter_mut().enumerate().skip(256) {
            *b = (i * 37 % 251) as u8;
        }
        let mut image = header(0x0012, min, max);
        image.extend_from_slice(&0x4ff0_0000u32.to_le_bytes());
        image.extend_from_slice(&(data.len() as u32).to_le_bytes());
        image.extend_from_slice(&data);
        let checksum = data.iter().fold(CHECKSUM_SEED, |sum, b| sum ^ b);
        image.resize((image.len() + 1).next_multiple_of(16), 0);
        *image.last_mut().expect("a byte") = checksum;
        let digest = Sha256::digest(&image);
        image.extend_from_slice(&digest);
        image
    }

    #[test]
    fn check_image_takes_an_image_the_boards_start() {
        let bootloader = header(0x0012, 300, 399);
        let found =
            check_image(&app_image(300, 399), &bootloader).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(found.header.chip, 0x0012);
        assert_eq!(
            (
                revision(found.header.min_rev),
                revision(found.header.max_rev)
            ),
            ("v3.0".into(), "v3.99".into())
        );
        assert_eq!(
            (found.version.as_str(), found.project.as_str()),
            ("0.2.0", "femtochess")
        );
        assert_eq!(found.idf, "v6.1.1");
        assert_eq!(found.built, "Dec 18 2026 15:00:00");
        assert_eq!(found.efuse_blocks, (0, 99));
        assert!(found.hash_appended);
        // As espflash saves it with that bootloader: from v0.0; any revision.
        assert!(check_image(&app_image(0, 399), &bootloader).is_ok());
        assert!(check_image(&app_image(0, ANY_REVISION), &bootloader).is_ok());
        // Padded after its end, as a partition read back is.
        let mut padded = app_image(300, 399);
        padded.extend_from_slice(&[0xff; 64]);
        assert!(check_image(&padded, &bootloader).is_ok());
    }

    #[test]
    fn check_image_refuses_what_the_boards_would_not_start() {
        let bootloader = header(0x0012, 300, 399);
        let error = |image: &[u8], bootloader: &[u8]| {
            check_image(image, bootloader)
                .err()
                .map(|e| e.to_string())
                .unwrap_or_default()
        };
        // Saved without our bootloader: espflash's own range, up to v1.99.
        let e = error(&app_image(0, 199), &bootloader);
        assert!(
            e.contains("chip revisions v0.0 to v1.99") && e.contains("v3.0 to v3.99"),
            "{e}"
        );
        assert!(
            !error(&app_image(301, 399), &bootloader).is_empty(),
            "v3.0 left out"
        );
        assert!(
            !error(&app_image(300, 398), &bootloader).is_empty(),
            "v3.99 left out"
        );
        assert!(error(&app_image(300, 399), &header(0x0005, 300, 399)).contains("chip 0x0012"));
        let mut changed = app_image(300, 399);
        changed[IMAGE_HEADER + SEGMENT_HEADER + 300] ^= 1;
        assert!(error(&changed, &bootloader).contains("checksum"));
        let mut hashed = app_image(300, 399);
        let last = hashed.len() - 1;
        hashed[last] ^= 1;
        assert!(error(&hashed, &bootloader).contains("SHA-256"));
        let whole = app_image(300, 399);
        assert!(error(&whole[..whole.len() - 10], &bootloader).contains("file has"));
        let mut more = app_image(300, 399);
        more.extend_from_slice(b"more");
        assert!(error(&more, &bootloader).contains("after its end"));
        let mut merged = app_image(300, 399);
        merged[0] = 0xff;
        assert!(error(&merged, &bootloader).contains("magic"));
        let mut no_desc = app_image(300, 399);
        no_desc[APP_DESC] ^= 0xff;
        // The checksum first: the description's magic is in the segment.
        assert!(!error(&no_desc, &bootloader).is_empty());
    }

    fn mode(path: &Path) -> u32 {
        path.metadata()
            .map(|m| m.permissions().mode() & 0o777)
            .unwrap_or_default()
    }

    #[test]
    fn keygen_writes_a_private_key_its_owner_alone_reads() {
        let dir = folder("keygen");
        let private = dir.join("keys/release.key");
        let printed = keygen(&private).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(mode(&dir.join("keys")), 0o700, "the missing folder");
        assert_eq!(mode(&private), 0o600);
        let public = dir.join("keys/release.pub");
        let public_key =
            parse_key(&std::fs::read(&public).unwrap_or_default()).expect("a public key");
        assert_eq!(
            printed,
            hex(&public_key),
            "the public key is what is printed"
        );
        let key = read_signing_key(&private).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(key.verifying_key().to_bytes(), public_key, "a pair");
        assert_ne!(printed, hex(key.as_bytes()), "never the private key");
        // Never over a key.
        let before = std::fs::read(&private).unwrap_or_default();
        assert!(keygen(&private).is_err());
        assert_eq!(std::fs::read(&private).unwrap_or_default(), before);
        std::fs::remove_file(&public).unwrap_or_else(|e| panic!("{e}"));
        assert!(
            keygen(&private).is_err(),
            "the private key alone is enough to refuse"
        );
        assert_eq!(std::fs::read(&private).unwrap_or_default(), before);
        assert!(
            keygen(&dir.join("keys/odd.pub")).is_err(),
            "it would be its own public key"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_key_files_content_is_never_in_an_error() {
        let dir = folder("badkey");
        std::fs::create_dir_all(&dir).unwrap_or_else(|e| panic!("{e}"));
        let path = dir.join("bad.key");
        let secret = "0123456789abcdef".repeat(4);
        std::fs::write(&path, format!("{secret}\n{secret}\n")).unwrap_or_else(|e| panic!("{e}"));
        let error = read_signing_key(&path)
            .err()
            .map(|e| e.to_string())
            .unwrap_or_default();
        assert!(error.contains("not a key file"), "{error}");
        assert!(!error.contains(&secret[..16]));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn release_fills_in_the_firmware() {
        let image = image();
        let manifest = release(
            SD_PACK,
            "0.2.0",
            Some(Image {
                bytes: &image,
                board: "corep4x",
                url: "https://example.org/femtochess-0.2.0.bin",
                version: None,
            }),
        )
        .unwrap_or_else(|e| panic!("{e}"));
        let pack = Manifest::parse(SD_PACK).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(manifest.schema, 2);
        assert_eq!(
            manifest
                .release
                .as_ref()
                .map(ToString::to_string)
                .as_deref(),
            Some("0.2.0")
        );
        assert_eq!(manifest.items, pack.items, "the card's content as it was");
        assert_eq!(manifest.comment, pack.comment);
        let firmware = manifest.firmware.expect("a firmware");
        assert_eq!(firmware.board, "corep4x");
        assert_eq!(firmware.version.to_string(), "0.2.0");
        assert_eq!(firmware.size, 4096);
        assert_eq!(firmware.sha256, hex(&Sha256::digest(&image)));
    }

    #[test]
    fn release_of_card_content_and_of_an_older_firmware() {
        let card_only = release(SD_PACK, "0.2.1", None).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(card_only.firmware, None);
        let image = image();
        let named = release(
            SD_PACK,
            "0.2.1",
            Some(Image {
                bytes: &image,
                board: "corep4x",
                url: "https://example.org/a.bin",
                version: Some("0.2.0"),
            }),
        )
        .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(
            named.firmware.map(|f| f.version.to_string()).as_deref(),
            Some("0.2.0")
        );
    }

    #[test]
    fn release_refuses_what_is_wrong() {
        let mut merged = image();
        merged[0] = 0xff;
        let image = image();
        let with = |bytes, url, version| {
            release(
                SD_PACK,
                version,
                Some(Image {
                    bytes,
                    board: "corep4x",
                    url,
                    version: None,
                }),
            )
        };
        assert!(
            with(&merged, "https://example.org/a.bin", "0.2.0").is_err(),
            "not an app image"
        );
        assert!(with(&image, "nowhere", "0.2.0").is_err(), "not a URL");
        assert!(
            with(&image, "https://example.org/a.bin", "0.2").is_err(),
            "not a version"
        );
        assert!(release(b"{}", "0.2.0", None).is_err(), "not a pack");
    }

    #[test]
    fn signs_and_verifies_a_release_with_the_test_key() {
        let dir = folder("sign");
        std::fs::create_dir_all(&dir).unwrap_or_else(|e| panic!("{e}"));
        let latest = dir.join("latest.json");
        let manifest = release(SD_PACK, "0.2.0", None).unwrap_or_else(|e| panic!("{e}"));
        std::fs::write(&latest, manifest.to_json()).unwrap_or_else(|e| panic!("{e}"));
        let (signature, public) =
            sign(Path::new(TEST_PRIVATE_KEY), &latest).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(signature, dir.join("latest.json.sig"));
        assert_eq!(
            std::fs::read(&signature)
                .map(|s| s.len())
                .unwrap_or_default(),
            64,
            "raw bytes"
        );
        assert_eq!(public, TEST_KEY);
        let (read, signer) =
            verify(&latest, Trusted::ReleaseAndTest).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!((read, signer), (manifest, Signer::Test));
        assert!(
            verify(&latest, Trusted::Release).is_err(),
            "the test key only when asked for"
        );
        // A modified byte.
        let mut bytes = std::fs::read(&latest).unwrap_or_default();
        let at = bytes.len() / 2;
        bytes[at] ^= 0x20;
        std::fs::write(&latest, &bytes).unwrap_or_else(|e| panic!("{e}"));
        assert!(verify(&latest, Trusted::ReleaseAndTest).is_err());
        // Not a manifest: not signed.
        std::fs::write(&latest, b"{}").unwrap_or_else(|e| panic!("{e}"));
        assert!(sign(Path::new(TEST_PRIVATE_KEY), &latest).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
