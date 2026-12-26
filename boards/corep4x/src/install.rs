//! The install mode (#58): early in a start, after the board's bring-up and the card but before
//! the radio, the engines and the application, the new firmware written over the old one.
//!
//! It runs when the NVS asks for it ([`update::INSTALL_KEY`], written by the application's
//! install, `update.rs`), or as the rescue, once the starts have crashed with the card's content
//! and without it (`femtochess_board_logic::start`). It:
//! 1. keeps a copy of the image that runs on the card, `update/previous.bin`, its SHA-256, size and
//!    version beside it (`update/previous.json`) and in the NVS, unless that copy is already there (the rescue
//!    puts that copy back instead);
//! 2. reads the image to install into the PSRAM, whole, hashing it as it reads (every SHA-256 here
//!    on the SHA accelerator, `sha.rs`);
//! 3. checks it: the downloaded image against its manifest, `update/latest.json`, whose signature
//!    it checks again (the release key; the test key too, built for esp-emu), for this board, of
//!    this size and SHA-256, the image that the player asked for, newer than what runs; the previous
//!    image against what the NVS keeps of it (`femtochess_board_logic::install`: the card may hold
//!    anything);
//! 4. checks that it is an application image for the ESP32-P4: its header, its segments, their
//!    checksum, the SHA-256 the build appends, its application description; and that this chip's
//!    bootloader would start it (the chip revisions and eFuse block revisions it accepts, ESP-IDF's own
//!    checks: an image saved without our bootloader says it runs on revisions up to v1.99 only);
//! 5. shows a screen that says which version installs and not to switch the board off, in the
//!    language of the preferences, with a progress bar;
//! 6. hands it to the flasher (`components/femtochess_flasher`), which writes it from internal
//!    RAM, checks it, and restarts the chip.
//!
//! Anything that goes wrong before the flasher's point of no return changes nothing on the flash:
//! the install is forgotten, why is kept in the NVS for the application to say
//! ([`update::NOTE_KEY`]), and the board restarts as usual. A crash during the install mode itself
//! forgets the install too, at the next start.

use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use esp_idf_svc::sys::{EspError, esp_err_t};
use femtochess_board_logic::install::{self, Image};
use femtochess_board_logic::start::{self, LastReset, Previous, Start};
use femtochess_platform::{Content, Store};
use femtochess_sdpack::hash::Sha256;
use femtochess_sdpack::{Manifest, Version, hex};
use femtochess_update::image;
use log::{error, info, warn};
use serde::Deserialize;

use crate::board::Board;
use crate::ffi::assets::Unpacked;
use crate::ffi::flash::{self, Access, Factory, StackInPsram};
use crate::ffi::watchdog::Watchdog;
use crate::nvs::NvsStore;
use crate::update::{self, VERSION};
use crate::{SD, display, sdcard, tasks};

/// The previous image on the card, and its record.
const PREVIOUS_IMAGE: &str = "update/previous.bin";
const PREVIOUS_RECORD: &str = "update/previous.json";
/// What the card's files are read and written in.
const CHUNK: usize = 64 * 1024;

/// What installs at this start.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Source {
    /// The downloaded image, `update/femtochess.bin`, and its signed manifest.
    Update(Image),
    /// The image that ran before the last install: the rescue.
    Previous(Image),
}

/// What the start's beginning found: the install asked for, the failed starts in a row.
#[derive(Debug)]
pub(crate) struct Early {
    asked: Option<Image>,
    failed_starts: u32,
}

impl Early {
    /// Whether this start may install something: the radio waits until it is known.
    pub(crate) fn may_install(&self) -> bool {
        self.asked.is_some() || start::may_rescue(self.failed_starts)
    }

    /// The starts that crashed in a row, this one's reset included.
    pub(crate) fn failed_starts(&self) -> u32 {
        self.failed_starts
    }

