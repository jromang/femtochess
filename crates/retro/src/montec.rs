//! Hegener + Glaser's Mephisto Monte Carlo (1987, Frans Morsch's program) and Monte Carlo IV
//! (1989, Ed Schröder's; its Limited Edition of 1990 twice as fast). The hardware follows MAME's
//! driver (`src/mame/hegenerglaser/montec.cpp`, `mboard.cpp`; BSD-3-Clause, copyright Sandro
//! Ronco, hap):
//!
//! - an R65C02 at 4 MHz (Limited Edition: a W65C02 at 8 MHz), 8 KB of RAM, the program's 32 KB
//!   ROM at `$8000`; an IRQ every 0x2000 cycles (0x4000 on the Limited Edition), acknowledged by
//!   an access to `$2000`;
//! - the modular magnet board: ranks selected with a low bit, a bit per occupied square, an
//!   LED on each square lit through the same selection;
//! - two banks of eight keys, chosen by two bits of the LCD latch, read with the board;
//! - two 4-digit LCDs, each fed a bit at a time by a PCF2112 through the same latch.
//!
//! The ROMs are the user's own (`engines/retro/montec.zip`… on the card), never in this
//! repository.

use std::sync::Arc;
use std::time::Duration;

use crate::bus65::{Io65, Mem, Memory};
use shakmaty::{Bitboard, Rank, Square};

use crate::cmos65::{Chip, Core, blank_image, put};
pub use crate::follow::Halt;
use crate::pcf2112::Pcf2112;

/// Cycles between two looks at the LEDs: not a divisor of the ticks.
const SAMPLE: u64 = 0x7f1;

/// The machines of this family, by their MAME set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Model {
    /// Monte Carlo, versions MC3 and MC2.
    MonteCarlo,
    MonteCarloA,
    MonteCarlo4,
    /// Monte Carlo IV: Limited Edition.
    MonteCarlo4Le,
}

impl Model {
    pub const ALL: [Model; 4] = [
        Model::MonteCarlo,
        Model::MonteCarloA,
        Model::MonteCarlo4,
        Model::MonteCarlo4Le,
    ];

    /// The MAME set, the name on the card (`montec.zip`…).
    pub fn set(self) -> &'static str {
        match self {
            Model::MonteCarlo => "montec",
            Model::MonteCarloA => "monteca",
            Model::MonteCarlo4 => "montec4",
            Model::MonteCarlo4Le => "montec4le",
        }
    }

    /// The machine's name for the screens.
    pub fn name(self) -> &'static str {
        match self {
            Model::MonteCarlo => "Monte Carlo 1987",
            Model::MonteCarloA => "Monte Carlo (MC2) 1987",
            Model::MonteCarlo4 => "Monte Carlo IV 1989",
            Model::MonteCarlo4Le => "Monte Carlo IV LE 1990",
        }
    }

    pub fn of_set(set: &str) -> Option<Model> {
        Model::ALL.into_iter().find(|m| m.set() == set)
    }

    /// Schröder's program (Monte Carlo IV).
    fn four(self) -> bool {
        matches!(self, Model::MonteCarlo4 | Model::MonteCarlo4Le)
    }

    /// The CPU clock.
    pub fn clock(self) -> u64 {
        if self == Model::MonteCarlo4Le {
            8_000_000
        } else {
            4_000_000
        }
    }

    /// Cycles between two IRQs (about 488 a second).
    fn tick(self) -> u64 {
        if self == Model::MonteCarlo4Le {
            0x4000
        } else {
            0x2000
        }
    }

    /// The 64 KB the CPU's addresses read, from the set's ROM (`rom::load_set`): at `$8000`.
    pub fn image(self, set: &[u8]) -> Box<[u8; 0x10000]> {
        let mut image = blank_image(0xff);
        put(&mut image, 0x10000 - set.len().min(0x10000), set);
        image
    }
}

/// The keys, as MAME's `KEY.0` and `KEY.1` ports: (bank, bit).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    /// BOOK, 9.
    Book,
    /// POS, 0.
    Pos,
    Mem,
    Info,
    Cl,
    Lev,
    Ent,
    Res,
    /// Pawn, 1.
    Pawn,
    /// Knight, 2.
    Knight,
    /// Bishop, 3.
    Bishop,
    /// Rook, 4.
    Rook,
    /// Queen, 5.
    Queen,
    /// King, 6.
    King,
    /// Black, 7.
    Black,
    /// White, 8.
    White,
}

