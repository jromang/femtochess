//! The keypad chess computers of the GDR on a U880 (the GDR's Z80): VEB Funkwerk Erfurt's
//! Schachcomputer SC 2 (1981), whose program is Fidelity's Chess Challenger 10 C with patches,
//! and Dieter Scheuschner's Schach- und Lerncomputer SLC 1 (1989), a kit whose program is the
//! Sensory Chess Challenger 8's. The hardware follows MAME's drivers (`src/mame/ddr/sc2.cpp`,
//! `slc1.cpp`, BSD-3-Clause, copyright Sandro Ronco, hap, Robbbert):
//!
//! - the SC 2: a U880 at 2.46 MHz, 9 KB of ROM at `$0000` and `$2000`, 1 KB of RAM at `$1000`,
//!   no interrupt; a Z80 PIO whose port A writes the digits' segments and port B selects the
//!   keypad's lines and the digits (its low half) and reads the keys (its high half);
//! - the SLC 1: a Z80 at 2.5 MHz, 4 KB of ROM, 1 KB of RAM at `$4000`, no interrupt; one I/O
//!   port whose data bits 0 to 3 drive a 7442 (the digits, the keypad's lines 3 to 5) and whose
//!   address bits 0 to 2 and data bit 7 write a segment of the latch; the keys read on bits 4 to
//!   7, inverted. Its second program (`sc1-v2.bin`, the SC 1's) is left out: the first is the
//!   machine's.
//!
//! Both have no board: the moves are typed on the keypad and read on the display.
//!
//! The ROMs are the user's own (`engines/retro/sc2.zip`… on the card), never in this
//! repository.

use std::sync::Arc;
use std::time::Duration;

use shakmaty::{Chess, Move, Role, Square};

use crate::bus8::{Io80, Map, Pins80};
use crate::cpu::z80;
pub use crate::follow::Halt;
use crate::keypad::{self, ENTER, FILES_LOW_G, KEY, Keypad, RANKS};
use crate::run80::{Lit, Memories, Sampler, Timebase};
use crate::z80pio::Z80Pio;

/// The machines of these drivers, by their MAME set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Model {
    /// Schachcomputer SC 2 (revision E), 1981.
    Sc2,
    /// Schachcomputer SC 2, its first program.
    Sc2a,
    /// Schach- und Lerncomputer SLC 1, 1989.
    Slc1,
}

impl Model {
    pub const ALL: [Model; 3] = [Model::Sc2a, Model::Sc2, Model::Slc1];

    /// The MAME set, the name on the card (`sc2.zip`…).
    pub fn set(self) -> &'static str {
        match self {
            Model::Sc2 => "sc2",
            Model::Sc2a => "sc2a",
            Model::Slc1 => "slc1",
        }
    }

    /// The machine's name for the screens.
    pub fn name(self) -> &'static str {
        match self {
            Model::Sc2 => "SC 2 E 1981",
            Model::Sc2a => "SC 2 1981",
            Model::Slc1 => "SLC 1 1989",
        }
    }

    /// The model of a MAME set.
    pub fn of_set(set: &str) -> Option<Model> {
        Model::ALL.into_iter().find(|m| m.set() == set)
    }

    /// The CPU clock.
    pub fn clock(self) -> u32 {
        match self {
            Model::Slc1 => 2_500_000,
            _ => 2_457_600,
        }
    }

    /// The ROM from `$0000`, 16 KB, from the set's ROM (`rom::load_set`): the SC 2's first 4 KB
    /// at `$0000`, the rest from `$2000`; the SLC 1's first program.
    pub fn image(self, set: &[u8]) -> Arc<[u8; 0x4000]> {
        match self {
            Model::Slc1 => crate::r65c02::image(&[(0, &set[..set.len().min(0x1000)])]),
            _ => {
                let low = &set[..set.len().min(0x1000)];
                let high = set.get(0x1000..).unwrap_or(&[]);
                crate::r65c02::image(&[(0, low), (0x2000, high)])
            }
        }
    }
}

