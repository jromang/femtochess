//! MicroChess: Peter Jennings's program for the KIM-1 (1976), the first chess program sold for a
//! home computer. Its original 6502 binary (`microchess/microchess.h65`, MIT licence, Copyright
//! 1976 Peter Jennings, benlo.com) runs on an emulated KIM-1, exactly as on the real one: 1 KB of
//! program, its own board, its own search.
//!
//! The KIM-1 shows six hex digits and reads a hex keypad, through two routines of its monitor
//! ROM that the program calls: [`SCANDS`] and [`GETKEY`]. The emulation catches those calls: the
//! keys come from a queue, and the move is read where the display takes it.
//!
//! The program knows its men by slot (king, queen, two rooks, bishops and knights, eight pawns),
//! each holding a square in its own notation: two octal digits, the rank from the computer's
//! side, the file from the player's left. Before each move, [`MicroChess`] writes both sides'
//! slots as a player at the keypad would have them after the game: each move entered as the
//! manual says, castling and en passant as two moves, a promotion set by hand into a free slot
//! (the program has one queen a side). The board then always matches, whatever happened on the
//! real one (takebacks, a position set up).

use std::collections::VecDeque;
use std::sync::Arc;

use crate::cpu::bus65::{self, Io65, Mem, Memory};
use crate::cpu::m65::{Cpu, M6502};
use crate::follow::{FollowError, Halt, REAL_TIME, Speed, Time, Wall};
use femtochess_engines::{Engine, EngineError, Limits, SearchResult, StopFlag};
use shakmaty::{Board, CastlingSide, Chess, Color, File, Move, Position, Rank, Role, Square};

/// The program's name, for the screens and the PGN.
pub const NAME: &str = "MicroChess 1976";

/// The original binary, as hex lines: an address, then up to 16 bytes.
const PROGRAM: &str = include_str!("microchess/microchess.h65");

/// The KIM-1 monitor's display routine: shows the bytes at `$FB`, `$FA` and `$F9`.
const SCANDS: u16 = 0x1F1F;
/// The KIM-1 monitor's keypad routine: the key pressed in A, [`NO_KEY`] when none.
const GETKEY: u16 = 0x1F6A;
const NO_KEY: u8 = 0x15;
/// The keys of the manual: C clears the board (the computer plays White), E exchanges the sides,
/// F registers a move entered as four octal digits, PC ("play chess") makes the program move.
pub const KEY_C: u8 = 0x0C;
pub const KEY_E: u8 = 0x0E;
pub const KEY_F: u8 = 0x0F;
pub const KEY_PC: u8 = 0x14;

/// The computer's sixteen men's squares, then the player's.
const COMPUTER: u16 = 0x50;
const PLAYER: u16 = 0x60;
/// A man taken off the board.
const CAPTURED: u8 = 0xCC;
/// Where the program is in its opening book (`$FF` at the start, as the C key leaves it; a
/// positive value once out of book). The book is read downwards from `$DB`.
const OMOVE: u16 = 0xDC;
/// What the display shows after the C key, and after C then E.
const AFTER_C: u8 = 0xCC;
const AFTER_E: u8 = 0xEE;
/// The move found, as the display shows it: the man's slot, the from and to squares.
const DIS1: u16 = 0xFB;
const DIS2: u16 = 0xFA;
const DIS3: u16 = 0xF9;

/// Cycles between two looks at the stop flag.
const CHECK_EVERY: u64 = 100_000;
/// The KIM-1's clock (Hz): its time is its cycles.
pub const CLOCK: u64 = 1_000_000;
/// A move that takes longer than this is a program gone astray (the Normal level takes about a
/// hundred million cycles).
const MAX_INSTRUCTIONS: u64 = 2_000_000_000;

/// The levels of the manual, set in the program's code.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Level {
    /// About 3 s a move on the KIM-1.
    SuperBlitz,
    /// About 10 s.
    Blitz,
    /// About 100 s: the program as loaded.
    #[default]
    Normal,
}

