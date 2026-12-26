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

use std::ffi::{CStr, c_char};
use std::fmt::Display;
use std::io;
use std::path::PathBuf;
use std::sync::atomic::{AtomicPtr, Ordering};
use std::time::SystemTime;

use esp_idf_svc::sys::{esp_timer_get_time, pcTaskGetName};
use femtochess_app::{FolderFiles, Storage};
use femtochess_board_logic::crash::{self, Fault, Report, Run, Slot};
use femtochess_board_logic::start::{Crash, LastReset};
use femtochess_platform::{CRASH_REPORT, Content, DateTime, KNOWN_FROM, Recovery};
use log::{error, info, warn};

use crate::SD;
use crate::update::{self, VERSION};

unsafe extern "C" {
    fn fc_crash_memory(size: usize) -> *mut u8;
    fn fc_crash_on_fault(handler: extern "C" fn(*const c_char, u32, *const c_char));
}

/// Where this start's crash is written: null before [`open`], and once it is written. Whoever
/// takes the pointer has the slot to itself.
static FAULT: AtomicPtr<Slot> = AtomicPtr::new(std::ptr::null_mut());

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
    // SAFETY: the component's memory, of the size asked or null.
    let memory = unsafe { fc_crash_memory(size_of::<[Slot; 2]>()) }.cast::<Slot>();
    let mut progress = Progress {
        slot: None,
        language: "",
        written: None,
    };
    if memory.is_null() {
        error!("crash: no memory for the reports");
        return (None, progress);
    }
    // SAFETY: the two slots of that memory, which lives as long as the firmware and which only
    // this function takes, once: the first for `Progress`, the second for [`FAULT`]. Any bytes are
    // a slot.
    let (run, fault) = unsafe { (&mut *memory, &mut *memory.add(1)) };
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
    FAULT.store(fault, Ordering::Release);
    progress.slot = Some(run);
    progress.stage("starting");
    let print = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |panic| {
        let message = panic.payload_as_str().unwrap_or("a panic");
        match panic.location() {
            Some(place) => keep(task_name(), place, &message),
            None => keep(task_name(), &"?", &message),
        }
        print(panic);
    }));
    // SAFETY: the handler is a function, which only reads what it is given.
    unsafe { fc_crash_on_fault(on_fault) };
    (last, progress)
}

/// Writes this start's crash, the first of them: a panic ends in ESP-IDF's handler too.
fn keep(thread: &CStr, place: &dyn Display, message: &dyn Display) {
    let slot = FAULT.swap(std::ptr::null_mut(), Ordering::AcqRel);
    // SAFETY: null, or the slot that `open` left there; the swap gives it to one caller only.
    let Some(slot) = (unsafe { slot.as_mut() }) else {
        return;
    };
    // SAFETY: a read of the system's timer, allowed anywhere.
    let us = unsafe { esp_timer_get_time() };
    let ms = u32::try_from(us / 1000).unwrap_or(u32::MAX);
    let thread = thread.to_str().unwrap_or("?");
    Fault::store(slot, ms, &thread, place, message);
}

/// Ends the firmware on `error`, as a panic would.
pub(crate) fn stop(error: &dyn Display) -> ! {
    error!("the application stopped: {error}");
    keep(task_name(), &"the application's start", error);
    std::process::abort()
}

/// The running task's name.
fn task_name() -> &'static CStr {
    // SAFETY: the calling task's name, a string that lives as long as the task, which ends with
    // the firmware: the caller is crashing.
    unsafe { CStr::from_ptr(pcTaskGetName(std::ptr::null_mut())) }
}

/// ESP-IDF's panic handler, once: interrupts off, the other core stopped.
extern "C" fn on_fault(task: *const c_char, address: u32, reason: *const c_char) {
    let text = |text: *const c_char| {
        if text.is_null() {
            c""
        } else {
            // SAFETY: the task's name or ESP-IDF's reason, zero-ended strings.
            unsafe { CStr::from_ptr(text) }
        }
    };
    let reason = text(reason).to_str().unwrap_or("?");
    keep(text(task), &format_args!("0x{address:08x}"), &reason);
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