impl Key {
    fn bank_bit(self) -> (usize, u8) {
        match self {
            Key::Book => (0, 0x01),
            Key::Pos => (0, 0x02),
            Key::Mem => (0, 0x04),
            Key::Info => (0, 0x08),
            Key::Cl => (0, 0x10),
            Key::Lev => (0, 0x20),
            Key::Ent => (0, 0x40),
            Key::Res => (0, 0x80),
            Key::Pawn => (1, 0x01),
            Key::Knight => (1, 0x02),
            Key::Bishop => (1, 0x04),
            Key::Rook => (1, 0x08),
            Key::Queen => (1, 0x10),
            Key::King => (1, 0x20),
            Key::Black => (1, 0x40),
            Key::White => (1, 0x80),
        }
    }
}

/// The I/O the CPU sees.
#[derive(Clone)]
struct Io {
    /// The board's rank selection (a low bit selects).
    mux: u8,
    /// The board LEDs' byte.
    leds: u8,
    /// The LCD latch: the keys' banks (a low bit each) and the PCF2112s' lines.
    lcd_latch: u8,
    lcds: [Pcf2112; 2],
    occupied: Bitboard,
    /// Keys held down, by bank.
    keys: [u8; 2],
    /// How many looks found each board LED lit, and the looks.
    samples: [u16; 64],
    sampled: u16,
}

impl Io {
    /// The occupied squares of the selected ranks, a high bit each, with the selected banks'
    /// keys.
    #[inline]
    fn input(&self) -> u8 {
        let mut data = 0;
        let selected = !self.mux;
        for rank in 0..8 {
            if selected & (1 << rank) != 0 {
                data |= (self.occupied.0 >> (8 * rank)) as u8;
            }
        }
        for bank in 0..2 {
            if self.lcd_latch & (1 << bank) == 0 {
                data |= self.keys[bank];
            }
        }
        data
    }

    /// Counts the board LEDs on now.
    fn sample(&mut self) {
        self.sampled = self.sampled.saturating_add(1);
        if self.leds == 0 {
            return;
        }
        let selected = !self.mux;
        for rank in 0..8 {
            if selected & (1 << rank) != 0 {
                for file in 0..8 {
                    if self.leds & (1 << file) != 0 {
                        let at = rank * 8 + file;
                        self.samples[at] = self.samples[at].saturating_add(1);
                    }
                }
            }
        }
    }

    /// The LCD latch: one output at a time, the PCF2112s' lines among them.
    fn set_lcd_latch(&mut self, address: u16, value: u8) {
        let bit = 1u8 << (address & 7);
        let on = value & 0x80 != 0;
        self.lcd_latch = if on {
            self.lcd_latch | bit
        } else {
            self.lcd_latch & !bit
        };
        match address & 7 {
            4 => {
                self.lcds[0].set_data(on);
                self.lcds[1].set_data(on);
            }
            5 => self.lcds[1].set_dlen(on),
            6 => {
                self.lcds[0].set_clb(on);
                self.lcds[1].set_clb(on);
            }
            7 => self.lcds[0].set_dlen(on),
            _ => {}
        }
    }
}

impl Io65 for Io {
    fn read(&mut self, mem: &mut Mem<'_>, address: u16) -> u8 {
        match address {
            0x0000..=0x1fff => mem.ram[usize::from(address & 0x1fff)],
            0x8000..=0xffff => mem.rom[usize::from(address)],
            0x2000 => {
                mem.pins.set_irq(false);
                0
            }
            0x2400 => self.input(),
            _ => 0xff,
        }
    }

    fn write(&mut self, mem: &mut Mem<'_>, address: u16, value: u8) {
        match address {
            0x0000..=0x1fff => mem.ram[usize::from(address & 0x1fff)] = value,
            0x2000 => mem.pins.set_irq(false),
            0x2800 => self.mux = value,
            0x2c00 => self.leds = value,
            0x3000..=0x3007 => self.set_lcd_latch(address, value),
            _ => {}
        }
    }
}