    /// What the application does with the card, when it starts: no rescue came before it.
    pub(crate) fn content(&self) -> Content {
        match start::start(self.failed_starts, Previous::Missing) {
            Start::Application(content) => content,
            Start::Rescue => Content::LeftOut,
        }
    }
}

/// Early in the start, before the drivers: counts this start as a failed one if the last ended in
/// a crash (else the count starts again), and reads the install asked for. An install asked for
/// while the last start crashed is forgotten: the install mode itself may have crashed.
pub(crate) fn early(store: &mut NvsStore) -> Early {
    let reset = update::last_reset();
    let before = update::failed_starts(store);
    let failed_starts = start::failed_starts(before, reset);
    if failed_starts != before
        && let Err(e) = update::set_failed_starts(store, failed_starts)
    {
        warn!("install: the failed starts not kept: {e}");
    }
    let request = store.get(update::INSTALL_KEY);
    let mut asked = request.as_deref().and_then(install::requested);
    if let Some(request) = request.filter(|_| asked.is_none()) {
        let request = String::from_utf8_lossy(&request);
        forget(store, &format!("{request:?} names no image to install"));
    }
    if asked.is_some() && matches!(reset, LastReset::Crash(_)) {
        forget(
            store,
            "the start before this one crashed with the install under way",
        );
        asked = None;
    }
    info!(
        "install: last reset {reset:?}, {failed_starts} failed start(s) in a row, install asked: \
         {:?}",
        asked.as_ref().map(ToString::to_string)
    );
    Early {
        asked,
        failed_starts,
    }
}

/// Forgets the install asked for, keeping `why` for the application.
fn forget(store: &mut NvsStore, why: &str) {
    warn!("install: not installed: {why}");
    if let Err(e) = store.remove(update::INSTALL_KEY) {
        error!("install: the install asked for not forgotten: {e}");
    }
    if let Err(e) = store.set(update::NOTE_KEY, why.as_bytes()) {
        warn!("install: why not kept: {e}");
    }
}

/// The install mode, once the card is mounted: returns only when nothing installs at this start
/// (none asked, or no previous image for the rescue). Otherwise the flasher restarts the chip with
/// the new firmware; or, when something is wrong before it writes, the board restarts as it was.
pub(crate) fn run(
    early: &Early,
    board: &mut Board,
    store: &mut NvsStore,
    watchdog: &Watchdog,
    fonts: Unpacked,
) {
    let source = match &early.asked {
        Some(image) => Source::Update(image.clone()),
        None => match rescue(early.failed_starts, store) {
            Some(image) => Source::Previous(image),
            None => return,
        },
    };
    let started = Instant::now();
    tasks::report("install");
    let why = match install(&source, early.failed_starts, board, store, watchdog, fonts) {
        Ok(never) => match never {},
        Err(why) => why,
    };
    if matches!(source, Source::Previous(_)) {
        // A copy that does not check is no rescue: removed, so that the next failed starts do
        // not try it again.
        for path in [PREVIOUS_IMAGE, PREVIOUS_RECORD] {
            let _ = fs::remove_file(card(path));
        }
        if let Err(e) = update::set_failed_starts(store, 0) {
            warn!("install: the failed starts not forgotten: {e}");
        }
        if let Err(e) = store.set(update::PREVIOUS_KEY, install::NO_PREVIOUS.as_bytes()) {
            warn!("install: the previous firmware not forgotten: {e}");
        }
    }
    forget(store, &why.to_string());
    info!(
        "install: given up after {:?}; restarting as before",
        started.elapsed()
    );
    std::thread::sleep(Duration::from_millis(200));
    esp_idf_svc::hal::reset::restart();
}

