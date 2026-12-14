//! Frans Morsch's single-chip program on an HD6301Y0 at 8 MHz ([`crate::cpu::hd6301`]), in three
//! machines: Hegener + Glaser's Mephisto Europa (1988), CXG's Sphinx Chess Professor (1989) and
//! Yeno's 416 XL (1989). The hardware follows MAME's drivers (`src/mame/hegenerglaser/
//! europa.cpp`, `newcrest/professor.cpp` and `yeno/416xl.cpp`, BSD-3-Clause, copyright hap,
//! thanks to Berger):
//!
//! - the program in the MCU's 16 KB of mask ROM, its 256 bytes of RAM;
//! - a button board: port 6 selects its files (a low bit each), port 2 the rows of keys, port 5
//!   reads them (a low bit per pressed square, a rank a bit, or per pressed key);
//! - LEDs driven straight from the ports: a LED beside each rank on port 1, beside each file on
//!   port 4, and the Europa's and the 416 XL's status LEDs on port 3 (the Europa's show a
//!   promotion's piece);
//! - the Professor's LCD on a Sanyo LC7580, fed bit by bit from port 2: it shows the piece of
//!   the machine's promotion.
//!
//! The ROMs are the user's own (`engines/retro/europa.zip`… on the card), never in this
//! repository.

use std::sync::Arc;
use std::time::Duration;

use shakmaty::{Bitboard, File, Rank, Role, Square};

use crate::cpu::hd6301::{Bus, Variant};
pub use crate::follow::Halt;
use crate::hitachi::{Board, Core, Lamps, Lights, Squares};

/// The machines of these drivers, by their MAME set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Model {
    Europa,
    Professor,
    Yeno416Xl,
}

/// The crystal: 8 MHz.
pub const CRYSTAL: u64 = 8_000_000;

impl Model {
    pub const ALL: [Model; 3] = [Model::Europa, Model::Professor, Model::Yeno416Xl];

    /// The MAME set, the name on the card (`europa.zip`…).
    pub fn set(self) -> &'static str {
        match self {
            Model::Europa => "europa",
            Model::Professor => "scprof",
            Model::Yeno416Xl => "y416xl",
        }
    }

    /// The machine's name for the screens.
    pub fn name(self) -> &'static str {
        match self {
            Model::Europa => "Europa 1988",
            Model::Professor => "Chess Professor 1989",
            Model::Yeno416Xl => "416 XL 1989",
        }
    }

    /// The model of a MAME set.
    pub fn of_set(set: &str) -> Option<Model> {
        Model::ALL.into_iter().find(|m| m.set() == set)
    }

    /// The 16 KB of mask ROM at `$C000`, from the set's ROM (`rom::load_set`).
    pub fn image(self, set: &[u8]) -> Arc<[u8; 0x4000]> {
        crate::hitachi::image(&[(0, set)])
    }

    /// The level the machine starts at (Ronco's interfaces).
    fn first_level(self) -> Square {
        match self {
            Model::Europa => Square::A3,
            Model::Professor => Square::A4,
            Model::Yeno416Xl => Square::A5,
        }
    }

    /// The machine plays White from the top of the board: the board is turned around when it
    /// starts the game (Ronco's interfaces).
    fn turns_board(self) -> bool {
        self != Model::Yeno416Xl
    }
}

/// The keys of the three machines, as MAME's `IN.0` to `IN.2` rows; a key a machine lacks does
/// nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Pawn,
    Knight,
    Bishop,
    Rook,
    Queen,
    King,
    /// LEV, Level.
    Level,
    /// The Europa's ENT.
    Enter,
    /// The Europa's and the 416 XL's PLAY.
    Play,
    /// The Professor's Move.
    Move,
    TakeBack,
    /// The Europa's RES, the Professor's Reset, the 416 XL's New Game.
    NewGame,
    /// The Europa's STOP, the Professor's OFF: the machine switched off.
    Stop,
    /// The Europa's MEM, the Professor's Monitor, the 416 XL's Multimove.
    Monitor,
}

