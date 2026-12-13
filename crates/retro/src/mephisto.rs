//! Hegener + Glaser's Mephisto modular chess computers on a 65C02: Rebel 5.0 (1986), MM IV (1987)
//! and MM V (1990), Ed Schröder's programs. The hardware follows MAME's driver
//! (`src/mame/hegenerglaser/mm2.cpp`, `mboard.cpp`, `mdisplay1.cpp`; BSD-3-Clause, copyright
//! Dirk Verwiebe, Cowering, Sandro Ronco, hap):
//!
//! - an R65C02 at 4.9152 MHz, 8 KB of RAM, the program's 32 KB ROM at `$8000`;
//! - a 600 Hz tick: an IRQ on the Rebel 5.0, acknowledged by writing to the LCD; an NMI on MM IV
//!   and MM V;
//! - the sensor board: the program selects ranks (a low bit each) and reads a low bit for each
//!   occupied square; it lights the board's LEDs through the same selection and an LED byte;
//! - two banks of eight keys read one at a time, the bank chosen by the output latch's bit 7,
//!   which also drives the LCD's common;
//! - a 4-digit LCD fed through a 32-bit shift register.
//!
//! The ROMs are the user's own (`engines/retro/` on the card), never in this repository.

use std::sync::Arc;

use mos6502::cpu::CPU;
use mos6502::instruction::Mos65C02;
use mos6502::memory::Bus;
use shakmaty::{Bitboard, File, Rank, Square};

/// The CPU: a Rockwell R65C02 (BBR/BBS/RMB/SMB, no WAI/STP).
type R65C02 = Mos65C02<true, false>;

/// The crystal: 4.9152 MHz.
pub const CLOCK: u64 = 4_915_200;
/// Cycles between two ticks of the 600 Hz time base.
const TICK: u64 = 0x2000;

/// The machines of this family.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Model {
    Rebel5,
    Mm4,
    Mm5,
}

impl Model {
    /// The name in MAME and on the card (`rebel5.zip`…), and the program's ROM: its file in
    /// MAME's set and its CRC-32 ([`crate::rom::KNOWN`]).
    pub fn rom(self) -> (&'static str, &'static str, u32) {
        let set = match self {
            Model::Rebel5 => "rebel5",
            Model::Mm4 => "mm4",
            Model::Mm5 => "mm5",
        };
        let known = crate::rom::KNOWN.iter().find(|k| k.set == set);
        known.map_or((set, "", 0), |k| (k.set, k.file, k.crc32))
    }

    /// The machine's name for the screens.
    pub fn name(self) -> &'static str {
        match self {
            Model::Rebel5 => "Rebel 5.0 1986",
            Model::Mm4 => "MM IV 1987",
            Model::Mm5 => "MM V 1990",
        }
    }
}

/// The keys, as MAME's `KEY.0` and `KEY.1` ports: (bank, bit).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Cl,
    Pos,
    Mem,
    Info,
    Lev,
    Ent,
    /// Right, White, 0.
    White,
    /// Left, Black, 9.
    Black,
    /// E, 5, Queen.
    E5,
    /// F, 6, King.
    F6,
    G7,
    /// A, 1, Pawn.
    A1,
    H8,
    /// B, 2, Knight.
    B2,
    /// C, 3, Bishop.
    C3,
    /// D, 4, Rook.
    D4,
}

impl Key {
    fn bank_bit(self) -> (usize, u8) {
        match self {
            Key::Cl => (0, 0x01),
            Key::Pos => (0, 0x02),
            Key::Mem => (0, 0x04),
            Key::Info => (0, 0x08),
            Key::Lev => (0, 0x10),
            Key::Ent => (0, 0x20),
            Key::White => (0, 0x40),
            Key::Black => (0, 0x80),
            Key::E5 => (1, 0x01),
            Key::F6 => (1, 0x02),
            Key::G7 => (1, 0x04),
            Key::A1 => (1, 0x08),
            Key::H8 => (1, 0x10),
            Key::B2 => (1, 0x20),
            Key::C3 => (1, 0x40),
            Key::D4 => (1, 0x80),
        }
    }

    /// The key of a digit, 0 to 9.
    pub fn digit(n: u8) -> Key {
        [
            Key::White,
            Key::A1,
            Key::B2,
            Key::C3,
            Key::D4,
            Key::E5,
            Key::F6,
            Key::G7,
            Key::H8,
            Key::Black,
        ][usize::from(n.min(9))]
    }
}

