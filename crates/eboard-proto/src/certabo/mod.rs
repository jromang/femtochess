//! Certabo's boards over USB serial (38400 baud 8N1, DTR off): RFID pieces, lights under the
//! fields. The board talks by itself: a report of the 64 fields' piece identities at every scan,
//! each `:` … CR LF. The pieces' identities are learnt from the starting position (the
//! calibration, while the lights show where the pieces go); positions are reported once the
//! starting position has been seen, so that extra queens left from the calibration do not read as
//! board commands. A board that senses occupancy only (Tabutronic's Sentio speaks the same
//! protocol) reports eight bytes instead, passed on as [`Reading::Occupancy`].
//!
//! Ported from PicoChess (`github.com/JohanSjoblom/picochess`, GPL-3.0-or-later):
//! `eboard/certabo/protocol.py`, `parser.py`, `command.py`, `led_control.py`,
//! `rgb_led_command_translator.py` and `usb_transport.py` (whose probe is
//! [`Protocol::recognised`]); PicoChess's names are kept where they help comparing. The protocol
//! has no published description: what the board sends is known from PicoChess's code and its
//! tests' recordings.

mod leds;
mod parser;
#[cfg(test)]
mod tests;

use std::time::Duration;

pub use leds::{CALIBRATE, LedCommand, LedControl, OFF, command, rgb};
pub use parser::{
    BLACK_EXTRA_QUEEN_FIELD, Calibrator, Event, NO_PIECE, Parser, PieceId, Stones, Translator,
    WHITE_EXTRA_QUEEN_FIELD,
};

use crate::field::{Field, PieceCode};
use crate::protocol::{Debounce, Protocol, Reading};

/// PicoChess's move debouncer's wait for a Certabo board.
pub const DEBOUNCE: Duration = Duration::from_millis(350);

/// What the screen calls the board.
pub const NAME: &str = "Certabo board";
/// The temporary identity while the reader learns the pieces.
pub const LEARNING: &str = "Certabo board: calibrating, set up the starting position (extra \
                           queens on d3 and d6 if you have them)";
const BAUERINO: &str = "Tabutronic Bauerino";

/// The starting position, in the board's numbering, with White on the board's ranks 1 and 2.
pub(crate) fn start_position() -> [PieceCode; Field::COUNT] {
    let mut codes = [PieceCode::Empty; Field::COUNT];
    for (i, c) in "rnbqkbnrpppppppp"
        .chars()
        .chain(std::iter::repeat_n('.', 32))
        .chain("PPPPPPPPRNBQKBNR".chars())
        .enumerate()
    {
        codes[i] = PieceCode::from_fen_char(c).unwrap_or_default();
    }
    codes
}

/// Whether a position is the starting one, either way round.
pub fn is_start(codes: &[PieceCode; Field::COUNT]) -> bool {
    let start = start_position();
    let mut turned = start;
    turned.reverse();
    *codes == start || *codes == turned
}

/// A Certabo board, host side.
#[derive(Clone, Debug)]
pub struct Certabo {
    parser: Parser,
    /// The Bauerino always reports occupancy and expects classic lights in v1 mode.
    bauerino: bool,
    /// Learning the pieces: since the board's first report of identities, until done.
    calibrator: Option<Calibrator>,
    stones: Option<Stones>,
    translator: Translator,
    /// The starting position has been seen since the calibration (`initial_position_received`).
    started: bool,
    leds: LedControl,
    /// What the host asked to light, shown once the calibration is done.
    lights: LedCommand,
    recognised: bool,
    /// What it said it is, last.
    said: Option<String>,
    /// The last occupancy reported, to report changes only.
    occupancy: Option<[bool; Field::COUNT]>,
    /// A session started on the link: a probe sends nothing.
    session: bool,
}

impl Default for Certabo {
    fn default() -> Certabo {
        Certabo::new(true)
    }
}

impl Certabo {
    /// A board with low-gain chips (PicoChess's default) takes each field's piece from the
    /// majority of its three latest reports.
    pub fn new(low_gain: bool) -> Certabo {
        Certabo {
            parser: Parser::new(),
            bauerino: false,
            calibrator: None,
            stones: None,
            translator: Translator::new(low_gain),
            started: false,
            leds: LedControl::default(),
            lights: OFF,
            recognised: false,
            said: None,
            occupancy: None,
            session: false,
        }
    }

