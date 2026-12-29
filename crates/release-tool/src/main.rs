//! Makes and checks FemtoChess's signed releases (`crates/sdpack`): the manifest `latest.json`,
//! from the installer's `sd-pack.json` and the firmware's application image; its detached
//! signature; the key pair that signs it.
//!
//! ```text
//! release-tool keygen --out ~/.config/femtochess/release.key
//! release-tool release --pack tools/installer/sd-pack.json --firmware app.bin \
//!     --board corep4x --version 0.2.0 --firmware-url URL [--firmware-version 0.2.0] \
//!     --out latest.json
//! release-tool sign --key ~/.config/femtochess/release.key --firmware app.bin latest.json
//! release-tool verify [--test-key] latest.json
//! release-tool check-image --bootloader bootloader.bin [--version 0.2.0] app.bin
//! ```
//!
//! - `keygen` writes the private key (readable by its owner only, never over a file; its folder
//!   is made readable by its owner only if it is missing) and the public key beside it (`.pub`),
//!   and prints the public key alone.
//! - `release` fills in the firmware's size and SHA-256 (`espflash save-image`'s application
//!   image); its version is the release's unless `--firmware-version` says otherwise. Without
//!   `--firmware`, the release is card content only.
//! - `sign` writes `FILE.sig`, the 64 raw bytes of the Ed25519 signature of FILE's bytes. But with
//!   the test key, it asks for the image that the manifest names, and refuses one built for tests
//!   (`release_image`).
//! - `verify` checks it as the boards do: with the release key, and with the test key too after
//!   `--test-key` (`crates/sdpack/keys/test.key`, for tests and local servers only).
//! - `check-image` refuses an image built for tests, then checks it (`espflash save-image`'s
//!   application image) as a board's install mode does before it writes one (`boards/corep4x/src/install.rs`): ESP-IDF's image header, its
//!   segments, checksum and appended SHA-256, its application description; and that the chips the
//!   bootloader of the same build starts start it too: the same chip, the same chip revisions in
//!   the header (an image saved without that bootloader takes espflash's own bootloader's, which
//!   the boards refuse). With `--version`, the description's version must be that one.

mod release_image;

use std::collections::HashMap;
use std::fs::{DirBuilder, OpenOptions};
use std::io::Write;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

use ed25519_dalek::{Signer as _, SigningKey};
use femtochess_sdpack::{
    Firmware, KEY_SET, Manifest, RELEASE_KEY, SCHEMA, Signer, TEST_KEY, Trusted, Version, hex,
    parse_key,
};
use femtochess_update::image::{self, ANY_REVISION, Description, Header};
use sha2::{Digest, Sha256};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

const USAGE: &str = "usage:
  release-tool keygen --out PATH
  release-tool release --pack sd-pack.json [--firmware IMAGE --board BOARD --firmware-url URL \
[--firmware-version X.Y.Z]] --version X.Y.Z --out latest.json
  release-tool sign --key PATH [--firmware IMAGE] FILE
  release-tool verify [--test-key] FILE
  release-tool check-image --bootloader BOOTLOADER [--version X.Y.Z] IMAGE";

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
            "Ed25519 private key (its seed), made by release-tool keygen: never share it",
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
                "Ed25519 public key, made by release-tool keygen",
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

/// A full revision (major × 100 + minor) as ESP-IDF writes it: `v3.1`; 0xFFFF is any.
fn revision(full: u16) -> String {
    if full == ANY_REVISION {
        "any".into()
    } else {
        format!("v{}.{}", full / 100, full % 100)
    }
}