/// The keys.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    /// A square's file or rank: A1 (1) to H8 (8).
    Number(u8),
    /// Q (Quittierung) on the SC 2, Z on the SLC 1: enters a move.
    Enter,
    /// L (Löschen) on the SC 2, St on the SLC 1: clears.
    Clear,
    /// K (Programmstufen): the SC 2's level.
    Level,
    /// W (Figurenwahl): the SC 2 plays the other side.
    White,
    /// P (Problemeingabe): the SC 2's problem mode.
    Problem,
    /// T (Tonabschaltung): the SC 2's sound.
    Sound,
    /// R (Rückstellen): the SC 2's reset.
    Reset,
    /// A: the SLC 1's view (its level, with a number).
    View,
    /// C: the SLC 1's.
    C,
}

impl Key {
    /// The key's line and bit.
    fn line_bit(self, model: Model) -> Option<(usize, u8)> {
        let slc1 = model == Model::Slc1;
        Some(match self {
            Key::Number(n) => {
                let n = n.clamp(1, 8) - 1;
                if slc1 {
                    // A1 B2 C3 D4 on bits 3 to 0 of line 0, E5 F6 G7 H8 on bits 0 to 3 of 1.
                    if n < 4 {
                        (0, 0x08 >> n)
                    } else {
                        (1, 1 << (n - 4))
                    }
                } else {
                    (usize::from(1 + n / 4), 1 << (n % 4))
                }
            }
            Key::Enter if slc1 => (2, 0x08),
            Key::Clear if slc1 => (2, 0x04),
            Key::View if slc1 => (2, 0x02),
            Key::C if slc1 => (2, 0x01),
            Key::Sound if !slc1 => (0, 0x02),
            Key::Clear => (0, 0x04),
            Key::Enter => (0, 0x08),
            Key::Level if !slc1 => (3, 0x01),
            Key::White if !slc1 => (3, 0x02),
            Key::Reset if !slc1 => (3, 0x04),
            Key::Problem if !slc1 => (3, 0x08),
            _ => return None,
        })
    }
}

/// The keypad and the display, as both machines have them.
#[derive(Clone, Debug, Default)]
struct Panel {
    keys: [u8; 4],
    display: Sampler,
}

// ---- The SC 2 ----

/// The SC 2's board: a PIO.
#[derive(Clone)]
struct Sc2Io {
    pio: Z80Pio,
    /// Port B's low half: the keypad's lines (a set bit each) and the digits (a clear bit).
    mux: u8,
    segments: u8,
    panel: Panel,
}

impl Sc2Io {
    /// What serves each page: the ROMs at `$0000` and `$2000`, the RAM at `$1000`.
    fn map() -> Map {
        Map::new()
            .window(0x0000..0x1000, 0)
            .rom(0x2000..0x3400, 0x2000, u32::MAX)
            .ram(0x1000..0x1400, 0, u32::MAX)
    }
}

impl Io80 for Sc2Io {
    /// The PIO; port B's high half reads the selected lines' keys.
    fn input(&mut self, _pins: &mut Pins80, port: u16) -> u8 {
        let mut keys = 0;
        for line in 0..4 {
            if self.mux & (1 << line) != 0 {
                keys |= self.panel.keys[line];
            }
        }
        self.pio.read((port & 3) as u8, keys << 4 | 0x0f)
    }

    fn output(&mut self, _pins: &mut Pins80, port: u16, value: u8) {
        match self.pio.write((port & 3) as u8, value) {
            Some((0, data)) => self.segments = data.reverse_bits() >> 1,
            Some((_, data)) => self.mux = data,
            None => {}
        }
    }

    fn sample(&mut self) {
        self.panel
            .display
            .sample(u16::from(!self.mux & 0x0f), u32::from(self.segments & 0x7f));
    }
}

// ---- The SLC 1 ----

/// The SLC 1's board.
#[derive(Clone)]
struct Slc1Io {
    /// The 7442's input.
    select: u8,
    segments: u8,
    panel: Panel,
}

