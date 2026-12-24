//! Fidelity's Chess Challengers with a keypad on a Z80: the Chess Challenger "10" (1978), the
//! Voice Chess Challenger (1979) and its Advanced version (1980), the Chess Challenger "7"
//! (1979–1980), Ron Nelson's programs. The hardware follows MAME's drivers
//! (`src/mame/fidelity/cc10.cpp`, `cc7.cpp`, `vcc.cpp`, BSD-3-Clause, copyright Jonathan
//! Gevaryahu, Kevin Horton, Sandro Ronco, hap, thanks to Berger and Sean Riddle); the models
//! differ in their board ([`Model`]):
//!
//! - the "7": a Z80A at 3.58 MHz, 4 KB of ROM, 256 bytes of RAM at `$3000`, no interrupt; one
//!   I/O port selects a digit and a column of the keypad (bits 0 to 3) and writes a segment of
//!   an NE591 latch (the port's address bits 0 to 2, data bit 7); the keypad's rows read on bits
//!   0 to 3;
//! - the "10": a Z80A at 4 MHz, 4 KB of ROM, two 256-byte RAMs at `$3000` and `$5000` (its
//!   address decoding lets a careless program read ROM and RAM at once: the bytes ANDed, as on
//!   the bus), an 8255 whose port A writes the segments, port B selects the digits, port C's
//!   upper half the keypad's columns (inverted) and its lower half reads the rows (inverted);
//!   the RE key resets the CPU;
//! - the Voice Chess Challenger: the "10"'s ports at 4 MHz, 12 KB of ROM, 1 KB of RAM at
//!   `$4000` (filled with `$FF` at power-on), and an S14001A speech chip, left out (it never
//!   reports itself busy).
//!
//! The ROMs are the user's own (`engines/retro/cc10.zip`… on the card), never in this
//! repository.

use std::sync::Arc;
use std::time::Duration;

use shakmaty::{Chess, Move, Role, Square};

use crate::bus8::{Io80, Map, Memory, Pins80};
use crate::cpu::z80;
pub use crate::follow::Halt;
use crate::i8255::I8255;
use crate::keypad::{self, ENTER, FILES_LOW_G, KEY, Keypad, RANKS};
use crate::run80::{Lit, Memories, Sampler, Timebase};

/// The machines of these drivers, by their MAME set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Model {
    /// Chess Challenger "10" (model CCX, revision B), 1978.
    Cc10,
    /// Chess Challenger "10" (model CCX), its first program.
    Cc10a,
    /// Chess Challenger "7", 1980 (101-32016).
    Cc7,
    /// Chess Challenger "7", 1979 (revision B).
    Cc7a,
    /// Voice Chess Challenger, 1979 (101-32013).
    Vcc,
    /// Voice Chess Challenger, its first ROM.
    Vcca,
    /// Advanced Voice Chess Challenger, 1980.
    Avcc,
}

/// The boards of these machines.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Board {
    /// The "7": no I/O chip.
    Bcc,
    /// The "10": an 8255, two RAMs.
    Ccx,
    /// The Voice Chess Challenger: an 8255, 1 KB of RAM, speech.
    Vcc,
}

impl Model {
    pub const ALL: [Model; 7] = [
        Model::Cc10a,
        Model::Cc10,
        Model::Cc7a,
        Model::Cc7,
        Model::Vcca,
        Model::Vcc,
        Model::Avcc,
    ];