/// A Monte Carlo, its time counted in its own cycles.
#[derive(Clone)]
pub struct Machine {
    model: Model,
    cpu: Core<Io>,
    next_tick: u64,
    next_sample: u64,
    /// The board turned round: the Monte Carlo plays White from the top (its ENT at the start,
    /// as Ronco's interface has it).
    turned: bool,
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
    /// The machine switched on for the first time (its memory blank), its pieces in the
    /// starting position, from its set's ROM (`rom::load_set`).
    pub fn new(model: Model, set: &[u8]) -> Machine {
        let rom: Arc<[u8]> = Arc::<[u8; 0x10000]>::from(model.image(set));
        let mut mem = Memory::new(rom, 0x2000);
        mem.map.ram(0x0000, 0x1fff, usize::from);
        mem.map.rom(0x8000, 0xffff, usize::from);
        let io = Io {
            mux: 0xff,
            leds: 0,
            lcd_latch: 0,
            lcds: [Pcf2112::default(); 2],
            occupied: Bitboard::from_rank(Rank::First)
                | Bitboard::from_rank(Rank::Second)
                | Bitboard::from_rank(Rank::Seventh)
                | Bitboard::from_rank(Rank::Eighth),
            keys: [0; 2],
            samples: [0; 64],
            sampled: 0,
        };
        let chip = if model == Model::MonteCarlo4Le {
            Chip::W65c02
        } else {
            Chip::R65c02
        };
        Machine {
            model,
            cpu: Core::new(chip, mem, io),
            next_tick: model.tick(),
            next_sample: SAMPLE,
            turned: false,
        }
    }

    pub fn model(&self) -> Model {
        self.model
    }

    /// The machine's time since it was switched on.
    pub fn seconds(&self) -> f64 {
        self.cpu.cycles() as f64 / self.model.clock() as f64
    }

    /// Runs the machine for `seconds` of its time; `stop` is looked at every tick.
    pub fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let end = self.cpu.cycles() + (seconds * self.model.clock() as f64) as u64;
        let tick = self.model.tick();
        loop {
            let now = self.cpu.cycles();
            if now >= self.next_tick {
                self.next_tick += tick;
                self.cpu.mem().pins.set_irq(true);
                if stop() {
                    return Err(Halt::Stopped);
                }
            }
            if now >= self.next_sample {
                self.next_sample += SAMPLE;
                self.cpu.bus().sample();
            }
            if now >= end {
                return Ok(());
            }
            let deadline = end.min(self.next_tick).min(self.next_sample);
            if !self.cpu.run_until(deadline) {
                return Err(Halt::Crashed);
            }
        }
    }

    /// Presses a key for two thirds of `seconds`, then lets it go for the rest.
    pub fn press(&mut self, key: Key, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let (bank, bit) = key.bank_bit();
        self.cpu.bus().keys[bank] |= bit;
        self.run(seconds * 2.0 / 3.0, stop)?;
        self.cpu.bus().keys[bank] &= !bit;
        self.run(seconds / 3.0, stop)
    }

    /// The square as the machine sees it: turned round if it plays from the top.
    fn seen(&self, square: Square) -> Square {
        if self.turned {
            square.flip_vertical().flip_horizontal()
        } else {
            square
        }
    }

    /// Lifts the piece on `square` (or puts one there), then waits `seconds`.
    pub fn set_square(
        &mut self,
        square: Square,
        occupied: bool,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        let seen = self.seen(square);
        self.cpu.bus().occupied.set(seen, occupied);
        self.run(seconds, stop)
    }

    /// Touches a square as Ronco's interface does to set a level: its piece lifted and put back
    /// (or one put and lifted) in `seconds`.
    pub fn touch(
        &mut self,
        square: Square,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        let occupied = self.cpu.bus_ref().occupied.contains(square);
        self.cpu.bus().occupied.set(square, !occupied);
        self.run(seconds * 2.0 / 3.0, stop)?;
        self.cpu.bus().occupied.set(square, occupied);
        self.run(seconds / 3.0, stop)
    }

    /// The board LEDs on in one look of sixteen or more since the last call, as the machine
    /// sees the board.
    pub fn take_lit(&mut self) -> Bitboard {
        let io = self.cpu.bus();
        let samples = std::mem::replace(&mut io.samples, [0; 64]);
        let n = std::mem::take(&mut io.sampled);
        let mut lit = Bitboard::EMPTY;
        for (i, &count) in samples.iter().enumerate() {
            if n > 0 && count > n / 16 {
                lit.add(Square::new(i as u32));
            }
        }
        lit
    }

    /// The displays' digits as 7-segment patterns, as MAME's outputs `digit0` to `digit7`: the
    /// upper display, then the lower.
    pub fn digits(&self) -> [u8; 8] {
        let io = self.cpu.bus_ref();
        let (a, b) = (io.lcds[0].digits(), io.lcds[1].digits());
        [a[0], a[1], a[2], a[3], b[0], b[1], b[2], b[3]]
    }

    /// The digits as text, `?` for a pattern that is no letter or digit.
    pub fn display_text(&self) -> String {
        self.digits()
            .iter()
            .map(|&d| crate::mephisto::segment_char(d & 0x7f))
            .collect()
    }
}

