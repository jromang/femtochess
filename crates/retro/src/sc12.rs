//! Fidelity's Sensory Chess Challenger "12" (1984) and "12 B" (1986), Dan and Kathe Spracklen's
//! programs on an R65C02. The hardware follows MAME's driver (`src/mame/fidelity/sc12.cpp`,
//! BSD-3-Clause, copyright hap, thanks to Berger and yoyo_chessboard):
//!
//! - an R65C02 at 3 MHz (SC12) or 4 MHz (12 B), slowed to a half or a quarter of its clock while
//!   A13 or A14 is high (`clockdiv.cpp`); 4 KB of RAM, 20 KB of ROM;
//! - an IRQ 600 times a second from a 556 timer;
//! - a latch whose low four bits drive a 7442: its outputs 0 to 7 select a file of the board and
//!   an LED of the rows beside and below the board, 8 the keys; its top two bits, low, light the
//!   row of file LEDs and the row of rank LEDs;
//! - a pressure-sensory board, read a rank at a time on D7.
//!
//! The ROMs are the user's own (`engines/retro/fscc12.zip`… on the card), never in this
//! repository.

use std::time::Duration;

use crate::bus65::{Io65, Mem, Memory};
use shakmaty::{File, Rank, Square};

use crate::fidel::{self, Chip, Clocks, Glow, Lines, Machine6502, Squares, Wiring};
pub use crate::follow::Halt;

/// The machines of this family, by their MAME set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Model {
    /// Model 6086, at 4 MHz.
    Sensory12B,
    /// Model SC12, at 3 MHz.
    Sensory12,
}

impl Model {
    pub const ALL: [Model; 2] = [Model::Sensory12, Model::Sensory12B];

    /// The MAME set, the name on the card (`fscc12.zip`…).
    pub fn set(self) -> &'static str {
        match self {
            Model::Sensory12B => "fscc12",
            Model::Sensory12 => "fscc12a",
        }
    }

    /// The machine's name for the screens.
    pub fn name(self) -> &'static str {
        match self {
            Model::Sensory12B => "Sensory 12 B 1986",
            Model::Sensory12 => "Sensory 12 1984",
        }
    }

    pub fn of_set(set: &str) -> Option<Model> {
        Model::ALL.into_iter().find(|m| m.set() == set)
    }

    /// The CPU clock.
    pub fn clock(self) -> u32 {
        match self {
            Model::Sensory12B => 4_000_000,
            Model::Sensory12 => 3_000_000,
        }
    }

    fn clocks(self) -> Clocks {
        Clocks {
            chip: Chip::Rockwell,
            clock: self.clock(),
            irq_hz: 600,
            irq_ns: 15_250,
            divider: if self == Model::Sensory12 { 2 } else { 4 },
        }
    }

    /// The CPU's 64 KB from the set's ROMs in order (`rom::load_set`): 8 KB at `$8000`, 4 KB at
    /// `$C000` (and `$D000`), 8 KB at `$E000`.
    pub fn image(self, set: &[u8]) -> Vec<u8> {
        let mut image = fidel::blank();
        let part = |from: usize, to: usize| set.get(from..to).unwrap_or(&[]);
        fidel::put(&mut image, 0x8000, part(0, 0x2000));
        fidel::put(&mut image, 0xc000, part(0x2000, 0x3000));
        fidel::put(&mut image, 0xd000, part(0x2000, 0x3000));
        fidel::put(&mut image, 0xe000, part(0x3000, 0x5000));
        image
    }
}

/// The keys, as MAME's `IN.0` port.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    /// RV, Pawn.
    Rv,
    /// DM, Knight.
    Dm,
    /// TB, Bishop.
    Tb,
    /// LV, Rook.
    Lv,
    /// PV, Queen.
    Pv,
    /// PB, King.
    Pb,
    Cl,
    Re,
}

impl Key {
    fn bit(self) -> u32 {
        match self {
            Key::Rv => 0x01,
            Key::Dm => 0x02,
            Key::Tb => 0x04,
            Key::Lv => 0x08,
            Key::Pv => 0x10,
            Key::Pb => 0x20,
            Key::Cl => 0x40,
            Key::Re => 0x80,
        }
    }
}

/// Everything the CPU sees: memory and the I/O.
#[derive(Clone)]
struct Io {
    lines: Lines,
    control: u8,
}

impl Io {
    /// The selected file (rank 1 in bit 0) or keys, a bit at a time on D7, low when pressed.
    fn input(&self, offset: u16) -> u8 {
        let mux = usize::from(self.control & 0x0f);
        let data = match mux {
            0..8 => self.lines.board.file(mux),
            8 => self.lines.keys as u8,
            _ => 0,
        };
        if data >> (offset & 7) & 1 != 0 {
            0
        } else {
            0x80
        }
    }
}

