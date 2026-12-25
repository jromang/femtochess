//! What a start that crashes leaves for the next one, in memory that a reset keeps.
//!
//! The memory has two slots. As a start goes, it writes in the first what it is ([`Run`]); what
//! stops it is written in the second ([`Fault`]), from a panic hook or a fault's handler: with no
//! allocation and no lock, either of which may be what failed. A slot holds text, cut to its size,
//! under a checksum: after a power-on, or under another firmware, it holds anything.

use std::fmt::{self, Display, Write as _};

use femtochess_platform::{Cause, DateTime};

use crate::start::Crash;

/// The size of a slot.
pub const SLOT: usize = 512;
/// A slot's bytes.
pub type Slot = [u8; SLOT];

/// The longest report file kept: the oldest crashes go first.
pub const LONGEST_REPORT: usize = 32 * 1024;

/// A slot starts with its kind, its text's CRC-32 and its text's length.
const HEADER: usize = 12;
const RUN: [u8; 4] = *b"FcR1";
const FAULT: [u8; 4] = *b"FcF1";
/// Between two fields of a slot. A field's own control characters are written as spaces.
const SEPARATOR: char = '\u{1f}';

/// What a start says of itself as it goes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Run {
    pub version: String,
    /// The code of the screens' language; empty before the preferences are read.
    pub language: String,
    /// What it is doing.
    pub stage: String,
}

impl Run {
    pub fn store(slot: &mut Slot, version: &str, language: &str, stage: &str) {
        store(slot, RUN, [(&version, 32), (&language, 8), (&stage, 64)]);
    }

    /// What a slot holds, if it was written whole.
    pub fn load(slot: &Slot) -> Option<Run> {
        let [version, language, stage] = load(slot, RUN)?;
        Some(Run {
            version,
            language,
            stage,
        })
    }
}

/// What stopped a start.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fault {
    /// The time since the start, in milliseconds.
    pub after_ms: u32,
    pub thread: String,
    /// The line of source, or the instruction's address.
    pub place: String,
    /// Empty when nothing says more than the reset's reason.
    pub message: String,
}

impl Fault {
    pub fn store(
        slot: &mut Slot,
        after_ms: u32,
        thread: &dyn Display,
        place: &dyn Display,
        message: &dyn Display,
    ) {
        store(
            slot,
            FAULT,
            [(&after_ms, 10), (thread, 16), (place, 160), (message, SLOT)],
        );
    }

    /// What a slot holds, if it was written whole.
    pub fn load(slot: &Slot) -> Option<Fault> {
        let [after, thread, place, message] = load(slot, FAULT)?;
        after.parse().ok().map(|after_ms| Fault {
            after_ms,
            thread,
            place,
            message,
        })
    }
}

/// The text of a slot as it is written.
struct Text<'a> {
    bytes: &'a mut [u8],
    len: usize,
    /// Where the field being written must end.
    end: usize,
}

impl fmt::Write for Text<'_> {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        for c in text.chars() {
            let c = if c.is_control() { ' ' } else { c };
            let next = self.len + c.len_utf8();
            if next > self.end {
                return Err(fmt::Error);
            }
            c.encode_utf8(&mut self.bytes[self.len..next]);
            self.len = next;
        }
        Ok(())
    }
}

/// Writes the fields, each cut to its longest. The kind goes last: a slot whose writing stopped
/// halfway holds nothing.
fn store<const N: usize>(slot: &mut Slot, kind: [u8; 4], fields: [(&dyn Display, usize); N]) {
    let (header, bytes) = slot.split_at_mut(HEADER);
    header.fill(0);
    let room = bytes.len();
    let mut text = Text {
        bytes,
        len: 0,
        end: 0,
    };
    for (i, (field, longest)) in fields.into_iter().enumerate() {
        if i > 0 && text.len < room {
            text.bytes[text.len] = SEPARATOR as u8;
            text.len += 1;
        }
        text.end = text.len.saturating_add(longest).min(room);
        // An error is the field's end reached: it is cut there.
        let _ = write!(text, "{field}");
    }
    let len = text.len;
    header[4..8].copy_from_slice(&crc32fast::hash(&bytes[..len]).to_le_bytes());
    header[8..].copy_from_slice(&(len as u32).to_le_bytes());
    header[..4].copy_from_slice(&kind);
}

