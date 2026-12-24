//! SciSys's Chess Champion Super System III (1979; also Novag's) and Super System IV (1980),
//! Mike Johnson's programs (Philidor Software, with David Levy). The hardware follows MAME's
//! driver (`src/mame/saitek/ssystem3.cpp`, BSD-3-Clause, copyright hap, thanks to Berger):
//!
//! - a 6502 at 2 MHz, 1 KB of RAM, the program's ROMs at the top of memory (8 KB, or 12 KB on
//!   the Super System IV); a 6522 VIA, no interrupt: the program counts its time on the VIA's
//!   timers (timer 2 counting the pulses it sends itself on PB6);
//! - a matrix of keys read through port A (columns driven on its high half, rows read on its low
//!   half and the other way round): the squares' letters and digits, the pieces, Enter, CE…;
//! - an LCD driven through a 32-bit shift register (MD4332B) on PB1 and PB2: four 7-segment
//!   digits that show the moves; the Super System IV's own wiring puts the segments elsewhere,
//!   and a 4015B shifts a fifth row on.
//!
//! Its accessories are left out: the Chess Unit (a board on an LCD of its own, with a 6808), the
//! memory unit, the printer.
//!
//! Played as Sandro Ronco's `mame-chessengine` interfaces play them (BSD-3-Clause): New Game;
//! the level as six digits after the clock key and Enter (seconds a move, `000005`…); a move
//! typed as its two squares and Enter; Enter to start as White; the machine's own promotion's
//! piece read on its board in memory.
//!
//! The ROMs are the user's own (`engines/retro/ssystem3.zip`… on the card), never in this
//! repository.

use std::sync::Arc;
use std::time::Duration;

use crate::bus65::{Io65, Mem, Memory, Pins};
use shakmaty::Square;

pub use crate::follow::Halt;
use crate::m6502::{self, Chip, Core, Hardware};
use crate::via::{Output, Via};

/// The CPU clock: 2 MHz (a 4 MHz crystal halved).
pub const CLOCK: u64 = 2_000_000;

/// The machines, by their MAME set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Model {
    SuperSystem3,
    SuperSystem4,
}

impl Model {
    pub const ALL: [Model; 2] = [Model::SuperSystem3, Model::SuperSystem4];

    /// The MAME set, the name on the card (`ssystem3.zip`…).
    pub fn set(self) -> &'static str {
        match self {
            Model::SuperSystem3 => "ssystem3",
            Model::SuperSystem4 => "ssystem4",
        }
    }

    /// The machine's name for the screens.
    pub fn name(self) -> &'static str {
        match self {
            Model::SuperSystem3 => "Super System III 1979",
            Model::SuperSystem4 => "Super System IV 1980",
        }
    }

    /// The model of a MAME set.
    pub fn of_set(set: &str) -> Option<Model> {
        Model::ALL.into_iter().find(|m| m.set() == set)
    }

    /// The program's ROM, from its set's ROMs in order (`rom::load_set`), as 16 KB at `$C000`:
    /// the Super System III's 8 KB twice (its Chess Unit's ROM left out), the IV's 12 KB at
    /// `$D000`.
    pub fn image(self, set: &[u8]) -> Vec<u8> {
        let mut image = vec![0xff; 0x4000];
        match self {
            Model::SuperSystem3 if set.len() >= 0x2000 => {
                image[..0x2000].copy_from_slice(&set[..0x2000]);
                image[0x2000..].copy_from_slice(&set[..0x2000]);
            }
            Model::SuperSystem4 if set.len() >= 0x3000 => {
                image[0x1000..].copy_from_slice(&set[..0x3000]);
            }
            _ => {}
        }
        image
    }
}

/// The keys, as MAME's `IN.0` to `IN.3` ports: (port, bit). The squares' letters and digits
/// share keys with the pieces and the level's digits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    /// A1, White; 1.
    A1,
    /// B2, King; 2.
    B2,
    /// C3, Queen; 3.
    C3,
    /// D4, Rook; 4.
    D4,
    /// E5, Bishop; 5.
    E5,
    /// F6, Knight, Clock; 6.
    F6,
    /// G7, Pawn; 7.
    G7,
    /// H8, Black; 8.
    H8,
    /// 9, EP, C.Square.
    Nine,
    /// 0, MD, C.Board.
    Zero,
    Enter,
    /// CE, Interrupt.
    Clear,
    NewGame,
}

