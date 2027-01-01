//! One interface for every e-board's protocol, so that the host reads any board the same way.
//!
//! A [`Protocol`] is pure logic, without I/O: the bytes a board sent (a serial link's, or one HID
//! report, or one Bluetooth notification) go in and [`Reading`]s come out; the host's requests
//! (lights) go in and the messages to send come out, each to be written in one write (one HID
//! report). Time is given by the host (`now`, from any fixed origin), so that the protocols that
//! pace their messages or ask for something now and then are tested without waiting.
//!
//! Positions are in the board's own numbering ([`Field`]: 0 = a8 … 63 = h1 for the board in its
//! normal orientation), whichever way the board reports them: the host decides which side White
//! sits on, as it does for the USB e-board.

use std::time::Duration;

use crate::field::{Field, PieceCode};

/// What a board said.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reading {
    /// Who the board is: its trademark, its name and version. It may come again, changed (a board
    /// that calibrates first says so, then says it is ready).
    Identified(String),
    /// All the pieces, once they changed.
    Pieces([PieceCode; Field::COUNT]),
    /// Which fields hold a piece, from a board that does not tell the pieces apart.
    Occupancy([bool; Field::COUNT]),
    /// A chess computer declared a draw, after reporting the final position.
    Draw,
    /// Its battery.
    Battery { percent: u8, charging: bool },
    /// Something worth the log (a calibration done, a setting read back).
    Note(String),
}

/// How the host turns the board's positions into the snapshots it reports.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Debounce {
    /// A snapshot once the pieces have not changed for this long: for a board that reports one
    /// field at a time, so that a capture's two halves or a piece slid across do not show up as
    /// positions of their own.
    Settle(Duration),
    /// PicoChess's move debouncer (`eboard/move_debouncer.py`), for boards that report whole
    /// positions: a position that is a move whose piece could have gone further waits this long
    /// (a piece slid across the board), any other is reported at once.
    Moves(Duration),
    /// Every position as it comes: the board debounces it itself.
    None,
}

/// A board's protocol, host side. See the module's documentation.
pub trait Protocol: Send + std::fmt::Debug {
    /// What the log and the screen call the board until it says who it is.
    fn name(&self) -> &str;

    /// A link to the board was opened (again): queue what starts a session. What the protocol
    /// learnt of the board (a calibration) is kept across links.
    fn start(&mut self, now: Duration);

    /// Asks the board to show itself without changing anything on it: what PicoChess sends to
    /// find this board among serial ports. Nothing for a board that talks first.
    fn probe(&mut self, _now: Duration) {}

    /// How long a probe may wait for the board to show itself (PicoChess's own timeouts).
    fn probe_time(&self) -> Duration {
        Duration::from_secs(2)
    }

    /// Whether what the board sent so far is this protocol's: the answer a probe waits for.
    fn recognised(&self) -> bool;

    /// What the board sent: bytes of a serial link, or one report.
    fn receive(&mut self, data: &[u8], now: Duration) -> Vec<Reading>;

    /// Lights these fields (from, then to, for a move); none switches the lights off. A board
    /// without lights ignores it.
    fn lights(&mut self, fields: &[Field], now: Duration);

    /// A committed engine reply in standard UCI, separate from hints and correction lights.
    /// Only a standard opening with the player as Black can request a board flip.
    fn engine_move(&mut self, _mv: &str, _before: &[PieceCode; Field::COUNT], _flip_opening: bool) {
    }

    /// Why the reader should reopen a failed session, if necessary.
    fn failure(&self, _now: Duration) -> Option<&'static str> {
        None
    }

    /// The messages due now, each to be written in one write.
    fn outgoing(&mut self, now: Duration) -> Vec<Vec<u8>>;

    /// How the host debounces the positions.
    fn debounce(&self) -> Debounce;
}