fn load<const N: usize>(slot: &Slot, kind: [u8; 4]) -> Option<[String; N]> {
    let (found, rest) = slot.split_first_chunk::<4>()?;
    let (crc, rest) = rest.split_first_chunk::<4>()?;
    let (len, bytes) = rest.split_first_chunk::<4>()?;
    let text = bytes.get(..u32::from_le_bytes(*len) as usize)?;
    if *found != kind || crc32fast::hash(text) != u32::from_le_bytes(*crc) {
        return None;
    }
    let text = str::from_utf8(text).ok();
    let fields: Vec<String> = text?.split(SEPARATOR).map(str::to_owned).collect();
    fields.try_into().ok()
}

/// What stopped the start before this one, for the player.
pub fn cause(crash: Crash, fault: Option<&Fault>) -> Cause {
    match (fault, crash) {
        (Some(fault), _) if !fault.message.is_empty() => Cause::Error(fault.message.clone()),
        (_, Crash::Frozen) => Cause::Frozen,
        (_, Crash::Error) => Cause::Unknown,
    }
}

/// A crash as the card's file tells it, in English: for whoever mends it.
#[derive(Debug)]
pub struct Report<'a> {
    /// The time of the start that found it, when the clock is set.
    pub found: Option<DateTime>,
    pub crash: Crash,
    pub run: Option<&'a Run>,
    pub fault: Option<&'a Fault>,
    /// The starts that crashed in a row, this one the last.
    pub failed_starts: u32,
}

impl Display for Report<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.found {
            Some(t) => writeln!(
                f,
                "Crash found on {:04}-{:02}-{:02} at {:02}:{:02}:{:02} UTC",
                t.year, t.month, t.day, t.hour, t.minute, t.second
            )?,
            None => writeln!(f, "Crash found, the clock not set")?,
        }
        let kind = match self.crash {
            Crash::Error => "an error",
            Crash::Frozen => "a watchdog's reset: nothing answered any more",
        };
        writeln!(f, "kind: {kind}")?;
        if let Some(run) = self.run {
            writeln!(f, "firmware: FemtoChess {}", run.version)?;
            writeln!(f, "doing: {}", run.stage)?;
        }
        if let Some(fault) = self.fault {
            if !fault.message.is_empty() {
                writeln!(f, "message: {}", fault.message)?;
            }
            writeln!(f, "place: {}", fault.place)?;
            writeln!(f, "thread: {}", fault.thread)?;
            let (seconds, ms) = (fault.after_ms / 1000, fault.after_ms % 1000);
            writeln!(f, "time since the start: {seconds}.{ms:03} s")?;
        }
        writeln!(f, "failed starts in a row: {}", self.failed_starts)
    }
}

