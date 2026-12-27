//! How the machine is played, as an engine plays it: its hands, its levels, its answer.

use super::{Button, Machine, Model};
use crate::follow::{Clocked, FollowError, Halt, Hands, Shown, move_from_to};
use crate::opponent::Program;
use crate::player::pressure::{self, PressureBoard};
use crate::player::sensors::{self, SensorBoard};
use crate::player::steady::Steady;
use shakmaty::{Bitboard, Chess, Move, Position, Role, Square};

/// How long a finger stays on a key (as Ronco's interface for the Berlins: a key pressed
/// for less is missed after another; held much longer, it repeats).
const FINGER: f64 = 0.6;
/// How long a finger presses a square of a board of buttons.
const PRESSED: f64 = 0.15;
/// How often the machine is looked at while it thinks.
const LOOK: f64 = 0.25;
/// A move shown for this many looks is the machine's.
const STEADY: u32 = 3;

/// The kinds of levels of the menu, as it names them: a kind and a number (`NORML 01`).
const KINDS: [&str; 7] = ["NORML", "TURN", "BLITZ", "ANFAN", "HANDC", "MATT", "TIEFE"];

/// A level as the menu shows it, `NORML 01`: its kind (`KINDS`) and its number.
fn parse_level(level: &str) -> Option<(&'static str, u32)> {
    let mut words = level.split_whitespace();
    let kind = words.next()?.to_ascii_uppercase();
    let number: u32 = words.next()?.parse().ok()?;
    if words.next().is_some() || number > 99 {
        return None;
    }
    KINDS.into_iter().find(|k| *k == kind).map(|k| (k, number))
}

impl Model {
    /// The level the program starts at, as the menu shows it.
    fn first_level(self) -> &'static str {
        match self {
            Model::Alm16
            | Model::Alm16a
            | Model::Alm32
            | Model::Alm32Oc
            | Model::Alm32OcAlt
            | Model::Port32
            | Model::Port32a
            | Model::Port32b
            | Model::Port32Oc
            | Model::Port32aOc
            | Model::Port32bOc
            | Model::Port16
            | Model::Port32t => "TURN 01",
            _ => "NORML 01",
        }
    }
}

/// A move with its promotion forgotten: the piece the machine chose needs no key.
fn plain(m: Move) -> Move {
    match m {
        Move::Normal {
            role,
            from,
            capture,
            to,
            ..
        } => Move::Normal {
            role,
            from,
            capture,
            to,
            promotion: None,
        },
        other => other,
    }
}

impl Machine {
    /// The level the menu shows (`NORML 01`): its first line from the eighth character.
    fn shown_level(&self) -> Option<(&'static str, u32)> {
        let line = self.io.lcd.line(0);
        parse_level(std::str::from_utf8(&line[7..15]).ok()?)
    }

    /// Opens the level in the menu, as Sandro Ronco's interfaces do (BSD-3-Clause): CL CL,
    /// down, right twice (STUFE), ENT.
    fn open_level(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        for button in [
            Button::Cl,
            Button::Cl,
            Button::Down,
            Button::Right,
            Button::Right,
            Button::Ent,
        ] {
            self.press(button, FINGER, stop)?;
        }
        Ok(())
    }

    /// Sets `level` (`NORML 01`, `BLITZ 02`, `TURN 00`…) as Ronco's interfaces do: in the
    /// menu, ENT to change it, down to its kind, right to its number, ENT, CL. Whether the
    /// menu showed it.
    pub fn set_level(&mut self, level: &str, stop: &dyn Fn() -> bool) -> Result<bool, Halt> {
        let Some(wanted) = parse_level(level) else {
            return Ok(false);
        };
        self.open_level(stop)?;
        self.press(Button::Ent, FINGER, stop)?;
        let mut tries = 0;
        while self.shown_level().map(|(kind, _)| kind) != Some(wanted.0) && tries < 10 {
            self.press(Button::Down, FINGER, stop)?;
            tries += 1;
        }
        tries = 0;
        while self.shown_level() != Some(wanted) && tries < 100 {
            self.press(Button::Right, FINGER, stop)?;
            tries += 1;
        }
        let taken = self.shown_level() == Some(wanted);
        self.press(Button::Ent, FINGER, stop)?;
        self.press(Button::Cl, FINGER, stop)?;
        Ok(taken)
    }

    /// The level the menu shows, as `NORML 01`.
    pub fn level(&mut self, stop: &dyn Fn() -> bool) -> Result<Option<String>, Halt> {
        self.open_level(stop)?;
        let level = self
            .shown_level()
            .map(|(kind, number)| format!("{kind} {number:02}"));
        self.press(Button::Cl, FINGER, stop)?;
        Ok(level)
    }

    /// Tells the piece of the player's promotion as Ronco's interfaces do: right once for each
    /// piece past the queen (rook, bishop, knight), ENT.
    fn tell_promotion(&mut self, role: Role, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let rights = match role {
            Role::Rook => 1,
            Role::Bishop => 2,
            Role::Knight => 3,
            _ => 0,
        };
        for _ in 0..rights {
            self.press(Button::Right, FINGER, stop)?;
        }
        self.press(Button::Ent, FINGER, stop)
    }