impl Slc1Io {
    /// What serves each page: A14 low the ROM (4 KB, mirrored), high the RAM (1 KB, mirrored).
    fn map() -> Map {
        Map::new()
            .window(0x0000..0x1000, 0)
            .rom(0x1000..0x4000, 0, 0xfff)
            .rom(0x8000..0xc000, 0, 0xfff)
            .ram(0x4000..0x8000, 0, 0x3ff)
            .ram(0xc000..0x1_0000, 0, 0x3ff)
    }
}

impl Io80 for Slc1Io {
    /// The keys of line 3 to 5 of the 7442, on bits 4 to 7, inverted.
    fn input(&mut self, _pins: &mut Pins80, _port: u16) -> u8 {
        let keys = match self.select {
            3..=5 => self.panel.keys[usize::from(self.select - 3)],
            _ => 0,
        };
        (keys << 4) ^ 0xff
    }

    fn output(&mut self, _pins: &mut Pins80, port: u16, value: u8) {
        self.select = value & 0x0f;
        let bit = 1 << (port & 7);
        if value & 0x80 != 0 {
            self.segments |= bit;
        } else {
            self.segments &= !bit;
        }
    }

    fn sample(&mut self) {
        self.panel
            .display
            .sample(1 << (self.select & 15), u32::from(self.segments));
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
    fn new(map: Map, rom: Arc<[u8]>, io: B, time: Timebase) -> Box<Run<B>> {
        Box::new(Run {
            cpu: z80::Cpu::new(),
            memories: Memories::new(map, rom, vec![0; 0x400]),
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
    Sc2(Box<Run<Sc2Io>>),
    Slc1(Box<Run<Slc1Io>>),
}

macro_rules! with_run {
    ($hw:expr, $run:ident => $body:expr) => {
        match $hw {
            Hardware::Sc2($run) => $body,
            Hardware::Slc1($run) => $body,
        }
    };
}

/// An SC 2 or SLC 1, its time counted in its own cycles.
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
        let time = Timebase::new(model.clock(), None);
        let hw = match model {
            Model::Slc1 => Hardware::Slc1(Run::new(
                Slc1Io::map(),
                rom,
                Slc1Io {
                    select: 0,
                    segments: 0,
                    panel: Panel::default(),
                },
                time,
            )),
            _ => Hardware::Sc2(Run::new(
                Sc2Io::map(),
                rom,
                Sc2Io {
                    pio: Z80Pio::new(),
                    mux: 0,
                    segments: 0,
                    panel: Panel::default(),
                },
                time,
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
    /// machine does not have: the time goes by). The SC 2's R also resets the CPU.
    pub fn press(&mut self, key: Key, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let Some((line, bit)) = key.line_bit(self.model) else {
            return self.run(seconds, stop);
        };
        if key == Key::Reset
            && let Hardware::Sc2(r) = &mut self.hw
        {
            r.cpu.reset();
        }
        self.panel().keys[line & 3] |= bit;
        self.run(seconds * 2.0 / 3.0, stop)?;
        self.panel().keys[line & 3] &= !bit;
        self.run(seconds / 3.0, stop)
    }

    /// The display's digits over the look since the last call, as 7-segment patterns (bit 0
    /// segment a … bit 6 g): the move's four (the from square's file and rank, the to
    /// square's), then the SC 2's level on the last.
    pub fn display(&mut self) -> [u8; 4] {
        let lit: Lit = self.panel().display.take(50, 4);
        match self.model {
            // The 7442's outputs 6 to 3, left to right.
            Model::Slc1 => [6, 5, 4, 3].map(|d| lit.row(d) as u8),
            _ => std::array::from_fn(|d| lit.row(d) as u8),
        }
    }
}

// ---- The machine as an engine ----

use femtochess_engines::{Engine, Limits, SearchResult};

use crate::follow::{Clocked, Follower, Hands, Shown};

/// The SC 2's digits for its levels 1 to 10 (10: `0`), as Ronco's interface reads them.
const LEVEL_DIGITS: [u8; 10] = [0x06, 0x5b, 0x4f, 0x66, 0x6d, 0x7d, 0x07, 0x7f, 0x67, 0x3f];

/// A level of the table: the SC 2's 1 to 10, the SLC 1's 1 to 8.
fn level_number(model: Model, level: &str) -> Option<u8> {
    let n: u8 = level.trim().parse().ok()?;
    let highest = if model == Model::Slc1 { 8 } else { 10 };
    (1..=highest).contains(&n).then_some(n)
}

impl Machine {
    /// Sets the level as Ronco's interfaces do: on the SC 2, L, K until the last digit shows it,
    /// L; on the SLC 1, St, A, the level's number (the last digit shows it), St. Whether it was
    /// shown.
    pub fn set_level(&mut self, level: &str, stop: &dyn Fn() -> bool) -> Result<bool, Halt> {
        let Some(n) = level_number(self.model, level) else {
            return Ok(false);
        };
        if self.model == Model::Slc1 {
            self.press(Key::Clear, ENTER, stop)?;
            self.press(Key::View, ENTER, stop)?;
            self.press(Key::Number(n), KEY, stop)?;
            self.display();
            self.run(keypad::LOOK, stop)?;
            let shown = self.display()[3] == RANKS[usize::from(n - 1)];
            self.press(Key::Clear, ENTER, stop)?;
            return Ok(shown);
        }
        let wanted = LEVEL_DIGITS[usize::from(n - 1)];
        self.press(Key::Clear, KEY, stop)?;
        let mut shown = false;
        for _ in 0..12 {
            self.press(Key::Level, KEY, stop)?;
            self.display();
            self.run(keypad::LOOK, stop)?;
            if self.display()[3] == wanted {
                shown = true;
                break;
            }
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

    /// The move on the display: its squares' file and rank (the SLC 1 shows a g as `G`, the
    /// SC 2 like a 9).
    fn shown_move(&mut self, position: &Chess) -> Option<Move> {
        let d = self.display();
        let files = if self.model == Model::Slc1 {
            &keypad::FILES
        } else {
            &FILES_LOW_G
        };
        keypad::move_shown(
            position,
            keypad::square_in(d[0], d[1], files, &RANKS),
            keypad::square_in(d[2], d[3], files, &RANKS),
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
    /// The piece's square, the square it goes to (a castling as the king's move), Enter. These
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

    /// The machine plays White (Ronco's interfaces): W and Q on the SC 2, Z on the SLC 1.
    fn go(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        if self.model == Model::Slc1 {
            return self.press(Key::Enter, ENTER, stop);
        }
        self.press(Key::White, ENTER, stop)?;
        self.run(0.5, stop)?;
        self.press(Key::Enter, ENTER, stop)?;
        self.run(0.5, stop)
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

/// The machine switched on and set to `level` (Ronco's interfaces: a second, the level unless
/// it is the one the machine starts at, 1).
fn switched_on(fresh: &Machine, level: &str, stop: &dyn Fn() -> bool) -> Result<Machine, Halt> {
    let mut m = fresh.clone();
    m.run(1.0, stop)?;
    if level_number(m.model, level) != Some(1) {
        m.set_level(level, stop)?;
    }
    Ok(m)
}

/// An SC 2 or SLC 1 playing the side to move, kept in step with the game.
#[derive(Clone, Debug)]
pub struct Sc2 {
    model: Model,
    fresh: Machine,
    level: String,
    follower: Follower<Machine>,
}

impl Sc2 {
    /// The machine from its set's ROM (`rom::load_set`), at `level`: `1` (the quickest) to
    /// `10` on the SC 2, `8` on the SLC 1.
    pub fn new(model: Model, set: &[u8], level: &str) -> Sc2 {
        let n = level_number(model, level).unwrap_or(1);
        Sc2 {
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

impl Engine for Sc2 {
    fn name(&self) -> &str {
        self.model.name()
    }

    /// `Level`: `1` to `10` on the SC 2, `1` to `8` on the SLC 1.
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