impl Key {
    fn port_bit(self) -> (usize, u8) {
        match self {
            Key::Nine => (0, 0x02),
            Key::Enter => (0, 0x04),
            Key::Zero => (0, 0x08),
            Key::F6 => (1, 0x02),
            Key::E5 => (1, 0x04),
            Key::Clear => (1, 0x08),
            Key::NewGame => (2, 0x01),
            Key::G7 => (2, 0x02),
            Key::D4 => (2, 0x04),
            Key::A1 => (2, 0x08),
            Key::H8 => (3, 0x02),
            Key::C3 => (3, 0x04),
            Key::B2 => (3, 0x08),
        }
    }

    /// The key of a file or a rank's number, 1 to 8.
    fn square(n: u8) -> Key {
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

    /// The key of a digit, 0 to 9.
    fn digit(n: u8) -> Key {
        match n {
            0 => Key::Zero,
            9 => Key::Nine,
            n => Key::square(n),
        }
    }
}

/// Everything the CPU sees: memory, the VIA, the LCD.
#[derive(Clone)]
struct Io {
    model: Model,
    via: Via,
    /// The keys' columns driven (port A inverted).
    mux: u8,
    keys: [u8; 4],
    /// The diodes read with the keys (Super System III: bit 7).
    diodes: u8,
    /// Port B as last written.
    control: u8,
    /// The MD4332B's shift register, its data in and out.
    lcd: u32,
    lcd_di: bool,
    lcd_do: bool,
    /// The 4015B's shift register: the LCD's fifth row.
    shift: u8,
    now: u64,
}

impl Io {
    /// Port A's pins: the keys' matrix as the driven columns see it.
    fn keys_in(&self) -> u8 {
        let mux = self.mux;
        let mut data = mux;
        for i in 0..4 {
            if mux >> (i + 4) & 1 != 0 {
                data |= self.keys[i] & 0x0e;
            }
            if mux & self.keys[i] != 0 {
                data |= 1 << (i + 4);
            }
        }
        if mux & 1 == 0 {
            data |= self.diodes & 0xe0;
        }
        !data
    }

    fn control(&mut self, data: u8) {
        // PB2's rising edge clocks the LCD's shift register (PB1 its data) and the 4015B.
        if data & !self.control & 4 != 0 {
            self.lcd_do = self.lcd >> 31 & 1 != 0;
            self.lcd = self.lcd << 1 | u32::from(self.lcd_di);
            self.shift = self.shift << 1 | u8::from(self.lcd_do);
        }
        self.lcd_di = data & 2 != 0;
        // PB7 is tied to PB6: timer 2 counts the program's own pulses.
        self.via.set_pb6(data & 0x80 != 0);
        self.control = data;
    }

    fn via_read(&mut self, reg: u16) -> u8 {
        let keys = self.keys_in();
        self.via.read(reg, self.now, keys, 0xff)
    }

    /// A write to the VIA: the slice ends at its next event (a timer set).
    fn via_write(&mut self, pins: &mut Pins, reg: u16, value: u8) {
        match self.via.write(reg, value, self.now) {
            Output::A(data) => self.mux = !data,
            Output::B(data) => self.control(data),
            Output::None => {}
        }
        pins.set_deadline(pins.deadline.min(self.via.next_event()));
    }
}

impl Io65 for Io {
    fn read(&mut self, mem: &mut Mem<'_>, address: u16) -> u8 {
        self.now = mem.pins.now();
        match self.model {
            Model::SuperSystem3 => match address {
                0x0000..=0x3fff => mem.ram[usize::from(address & 0x3ff)],
                0x8000..=0xffff => mem.rom[usize::from(address & 0x3fff)],
                // The memory unit, left out.
                0x4000..=0x5fff => 0,
                _ => self.via_read(address),
            },
            Model::SuperSystem4 => match address {
                0x0000..=0x03ff => mem.ram[usize::from(address & 0x3ff)],
                0xc000..=0xffff => mem.rom[usize::from(address & 0x3fff)],
                0x4400..=0x440f => self.via_read(address),
                _ => 0,
            },
        }
    }