/// Everything the CPU sees: memory and the I/O chips.
#[derive(Clone)]
struct Io {
    model: Model,
    ram: [u8; 0x2000],
    rom: Arc<[u8]>,
    /// The 74HC259 output latch: status LEDs, buzzer, keypad bank and LCD common (bit 7).
    latch: u8,
    /// The board's rank selection (a low bit selects).
    mux: u8,
    /// The board LEDs' byte.
    leds: u8,
    /// The LCD's shift register.
    lcd: u32,
    /// The occupied squares, as the sensors see them.
    occupied: Bitboard,
    /// Keys held down, by bank.
    keys: [u8; 2],
    /// Board LEDs seen lit since the last look.
    lit: Bitboard,
    irq: bool,
    nmi: bool,
}

impl Io {
    /// The board's sensors for the selected ranks: a low bit per occupied square.
    fn sensors(&self) -> u8 {
        let mut data = 0xff;
        for rank in 0..8 {
            if self.mux & (1 << rank) == 0 {
                data &= !((self.occupied.0 >> (8 * rank)) as u8);
            }
        }
        data
    }

    /// A key read: the selected bank's key `bit` pulls bit 7 low.
    fn key(&self, offset: u16) -> u8 {
        let bank = usize::from(self.latch >> 7);
        if self.keys[bank] & (1 << (offset & 7)) != 0 {
            0x7f
        } else {
            0xff
        }
    }

    /// The board LEDs lit now: a selected rank (`mux`, as for the sensors) and a set bit of the
    /// LED byte for the file.
    fn note_leds(&mut self) {
        for rank in 0..8u32 {
            if self.mux & (1 << rank) == 0 {
                for file in 0..8u32 {
                    if self.leds & (1 << file) != 0 {
                        self.lit
                            .add(Square::from_coords(File::new(file), Rank::new(rank)));
                    }
                }
            }
        }
    }

    fn rom(&self, address: u16) -> u8 {
        self.rom
            .get(usize::from(address.wrapping_sub(0x8000)))
            .copied()
            .unwrap_or(0xff)
    }
}

impl Bus for Io {
    fn get_byte(&mut self, address: u16) -> u8 {
        match (self.model, address) {
            (_, 0x0000..=0x1fff) => self.ram[usize::from(address)],
            (_, 0x8000..=0xffff) => self.rom(address),
            (Model::Rebel5, 0x3000..=0x3007) => self.key(address),
            (Model::Rebel5, 0x4000) => self.sensors(),
            (Model::Mm4 | Model::Mm5, 0x2c00..=0x2fff) => self.key(address),
            (Model::Mm4 | Model::Mm5, 0x3000..=0x33ff) => self.sensors(),
            _ => 0xff,
        }
    }

    fn set_byte(&mut self, address: u16, value: u8) {
        match (self.model, address) {
            (_, 0x0000..=0x1fff) => self.ram[usize::from(address)] = value,
            (Model::Rebel5, 0x2000..=0x2007) | (Model::Mm4 | Model::Mm5, 0x3400..=0x37ff) => {
                let bit = 1 << (address & 7);
                if value & 0x80 != 0 {
                    self.latch |= bit;
                } else {
                    self.latch &= !bit;
                }
            }
            (Model::Rebel5, 0x5000) => {
                self.lcd = (self.lcd >> 8) | (u32::from(value) << 24);
                self.irq = false;
            }
            (Model::Rebel5, 0x6000) | (Model::Mm4 | Model::Mm5, 0x2400..=0x27ff) => {
                self.leds = value;
                self.note_leds();
            }
            (Model::Rebel5, 0x7000) | (Model::Mm4 | Model::Mm5, 0x2800..=0x2bff) => {
                self.mux = value;
                self.note_leds();
            }
            (Model::Mm4 | Model::Mm5, 0x2000..=0x23ff) => {
                self.lcd = (self.lcd >> 8) | (u32::from(value) << 24);
            }
            _ => {}
        }
    }

    fn nmi_pending(&mut self) -> bool {
        std::mem::take(&mut self.nmi)
    }

    fn irq_pending(&mut self) -> bool {
        self.irq
    }
}

/// A Mephisto modular chess computer, its time counted in its own cycles.
#[derive(Clone)]
pub struct Machine {
    cpu: CPU<Io, R65C02>,
    next_tick: u64,
}

impl std::fmt::Debug for Machine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Machine")
            .field("model", &self.cpu.memory.model)
            .field("seconds", &self.seconds())
            .finish_non_exhaustive()
    }
}

/// Why a run stopped early.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Halt {
    Stopped,
    /// The CPU met an instruction it cannot run.
    Crashed,
}