    /// The MAME set, the name on the card (`cc10.zip`…).
    pub fn set(self) -> &'static str {
        match self {
            Model::Cc10 => "cc10",
            Model::Cc10a => "cc10a",
            Model::Cc7 => "cc7",
            Model::Cc7a => "cc7a",
            Model::Vcc => "vcc",
            Model::Vcca => "vcca",
            Model::Avcc => "avcc",
        }
    }

    /// The machine's name for the screens.
    pub fn name(self) -> &'static str {
        match self {
            Model::Cc10 => "Chess Challenger 10 B 1978",
            Model::Cc10a => "Chess Challenger 10 A 1978",
            Model::Cc7 => "Chess Challenger 7 1980",
            Model::Cc7a => "Chess Challenger 7 1979",
            Model::Vcc => "Voice Chess Challenger 1979",
            Model::Vcca => "Voice Chess Challenger A 1979",
            Model::Avcc => "Advanced Voice Chess Challenger 1980",
        }
    }

    /// The model of a MAME set.
    pub fn of_set(set: &str) -> Option<Model> {
        Model::ALL.into_iter().find(|m| m.set() == set)
    }

    fn board(self) -> Board {
        match self {
            Model::Cc7 | Model::Cc7a => Board::Bcc,
            Model::Cc10 | Model::Cc10a => Board::Ccx,
            Model::Vcc | Model::Vcca | Model::Avcc => Board::Vcc,
        }
    }

    /// The CPU clock.
    pub fn clock(self) -> u32 {
        match self.board() {
            Board::Bcc => 3_579_545,
            _ => 4_000_000,
        }
    }

    /// The ROM from `$0000`, 16 KB, from the set's ROM (`rom::load_set`): its files in a row.
    pub fn image(self, set: &[u8]) -> Arc<[u8; 0x4000]> {
        crate::r65c02::image(&[(0, set)])
    }

    /// The highest level the machine takes.
    fn levels(self) -> u8 {
        match self.board() {
            Board::Bcc => 7,
            _ => 10,
        }
    }
}

/// The keys of the keypad.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    /// A square's file or rank: A1 (1) to H8 (8).
    Number(u8),
    /// EN: enters a move.
    Enter,
    /// CL: clears an entry, ends the level's choice.
    Clear,
    /// LV: the level.
    Level,
    /// DM: shows the machine's move (with PB, the machine plays the side to move).
    DisplayMove,
    /// PB: the problem mode.
    Problem,
    /// PV: verifies a square.
    Verify,
    /// CB (the "7"): the machine plays the side to move.
    ChangeBoard,
    /// RE (the "7"'s is a key; the others reset the CPU, [`Machine::reset`]).
    Reset,
    /// The speaker's switch (the "10" and the voice models).
    Speaker,
}

impl Key {
    /// The key's line (0 to 3) and bit on the machine's board.
    fn line_bit(self, board: Board) -> Option<(usize, u8)> {
        let number = |n: u8| {
            let n = n.clamp(1, 8) - 1;
            match board {
                // A1 B2 C3 D4 on bit 2 of lines 3 2 1 0, E5 F6 G7 H8 on bit 3.
                Board::Bcc => (usize::from(3 - (n & 3)), 0x04 << (n >> 2)),
                // A1 B2 C3 D4 on bit 2 of lines 0 1 2 3, E5 F6 G7 H8 on bit 3.
                _ => (usize::from(n & 3), 0x04 << (n >> 2)),
            }
        };
        Some(match (board, self) {
            (_, Key::Number(n)) => number(n),
            (Board::Bcc, Key::Enter) => (0, 0x01),
            (Board::Bcc, Key::Verify) => (0, 0x02),
            (Board::Bcc, Key::Clear) => (1, 0x01),
            (Board::Bcc, Key::Problem) => (1, 0x02),
            (Board::Bcc, Key::ChangeBoard) => (2, 0x01),
            (Board::Bcc, Key::DisplayMove) => (2, 0x02),
            (Board::Bcc, Key::Reset) => (3, 0x01),
            (Board::Bcc, Key::Level) => (3, 0x02),
            (Board::Bcc, Key::Speaker) => return None,
            (_, Key::Level) => (0, 0x02),
            (_, Key::Speaker) => (1, 0x01),
            (_, Key::DisplayMove) => (1, 0x02),
            (_, Key::Clear) => (2, 0x01),
            (_, Key::Problem) => (2, 0x02),
            (_, Key::Enter) => (3, 0x01),
            (_, Key::Verify) => (3, 0x02),
            (_, Key::ChangeBoard | Key::Reset) => return None,
        })
    }
}