impl Io65 for Io {
    fn read(&mut self, mem: &mut Mem<'_>, address: u16) -> u8 {
        self.lines.now = mem.pins.now();
        match address >> 12 {
            0 => mem.ram[usize::from(address & 0x0fff)],
            0xa | 0xb => self.input(address),
            _ => mem.rom[usize::from(address)],
        }
    }

    fn write(&mut self, mem: &mut Mem<'_>, address: u16, value: u8) {
        self.lines.now = mem.pins.now();
        match address >> 12 {
            0 => mem.ram[usize::from(address & 0x0fff)] = value,
            6 | 7 => {
                self.control = value;
                // The 7442's outputs 0 to 8 light a column of the two rows of LEDs: the files'
                // (bit 6 low) and the ranks' (bit 7 low).
                let columns = (1u16 << (value & 0x0f)) & 0x1ff;
                self.lines.drive(u16::from(!value >> 6 & 3), columns);
            }
            _ => {}
        }
    }
}

impl Wiring for Io {
    #[inline]
    fn lines(&mut self) -> &mut Lines {
        &mut self.lines
    }

    fn lines_ref(&self) -> &Lines {
        &self.lines
    }
}

/// An LED lit this share of a look is lit: a steady one is lit an eighth of the time.
const LIT: f32 = 0.06;

/// A Sensory 12, its time counted in its clock's cycles.
#[derive(Clone)]
pub struct Machine {
    model: Model,
    m: Machine6502<Io>,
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
        let mut mem = Memory::new(fidel::rom64(&model.image(set)), 0x1000);
        mem.map.rom(0x0000, 0xffff, usize::from);
        mem.map.ram(0x0000, 0x0fff, usize::from);
        mem.map.io(0xa000, 0xbfff);
        let io = Io {
            lines: Lines {
                board: Squares::default(),
                ..Lines::default()
            },
            control: 0,
        };
        Machine {
            model,
            m: Machine6502::new(model.clocks(), mem, io),
        }
    }

    pub fn model(&self) -> Model {
        self.model
    }

    /// The instructions its CPU ran since it was switched on.
    pub fn instructions(&self) -> u64 {
        self.m.instructions()
    }

    /// The machine's time since it was switched on.
    pub fn seconds(&self) -> f64 {
        self.m.seconds()
    }

    /// Runs the machine for `seconds` of its time; `stop` is looked at now and then.
    pub fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.m.run(seconds, stop)
    }

    /// Presses a key for two thirds of `seconds`, then lets it go for the rest.
    pub fn press(&mut self, key: Key, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.m.press_keys(key.bit(), seconds, stop)
    }

    /// Presses a square, then waits for the rest of `seconds`.
    pub fn press_square(
        &mut self,
        square: Square,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        self.m.press_square(square, seconds, stop)
    }

    /// The LEDs since the last look.
    pub fn leds(&mut self) -> Glow {
        self.m.look()
    }

    /// The rank LEDs lit in a look, as a byte: bit 0 for the first rank (its LED is the
    /// 7442's output 7).
    pub fn rank_bits(glow: &Glow) -> u8 {
        (0..8)
            .filter(|&r| glow.lit(1, 7 - r, LIT))
            .fold(0, |bits, r| bits | 1 << r)
    }

    /// The file LEDs lit in a look, as a byte: bit 0 for the a-file.
    pub fn file_bits(glow: &Glow) -> u8 {
        (0..8)
            .filter(|&f| glow.lit(0, f, LIT))
            .fold(0, |bits, f| bits | 1 << f)
    }

    /// The square shown: one rank and one file lit.
    pub fn square(glow: &Glow) -> Option<Square> {
        let (ranks, files) = (Machine::rank_bits(glow), Machine::file_bits(glow));
        (ranks.is_power_of_two() && files.is_power_of_two()).then(|| {
            Square::from_coords(
                File::new(files.trailing_zeros()),
                Rank::new(ranks.trailing_zeros()),
            )
        })
    }

    /// Sets the level (1 to 12) as Ronco's interface does: LV shows the level on the rank
    /// LEDs, LV again until it is `level`, then CL. The level shown at the end, if any.
    pub fn set_level(&mut self, level: u8, stop: &dyn Fn() -> bool) -> Result<Option<u8>, Halt> {
        self.press(Key::Lv, 0.5, stop)?;
        let mut shown = self.shown_level(stop)?;
        for _ in 0..12 {
            if shown == Some(level) {
                break;
            }
            self.press(Key::Lv, 0.7, stop)?;
            shown = self.shown_level(stop)?;
        }
        self.press(Key::Cl, 0.5, stop)?;
        Ok(shown)
    }

    fn shown_level(&mut self, stop: &dyn Fn() -> bool) -> Result<Option<u8>, Halt> {
        self.leds();
        self.run(LOOK, stop)?;
        let bits = Machine::rank_bits(&self.leds());
        Ok(LEVEL_LEDS
            .iter()
            .position(|&b| b == bits)
            .map(|i| i as u8 + 1))
    }
}

