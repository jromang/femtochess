//! The install mode (#58): early in a start, after the board's bring-up and the card but before
//! the radio, the engines and the application, the new firmware written over the old one.
//!
//! It runs when the NVS asks for it ([`update::INSTALL_KEY`], written by the application's
//! install, `update.rs`), or as the rescue, at the third start in a row that follows a crash. It:
//! 1. keeps a copy of the image that runs on the card, `update/previous.bin`, its SHA-256, size and
//!    version beside it (`update/previous.json`), unless that copy is already there (the rescue
//!    puts that copy back instead);
//! 2. reads the image to install into the PSRAM, whole, hashing it as it reads (every SHA-256 here
//!    on the SHA accelerator, `sha.rs`);
//! 3. checks it: the downloaded image against its manifest, `update/latest.json`, whose signature
//!    it checks again (the release key; the test key too, built for esp-emu), for this board, of
//!    this size and SHA-256; the previous image against its record;
//! 4. checks that it is an application image for the ESP32-P4: its header, its segments, the
//!    SHA-256 the build appends, its application description; and that this chip's bootloader
//!    would start it (the chip revisions and eFuse block revisions it accepts, ESP-IDF's own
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

use esp_idf_svc::sys::{
    esp_partition_find_first, esp_partition_read,
    esp_partition_subtype_t_ESP_PARTITION_SUBTYPE_APP_FACTORY,
    esp_partition_type_t_ESP_PARTITION_TYPE_APP,
};
use femtochess_platform::Store;
use femtochess_sdpack::hash::Sha256;
use femtochess_sdpack::{Manifest, Trusted, hex};
use log::{error, info, warn};

use crate::board::Board;
use crate::nvs::NvsStore;
use crate::update::{self, LastReset, VERSION};
use crate::{SD, display, tasks};

/// The third failed start in a row puts the previous firmware back.
pub(crate) const RESCUE_AFTER: u32 = 3;

/// The previous image on the card, and its record.
const PREVIOUS_IMAGE: &str = "update/previous.bin";
const PREVIOUS_RECORD: &str = "update/previous.json";
/// What the card's files are read and written in.
const CHUNK: usize = 64 * 1024;

/// The flasher's job (`components/femtochess_flasher/flasher.h`, `fc_flasher_job_t`).
#[repr(C)]
struct Job {
    image: *const u8,
    size: u32,
    sha256: [u8; 32],
    offset: u32,
    partition_size: u32,
    frame: *mut u16,
    full: *const u16,
    width: u32,
    height: u32,
    bar_x0: u32,
    bar_x1: u32,
    bar_y0: u32,
    bar_y1: u32,
    bar_reversed: bool,
}

unsafe extern "C" {
    /// Returns only when it refused the job, before writing anything.
    fn fc_flasher_install(job: *const Job) -> esp_idf_svc::sys::esp_err_t;
    /// Whether the bootloader would start the image on this chip (its chip id, the chip and
    /// eFuse block revisions it accepts): ESP-IDF's own checks.
    fn fc_flasher_check_image(image: *const u8, size: u32) -> esp_idf_svc::sys::esp_err_t;
}

/// What installs at this start.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Source {
    /// The downloaded image, `update/femtochess.bin`, and its signed manifest.
    Update,
    /// The image that ran before the last install: the rescue.
    Previous,
}

/// What the start's beginning found: the install asked for, the failed starts in a row.
#[derive(Debug)]
pub(crate) struct Early {
    asked: Option<Source>,
    failed_starts: u32,
}

impl Early {
    /// Whether this start may install something: the radio waits until it is known.
    pub(crate) fn may_install(&self) -> bool {
        self.asked.is_some() || self.failed_starts >= RESCUE_AFTER
    }
}

