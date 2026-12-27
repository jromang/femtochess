//! Local simulator diagnostics. Only the selected board can supply raw bytes.
//! Never copy the general console log (accounts, network, paths) into a report.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use femtochess_platform::DateTime;

const KEEP: usize = 5;
const LIMIT: usize = 2 * 1024 * 1024;
static SESSION: Mutex<Option<Session>> = Mutex::new(None);

fn folder() -> PathBuf {
    crate::storage::data_dir().join("logs")
}

pub(crate) fn show_folder() -> io::Result<()> {
    let dir = folder();
    fs::create_dir_all(&dir)?;
    let launcher = if cfg!(windows) {
        "explorer.exe"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    std::process::Command::new(launcher).arg(dir).spawn()?;
    Ok(())
}

fn filename() -> String {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    let t = DateTime::from_unix(now.as_secs());
    format!(
        "FemtoChess-{:04}{:02}{:02}-{:02}{:02}{:02}-{:03}-{}.log",
        t.year,
        t.month,
        t.day,
        t.hour,
        t.minute,
        t.second,
        now.subsec_millis(),
        std::process::id()
    )
}

fn is_report(name: &str) -> bool {
    let Some(stamp) = name
        .strip_prefix("FemtoChess-")
        .and_then(|s| s.strip_suffix(".log"))
    else {
        return false;
    };
    let mut parts = stamp.split('-');
    for len in [8, 6, 3] {
        if !parts
            .next()
            .is_some_and(|s| s.len() == len && s.bytes().all(|b| b.is_ascii_digit()))
        {
            return false;
        }
    }
    parts.next().is_some_and(|s| s.parse::<u32>().is_ok()) && parts.next().is_none()
}

fn prune(dir: &Path, current: &Path) -> io::Result<()> {
    let mut old = Vec::new();
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        if entry.path() != current && is_report(&entry.file_name().to_string_lossy()) {
            old.push(entry.path());
        }
    }
    old.sort_unstable();
    for path in old.iter().rev().skip(KEEP - 1) {
        if let Err(e) = fs::remove_file(path) {
            eprintln!("{}: an old report stays: {e}", path.display());
        }
    }
    Ok(())
}

struct Session {
    file: File,
    start: Instant,
    remaining: usize,
    trace: bool,
}

impl Session {
    fn new(dir: &Path, trace: bool) -> io::Result<Self> {
        fs::create_dir_all(dir)?;
        let path = dir.join(filename());
        let mut options = OpenOptions::new();
        options.create_new(true).write(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        let file = options.open(&path)?;
        if let Err(e) = prune(dir, &path) {
            eprintln!("{}: the old reports stay: {e}", dir.display());
        }
        let mut session = Self {
            file,
            start: Instant::now(),
            remaining: LIMIT,
            trace,
        };
        session.line(format_args!(
            "FemtoChess {} {} {} | USB trace={trace} | UTC filename, elapsed ms",
            env!("CARGO_PKG_VERSION"),
            std::env::consts::OS,
            std::env::consts::ARCH
        ))?;
        Ok(session)
    }

    fn line(&mut self, message: impl std::fmt::Display) -> io::Result<()> {
        const END: &str = "Log size limit reached.\n";
        if self.remaining == 0 {
            return Ok(());
        }
        let line = format!("+{:08} {message}\n", self.start.elapsed().as_millis());
        if line.len() + END.len() > self.remaining {
            self.remaining = 0;
            return self.file.write_all(END.as_bytes());
        }
        self.remaining -= line.len();
        self.file.write_all(line.as_bytes())
    }
}

/// Start when Play or Connect is pressed. Reopening the picker to retrieve
/// a report must not create an empty one or displace the most recent test.
pub(crate) fn start(trace: bool) -> io::Result<()> {
    let mut slot = SESSION
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    *slot = None;
    *slot = Some(Session::new(&folder(), trace)?);
    Ok(())
}

fn write(trace_only: bool, message: impl std::fmt::Display) {
    let mut slot = SESSION
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(session) = slot.as_mut()
        && (!trace_only || session.trace)
        && let Err(e) = session.line(message)
    {
        eprintln!("diagnostics: {e}");
        *slot = None;
    }
}

pub(crate) fn event(message: impl std::fmt::Display) {
    write(false, message);
}

pub(crate) fn bytes(direction: &str, data: &[u8]) {
    if !data.is_empty() {
        write(
            true,
            format_args!("{direction} {} B | {}", data.len(), data.escape_ascii()),
        );
    }
}

/// Keep high-level status even with tracing off. A trademark, position or
/// free-form board note can contain device identifiers or game information.
pub(crate) fn app(message: &str) {
    if message.starts_with("board lost: ") || message.starts_with("board: probe: ") {
        event(message);
    } else if message.starts_with("board: connected,") {
        event("board connected");
    } else if message.starts_with("board: its pieces ") {
        event("first position received");
    }
}

/// The application's messages and its updates' on the standard error, as they are, and the other
/// crates' warnings; the application's in the report too.
struct Stderr;

impl log::Log for Stderr {
    fn enabled(&self, metadata: &log::Metadata<'_>) -> bool {
        let target = metadata.target();
        let told = target.starts_with("femtochess_app") || target.starts_with("femtochess_update");
        let least = if told {
            log::Level::Info
        } else {
            log::Level::Warn
        };
        target.starts_with("femtochess") && metadata.level() <= least
    }

