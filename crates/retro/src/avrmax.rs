//! Elektor's AVR-Max chess computers (2009): H.G. Muller's micro-Max 4.8, ported to an Atmel
//! ATmega88 by Andre Adrian, played by its keys alone. The hardware follows MAME's driver
//! (`src/mame/elektor/avrmax.cpp`, BSD-3-Clause, copyright hap):
//!
//! - the ATmega88 ([`crate::cpu::avr8`]) with its 8 KB of flash; its timer 2 interrupts 244
//!   times a second (488 on the 16 MHz boards) to scan the keys and the display, and the program
//!   sleeps between interrupts while it waits;
//! - port C selects one of four key rows (active low), read on port B's three low bits;
//! - the AVR-Max board (8 MHz, its internal R/C clock): a 4-digit LED display, its digit
//!   selected by port C too, its segments by port D (active low);
//! - the ATM18 board (16 MHz): a 4 × 20 LCD (an HD44780) behind a CD4094 shift register that
//!   port D's bits 2 (data) and 3 (clock) fill: its outputs Q2–Q5 are the LCD's data, Q6 its
//!   register select, Q7 ANDed with the data line its enable.
//!
//! The program is the same on all four sets; only the display and the language of its few
//! words differ. A move is typed as its squares (each key a file and a rank: A1 … H8), then GO
//! twice; the machine shows its own move on the display, the piece's square then the square
//! it goes to, in the four digits (the LCD's first line, its last four characters), as Sandro
//! Ronco's interface reads it. micro-Max promotes to a queen; it is told no other promotion.
//!
//! The ROMs are the user's own (`engines/retro/avrmax.zip`… on the card), never in this
//! repository.

use std::sync::Arc;
use std::time::Duration;

use crate::cpu::avr8::{self, Bus, Port};
pub use crate::follow::Halt;
use crate::hd44780::Hd44780;
use crate::r65c02::Lamps;

/// The machines of this driver, by their MAME set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Model {
    /// The AVR-Max board, English.
    AvrMax,
    /// The AVR-Max-Schachzwerg, German.
    AvrMaxG,
    /// The ATM18 Mini Chess Computer, English.
    Atm18,
    /// The CC2-Schachzwerg, German.
    Cc2,
}

impl Model {
    pub const ALL: [Model; 4] = [Model::AvrMax, Model::AvrMaxG, Model::Atm18, Model::Cc2];

    /// The MAME set, the name on the card (`avrmax.zip`…).
    pub fn set(self) -> &'static str {
        match self {
            Model::AvrMax => "avrmax",
            Model::AvrMaxG => "avrmaxg",
            Model::Atm18 => "atm18mcc",
            Model::Cc2 => "cc2schach",
        }
    }

    /// The machine's name for the screens.
    pub fn name(self) -> &'static str {
        match self {
            Model::AvrMax => "AVR-Max 2009",
            Model::AvrMaxG => "AVR-Max-Schachzwerg 2009",
            Model::Atm18 => "ATM18 Mini Chess 2009",
            Model::Cc2 => "CC2-Schachzwerg 2009",
        }
    }

    /// The model of a MAME set.
    pub fn of_set(set: &str) -> Option<Model> {
        Model::ALL.into_iter().find(|m| m.set() == set)
    }

    /// The CPU clock, in Hz.
    pub fn clock(self) -> u64 {
        if self.lcd() { 16_000_000 } else { 8_000_000 }
    }

    /// The ATM18 board, with its LCD.
    pub fn lcd(self) -> bool {
        matches!(self, Model::Atm18 | Model::Cc2)
    }

    /// The flash, from the set's ROM (`rom::load_set`).
    pub fn image(self, set: &[u8]) -> Arc<[u16; avr8::FLASH_WORDS]> {
        avr8::flash_image(set)
    }
}

/// The keys. The first eight are the files A to H and the ranks 1 to 8.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    A1,
    B2,
    C3,
    D4,
    E5,
    F6,
    G7,
    H8,
    /// FN: with 1 a new game, with 2 the level, with 3 the principal variation.
    Fn,
    /// CL: clears an entry.
    Cl,
    /// GO: enters, plays.
    Go,
}

impl Key {
    /// The key of a file or rank number, 1 to 8.
    pub fn number(n: u8) -> Key {
        [
            Key::A1,
            Key::B2,
            Key::C3,
            Key::D4,
            Key::E5,
            Key::F6,
            Key::G7,
            Key::H8,
        ][usize::from(n.clamp(1, 8) - 1)]
    }