impl Level {
    /// The bytes at `$02F2` and `$018B`.
    fn patch(self) -> (u8, u8) {
        match self {
            Level::SuperBlitz => (0x00, 0xFF),
            Level::Blitz => (0x00, 0xFB),
            Level::Normal => (0x08, 0xFB),
        }
    }
}

/// The KIM-1 as the program sees it: 64 KB of RAM, and the monitor's two routines caught as the
/// program calls them. Their page goes through here: the opcode fetched at either ends the slice
/// as a NOP, which [`Kim1::run`] takes back, to catch the call before it runs as the KIM-1's
/// loop always did; any other access is the RAM's.
#[derive(Default)]
struct Monitor {
    /// The routine called, and the cycle its NOP started at.
    called: Option<(u16, u64)>,
}

/// The opcode a call to the monitor reads.
const NOP: u8 = 0xEA;

impl Io65 for Monitor {
    fn read(&mut self, mem: &mut Mem<'_>, address: u16) -> u8 {
        if address == SCANDS || address == GETKEY {
            self.called = Some((address, mem.pins.now()));
            mem.pins.set_deadline(0);
            return NOP;
        }
        mem.ram[usize::from(address)]
    }

    fn write(&mut self, mem: &mut Mem<'_>, address: u16, value: u8) {
        mem.ram[usize::from(address)] = value;
    }
}

/// A KIM-1 running MicroChess, its keypad fed from a queue.
pub struct Kim1 {
    cpu: Cpu<M6502>,
    /// The KIM-1's 64 KB, all RAM for the program's needs.
    mem: Memory,
    keys: VecDeque<u8>,
}

impl std::fmt::Debug for Kim1 {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Kim1")
            .field("pc", &self.cpu.pc)
            .finish_non_exhaustive()
    }
}

impl Default for Kim1 {
    fn default() -> Self {
        Kim1::new()
    }
}

impl Kim1 {
    /// The program loaded, started at `$0000` and waiting for its first key.
    pub fn new() -> Kim1 {
        let mut mem = Memory::new(Arc::from(Vec::new()), 0x1_0000);
        mem.map.ram(0x0000, 0xffff, usize::from);
        // The monitor's routines' page: through the I/O.
        mem.map.io(SCANDS & 0xff00, SCANDS | 0x00ff);
        for line in PROGRAM.lines() {
            let mut fields = line.split_whitespace();
            let Some(address) = fields.next().and_then(|a| u16::from_str_radix(a, 16).ok()) else {
                continue;
            };
            for (i, byte) in fields
                .filter_map(|b| u8::from_str_radix(b, 16).ok())
                .enumerate()
            {
                mem.ram[address as usize + i] = byte;
            }
        }
        // No reset: the program starts at $0000, the registers clear, I set.
        let mut cpu = Cpu::new();
        cpu.x = 0;
        cpu.set_p(0x24);
        cpu.pc = 0x0000;
        cpu.s = 0xFF;
        let mut kim = Kim1 {
            cpu,
            mem,
            keys: VecDeque::new(),
        };
        // A program that does not come to its first key does not come to the next either.
        let _ = kim.run(&StopFlag::new());
        kim
    }

    pub fn peek(&mut self, address: u16) -> u8 {
        self.mem.ram[usize::from(address)]
    }

    pub fn poke(&mut self, address: u16, value: u8) {
        self.mem.ram[usize::from(address)] = value;
    }

    /// Presses keys: each one, then none, as a finger on the keypad (the program acts on a key
    /// that differs from the last one read).
    pub fn press(&mut self, keys: &[u8]) {
        for &key in keys {
            self.keys.push_back(key);
            self.keys.push_back(NO_KEY);
        }
    }

    /// The 6502 cycles run so far.
    pub fn cycles(&self) -> u64 {
        self.cpu.cycles()
    }

