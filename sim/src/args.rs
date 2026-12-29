//! The command line.

use std::path::PathBuf;

use clap::builder::{PossibleValuesParser, TypedValueParser as _};
use clap::error::ErrorKind;
use clap::{CommandFactory as _, Parser, ValueEnum};
use femtochess_audio::Level;
use femtochess_eboard_proto::pegasus;
use femtochess_platform::{BoardKind, Part};
use femtochess_ui_model::Language;

use crate::links::OSA_RATES;

/// FemtoChess on the desktop: the device's screen in a window, and an emulated e-board in another
/// or a real board plugged into the PC.
#[derive(Clone, Debug, Parser)]
#[command(name = "femtochess-sim", version, args_override_self = true)]
pub struct Args {
    /// Simulate a Base Dual 16340. Omit for USB power without a base.
    #[arg(long, value_enum)]
    pub(crate) battery: Option<crate::battery::State>,
    /// Choose the board in a first window
    #[arg(long)]
    pub(crate) chooser: bool,
    /// Log the bytes exchanged with the board
    #[arg(long)]
    pub(crate) trace_board: bool,
    /// A real board, on this port (/dev/ttyACM0, /dev/hidraw3, COM4)
    #[arg(long, value_name = "PORT", conflicts_with = "script")]
    pub(crate) port: Option<String>,
    /// A real board of this kind; without --port, the first one plugged in
    #[arg(long, value_enum, value_name = "KIND", conflicts_with = "script")]
    pub(crate) board: Option<Kind>,
    /// The speed of a Saitek OSA Link
    #[arg(long, value_name = "RATE", requires = "board")]
    pub(crate) baud: Option<u32>,

    /// Play a short game on the emulated board without a window, its screens saved in DIR as PPM
    /// pictures
    #[arg(long, value_name = "DIR", group = "script")]
    pub(crate) snapshots: Option<PathBuf>,
    /// Save the screens that follow what the device has (see --without and --failed) in DIR
    #[arg(long, value_name = "DIR", group = "script")]
    pub(crate) capabilities_demo: Option<PathBuf>,

    /// Parts the device lacks
    #[arg(long, value_enum, value_name = "PARTS", value_delimiter = ',')]
    without: Vec<Lacking>,
    /// Parts the device has, but which did not start
    #[arg(long, value_enum, value_name = "PARTS", value_delimiter = ',')]
    failed: Vec<Lacking>,
    /// Start with the time, or as a board whose clock lost it
    #[arg(long, value_enum, default_value_t)]
    pub(crate) clock: Clock,

    /// The opponent: provisional, a Maia-3 model (maia3-5m, maia3-23m, maia3-5m-int8) or its
    /// weights' file, gaia, or a vintage program (turochamp, mm5, supercon…)
    #[arg(long, value_name = "NAME")]
    pub(crate) engine: Option<String>,
    /// Maia's level at the start
    #[arg(long)]
    pub(crate) elo: Option<u32>,
    /// The folder that stands for the SD card
    #[arg(long, value_name = "DIR")]
    pub(crate) sd: Option<PathBuf>,
    /// The sounds heard
    #[arg(long, value_enum, value_name = "LEVEL")]
    sounds: Option<Sounds>,
    /// An opening book
    #[arg(long, value_name = "FILE")]
    pub(crate) book: Option<PathBuf>,
    /// A voice of the card (nl-dirkjan, en-m…), or off
    #[arg(long, value_name = "NAME")]
    pub(crate) voice: Option<String>,
    /// What the voice commands hear, in place of the PC's microphone: a WAV file, from its start at
    /// each touch
    #[arg(long, value_name = "FILE")]
    pub(crate) microphone: Option<PathBuf>,
    /// The screens' language
    #[arg(long, value_name = "CODE", value_parser = language())]
    pub(crate) language: Option<Language>,