/// The keypad and the display, as every board has them.
#[derive(Clone, Debug, Default)]
struct Panel {
    /// The keys held down, by line.
    keys: [u8; 4],
    /// The keypad's lines selected (a set bit each).
    mux: u8,
    /// The digits selected (bits 0 to 3) and their segments (bit 0 segment a … bit 6 g).
    digits: u8,
    segments: u8,
    display: Sampler,
}

impl Panel {
    /// The rows of the selected lines: a set bit per key held down.
    #[inline]
    fn rows(&self) -> u8 {
        let mut data = 0;
        for line in 0..4 {
            if self.mux & (1 << line) != 0 {
                data |= self.keys[line];
            }
        }
        data
    }

    fn sample(&mut self) {
        self.display.sample(
            u16::from(self.digits & 0x0f),
            u32::from(self.segments & 0x7f),
        );
    }
}

// ---- The "7" ----

/// The "7"'s board: the NE591 latch and the keypad.
#[derive(Clone)]
struct BccIo {
    panel: Panel,
}

impl BccIo {
    /// What serves each page, every 16 KB: the ROM at `$0000`, the RAM at `$3000` (256 bytes,
    /// mirrored to `$3FFF`).
    fn map() -> Map {
        let mut map = Map::new().window(0x0000..0x1000, 0);
        for base in (0..0x1_0000).step_by(0x4000) {
            map = map.rom(base..base + 0x1000, 0, u32::MAX).ram(
                base + 0x3000..base + 0x4000,
                0,
                0xff,
            );
        }
        map
    }
}

impl Io80 for BccIo {
    fn input(&mut self, _pins: &mut Pins80, _port: u16) -> u8 {
        self.panel.rows()
    }

    /// The port's address bits 0 to 2 and data bit 7 write a bit of the NE591; data bits 0 to
    /// 3 select a digit and a keypad line, 4 and 5 light the CHECK and LOSE LEDs.
    fn output(&mut self, _pins: &mut Pins80, port: u16, value: u8) {
        let bit = 1 << (port & 7);
        if value & 0x80 != 0 {
            self.panel.segments |= bit;
        } else {
            self.panel.segments &= !bit;
        }
        self.panel.digits = value & 0x0f;
        self.panel.mux = value & 0x0f;
    }

    fn sample(&mut self) {
        self.panel.sample();
    }
}

// ---- The "10" and the voice models ----

/// The board of the "10" and of the voice models: the 8255's ports.
#[derive(Clone)]
struct PpiIo<const VOICE: bool> {
    ppi: I8255,
    panel: Panel,
}

impl<const VOICE: bool> PpiIo<VOICE> {
    /// Port A: the segments (bits 6 to 0 are segments a to g).
    fn port_a(&mut self, data: u8) {
        self.panel.segments = data.reverse_bits() >> 1;
    }

    /// Port B: the digits (bits 2 to 5), the LEDs (bits 0 and 1).
    fn port_b(&mut self, data: u8) {
        self.panel.digits = data >> 2 & 0x0f;
    }

    /// Port C's upper half: the keypad's lines, inverted.
    fn port_c(&mut self, data: u8) {
        self.panel.mux = !data >> 4 & 0x0f;
    }

    fn update(&mut self, changed: u8) {
        if changed & 1 != 0 {
            self.port_a(self.ppi.pins(0));
        }
        if changed & 2 != 0 {
            self.port_b(self.ppi.pins(1));
        }
        if changed & 4 != 0 {
            self.port_c(self.ppi.pins(2));
        }
    }

    /// What serves each page. The voice models: the ROM at `$0000`, the RAM at `$4000`
    /// (mirrored to `$5FFF`). The "10" (A15 ignored): A12 low selects the ROM (mirrored every
    /// 4 KB), A13 and A14 its two RAMs (256 bytes each, the second at 256 in the RAM, each
    /// mirrored); where they answer together, the I/O reads them ANDed and writes both.
    fn map() -> Map {
        if VOICE {
            return Map::new()
                .window(0x0000..0x3000, 0)
                .ram(0x4000..0x6000, 0, 0x3ff);
        }
        let mut map = Map::new().window(0x0000..0x1000, 0);
        for base in [0, 0x8000] {
            map = map
                .rom(base..base + 0x1000, 0, 0xfff)
                .ram_read(base + 0x3000..base + 0x4000, 0, 0xff)
                .ram_read(base + 0x5000..base + 0x6000, 0x100, 0xff)
                .ram_write(base + 0x2000..base + 0x4000, 0, 0xff)
                .ram_write(base + 0x4000..base + 0x6000, 0x100, 0xff);
        }
        map
    }
}

