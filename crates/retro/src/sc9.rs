//! Fidelity's Sensory Chess Challenger "9" (1982), Dan and Kathe Spracklen's program on an NMOS
//! 6502, in its three revisions, and Fidelity Deutschland's Sensory 9 Playmatic S (1983), the
//! same on a board of magnets at twice the speed. The hardware follows MAME's driver
//! (`src/mame/fidelity/sc9.cpp`, BSD-3-Clause, copyright hap, thanks to Berger and
//! yoyo_chessboard):
//!
//! - an NMOS 6502 at 1.5 MHz (revisions B and C, no crystal), 1.95 MHz (revision D) or 3 MHz
//!   (Playmatic S); 2 KB of RAM, 16 KB of ROM at `$C000`;
//! - an IRQ 600 times a second;
//! - a latch selects, through a decoder, a file of the board, a row of LEDs or the keys; the
//!   LEDs' latch lights the row's eight LEDs, on the squares;
//! - a pressure-sensory board (the Playmatic: magnets), an LED on each square.
//!
//! The ROMs are the user's own (`engines/retro/fscc9.zip`… on the card), never in this
//! repository.

use std::time::Duration;

use crate::bus65::{Io65, Mem, Memory};
use shakmaty::{Bitboard, Square};

use crate::fidel::{self, Chip, Clocks, Glow, Lines, Machine6502, Recent, Squares, Wiring};
pub use crate::follow::Halt;

/// The machines of this family, by their MAME set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Model {
    /// Revision D, at 1.95 MHz.
    Sensory9,
    /// Revisions B and C, at 1.5 MHz.
    Sensory9B,
    Sensory9C,
    PlaymaticS,
}

impl Model {
    pub const ALL: [Model; 4] = [
        Model::Sensory9,
        Model::Sensory9B,
        Model::Sensory9C,
        Model::PlaymaticS,
    ];

    /// The MAME set, the name on the card (`fscc9.zip`…).
    pub fn set(self) -> &'static str {
        match self {
            Model::Sensory9 => "fscc9",
            Model::Sensory9B => "fscc9b",
            Model::Sensory9C => "fscc9c",
            Model::PlaymaticS => "fscc9ps",
        }
    }

    /// The machine's name for the screens.
    pub fn name(self) -> &'static str {
        match self {
            Model::Sensory9 => "Sensory 9 1982",
            Model::Sensory9B => "Sensory 9 (rev. B) 1982",
            Model::Sensory9C => "Sensory 9 (rev. C) 1982",
            Model::PlaymaticS => "Sensory 9 Playmatic S 1983",
        }
    }

    pub fn of_set(set: &str) -> Option<Model> {
        Model::ALL.into_iter().find(|m| m.set() == set)
    }

    /// The CPU clock.
    pub fn clock(self) -> u32 {
        match self {
            Model::Sensory9 => 1_950_000,
            Model::Sensory9B | Model::Sensory9C => 1_500_000,
            Model::PlaymaticS => 3_000_000,
        }
    }

    fn magnets(self) -> bool {
        self == Model::PlaymaticS
    }

    fn clocks(self) -> Clocks {
        Clocks {
            chip: Chip::Nmos,
            clock: self.clock(),
            irq_hz: 600,
            irq_ns: 41_000,
            divider: 1,
        }
    }

    /// The CPU's 64 KB from the set's ROMs in order (`rom::load_set`): 16 KB at `$C000`.
    pub fn image(self, set: &[u8]) -> Vec<u8> {
        let mut image = fidel::blank();
        fidel::put(&mut image, 0xc000, set);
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
    /// Revision D reads its inputs a bit at a time, on D7.
    bitwise: bool,
    mux: u8,
    led_data: u8,
}

impl Io {
    /// The selected file (rank 1 in bit 0) or keys, low when pressed.
    fn input(&self) -> u8 {
        let mux = usize::from(self.mux);
        let data = match mux {
            0..8 => self.lines.board.file(mux),
            8 => self.lines.keys as u8,
            _ => 0,
        };
        !data
    }

    fn update_display(&mut self) {
        let rows = (1u16 << self.mux) & 0x1ff;
        self.lines.drive(rows, u16::from(self.led_data));
    }
}

impl Io65 for Io {
    fn read(&mut self, mem: &mut Mem<'_>, address: u16) -> u8 {
        self.lines.now = mem.pins.now();
        match address >> 13 {
            0 => mem.ram[usize::from(address & 0x07ff)],
            5 if self.bitwise => {
                if self.input() >> (address & 7) & 1 != 0 {
                    0x80
                } else {
                    0
                }
            }
            5 => self.input(),
            _ => mem.rom[usize::from(address)],
        }
    }