impl Key {
    /// The key's row and bit.
    fn row_bit(self, model: Model) -> (usize, u8) {
        let piece = |base: usize| match self {
            Key::Pawn => Some((base, 0x01)),
            Key::Knight => Some((base, 0x02)),
            Key::Bishop => Some((base, 0x04)),
            Key::Rook => Some((base, 0x08)),
            Key::Queen => Some((base, 0x10)),
            Key::King => Some((base, 0x20)),
            _ => None,
        };
        match model {
            Model::Europa => piece(1).unwrap_or(match self {
                Key::Play => (0, 0x01),
                Key::Monitor => (0, 0x04),
                Key::Enter => (0, 0x08),
                Key::Level => (0, 0x20),
                Key::NewGame => (2, 0x01),
                Key::Stop => (2, 0x04),
                _ => (0, 0),
            }),
            Model::Professor => piece(0).unwrap_or(match self {
                Key::TakeBack => (0, 0x40),
                Key::Move => (0, 0x80),
                Key::NewGame => (1, 0x01),
                Key::Level => (1, 0x40),
                Key::Monitor => (1, 0x80),
                Key::Stop => (2, 0x01),
                _ => (0, 0),
            }),
            Model::Yeno416Xl => piece(0).unwrap_or(match self {
                Key::Play => (0, 0x40),
                Key::TakeBack => (0, 0x80),
                Key::NewGame => (1, 0x01),
                Key::Level => (1, 0x02),
                Key::Monitor => (1, 0x08),
                _ => (0, 0),
            }),
        }
    }

    /// The key of a promotion's piece.
    fn of_role(role: Role) -> Key {
        match role {
            Role::Rook => Key::Rook,
            Role::Bishop => Key::Bishop,
            Role::Knight => Key::Knight,
            _ => Key::Queen,
        }
    }
}

/// The Sanyo LC7580 LCD driver, as MAME has it (`lc7580.cpp`): 56 bits shifted in on the clock's
/// rising edge, latched (into one of two latches) when CE falls.
#[derive(Clone, Copy, Debug, Default)]
struct Lc7580 {
    data: bool,
    clk: bool,
    ce: bool,
    shift: u64,
    latch: [u64; 2],
}

impl Lc7580 {
    fn write(&mut self, data: bool, clk: bool, ce: bool) {
        self.data = data;
        if clk && !self.clk {
            self.shift = self.shift >> 1 | u64::from(self.data) << 55;
        }
        self.clk = clk;
        if !ce && self.ce {
            self.latch[usize::from(self.shift >> 55 & 1 != 0)] = self.shift;
        }
        self.ce = ce;
    }

    /// Whether segment `segment` (0 to 51) of common `common` (0 or 1) is on (MAME's
    /// `s<common>.<segment>`).
    fn segment(&self, common: usize, segment: usize) -> bool {
        if self.latch[0] >> 53 & 1 != 0 {
            // Half duty: the commons take the latches' bits in turn.
            let i = 2 * (segment % 52) + (common & 1);
            self.latch[i / 52] >> (i % 52) & 1 != 0
        } else {
            common == 0 && segment < 53 && self.latch[0] >> segment & 1 != 0
        }
    }
}

/// Everything the CPU sees: the ROM and the I/O.
#[derive(Clone)]
struct Io {
    model: Model,
    rom: Arc<[u8; 0x4000]>,
    /// The selected files (bits 0 to 7) and rows of keys (bits 8 to 10), high when selected.
    mux: u16,
    keys: [u8; 3],
    squares: Squares,
    /// The LEDs on ports 1, 3 and 4.
    rows: [Lamps; 3],
    lcd: Lc7580,
    now: u64,
}

impl Bus for Io {
    #[inline]
    fn read(&mut self, address: u16) -> u8 {
        if address >= 0xc000 {
            return self.rom[usize::from(address) & 0x3fff];
        }
        0
    }

    #[inline]
    fn write(&mut self, _address: u16, _value: u8) {}

    fn port_read(&mut self, port: u8) -> u8 {
        if port != 5 {
            return 0xff;
        }
        let mut data = 0;
        for line in 0..3 {
            if self.mux & (0x100 << line) != 0 {
                data |= self.keys[line];
            }
        }
        if self.model == Model::Europa {
            data &= 0x3f;
        }
        for file in 0..8u32 {
            if self.mux & (1 << file) != 0 {
                data |= self.squares.pressed_on_file(file);
            }
        }
        !data
    }