    /// The key's row (MAME's `IN.n`) and bit.
    fn row_bit(self) -> (usize, u8) {
        match self {
            Key::A1 => (0, 0x01),
            Key::B2 => (1, 0x01),
            Key::C3 => (2, 0x01),
            Key::D4 => (3, 0x01),
            Key::E5 => (0, 0x02),
            Key::F6 => (1, 0x02),
            Key::G7 => (2, 0x02),
            Key::H8 => (3, 0x02),
            Key::Fn => (0, 0x04),
            Key::Cl => (1, 0x04),
            Key::Go => (2, 0x04),
        }
    }
}

/// Everything the CPU sees around it: the keys, the display.
#[derive(Clone)]
struct Io {
    lcd: bool,
    keys: [u8; 4],
    /// The key rows (and the digits) selected: port C's low bits, active low.
    mux: u8,
    /// The LED digits' segments: port D, active low.
    segments: u8,
    lamps: Lamps,
    /// The CD4094 shift register and its clock, the LCD's enable.
    shift: u8,
    shift_clock: bool,
    enable: bool,
    display: Hd44780,
    now: u64,
}

impl Io {
    /// Port D on the ATM18 board: the shift register's data and clock (MAME's `lcd_w`).
    fn lcd_port(&mut self, value: u8) {
        let data = value >> 2 & 1;
        let clock = value & 0x08 != 0;
        if clock && !self.shift_clock {
            self.shift = self.shift << 1 | data;
        }
        self.shift_clock = clock;
        let enable = self.shift & 0x40 != 0 && data != 0;
        // The LCD takes its data and register select on the enable's falling edge.
        if self.enable && !enable {
            self.display
                .write(self.shift & 0x20 != 0, (self.shift << 3) & 0xf0);
        }
        self.enable = enable;
    }
}

impl Bus for Io {
    fn pins(&mut self, port: Port) -> u8 {
        if port != Port::B {
            return 0;
        }
        let mut data = 0;
        for (row, keys) in self.keys.iter().enumerate() {
            if self.mux & (1 << row) != 0 {
                data |= keys;
            }
        }
        !data & 7
    }

    fn output(&mut self, port: Port, value: u8) {
        match port {
            Port::C => {
                self.mux = !value & 0x0f;
                if !self.lcd {
                    self.lamps
                        .drive(self.now, u16::from(self.mux), self.segments);
                }
            }
            Port::D => {
                if self.lcd {
                    self.lcd_port(value);
                } else {
                    self.segments = !value;
                    self.lamps
                        .drive(self.now, u16::from(self.mux), self.segments);
                }
            }
            Port::B => {}
        }
    }
}

/// The longest slice of the run loop, in cycles: the resolution of the LEDs' timing.
const SLICE: u64 = 256;
/// Slices between two looks at the stop flag (at 8 MHz, about 120 a second).
const STOP_EVERY: u32 = 256;

/// An AVR-Max, its time counted in its clock cycles.
#[derive(Clone)]
pub struct Machine {
    model: Model,
    cpu: avr8::Cpu,
    io: Io,
    cycles: u64,
    looked: u64,
}

impl std::fmt::Debug for Machine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Machine")
            .field("model", &self.model)
            .field("seconds", &self.seconds())
            .finish_non_exhaustive()
    }
}

impl Machine {
    /// The machine switched on, from its set's ROM (`rom::load_set`).
    pub fn new(model: Model, set: &[u8]) -> Machine {
        Machine {
            model,
            cpu: avr8::Cpu::new(model.image(set)),
            io: Io {
                lcd: model.lcd(),
                keys: [0; 4],
                mux: 0,
                segments: 0,
                lamps: Lamps::default(),
                shift: 0,
                shift_clock: false,
                enable: false,
                display: Hd44780::default(),
                now: 0,
            },
            cycles: 0,
            looked: 0,
        }
    }

    pub fn model(&self) -> Model {
        self.model
    }

    /// The machine's time since it was switched on.
    pub fn seconds(&self) -> f64 {
        self.cycles as f64 / self.model.clock() as f64
    }