    /// Tabutronic Bauerino in eBoard mode with Input v1. Don't send the
    /// alternative RGB frame when the board doesn't acknowledge the lights.
    pub fn bauerino() -> Certabo {
        let mut board = Certabo {
            bauerino: true,
            ..Certabo::default()
        };
        board.leds.detected(false);
        board
    }

    /// Whether it is learning the pieces.
    pub fn calibrating(&self) -> bool {
        self.calibrator.is_some()
    }

    /// Says who it is, when that changed.
    fn identify(&mut self, what: &str, readings: &mut Vec<Reading>) {
        if self.said.as_deref() != Some(what) {
            self.said = Some(what.to_string());
            readings.push(Reading::Identified(what.to_string()));
        }
    }

    /// Learning the pieces starts (`calibrate`): its lights show where they go.
    fn calibrate(&mut self) {
        self.calibrator = Some(Calibrator::new());
        self.stones = None;
        self.started = false;
        self.leds.push(CALIBRATE);
    }
}

impl Protocol for Certabo {
    fn name(&self) -> &str {
        if self.bauerino { BAUERINO } else { NAME }
    }

    /// Nothing to send: the board talks. The calibration is kept; the next report is reported
    /// in full.
    fn start(&mut self, now: Duration) {
        self.session = true;
        self.parser.clear();
        self.translator.clear();
        self.occupancy = None;
        self.leds.restart(now);
        if self.calibrating() {
            self.leds.push(CALIBRATE);
        } else if self.lights != OFF {
            self.leds.push(self.lights);
        }
    }

    fn recognised(&self) -> bool {
        self.recognised
    }

    fn receive(&mut self, data: &[u8], _now: Duration) -> Vec<Reading> {
        let mut readings = Vec::new();
        let events = if self.bauerino {
            self.parser.parse_bauerino(data)
        } else {
            self.parser.parse(data)
        };
        for event in events {
            match event {
                Event::Leds { rgb } => self.leds.detected(rgb),
                Event::PieceRecognition => self.calibrate(),
                Event::Pieces(board) => {
                    self.recognised = true;
                    if self.calibrating() {
                        self.identify(LEARNING, &mut readings);
                        let learnt = self.calibrator.as_mut().and_then(|c| c.add(&board));
                        if let Some(stones) = learnt {
                            let pieces = stones.values().filter(|p| !p.is_empty()).count();
                            readings.push(Reading::Note(format!(
                                "Certabo: calibrated, {pieces} pieces known"
                            )));
                            self.stones = Some(stones);
                            self.calibrator = None;
                            self.leds.push(self.lights);
                            self.identify(NAME, &mut readings);
                        }
                        continue;
                    }
                    let Some(stones) = &self.stones else {
                        continue;
                    };
                    let Some(pieces) = self.translator.translate(&board, stones) else {
                        continue;
                    };
                    // Only once the starting position has been seen (`board_update`).
                    self.started |= is_start(&pieces);
                    if self.started {
                        readings.push(Reading::Pieces(pieces));
                    }
                }
                Event::Occupancy(occupied) => {
                    self.recognised = true;
                    let name = if self.bauerino {
                        BAUERINO
                    } else {
                        "Certabo-compatible board without piece recognition"
                    };
                    self.identify(name, &mut readings);
                    if self.occupancy != Some(occupied) {
                        self.occupancy = Some(occupied);
                        readings.push(Reading::Occupancy(occupied));
                    }
                }
            }
        }
        readings
    }

    /// Lights the fields (`set_led`, `set_led_off`); kept for after the calibration, whose
    /// lights stay until it is done.
    fn lights(&mut self, fields: &[Field], _now: Duration) {
        self.lights = command(fields);
        if !self.calibrating() {
            self.leds.push(self.lights);
        }
    }

    fn outgoing(&mut self, now: Duration) -> Vec<Vec<u8>> {
        if !self.session {
            return Vec::new();
        }
        self.leds.due(now)
    }

    fn debounce(&self) -> Debounce {
        Debounce::Moves(DEBOUNCE)
    }
}