/// The report file with `report` after what it `kept`, at most [`LONGEST_REPORT`] long: the oldest
/// crashes go first.
pub fn appended(kept: &str, report: &Report<'_>) -> String {
    let report = report.to_string();
    let kept = kept.trim_end();
    let mut entries: Vec<&str> = kept.split("\n\n").filter(|e| !e.is_empty()).collect();
    let mut length = report.len() + entries.iter().map(|e| e.len() + 2).sum::<usize>();
    let mut gone = 0;
    while length > LONGEST_REPORT && gone < entries.len() {
        length -= entries[gone].len() + 2;
        gone += 1;
    }
    entries.drain(..gone);
    entries.push(&report);
    entries.join("\n\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fault(place: &str, message: &str) -> Slot {
        let mut slot = [0xA5; SLOT];
        Fault::store(&mut slot, 12_345, &"app", &place, &message);
        slot
    }

    #[test]
    fn a_crash_is_read_back() {
        let slot = fault("src/main.rs:12:5", "index out of bounds: the len is 3");
        assert_eq!(
            Fault::load(&slot),
            Some(Fault {
                after_ms: 12_345,
                thread: "app".into(),
                place: "src/main.rs:12:5".into(),
                message: "index out of bounds: the len is 3".into(),
            })
        );
        assert_eq!(Run::load(&slot), None, "the other slot's kind");

        let mut slot = [0; SLOT];
        Run::store(&mut slot, "0.3.0", "", "reading the card");
        assert_eq!(
            Run::load(&slot),
            Some(Run {
                version: "0.3.0".into(),
                language: String::new(),
                stage: "reading the card".into(),
            })
        );
    }

    #[test]
    fn a_message_is_one_line_cut_to_the_slot() {
        let found = Fault::load(&fault("a", "left\nright\u{1f}end")).expect("a crash");
        assert_eq!(found.message, "left right end");

        let found = Fault::load(&fault(&"p".repeat(400), &"é".repeat(400))).expect("a crash");
        assert_eq!(found.place, "p".repeat(160));
        assert!(found.message.len() > 250 && found.message.chars().all(|c| c == 'é'));
    }

    #[test]
    fn memory_that_holds_something_else_is_no_crash() {
        for byte in [0, 0xA5, 0xFF] {
            assert_eq!(Fault::load(&[byte; SLOT]), None);
            assert_eq!(Run::load(&[byte; SLOT]), None);
        }
        let slot = fault("a.rs:1:1", "message");
        let written = HEADER + "12345 app a.rs:1:1 message".len();
        for at in 0..written {
            let mut changed = slot;
            changed[at] ^= 1;
            assert_eq!(Fault::load(&changed), None, "byte {at}");
        }
        let mut long = slot;
        long[8..12].fill(0xFF);
        assert_eq!(Fault::load(&long), None);
    }

    #[test]
    fn the_player_reads_the_message_or_that_the_board_froze() {
        let error = Fault::load(&fault("a.rs:1:1", "no table"));
        let silent = Fault::load(&fault("0x4ff00000", ""));
        let said = Cause::Error("no table".into());
        assert_eq!(cause(Crash::Error, error.as_ref()), said);
        assert_eq!(cause(Crash::Frozen, error.as_ref()), said);
        assert_eq!(cause(Crash::Frozen, silent.as_ref()), Cause::Frozen);
        assert_eq!(cause(Crash::Frozen, None), Cause::Frozen);
        assert_eq!(cause(Crash::Error, None), Cause::Unknown);
    }

    fn report<'a>(run: &'a Run, fault: &'a Fault, failed_starts: u32) -> Report<'a> {
        Report {
            found: Some(DateTime::from_unix(1_798_191_000)),
            crash: Crash::Error,
            run: Some(run),
            fault: Some(fault),
            failed_starts,
        }
    }

    #[test]
    fn a_report_tells_what_is_known() {
        let run = Run {
            version: "0.3.0".into(),
            language: "fr".into(),
            stage: "reading the ROMs".into(),
        };
        let fault = Fault::load(&fault("a.rs:1:1", "no table")).expect("a crash");
        assert_eq!(
            report(&run, &fault, 2).to_string(),
            "Crash found on 2026-12-25 at 09:30:00 UTC\n\
             kind: an error\n\
             firmware: FemtoChess 0.3.0\n\
             doing: reading the ROMs\n\
             message: no table\n\
             place: a.rs:1:1\n\
             thread: app\n\
             time since the start: 12.345 s\n\
             failed starts in a row: 2\n"
        );
        let nothing = Report {
            found: None,
            crash: Crash::Frozen,
            run: None,
            fault: None,
            failed_starts: 1,
        };
        assert!(nothing.to_string().contains("watchdog"));
    }

    #[test]
    fn the_file_keeps_the_latest_crashes() {
        let run = Run {
            version: "0.3.0".into(),
            language: "en".into(),
            stage: "running".into(),
        };
        let fault = Fault::load(&fault("a.rs:1:1", &"long ".repeat(40))).expect("a crash");
        let mut file = String::new();
        for n in 1..=200 {
            file = appended(&file, &report(&run, &fault, n));
            assert!(file.len() <= LONGEST_REPORT);
            assert!(file.ends_with(&format!("in a row: {n}\n")));
        }
        assert!(file.contains("in a row: 199\n"));
        assert!(!file.contains("in a row: 1\n"));
        assert!(file.starts_with("Crash found"), "whole crashes only");
        assert_eq!(
            file.matches("Crash found").count(),
            file.matches("in a row").count()
        );
    }
}