    fn port_write(&mut self, port: u8, value: u8) {
        let lit = u16::from(!value);
        match (port, self.model) {
            (1, _) => self.rows[0].drive(self.now, 1, lit),
            (3, Model::Europa | Model::Yeno416Xl) => self.rows[1].drive(self.now, 1, lit),
            (4, _) => self.rows[2].drive(self.now, 1, lit),
            (6, _) => self.mux = (self.mux & 0x700) | u16::from(!value),
            (2, Model::Europa) => {
                let lines = (!value & 0x03) | (!value >> 2 & 0x04);
                self.mux = (self.mux & 0xff) | u16::from(lines) << 8;
            }
            (2, Model::Professor) => {
                self.mux = (self.mux & 0xff) | (u16::from(!value) << 8 & 0x700);
                self.lcd
                    .write(value & 0x10 != 0, value & 0x20 != 0, value & 0x40 != 0);
            }
            (2, Model::Yeno416Xl) => {
                self.mux = (self.mux & 0xff) | (u16::from(!value) << 8 & 0x300);
            }
            _ => {}
        }
    }
}

impl Board for Io {
    #[inline]
    fn set_now(&mut self, now: u64) {
        self.now = now;
    }

    fn next_event(&self) -> u64 {
        self.squares.next_event()
    }

    fn service(&mut self, _cpu: &mut crate::cpu::hd6301::Cpu, now: u64) {
        self.squares.service(now);
    }
}

/// How long a pressed square reads pressed (MAME's sensor board delay: 150 ms), in seconds.
const PRESSED: f64 = 0.15;

/// A Europa, Chess Professor or 416 XL, its time counted in its E cycles.
#[derive(Clone)]
pub struct Machine {
    model: Model,
    core: Core<Io>,
    looked: u64,
    /// The status LEDs at the last look.
    last_status: Option<Lights>,
    /// The board is turned around: the machine plays White from the top.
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
        let io = Io {
            model,
            rom: model.image(set),
            mux: 0,
            keys: [0; 3],
            squares: Squares::default(),
            rows: [Lamps::default(), Lamps::default(), Lamps::default()],
            lcd: Lc7580::default(),
            now: 0,
        };
        Machine {
            model,
            core: Core::new(Variant::Hd6301Y0, io, CRYSTAL),
            looked: 0,
            last_status: None,
            turned: false,
        }
    }

    pub fn model(&self) -> Model {
        self.model
    }

    /// The machine's time since it was switched on.
    pub fn seconds(&self) -> f64 {
        self.core.seconds()
    }

    /// Runs the machine for `seconds` of its time; `stop` is looked at now and then.
    pub fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.core.run(seconds, stop)
    }

    /// Whether the machine is switched off (its CPU in standby).
    pub fn standby(&self) -> bool {
        self.core.cpu.standby()
    }

    /// ON: switches a machine in standby back on.
    pub fn switch_on(&mut self) {
        if self.core.cpu.standby() {
            self.core.reset();
        }
    }

    /// Presses a key for two thirds of `seconds`, then lets it go for the rest.
    pub fn press(&mut self, key: Key, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let (row, bit) = key.row_bit(self.model);
        self.core.board.keys[row % 3] |= bit;
        self.run(seconds * 2.0 / 3.0, stop)?;
        self.core.board.keys[row % 3] &= !bit;
        self.run(seconds / 3.0, stop)
    }

    /// The machine's square for a square of the board: turned around if the board is.
    fn board_square(&self, square: Square) -> Square {
        if self.turned {
            square.flip_vertical().flip_horizontal()
        } else {
            square
        }
    }

    /// Presses `square` for a moment, then waits for the rest of `seconds`.
    pub fn press_square(
        &mut self,
        square: Square,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        let square = self.board_square(square);
        let until = self.core.cycles() + self.core.cycles_in(PRESSED);
        let squares = &mut self.core.board.squares;
        squares.pressed = Some(square);
        squares.until = until;
        self.run(seconds, stop)
    }

    /// The LEDs since the last look, by port: row 0 the ranks' (port 1, column 0 the first
    /// rank), row 1 the status LEDs (port 3), row 2 the files' (port 4, column 0 the a-file).
    pub fn leds(&mut self) -> [Lights; 3] {
        let now = self.core.cycles();
        let since = std::mem::replace(&mut self.looked, now);
        let rows = &mut self.core.board.rows;
        [
            rows[0].take(since, now),
            rows[1].take(since, now),
            rows[2].take(since, now),
        ]
    }

    /// The Professor's LCD: whether segment `segment` of common `common` is on (MAME's
    /// `s<common>.<segment>`).
    pub fn lcd_segment(&self, common: usize, segment: usize) -> bool {
        self.core.board.lcd.segment(common, segment)
    }
}

