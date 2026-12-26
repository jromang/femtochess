//! What a crash leaves for the next start (#278).
//!
//! [`open`], first thing at a start, reads what the last one left in memory that a reset keeps
//! (`components/femtochess_crash`), then has this one's crash written there: a panic by a panic
//! hook, with its message and its line; a fault of the processor, a C assertion or a watchdog by
//! ESP-IDF's panic handler, with the instruction's address (`addr2line` on the build's ELF file
//! gives the line). [`LastCrash::save`] adds it to the card's file once the card is mounted, and
//! the application says it.
//!
//! What the memory holds, and what a start does after a crash, is `femtochess_board_logic`'s.

use std::ffi::CStr;
use std::fmt::Display;
use std::io;
use std::path::PathBuf;
use std::time::SystemTime;

use femtochess_app::{FolderFiles, Storage};
use femtochess_board_logic::crash::{self, Fault, Report, Run, Slot};
use femtochess_board_logic::start::{Crash, LastReset};
use femtochess_platform::{CRASH_REPORT, Content, DateTime, KNOWN_FROM, Recovery};
use log::{error, info, warn};

use crate::SD;
use crate::ffi::crash::{self as memory, Handover, OnFault};
use crate::ffi::system::{uptime_us, with_task_name};
use crate::update::{self, VERSION};

/// Where this start's crash is written: empty before [`open`], and once it is written.
static FAULT: Handover = Handover::empty();

/// The start before this one crashed: what it left.
#[derive(Debug)]
pub(crate) struct LastCrash {
    crash: Crash,
    run: Option<Run>,
    fault: Option<Fault>,
}

/// What this start is doing, for the next one if it crashes.
#[derive(Debug)]
pub(crate) struct Progress {
    slot: Option<&'static mut Slot>,
    language: &'static str,
    /// The language and the stage that the slot holds: the same are not written again. The start
    /// says them for each of the 494 machines, and this memory is slow.
    written: Option<(&'static str, &'static str)>,
}

/// Reads what the last start left, and watches this one. Called once, before anything that may
/// fail.
pub(crate) fn open() -> (Option<LastCrash>, Progress) {
    let mut progress = Progress {
        slot: None,
        language: "",
        written: None,
    };
    // The first slot is for `Progress`, the second for [`FAULT`].
    let Some((run, fault)) = memory::memory() else {
        error!("crash: no memory for the reports");
        return (None, progress);
    };
    let last = match update::last_reset() {
        LastReset::Crash(crash) => Some(LastCrash {
            crash,
            run: Run::load(run),
            fault: Fault::load(fault),
        }),
        LastReset::Restart | LastReset::Other => None,
    };
    // Said once: the next crash may leave nothing.
    fault.fill(0);
    FAULT.give(fault);
    progress.slot = Some(run);
    progress.stage("starting");
    let print = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |panic| {
        let message = panic.payload_as_str().unwrap_or("a panic");
        with_task_name(|task| match panic.location() {
            Some(place) => keep(task, place, &message),
            None => keep(task, &"?", &message),
        });
        print(panic);
    }));
    memory::on_fault::<EspPanic>();
    (last, progress)
}

/// Writes this start's crash, the first of them: a panic ends in ESP-IDF's handler too.
fn keep(thread: &CStr, place: &dyn Display, message: &dyn Display) {
    let Some(slot) = FAULT.take() else {
        return;
    };
    let ms = u32::try_from(uptime_us() / 1000).unwrap_or(u32::MAX);
    let thread = thread.to_str().unwrap_or("?");
    Fault::store(slot, ms, &thread, place, message);
}

/// Ends the firmware on `error`, as a panic would.
pub(crate) fn stop(error: &dyn Display) -> ! {
    error!("the application stopped: {error}");
    with_task_name(|task| keep(task, &"the application's start", error));
    std::process::abort()
}

/// ESP-IDF's panic handler: interrupts off, the other core stopped.
struct EspPanic;

impl OnFault for EspPanic {
    fn fault(task: &CStr, address: u32, reason: &CStr) {
        let reason = reason.to_str().unwrap_or("?");
        keep(task, &format_args!("0x{address:08x}"), &reason);
    }
}

impl Progress {
    /// Says what the start is doing now.
    pub(crate) fn stage(&mut self, stage: &'static str) {
        let said = Some((self.language, stage));
        if self.written == said {
            return;
        }
        if let Some(slot) = &mut self.slot {
            Run::store(slot, VERSION, self.language, stage);
            self.written = said;
        }
    }

    /// The language of the screens, for a start that does not read the preferences.
    pub(crate) fn language(&mut self, language: femtochess_ui_model::Language) {
        self.language = language.code();
    }
}

impl LastCrash {
    /// The language of the start that crashed.
    pub(crate) fn language(&self) -> Option<femtochess_ui_model::Language> {
        femtochess_ui_model::Language::from_code(&self.run.as_ref()?.language)
    }

    /// Logs the crash, the `failed_starts`-th in a row, and adds it to the card's file when there
    /// is a `card`. What the application is to say of it.
    pub(crate) fn save(&self, card: bool, failed_starts: u32, content: Content) -> Recovery {
        let now = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .map(|t| t.as_secs())
            .ok()
            .filter(|&s| s >= KNOWN_FROM);
        let report = Report {
            found: now.map(DateTime::from_unix),
            crash: self.crash,
            run: self.run.as_ref(),
            fault: self.fault.as_ref(),
            failed_starts,
        };
        for line in report.to_string().lines() {
            warn!("crash: {line}");
        }
        let reported = card
            && match add(&report) {
                Ok(()) => {
                    info!("crash: written to {CRASH_REPORT}");
                    true
                }
                Err(e) => {
                    warn!("crash: {CRASH_REPORT} not written: {e}");
                    false
                }
            };
        Recovery {
            cause: crash::cause(self.crash, self.fault.as_ref()),
            reported,
            content,
        }
    }
}

/// Adds `report` to the card's file.
fn add(report: &Report<'_>) -> io::Result<()> {
    let mut files = FolderFiles::new(PathBuf::from(SD));
    let kept = files.read_kept(CRASH_REPORT).unwrap_or_else(|e| {
        warn!("crash: the crashes before this one are lost: {e}");
        None
    });
    let kept = String::from_utf8_lossy(kept.as_deref().unwrap_or_default());
    files.write_atomic(CRASH_REPORT, crash::appended(&kept, report).as_bytes())
}