// ---- The machine as an engine ----

use femtochess_engines::{Engine, Limits, SearchResult};
use shakmaty::{Chess, Move, Position, Role};

use crate::follow::{Clocked, Follower, Hands, Shown, move_from_to};
use crate::mephisto::Key as ModularKey;
use crate::sensors::{self, FINGER, SensorBoard};

impl Model {
    /// The level as Ronco's interfaces write it: the square touched after LEV (`c2`), a file
    /// the machine offers.
    pub fn level(self, text: &str) -> Option<Square> {
        let square: Square = text.trim().to_ascii_lowercase().parse().ok()?;
        let files = if self.four() { 6 } else { 5 };
        (u32::from(square.file()) < files).then_some(square)
    }

    /// The level a new game starts at (Ronco's interfaces).
    fn first_level(self) -> Square {
        if self.four() { Square::A2 } else { Square::C2 }
    }
}

/// The piece a Mephisto's display names: D(ame), T(urm), L(äufer), S(pringer).
fn promotion_letter(segments: u8) -> Option<Role> {
    match segments & 0x7f {
        0x5e => Some(Role::Queen),
        0x31 => Some(Role::Rook),
        0x38 => Some(Role::Bishop),
        0x6d => Some(Role::Knight),
        _ => None,
    }
}

impl Machine {
    /// Sets the level as Ronco's interfaces do: LEV, the level's square touched, ENT (Monte
    /// Carlo IV: CL).
    pub fn set_level(&mut self, level: Square, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.press(Key::Lev, FINGER, stop)?;
        self.run(0.5, stop)?;
        self.touch(level, FINGER, stop)?;
        self.run(0.5, stop)?;
        let close = if self.model.four() { Key::Cl } else { Key::Ent };
        self.press(close, FINGER, stop)
    }

    /// The level LEV shows, its square lit (and CL to leave it).
    pub fn shown_level(&mut self, stop: &dyn Fn() -> bool) -> Result<Option<Square>, Halt> {
        self.press(Key::Lev, FINGER, stop)?;
        self.take_lit();
        self.run(0.5, stop)?;
        let shown = self.take_lit().single_square();
        self.press(Key::Cl, FINGER, stop)?;
        Ok(shown)
    }

    /// The promotion a display shows: `Pr` and the piece.
    fn shown_promotion(&self) -> Option<Role> {
        let d = self.digits();
        let pr = |p: u8, r: u8| p & 0x7f == 0x73 && r & 0x7f == 0x50;
        if pr(d[0], d[1]) {
            promotion_letter(d[3])
        } else if pr(d[4], d[5]) {
            promotion_letter(d[7])
        } else {
            None
        }
    }
}