/// What `check-image` found in an application image.
#[derive(Debug)]
struct AppImage {
    header: Header,
    size: usize,
    /// The bootloader's.
    bootloader: Header,
    description: Description,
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
    // ESP-IDF's bootloader starts an application on a chip of revision `min_revision` or above, up
    // to `max_revision` (`bootloader_common_check_chip_validity`): every revision the bootloader
    // runs on must be in the image's range.
    let covers = header.min_revision <= theirs.min_revision
        && (header.max_revision == ANY_REVISION
            || (theirs.max_revision != ANY_REVISION && header.max_revision >= theirs.max_revision));
    if !covers {
        return Err(format!(
            "its header says chip revisions {} to {}, which leaves out some of the bootloader's, \
             {} to {}: the boards would not start it (save it with this bootloader: espflash \
             save-image --bootloader)",
            revision(header.min_revision),
            revision(header.max_revision),
            revision(theirs.min_revision),
            revision(theirs.max_revision)
        )
        .into());
    }
    let size = image::check(image)?;
    let description = Description::read(image)?;
    let (min, max) = (description.min_efuse_blocks, description.max_efuse_blocks);
    if max != ANY_REVISION && min > max {
        let (min, max) = (revision(min), revision(max));
        return Err(format!("eFuse block revisions {min} to {max}").into());
    }
    Ok(AppImage {
        header,
        size,
        bootloader: theirs,
        description,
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
            if Header::read(image.bytes).is_err() || Description::read(image.bytes).is_err() {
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
        keys: Some(KEY_SET),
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
/// Any key but the test key signs what boards install: the manifest's `firmware`, checked.
fn sign(key: &Path, file: &Path, firmware: Option<&Path>) -> Result<(PathBuf, [u8; 32])> {
    let key = read_signing_key(key)?;
    let read = |path: &Path| std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()));
    let data = read(file)?;
    let manifest = Manifest::parse(&data).map_err(|e| format!("{}: {e}", file.display()))?;
    if key.verifying_key().to_bytes() != TEST_KEY
        && let Some(named) = &manifest.firmware
    {
        let image = firmware.ok_or("--firmware is missing: the image that the manifest names")?;
        release_image::check_named(named, &read(image)?)
            .map_err(|e| format!("{}: {e}: not signed", image.display()))?;
    }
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
            eprintln!("release-tool: {error}");
            std::process::ExitCode::FAILURE
        }
    }
}

/// The command line after the command.
#[derive(Debug, Default)]
struct Options {
    named: HashMap<String, String>,
    files: Vec<PathBuf>,
    test_key: bool,
    help: bool,
}

impl Options {
    fn read(mut args: impl Iterator<Item = String>) -> Result<Options> {
        let mut options = Options::default();
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "--test-key" => options.test_key = true,
                "--help" | "-h" => options.help = true,
                flag if flag.starts_with("--") => {
                    let value = args
                        .next()
                        .ok_or_else(|| format!("{flag} needs a value\n{USAGE}"))?;
                    options.named.insert(flag.to_owned(), value);
                }
                _ => options.files.push(PathBuf::from(arg)),
            }
        }
        Ok(options)
    }

    fn value(&self, name: &str) -> Result<&str> {
        let value = self.named.get(name).map(String::as_str);
        Ok(value.ok_or_else(|| format!("{name} is missing\n{USAGE}"))?)
    }

    /// The one file of the command.
    fn file(&self) -> Result<&Path> {
        match self.files.as_slice() {
            [file] => Ok(file),
            _ => Err(USAGE.into()),
        }
    }
}

fn run() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let command = args.next().ok_or(USAGE)?;
    let options = Options::read(args)?;
    if options.help {
        println!("{USAGE}");
        return Ok(());
    }
    match command.as_str() {
        "keygen" => run_keygen(&options),
        "release" => run_release(&options),
        "sign" => run_sign(&options),
        "verify" => run_verify(&options),
        "check-image" => run_check_image(&options),
        _ => Err(USAGE.into()),
    }
}

fn run_keygen(options: &Options) -> Result<()> {
    let out = PathBuf::from(options.value("--out")?);
    let public = keygen(&out)?;
    println!(
        "private key: {} (readable by you only: never share it)",
        out.display()
    );
    println!("public key:  {}", public_path(&out)?.display());
    println!("{public}");
    Ok(())
}

fn run_release(options: &Options) -> Result<()> {
    let pack = std::fs::read(options.value("--pack")?)?;
    let image_bytes = match options.named.get("--firmware") {
        Some(path) => Some(std::fs::read(path).map_err(|e| format!("{path}: {e}"))?),
        None => None,
    };
    let image = match &image_bytes {
        Some(bytes) => Some(Image {
            bytes,
            board: options.value("--board")?,
            url: options.value("--firmware-url")?,
            version: options.named.get("--firmware-version").map(String::as_str),
        }),
        None => None,
    };
    let manifest = release(&pack, options.value("--version")?, image)?;
    let out = options.value("--out")?;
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
            .map_or_default(ToString::to_string),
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
    Ok(())
}