impl Machine {
    /// The machine switched on, its pieces in the starting position (`rom`: the program's
    /// 32 KB).
    pub fn new(model: Model, rom: &[u8]) -> Machine {
        let io = Io {
            model,
            ram: [0; 0x2000],
            rom: Arc::from(rom),
            latch: 0,
            mux: 0xff,
            leds: 0,
            lcd: 0,
            occupied: Bitboard::from_rank(Rank::First)
                | Bitboard::from_rank(Rank::Second)
                | Bitboard::from_rank(Rank::Seventh)
                | Bitboard::from_rank(Rank::Eighth),
            keys: [0; 2],
            lit: Bitboard::EMPTY,
            irq: false,
            nmi: false,
        };
        let mut cpu = CPU::new(io, R65C02::default());
        cpu.reset();
        Machine {
            cpu,
            next_tick: TICK,
        }
    }

    /// The machine's time since it was switched on.
    pub fn seconds(&self) -> f64 {
        self.cpu.cycles as f64 / CLOCK as f64
    }

    /// Runs the machine for `seconds` of its time; `stop` is looked at now and then.
    pub fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let end = self.cpu.cycles + (seconds * CLOCK as f64) as u64;
        let mut count = 0u32;
        while self.cpu.cycles < end {
            if self.cpu.cycles >= self.next_tick {
                self.next_tick += TICK;
                match self.cpu.memory.model {
                    Model::Rebel5 => self.cpu.memory.irq = true,
                    Model::Mm4 | Model::Mm5 => self.cpu.memory.nmi = true,
                }
            }
            if !self.cpu.single_step() {
                return Err(Halt::Crashed);
            }
            count = count.wrapping_add(1);
            if count.is_multiple_of(50_000) && stop() {
                return Err(Halt::Stopped);
            }
        }
        Ok(())
    }

    /// Presses a key for two thirds of `seconds`, then lets it go for the rest.
    pub fn press(&mut self, key: Key, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let (bank, bit) = key.bank_bit();
        self.cpu.memory.keys[bank] |= bit;
        self.run(seconds * 2.0 / 3.0, stop)?;
        self.cpu.memory.keys[bank] &= !bit;
        self.run(seconds / 3.0, stop)
    }

    /// Lifts the piece on `square` (or puts one there), then waits `seconds`.
    pub fn set_square(
        &mut self,
        square: Square,
        occupied: bool,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        self.cpu.memory.occupied.set(square, occupied);
        self.run(seconds, stop)
    }

    /// The board LEDs seen lit since the last call.
    pub fn take_lit(&mut self) -> Bitboard {
        std::mem::take(&mut self.cpu.memory.lit)
    }

    /// The LCD's four digits, left to right, as 7-segment patterns (bit 0: segment a … bit 6:
    /// g, bit 7: the dot).
    pub fn display(&self) -> [u8; 4] {
        let io = &self.cpu.memory;
        let data = if io.latch & 0x80 != 0 {
            !io.lcd
        } else {
            io.lcd
        };
        [3, 2, 1, 0].map(|i| (data >> (i * 8)) as u8)
    }

    /// The display as text: 7-segment patterns read as letters and digits, `?` otherwise.
    pub fn display_text(&self) -> String {
        self.display()
            .iter()
            .map(|&d| segment_char(d & 0x7f))
            .collect()
    }

    /// The occupied squares, as the sensors see them.
    pub fn occupied(&self) -> Bitboard {
        self.cpu.memory.occupied
    }
}

/// A 7-segment pattern as a character.
fn segment_char(pattern: u8) -> char {
    match pattern {
        0x00 => ' ',
        0x3f => '0',
        0x06 => '1',
        0x5b => '2',
        0x4f => '3',
        0x66 => '4',
        0x6d => '5',
        0x7d => '6',
        0x07 => '7',
        0x7f => '8',
        0x6f => '9',
        0x77 => 'A',
        0x7c => 'b',
        0x39 => 'C',
        0x5e => 'd',
        0x79 => 'E',
        0x71 => 'F',
        0x3d => 'G',
        0x76 => 'H',
        0x38 => 'L',
        0x54 => 'n',
        0x5c => 'o',
        0x73 => 'P',
        0x6e => 'y',
        0x50 => 'r',
        0x31 => 'T',
        0x30 => 'I',
        0x40 => '-',
        _ => '?',
    }
}

// ---- The machine as an engine ----

use femtochess_engines::{Engine, Limits, SearchResult};
use shakmaty::{CastlingSide, Chess, Color, Move, Position, Role};