    /// Runs the machine for `seconds` of its time; `stop` is looked at now and then.
    pub fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let end = self.cycles + (seconds.max(0.0) * self.model.clock() as f64) as u64;
        let mut slices = 0u32;
        while self.cycles < end {
            // At most SLICE cycles: counted in 32 bits.
            let budget = (end - self.cycles).min(SLICE) as u32;
            self.io.now = self.cycles;
            let mut used = 0u32;
            while used < budget {
                #[cfg(feature = "avr-jit")]
                {
                    used += self.cpu.run_native(budget - used);
                    if used >= budget {
                        break;
                    }
                }
                used += self.cpu.step(&mut self.io);
            }
            self.cycles += u64::from(used);
            slices = slices.wrapping_add(1);
            if slices.is_multiple_of(STOP_EVERY) && stop() {
                return Err(Halt::Stopped);
            }
        }
        Ok(())
    }

    /// Holds `key` down for `hold` seconds, then lets it go for `after`.
    pub fn press(
        &mut self,
        key: Key,
        hold: f64,
        after: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        let (row, bit) = key.row_bit();
        self.io.keys[row & 3] |= bit;
        self.run(hold, stop)?;
        self.io.keys[row & 3] &= !bit;
        self.run(after, stop)
    }

    /// The LED display since the last look, left to right: 7-segment patterns (bit 0 segment
    /// a … bit 6 g, bit 7 the dot); the ATM18's characters at the end of the LCD's first line.
    pub fn display(&mut self) -> [u8; 4] {
        if self.model.lcd() {
            return [0x10, 0x11, 0x12, 0x13].map(|a| self.io.display.ddram(a));
        }
        let now = self.cycles;
        let since = std::mem::replace(&mut self.looked, now);
        let leds = self.io.lamps.take(since, now);
        let lit = crate::fairchild::lit(&leds, 4);
        [lit[0], lit[1], lit[2], lit[3]]
    }

    /// The ATM18's LCD, its four lines of 20 characters (printable ones, `?` for the others).
    pub fn lcd_text(&self) -> [String; 4] {
        [0x00u8, 0x40, 0x14, 0x54].map(|start| {
            (start..start + 20)
                .map(|a| {
                    let c = self.io.display.ddram(a);
                    if (0x20..0x7f).contains(&c) {
                        char::from(c)
                    } else {
                        '?'
                    }
                })
                .collect()
        })
    }
}

// ---- The machine as an engine ----

use femtochess_engines::{Engine, Limits, SearchResult};
use shakmaty::{Chess, File, Move, Rank, Role, Square};

use crate::follow::{Clocked, Follower, Hands, Shown, move_from_to, target};
use crate::keypad::{self, Keypad};

/// How long a finger stays on a key, and the pause after it (Ronco's interface).
const HOLD: f64 = 0.05;
const AFTER: f64 = 0.25;

impl Machine {
    /// A key tapped as Ronco's interface taps it.
    fn tap(&mut self, key: Key, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.press(key, HOLD, AFTER, stop)
    }

    /// Sets a level, 0 to 9 (Ronco's interface): FN, 2, the level's key (CL for 0, FN for 9),
    /// half a second, GO.
    pub fn set_level(&mut self, level: u8, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.tap(Key::Fn, stop)?;
        self.tap(Key::B2, stop)?;
        let key = match level {
            0 => Key::Cl,
            9.. => Key::Fn,
            n => Key::number(n),
        };
        self.tap(key, stop)?;
        self.run(0.5, stop)?;
        self.tap(Key::Go, stop)
    }

    /// Types a square: its file's key, its rank's.
    fn type_square(&mut self, square: Square, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.tap(Key::number(square.file() as u8 + 1), stop)?;
        self.tap(Key::number(square.rank() as u8 + 1), stop)
    }
}

/// The square a file's and a rank's characters show on the LCD: `A`–`H`, `1`–`8`.
fn square_of_chars(file: u8, rank: u8) -> Option<Square> {
    let f = file.checked_sub(b'A').filter(|&f| f < 8)?;
    let r = rank.checked_sub(b'1').filter(|&r| r < 8)?;
    Some(Square::from_coords(
        File::new(u32::from(f)),
        Rank::new(u32::from(r)),
    ))
}

impl Keypad for Machine {
    fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        Machine::run(self, seconds, stop)
    }

    fn seconds(&self) -> f64 {
        Machine::seconds(self)
    }

    /// The piece's square in the first two digits, the square it goes to in the last two
    /// (Ronco's interface).
    fn shown_move(&mut self, position: &Chess) -> Option<Move> {
        let d = self.display();
        let (from, to) = if self.model.lcd() {
            (square_of_chars(d[0], d[1])?, square_of_chars(d[2], d[3])?)
        } else {
            (
                keypad::square_shown(d[0], d[1])?,
                keypad::square_shown(d[2], d[3])?,
            )
        };
        move_from_to(position, from, to, None)
    }
}