    /// The display's six digits, as three bytes: `$FB`, `$FA`, `$F9`.
    pub fn display(&mut self) -> [u8; 3] {
        [self.peek(DIS1), self.peek(DIS2), self.peek(DIS3)]
    }

    /// Runs until the program waits for a key that has not been pressed.
    pub fn run(&mut self, stop: &StopFlag) -> Result<(), FollowError> {
        let mut count = 0u64;
        loop {
            match self.cpu.pc {
                SCANDS => self.rts(),
                GETKEY => match self.keys.pop_front() {
                    Some(key) => {
                        self.cpu.a = key;
                        self.rts();
                    }
                    None => return Ok(()),
                },
                _ => {
                    // Up to a call to the monitor (no interrupts on this KIM-1): the call's NOP
                    // taken back, its time and its count with it.
                    let mut monitor = Monitor::default();
                    let before = self.mem.pins.instructions;
                    self.mem.pins.deadline = self.cpu.cycles() + CHECK_EVERY;
                    let running = bus65::run(&mut self.cpu, &mut self.mem.bus(&mut monitor));
                    if let Some((routine, at)) = monitor.called {
                        self.cpu.pc = routine;
                        // `idle` adds modulo 2^64: back to the cycle the NOP started at.
                        self.cpu.idle(at.wrapping_sub(self.cpu.cycles()));
                        self.mem.pins.instructions -= 1;
                    }
                    if !running {
                        return Err(Halt::Crashed.into());
                    }
                    count += self.mem.pins.instructions - before;
                    if stop.is_stopped() {
                        return Err(Halt::Stopped.into());
                    }
                    if count >= MAX_INSTRUCTIONS {
                        return Err(FollowError::Silent);
                    }
                }
            }
        }
    }

    /// Returns from a monitor routine: pulls the return address the JSR left.
    fn rts(&mut self) {
        let sp = self.cpu.s;
        let low = self.peek(0x0100 | u16::from(sp.wrapping_add(1)));
        let high = self.peek(0x0100 | u16::from(sp.wrapping_add(2)));
        self.cpu.s = sp.wrapping_add(2);
        self.cpu.pc = u16::from_le_bytes([low, high]).wrapping_add(1);
    }
}

/// A square in the program's notation: the rank from the computer's side, the file from the
/// player's left, one octal digit each.
pub fn to_micro(square: Square, computer: Color) -> u8 {
    let (file, rank) = (u8::from(square.file()), u8::from(square.rank()));
    match computer {
        Color::White => (rank << 4) | (7 - file),
        Color::Black => ((7 - rank) << 4) | file,
    }
}

pub fn from_micro(micro: u8, computer: Color) -> Option<Square> {
    if micro & 0x88 != 0 {
        return None;
    }
    let (rank, file) = (micro >> 4, micro & 7);
    let (file, rank) = match computer {
        Color::White => (7 - file, rank),
        Color::Black => (file, 7 - rank),
    };
    Some(Square::from_coords(
        File::new(u32::from(file)),
        Rank::new(u32::from(rank)),
    ))
}

/// One side's sixteen slots: king, queen, rooks, bishops, knights, pawns.
type Men = [Option<Square>; 16];

/// The slots a role may take, in the program's order.
fn slots_of(role: Role) -> std::ops::Range<usize> {
    match role {
        Role::King => 0..1,
        Role::Queen => 1..2,
        Role::Rook => 2..4,
        Role::Bishop => 4..6,
        Role::Knight => 6..8,
        Role::Pawn => 8..16,
    }
}