/// Why nothing was installed: the board restarts as it was, and the application says it.
#[derive(Debug, thiserror::Error)]
enum InstallError {
    #[error("no card")]
    NoCard,
    #[error("no factory partition")]
    NoPartition,
    #[error("{path}: {error}")]
    File {
        path: &'static str,
        error: io::Error,
    },
    #[error("the running image: {0}")]
    Running(#[from] RunningError),
    #[error("the running image not noted: {0}")]
    NotNoted(io::Error),
    #[error("{PREVIOUS_IMAGE} is not the image kept of firmware {0}")]
    NotKept(Version),
    #[error("{file}: {0}", file = femtochess_update::MANIFEST)]
    Manifest(femtochess_sdpack::Error),
    #[error("{}: no firmware", femtochess_update::MANIFEST)]
    NoFirmware,
    /// This build's own version.
    #[error(transparent)]
    Version(femtochess_sdpack::Error),
    #[error(transparent)]
    Refused(#[from] install::Refused),
    #[error("the image is {held} bytes, its manifest says {said}")]
    Size { held: usize, said: u64 },
    #[error("the image's SHA-256 is not its manifest's")]
    Digest,
    #[error(transparent)]
    Image(#[from] image::Error),
    #[error(
        "the bootloader would not start this image on this chip (its chip revisions, error {}): \
         refused",
        .0.code()
    )]
    Chip(EspError),
    #[error("the install asked for not forgotten: {0}")]
    NotForgotten(io::Error),
    #[error(transparent)]
    Flash(#[from] StackInPsram),
    #[error("the flasher refused the image (error {0})")]
    Flasher(esp_err_t),
}

/// Why the image that runs is not read.
#[derive(Debug, thiserror::Error)]
enum RunningError {
    #[error(transparent)]
    Image(#[from] image::Error),
    #[error(transparent)]
    Read(#[from] io::Error),
}

/// Why the application's partition is not read.
#[derive(Debug, thiserror::Error)]
enum ReadError {
    #[error(transparent)]
    Access(#[from] StackInPsram),
    #[error("the partition not read at {at} (error {})", error.code())]
    Flash { at: usize, error: EspError },
}

/// Never: the flasher restarts the chip.
enum Never {}

/// The install, up to the flasher; why not, when it stops before.
fn install(
    source: &Source,
    failed_starts: u32,
    board: &mut Board,
    store: &mut NvsStore,
    watchdog: &Watchdog,
    fonts: Unpacked,
) -> Result<Never, InstallError> {
    if !board.card() {
        return Err(InstallError::NoCard);
    }
    let factory = Factory::find().ok_or(InstallError::NoPartition)?;
    let started = Instant::now();
    // 1. The image that runs, kept on the card (but for the rescue, which puts it back).
    if matches!(source, Source::Update(_)) {
        keep_running_image(&factory, store, watchdog)?;
        info!("install: the running image kept in {:?}", started.elapsed());
    }
    // 2. The image to install, into the PSRAM.
    let read_at = Instant::now();
    let path = match source {
        Source::Update(_) => femtochess_update::FIRMWARE,
        Source::Previous(_) => PREVIOUS_IMAGE,
    };
    let (image, sha256, hashing) = read_image(&card(path), factory.size(), watchdog)
        .map_err(|error| InstallError::File { path, error })?;
    info!(
        "install: {path} read into PSRAM, {} bytes, in {:?} (its SHA-256 in {hashing:?}); SHA-256 \
         {}",
        image.len(),
        read_at.elapsed(),
        hex(&sha256)
    );
    tasks::report("install: image read");
    // 3. Checked against its manifest (signed), or against its record.
    let version = match source {
        Source::Update(asked) => check_manifest(&image, &sha256, asked)?,
        Source::Previous(kept) => {
            if kept.sha256 != hex(&sha256) {
                return Err(InstallError::NotKept(kept.version.clone()));
            }
            info!(
                "install: {PREVIOUS_IMAGE} is the image kept of firmware {} (SHA-256 equal)",
                kept.version
            );
            kept.version.to_string()
        }
    };
    // 4. An application image for this chip.
    let len = image::check(&image)?;
    flash::check_image(&image).map_err(InstallError::Chip)?;
    info!(
        "install: {version}: an ESP32-P4 application image, {len} bytes, which this chip's \
         bootloader takes"
    );
    // 5. The screen.
    let language = sdcard::language().code();
    let screen = display::install_screen(board.take_lcd(), board, language, &version, fonts);
    // The install is forgotten from here: the flasher either writes it, or restarts as before
    // with it refused. Its starts are counted from naught.
    store
        .remove(update::INSTALL_KEY)
        .map_err(InstallError::NotForgotten)?;
    if let Err(e) = update::set_failed_starts(store, 0) {
        warn!("install: the failed starts not forgotten: {e}");
    }
    if matches!(source, Source::Previous(_)) {
        let note =
            format!("{VERSION} failed to start {failed_starts} times in a row: back to {version}");
        if let Err(e) = store.set(update::NOTE_KEY, note.as_bytes()) {
            warn!("install: why not kept: {e}");
        }
    }
    info!(
        "install: {version} ready to write, {:?} after the install mode's start",
        started.elapsed()
    );
    tasks::report("install: point of no return");
    // 6. The flasher.
    // The console's last lines out before the interrupts go.
    std::thread::sleep(Duration::from_millis(100));
    let access = Access::here()?;
    let code = flash::install(&access, factory, &image, sha256, screen.as_ref());
    Err(InstallError::Flasher(code))
}

/// The card's path of `path`.
fn card(path: &str) -> PathBuf {
    Path::new(SD).join(path)
}

/// Reads `buf.len()` bytes at `at` in the application's partition.
fn read(factory: &Factory, at: usize, buf: &mut [u8]) -> Result<(), ReadError> {
    let access = Access::here()?;
    factory
        .read(&access, at, buf)
        .map_err(|error| ReadError::Flash { at, error })
}

/// The previous image's record: what ran before the last install.
#[derive(Debug, Deserialize)]
struct Record {
    version: String,
    size: u64,
    sha256: String,
}

/// Why the card's record of the previous image is no good.
#[derive(Debug, thiserror::Error)]
enum RecordError {
    #[error(transparent)]
    Unread(#[from] io::Error),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
    #[error("{PREVIOUS_IMAGE} is {held} bytes, not {said}")]
    Size { held: u64, said: u64 },
    #[error(transparent)]
    Version(#[from] femtochess_sdpack::Error),
}

fn previous_record() -> Result<Record, RecordError> {
    let text = fs::read(card(PREVIOUS_RECORD))?;
    let record: Record = serde_json::from_slice(&text)?;
    let held = fs::metadata(card(PREVIOUS_IMAGE))?.len();
    if held != record.size {
        let said = record.size;
        return Err(RecordError::Size { held, said });
    }
    Ok(record)
}

/// The version that runs.
fn running() -> Result<Version, femtochess_sdpack::Error> {
    Version::parse(VERSION)
}

/// Why there is no firmware to go back to.
#[derive(Debug, thiserror::Error)]
enum NoPrevious {
    /// The NVS keeps that there is none.
    #[error("none kept")]
    None,
    /// The one it keeps has left the card.
    #[error("no {PREVIOUS_IMAGE}")]
    Gone,
    /// The card's record, all there is, is not good.
    #[error("{PREVIOUS_RECORD}: {0}")]
    Record(#[from] RecordError),
}

/// The image that the rescue puts back at this start, if it is time and there is one.
fn rescue(failed_starts: u32, store: &NvsStore) -> Option<Image> {
    let image = previous_image(store)
        .map_err(|e| warn!("install: no previous firmware to go back to: {e}"))
        .ok();
    let previous = match &image {
        None => Previous::Missing,
        Some(image) if image.version.to_string() == VERSION => Previous::Same,
        Some(_) => Previous::Another,
    };
    if start::start(failed_starts, previous) == Start::Rescue {
        return image;
    }
    warn!("install: {failed_starts} failed starts, previous firmware: {previous:?}: no rescue");
    None
}

/// The image that ran before the last install, on the card: the one the NVS keeps, or the one its
/// record beside it names when a firmware up to 0.2.9 installed this one.
fn previous_image(store: &NvsStore) -> Result<Image, NoPrevious> {
    match install::Previous::read(store.get(update::PREVIOUS_KEY).as_deref()) {
        install::Previous::Image(image) if card(PREVIOUS_IMAGE).is_file() => Ok(image),
        install::Previous::Image(_) => Err(NoPrevious::Gone),
        install::Previous::Nothing => Err(NoPrevious::None),
        install::Previous::Unknown => {
            let record = previous_record()?;
            Ok(Image {
                version: Version::parse(&record.version).map_err(RecordError::from)?,
                sha256: record.sha256,
            })
        }
    }
}

/// Has the NVS keep which image the rescue may put back, when only the card knows: the first start
/// that holds after an install by a firmware up to 0.2.9, or after a USB install. From then on the
/// card's record vouches for nothing.
pub(crate) fn adopt_previous(store: &mut NvsStore) -> io::Result<()> {
    if store.get(update::PREVIOUS_KEY).is_some() {
        return Ok(());
    }
    let kept = match previous_image(store) {
        Ok(image) => image.to_string(),
        // What the card holds is not known: the next start asks it again.
        Err(NoPrevious::Record(RecordError::Unread(e))) if e.kind() != io::ErrorKind::NotFound => {
            return Err(e);
        }
        Err(e) => {
            info!("install: no previous firmware on the card: {e}");
            install::NO_PREVIOUS.into()
        }
    };
    store.set(update::PREVIOUS_KEY, kept.as_bytes())
}

/// Keeps the image that runs in `update/previous.bin`, unless the card has it already, and in the
/// NVS which one it is: its length from its header, its SHA-256 read from the flash.
fn keep_running_image(
    factory: &Factory,
    store: &mut NvsStore,
    watchdog: &Watchdog,
) -> Result<(), InstallError> {
    let version = running().map_err(InstallError::Version)?;
    let len = image::length(|at, buf| Ok(read(factory, at, buf)?)).map_err(RunningError::from)?;
    let sha256 =
        read_running_image(factory, len, watchdog, |_| Ok(())).map_err(RunningError::from)?;
    if let Ok(record) = previous_record()
        && record.sha256 == sha256
        && record.size == len as u64
    {
        info!("install: {PREVIOUS_IMAGE} is already the running image ({VERSION}, {len} bytes)");
    } else {
        copy_running_image(factory, len, &sha256, watchdog).map_err(|error| {
            let path = PREVIOUS_IMAGE;
            InstallError::File { path, error }
        })?;
        info!("install: the running image ({VERSION}, {len} bytes) copied to {PREVIOUS_IMAGE}");
    }
    let image = Image { version, sha256 };
    store
        .set(update::PREVIOUS_KEY, image.to_string().as_bytes())
        .map_err(InstallError::NotNoted)
}

/// Reads the `len` bytes of the image that runs, giving each part to `take`: its SHA-256.
fn read_running_image(
    factory: &Factory,
    len: usize,
    watchdog: &Watchdog,
    mut take: impl FnMut(&[u8]) -> io::Result<()>,
) -> io::Result<String> {
    let mut buf = vec![0u8; CHUNK];
    let mut hash = Sha256::new();
    let mut at = 0;
    while at < len {
        let part = &mut buf[..CHUNK.min(len - at)];
        read(factory, at, part).map_err(io::Error::other)?;
        hash.update(part);
        take(part)?;
        watchdog.feed();
        at += part.len();
    }
    let sum = hash
        .finalize()
        .ok_or_else(|| io::Error::other("its SHA-256 failed"))?;
    Ok(hex(&sum))
}

/// Copies the image that runs, whose SHA-256 is `sha256`, to the card, then its record.
fn copy_running_image(
    factory: &Factory,
    len: usize,
    sha256: &str,
    watchdog: &Watchdog,
) -> io::Result<()> {
    let part = card("update/previous.bin.part");
    if let Some(folder) = part.parent() {
        fs::create_dir_all(folder)?;
    }
    let mut file = File::create(&part)?;
    let copied = read_running_image(factory, len, watchdog, |bytes| file.write_all(bytes))?;
    file.sync_all()?;
    drop(file);
    if copied != sha256 {
        let _ = fs::remove_file(&part);
        return Err(io::Error::other("the running image read twice differently"));
    }
    // FAT's rename does not replace a file.
    let image = card(PREVIOUS_IMAGE);
    let _ = fs::remove_file(&image);
    fs::rename(&part, &image)?;
    let record = format!(
        "{{\n  \"version\": \"{VERSION}\",\n  \"size\": {len},\n  \"sha256\": \"{sha256}\"\n}}\n"
    );
    fs::write(card(PREVIOUS_RECORD), record)
}

/// Reads a whole file into the PSRAM (the allocator's first choice, `ffi/heap.rs`), rounded up to a
/// word for the flasher's copies: it, its SHA-256, and the time spent hashing. One that does not
/// fit the partition, of `most` bytes, is not read.
fn read_image(
    path: &Path,
    most: u32,
    watchdog: &Watchdog,
) -> io::Result<(Vec<u8>, [u8; 32], Duration)> {
    let mut file = File::open(path)?;
    let len = file.metadata()?.len();
    if len > u64::from(most) {
        return Err(io::Error::other(format!(
            "{len} bytes do not fit the {most}-byte partition"
        )));
    }
    let len = usize::try_from(len).map_err(io::Error::other)?;
    let mut image = Vec::new();
    image
        .try_reserve_exact(len.next_multiple_of(4))
        .map_err(|_| io::Error::other(format!("no {len} bytes of PSRAM")))?;
    image.resize(len, 0);
    let mut hash = Sha256::new();
    let mut hashing = Duration::ZERO;
    let mut at = 0;
    while at < len {
        let n = CHUNK.min(len - at);
        file.read_exact(&mut image[at..at + n])?;
        let hashed = Instant::now();
        hash.update(&image[at..at + n]);
        hashing += hashed.elapsed();
        watchdog.feed();
        at += n;
    }
    let mut more = [0u8; 1];
    if file.read(&mut more)? != 0 {
        return Err(io::Error::other("the file grew while it was read"));
    }
    let hashed = Instant::now();
    let sha256 = hash
        .finalize()
        .ok_or_else(|| io::Error::other("its SHA-256 failed"))?;
    Ok((image, sha256, hashing + hashed.elapsed()))
}

/// Checks the downloaded image against its manifest beside it, whose signature it checks again:
/// for this board, of its size and SHA-256, the one `asked` for and newer than what runs. Its version.
fn check_manifest(image: &[u8], sha256: &[u8; 32], asked: &Image) -> Result<String, InstallError> {
    let read = |path| fs::read(card(path)).map_err(|error| InstallError::File { path, error });
    let json = read(femtochess_update::MANIFEST)?;
    let signature = read(femtochess_update::SIGNATURE)?;
    let checked = Instant::now();
    let (manifest, signer) =
        Manifest::verified(&json, &signature, update::TRUSTED).map_err(InstallError::Manifest)?;
    let checked = checked.elapsed();
    let firmware = manifest.firmware.ok_or(InstallError::NoFirmware)?;
    let running = running().map_err(InstallError::Version)?;
    install::check(&firmware, asked, femtochess_update::BOARD, &running)?;
    if firmware.size != image.len() as u64 {
        return Err(InstallError::Size {
            held: image.len(),
            said: firmware.size,
        });
    }
    if firmware.sha256 != hex(sha256) {
        return Err(InstallError::Digest);
    }
    info!(
        "install: the manifest signed by the {signer:?} key (checked in {checked:?}): firmware {} \
         for the {}, {} bytes, SHA-256 equal",
        firmware.version, firmware.board, firmware.size
    );
    Ok(firmware.version.to_string())
}
