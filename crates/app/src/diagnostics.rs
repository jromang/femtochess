//! A bounded flight recorder shared by the device and simulator. Free-form log arguments may
//! contain accounts, paths, positions and credentials. Never format them here, even temporarily.
use std::collections::VecDeque;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

use femtochess_web::api::{Diagnostic, LogEntry, LogPage, Severity, Subsystem, WebError};
use log::{Level, Log, Metadata, Record};

const CAPACITY: usize = 64 * 1024 / size_of::<LogEntry>();
const PAGE: usize = 64;
const WARNINGS: usize = 128;

static TRACE: OnceLock<Recorder> = OnceLock::new();

pub fn start() {
    TRACE.get_or_init(Recorder::new);
}

/// Keep the host's console output independent of what a paired browser may retrieve.
#[derive(Debug)]
pub struct Console<T>(pub T);

impl<T: Log> Log for Console<T> {
    fn enabled(&self, metadata: &Metadata<'_>) -> bool {
        self.0.enabled(metadata)
    }

    fn log(&self, record: &Record<'_>) {
        if self.enabled(record.metadata())
            && let Some(trace) = TRACE.get()
        {
            trace.log(record);
        }
        self.0.log(record);
    }

    fn flush(&self) {
        self.0.flush();
    }
}

pub fn memory(internal: usize, dma: usize, psram: usize) {
    if let Some(trace) = TRACE.get() {
        let bytes = |n| u32::try_from(n).unwrap_or(u32::MAX);
        trace.push(Diagnostic::Memory {
            internal: bytes(internal),
            dma: bytes(dma),
            psram: bytes(psram),
        });
    }
}

fn subsystem(target: &str) -> Option<Subsystem> {
    use Subsystem as S;
    Some(match target.split("::").next()? {
        "femtochess" | "femtochess_corep4x" => S::Firmware,
        "femtochess_app" | "femtochess_core" | "femtochess_ui_model" => S::Application,
        "femtochess_audio" => S::Audio,
        "femtochess_eboard_reader" | "femtochess_eboard_proto" => S::Board,
        "femtochess_gaia" | "femtochess_maia3" | "femtochess_engines" | "femtochess_nn" => {
            S::Engine
        }
        "femtochess_retro" | "femtochess_retro_cpu" | "femtochess_m68k" | "femtochess_rv32" => {
            S::Vintage
        }
        "femtochess_wifi" | "femtochess_lichess" | "femtochess_remote" => S::Network,
        "femtochess_storage" | "femtochess_sdpack" => S::Storage,
        "femtochess_update" => S::Update,
        "femtochess_web" | "femtochess_http_server" => S::Web,
        "femtochess_sim" => S::Simulator,
        _ => return None,
    })
}

struct History {
    entries: VecDeque<LogEntry>,
    total: u32,
    warnings: VecDeque<LogEntry>,
    generation: u32,
}

struct Recorder {
    since: Instant,
    history: Mutex<History>,
    dropped: AtomicU32,
}

fn keep(items: &mut VecDeque<LogEntry>, limit: usize, entry: LogEntry) {
    if items.len() >= limit {
        items.pop_front();
    }
    items.push_back(entry);
}

fn warning(entry: &LogEntry) -> bool {
    matches!(
        entry.event,
        Diagnostic::Site {
            severity: Severity::Error | Severity::Warning,
            ..
        }
    )
}

impl Recorder {
    fn new() -> Self {
        Self {
            since: Instant::now(),
            history: Mutex::new(History {
                entries: VecDeque::with_capacity(CAPACITY),
                total: 0,
                warnings: VecDeque::with_capacity(WARNINGS),
                generation: 0,
            }),
            dropped: AtomicU32::new(0),
        }
    }

    fn log(&self, record: &Record<'_>) {
        let severity = match record.level() {
            Level::Error => Severity::Error,
            Level::Warn => Severity::Warning,
            Level::Info => Severity::Info,
            _ => return,
        };
        if let (Some(subsystem), Some(line)) = (subsystem(record.target()), record.line()) {
            self.push(Diagnostic::Site {
                subsystem,
                severity,
                line,
            });
        }
    }

    fn push(&self, event: Diagnostic) {
        let Ok(mut h) = self.history.try_lock() else {
            self.dropped.fetch_add(1, Ordering::Relaxed);
            return;
        };
        let entry = LogEntry {
            seconds: u32::try_from(self.since.elapsed().as_secs()).unwrap_or(u32::MAX),
            event,
        };
        keep(&mut h.entries, CAPACITY, entry);
        h.total = h.total.saturating_add(1);
        if warning(&entry) {
            keep(&mut h.warnings, WARNINGS, entry);
            h.generation = h.generation.wrapping_add(1);
        }
    }

    fn page(&self, before: Option<u32>) -> Result<LogPage, WebError> {
        let mut entries = Vec::with_capacity(PAGE);
        let mut warnings = Vec::with_capacity(if before.is_none() { WARNINGS } else { 0 });
        let h = self.history.try_lock().map_err(|_| WebError::BoardBusy)?;
        let oldest = h.total.saturating_sub(h.entries.len() as u32);
        let end = before.unwrap_or(h.total).clamp(oldest, h.total);
        let start = end.saturating_sub(PAGE as u32).max(oldest);
        entries.extend(
            h.entries
                .range((start - oldest) as usize..(end - oldest) as usize)
                .copied(),
        );
        if before.is_none() {
            warnings.extend(h.warnings.iter().copied());
        }
        Ok(LogPage {
            entries,
            warnings,
            before: (start > oldest).then_some(start),
            dropped: self.dropped.load(Ordering::Relaxed).saturating_add(oldest),
        })
    }
}

pub(crate) fn page(before: Option<u32>) -> Result<LogPage, WebError> {
    match TRACE.get() {
        Some(trace) => trace.page(before),
        None => Ok(LogPage::default()),
    }
}

mod card;
pub(super) use card::Archive;

#[cfg(test)]
mod tests;