/// The men of the starting position, slot by slot, as the program's C key sets them.
fn initial_men(color: Color) -> Men {
    let back = color.backrank();
    let pawns = color.fold_wb(Rank::Second, Rank::Seventh);
    let at = |file: File, rank: Rank| Some(Square::from_coords(file, rank));
    let mut men = [None; 16];
    let pieces = [
        File::E,
        File::D,
        File::H,
        File::A,
        File::F,
        File::C,
        File::G,
        File::B,
    ];
    for (slot, file) in pieces.into_iter().enumerate() {
        men[slot] = at(file, back);
    }
    let pawn_files = [
        File::H,
        File::A,
        File::G,
        File::B,
        File::F,
        File::C,
        File::D,
        File::E,
    ];
    for (i, file) in pawn_files.into_iter().enumerate() {
        men[8 + i] = at(file, pawns);
    }
    men
}

/// The men of a position the program did not start from: each piece in the first free slot of
/// its kind, an extra queen in a free rook, bishop or knight slot.
fn men_of(board: &Board, color: Color) -> Men {
    let mut men = [None; 16];
    for role in [
        Role::King,
        Role::Queen,
        Role::Rook,
        Role::Bishop,
        Role::Knight,
        Role::Pawn,
    ] {
        for square in board.by_role(role) & board.by_color(color) {
            let free = slots_of(role)
                .chain(if role == Role::Queen { 2..8 } else { 0..0 })
                .find(|&slot| men[slot].is_none());
            if let Some(slot) = free {
                men[slot] = Some(square);
            }
        }
    }
    men
}

fn slot_at(men: &Men, square: Square) -> Option<usize> {
    men.iter().position(|&m| m == Some(square))
}

/// A free slot for a promoted pawn, as the manual says: the queen's if she is gone, else a rook,
/// bishop or knight slot, the chosen piece's first.
fn promotion_slot(men: &Men, role: Role) -> Option<usize> {
    slots_of(role).chain(1..8).find(|&slot| men[slot].is_none())
}

/// Plays `m` on both sides' slots, as entered at the keypad.
fn play(men: &mut [Men; 2], position: &Chess, m: Move) {
    let us = position.turn().fold_wb(0, 1);
    let them = 1 - us;
    let shift = |men: &mut Men, from: Square, to: Square| {
        if let Some(slot) = slot_at(men, from) {
            men[slot] = Some(to);
        }
    };
    match m {
        Move::Normal {
            from,
            to,
            capture,
            promotion,
            ..
        } => {
            if capture.is_some()
                && let Some(slot) = slot_at(&men[them], to)
            {
                men[them][slot] = None;
            }
            shift(&mut men[us], from, to);
            if let Some(role) = promotion
                && let Some(pawn) = slot_at(&men[us], to)
                && let Some(slot) = promotion_slot(&men[us], role)
            {
                men[us][pawn] = None;
                men[us][slot] = Some(to);
            }
        }
        Move::EnPassant { from, to } => {
            let taken = Square::from_coords(to.file(), from.rank());
            if let Some(slot) = slot_at(&men[them], taken) {
                men[them][slot] = None;
            }
            shift(&mut men[us], from, to);
        }
        Move::Castle { king, rook } => {
            let side = CastlingSide::from_queen_side(rook < king);
            let color = position.turn();
            shift(
                &mut men[us],
                king,
                Square::from_coords(side.king_to_file(), color.backrank()),
            );
            shift(
                &mut men[us],
                rook,
                Square::from_coords(side.rook_to_file(), color.backrank()),
            );
        }
        Move::Put { .. } => {}
    }
}

/// The move from one position of the game to the next.
fn move_between(before: &Chess, after: &Chess) -> Option<Move> {
    before.legal_moves().into_iter().find(|&m| {
        let mut played = before.clone();
        played.play_unchecked(m);
        played.board() == after.board() && played.turn() == after.turn()
    })
}