    /// Be a Pegasus board for a phone's chess app, over Bluetooth
    #[arg(long)]
    ble: bool,
    /// The same, under this name
    #[arg(long, value_name = "NAME")]
    ble_name: Option<String>,
    /// Where the releases are
    #[arg(long, value_name = "URL")]
    pub(crate) update_base: Option<String>,
    /// Take the releases signed by the test key too
    #[arg(long)]
    pub(crate) update_test_key: bool,
}

/// A real board's kind, as `--board` names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub(crate) enum Kind {
    Eboard,
    Certabo,
    #[value(alias = "millennium")]
    Chesslink,
    Chessnut,
    Osa,
}

impl From<Kind> for BoardKind {
    fn from(kind: Kind) -> BoardKind {
        match kind {
            Kind::Eboard => BoardKind::EBoard,
            Kind::Certabo => BoardKind::Certabo,
            Kind::Chesslink => BoardKind::ChessLink,
            Kind::Chessnut => BoardKind::Chessnut,
            Kind::Osa => BoardKind::SaitekOsa,
        }
    }
}

/// A part of the device, as `--without` and `--failed` name it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
enum Lacking {
    Wifi,
    #[value(alias = "bluetooth")]
    Ble,
    #[value(alias = "sound")]
    Audio,
    Eboard,
    Card,
    Microphone,
}

impl From<Lacking> for Part {
    fn from(part: Lacking) -> Part {
        match part {
            Lacking::Wifi => Part::Wifi,
            Lacking::Ble => Part::Ble,
            Lacking::Audio => Part::AudioOut,
            Lacking::Eboard => Part::Eboard,
            Lacking::Card => Part::Card,
            Lacking::Microphone => Part::Microphone,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, ValueEnum)]
pub(crate) enum Clock {
    #[default]
    Set,
    Unset,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
enum Sounds {
    Off,
    Essential,
    All,
}

fn language() -> impl clap::builder::TypedValueParser<Value = Language> {
    PossibleValuesParser::new(Language::ALL.map(Language::code))
        .try_map(|code| Language::from_code(&code).ok_or("not a language of the device"))
}

impl Args {
    /// The program's own arguments; what is wrong with them, or the help asked for, ends it.
    pub fn of_the_command_line() -> Args {
        Args::read(std::env::args_os()).unwrap_or_else(|e| e.exit())
    }

    /// The arguments of `line`, the program's name first.
    fn read(
        line: impl IntoIterator<Item = impl Into<std::ffi::OsString> + Clone>,
    ) -> Result<Args, clap::Error> {
        let args = Args::try_parse_from(line)?;
        let wrong = |kind, why: String| Err(Args::command().error(kind, why));
        match args.baud {
            Some(_) if args.board != Some(Kind::Osa) => wrong(
                ErrorKind::ArgumentConflict,
                "--baud requires --board osa".into(),
            ),
            Some(baud) if !OSA_RATES.contains(&baud) => wrong(
                ErrorKind::InvalidValue,
                format!("expected --baud to be one of {OSA_RATES:?}"),
            ),
            _ if args.snapshots.is_some() && args.lacks(Part::Eboard) => wrong(
                ErrorKind::ArgumentConflict,
                "--snapshots plays on the e-board".into(),
            ),
            _ => Ok(args),
        }
    }

    pub(crate) fn names_a_board(&self) -> bool {
        self.port.is_some() || self.board.is_some()
    }

    /// The parts that did not start.
    pub(crate) fn failed(&self) -> Vec<Part> {
        self.failed.iter().map(|&part| part.into()).collect()
    }

    /// Whether the device does without `part`: it lacks it, or it did not start.
    pub(crate) fn lacks(&self, part: Part) -> bool {
        let mut parts = self.without.iter().chain(&self.failed);
        parts.any(|&lacking| Part::from(lacking) == part)
    }

    pub(crate) fn sounds(&self) -> Option<Level> {
        self.sounds.map(|sounds| match sounds {
            Sounds::Off => Level::Off,
            Sounds::Essential => Level::Essential,
            Sounds::All => Level::All,
        })
    }