fn run_sign(options: &Options) -> Result<()> {
    let file = options.file()?;
    let firmware = options.named.get("--firmware").map(Path::new);
    let (signature, public) = sign(Path::new(options.value("--key")?), file, firmware)?;
    println!(
        "{}: signed with {} ({})",
        signature.display(),
        whose(&public),
        hex(&public)
    );
    Ok(())
}

fn run_verify(options: &Options) -> Result<()> {
    let file = options.file()?;
    let trusted = if options.test_key {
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
            .map_or_else(|| "none".into(), ToString::to_string),
        match &manifest.firmware {
            Some(f) => format!("firmware {} {}", f.board, f.version),
            None => "no firmware".into(),
        },
        manifest.items.len()
    );
    Ok(())
}

fn run_check_image(options: &Options) -> Result<()> {
    let file = options.file()?;
    let read = |path: &Path| std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()));
    let image = read(file)?;
    release_image::check(&image).map_err(|e| format!("{}: {e}", file.display()))?;
    let bootloader_path = Path::new(options.value("--bootloader")?);
    let found = check_image(&image, &read(bootloader_path)?)
        .map_err(|e| format!("{}: {e}", file.display()))?;
    if let Some(version) = options.named.get("--version")
        && found.description.version != *version
    {
        return Err(format!(
            "{}: version {}, not {version}",
            file.display(),
            found.description.version
        )
        .into());
    }
    let (header, description) = (found.header, &found.description);
    println!(
        "{}: an application image for the {}, chip revisions {} to {} (those of {}: {} \
         to {}), eFuse blocks {} to {}; {} bytes, {} segments, checksum good{}; {} {}, \
         ESP-IDF {}, built {}",
        file.display(),
        chip_name(header.chip),
        revision(header.min_revision),
        revision(header.max_revision),
        bootloader_path.display(),
        revision(found.bootloader.min_revision),
        revision(found.bootloader.max_revision),
        revision(description.min_efuse_blocks),
        revision(description.max_efuse_blocks),
        found.size,
        header.segments,
        if header.has_digest {
            ", SHA-256 appended and good"
        } else {
            ""
        },
        description.project,
        description.version,
        description.idf,
        description.built
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use femtochess_test_support::esp_image::{self, DESCRIPTION, header};

    const SD_PACK: &[u8] = include_bytes!("../../../tools/installer/sd-pack.json");
    const TEST_PRIVATE_KEY: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../sdpack/keys/test.key");

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("release-tool-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    /// A whole application image, of chip revisions `min` to `max`.
    fn app_image(min: u16, max: u16) -> Vec<u8> {
        esp_image::app_image(min, max, &[b"code"])
    }

    #[test]
    fn an_image_check_needs_exactly_one_image_and_a_bootloader() {
        let parse = |args: &[&str]| Options::read(args.iter().map(|arg| (*arg).to_owned()));
        assert!(parse(&["app.bin", "--bootloader"]).is_err());
        for args in [vec![], vec!["a.bin", "b.bin"]] {
            assert!(parse(&args).expect("positional arguments").file().is_err());
        }
        let options = parse(&["--bootloader", "boot.bin", "app.bin"]).expect("options");
        assert_eq!(options.file().expect("single image"), Path::new("app.bin"));
        assert_eq!(
            options.value("--bootloader").expect("boot path"),
            "boot.bin"
        );
        assert!(options.value("--version").is_err());
    }

    #[test]
    fn check_image_takes_an_image_the_boards_start() {
        let bootloader = header(0x0012, 300, 399);
        let found =
            check_image(&app_image(300, 399), &bootloader).unwrap_or_else(|e| panic!("{e}"));
        let (header, description) = (found.header, found.description);
        assert_eq!(header.chip, 0x0012);
        assert_eq!(
            (revision(header.min_revision), revision(header.max_revision)),
            ("v3.0".into(), "v3.99".into())
        );
        assert_eq!(
            (description.version.as_str(), description.project.as_str()),
            ("0.2.0", "femtochess")
        );
        assert_eq!(description.idf, "v6.1.1");
        assert_eq!(description.built, "Dec 18 2026 15:00:00");
        assert_eq!(description.min_efuse_blocks, 0);
        assert_eq!(description.max_efuse_blocks, 99);
        assert!(header.has_digest);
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
                .map_or_default(|e| e.to_string())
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
        changed[DESCRIPTION + 200] ^= 1;
        assert!(error(&changed, &bootloader).contains("checksum"));
        let mut hashed = app_image(300, 399);
        let last = hashed.len() - 1;
        hashed[last] ^= 1;
        assert!(error(&hashed, &bootloader).contains("SHA-256"));
        let whole = app_image(300, 399);
        assert!(error(&whole[..whole.len() - 10], &bootloader).contains("ends early"));
        let mut more = app_image(300, 399);
        more.extend_from_slice(b"more");
        assert!(error(&more, &bootloader).contains("the file has"));
        let mut merged = app_image(300, 399);
        merged[0] = 0xff;
        assert!(error(&merged, &bootloader).contains("magic"));
        let mut no_desc = app_image(300, 399);
        no_desc[DESCRIPTION] ^= 0xff;
        // The checksum first: the description's magic is in the segment.
        assert!(!error(&no_desc, &bootloader).is_empty());
    }

    fn mode(path: &Path) -> u32 {
        path.metadata()
            .map_or_default(|m| m.permissions().mode() & 0o777)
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
            .map_or_default(|e| e.to_string());
        assert!(error.contains("not a key file"), "{error}");
        assert!(!error.contains(&secret[..16]));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn release_fills_in_the_firmware() {
        let image = app_image(300, 399);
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
        assert_eq!(manifest.keys, Some(KEY_SET));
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
        assert_eq!(firmware.size, image.len() as u64);
        assert_eq!(firmware.sha256, hex(&Sha256::digest(&image)));
    }

    #[test]
    fn release_of_card_content_and_of_an_older_firmware() {
        let card_only = release(SD_PACK, "0.2.1", None).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(card_only.firmware, None);
        let image = app_image(300, 399);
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
        let mut merged = app_image(300, 399);
        merged[0] = 0xff;
        let image = app_image(300, 399);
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
            sign(Path::new(TEST_PRIVATE_KEY), &latest, None).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(signature, dir.join("latest.json.sig"));
        assert_eq!(
            std::fs::read(&signature).map_or_default(|s| s.len()),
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
        assert!(sign(Path::new(TEST_PRIVATE_KEY), &latest, None).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// What a key of ours signs, boards install: the image is there, the manifest's, and no build
    /// for the emulator.
    #[test]
    fn signs_no_release_of_an_emulators_build() {
        let dir = folder("emulator");
        let key = dir.join("release.key");
        keygen(&key).unwrap_or_else(|e| panic!("{e}"));
        let latest = dir.join("latest.json");
        let path = dir.join("app.bin");
        let publish = |image: &[u8]| {
            let firmware = Image {
                bytes: image,
                board: "corep4x",
                url: "https://example.org/a.bin",
                version: None,
            };
            let manifest =
                release(SD_PACK, "0.2.0", Some(firmware)).unwrap_or_else(|e| panic!("{e}"));
            std::fs::write(&latest, manifest.to_json()).unwrap_or_else(|e| panic!("{e}"));
            std::fs::write(&path, image).unwrap_or_else(|e| panic!("{e}"));
        };
        let error = |firmware: Option<&Path>| {
            let signed = sign(&key, &latest, firmware);
            signed.err().map_or_default(|e| e.to_string())
        };

        let emulators = esp_image::app_image(300, 399, &[image::TEST_BUILD_MARK]);
        publish(&emulators);
        assert!(error(Some(&path)).contains("built for tests"));
        assert!(!signature_path(&latest).exists());

        publish(&app_image(300, 399));
        assert!(error(None).contains("--firmware is missing"));
        assert_eq!(error(Some(&path)), "");
        assert!(signature_path(&latest).exists());
        std::fs::write(&path, &emulators).unwrap_or_else(|e| panic!("{e}"));
        assert!(error(Some(&path)).contains("the manifest's"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