/// How long a hand stays on a square, a finger on a key (seconds of the machine's time), as
/// Sandro Ronco's `mame-chessengine` interfaces do it (BSD-3-Clause).
const HAND: f64 = 0.6;
const FINGER: f64 = 1.0;
/// How often the board is looked at while the machine thinks.
const LOOK: f64 = 0.25;
/// Two lit LEDs that stay this many looks are the machine's move.
const STEADY: u32 = 3;
/// A move that takes longer than this (machine time) is a machine gone astray.
const LONGEST: f64 = 4.0 * 3600.0;

/// A level as the machine's keys set it: `LEV`, then for MM IV and MM V `LEV` again for the
/// blitz levels, a digit, `ENT`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    /// Levels 0 to 9: 0 the quickest; the higher ones are for analysis.
    Normal(u8),
    /// MM IV and MM V's blitz levels, 1 to 8.
    Blitz(u8),
}

impl Default for Level {
    fn default() -> Self {
        Level::Normal(1)
    }
}

/// A machine playing the side to move, kept in step with the game: its state after each
/// position of the game, to go back to on a takeback.
#[derive(Clone, Debug)]
pub struct Mephisto {
    model: Model,
    fresh: Machine,
    level: Level,
    /// The game's positions so far, with the machine as it was at each (waiting for that
    /// side's move, or thinking about it).
    known: Vec<(Chess, Machine)>,
}

impl Mephisto {
    /// The machine from its program's ROM, at `level`.
    pub fn new(model: Model, rom: &[u8], level: Level) -> Mephisto {
        Mephisto {
            model,
            fresh: Machine::new(model, rom),
            level,
            known: Vec::new(),
        }
    }

    /// Switched on and set to the level, at the starting position.
    fn switched_on(&self, stop: &dyn Fn() -> bool) -> Result<Machine, Halt> {
        let mut m = self.fresh.clone();
        m.run(1.0, stop)?;
        m.press(Key::Lev, FINGER, stop)?;
        match self.level {
            Level::Normal(n) => m.press(Key::digit(n), FINGER, stop)?,
            Level::Blitz(n) => {
                m.press(Key::Lev, FINGER, stop)?;
                m.press(Key::digit(n), FINGER, stop)?;
            }
        }
        m.press(Key::Ent, FINGER, stop)?;
        Ok(m)
    }

    /// The machine's move in `position` after the game `history`, or `None` if it cannot follow
    /// the game (it did not start from the starting position, or its own move was replaced),
    /// or was stopped.
    pub fn find(
        &mut self,
        position: &Chess,
        history: &[Chess],
        stop: &dyn Fn() -> bool,
    ) -> Option<Move> {
        let positions: Vec<&Chess> = if history.last().is_some_and(|last| last == position) {
            history.iter().collect()
        } else {
            history.iter().chain([position]).collect()
        };
        if *positions[0] != Chess::default() {
            return None;
        }
        let ours = position.turn();
        // The longest stretch of the game the machine already knows.
        let same = self
            .known
            .iter()
            .zip(&positions)
            .take_while(|((known, _), p)| known == **p)
            .count();
        self.known.truncate(same);
        let mut machine = match self.known.last() {
            Some((_, m)) => m.clone(),
            None => {
                let m = self.switched_on(stop).ok()?;
                self.known.push((Chess::default(), m.clone()));
                m
            }
        };
        // The rest of the game on the board: the other side's moves by hand; a move of the
        // machine's side it did not choose cannot be given to it.
        for pair in positions[self.known.len() - 1..].windows(2) {
            let m = move_between(pair[0], pair[1])?;
            if pair[0].turn() == ours {
                return None;
            }
            play_on_board(&mut machine, pair[0], m, stop).ok()?;
            self.known.push((pair[1].clone(), machine.clone()));
        }
        // The machine plays White from the start when asked (ENT).
        if position.turn() == Color::White && *position == Chess::default() {
            machine.press(Key::Ent, FINGER, stop).ok()?;
        }
        let m = wait_for_move(&mut machine, position, stop)?;
        play_on_board(&mut machine, position, m, stop).ok()?;
        let mut after = position.clone();
        after.play_unchecked(m);
        self.known.push((after, machine));
        Some(m)
    }
}

/// The move from one position to the next.
fn move_between(before: &Chess, after: &Chess) -> Option<Move> {
    before.legal_moves().into_iter().find(|&m| {
        let mut played = before.clone();
        played.play_unchecked(m);
        played.board() == after.board() && played.turn() == after.turn()
    })
}