impl Clocked for Machine {
    fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        Machine::run(self, seconds, stop)
    }

    fn seconds(&self) -> f64 {
        Machine::seconds(self)
    }
}

impl Hands for Machine {
    /// The move's squares (a castling's king's), then GO, half a second, GO. The machine is
    /// not told an underpromotion.
    fn play(&mut self, position: &Chess, m: Move, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        if m.promotion().is_some_and(|role| role != Role::Queen) {
            return Err(Halt::Crashed);
        }
        let Some(from) = m.from() else {
            return Ok(());
        };
        self.type_square(from, stop)?;
        self.type_square(target(position, m), stop)?;
        self.tap(Key::Go, stop)?;
        self.run(0.5, stop)?;
        self.tap(Key::Go, stop)
    }

    /// CL, GO: the machine plays the side to move from the starting position.
    fn go(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.tap(Key::Cl, stop)?;
        self.tap(Key::Go, stop)
    }

    fn answer_within(
        &mut self,
        position: &Chess,
        longest: f64,
        stop: &dyn Fn() -> bool,
    ) -> Option<Shown> {
        keypad::answer(self, position, longest, stop)
    }
}

/// The level the program starts at.
const START_LEVEL: u8 = 3;

/// The machine switched on and set to `level` (Ronco's interface: half a second, then the
/// level if it is not the one the program starts at).
fn switched_on(fresh: &Machine, level: u8, stop: &dyn Fn() -> bool) -> Result<Machine, Halt> {
    let mut m = fresh.clone();
    m.run(0.5, stop)?;
    if level != START_LEVEL {
        m.set_level(level, stop)?;
    }
    m.run(0.5, stop)?;
    Ok(m)
}

/// A level, 0 to 9.
fn level_number(level: &str) -> Option<u8> {
    let n: u8 = level.trim().parse().ok()?;
    (n <= 9).then_some(n)
}

/// The quickest level of Randy's table.
const QUICKEST: u8 = 1;

/// The AVR-Max playing the side to move, kept in step with the game.
#[derive(Clone, Debug)]
pub struct AvrMax {
    model: Model,
    fresh: Machine,
    level: u8,
    follower: Follower<Machine>,
}

impl AvrMax {
    /// The machine from its set's ROM (`rom::load_set`), at `level`, `0` to `9` (`1`, the
    /// quickest of the table, if it is not one).
    pub fn new(model: Model, set: &[u8], level: &str) -> AvrMax {
        AvrMax {
            model,
            fresh: Machine::new(model, set),
            level: level_number(level).unwrap_or(QUICKEST),
            follower: Follower::default(),
        }
    }

    /// The machine's move in `position` after the game `history`, or `None` if it cannot follow
    /// the game or was stopped.
    pub fn find(
        &mut self,
        position: &Chess,
        history: &[Chess],
        stop: &dyn Fn() -> bool,
    ) -> Option<Move> {
        self.find_within(position, history, crate::follow::LONGEST, stop)
    }

    /// [`Self::find`], the machine given up if it shows no move within `longest` seconds of its
    /// time.
    pub fn find_within(
        &mut self,
        position: &Chess,
        history: &[Chess],
        longest: f64,
        stop: &dyn Fn() -> bool,
    ) -> Option<Move> {
        let (fresh, level) = (&self.fresh, self.level);
        self.follower.find(
            || switched_on(fresh, level, stop),
            position,
            history,
            longest,
            stop,
        )
    }
}

impl Engine for AvrMax {
    fn name(&self) -> &str {
        self.model.name()
    }

    /// `Level`: `0` to `9`.
    fn set_option(&mut self, name: &str, value: &str) {
        if self.follower.set_option(name, value) {
            return;
        }
        if !name.eq_ignore_ascii_case("level") {
            return;
        }
        if let Some(n) = level_number(value)
            && n != self.level
        {
            self.level = n;
            self.follower.clear();
        }
    }

    fn new_game(&mut self) {
        self.follower.clear();
    }

    fn idle(&mut self) -> Option<Duration> {
        self.follower.idle()
    }

    fn hurried_by(&mut self, hurry: &femtochess_engines::StopFlag) -> bool {
        self.follower.hurried_by(hurry)
    }

    fn go(&mut self, position: &Chess, history: &[Chess], limits: &Limits) -> Option<SearchResult> {
        let stop = || limits.stop.is_stopped();
        let longest = crate::follow::longest(limits, position);
        let best = self.find_within(position, history, longest, &stop)?;
        Some(SearchResult {
            best,
            ponder: None,
            score: None,
        })
    }
}