    fn write(&mut self, mem: &mut Mem<'_>, address: u16, value: u8) {
        self.now = mem.pins.now();
        match self.model {
            Model::SuperSystem3 => match address {
                0x0000..=0x3fff => mem.ram[usize::from(address & 0x3ff)] = value,
                0x6000..=0x7fff => self.via_write(mem.pins, address, value),
                _ => {}
            },
            Model::SuperSystem4 => match address {
                0x0000..=0x03ff => mem.ram[usize::from(address & 0x3ff)] = value,
                0x4400..=0x440f => self.via_write(mem.pins, address, value),
                _ => {}
            },
        }
    }
}

impl Hardware for Io {
    fn next_event(&self) -> u64 {
        self.via.next_event()
    }

    fn advance(&mut self, _pins: &mut Pins, now: u64) {
        self.now = now;
        if let Output::B(data) = self.via.advance(now) {
            self.control(data);
        }
    }
}

/// A Super System III or IV, its time counted in its own cycles.
#[derive(Clone)]
pub struct Machine {
    model: Model,
    core: Core<Io>,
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
    /// The machine switched on, from its set's ROMs in order (`rom::load_set`).
    pub fn new(model: Model, set: &[u8]) -> Machine {
        let image: Box<[u8; 0x4000]> = model
            .image(set)
            .into_boxed_slice()
            .try_into()
            .unwrap_or_else(|_| Box::new([0xff; 0x4000]));
        let mut mem = Memory::new(Arc::<[u8; 0x4000]>::from(image), 0x400);
        if model == Model::SuperSystem3 {
            mem.map.ram(0x0000, 0x3fff, |a| usize::from(a & 0x3ff));
            mem.map.rom(0x8000, 0xffff, |a| usize::from(a & 0x3fff));
        } else {
            mem.map.ram(0x0000, 0x03ff, usize::from);
            mem.map.rom(0xc000, 0xffff, |a| usize::from(a & 0x3fff));
        }
        let io = Io {
            model,
            via: Via::default(),
            mux: 0,
            keys: [0; 4],
            diodes: if model == Model::SuperSystem3 {
                0x80
            } else {
                0
            },
            control: 0,
            lcd: 0,
            lcd_di: false,
            lcd_do: false,
            shift: 0,
            now: 0,
        };
        Machine {
            model,
            core: Core::new(Chip::Nmos, mem, io),
        }
    }

    pub fn model(&self) -> Model {
        self.model
    }

    /// The machine's time since it was switched on.
    pub fn seconds(&self) -> f64 {
        self.core.cycles() as f64 / CLOCK as f64
    }

    /// Runs the machine for `seconds` of its time; `stop` is looked at now and then.
    pub fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        m6502::run(&mut self.core, (seconds * CLOCK as f64) as u64, stop)
    }

    /// Presses a key for two thirds of `seconds`, then lets it go for the rest.
    pub fn press(&mut self, key: Key, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let (port, bit) = key.port_bit();
        self.core.io_mut().keys[port] |= bit;
        self.run(seconds * 2.0 / 3.0, stop)?;
        self.core.io_mut().keys[port] &= !bit;
        self.run(seconds / 3.0, stop)
    }

    /// The LCD's four digits, left to right, as 7-segment patterns (bit 0: segment a … bit 6:
    /// g).
    pub fn digits(&self) -> [u8; 4] {
        let io = self.core.io();
        let lcd = io.lcd;
        match self.model {
            Model::SuperSystem3 => [3, 2, 1, 0].map(|i| (lcd >> (8 * i)) as u8 & 0x7f),
            Model::SuperSystem4 => {
                // Its rows: the shift register's four bytes, then the 4015B's.
                let rows = [
                    lcd as u8,
                    (lcd >> 8) as u8,
                    (lcd >> 16) as u8,
                    (lcd >> 24) as u8,
                    io.shift,
                ];
                SS4_DIGITS.map(|segments| {
                    segments
                        .iter()
                        .enumerate()
                        .filter(|&(_, &(row, col))| rows[row] >> col & 1 != 0)
                        .fold(0, |d, (bit, _)| d | 1 << bit)
                })
            }
        }
    }