/// Early in the start, before the drivers: counts this start as a failed one if the last ended in
/// a crash (else the count starts again), and reads the install asked for. An install asked for
/// while the last start crashed is forgotten: the install mode itself may have crashed.
pub(crate) fn early(store: &mut NvsStore) -> Early {
    let reset = update::last_reset();
    let failed_starts = match reset {
        LastReset::Crash => update::failed_starts(store) + 1,
        _ => 0,
    };
    if failed_starts != update::failed_starts(store)
        && let Err(e) = update::set_failed_starts(store, failed_starts)
    {
        warn!("install: the failed starts not kept: {e}");
    }
    let mut asked = match store.get(update::INSTALL_KEY).as_deref() {
        Some(update::UPDATE) => Some(Source::Update),
        Some(update::PREVIOUS) => Some(Source::Previous),
        Some(other) => {
            warn!(
                "install: {:?} asked: not an install",
                String::from_utf8_lossy(other)
            );
            None
        }
        None => None,
    };
    if asked.is_some() && reset == LastReset::Crash {
        forget(
            store,
            "the start before this one crashed with the install under way",
        );
        asked = None;
    }
    info!(
        "install: last reset {reset:?}, {failed_starts} failed start(s) in a row, install asked: \
         {asked:?}"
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
pub(crate) fn run(early: &Early, board: &mut Board, store: &mut NvsStore) {
    let source = match early.asked {
        Some(source) => source,
        None if early.failed_starts >= RESCUE_AFTER => match previous_record() {
            Ok(record) if record.version != VERSION => Source::Previous,
            Ok(record) => {
                warn!(
                    "install: {} failed starts, but the previous firmware is this one ({}): \
                     no rescue",
                    early.failed_starts, record.version
                );
                return;
            }
            Err(e) => {
                warn!(
                    "install: {} failed starts, but no previous firmware to go back to ({e})",
                    early.failed_starts
                );
                return;
            }
        },
        None => return,
    };
    let started = Instant::now();
    tasks::report("install");
    let why = match install(source, early.failed_starts, board, store) {
        Ok(never) => match never {},
        Err(why) => why,
    };
    if source == Source::Previous {
        // A copy that does not check is no rescue: removed, so that the next failed starts do
        // not try it again.
        for path in [PREVIOUS_IMAGE, PREVIOUS_RECORD] {
            let _ = fs::remove_file(card(path));
        }
        if let Err(e) = update::set_failed_starts(store, 0) {
            warn!("install: the failed starts not forgotten: {e}");
        }
    }
    forget(store, &why);
    info!(
        "install: given up after {:?}; restarting as before",
        started.elapsed()
    );
    std::thread::sleep(Duration::from_millis(200));
    esp_idf_svc::hal::reset::restart();
}

/// Never: the flasher restarts the chip.
enum Never {}

/// The install, up to the flasher; why not, when it stops before.
#[expect(clippy::too_many_lines, reason = "to be split by #304")]
fn install(
    source: Source,
    failed_starts: u32,
    board: &mut Board,
    store: &mut NvsStore,
) -> Result<Never, String> {
    if !board.card() {
        return Err("no card".into());
    }
    let factory = factory()?;
    let started = Instant::now();
    // 1. The image that runs, kept on the card (but for the rescue, which puts it back).
    if source == Source::Update {
        keep_running_image(&factory)?;
        info!("install: the running image kept in {:?}", started.elapsed());
    }
    // 2. The image to install, into the PSRAM.
    let read_at = Instant::now();
    let path = match source {
        Source::Update => femtochess_update::FIRMWARE,
        Source::Previous => PREVIOUS_IMAGE,
    };
    let (image, sha256, hashing) = read_image(&card(path)).map_err(|e| format!("{path}: {e}"))?;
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
        Source::Update => check_manifest(&image, &sha256)?,
        Source::Previous => {
            let record = previous_record().map_err(|e| format!("{PREVIOUS_RECORD}: {e}"))?;
            if record.size != image.len() as u64 || record.sha256 != hex(&sha256) {
                return Err(format!(
                    "{PREVIOUS_IMAGE} is not the image {PREVIOUS_RECORD} records"
                ));
            }
            info!(
                "install: {PREVIOUS_IMAGE} is the image {PREVIOUS_RECORD} records ({}, SHA-256 \
                 equal)",
                record.version
            );
            record.version
        }
    };
    if image.len() as u64 > u64::from(factory.size) {
        return Err(format!(
            "{} bytes do not fit the {}-byte partition",
            image.len(),
            factory.size
        ));
    }
    // 4. An application image for this chip.
    let len = app_image_len(&mut |at, buf: &mut [u8]| {
        let end = at + buf.len();
        let part = image.get(at..end).ok_or("the image ends early")?;
        buf.copy_from_slice(part);
        Ok(())
    })?;
    check_app_image(&image, len)?;
    // SAFETY: the image, whole, alive across the call, which only reads it.
    let code = unsafe { fc_flasher_check_image(image.as_ptr(), image.len() as u32) };
    if code != 0 {
        return Err(format!(
            "the bootloader would not start this image on this chip (its chip revisions, error \
             {code}): refused"
        ));
    }
    info!(
        "install: {version}: an ESP32-P4 application image, {len} bytes, which this chip's \
         bootloader takes"
    );
    // 5. The screen.
    let language = language();
    let screen = display::install_screen(board.take_lcd(), board, &language, &version);
    // The install is forgotten from here: the flasher either writes it, or restarts as before
    // with it refused. Its starts are counted from naught.
    store
        .remove(update::INSTALL_KEY)
        .map_err(|e| format!("the install asked for not forgotten: {e}"))?;
    if let Err(e) = update::set_failed_starts(store, 0) {
        warn!("install: the failed starts not forgotten: {e}");
    }
    if source == Source::Previous {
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
    let job = Job {
        image: image.as_ptr(),
        size: image.len() as u32,
        sha256,
        offset: factory.address,
        partition_size: factory.size,
        frame: screen
            .as_ref()
            .map_or(std::ptr::null_mut(), |s| s.frame.cast()),
        full: screen
            .as_ref()
            .map_or(std::ptr::null(), |s| s.full.as_ptr().cast()),
        width: screen.as_ref().map_or(0, |s| s.width),
        height: screen.as_ref().map_or(0, |s| s.height),
        bar_x0: screen.as_ref().map_or(0, |s| s.bar.0),
        bar_x1: screen.as_ref().map_or(0, |s| s.bar.1),
        bar_y0: screen.as_ref().map_or(0, |s| s.bar.2),
        bar_y1: screen.as_ref().map_or(0, |s| s.bar.3),
        bar_reversed: display::UPSIDE_DOWN,
    };
    // The console's last lines out before the interrupts go.
    std::thread::sleep(Duration::from_millis(100));
    // SAFETY: the job's image and frames are alive until the chip restarts (this function does
    // not return when the flasher writes: `image` and `screen` are never dropped then); the
    // flasher reads them, and writes only the frame shown and the factory partition, which it
    // checks against the partition table. It runs on this thread, whose stack is in internal RAM
    // (`tasks::spawn`).
    let code = unsafe { fc_flasher_install(&raw const job) };
    drop(screen);
    Err(format!("the flasher refused the image (error {code})"))
}

/// The card's path of `path`.
fn card(path: &str) -> PathBuf {
    Path::new(SD).join(path)
}

/// The application's partition.
struct Factory {
    partition: *const esp_idf_svc::sys::esp_partition_t,
    address: u32,
    size: u32,
}

fn factory() -> Result<Factory, String> {
    // SAFETY: a look-up in the partition table, which ESP-IDF keeps for the firmware's life.
    let partition = unsafe {
        esp_partition_find_first(
            esp_partition_type_t_ESP_PARTITION_TYPE_APP,
            esp_partition_subtype_t_ESP_PARTITION_SUBTYPE_APP_FACTORY,
            std::ptr::null(),
        )
    };
    if partition.is_null() {
        return Err("no factory partition".into());
    }
    // SAFETY: a partition of the table, alive for the firmware's life.
    let (address, size) = unsafe { ((*partition).address, (*partition).size) };
    Ok(Factory {
        partition,
        address,
        size,
    })
}

impl Factory {
    /// Reads `buf.len()` bytes at `at` in the partition.
    fn read(&self, at: usize, buf: &mut [u8]) -> Result<(), String> {
        // SAFETY: a read of the partition into `buf`, valid for its length, by ESP-IDF's flash
        // driver (which checks the range against the partition).
        let code =
            unsafe { esp_partition_read(self.partition, at, buf.as_mut_ptr().cast(), buf.len()) };
        if code == 0 {
            Ok(())
        } else {
            Err(format!("the partition not read at {at} (error {code})"))
        }
    }
}

/// The previous image's record: what ran before the last install.
#[derive(Debug)]
struct Record {
    version: String,
    size: u64,
    sha256: String,
}

fn previous_record() -> Result<Record, String> {
    let text = fs::read(card(PREVIOUS_RECORD)).map_err(|e| e.to_string())?;
    let json: serde_json::Value = serde_json::from_slice(&text).map_err(|e| e.to_string())?;
    let field = |name: &str| json.get(name).cloned().ok_or(format!("no {name}"));
    let record = Record {
        version: field("version")?.as_str().ok_or("version")?.to_string(),
        size: field("size")?.as_u64().ok_or("size")?,
        sha256: field("sha256")?.as_str().ok_or("sha256")?.to_string(),
    };
    let size = fs::metadata(card(PREVIOUS_IMAGE))
        .map_err(|e| format!("{PREVIOUS_IMAGE}: {e}"))?
        .len();
    if size != record.size {
        return Err(format!(
            "{PREVIOUS_IMAGE} is {size} bytes, not {}",
            record.size
        ));
    }
    Ok(record)
}

/// Copies the image that runs to `update/previous.bin`, unless the card has it already: its
/// length from its header, its SHA-256 read from the flash, compared with the record's.
fn keep_running_image(factory: &Factory) -> Result<(), String> {
    let len = app_image_len(&mut |at, buf: &mut [u8]| factory.read(at, buf))
        .map_err(|e| format!("the running image: {e}"))?;
    let mut buf = vec![0u8; CHUNK];
    let mut hash = Sha256::new();
    let mut at = 0;
    while at < len {
        let n = CHUNK.min(len - at);
        factory.read(at, &mut buf[..n])?;
        hash.update(&buf[..n]);
        at += n;
    }
    let sha256 = hex(&hash
        .finalize()
        .ok_or("the running image's SHA-256 failed")?);
    if let Ok(record) = previous_record()
        && record.sha256 == sha256
        && record.size == len as u64
    {
        info!("install: {PREVIOUS_IMAGE} is already the running image ({VERSION}, {len} bytes)");
        return Ok(());
    }
    let part = card("update/previous.bin.part");
    if let Some(folder) = part.parent() {
        fs::create_dir_all(folder).map_err(|e| format!("update/: {e}"))?;
    }
    let mut copy = || -> io::Result<String> {
        let mut file = File::create(&part)?;
        let mut hash = Sha256::new();
        let mut at = 0;
        while at < len {
            let n = CHUNK.min(len - at);
            factory.read(at, &mut buf[..n]).map_err(io::Error::other)?;
            hash.update(&buf[..n]);
            file.write_all(&buf[..n])?;
            at += n;
        }
        file.sync_all()?;
        let sum = hash
            .finalize()
            .ok_or_else(|| io::Error::other("its SHA-256 failed"))?;
        Ok(hex(&sum))
    };
    let copied = copy().map_err(|e| format!("{PREVIOUS_IMAGE}: {e}"))?;
    if copied != sha256 {
        let _ = fs::remove_file(&part);
        return Err("the running image read twice differently".into());
    }
    // FAT's rename does not replace a file.
    let image = card(PREVIOUS_IMAGE);
    let _ = fs::remove_file(&image);
    fs::rename(&part, &image).map_err(|e| format!("{PREVIOUS_IMAGE}: {e}"))?;
    let record = format!(
        "{{\n  \"version\": \"{VERSION}\",\n  \"size\": {len},\n  \"sha256\": \"{sha256}\"\n}}\n"
    );
    fs::write(card(PREVIOUS_RECORD), record).map_err(|e| format!("{PREVIOUS_RECORD}: {e}"))?;
    info!("install: the running image ({VERSION}, {len} bytes) copied to {PREVIOUS_IMAGE}");
    Ok(())
}

/// Reads a whole file into the PSRAM (the allocator's first choice, `heap.rs`), rounded up to a
/// word for the flasher's copies: it, its SHA-256, and the time spent hashing.
fn read_image(path: &Path) -> io::Result<(Vec<u8>, [u8; 32], Duration)> {
    let mut file = File::open(path)?;
    let len = usize::try_from(file.metadata()?.len()).map_err(io::Error::other)?;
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
/// for this board, of its size and SHA-256. Its version.
fn check_manifest(image: &[u8], sha256: &[u8; 32]) -> Result<String, String> {
    let json = fs::read(card(femtochess_update::MANIFEST))
        .map_err(|e| format!("{}: {e}", femtochess_update::MANIFEST))?;
    let signature = fs::read(card(femtochess_update::SIGNATURE))
        .map_err(|e| format!("{}: {e}", femtochess_update::SIGNATURE))?;
    let trusted = if cfg!(feature = "emu") {
        Trusted::ReleaseAndTest
    } else {
        Trusted::Release
    };
    let checked = Instant::now();
    let (manifest, signer) = Manifest::verified(&json, &signature, trusted)
        .map_err(|e| format!("{}: {e}", femtochess_update::MANIFEST))?;
    let checked = checked.elapsed();
    let firmware = manifest
        .firmware
        .ok_or_else(|| format!("{}: no firmware", femtochess_update::MANIFEST))?;
    if firmware.board != femtochess_update::BOARD {
        return Err(format!("the firmware is for the {}", firmware.board));
    }
    if firmware.size != image.len() as u64 {
        return Err(format!(
            "the image is {} bytes, its manifest says {}",
            image.len(),
            firmware.size
        ));
    }
    if firmware.sha256 != hex(sha256) {
        return Err("the image's SHA-256 is not its manifest's".into());
    }
    info!(
        "install: the manifest signed by the {signer:?} key (checked in {checked:?}): firmware {} \
         for the {}, {} bytes, SHA-256 equal",
        firmware.version, firmware.board, firmware.size
    );
    Ok(firmware.version.to_string())
}

/// ESP-IDF's application image (`esp_image_format.h`): its header's magic byte, the ESP32-P4's
/// chip id, the image's checksum's alignment, the SHA-256 appended, its description's magic word.
const IMAGE_MAGIC: u8 = 0xE9;
const CHIP_ID_ESP32P4: u16 = 0x0012;
const HEADER: usize = 24;
const SEGMENT_HEADER: usize = 8;
const MAX_SEGMENTS: u8 = 16;
const APP_DESC_MAGIC: u32 = 0xABCD_5432;

/// Reads an image's bytes at an offset into a buffer: from the PSRAM, or from the flash.
type ReadAt<'a> = dyn FnMut(usize, &mut [u8]) -> Result<(), String> + 'a;

/// An application image's length from its header and segments: up to its checksum (the end
/// aligned to 16 bytes) and the SHA-256 appended after it, if the header says so.
fn app_image_len(read: &mut ReadAt<'_>) -> Result<usize, String> {
    let mut header = [0u8; HEADER];
    read(0, &mut header)?;
    if header[0] != IMAGE_MAGIC {
        return Err(format!(
            "not an application image (magic 0x{:02X})",
            header[0]
        ));
    }
    let chip = u16::from_le_bytes([header[12], header[13]]);
    if chip != CHIP_ID_ESP32P4 {
        return Err(format!("an image for chip 0x{chip:04X}, not the ESP32-P4"));
    }
    let segments = header[1];
    if segments == 0 || segments > MAX_SEGMENTS {
        return Err(format!("{segments} segments"));
    }
    let mut at = HEADER;
    for _ in 0..segments {
        let mut segment = [0u8; SEGMENT_HEADER];
        read(at, &mut segment)?;
        let len = u32::from_le_bytes([segment[4], segment[5], segment[6], segment[7]]) as usize;
        at = at
            .checked_add(SEGMENT_HEADER + len)
            .ok_or("a segment too long")?;
    }
    // The checksum byte ends the image, padded to 16 bytes; then the SHA-256 if appended.
    let end = (at + 1).next_multiple_of(16);
    let hash_appended = header[23] == 1;
    Ok(end + if hash_appended { 32 } else { 0 })
}

/// Checks an application image held whole: as long as its segments say (or padded after), its
/// appended SHA-256 its content's, its description where it belongs.
fn check_app_image(image: &[u8], len: usize) -> Result<(), String> {
    if len > image.len() || image[len..].iter().any(|&b| b != 0xFF && b != 0) {
        return Err(format!(
            "the image's segments say {len} bytes, the file has {}",
            image.len()
        ));
    }
    if image[23] == 1 {
        let digest = Sha256::digest(&image[..len - 32]);
        if digest.as_ref().map(|d| &d[..]) != Some(&image[len - 32..len]) {
            return Err("the image's own SHA-256 does not match its content".into());
        }
    }
    let at = HEADER + SEGMENT_HEADER;
    let magic = image
        .get(at..at + 4)
        .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    if magic != Some(APP_DESC_MAGIC) {
        return Err("no application description in the first segment".into());
    }
    Ok(())
}

/// The screens' language, from the card's preferences (English without them).
fn language() -> String {
    fs::read_to_string(card(femtochess_core::preferences::PATH)).map_or_else(
        |_| "en".into(),
        |text| {
            femtochess_core::preferences::Preferences::from_toml(&text)
                .0
                .language
        },
    )
}