    fn log(&self, record: &log::Record<'_>) {
        if self.enabled(record.metadata()) {
            eprintln!("{}", record.args());
            if record.target() == "femtochess_app" {
                app(&record.args().to_string());
            }
        }
    }

    fn flush(&self) {}
}

use femtochess_app::diagnostics::{self, Console};

static STDERR: Console<Stderr> = Console(Stderr);

pub(crate) fn log_to_stderr() {
    diagnostics::start();
    if log::set_logger(&STDERR).is_ok() {
        log::set_max_level(log::LevelFilter::Info);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::links::LoggedLink;
    use femtochess_platform::{BoardKind, BoardLink, LinkError};
    use std::time::Duration;

    struct Adapter(bool);
    impl BoardLink for Adapter {
        fn kind(&self) -> BoardKind {
            BoardKind::ChessLink
        }
        fn probe(&self) -> &'static [BoardKind] {
            &[BoardKind::ChessLink, BoardKind::SaitekOsa]
        }
        fn set_serial(&mut self, baud: u32, dtr: bool) -> Result<(), LinkError> {
            assert!(!dtr);
            assert_eq!(baud, 1200);
            Ok(())
        }
        fn write(&mut self, data: &[u8]) -> Result<(), LinkError> {
            assert_eq!(data, b"o\r");
            self.0 = true;
            Ok(())
        }
        fn read(&mut self, buf: &mut [u8], _: Duration) -> Result<usize, LinkError> {
            if !std::mem::take(&mut self.0) {
                return Ok(0);
            }
            buf[..5].copy_from_slice(b">\x17\r\n\xff");
            Ok(5)
        }
    }

    #[test]
    fn only_selected_events_and_opted_in_bytes_reach_disk() -> io::Result<()> {
        for trace in [false, true] {
            let dir = tempfile::tempdir()?;
            *SESSION.lock().expect("session") = Some(Session::new(dir.path(), trace)?);
            app("Wi-Fi: secret");
            app("board: connected, secret");
            app("board: its pieces secret");
            app("board: probe: Saitek OSA answers at 1200 baud");
            app("board lost: board link: OSA response timed out");
            let mut link = LoggedLink(Box::new(Adapter(false)));
            assert_eq!(link.kind(), BoardKind::ChessLink);
            assert!(link.probe().contains(&BoardKind::SaitekOsa));
            link.set_serial(1200, false).expect("baud");
            link.write(b"o\r").expect("write");
            let mut buf = [0; 32];
            assert_eq!(link.read(&mut buf, Duration::ZERO).expect("read"), 5);
            assert_eq!(link.read(&mut buf, Duration::ZERO).expect("idle"), 0);
            *SESSION.lock().expect("session") = None;
            let file = fs::read_dir(dir.path())?.next().expect("report")?.path();
            let text = fs::read_to_string(file)?;
            assert!(!text.contains("secret"));
            assert!(text.contains("set baud 1200"));
            assert!(text.contains("board connected"));
            assert!(text.contains("first position received"));
            assert!(text.contains("Saitek OSA answers at 1200 baud"));
            assert!(text.contains("OSA response timed out"));
            assert_eq!(text.contains(r"TX 2 B | o\r"), trace);
            assert_eq!(text.contains(r"RX 5 B | >\x17\r\n\xff"), trace);
            assert!(!text.contains("RX 0"));
        }
        Ok(())
    }

    #[test]
    fn limits_size_and_only_prunes_our_old_reports() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path();
        for n in 0..8 {
            fs::write(
                path.join(format!("FemtoChess-20000101-000000-00{n}-42.log")),
                "",
            )?;
        }
        let other = path.join("FemtoChess-my-notes.log");
        fs::write(&other, "keep")?;
        let mut session = Session::new(path, false)?;
        assert_eq!(fs::read_dir(path)?.count(), KEEP + 1);
        assert!(path.join("FemtoChess-20000101-000000-007-42.log").exists());
        assert_eq!(fs::read_to_string(other)?, "keep");
        session.line("x".repeat(LIMIT))?;
        let size = session.file.metadata()?.len();
        session.line("ignored")?;
        assert_eq!(session.file.metadata()?.len(), size);
        assert!(size <= LIMIT as u64);
        Ok(())
    }
}
