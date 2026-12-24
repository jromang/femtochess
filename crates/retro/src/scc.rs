//! Fidelity's Sensory Chess Challengers on a Z80, Ron Nelson's programs: the Sensory Chess
//! Challenger "8" (1980), the first chess computer with sensors under its board, and the Voice
//! Sensory Chess Challenger (1980). The hardware follows MAME's drivers
//! (`src/mame/fidelity/sc8.cpp`, `vsc.cpp`, BSD-3-Clause, copyright Kevin Horton, Jonathan
//! Gevaryahu, Sandro Ronco, hap, thanks to yoyo_chessboard):
//!
//! - the "8": a Z80A at 3.9 MHz, 4 KB of ROM, 256 bytes of RAM at `$5000`, no interrupt; one I/O
//!   port whose data bits 0 to 3 drive a 7442 (outputs 0 to 7 select a file of the board and a
//!   row of its LEDs, 8 the keys, 9 the speaker) and whose address bits 0 to 2 and data bit 7
//!   write a bit of the LEDs' latch; the selected file reads a low bit per pressed square;
//! - the Voice Sensory: a Z80A at 3.9 MHz, 20 KB of ROM, 1 KB of RAM at `$6000`, an NMI 600
//!   times a second from a 555; an 8255 (port A the digits' segments, B the LEDs' ranks, C the
//!   files and digits selected) and a Z80 PIO (port A reads the board's selected files and the
//!   keys, port B selects the keys' lines and drives the speech chip, left out: never busy);
//! - a button board, its pressed square read pressed for a moment (MAME's sensor board delay,
//!   150 and 250 ms), a LED on each square.
//!
//! The ROMs are the user's own (`engines/retro/fscc8.zip`… on the card), never in this
//! repository.

use std::sync::Arc;
use std::time::Duration;

use shakmaty::{Bitboard, Chess, File, Move, Rank, Role, Square};

use crate::bus8::{Io80, Map, Memory, Pins80};
use crate::cpu::z80;
pub use crate::follow::Halt;
use crate::i8255::I8255;
use crate::r65c02::Press;
use crate::run80::{Line, Lit, Memories, Sampler, Signal, Timebase};
use crate::z80pio::Z80Pio;

/// The machines of these drivers, by their MAME set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Model {
    /// Sensory Chess Challenger "8", 1980.
    Scc8,
    /// Voice Sensory Chess Challenger, 1980.
    Vsc,
}

/// The CPU clock: 3.9 MHz.
pub const CLOCK: u32 = 3_900_000;

impl Model {
    pub const ALL: [Model; 2] = [Model::Scc8, Model::Vsc];

    /// The MAME set, the name on the card (`fscc8.zip`, `vsc.zip`).
    pub fn set(self) -> &'static str {
        match self {
            Model::Scc8 => "fscc8",
            Model::Vsc => "vsc",
        }
    }

    /// The machine's name for the screens.
    pub fn name(self) -> &'static str {
        match self {
            Model::Scc8 => "Sensory Chess Challenger 8 1980",
            Model::Vsc => "Voice Sensory Chess Challenger 1980",
        }
    }

    /// The model of a MAME set.
    pub fn of_set(set: &str) -> Option<Model> {
        Model::ALL.into_iter().find(|m| m.set() == set)
    }

    /// The ROM from `$0000`, 32 KB, from the set's ROM (`rom::load_set`): its files in a row.
    pub fn image(self, set: &[u8]) -> Arc<[u8; 0x8000]> {
        crate::r65c02::image(&[(0, set)])
    }

    /// How long a pressed square reads pressed (MAME's sensor board delay), in cycles.
    fn pressed(self) -> u64 {
        match self {
            Model::Scc8 => u64::from(CLOCK) * 150 / 1000,
            Model::Vsc => u64::from(CLOCK) * 250 / 1000,
        }
    }

    /// The highest level the machine takes.
    fn levels(self) -> u8 {
        match self {
            Model::Scc8 => 8,
            Model::Vsc => 10,
        }
    }
}

