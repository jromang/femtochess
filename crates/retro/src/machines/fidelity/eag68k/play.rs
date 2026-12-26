//! How the machine is played, as an engine plays it: its hands, its levels, its answer.

use super::{Key, Kind, Leds, Machine, Model};
use crate::follow::{Clocked, FollowError, Halt, Hands, Shown, move_from_to};
use crate::opponent::{Program, square_named};
use crate::player::pressure::{self, PressureBoard};
use crate::player::sensors::{self, SensorBoard};
use shakmaty::{Chess, Move, Role, Square};

/// How long a finger stays on a key or a square while a level is set.
const TYPING: f64 = 0.5;
/// How long a look at the LEDs lasts.
const LOOK: f64 = 0.25;

impl Model {
    /// The level the machine starts at: a square pressed after Level (Ronco's interfaces).
    fn first_level(self) -> &'static str {
        if self == Model::Premiere { "a2" } else { "a1" }
    }

    /// The Mach IV tests its RAM at power-on until Clear is held (Ronco's interface).
    fn held_clear(self) -> bool {
        matches!(self, Model::MachIV | Model::MachIVB)
    }
}

impl Machine {
    /// Sets the level: Level, the level's square, Clear (Ronco's interfaces).
    pub fn set_level(&mut self, level: &str, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let Some(square) = square_named(level) else {
            return Ok(());
        };
        let excel = self.io.kind == Kind::Excel;
        let finger = if excel { 1.0 } else { TYPING };
        self.press(Key::Level, finger, stop)?;
        if excel {
            self.run(TYPING, stop)?;
        }
        self.press_square(square, finger, stop)?;
        if excel {
            self.run(TYPING, stop)?;
        }
        self.press(Key::Clear, finger, stop)
    }

    /// Clears an announcement the digits show (Ronco's interfaces).
    fn clear_announcement(&mut self, leds: &Leds, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        if leds.announcement() {
            self.press(Key::Clear, 1.0, stop)?;
        }
        Ok(())
    }
}

impl SensorBoard for Machine {
    fn set_square(
        &mut self,
        square: Square,
        occupied: bool,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        Machine::set_square(self, square, occupied, seconds, stop)
    }

    /// Two squares lit: a piece of the side to move and where it goes; the piece LEDs beside
    /// the board show a promotion's piece. An announcement is cleared first.
    fn shown_move(&mut self, position: &Chess) -> Option<Move> {
        let leds = self.leds();
        if leds.announcement() {
            // A processor that stops here stops the next look too.
            let _ = self.clear_announcement(&leds, &|| false);
            return None;
        }
        let lit = leds.squares();
        let (from, to) = sensors::two_lit(position, lit)?;
        let promotion = leds.piece().filter(|&role| role != Role::Pawn);
        move_from_to(position, from, to, promotion)
    }

    /// The piece LEDs, once the pawn is on its square.
    fn promotion_after(
        &mut self,
        _to: Square,
        stop: &dyn Fn() -> bool,
    ) -> Result<Option<Role>, Halt> {
        for _ in 0..5 {
            self.leds();
            Machine::run(self, LOOK, stop)?;
            let piece = self.leds().piece().filter(|&role| role != Role::Pawn);
            if piece.is_some() {
                return Ok(piece);
            }
        }
        Ok(None)
    }

    fn press_promotion(&mut self, role: Role, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let key = match role {
            Role::Rook => Key::Rook,
            Role::Bishop => Key::Bishop,
            Role::Knight => Key::Knight,
            _ => Key::Queen,
        };
        Machine::press(self, key, sensors::FINGER, stop)?;
        // A moment for the machine to take it.
        Machine::run(self, sensors::FINGER, stop)
    }
}

impl PressureBoard for Machine {
    fn press_square(
        &mut self,
        square: Square,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        Machine::press_square(self, square, seconds, stop)
    }