    /// Whether it is thinking: the Super System IV's LCD shows it (its row 3, segment 1).
    pub fn thinking(&self) -> bool {
        self.model == Model::SuperSystem4 && self.core.io().lcd >> 25 & 1 != 0
    }

    /// The machine's board in memory (from `$67`, a rank every 16 bytes; Ronco's interface):
    /// the piece on `square`, if one of `side`'s (1 pawn, 2 knight, 3 bishop, 4 rook, 5 queen,
    /// 6 king).
    pub fn piece_at(&self, square: Square, side: Color) -> Option<u8> {
        let at = 0x67 + 16 * usize::from(square.rank()) + usize::from(square.file());
        let piece = self.core.mem().ram[at & 0x3ff];
        let colour = if side == Color::White { 0x40 } else { 0x80 };
        (piece & 0xc0 == colour).then_some(piece & 7)
    }

    /// The level in the machine's memory: hours, minutes and seconds a move, in BCD (seconds at
    /// `$38` on the Super System III, `$37` on the IV, then minutes and hours).
    pub fn level_bcd(&self) -> [u8; 3] {
        let ram = &self.core.mem().ram;
        let at = if self.model == Model::SuperSystem3 {
            0x38
        } else {
            0x37
        };
        [ram[at + 2], ram[at + 1], ram[at]]
    }

    /// Sets the level: the clock key, Enter, then six digits (`HHMMSS` a move), Enter after
    /// each pair (Ronco's interface).
    pub fn set_level(&mut self, level: &str, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.press(Key::F6, FINGER, stop)?;
        self.run(0.5, stop)?;
        self.press(Key::Enter, FINGER, stop)?;
        self.run(0.5, stop)?;
        for (i, c) in level.bytes().enumerate() {
            self.press(Key::digit(c.wrapping_sub(b'0').min(9)), FINGER, stop)?;
            if i % 2 == 1 {
                self.press(Key::Enter, FINGER, stop)?;
            }
        }
        self.run(0.5, stop)
    }
}

/// The Super System IV's digits: each segment's (row, column) on its LCD (Ronco's interface).
const SS4_DIGITS: [[(usize, u8); 7]; 4] = [
    [(1, 2), (1, 1), (3, 0), (3, 2), (3, 3), (1, 3), (1, 4)],
    [(0, 6), (0, 5), (0, 4), (2, 6), (2, 7), (0, 7), (1, 0)],
    [(0, 0), (4, 4), (2, 3), (2, 4), (2, 5), (0, 1), (0, 2)],
    [(4, 3), (4, 7), (4, 2), (4, 1), (2, 2), (4, 6), (4, 5)],
];

// ---- The machine as an engine ----

use femtochess_engines::{Engine, Limits, SearchResult};
use shakmaty::{Chess, Color, Move, Position, Role};

use crate::follow::{Clocked, Follower, Hands, Shown, move_from_to, target};
use crate::keypad::{self, Keypad, square_shown};

/// How long a finger stays on a key.
const FINGER: f64 = 0.5;