// ---- The machine as an engine ----

use femtochess_engines::{Engine, Limits, SearchResult};
use shakmaty::{Chess, Move, Position};

use crate::follow::{Clocked, Follower, Hands, Shown};
use crate::r65c02::{self, FINGER, PAUSE, Sensory};

/// An LED on for this share of a look is lit.
const LIT: f32 = 0.03;
/// A short press, as Ronco's interfaces press keys and squares while setting a level.
const TAP: f64 = 0.5;

/// A level: the square pressed after Level (`a1` to `h8`).
fn level_square(level: &str) -> Option<Square> {
    let level = level.trim().to_ascii_lowercase();
    let mut chars = level.chars();
    let file = File::from_char(chars.next()?)?;
    let rank = Rank::from_char(chars.next()?)?;
    chars
        .next()
        .is_none()
        .then(|| Square::from_coords(file, rank))
}

impl Machine {
    /// Sets the level as Ronco's interfaces do: Level, the level's square, then ENT (Europa) or
    /// Level again; with a pause after each (the program reads a key once it is let go).
    pub fn set_level(&mut self, level: &str, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let Some(square) = level_square(level) else {
            return Ok(());
        };
        self.press(Key::Level, TAP, stop)?;
        self.run(TAP, stop)?;
        self.press_square(square, TAP, stop)?;
        self.run(TAP, stop)?;
        let close = if self.model == Model::Europa {
            Key::Enter
        } else {
            Key::Level
        };
        self.press(close, TAP, stop)
    }

    /// The squares lit by a file's LED and a rank's, on the machine's board.
    fn lit_squares(leds: &[Lights; 3]) -> Bitboard {
        let mut lit = Bitboard::EMPTY;
        for f in 0..8usize {
            if leds[2].duty(0, f) <= LIT {
                continue;
            }
            for r in 0..8usize {
                if leds[0].duty(0, r) > LIT {
                    lit.add(Square::from_coords(
                        File::new(f as u32),
                        Rank::new(r as u32),
                    ));
                }
            }
        }
        lit
    }