/// The squares a hand touches for a move, in order: `false` lifts, `true` puts.
fn touches(position: &Chess, m: Move) -> Vec<(Square, bool)> {
    match m {
        Move::Normal {
            from, to, capture, ..
        } => {
            let mut t = vec![(from, false)];
            if capture.is_some() {
                t.push((to, false));
            }
            t.push((to, true));
            t
        }
        Move::EnPassant { from, to } => vec![
            (from, false),
            (to, true),
            (Square::from_coords(to.file(), from.rank()), false),
        ],
        Move::Castle { king, rook } => {
            let side = CastlingSide::from_queen_side(rook < king);
            let back = position.turn().backrank();
            vec![
                (king, false),
                (Square::from_coords(side.king_to_file(), back), true),
                (rook, false),
                (Square::from_coords(side.rook_to_file(), back), true),
            ]
        }
        Move::Put { .. } => Vec::new(),
    }
}

/// Makes a move by hand on the machine's board; a promotion is told with the piece's key.
fn play_on_board(
    machine: &mut Machine,
    position: &Chess,
    m: Move,
    stop: &dyn Fn() -> bool,
) -> Result<(), Halt> {
    // A machine showing TIME or A1A1 wants CL first (Ronco's interface for MM IV).
    if matches!(machine.display_text().as_str(), "TI7E" | "A1A1") {
        machine.press(Key::Cl, FINGER, stop)?;
    }
    for (square, put) in touches(position, m) {
        machine.set_square(square, put, HAND, stop)?;
    }
    if let Some(role) = m.promotion() {
        let key = match role {
            Role::Rook => Key::D4,
            Role::Bishop => Key::C3,
            Role::Knight => Key::B2,
            _ => Key::E5,
        };
        machine.press(key, FINGER, stop)?;
        machine.press(Key::Ent, FINGER, stop)?;
    }
    Ok(())
}

/// Lets the machine think until two LEDs stay lit on a move of its side: a piece of its own and
/// a square it may go to.
fn wait_for_move(machine: &mut Machine, position: &Chess, stop: &dyn Fn() -> bool) -> Option<Move> {
    let start = machine.seconds();
    let mut steady = 0;
    let mut last = Bitboard::EMPTY;
    machine.take_lit();
    while machine.seconds() - start < LONGEST {
        machine.run(LOOK, stop).ok()?;
        let lit = machine.take_lit();
        if lit.count() == 2 && lit == last {
            steady += 1;
        } else {
            steady = 0;
        }
        last = lit;
        if steady >= STEADY
            && let Some(m) = move_of(position, lit)
        {
            return Some(m);
        }
    }
    None
}

/// The legal move two lit squares show: the piece of the side to move, and where it goes (a
/// castling shows the king's move; a pawn promotes to a queen).
fn move_of(position: &Chess, lit: Bitboard) -> Option<Move> {
    let ours = position.us();
    let from = (lit & ours).single_square()?;
    let to = (lit & !Bitboard::from_square(from)).single_square()?;
    position
        .legal_moves()
        .into_iter()
        .filter(|m| {
            let target = match *m {
                Move::Castle { king, rook } => Square::from_coords(
                    CastlingSide::from_queen_side(rook < king).king_to_file(),
                    position.turn().backrank(),
                ),
                _ => m.to(),
            };
            m.from() == Some(from) && target == to
        })
        .find(|m| matches!(m.promotion(), None | Some(Role::Queen)))
}

impl Engine for Mephisto {
    fn name(&self) -> &str {
        self.model.name()
    }

    fn set_option(&mut self, name: &str, value: &str) {
        if !name.eq_ignore_ascii_case("level") {
            return;
        }
        let value = value.trim().to_ascii_lowercase();
        let digit = |text: &str| text.trim().parse::<u8>().ok();
        let level = match (value.strip_prefix("bl"), value.strip_prefix("le")) {
            (Some(n), _) => digit(n).filter(|n| (1..=8).contains(n)).map(Level::Blitz),
            (_, Some(n)) => digit(n).filter(|&n| n <= 9).map(Level::Normal),
            _ => digit(&value).filter(|&n| n <= 9).map(Level::Normal),
        };
        if let Some(level) = level
            && level != self.level
        {
            self.level = level;
            self.known.clear();
        }
    }

    fn new_game(&mut self) {
        self.known.clear();
    }

    fn go(&mut self, position: &Chess, history: &[Chess], limits: &Limits) -> Option<SearchResult> {
        let stop = || limits.stop.is_stopped();
        let best = self.find(position, history, &stop)?;
        Some(SearchResult {
            best,
            ponder: None,
            score: None,
        })
    }
}