impl<const VOICE: bool> Io80 for PpiIo<VOICE> {
    fn read(&mut self, memory: &mut Memory<'_>, _pins: &mut Pins80, address: u16) -> u8 {
        if VOICE {
            return 0xff;
        }
        // A12 low selects the ROM, A13 and A14 the two RAMs; together they conflict.
        let mut data = 0xff;
        if address & 0x1000 == 0 {
            data &= memory.rom()[usize::from(address & 0x0fff)];
        }
        if address & 0x2000 != 0 {
            data &= memory.ram[usize::from(address & 0xff)];
        }
        if address & 0x4000 != 0 {
            data &= memory.ram[0x100 | usize::from(address & 0xff)];
        }
        data
    }

    fn write(&mut self, memory: &mut Memory<'_>, _pins: &mut Pins80, address: u16, value: u8) {
        if VOICE {
            return;
        }
        if address & 0x2000 != 0 {
            memory.ram[usize::from(address & 0xff)] = value;
        }
        if address & 0x4000 != 0 {
            memory.ram[0x100 | usize::from(address & 0xff)] = value;
        }
    }

    /// The 8255: port C's lower half reads the keypad's rows (inverted); the voice models'
    /// port B bit 7 is the speech chip's BUSY (never).
    fn input(&mut self, _pins: &mut Pins80, port: u16) -> u8 {
        let offset = (port & 3) as u8;
        let input = match offset {
            2 => !self.panel.rows() & 0x0f,
            _ => 0,
        };
        self.ppi.read(offset, input)
    }

    fn output(&mut self, _pins: &mut Pins80, port: u16, value: u8) {
        let changed = self.ppi.write((port & 3) as u8, value);
        self.update(changed);
    }

    fn sample(&mut self) {
        self.panel.sample();
    }
}

/// A Z80 and its board.
#[derive(Clone)]
struct Run<B> {
    cpu: z80::Cpu,
    memories: Memories,
    io: B,
    time: Timebase,
}

impl<B: Io80> Run<B> {
    fn new(memories: Memories, io: B, clock: u32) -> Run<B> {
        Run {
            cpu: z80::Cpu::new(),
            memories,
            io,
            time: Timebase::new(clock, None),
        }
    }

    fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let mut bus = self.memories.bus(&mut self.io);
        self.time.run(&mut self.cpu, &mut bus, seconds, stop)
    }
}

/// The machine's board, of its model's kind.
#[derive(Clone)]
enum Hardware {
    Bcc(Run<BccIo>),
    Ccx(Run<PpiIo<false>>),
    Vcc(Run<PpiIo<true>>),
}

macro_rules! with_run {
    ($hw:expr, $run:ident => $body:expr) => {
        match $hw {
            Hardware::Bcc($run) => $body,
            Hardware::Ccx($run) => $body,
            Hardware::Vcc($run) => $body,
        }
    };
}