impl SensorBoard for Machine {
    fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        Machine::run(self, seconds, stop)
    }

    fn seconds(&self) -> f64 {
        Machine::seconds(self)
    }

    /// The modular machines' keys, as this keyboard has them.
    fn press(
        &mut self,
        key: ModularKey,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        let key = match key {
            ModularKey::Cl => Key::Cl,
            ModularKey::Ent => Key::Ent,
            ModularKey::Lev => Key::Lev,
            ModularKey::Pos => Key::Pos,
            ModularKey::Mem => Key::Mem,
            ModularKey::Info => Key::Info,
            ModularKey::A1 => Key::Pawn,
            ModularKey::B2 => Key::Knight,
            ModularKey::C3 => Key::Bishop,
            ModularKey::D4 => Key::Rook,
            ModularKey::E5 => Key::Queen,
            ModularKey::F6 => Key::King,
            ModularKey::Black => Key::Black,
            ModularKey::White => Key::White,
            ModularKey::G7 | ModularKey::H8 => return Machine::run(self, seconds, stop),
        };
        Machine::press(self, key, seconds, stop)
    }

    fn set_square(
        &mut self,
        square: Square,
        occupied: bool,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        Machine::set_square(self, square, occupied, seconds, stop)
    }

    fn display_text(&self) -> String {
        Machine::display_text(self)
    }

    fn display(&self) -> [u8; 4] {
        let d = self.digits();
        [d[0], d[1], d[2], d[3]]
    }

    /// The machine shows its promotion's piece on a display, unasked.
    fn promotion_pages(&self) -> Option<(&'static [ModularKey], ModularKey, ModularKey)> {
        None
    }

    fn promotion_key(&self, role: Role) -> ModularKey {
        match role {
            Role::Rook => ModularKey::D4,
            Role::Bishop => ModularKey::C3,
            Role::Knight => ModularKey::B2,
            _ => ModularKey::E5,
        }
    }

    /// Two LEDs lit (turned round if the board is): a piece of the side to move, and where it
    /// goes; none while both displays show their dot (Ronco's interfaces); a promotion's piece
    /// on a display.
    fn shown_move(&mut self, position: &Chess) -> Option<Move> {
        let lit = self.take_lit();
        let d = self.digits();
        if d[1] & 0x80 != 0 && d[5] & 0x80 != 0 {
            return None;
        }
        let lit: Bitboard = lit.into_iter().map(|s| self.seen(s)).collect();
        let from = (lit & position.us()).single_square()?;
        let to = (lit & !Bitboard::from_square(from)).single_square()?;
        move_from_to(position, from, to, self.shown_promotion())
    }

    /// The piece's key alone (Ronco's interface).
    fn promotion_entered(&self) -> bool {
        false
    }

    /// A second, as Ronco's plugin waits once a move shows.
    fn settle(&self) -> f64 {
        1.0
    }

    /// Longer than the Monte Carlo IV's flashing: the piece's square, then where it goes, a
    /// quarter of a second each.
    fn look(&self) -> f64 {
        0.6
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
        sensors::play(self, position, m, stop)
    }

    /// ENT; the Monte Carlo then plays from the top of the board.
    fn go(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.turned = !self.model.four();
        Machine::press(self, Key::Ent, FINGER, stop)
    }

    fn answer_within(
        &mut self,
        position: &Chess,
        longest: f64,
        stop: &dyn Fn() -> bool,
    ) -> Option<Shown> {
        sensors::answer(self, position, longest, stop)
    }
}

/// The machine switched on and set to `level`, at the starting position.
fn switched_on(fresh: &Machine, level: Square, stop: &dyn Fn() -> bool) -> Result<Machine, Halt> {
    let mut m = fresh.clone();
    m.run(2.0, stop)?;
    if level != m.model.first_level() {
        m.set_level(level, stop)?;
    }
    Ok(m)
}

/// A Monte Carlo playing the side to move, kept in step with the game.
#[derive(Clone, Debug)]
pub struct MonteCarlo {
    model: Model,
    fresh: Machine,
    level: Square,
    follower: Follower<Machine>,
}

impl MonteCarlo {
    /// The machine from its set's ROM (`rom::load_set`), at `level` as Ronco's interfaces write
    /// it ([`Model::level`]; the level it starts at if it is not one).
    pub fn new(model: Model, set: &[u8], level: &str) -> MonteCarlo {
        MonteCarlo {
            model,
            fresh: Machine::new(model, set),
            level: model.level(level).unwrap_or(model.first_level()),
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

impl Engine for MonteCarlo {
    fn name(&self) -> &str {
        self.model.name()
    }

    /// `Level`: the square touched after LEV (`c2`…).
    fn set_option(&mut self, name: &str, value: &str) {
        if self.follower.set_option(name, value) {
            return;
        }
        if !name.eq_ignore_ascii_case("level") {
            return;
        }
        if let Some(level) = self.model.level(value)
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