impl Keypad for Machine {
    fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        Machine::run(self, seconds, stop)
    }

    fn seconds(&self) -> f64 {
        Machine::seconds(self)
    }

    /// The move the LCD shows (its two squares), unless it is thinking.
    fn shown_move(&mut self, position: &Chess) -> Option<Move> {
        if self.thinking() {
            return None;
        }
        let d = self.digits();
        let from = square_shown(d[0], d[1])?;
        let to = square_shown(d[2], d[3])?;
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
    /// The move typed: its two squares (a castling's king's), Enter; a promotion's piece key
    /// and Enter after it.
    fn play(&mut self, position: &Chess, m: Move, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let Some(from) = m.from() else {
            return Ok(());
        };
        for square in [from, target(position, m)] {
            self.press(Key::square(u8::from(square.file()) + 1), FINGER, stop)?;
            self.press(Key::square(u8::from(square.rank()) + 1), FINGER, stop)?;
        }
        self.press(Key::Enter, FINGER, stop)?;
        self.run(0.5, stop)?;
        if let Some(role) = m.promotion() {
            self.run(1.0, stop)?;
            let key = match role {
                Role::Rook => Key::D4,
                Role::Bishop => Key::E5,
                Role::Knight => Key::F6,
                _ => Key::C3,
            };
            self.press(key, 1.0, stop)?;
            self.press(Key::Enter, 1.0, stop)?;
        }
        Ok(())
    }

    fn go(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.press(Key::Enter, FINGER, stop)?;
        self.run(0.5, stop)
    }

    /// The move the LCD shows; its promotion's piece read on the machine's board in memory.
    fn answer_within(
        &mut self,
        position: &Chess,
        longest: f64,
        stop: &dyn Fn() -> bool,
    ) -> Option<Shown> {
        let Shown { m, at } = keypad::answer(self, position, longest, stop)?;
        if !m.is_promotion() {
            return Some(Shown { m, at });
        }
        // The piece on its board once it has made the move there.
        let mut piece = None;
        for _ in 0..12 {
            self.run(0.25, stop).ok()?;
            piece = self.piece_at(m.to(), position.turn());
            if piece.is_some() {
                break;
            }
        }
        let role = match piece {
            Some(4) => Role::Rook,
            Some(3) => Role::Bishop,
            Some(2) => Role::Knight,
            _ => Role::Queen,
        };
        move_from_to(position, m.from()?, m.to(), Some(role)).map(|m| Shown { m, at })
    }
}

/// The machine switched on, New Game pressed and set to `level`.
fn switched_on(fresh: &Machine, level: &str, stop: &dyn Fn() -> bool) -> Result<Machine, Halt> {
    let mut m = fresh.clone();
    m.run(2.5, stop)?;
    m.press(Key::NewGame, FINGER, stop)?;
    m.run(0.5, stop)?;
    if level != DEFAULT_LEVEL {
        m.set_level(level, stop)?;
    }
    Ok(m)
}

/// The level New Game leaves (ten seconds a move).
const DEFAULT_LEVEL: &str = "000010";

/// A level as six digits, `HHMMSS` a move: shorter ones padded with zeros.
pub fn parse_level(level: &str) -> Option<String> {
    let level = level.trim();
    (!level.is_empty() && level.len() <= 6 && level.bytes().all(|b| b.is_ascii_digit()))
        .then(|| format!("{level:0>6}"))
}

/// A Super System III or IV playing the side to move, kept in step with the game.
#[derive(Clone, Debug)]
pub struct SuperSystem {
    model: Model,
    fresh: Machine,
    level: String,
    follower: Follower<Machine>,
}

impl SuperSystem {
    /// The machine from its set's ROMs in order (`rom::load_set`), at `level` (six digits,
    /// `HHMMSS` a move; ten seconds if it is not one).
    pub fn new(model: Model, set: &[u8], level: &str) -> SuperSystem {
        SuperSystem {
            model,
            fresh: Machine::new(model, set),
            level: parse_level(level).unwrap_or_else(|| DEFAULT_LEVEL.to_string()),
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
        let (fresh, level) = (&self.fresh, self.level.as_str());
        self.follower.find(
            || switched_on(fresh, level, stop),
            position,
            history,
            longest,
            stop,
        )
    }
}

impl Engine for SuperSystem {
    fn name(&self) -> &str {
        self.model.name()
    }

    /// `Level`: six digits, `HHMMSS` a move.
    fn set_option(&mut self, name: &str, value: &str) {
        if self.follower.set_option(name, value) {
            return;
        }
        if !name.eq_ignore_ascii_case("level") {
            return;
        }
        if let Some(level) = parse_level(value)
            && level != self.level
        {
            self.level = level;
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