/// Both sides' slots after the game `history` (the current position last): from the starting
/// position move by move, else from its first position.
fn men_after(history: &[Chess], position: &Chess) -> [Men; 2] {
    let positions: Vec<&Chess> = if history.last().is_some_and(|last| last == position) {
        history.iter().collect()
    } else {
        history.iter().chain([position]).collect()
    };
    let first = positions[0];
    let mut men = if *first == Chess::default() {
        [initial_men(Color::White), initial_men(Color::Black)]
    } else {
        [
            men_of(first.board(), Color::White),
            men_of(first.board(), Color::Black),
        ]
    };
    for pair in positions.windows(2) {
        match move_between(pair[0], pair[1]) {
            Some(m) => play(&mut men, pair[0], m),
            // Not a game the moves explain: the position as it stands.
            None => {
                men = [
                    men_of(pair[1].board(), Color::White),
                    men_of(pair[1].board(), Color::Black),
                ];
            }
        }
    }
    men
}

/// MicroChess as an [`Engine`].
#[derive(Debug)]
pub struct MicroChess {
    kim: Kim1,
    level: Level,
    /// Its thinking in real time, or as fast as the host allows ([`REAL_TIME`]); live is real
    /// time: on the player's turn the KIM-1 only waits for a key.
    speed: Speed,
    time: Arc<dyn Time>,
    /// Why the last search gave no move, when the machine failed.
    failed: Option<FollowError>,
}

impl Default for MicroChess {
    fn default() -> Self {
        MicroChess::new(Level::default())
    }
}

impl MicroChess {
    pub fn new(level: Level) -> MicroChess {
        MicroChess {
            kim: Kim1::new(),
            level,
            speed: Speed::Fast,
            time: Arc::new(Wall::default()),
            failed: None,
        }
    }

    /// The wall clock its thinking keeps in step with (the host's by default; a test's).
    pub fn set_time(&mut self, time: Arc<dyn Time>) {
        self.time = time;
    }

    /// The move the program makes in `position` after the game `history`, or `None` if it
    /// resigns (`FF FF FF`) or proposes a move the rules forbid.
    pub fn find(
        &mut self,
        position: &Chess,
        history: &[Chess],
        stop: &StopFlag,
    ) -> Result<Option<Move>, FollowError> {
        let computer = position.turn();
        let men = men_after(history, position);
        let (here, there) = (computer.fold_wb(0, 1), computer.fold_wb(1, 0));
        for (base, side) in [(COMPUTER, &men[here]), (PLAYER, &men[there])] {
            for (slot, square) in side.iter().enumerate() {
                let value = square.map_or(CAPTURED, |sq| to_micro(sq, computer));
                self.kim.poke(base + slot as u16, value);
            }
        }
        let (book, last_to) = self.book_state(history, position, computer);
        self.kim.poke(OMOVE, book);
        self.kim.poke(DIS3, last_to);
        let (strategy, depth) = self.level.patch();
        self.kim.poke(0x02F2, strategy);
        self.kim.poke(0x018B, depth);
        self.kim.press(&[KEY_PC]);
        self.kim.run(stop)?;
        let [slot, from, to] = self.kim.display();
        if [slot, from, to] == [0xFF; 3] {
            return Ok(None);
        }
        let squares = from_micro(from, computer).zip(from_micro(to, computer));
        let Some((from, to)) = squares else {
            return Ok(None);
        };
        let ours = &men[here];
        let found = position
            .legal_moves()
            .into_iter()
            .filter(|m| {
                let target = match *m {
                    Move::Castle { king, rook } => {
                        let side = CastlingSide::from_queen_side(rook < king);
                        Square::from_coords(side.king_to_file(), computer.backrank())
                    }
                    _ => m.to(),
                };
                m.from() == Some(from) && target == to
            })
            // A pawn on the last rank: the piece a free slot can hold, as a player would set it.
            .min_by_key(|m| match m.promotion() {
                None => 0,
                Some(role) => match promotion_slot(ours, role) {
                    Some(slot) if slots_of(role).contains(&slot) => role_rank(role),
                    _ => 10 + role_rank(role),
                },
            });
        Ok(found)
    }
}

