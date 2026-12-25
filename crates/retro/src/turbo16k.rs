//! Kaplan and Barnes's program on SciSys's single-chip machines: the Turbo 16K (1986), Tandy's
//! 1850 Deluxe Table Chess (1986) and the Conquistador (1988), on a Hitachi HD6301Y0 running its
//! own 16 KB of mask ROM ([`crate::cpu::hd6301`]). The hardware follows MAME's driver
//! (`src/mame/saitek/turbo16k.cpp`, BSD-3-Clause, copyright hap, thanks to Sean Riddle):
//!
//! - no memory but the chip's: its 256 bytes of RAM and its ROM at `$C000`;
//! - port 3 selects the lines of the button board and of the two rows of keys (a low bit
//!   each); port 5 reads the selected files' squares pressed, port 6 the keys;
//! - a LED beside each rank (port 1) and below each file (port 4), red or green as P65 and P66
//!   choose (one colour on the 1850);
//! - port 2 reads the crystal's frequency on P23 and P27: 12 MHz on the Turbo 16K and the
//!   Conquistador, 8 MHz on the 1850, Companion III and Team-Mate;
//! - the Conquistador scrambles its lines: its keys and squares are read through ports 5 and
//!   6 in another order, its LEDs wired in another order.
//!
//! The ROMs are the user's own (`engines/retro/turbo16k.zip`… on the card), never in this
//! repository.

use std::sync::Arc;
use std::time::Duration;

use shakmaty::{Bitboard, File, Rank, Role, Square};

use crate::bus8::{Io63, Map};
use crate::cpu::hd6301::{Cpu, Variant};
pub use crate::follow::Halt;
use crate::hitachi::{Core, Lamps, Lights, Memories, Squares};

/// The machines of this driver, by their MAME set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Model {
    Turbo16k,
    /// Tandy's 1850 Deluxe Table Chess (model 60-2199), the older program (SX4A).
    T1850,
    Companion3,
    TeamMate,
    Conquistador,
}

impl Model {
    pub const ALL: [Model; 5] = [
        Model::Companion3,
        Model::TeamMate,
        Model::Turbo16k,
        Model::T1850,
        Model::Conquistador,
    ];

    /// The MAME set, the name on the card (`turbo16k.zip`…).
    pub fn set(self) -> &'static str {
        match self {
            Model::Turbo16k => "turbo16k",
            Model::T1850 => "t1850",
            Model::Companion3 => "compan3",
            Model::TeamMate => "tmate",
            Model::Conquistador => "conquist",
        }
    }

    /// The machine's name for the screens.
    pub fn name(self) -> &'static str {
        match self {
            Model::Turbo16k => "Turbo 16K 1986",
            Model::T1850 => "1850 Table Chess 1986",
            Model::Companion3 => "Companion III 1986",
            Model::TeamMate => "Team-Mate 1988",
            Model::Conquistador => "Conquistador 1988",
        }
    }

    /// The model of a MAME set.
    pub fn of_set(set: &str) -> Option<Model> {
        Model::ALL.into_iter().find(|m| m.set() == set)
    }

    /// The crystal: 12 MHz, 8 MHz on the 1850, Companion III and Team-Mate.
    pub fn crystal(self) -> u64 {
        if matches!(self, Model::T1850 | Model::Companion3 | Model::TeamMate) {
            8_000_000
        } else {
            12_000_000
        }
    }

    /// The 16 KB of mask ROM at `$C000`, from the set's ROM (`rom::load_set`).
    pub fn image(self, set: &[u8]) -> Arc<[u8; 0x4000]> {
        crate::hitachi::image(&[(0, set)])
    }

    fn conquistador_wiring(self) -> bool {
        matches!(self, Model::Conquistador | Model::TeamMate)
    }

    /// The level the machine starts at (Ronco's interfaces).
    pub fn first_level(self) -> &'static str {
        if self.conquistador_wiring() { "3" } else { "1" }
    }

    /// How long the machine takes to wake when switched on (its LEDs sweep the board), in
    /// seconds: keys pressed sooner are not seen.
    pub fn waking(self) -> f64 {
        match self {
            Model::Turbo16k | Model::Companion3 => 11.0,
            Model::T1850 => 10.0,
            Model::Conquistador | Model::TeamMate => 7.0,
        }
    }

    /// Whether the board is turned around when the machine plays White (Ronco's interfaces).
    fn turns_board(self) -> bool {
        !self.conquistador_wiring()
    }

    /// Whether a castling's rook is pressed too (Ronco's interfaces: not on the 1850).
    fn presses_rook(self) -> bool {
        self != Model::T1850
    }
}