/// A Chess Challenger, its time counted in its own cycles.
#[derive(Clone)]
pub struct Machine {
    model: Model,
    hw: Hardware,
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
        let rom = model.image(set);
        let clock = model.clock();
        let ppi = I8255::new([0, 0, 0xff]);
        let hw = match model.board() {
            Board::Bcc => Hardware::Bcc(Run::new(
                Memories::new(BccIo::map(), rom, vec![0; 0x100]),
                BccIo {
                    panel: Panel::default(),
                },
                clock,
            )),
            Board::Ccx => Hardware::Ccx(Run::new(
                // The two RAMs.
                Memories::new(PpiIo::<false>::map(), rom, vec![0; 0x200]),
                PpiIo {
                    ppi,
                    panel: Panel::default(),
                },
                clock,
            )),
            Board::Vcc => Hardware::Vcc(Run::new(
                // The program wants its RAM filled with $FF at power-on.
                Memories::new(PpiIo::<true>::map(), rom, vec![0xff; 0x400]),
                PpiIo {
                    ppi,
                    panel: Panel::default(),
                },
                clock,
            )),
        };
        Machine { model, hw }
    }

    /// The machine's time since it was switched on.
    pub fn seconds(&self) -> f64 {
        with_run!(&self.hw, r => r.time.seconds())
    }

    /// Runs the machine for `seconds` of its time; `stop` is looked at now and then.
    pub fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        with_run!(&mut self.hw, r => r.run(seconds, stop))
    }

    fn panel(&mut self) -> &mut Panel {
        with_run!(&mut self.hw, r => &mut r.io.panel)
    }

    /// Presses a key for two thirds of `seconds`, then lets it go for the rest (a key the
    /// machine does not have: the time goes by).
    pub fn press(&mut self, key: Key, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let Some((line, bit)) = key.line_bit(self.model.board()) else {
            return self.run(seconds, stop);
        };
        self.panel().keys[line & 3] |= bit;
        self.run(seconds * 2.0 / 3.0, stop)?;
        self.panel().keys[line & 3] &= !bit;
        self.run(seconds / 3.0, stop)
    }

    /// Holds the RE key (the CPU's reset line on the "10" and the voice models) for `seconds`.
    pub fn reset(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        if self.model.board() == Board::Bcc {
            return self.press(Key::Reset, seconds, stop);
        }
        with_run!(&mut self.hw, r => r.cpu.reset());
        self.run(seconds, stop)
    }

    /// The display's four digits over the look since the last call, left to right, as
    /// 7-segment patterns (bit 0 segment a … bit 6 g).
    pub fn display(&mut self) -> [u8; 4] {
        let lit: Lit = self.panel().display.take(50, 4);
        std::array::from_fn(|digit| lit.row(digit) as u8)
    }
}

// ---- The machine as an engine ----

use femtochess_engines::{Engine, Limits, SearchResult};

use crate::follow::{Clocked, Follower, Hands, Shown};

/// The digit the display shows for each level, 1 to 10 (Ronco's interfaces; 10: `0` on the
/// "10", `H` on the voice models).
fn level_digit(model: Model, level: u8) -> u8 {
    const SHOWN: [u8; 10] = [0x06, 0x5b, 0x4f, 0x66, 0x6d, 0x7d, 0x07, 0x7f, 0x67, 0x3f];
    match (model.board(), level) {
        (Board::Vcc, 10) => 0x76,
        (_, n) => SHOWN[usize::from(n.clamp(1, 10) - 1)],
    }
}

/// A level of the table: its number, 1 to the model's highest (`H` for 10 on the voice
/// models).
fn level_number(model: Model, level: &str) -> Option<u8> {
    let level = level.trim();
    let n = if level.eq_ignore_ascii_case("h") {
        10
    } else {
        level.parse().ok()?
    };
    (1..=model.levels()).contains(&n).then_some(n)
}

impl Machine {
    /// Sets the level as Ronco's interfaces do: LV until the last digit shows it (the display
    /// shows the level at power-on), then CL. Whether it was shown.
    pub fn set_level(&mut self, level: &str, stop: &dyn Fn() -> bool) -> Result<bool, Halt> {
        let Some(n) = level_number(self.model, level) else {
            return Ok(false);
        };
        let wanted = level_digit(self.model, n);
        let mut shown = false;
        for _ in 0..12 {
            self.display();
            self.run(keypad::LOOK, stop)?;
            if self.display()[3] == wanted {
                shown = true;
                break;
            }
            self.press(Key::Level, KEY, stop)?;
        }
        self.press(Key::Clear, KEY, stop)?;
        Ok(shown)
    }