impl MicroChess {
    /// Where the program would be in its book after the game, and the last square entered (the
    /// book follows the player's moves by their arrival squares): the program's own logic
    /// (`GO`, at `$03A2`) run along the game. A move the program would not have played itself
    /// takes it out of book, as when a player moves its men by hand.
    fn book_state(&mut self, history: &[Chess], position: &Chess, computer: Color) -> (u8, u8) {
        let positions: Vec<&Chess> = if history.last().is_some_and(|last| last == position) {
            history.iter().collect()
        } else {
            history.iter().chain([position]).collect()
        };
        if *positions[0] != Chess::default() {
            return (0x00, 0x00);
        }
        let mut omove: u8 = 0xFF;
        let mut last_to = if computer == Color::White {
            AFTER_C
        } else {
            AFTER_E
        };
        for pair in positions.windows(2) {
            let Some(m) = move_between(pair[0], pair[1]) else {
                return (0x00, last_to);
            };
            let to = match m {
                // Castling enters the king's move, then the rook's.
                Move::Castle { king, rook } => {
                    let side = CastlingSide::from_queen_side(rook < king);
                    let back = pair[0].turn().backrank();
                    if pair[0].turn() == computer {
                        Square::from_coords(side.king_to_file(), back)
                    } else {
                        Square::from_coords(side.rook_to_file(), back)
                    }
                }
                _ => m.to(),
            };
            let to = to_micro(to, computer);
            if pair[0].turn() == computer && omove & 0x80 != 0 {
                let at = |x: u8| 0xDCu8.wrapping_add(x);
                let mut x = omove;
                if last_to == self.kim.peek(u16::from(at(x))) {
                    x = x.wrapping_sub(1);
                    let piece = self.kim.peek(u16::from(at(x)));
                    x = x.wrapping_sub(1);
                    let book_to = self.kim.peek(u16::from(at(x)));
                    x = x.wrapping_sub(1);
                    omove = if x == 0 { book_to } else { x };
                    // The book's move, or the player moved the program's men another way.
                    let men = men_after(&positions_until(&positions, pair[0]), pair[0]);
                    let ours = &men[computer.fold_wb(0, 1)];
                    let from = ours.get(piece as usize).copied().flatten();
                    if from != m.from() || book_to != to {
                        omove = 0x00;
                    }
                } else {
                    omove = last_to;
                }
            }
            last_to = to;
        }
        (omove, last_to)
    }
}

/// The game's positions up to `position`, included.
fn positions_until(positions: &[&Chess], position: &Chess) -> Vec<Chess> {
    let end = positions
        .iter()
        .position(|p| std::ptr::eq(*p, position))
        .map_or(positions.len(), |i| i + 1);
    positions[..end].iter().map(|p| (*p).clone()).collect()
}

/// The promotion preferred when several are possible.
fn role_rank(role: Role) -> u8 {
    match role {
        Role::Queen => 1,
        Role::Rook => 2,
        Role::Bishop => 3,
        _ => 4,
    }
}

impl Engine for MicroChess {
    fn name(&self) -> &str {
        NAME
    }

    /// `Level`: `super blitz`, `blitz` or `normal` (1 to 3); `RealTime`: `off`, `real` or
    /// `live` ([`Speed`]).
    fn set_option(&mut self, name: &str, value: &str) {
        if name.eq_ignore_ascii_case(REAL_TIME) {
            if let Some(speed) = Speed::parse(value) {
                self.speed = speed;
            }
            return;
        }
        if name.eq_ignore_ascii_case("level") {
            self.level = match value.to_ascii_lowercase().as_str() {
                "super blitz" | "superblitz" | "1" => Level::SuperBlitz,
                "blitz" | "2" => Level::Blitz,
                _ => Level::Normal,
            };
        }
    }

    fn failure(&self) -> Option<EngineError> {
        self.failed.map(EngineError::no_search)
    }