    /// The piece of the machine's promotion on its display, as Ronco's interfaces read it: the
    /// program's own character for it (1 to 4, or 9 to 12) in the second line's move, else in
    /// the first line's.
    fn shown_promotion(&self) -> Option<Role> {
        let [first, second] = self.lines();
        let piece = |chars: &[u8]| {
            chars.iter().find_map(|&c| match c & 0xf7 {
                1 => Some(Role::Queen),
                2 => Some(Role::Rook),
                3 => Some(Role::Bishop),
                4 => Some(Role::Knight),
                _ => None,
            })
        };
        piece(&second[3..9]).or_else(|| piece(&first[10..16]))
    }

    /// Two LEDs lit: a piece of the side to move, and where it goes (a castling shows the
    /// king's move), with a promotion's piece read on the display.
    fn led_move(&mut self, position: &Chess) -> Option<Move> {
        let lit = self.take_lit();
        let from = (lit & position.us()).single_square()?;
        let to = (lit & !Bitboard::from_square(from)).single_square()?;
        move_from_to(position, from, to, self.shown_promotion())
    }

    /// Presses a square of the board of buttons, then waits for the rest of `seconds`.
    pub fn press_square(
        &mut self,
        square: Square,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        self.set_square(square, true, PRESSED, stop)?;
        self.set_square(square, false, seconds - PRESSED, stop)
    }

    /// Runs the machine switched on until its program shows the game (a first line of dashes;
    /// the 8 MB tournament machines take two seconds to count their RAM), ten seconds at most,
    /// and a second more: the Berlins miss a key pressed sooner.
    pub fn wait_ready(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.run(1.0, stop)?;
        for _ in 0..36 {
            if self.io.lcd.line(0) == [b'-'; 16] {
                break;
            }
            self.run(0.25, stop)?;
        }
        self.run(1.0, stop)
    }

    /// The program stopped on an error of the CPU: its display reads `VECT ERROR`.
    fn failed(&self) -> bool {
        self.io.lcd.line(0).starts_with(b"VECT ERROR")
    }

    /// Lets the machine think until its LEDs show the same move for a few looks; the move is not
    /// made.
    fn steady_move(
        &mut self,
        position: &Chess,
        longest: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<Shown, FollowError> {
        let start = self.seconds();
        let mut steady = Steady::new(STEADY, start);
        self.led_move(position);
        while self.seconds() - start < longest {
            self.run(LOOK, stop)?;
            if self.failed() {
                return Err(Halt::Crashed.into());
            }
            let shown = self.led_move(position);
            if let Some((m, at)) = steady.look(shown, self.seconds()) {
                return Ok(Shown { m, at });
            }
        }
        Err(FollowError::Silent)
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

    fn shown_move(&mut self, position: &Chess) -> Option<Move> {
        self.led_move(position)
    }

    fn press_promotion(&mut self, role: Role, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.tell_promotion(role, stop)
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
        self.tell_promotion(role, stop)
    }

    /// The one square lit (the piece the player pressed); the machine's move is read whole,
    /// by [`Machine::steady_move`].
    fn look(&mut self) -> (Option<Square>, Option<Role>) {
        (self.take_lit().single_square(), None)
    }
}

impl Clocked for Machine {
    fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let table = self.mem.table.clone();
        let mut locked = table
            .as_ref()
            .map(|t| t.lock().unwrap_or_else(std::sync::PoisonError::into_inner));
        let bus = &mut self
            .mem
            .bus(&mut self.pins, &mut self.io, locked.as_deref_mut());
        self.time.run(&mut self.cpu, bus, seconds, stop)
    }

    fn seconds(&self) -> f64 {
        self.time.seconds()
    }
}

impl Hands for Machine {
    /// The pieces moved on the magnet board, or their squares pressed on the board of
    /// buttons; a promotion's piece told on the display.
    fn play(&mut self, position: &Chess, m: Move, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        if self.model.buttons() {
            return pressure::play(self, position, m, stop);
        }
        sensors::play(self, position, plain(m), stop)?;
        match m.promotion() {
            Some(role) => self.tell_promotion(role, stop),
            None => Ok(()),
        }
    }

    /// CL, ENT.
    fn hurry(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.press(Button::Cl, FINGER, stop)?;
        self.press(Button::Ent, FINGER, stop)
    }

    /// CL CL, right (ZIEHT), ENT: the machine moves.
    fn go(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        for button in [Button::Cl, Button::Cl, Button::Right, Button::Ent] {
            self.press(button, FINGER, stop)?;
        }
        Ok(())
    }

    /// The move on the LEDs, made on the board: its pieces moved, or its squares pressed.
    fn answer_within(
        &mut self,
        position: &Chess,
        longest: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<Shown, FollowError> {
        let shown = self.steady_move(position, longest, stop)?;
        let m = shown.m;
        let made = if self.model.buttons() {
            pressure::play(self, position, plain(m), stop)
        } else {
            sensors::play(self, position, plain(m), stop)
        };
        made?;
        Ok(shown)
    }
}

impl Program for Machine {
    type Model = Model;
    type Level = String;

    /// `Level`: as the menu shows it, a kind and a number (`NORML 01`, `BLITZ 02`, `TURN 00`).
    fn level(&self, text: &str) -> Option<String> {
        parse_level(text).map(|(kind, number)| format!("{kind} {number:02}"))
    }

    fn first_level(&self) -> String {
        self.model.first_level().to_owned()
    }

    /// The machine switched on and set to `level`, at the starting position.
    fn begin(&mut self, level: String, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        if let Some(table) = &self.mem.table {
            table
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .fill(0);
        }
        self.wait_ready(stop)?;
        if parse_level(&level) != parse_level(self.model.first_level())
            && !self.set_level(&level, stop)?
        {
            return Err(Halt::Refused);
        }
        Ok(())
    }
}