    /// The level the LEDs show (the square of its file's and its rank's LEDs), after Level.
    pub fn shown_level(&mut self) -> Option<Square> {
        Machine::lit_squares(&self.leds()).single_square()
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

    fn press_promotion(&mut self, role: Role, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.press(Key::of_role(role), FINGER, stop)
    }

    fn look(&mut self) -> Bitboard {
        let leds = self.leds();
        self.last_status = Some(leds[1]);
        let lit = Machine::lit_squares(&leds);
        if self.turned {
            lit.into_iter()
                .map(|s| s.flip_vertical().flip_horizontal())
                .collect()
        } else {
            lit
        }
    }

    /// The Europa: the piece's status LED at the last look; the Professor: the piece's symbol
    /// on the LCD (Ronco's interfaces).
    fn promotion(&mut self, _to: Square) -> Option<Role> {
        match self.model {
            Model::Europa => {
                let status = self.last_status?;
                [
                    (6, Role::Queen),
                    (5, Role::Rook),
                    (4, Role::Bishop),
                    (3, Role::Knight),
                ]
                .into_iter()
                .find(|&(c, _)| status.duty(0, c) > LIT)
                .map(|(_, role)| role)
            }
            Model::Professor => [
                (28, Role::Queen),
                (26, Role::Rook),
                (24, Role::Bishop),
                (15, Role::Knight),
            ]
            .into_iter()
            .find(|&(s, _)| self.lcd_segment(0, s))
            .map(|(_, role)| role),
            Model::Yeno416Xl => None,
        }
    }

    /// The Europa and the Professor want the promotion's square pressed once more (Ronco's
    /// interfaces).
    fn after_promotion(&mut self, to: Square, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        if self.model != Model::Yeno416Xl {
            self.press_square(to, FINGER, stop)?;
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
        r65c02::play(self, position, m, stop)
    }

    /// ENT (Europa), Move (Professor), Play (416 XL): the machine plays White; the Europa and
    /// the Professor from the top of the board, which is turned around (Ronco's interfaces).
    fn go(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let key = match self.model {
            Model::Europa => Key::Enter,
            Model::Professor => Key::Move,
            Model::Yeno416Xl => Key::Play,
        };
        self.turned = self.model.turns_board();
        self.press(key, TAP, stop)
    }

    /// The machine's move; the 416 XL's promotion is tried on its piece keys (Ronco's
    /// interface).
    fn answer_within(
        &mut self,
        position: &Chess,
        longest: f64,
        stop: &dyn Fn() -> bool,
    ) -> Option<Shown> {
        let Shown { m, at } = r65c02::answer(self, position, longest, stop)?;
        if self.model != Model::Yeno416Xl || !m.is_promotion() {
            return Some(Shown { m, at });
        }
        let role = self.tried_promotion(m.to(), stop).ok()?;
        crate::follow::move_from_to(position, m.from()?, m.to(), Some(role))
            .map(|m| Shown { m, at })
    }
}

impl Machine {
    /// The 416 XL's promotion to `to`: the piece keys pressed in turn until the rank's LED goes
    /// out, the machine taking the right one (a queen if none does).
    fn tried_promotion(&mut self, to: Square, stop: &dyn Fn() -> bool) -> Result<Role, Halt> {
        let rank = usize::from(self.board_square(to).rank());
        for role in [Role::Queen, Role::Knight, Role::Bishop, Role::Rook] {
            self.press(Key::of_role(role), TAP, stop)?;
            self.leds();
            self.run(TAP, stop)?;
            let duty = self.leds()[0].duty(0, rank);
            if duty <= LIT {
                return Ok(role);
            }
        }
        Ok(Role::Queen)
    }
}

/// How long the machines' LED test lasts when they are switched on (seconds).
pub const WAKING: f64 = 8.0;

/// The machine switched on and set to `level` (Ronco's interfaces: some seconds to wake, the
/// level set if it is not the first).
fn switched_on(fresh: &Machine, level: Square, stop: &dyn Fn() -> bool) -> Result<Machine, Halt> {
    let mut m = fresh.clone();
    m.run(WAKING, stop)?;
    m.switch_on();
    if level != m.model.first_level() {
        m.set_level(&level.to_string(), stop)?;
    }
    m.run(PAUSE, stop)?;
    Ok(m)
}

/// A Europa, Chess Professor or 416 XL playing the side to move, kept in step with the game.
#[derive(Clone, Debug)]
pub struct Morsch {
    model: Model,
    fresh: Machine,
    level: Square,
    follower: Follower<Machine>,
}

impl Morsch {
    /// The machine from its set's ROM (`rom::load_set`), at `level`: the square pressed after
    /// Level (`a2` plays 5 s a move on the Europa, `a4` on the others).
    pub fn new(model: Model, set: &[u8], level: &str) -> Morsch {
        Morsch {
            model,
            fresh: Machine::new(model, set),
            level: level_square(level).unwrap_or(model.first_level()),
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
        let m = self.follower.find(
            || switched_on(fresh, level, stop),
            position,
            history,
            longest,
            stop,
        )?;
        position.is_legal(m).then_some(m)
    }
}

impl Engine for Morsch {
    fn name(&self) -> &str {
        self.model.name()
    }

    /// `Level`: the square pressed after Level, `a1` to `h8`.
    fn set_option(&mut self, name: &str, value: &str) {
        if self.follower.set_option(name, value) {
            return;
        }
        if !name.eq_ignore_ascii_case("level") {
            return;
        }
        if let Some(level) = level_square(value)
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