    /// The name to advertise as a Pegasus board, when the emulation is on.
    pub(crate) fn pegasus(&self) -> Option<&str> {
        let default = self.ble.then_some(pegasus::DEFAULT_NAME);
        self.ble_name.as_deref().or(default)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(line: &str) -> Result<Args, ErrorKind> {
        let line = std::iter::once("femtochess-sim").chain(line.split_whitespace());
        Args::read(line).map_err(|e| e.kind())
    }

    #[test]
    fn the_command_line_is_sound() {
        Args::command().debug_assert();
    }

    /// The commands of the documentation and of the desktop packages.
    #[test]
    fn the_documented_commands() -> Result<(), ErrorKind> {
        assert!(!read("")?.names_a_board());
        let certabo = read("--board certabo")?;
        assert_eq!(certabo.board.map(BoardKind::from), Some(BoardKind::Certabo));
        assert_eq!(read("--board millennium")?.board, Some(Kind::Chesslink));
        let osa = read("--port /dev/ttyUSB0 --board osa --baud 9600 --trace-board")?;
        assert_eq!(osa.port.as_deref(), Some("/dev/ttyUSB0"));
        assert_eq!((osa.board, osa.baud), (Some(Kind::Osa), Some(9600)));
        assert!(osa.trace_board);
        let packaged = read("--capabilities-demo gaia --engine gaia --without wifi,ble,audio")?;
        assert_eq!(packaged.capabilities_demo, Some("gaia".into()));
        assert!(packaged.lacks(Part::Wifi) && packaged.lacks(Part::AudioOut));
        assert!(!packaged.lacks(Part::Card) && packaged.failed().is_empty());
        let card = read("--sd /path/to/card --engine maia3-5m --elo 1500 --language fr")?;
        assert_eq!((card.elo, card.language), (Some(1500), Some(Language::Fr)));
        assert!(read("--microphone e4.wav")?.microphone.is_some());
        let released = read("--update-base http://127.0.0.1:8000 --update-test-key")?;
        assert!(released.update_base.is_some() && released.update_test_key);
        Ok(())
    }

    #[test]
    fn parts_that_did_not_start() -> Result<(), ErrorKind> {
        let args = read("--without ble --failed wifi,sound --failed card")?;
        assert_eq!(args.failed(), [Part::Wifi, Part::AudioOut, Part::Card]);
        assert!(args.lacks(Part::Ble) && args.lacks(Part::Card));
        assert!(!args.lacks(Part::Eboard));
        Ok(())
    }

    #[test]
    fn a_pegasus_board_and_its_name() -> Result<(), ErrorKind> {
        assert_eq!(read("")?.pegasus(), None);
        assert_eq!(read("--ble")?.pegasus(), Some(pegasus::DEFAULT_NAME));
        assert_eq!(read("--ble --ble-name Mine")?.pegasus(), Some("Mine"));
        assert_eq!(read("--ble-name Mine")?.pegasus(), Some("Mine"));
        Ok(())
    }

    #[test]
    fn what_makes_no_sense_is_refused() {
        let wrong = |line: &str| read(line).expect_err(line);
        assert_eq!(wrong("--board dgt"), ErrorKind::InvalidValue);
        assert_eq!(wrong("--without wings"), ErrorKind::InvalidValue);
        assert_eq!(wrong("--language ja"), ErrorKind::InvalidValue);
        assert_eq!(wrong("--board osa --baud 1000"), ErrorKind::InvalidValue);
        assert_eq!(
            wrong("--board certabo --baud 9600"),
            ErrorKind::ArgumentConflict
        );
        assert_eq!(
            wrong("--port COM4 --snapshots out"),
            ErrorKind::ArgumentConflict
        );
        assert_eq!(
            wrong("--snapshots out --without eboard"),
            ErrorKind::ArgumentConflict
        );
        assert_eq!(wrong("--time-demo out"), ErrorKind::UnknownArgument);
    }
}