/// The rank LEDs of levels 1 to 12, shown after LV.
const LEVEL_LEDS: [u8; 12] = [1, 2, 4, 8, 16, 32, 64, 128, 192, 96, 48, 24];

// ---- The machine as an engine ----

use femtochess_engines::{Engine, Limits, SearchResult};
use shakmaty::{Chess, Move, Role};

use crate::follow::{Clocked, Follower, Hands, Shown};
use crate::pressure::{self, FINGER, LOOK, PressureBoard};

/// A short look, for the LEDs that flash.
const ANNOUNCING: f64 = 0.1;

impl PressureBoard for Machine {
    fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        Machine::run(self, seconds, stop)
    }

    fn seconds(&self) -> f64 {
        Machine::seconds(self)
    }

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
            Role::Rook => Key::Lv,
            Role::Bishop => Key::Tb,
            Role::Knight => Key::Dm,
            _ => Key::Pv,
        };
        self.press(key, FINGER, stop)
    }

    /// The rook of a castling and the pawn taken en passant are pressed once the machine
    /// shows them ([`fidel::extra_pieces`]).
    fn follows_extra_pieces(&self) -> bool {
        false
    }

    /// The machine does not show its promotion: a queen.
    fn look(&mut self) -> (Option<Square>, Option<Role>) {
        (Machine::square(&self.leds()), None)
    }

    /// An announcement (a mate found, a draw…) flashes file LEDs b to g and holds the game until
    /// CL (Ronco's interface): over six short looks, one must go on and off at least twice.
    fn between_looks(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.leds();
        let mut seen = [0u8; 6];
        for look in &mut seen {
            self.run(ANNOUNCING, stop)?;
            *look = Machine::file_bits(&self.leds()) & 0x7e;
        }
        let flashing = (1..7).any(|f| {
            seen.windows(2)
                .filter(|w| (w[0] ^ w[1]) >> f & 1 != 0)
                .count()
                >= 2
        });
        if flashing {
            self.press(Key::Cl, FINGER, stop)?;
            self.run(1.0, stop)?;
        }
        Ok(())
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
        pressure::play(self, position, m, stop)?;
        fidel::extra_pieces(self, position, m, stop)
    }

    /// RV: the machine plays the side to move.
    fn go(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.press(Key::Rv, FINGER, stop)
    }

    fn answer_within(
        &mut self,
        position: &Chess,
        longest: f64,
        stop: &dyn Fn() -> bool,
    ) -> Option<Shown> {
        let Shown { m, at } = pressure::answer(self, position, longest, stop)?;
        fidel::extra_pieces(self, position, m, stop).ok()?;
        Some(Shown { m, at })
    }
}

impl Machine {
    /// Starts a new game as Ronco's interface does: RE, CL.
    pub fn new_game(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.run(1.0, stop)?;
        self.press(Key::Re, 0.5, stop)?;
        self.run(1.0, stop)?;
        self.press(Key::Cl, 0.5, stop)?;
        self.run(1.0, stop)
    }
}

/// The machine switched on, its game new, at `level`.
fn switched_on(fresh: &Machine, level: u8, stop: &dyn Fn() -> bool) -> Result<Machine, Halt> {
    let mut m = fresh.clone();
    m.new_game(stop)?;
    if level != 1 {
        m.set_level(level, stop)?;
    }
    Ok(m)
}

/// A Sensory 12 playing the side to move, kept in step with the game.
#[derive(Clone, Debug)]
pub struct Sensory12 {
    model: Model,
    fresh: Machine,
    level: u8,
    follower: Follower<Machine>,
}

impl Sensory12 {
    pub(crate) fn with_module(mut self, data: &[u8]) -> Self {
        self.fresh.m.mem().cartridge(0x2000, data);
        self
    }

    /// The machine from its MAME set's ROMs in order (`rom::load_set`), at `level` (`1` to
    /// `12`).
    pub fn new(model: Model, set: &[u8], level: &str) -> Sensory12 {
        Sensory12 {
            model,
            fresh: Machine::new(model, set),
            level: parse_level(level).unwrap_or(1),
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

fn parse_level(level: &str) -> Option<u8> {
    level
        .trim()
        .parse::<u8>()
        .ok()
        .filter(|l| (1..=12).contains(l))
}

impl Engine for Sensory12 {
    fn name(&self) -> &str {
        self.model.name()
    }

    /// `Level`: `1` to `12`.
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
