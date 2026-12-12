//! Hardware abstraction: what the logic crates need from a board, as traits.
//!
//! Each board in `boards/` and the desktop simulator implement them; no type of a vendor SDK
//! appears in the signatures. Traits are added here as features need them (display, touch,
//! audio, storage, network, BLE…).

use std::fmt;
use std::time::Duration;

/// Error on the link to the chessboard.
#[derive(Debug)]
pub enum LinkError {
    /// The board was unplugged or the link closed.
    Disconnected,
    /// Any other I/O error.
    Io(std::io::Error),
}

impl fmt::Display for LinkError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LinkError::Disconnected => write!(f, "board disconnected"),
            LinkError::Io(e) => write!(f, "board link: {e}"),
        }
    }
}

impl std::error::Error for LinkError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            LinkError::Io(e) => Some(e),
            LinkError::Disconnected => None,
        }
    }
}

impl From<std::io::Error> for LinkError {
    fn from(e: std::io::Error) -> LinkError {
        LinkError::Io(e)
    }
}

/// A byte stream to the electronic chessboard: USB serial on a board, a serial port or an
/// emulated board on the PC.
pub trait BoardLink: Send {
    /// Sends bytes to the chessboard.
    fn write(&mut self, bytes: &[u8]) -> Result<(), LinkError>;

    /// Reads what the chessboard sent, waiting at most `timeout`. Returns 0 when nothing came.
    fn read(&mut self, buf: &mut [u8], timeout: Duration) -> Result<usize, LinkError>;
}

/// The screen of a board.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Screen {
    pub width: u16,
    pub height: u16,
    /// Size of a pixel in micrometres (99 on the CoreP4X), to size text and touch targets.
    pub pixel_pitch_um: u16,
    pub touch: bool,
}

/// What a board offers; features without their hardware are hidden, not broken.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Capabilities {
    pub screen: Option<Screen>,
    pub ble: bool,
    pub wifi: bool,
    pub audio_out: bool,
    pub microphone: bool,
    /// Memory available to the engines, in bytes.
    pub engine_memory: usize,
    pub cores: u8,
}