    /// In real time, its move given when the KIM-1 at 1 MHz would have shown it.
    fn go(&mut self, position: &Chess, history: &[Chess], limits: &Limits) -> Option<SearchResult> {
        let begun = self.time.now();
        let cycles = self.kim.cycles();
        #[cfg(feature = "board-bench")]
        let started = crate::follow::start_time();
        let found = self.find(position, history, &limits.stop);
        self.failed = found.as_ref().err().copied().filter(|e| e.is_failure());
        let best = found.unwrap_or_default()?;
        let thought = self.kim.cycles().saturating_sub(cycles) as f64 / CLOCK as f64;
        #[cfg(feature = "board-bench")]
        crate::follow::report_time("search", started, thought);
        if self.speed != Speed::Fast
            && !self
                .time
                .wait_until(begun + thought, &|| limits.stop.is_stopped())
        {
            return None;
        }
        Some(SearchResult {
            best,
            ponder: None,
            score: None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use shakmaty::uci::UciMove;

    #[test]
    fn notation_follows_the_manual() {
        // The computer playing White: its king on 03, the player's on 73.
        assert_eq!(to_micro(Square::E1, Color::White), 0x03);
        assert_eq!(to_micro(Square::E8, Color::White), 0x73);
        assert_eq!(to_micro(Square::E2, Color::White), 0x13);
        // Playing Black: the board seen from Black's side.
        assert_eq!(to_micro(Square::E8, Color::Black), 0x04);
        assert_eq!(to_micro(Square::D8, Color::Black), 0x03);
        for sq in Square::ALL {
            for color in [Color::White, Color::Black] {
                assert_eq!(from_micro(to_micro(sq, color), color), Some(sq));
            }
        }
    }

    #[test]
    fn the_starting_men_are_the_programs() {
        // $0070 and $0080 of the binary: the computer's men and the player's after C.
        let mut kim = Kim1::new();
        let white = initial_men(Color::White);
        let black = initial_men(Color::Black);
        for slot in 0..16 {
            let computer = kim.peek(0x70 + slot as u16);
            let player = kim.peek(0x80 + slot as u16);
            assert_eq!(
                white[slot].map(|sq| to_micro(sq, Color::White)),
                Some(computer)
            );
            assert_eq!(
                black[slot].map(|sq| to_micro(sq, Color::White)),
                Some(player)
            );
        }
    }

    /// In real time, the move given when the KIM-1 would have shown it: as long after the
    /// request as its cycles at 1 MHz.
    #[test]
    fn thinks_in_real_time() {
        let wall = Arc::new(crate::follow::tests::Fake::default());
        let mut micro = MicroChess::new(Level::SuperBlitz);
        micro.set_time(wall.clone());
        micro.set_option(REAL_TIME, "real");
        let mut position = Chess::default();
        let mut history = vec![position.clone()];
        for uci in ["e2e4", "a7a6", "d2d4", "h7h6"] {
            let m = UciMove::from_ascii(uci.as_bytes())
                .expect("UCI")
                .to_move(&position)
                .expect("legal");
            position.play_unchecked(m);
            history.push(position.clone());
        }
        let cycles = micro.kim.cycles();
        let found = micro.go(&position, &history, &Limits::default());
        assert!(found.is_some());
        let thought = (micro.kim.cycles() - cycles) as f64 / CLOCK as f64;
        assert!(thought > 1.0, "{thought}");
        assert_eq!(wall.now(), thought);
    }

    #[test]
    fn opens_with_the_kings_pawn_as_the_manual_shows() {
        let mut micro = MicroChess::new(Level::Normal);
        let start = Chess::default();
        let m = micro
            .find(&start, std::slice::from_ref(&start), &StopFlag::new())
            .expect("no failure")
            .expect("a move");
        assert_eq!(UciMove::from_standard(m).to_string(), "e2e4");
    }
}