/// The keys.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Pawn,
    Rook,
    Knight,
    Bishop,
    Queen,
    King,
    /// CL: clears; on the "8", the level.
    Clear,
    /// RE: a new game.
    Reset,
    /// TM (the Voice Sensory): the time (ends the level's choice).
    Time,
    /// RV (the Voice Sensory): reverses the board.
    Reverse,
    /// The speaker (the Voice Sensory).
    Speaker,
    /// LV (the Voice Sensory): the level.
    Level,
    /// DM (the Voice Sensory): the machine's move.
    DisplayMove,
    /// ST (the Voice Sensory): stops the machine's thinking.
    Stop,
}

impl Key {
    /// The key's line (0 or 1) and bit.
    fn line_bit(self) -> (usize, u8) {
        match self {
            Key::Pawn => (0, 0x01),
            Key::Rook => (0, 0x02),
            Key::Knight => (0, 0x04),
            Key::Bishop => (0, 0x08),
            Key::Queen => (0, 0x10),
            Key::King => (0, 0x20),
            Key::Clear => (0, 0x40),
            Key::Reset => (0, 0x80),
            Key::Time => (1, 0x01),
            Key::Reverse => (1, 0x02),
            Key::Speaker => (1, 0x04),
            Key::Level => (1, 0x08),
            Key::DisplayMove => (1, 0x10),
            Key::Stop => (1, 0x20),
        }
    }
}

/// The keys, the board and the LEDs, as both machines have them.
#[derive(Clone, Debug, Default)]
struct Panel {
    keys: [u8; 2],
    pressed: Press,
    /// The board's LEDs: a row a file, a column a rank.
    leds: Sampler,
    /// The Voice Sensory's digits: a row a digit, its segments.
    digits: Sampler,
}

impl Panel {
    /// The pressed squares of the files selected (bit n for file n): bit 0 the first rank.
    #[inline]
    fn files(&self, files: u8) -> u8 {
        match self.pressed.square {
            Some(s) if files & (1 << (u32::from(s.file()) & 7)) != 0 => {
                1 << (u32::from(s.rank()) & 7)
            }
            _ => 0,
        }
    }
}

// ---- The "8" ----

/// The "8"'s board.
#[derive(Clone)]
struct Scc8Io {
    /// The 7442's input: 0 to 7 a file and a row of LEDs, 8 the keys.
    mux: u8,
    led_data: u8,
    panel: Panel,
}

impl Scc8Io {
    /// What serves each page: the ROM at `$0000`, the RAM at `$5000`.
    fn map() -> Map {
        Map::new()
            .window(0x0000..0x1000, 0)
            .ram(0x5000..0x5100, 0, u32::MAX)
    }
}

impl Io80 for Scc8Io {
    /// Elsewhere the bus reads 0.
    fn read(&mut self, _memory: &mut Memory<'_>, _pins: &mut Pins80, _address: u16) -> u8 {
        0
    }

    /// The selected file's pressed square or the keys, a low bit each.
    fn input(&mut self, _pins: &mut Pins80, _port: u16) -> u8 {
        let data = match self.mux {
            0..=7 => self.panel.files(1 << self.mux),
            8 => self.panel.keys[0],
            _ => 0,
        };
        !data
    }

    fn output(&mut self, _pins: &mut Pins80, port: u16, value: u8) {
        let bit = 1 << (port & 7);
        if value & 0x80 != 0 {
            self.led_data |= bit;
        } else {
            self.led_data &= !bit;
        }
        self.mux = value & 0x0f;
    }

    fn sample(&mut self) {
        let rows = if self.mux < 8 { 1 << self.mux } else { 0 };
        self.panel.leds.sample(rows, u32::from(self.led_data));
    }

    fn next_event(&self) -> u64 {
        self.panel.pressed.next_event()
    }

    fn service(&mut self, now: u64) {
        self.panel.pressed.service(now);
    }
}

// ---- The Voice Sensory ----