    fn write(&mut self, mem: &mut Mem<'_>, address: u16, value: u8) {
        self.lines.now = mem.pins.now();
        match address >> 13 {
            0 => mem.ram[usize::from(address & 0x07ff)] = value,
            3 => {
                self.mux = value & 0x0f;
                self.update_display();
            }
            4 => {
                let bit = address & 7;
                self.led_data = (self.led_data & !(1 << bit)) | (value & 1) << bit;
                self.update_display();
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

/// An LED lit this share of a look is lit: nine rows share the time.
const LIT: f32 = 0.02;

/// A Sensory 9, its time counted in its clock's cycles.
#[derive(Clone)]
pub struct Machine {
    model: Model,
    m: Machine6502<Io>,
    /// What the last looks showed: the square a move goes to flashes.
    recent: Recent,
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
        let mut mem = Memory::new(fidel::rom64(&model.image(set)), 0x800);
        mem.map.rom(0x0000, 0xffff, usize::from);
        mem.map.ram(0x0000, 0x1fff, |a| usize::from(a & 0x07ff));
        mem.map.io(0xa000, 0xbfff);
        let io = Io {
            lines: Lines {
                board: if model.magnets() {
                    Squares::starting()
                } else {
                    Squares::default()
                },
                ..Lines::default()
            },
            bitwise: model == Model::Sensory9,
            mux: 0,
            led_data: 0,
        };
        Machine {
            model,
            m: Machine6502::new(model.clocks(), mem, io),
            recent: Recent::default(),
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

    /// Presses a square, then waits for the rest of `seconds`: on the Playmatic, its piece
    /// lifted and put back.
    pub fn press_square(
        &mut self,
        square: Square,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        if self.model.magnets() {
            let occupied = self.m.io_ref().lines_ref().board.contains(square);
            self.m
                .set_square(square, !occupied, seconds * 2.0 / 3.0, stop)?;
            return self.m.set_square(square, occupied, seconds / 3.0, stop);
        }
        self.m.press_square(square, seconds, stop)
    }

    /// The LEDs since the last look.
    pub fn leds(&mut self) -> Glow {
        self.m.look()
    }

    /// The squares lit in a look: a row a file, a column a rank (rank 1 in column 7).
    pub fn squares(glow: &Glow) -> Bitboard {
        let mut lit = Bitboard::EMPTY;
        for square in Square::ALL {
            let (f, r) = (usize::from(square.file()), usize::from(square.rank()));
            if glow.lit(f, 7 - r, LIT) {
                lit.add(square);
            }
        }
        lit
    }

    /// The squares lit in the last four looks, the one now among them; a mate or a draw
    /// announced (the whole first rank lit) cleared with CL, as Ronco's interface does.
    fn seen(&mut self) -> Bitboard {
        let glow = self.leds();
        let now = Machine::squares(&glow);
        let first = Bitboard::from_rank(shakmaty::Rank::First);
        if now & first == first {
            let _ = self.press(Key::Cl, FINGER, &|| false);
            self.recent.clear();
            return Bitboard::EMPTY;
        }
        self.recent.seen((now, 0)).0
    }

    /// The level shown after LV: the h-file's LEDs, rank 1 for level 1 (all for 9).
    fn shown_level(&mut self, stop: &dyn Fn() -> bool) -> Result<Option<u8>, Halt> {
        const CODES: [u8; 9] = [1, 2, 4, 8, 16, 32, 64, 128, 255];
        self.leds();
        self.run(0.25, stop)?;
        let glow = self.leds();
        let bits = (0..8)
            .filter(|&r| glow.lit(7, 7 - r, LIT))
            .fold(0u8, |b, r| b | 1 << r);
        Ok(CODES.iter().position(|&c| c == bits).map(|i| i as u8 + 1))
    }

    /// Sets the level (1 to 9) as Ronco's interface does: LV shows the level on the h-file's
    /// LEDs, LV again until it is `level`, then CL. The level shown at the end, if any.
    pub fn set_level(&mut self, level: u8, stop: &dyn Fn() -> bool) -> Result<Option<u8>, Halt> {
        self.press(Key::Lv, 0.5, stop)?;
        let mut shown = self.shown_level(stop)?;
        for _ in 0..9 {
            if shown == Some(level) {
                break;
            }
            self.press(Key::Lv, 0.6, stop)?;
            shown = self.shown_level(stop)?;
        }
        self.press(Key::Cl, 0.5, stop)?;
        Ok(shown)
    }
}

// ---- The machine as an engine ----

use femtochess_engines::{Engine, Limits, SearchResult};
use shakmaty::{Chess, Move, Position, Role};

use crate::follow::{Clocked, Follower, Hands, Shown, move_from_to};
use crate::mephisto::Key as MephistoKey;
use crate::pressure::{self, FINGER, PressureBoard};
use crate::sensors::{self, SensorBoard};

impl Machine {
    fn promotion_key(role: Role) -> Key {
        match role {
            Role::Rook => Key::Lv,
            Role::Bishop => Key::Tb,
            Role::Knight => Key::Dm,
            _ => Key::Pv,
        }
    }
}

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
        self.press(Machine::promotion_key(role), FINGER, stop)
    }

    /// The rook of a castling and the pawn taken en passant are pressed once the machine
    /// shows them ([`fidel::extra_pieces`]).
    fn follows_extra_pieces(&self) -> bool {
        false
    }

    fn look(&mut self) -> (Option<Square>, Option<Role>) {
        (self.seen().single_square(), None)
    }

    /// The squares lit in the last four looks; the machine does not show its promotion's
    /// piece (a queen, then).
    fn look_squares(&mut self) -> (Bitboard, Option<Role>) {
        (self.seen(), None)
    }
}

impl SensorBoard for Machine {
    fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        Machine::run(self, seconds, stop)
    }

    fn seconds(&self) -> f64 {
        Machine::seconds(self)
    }

    /// The shared moves press a promotion's piece as the Mephistos name them (F6 the queen, E5
    /// the rook, D4 the bishop, C3 the knight), then ENT, which this machine has not.
    fn press(
        &mut self,
        key: MephistoKey,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        let role = match key {
            MephistoKey::F6 => Role::Queen,
            MephistoKey::E5 => Role::Rook,
            MephistoKey::D4 => Role::Bishop,
            MephistoKey::C3 => Role::Knight,
            MephistoKey::Cl => return Machine::press(self, Key::Cl, seconds, stop),
            _ => return Machine::run(self, seconds, stop),
        };
        Machine::press(self, Machine::promotion_key(role), seconds, stop)
    }

    fn set_square(
        &mut self,
        square: Square,
        occupied: bool,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        self.m.set_square(square, occupied, seconds, stop)
    }

    fn display_text(&self) -> String {
        String::new()
    }

    fn display(&self) -> [u8; 4] {
        [0; 4]
    }

    fn promotion_key(&self, role: Role) -> MephistoKey {
        match role {
            Role::Rook => MephistoKey::E5,
            Role::Bishop => MephistoKey::D4,
            Role::Knight => MephistoKey::C3,
            _ => MephistoKey::F6,
        }
    }

    fn promotion_pages(&self) -> Option<(&'static [MephistoKey], MephistoKey, MephistoKey)> {
        None
    }

    /// Two square LEDs lit: a piece of the side to move, and where it goes.
    fn shown_move(&mut self, position: &Chess) -> Option<Move> {
        let lit = self.seen();
        let from = (lit & position.us()).single_square()?;
        let to = (lit & !Bitboard::from_square(from)).single_square()?;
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
    fn play(&mut self, position: &Chess, m: Move, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.recent.clear();
        if self.model.magnets() {
            sensors::play(self, position, m, stop)
        } else {
            pressure::play(self, position, m, stop)?;
            fidel::extra_pieces(self, position, m, stop)
        }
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
        self.recent.clear();
        if self.model.magnets() {
            sensors::answer(self, position, longest, stop)
        } else {
            let Shown { m, at } = pressure::answer(self, position, longest, stop)?;
            fidel::extra_pieces(self, position, m, stop).ok()?;
            Some(Shown { m, at })
        }
    }
}

impl Machine {
    /// Starts the game as Ronco's interface does: CL.
    pub fn new_game(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.run(1.0, stop)?;
        self.press(Key::Cl, 0.5, stop)
    }
}

/// The machine switched on, its game started, at `level`.
fn switched_on(fresh: &Machine, level: u8, stop: &dyn Fn() -> bool) -> Result<Machine, Halt> {
    let mut m = fresh.clone();
    m.new_game(stop)?;
    if level != 1 {
        m.set_level(level, stop)?;
    }
    Ok(m)
}

/// A Sensory 9 playing the side to move, kept in step with the game.
#[derive(Clone, Debug)]
pub struct Sensory9 {
    model: Model,
    fresh: Machine,
    level: u8,
    follower: Follower<Machine>,
}

impl Sensory9 {
    pub(crate) fn with_module(mut self, data: &[u8]) -> Self {
        self.fresh.m.mem().cartridge(0x2000, data);
        self
    }

    /// The machine from its MAME set's ROMs in order (`rom::load_set`), at `level` (`1` to `9`).
    pub fn new(model: Model, set: &[u8], level: &str) -> Sensory9 {
        Sensory9 {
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
        .filter(|l| (1..=9).contains(l))
}

impl Engine for Sensory9 {
    fn name(&self) -> &str {
        self.model.name()
    }

    /// `Level`: `1` to `9`.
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