    fn press_promotion(&mut self, role: Role, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let key = match role {
            Role::Rook => Key::Rook,
            Role::Bishop => Key::Bishop,
            Role::Knight => Key::Knight,
            _ => Key::Queen,
        };
        Machine::press(self, key, 1.0, stop)
    }

    /// The one square lit all through the look (an LED that flashes on the first rank is an
    /// announcement, not a move).
    fn look(&mut self) -> (Option<Square>, Option<Role>) {
        (self.leds().squares().single_square(), None)
    }

    fn between_looks(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let leds = self.leds();
        self.clear_announcement(&leds, stop)
    }

    /// Verify, then the piece keys until the square's LED lights for one (Ronco's interface),
    /// then Clear.
    fn promotion_after(
        &mut self,
        to: Square,
        stop: &dyn Fn() -> bool,
    ) -> Result<Option<Role>, Halt> {
        Machine::press(self, Key::Verify, TYPING, stop)?;
        let mut found = None;
        for (key, role) in [
            (Key::Queen, Role::Queen),
            (Key::Knight, Role::Knight),
            (Key::Bishop, Role::Bishop),
            (Key::Rook, Role::Rook),
        ] {
            self.leds();
            Machine::press(self, key, TYPING, stop)?;
            Machine::run(self, LOOK, stop)?;
            let leds = self.leds();
            let lit = (0..8).any(|line| {
                (0..8).any(|bit| leds.duty(line, bit) > 0.02 && leds.square(line, bit) == to)
            });
            if lit {
                found = Some(role);
                break;
            }
        }
        Machine::press(self, Key::Clear, TYPING, stop)?;
        Ok(found)
    }
}

impl Clocked for Machine {
    fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        if self.sub.is_some() && self.link_slice <= 4096 && seconds >= 0.005 {
            return self.run_pair(seconds, stop);
        }
        self.run_slices(seconds, stop, None)
    }

    fn seconds(&self) -> f64 {
        self.cycles as f64 / self.model.clock() as f64
    }
}

impl Hands for Machine {
    #[cfg(any(feature = "board-bench", feature = "rv32-bench"))]
    fn isolate_search(&mut self) {
        self.hash.isolate();
    }

    fn play(&mut self, position: &Chess, m: Move, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        if self.io.kind == Kind::Excel {
            pressure::play(self, position, m, stop)
        } else {
            sensors::play(self, position, m, stop)
        }
    }

    /// Move (RV on the Elite Avant Garde).
    fn go(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        Machine::press(self, Key::Move, 1.0, stop)
    }

    fn answer_within(
        &mut self,
        position: &Chess,
        longest: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<Shown, FollowError> {
        if self.io.kind == Kind::Excel {
            pressure::answer(self, position, longest, stop)
        } else {
            sensors::answer(self, position, longest, stop)
        }
    }
}

impl Program for Machine {
    type Model = Model;
    type Level = String;

    /// `Level`: the square pressed after Level, `a1` to `h8`.
    fn level(&self, text: &str) -> Option<String> {
        square_named(text).map(|_| text.trim().to_ascii_lowercase())
    }

    fn first_level(&self) -> String {
        self.model.first_level().to_owned()
    }

    /// The machine switched on, its game new, and at `level` (Ronco's interfaces): the Excel as it
    /// starts (the Mach IV once Clear is held), the Elite Avant Garde after New Game.
    fn begin(&mut self, level: String, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        if self.model.held_clear() {
            self.run(0.5, stop)?;
            self.press(Key::Clear, 2.0, stop)?;
            self.run(0.5, stop)?;
        } else if self.io.kind == Kind::Excel {
            self.run(1.0, stop)?;
        } else {
            self.run(1.0, stop)?;
            self.press(Key::NewGame, 1.0, stop)?;
            self.run(3.0, stop)?;
        }
        if level != self.model.first_level() {
            self.set_level(&level, stop)?;
        }
        Ok(())
    }
}