/// The Voice Sensory's board: an 8255 and a Z80 PIO.
#[derive(Clone)]
struct VscIo {
    ppi: I8255,
    pio: Z80Pio,
    /// The digits' segments (bit 0 segment a … bit 6 g), the LEDs' ranks, the files selected.
    segments: u8,
    led_data: u8,
    files: u8,
    /// The PIO's port B: the keys' lines (bits 0 and 1).
    key_mux: u8,
    panel: Panel,
}

impl VscIo {
    /// The PIO's port A: the selected files' pressed squares and the selected keys' lines.
    fn pio_a(&self) -> u8 {
        let mut data = self.panel.files(self.files);
        for line in 0..2 {
            if self.key_mux & (1 << line) != 0 {
                data |= self.panel.keys[line];
            }
        }
        data
    }

    /// The PIO's port B: bit 4 the speech chip's BUSY (never).
    fn pio_b(&self) -> u8 {
        0x10
    }

    fn ppi_update(&mut self, changed: u8) {
        if changed & 1 != 0 {
            // Bits HGCBAFED: segment a on bit 3.
            let d = self.ppi.pins(0);
            self.segments = (d >> 3 & 0x07) | (d << 3 & 0x38) | (d & 0x40);
        }
        if changed & 2 != 0 {
            self.led_data = self.ppi.pins(1);
        }
        if changed & 4 != 0 {
            self.files = self.ppi.pins(2);
        }
    }

    /// What serves each page: the ROM at `$0000`, its last 4 KB at `$4000` (mirrored to
    /// `$5FFF`), the RAM at `$6000` (mirrored to `$7FFF`).
    fn map() -> Map {
        Map::new()
            .window(0x0000..0x4000, 0)
            .rom(0x4000..0x6000, 0x4000, 0xfff)
            .ram(0x6000..0x8000, 0, 0x3ff)
    }
}

impl Io80 for VscIo {
    /// A2 low enables the 8255, A3 low the PIO (both: their bytes ANDed).
    fn input(&mut self, _pins: &mut Pins80, port: u16) -> u8 {
        let offset = (port & 3) as u8;
        let mut data = 0xff;
        if port & 4 == 0 {
            data &= self.ppi.read(offset, 0xff);
        }
        if port & 8 == 0 {
            let input = if offset & 1 == 0 {
                self.pio_a()
            } else {
                self.pio_b()
            };
            data &= self.pio.read(offset, input);
        }
        data
    }

    fn output(&mut self, _pins: &mut Pins80, port: u16, value: u8) {
        let offset = (port & 3) as u8;
        if port & 4 == 0 {
            let changed = self.ppi.write(offset, value);
            self.ppi_update(changed);
        }
        if port & 8 == 0
            && let Some((1, pins)) = self.pio.write(offset, value)
        {
            self.key_mux = pins;
        }
    }

    fn sample(&mut self) {
        let rows = u16::from(self.files);
        self.panel.leds.sample(rows, u32::from(self.led_data));
        self.panel
            .digits
            .sample(rows & 0x0f, u32::from(self.segments & 0x7f));
    }

    fn next_event(&self) -> u64 {
        self.panel.pressed.next_event()
    }

    fn service(&mut self, now: u64) {
        self.panel.pressed.service(now);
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
    fn new(memories: Memories, io: B, time: Timebase) -> Box<Run<B>> {
        Box::new(Run {
            cpu: z80::Cpu::new(),
            memories,
            io,
            time,
        })
    }

    fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let mut bus = self.memories.bus(&mut self.io);
        self.time.run(&mut self.cpu, &mut bus, seconds, stop)
    }
}

/// The machine's board, of its model's kind.
#[derive(Clone)]
enum Hardware {
    Scc8(Box<Run<Scc8Io>>),
    Vsc(Box<Run<VscIo>>),
}

macro_rules! with_run {
    ($hw:expr, $run:ident => $body:expr) => {
        match $hw {
            Hardware::Scc8($run) => $body,
            Hardware::Vsc($run) => $body,
        }
    };
}