/// The keys, as MAME's `IN.0` and `IN.1` rows: (row, bit).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    King,
    Queen,
    Rook,
    Bishop,
    Knight,
    Pawn,
    Color,
    /// Sound (Coach on the Conquistador, which has no Sound key).
    Sound,
    /// Stop: the machine switched off.
    Stop,
    NewGame,
    TakeBack,
    SetUp,
    Play,
    /// Multi Move (Non Auto on the Conquistador).
    MultiMove,
    Level,
    /// Display Move (Info on the Conquistador, Memory on the 1850's other key).
    DisplayMove,
}

impl Key {
    fn row_bit(self, model: Model) -> (usize, u8) {
        if model.conquistador_wiring() {
            return match self {
                Key::Sound => (0, 0x01),
                Key::TakeBack => (0, 0x02),
                Key::Queen => (0, 0x04),
                Key::Knight => (0, 0x08),
                Key::Rook => (0, 0x10),
                Key::NewGame => (0, 0x20),
                Key::Level => (0, 0x40),
                Key::Color => (0, 0x80),
                Key::MultiMove => (1, 0x01),
                Key::Play => (1, 0x02),
                Key::King => (1, 0x04),
                Key::Pawn => (1, 0x08),
                Key::Bishop => (1, 0x10),
                Key::SetUp => (1, 0x20),
                Key::Stop => (1, 0x40),
                Key::DisplayMove => (1, 0x80),
            };
        }
        match self {
            Key::Pawn => (0, 0x01),
            Key::Knight => (0, 0x02),
            Key::Bishop => (0, 0x04),
            Key::Rook => (0, 0x08),
            Key::King => (0, 0x10),
            Key::Color => (0, 0x20),
            Key::Sound => (0, 0x40),
            Key::Stop => (0, 0x80),
            Key::NewGame => (1, 0x01),
            Key::TakeBack => (1, 0x02),
            Key::SetUp => (1, 0x04),
            Key::Play => (1, 0x08),
            Key::Queen => (1, 0x10),
            Key::MultiMove => (1, 0x20),
            Key::Level => (1, 0x40),
            Key::DisplayMove => (1, 0x80),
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

/// MAME's 8-bit `bitswap`: bit 7 of the result is bit `order[0]` of `x`, and so on.
#[inline]
fn bitswap(x: u8, order: [u8; 8]) -> u8 {
    let mut r = 0;
    for (i, &b) in order.iter().enumerate() {
        r |= ((x >> b) & 1) << (7 - i);
    }
    r
}

/// Everything the CPU sees beyond its memory: the board, the keys, the LEDs.
#[derive(Clone)]
struct Io {
    model: Model,
    /// The lines port 3 selects (a high bit each, unscrambled).
    mux: u8,
    /// The LEDs' columns from ports 1 (bits 0 to 7) and 4 (8 to 15).
    led_data: u16,
    /// The colours P65 and P66 select.
    led_select: u8,
    keys: [u8; 2],
    squares: Squares,
    /// The board's LEDs: row 0 always, rows 1 and 2 the colours.
    lamps: Lamps,
    /// Port 2: the frequency selection on P23 and P27.
    freq: u8,
    now: u64,
}

impl Io {
    fn update_lamps(&mut self) {
        self.lamps
            .drive(self.now, u16::from(self.led_select) << 1 | 1, self.led_data);
    }

    /// The selected files' squares pressed: bit 0 for the eighth rank (MAME reads them
    /// reversed).
    #[inline]
    fn board(&self) -> u8 {
        match self.squares.pressed {
            Some(s) if self.mux >> (u32::from(s.file()) & 7) & 1 != 0 => {
                0x80 >> (u32::from(s.rank()) & 7)
            }
            _ => 0,
        }
    }

    /// The rows of keys with a selected line pressed: bit 0 for `IN.0`.
    fn buttons(&self) -> u8 {
        u8::from(self.mux & self.keys[0] != 0) | u8::from(self.mux & self.keys[1] != 0) << 1
    }
}

impl Io63 for Io {
    fn port_read(&mut self, _now: u64, port: u8) -> u8 {
        match (port, self.model) {
            (2, _) => self.freq,
            (5, Model::Conquistador | Model::TeamMate) => {
                let data = (!self.buttons() & 3) | (!self.board()) << 2;
                bitswap(data, [7, 4, 3, 5, 2, 6, 1, 0])
            }
            (5, _) => !self.board(),
            (6, Model::Conquistador | Model::TeamMate) => {
                let board = !self.board();
                (board >> 6 & 1) << 1 | (board >> 7 & 1) | 0xfc
            }
            (6, _) => !self.buttons(),
            _ => 0xff,
        }
    }

    fn port_write(&mut self, now: u64, port: u8, value: u8) {
        self.now = now;
        match port {
            1 => {
                self.led_data = (self.led_data & 0xff00) | u16::from(!value);
                self.update_lamps();
            }
            3 => {
                self.mux = if self.model.conquistador_wiring() {
                    bitswap(!value, [0, 1, 2, 7, 6, 3, 5, 4])
                } else {
                    !value
                };
            }
            4 => {
                self.led_data = (self.led_data & 0x00ff) | u16::from(!value) << 8;
                self.update_lamps();
            }
            6 => {
                self.led_select = !value >> 5 & 3;
                self.update_lamps();
            }
            _ => {}
        }
    }

    fn next_event(&self) -> u64 {
        self.squares.next_event()
    }

    fn service(&mut self, _cpu: &mut Cpu, now: u64) {
        self.squares.service(now);
    }
}

/// How long a pressed square reads pressed (MAME's sensor board delay: 150 ms), in seconds.
const PRESSED: f64 = 0.15;

/// A Turbo 16K, 1850 or Conquistador, its time counted in its E cycles.
#[derive(Clone)]
pub struct Machine {
    model: Model,
    core: Core<Io>,
    looked: u64,
    /// The board is turned around: the machine plays White from the top.
    turned: bool,
    /// The square the machine's promotion went to, once it is pressed there.
    promoted: Option<Square>,
    /// A castling's rook, which the 1850 follows unseen.
    rook: UnseenRook,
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
    /// The machine switched on for the first time (its memory blank), from its set's ROM
    /// (`rom::load_set`).
    pub fn new(model: Model, set: &[u8]) -> Machine {
        let io = Io {
            model,
            mux: 0,
            led_data: 0,
            led_select: 0,
            keys: [0; 2],
            squares: Squares::default(),
            lamps: Lamps::default(),
            // The unused lines read high; P27 set for 12 MHz, P23 for 8 MHz.
            freq: if model.crystal() == 8_000_000 {
                0x7f
            } else {
                0xf7
            },
            now: 0,
        };
        // The mask ROM at $C000.
        let memories = Memories {
            map: Map::new().window(0xc000..0x1_0000, 0),
            rom: model.image(set),
            ram: 0,
        };
        let mut core = Core::new(Variant::Hd6301Y0, io, model.crystal(), memories);
        // The frequency lines are read even as outputs.
        core.cpu.set_input_override(2, 0x88);
        Machine {
            model,
            core,
            looked: 0,
            turned: false,
            promoted: None,
            rook: UnseenRook::default(),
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

    /// Go: switches a machine in standby back on.
    pub fn go(&mut self) {
        if self.core.cpu.standby() {
            self.core.reset();
            self.core.cpu.set_input_override(2, 0x88);
        }
    }

    /// Presses a key for two thirds of `seconds`, then lets it go for the rest.
    pub fn press(&mut self, key: Key, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let (row, bit) = key.row_bit(self.model);
        self.core.board.keys[row & 1] |= bit;
        self.run(seconds * 2.0 / 3.0, stop)?;
        self.core.board.keys[row & 1] &= !bit;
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

    /// The board's LEDs since the last look: row 0 any colour (the 1850's), rows 1 and 2 the
    /// red and the green; columns 0 to 7 from port 1, 8 to 15 from port 4.
    pub fn leds(&mut self) -> Lights {
        let now = self.core.cycles();
        let since = std::mem::replace(&mut self.looked, now);
        self.core.board.lamps.take(since, now)
    }

    /// The file LEDs and the rank LEDs lit (bit 0 for the a-file, for the first rank), as
    /// Ronco's interfaces read them: in either colour, in the one colour on the 1850.
    fn lit_lines(&self, leds: &Lights) -> (u8, u8) {
        // The columns of the files a to h and of the ranks 1 to 8.
        let (files, ranks): ([usize; 8], [usize; 8]) = match self.model {
            Model::Conquistador | Model::TeamMate => {
                ([7, 6, 5, 4, 3, 13, 14, 15], [8, 9, 10, 11, 12, 2, 1, 0])
            }
            _ => ([8, 9, 10, 11, 12, 13, 14, 15], [7, 6, 5, 4, 3, 2, 1, 0]),
        };
        let rows: &[usize] = if self.model == Model::T1850 {
            &[0]
        } else {
            &[1, 2]
        };
        let lit = |column: usize| rows.iter().any(|&r| leds.duty(r, column) > LIT);
        let bits = |columns: [usize; 8]| {
            columns
                .iter()
                .enumerate()
                .filter(|&(_, &c)| lit(c))
                .fold(0u8, |b, (i, _)| b | 1 << i)
        };
        (bits(files), bits(ranks))
    }

    /// The machine's squares lit: a file's LED and a rank's.
    fn lit_squares(&self, leds: &Lights) -> Bitboard {
        let (files, ranks) = self.lit_lines(leds);
        let mut squares = Bitboard::EMPTY;
        for f in 0..8u32 {
            for r in 0..8u32 {
                if files >> f & 1 != 0 && ranks >> r & 1 != 0 {
                    squares.add(Square::from_coords(File::new(f), Rank::new(r)));
                }
            }
        }
        squares
    }

    /// The level the LEDs show after Level: `1` to `8` a rank's LED, `A` to `H` a file's
    /// (level `0` lights none).
    pub fn shown_level(&mut self) -> Option<char> {
        let leds = self.leds();
        let (files, ranks) = self.lit_lines(&leds);
        match (files, ranks) {
            (0, r) if r.is_power_of_two() => Some(char::from(b'1' + r.trailing_zeros() as u8)),
            (f, 0) if f.is_power_of_two() => Some(char::from(b'A' + f.trailing_zeros() as u8)),
            _ => None,
        }
    }
}

// ---- The machine as an engine ----

use femtochess_engines::{Engine, Limits, SearchResult};
use shakmaty::{Chess, Move, Position};

use crate::companion2::UnseenRook;
use crate::follow::{Clocked, Follower, Hands, Shown};
use crate::r65c02::{self, FINGER, Sensory};

/// An LED on for this share of a look is lit.
const LIT: f32 = 0.03;
/// A press while setting a level, as Ronco's interfaces press.
const TAP: f64 = 0.5;
/// The levels, in the order Level steps through them.
const LEVELS: &str = "012345678ABCDEFGH";

/// A level of the machine (`0` to `8`, `A` to `H`): its place in [`LEVELS`].
fn level_index(level: &str) -> Option<u8> {
    let level = level.trim().to_ascii_uppercase();
    if level.len() != 1 {
        return None;
    }
    LEVELS.find(level.as_str()).map(|i| i as u8)
}

impl Machine {
    /// Sets the level from `from` (the level the machine is at) to `level`, as Ronco's
    /// interfaces do: Level once to show the level, once more for each step, then Set Up twice.
    pub fn set_level(
        &mut self,
        from: &str,
        level: &str,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        let (Some(from), Some(to)) = (level_index(from), level_index(level)) else {
            return Ok(());
        };
        if from == to {
            return Ok(());
        }
        let steps = (to + 17 - from) % 17;
        for _ in 0..=steps {
            self.press(Key::Level, TAP, stop)?;
        }
        self.press(Key::SetUp, TAP, stop)?;
        self.press(Key::SetUp, TAP, stop)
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
        // The 1850 follows a castling's rook unseen: its presses are skipped.
        if !self.model.presses_rook() && self.rook.skips(square) {
            return self.run(seconds, stop);
        }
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
        self.press(Key::of_role(role), TAP, stop)
    }

    fn look(&mut self) -> Bitboard {
        let leds = self.leds();
        let lit = self.lit_squares(&leds);
        if self.turned {
            lit.into_iter()
                .map(|s| s.flip_vertical().flip_horizontal())
                .collect()
        } else {
            lit
        }
    }

    /// The machine's own promotion, as Ronco's interfaces find it: once the pawn is down, its
    /// square stays lit until the piece's key is pressed; the keys of the queen, the rook, the
    /// bishop and the knight are tried in turn.
    fn promotion(&mut self, to: Square) -> Option<Role> {
        if self.promoted != Some(to) {
            self.promoted = Some(to);
            return None;
        }
        self.promoted = None;
        let never = || false;
        for role in [Role::Queen, Role::Rook, Role::Bishop, Role::Knight] {
            self.press(Key::of_role(role), TAP, &never).ok()?;
            self.leds();
            self.run(TAP, &never).ok()?;
            if !self.look().contains(to) {
                return Some(role);
            }
        }
        None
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
        self.rook.expect(position);
        r65c02::play(self, position, m, stop)
    }

    /// Play: the machine plays White from the starting position (the board turned around but
    /// on the Conquistador, as Ronco's interfaces do).
    fn go(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.turned = self.model.turns_board();
        self.press(Key::Play, FINGER, stop)
    }

    fn answer_within(
        &mut self,
        position: &Chess,
        longest: f64,
        stop: &dyn Fn() -> bool,
    ) -> Option<Shown> {
        self.rook.expect(position);
        r65c02::answer(self, position, longest, stop)
    }
}

/// The machine switched on and set to `level` (Ronco's interfaces: some seconds to wake, the
/// level set if it is not the first; no New Game).
fn switched_on(fresh: &Machine, level: &str, stop: &dyn Fn() -> bool) -> Result<Machine, Halt> {
    let mut m = fresh.clone();
    m.run(m.model.waking(), stop)?;
    m.go();
    m.set_level(m.model.first_level(), level, stop)?;
    m.run(0.5, stop)?;
    Ok(m)
}

/// A Turbo 16K, 1850 or Conquistador playing the side to move, kept in step with the game.
#[derive(Clone, Debug)]
pub struct Turbo16k {
    model: Model,
    fresh: Machine,
    level: String,
    follower: Follower<Machine>,
}

impl Turbo16k {
    /// The machine from its set's ROM (`rom::load_set`), at `level`: `0` to `8` or `A` to `H`
    /// (`2` plays 5 s a move on the Turbo 16K, `4` on the Conquistador).
    pub fn new(model: Model, set: &[u8], level: &str) -> Turbo16k {
        let level = match level_index(level) {
            Some(index) => LEVELS[usize::from(index)..][..1].to_string(),
            None => model.first_level().to_string(),
        };
        Turbo16k {
            model,
            fresh: Machine::new(model, set),
            level,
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

impl Engine for Turbo16k {
    fn name(&self) -> &str {
        self.model.name()
    }

    /// `Level`: `0` to `8`, `A` to `H`.
    fn set_option(&mut self, name: &str, value: &str) {
        if self.follower.set_option(name, value) {
            return;
        }
        if !name.eq_ignore_ascii_case("level") {
            return;
        }
        if let Some(index) = level_index(value) {
            let level = LEVELS[usize::from(index)..][..1].to_string();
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