    /// Types a square: its file's key, then its rank's.
    fn type_square(&mut self, square: Square, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.press(Key::Number(u8::from(square.file()) + 1), KEY, stop)?;
        self.press(Key::Number(u8::from(square.rank()) + 1), KEY, stop)
    }
}

impl Keypad for Machine {
    fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        Machine::run(self, seconds, stop)
    }

    fn seconds(&self) -> f64 {
        Machine::seconds(self)
    }

    /// A look lasts a second: a move that mates (the Voice Chess Challenger's, found a few
    /// moves ahead) flashes, dark for a quarter of a second or more.
    fn look_time(&self) -> f64 {
        1.0
    }

    /// Three looks.
    fn steady_time(&self) -> f64 {
        3.0
    }

    /// The move on the four digits: its squares' file and rank.
    fn shown_move(&mut self, position: &Chess) -> Option<Move> {
        let d = self.display();
        keypad::move_shown(
            position,
            keypad::square_in(d[0], d[1], &FILES_LOW_G, &RANKS),
            keypad::square_in(d[2], d[3], &FILES_LOW_G, &RANKS),
        )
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
    /// The piece's square, the square it goes to (a castling as the king's move), EN. These
    /// machines make the rest of a castling and of an en passant capture themselves, and
    /// promote to a queen: another piece cannot be given to them.
    fn play(&mut self, position: &Chess, m: Move, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        if m.promotion().is_some_and(|role| role != Role::Queen) {
            return Err(Halt::Stopped);
        }
        let Some(from) = m.from() else {
            return Ok(());
        };
        self.type_square(from, stop)?;
        self.type_square(crate::follow::target(position, m), stop)?;
        self.press(Key::Enter, ENTER, stop)
    }

    /// The machine plays White (Ronco's interfaces): CB on the "7", DM and PB on the "10", CL,
    /// DM and PB on the voice models.
    fn go(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        match self.model.board() {
            Board::Bcc => self.press(Key::ChangeBoard, KEY, stop),
            Board::Ccx => {
                self.press(Key::DisplayMove, KEY, stop)?;
                self.press(Key::Problem, KEY, stop)
            }
            Board::Vcc => {
                self.press(Key::Clear, KEY, stop)?;
                self.press(Key::DisplayMove, KEY, stop)?;
                self.press(Key::Problem, KEY, stop)
            }
        }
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

/// The machine switched on and set to `level` (Ronco's interfaces: RE on the "7" and the
/// "10", a second, the level).
fn switched_on(fresh: &Machine, level: &str, stop: &dyn Fn() -> bool) -> Result<Machine, Halt> {
    let mut m = fresh.clone();
    m.run(0.5, stop)?;
    if m.model.board() != Board::Vcc {
        m.reset(1.0, stop)?;
    }
    m.run(1.0, stop)?;
    if level_number(m.model, level) != Some(1) {
        m.set_level(level, stop)?;
    }
    Ok(m)
}

/// A Chess Challenger playing the side to move, kept in step with the game.
#[derive(Clone, Debug)]
pub struct Challenger {
    model: Model,
    fresh: Machine,
    level: String,
    follower: Follower<Machine>,
}

impl Challenger {
    /// The machine from its set's ROM (`rom::load_set`), at `level`: `1` (the quickest) to
    /// `7` on the "7", `10` on the others (`H` too on the voice models).
    pub fn new(model: Model, set: &[u8], level: &str) -> Challenger {
        let n = level_number(model, level).unwrap_or(1);
        Challenger {
            model,
            fresh: Machine::new(model, set),
            level: n.to_string(),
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

impl Engine for Challenger {
    fn name(&self) -> &str {
        self.model.name()
    }

    /// `Level`: `1` to `7` on the "7", `1` to `10` on the others.
    fn set_option(&mut self, name: &str, value: &str) {
        if self.follower.set_option(name, value) {
            return;
        }
        if !name.eq_ignore_ascii_case("level") {
            return;
        }
        if let Some(n) = level_number(self.model, value) {
            let level = n.to_string();
            if level != self.level {
                self.level = level;
                self.follower.clear();
            }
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