/// A Sensory Chess Challenger, its time counted in its own cycles.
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
        let hw = match model {
            Model::Scc8 => Hardware::Scc8(Run::new(
                Memories::new(Scc8Io::map(), rom, vec![0; 0x100]),
                Scc8Io {
                    mux: 0,
                    led_data: 0,
                    panel: Panel::default(),
                },
                Timebase::new(CLOCK, None),
            )),
            Model::Vsc => Hardware::Vsc(Run::new(
                Memories::new(VscIo::map(), rom, vec![0; 0x400]),
                VscIo {
                    ppi: I8255::new([0xff; 3]),
                    pio: Z80Pio::new(),
                    segments: 0,
                    led_data: 0,
                    files: 0,
                    key_mux: 0,
                    panel: Panel::default(),
                },
                // The NMI: 600 times a second, held 845 µs.
                Timebase::new(
                    CLOCK,
                    Some(Signal::new(
                        Line::Nmi,
                        CLOCK,
                        600,
                        CLOCK / 10_000 * 845 / 100,
                    )),
                ),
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

    fn cycles(&self) -> u64 {
        with_run!(&self.hw, r => r.time.cycles())
    }

    /// Presses a key for two thirds of `seconds`, then lets it go for the rest.
    pub fn press(&mut self, key: Key, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let (line, bit) = key.line_bit();
        self.panel().keys[line & 1] |= bit;
        self.run(seconds * 2.0 / 3.0, stop)?;
        self.panel().keys[line & 1] &= !bit;
        self.run(seconds / 3.0, stop)
    }

    /// Presses `square` for a moment, then waits for the rest of `seconds`.
    pub fn press_square(
        &mut self,
        square: Square,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        let until = self.cycles() + self.model.pressed();
        self.panel().pressed = Press {
            square: Some(square),
            until,
        };
        self.run(seconds, stop)
    }

    /// The board's LEDs lit over the look since the last call.
    pub fn leds(&mut self) -> Bitboard {
        let lit: Lit = self.panel().leds.take(50, 4);
        let mut squares = Bitboard::EMPTY;
        for file in 0..8u32 {
            let ranks = lit.row(file as usize);
            for rank in 0..8u32 {
                if ranks & (1 << rank) != 0 {
                    squares.add(Square::from_coords(File::new(file), Rank::new(rank)));
                }
            }
        }
        squares
    }

    /// The Voice Sensory's four digits over the look since the last call, left to right, as
    /// 7-segment patterns (bit 0 segment a … bit 6 g).
    pub fn display(&mut self) -> [u8; 4] {
        let lit: Lit = self.panel().digits.take(50, 4);
        std::array::from_fn(|digit| lit.row(digit) as u8)
    }
}

// ---- The machine as an engine ----

use femtochess_engines::{Engine, Limits, SearchResult};

use crate::follow::{Clocked, Follower, Hands, Shown};
use crate::r65c02::{self, FINGER, Sensory};

/// A short press, as Ronco's interfaces press keys while setting a level.
const TAP: f64 = 0.6;
/// The Voice Sensory's digit for each level, 1 to 10 (`H`), as Ronco's interface reads it.
const LEVEL_DIGITS: [u8; 10] = [0x06, 0x5b, 0x4f, 0x66, 0x6d, 0x7d, 0x07, 0x7f, 0x67, 0x76];

/// A level of the table: its number, 1 to the model's highest (`H` for 10 on the Voice
/// Sensory).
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
    /// The level the machine shows: the "8" lights its h-file LED on the level's rank; the
    /// Voice Sensory its first digit.
    fn level_shown(&mut self, stop: &dyn Fn() -> bool) -> Result<Option<u8>, Halt> {
        self.leds();
        self.display();
        self.run(0.25, stop)?;
        Ok(match self.model {
            Model::Scc8 => {
                let lit = self.leds();
                (0..8u32)
                    .find(|&r| lit.contains(Square::from_coords(File::H, Rank::new(r))))
                    .map(|r| r as u8 + 1)
            }
            Model::Vsc => {
                let digit = self.display()[0];
                LEVEL_DIGITS
                    .iter()
                    .position(|&d| d == digit)
                    .map(|i| i as u8 + 1)
            }
        })
    }

    /// Sets the level as Ronco's interfaces do: on the "8", CL until the h-file LED of the
    /// level's rank lights; on the Voice Sensory, LV until the first digit shows it, then TM.
    /// Whether it was shown.
    pub fn set_level(&mut self, level: &str, stop: &dyn Fn() -> bool) -> Result<bool, Halt> {
        let Some(n) = level_number(self.model, level) else {
            return Ok(false);
        };
        let key = match self.model {
            Model::Scc8 => Key::Clear,
            Model::Vsc => Key::Level,
        };
        let mut shown = false;
        for _ in 0..12 {
            self.press(key, TAP, stop)?;
            if self.level_shown(stop)? == Some(n) {
                shown = true;
                break;
            }
        }
        if self.model == Model::Vsc {
            self.press(Key::Time, TAP, stop)?;
        }
        Ok(shown)
    }
}

impl Sensory for Machine {
    fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        Machine::run(self, seconds, stop)
    }

    fn seconds(&self) -> f64 {
        Machine::seconds(self)
    }

    fn magnets(&self) -> bool {
        false
    }

    fn press_square(
        &mut self,
        square: Square,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        Machine::press_square(self, square, seconds, stop)
    }

    fn set_square(
        &mut self,
        _square: Square,
        _occupied: bool,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        self.run(seconds, stop)
    }

    /// The machines take a queen only, the pawn's piece changed on the board: no key.
    fn press_promotion(&mut self, role: Role, _stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        if role == Role::Queen {
            Ok(())
        } else {
            Err(Halt::Stopped)
        }
    }

    fn look(&mut self) -> Bitboard {
        self.leds()
    }

    /// The machines promote to a queen.
    fn promotion(&mut self, _to: Square) -> Option<Role> {
        Some(Role::Queen)
    }

    /// A pawn taken en passant leaves the board unseen (Ronco's interfaces).
    fn presses_taken_pawn(&self) -> bool {
        false
    }

    /// The machines move a castling's rook themselves (Ronco's interfaces).
    fn presses_castling_rook(&self) -> bool {
        false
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
    fn play(&mut self, position: &Chess, m: Move, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        if m.promotion().is_some_and(|role| role != Role::Queen) {
            return Err(Halt::Stopped);
        }
        r65c02::play(self, position, m, stop)
    }

    /// A black piece pressed (the king's e8): the machine plays White (Ronco's interfaces).
    fn go(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.press_square(Square::E8, FINGER, stop)
    }

    fn answer_within(
        &mut self,
        position: &Chess,
        longest: f64,
        stop: &dyn Fn() -> bool,
    ) -> Option<Shown> {
        r65c02::answer(self, position, longest, stop)
    }
}

/// The machine switched on and set to `level` (Ronco's interfaces: RE on the "8", CL on the
/// Voice Sensory, a second, the level).
fn switched_on(fresh: &Machine, level: &str, stop: &dyn Fn() -> bool) -> Result<Machine, Halt> {
    let mut m = fresh.clone();
    m.run(0.5, stop)?;
    let key = match m.model {
        Model::Scc8 => Key::Reset,
        Model::Vsc => Key::Clear,
    };
    m.press(key, 1.0, stop)?;
    m.run(1.0, stop)?;
    if level_number(m.model, level) != Some(1) {
        m.set_level(level, stop)?;
    }
    Ok(m)
}

/// A Sensory Chess Challenger playing the side to move, kept in step with the game.
#[derive(Clone, Debug)]
pub struct SensoryChallenger {
    model: Model,
    fresh: Machine,
    level: String,
    follower: Follower<Machine>,
}

impl SensoryChallenger {
    /// The machine from its set's ROM (`rom::load_set`), at `level`: `1` (the quickest) to
    /// `8` on the "8", `10` (or `H`) on the Voice Sensory.
    pub fn new(model: Model, set: &[u8], level: &str) -> SensoryChallenger {
        let n = level_number(model, level).unwrap_or(1);
        SensoryChallenger {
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

impl Engine for SensoryChallenger {
    fn name(&self) -> &str {
        self.model.name()
    }

    /// `Level`: `1` to `8` on the "8", `1` to `10` (or `H`) on the Voice Sensory.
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
