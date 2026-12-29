//! A GUI may restore a level before it restores the machine. Resolve both together.
use std::io::{self, Write};
use std::num::NonZeroU8;
use std::path::PathBuf;

use femtochess_core::preferences::{default_vintage_level, vintage_levels};
use femtochess_engines::Engine;
use femtochess_platform::Files;
use femtochess_retro::{machines, microchess::MicroChess, rom, turochamp::Turochamp};
use femtochess_storage::FolderFiles;
use thiserror::Error;

const MACHINES: &[&str] = &["microchess", "turochamp", "mm4", "mm5", "rebel5", "avcc"];
const SPEEDS: &[&str] = &["fast", "real", "live"];

#[derive(Debug, Error)]
pub(super) enum Error {
    #[error(transparent)]
    Choice(#[from] Invalid),
    #[error("cannot read {archive}.zip in ROMFolder: {source}")]
    Archive {
        archive: &'static str,
        source: femtochess_bounded::Error,
    },
    #[error("invalid ROM set: {0}")]
    Data(#[from] rom::SetError),
}

#[derive(Clone, Copy, Debug, Error)]
pub(super) enum Invalid {
    #[error("expected setoption name <option> value <value>")]
    Syntax,
    #[error("unknown option")]
    Unknown,
    #[error("machine is not in the supported list")]
    Machine,
    #[error("unknown speed")]
    Speed,
    #[error("level unavailable for this machine, use 0 for its default")]
    Level,
}

pub(super) fn describe(output: &mut dyn Write) -> io::Result<()> {
    writeln!(
        output,
        "id name FemtoChess Vintage {}",
        env!("CARGO_PKG_VERSION")
    )?;
    writeln!(output, "id author FemtoChess contributors")?;
    for (name, choices) in [("Machine", MACHINES), ("Speed", SPEEDS)] {
        write!(
            output,
            "option name {name} type combo default {}",
            choices[0]
        )?;
        for value in choices {
            write!(output, " var {value}")?;
        }
        writeln!(output)?;
    }
    let max = MACHINES
        .iter()
        .map(|name| vintage_levels(name).len())
        .max()
        .unwrap_or_default();
    writeln!(
        output,
        "option name Level type spin default 0 min 0 max {max}"
    )?;
    writeln!(output, "option name ROMFolder type string default <empty>")?;
    writeln!(output, "uciok")
}

#[derive(Debug)]
pub(super) struct Options {
    // A rejected choice must never silently enter a tournament as the previous machine.
    machine: Result<&'static str, Invalid>,
    speed: Result<&'static str, Invalid>,
    level: Result<Option<NonZeroU8>, Invalid>,
    folder: PathBuf,
}

impl Options {
    pub(super) fn new(folder: PathBuf) -> Self {
        Self {
            machine: Ok(MACHINES[0]),
            speed: Ok(SPEEDS[0]),
            level: Ok(None),
            folder,
        }
    }

    pub(super) fn set(&mut self, arguments: &str) -> Result<(), Invalid> {
        let (key, rest) = arguments
            .split_once(char::is_whitespace)
            .ok_or(Invalid::Syntax)?;
        let (name, rest) = rest
            .trim_start()
            .split_once(char::is_whitespace)
            .ok_or(Invalid::Syntax)?;
        let rest = rest.trim_start();
        let (separator, value) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
        let value = value.trim();
        if !key.eq_ignore_ascii_case("name") || !separator.eq_ignore_ascii_case("value") {
            return Err(Invalid::Syntax);
        }
        match name.to_ascii_lowercase().as_str() {
            "machine" => {
                self.machine = MACHINES
                    .iter()
                    .copied()
                    .find(|m| m.eq_ignore_ascii_case(value))
                    .ok_or(Invalid::Machine);
                self.machine.map(drop)
            }
            "speed" => {
                self.speed = SPEEDS
                    .iter()
                    .copied()
                    .find(|m| m.eq_ignore_ascii_case(value))
                    .ok_or(Invalid::Speed);
                self.speed.map(drop)
            }
            "level" => {
                self.level = value
                    .parse()
                    .map(NonZeroU8::new)
                    .map_err(|_| Invalid::Level);
                self.level.map(drop)
            }
            "romfolder" => {
                self.folder = if value.is_empty() || value == "<empty>" {
                    default_folder()
                } else {
                    PathBuf::from(value)
                };
                Ok(())
            }
            _ => Err(Invalid::Unknown),
        }
    }

    pub(super) fn accepts_setup(&self) -> bool {
        matches!(self.machine, Ok("turochamp"))
    }

    pub(super) fn build(&self) -> Result<Box<dyn Engine>, Error> {
        let machine = self.machine?;
        let speed = self.speed?;
        let choice = self.level?;
        let levels = vintage_levels(machine);
        let index = choice.map_or_else(|| default_vintage_level(machine), NonZeroU8::get);
        let level = index
            .checked_sub(1)
            .and_then(|n| levels.get(usize::from(n)));
        if level.is_none() && (choice.is_some() || !levels.is_empty()) {
            return Err(Invalid::Level.into());
        }
        let mut engine: Box<dyn Engine> = match machine {
            "microchess" => Box::new(MicroChess::default()),
            "turochamp" => Box::new(Turochamp::default()),
            set => {
                let archive = rom::archive_set(set);
                let folder = FolderFiles::new(self.folder.clone());
                let zip = folder
                    .open(&format!("{archive}.zip"))
                    .map_err(femtochess_bounded::Error::from)
                    .and_then(|f| {
                        femtochess_bounded::read_whole(f, "ROM archive", 16 * 1024 * 1024)
                    })
                    .map_err(|source| Error::Archive { archive, source })?;
                let verified = rom::load_set(&zip, set)?;
                machines::engine(&verified).ok_or(Invalid::Machine)?
            }
        };
        if let Some(level) = level {
            engine.set_option("Level", level.option);
        }
        engine.set_option(femtochess_retro::follow::REAL_TIME, speed);
        Ok(engine)
    }
}

pub(super) fn default_folder() -> PathBuf {
    std::env::var_os("FEMTOCHESS_ROMS").map_or_else(|| PathBuf::from("rom"), PathBuf::from)
}
