//! Fidelity's Elegance Chess Challenger, Dan and Kathe Spracklen's program on an R65C02 and a
//! board of magnets: model AS12 (1984, four known sets) and model 6085 (1986). The hardware
//! follows MAME's driver (`src/mame/fidelity/elegance.cpp`, BSD-3-Clause, copyright hap, thanks
//! to yoyo_chessboard and Berger):
//!
//! - an R65C02 at 3.58 MHz (AS12) or 4 MHz (6085), slowed to a quarter of its clock while A13 or
//!   A14 is high (`clockdiv.cpp`); 4 KB of RAM, 20 KB of ROM;
//! - an IRQ 600 times a second from a 556 timer;
//! - a latch drives a decoder whose outputs, wired in a jumbled order, select a file of the
//!   board (or the keys) and a row of LEDs: eight on each file's squares, and the status LEDs;
//! - the sensors read a rank at a time on D7, their bits jumbled too.
//!
//! The ROMs are the user's own (`engines/retro/feleg.zip`… on the card), never in this
//! repository.

use std::time::Duration;

use crate::bus65::{Io65, Mem, Memory};
use shakmaty::{Bitboard, Square};

use crate::fidel::{self, Chip, Clocks, Glow, Lines, Machine6502, Recent, Squares, Wiring};
pub use crate::follow::Halt;

/// The machines of this family, by their MAME set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Model {
    /// Model 6085.
    Elegance,
    /// Model AS12, its four sets.
    EleganceAs12,
    EleganceAs12b,
    EleganceAs12c,
    EleganceAs12d,
}

impl Model {
    pub const ALL: [Model; 5] = [
        Model::EleganceAs12,
        Model::EleganceAs12b,
        Model::EleganceAs12c,
        Model::EleganceAs12d,
        Model::Elegance,
    ];

    /// The MAME set, the name on the card (`feleg.zip`…).
    pub fn set(self) -> &'static str {
        match self {
            Model::Elegance => "feleg",
            Model::EleganceAs12 => "felega",
            Model::EleganceAs12b => "felega1",
            Model::EleganceAs12c => "felega2",
            Model::EleganceAs12d => "felega3",
        }
    }

    /// The machine's name for the screens.
    pub fn name(self) -> &'static str {
        match self {
            Model::Elegance => "Elegance 1986",
            Model::EleganceAs12 => "Elegance AS12 1984",
            Model::EleganceAs12b => "Elegance AS12 (set 2) 1984",
            Model::EleganceAs12c => "Elegance AS12 (set 3) 1984",
            Model::EleganceAs12d => "Elegance AS12 (set 4) 1984",
        }
    }

    pub fn of_set(set: &str) -> Option<Model> {
        Model::ALL.into_iter().find(|m| m.set() == set)
    }

    /// The CPU clock.
    pub fn clock(self) -> u32 {
        match self {
            Model::Elegance => 4_000_000,
            _ => 3_579_545,
        }
    }

    fn clocks(self) -> Clocks {
        Clocks {
            chip: Chip::Rockwell,
            clock: self.clock(),
            irq_hz: 600,
            irq_ns: 17_000,
            divider: 4,
        }
    }

    /// The CPU's 64 KB from the set's ROMs in order (`rom::load_set`): 8 KB at `$8000`, 4 KB at
    /// `$C000` (and `$D000`; the 6085's in the second half of an 8 KB ROM), 8 KB at `$E000`.
    pub fn image(self, set: &[u8]) -> Vec<u8> {
        let mut image = fidel::blank();
        let part = |from: usize, to: usize| set.get(from..to).unwrap_or(&[]);
        let (c000, e000) = if self == Model::Elegance {
            (part(0x3000, 0x4000), part(0x4000, 0x6000))
        } else {
            (part(0x2000, 0x3000), part(0x3000, 0x5000))
        };
        fidel::put(&mut image, 0x8000, part(0, 0x2000));
        fidel::put(&mut image, 0xc000, c000);
        fidel::put(&mut image, 0xd000, c000);
        fidel::put(&mut image, 0xe000, e000);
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

/// The row each output of the decoder selects, as a bit (MAME's bitswap<9>(5,8,7,6,4,3,1,0,2)):
/// files a to h are rows 0 to 7, the keys and status LEDs row 8; output 9 is the speaker's.
const ROW_OF_OUTPUT: [u16; 16] = [
    0x002, 0x004, 0x001, 0x008, 0x010, 0x100, 0x020, 0x040, 0x080, 0, 0, 0, 0, 0, 0, 0,
];

/// Everything the CPU sees: memory and the I/O.
#[derive(Clone)]
struct Io {
    lines: Lines,
    /// The rows selected, a bit each.
    rows: u16,
    led_data: u8,
}

impl Io {
    /// The selected files (rank 1 in bit 0) and keys, their bits jumbled (MAME's
    /// bitswap<8>(4,3,2,1,0,5,6,7)), a bit at a time on D7, low when occupied or held.
    fn input(&self, offset: u16) -> u8 {
        let mut data = 0u8;
        for f in 0..8 {
            if self.rows >> f & 1 != 0 {
                data |= self.lines.board.file(f);
            }
        }
        if self.rows & 0x100 != 0 {
            data |= self.lines.keys as u8;
        }
        let d = data;
        let data = (d >> 4 & 1) << 7
            | (d >> 3 & 1) << 6
            | (d >> 2 & 1) << 5
            | (d >> 1 & 1) << 4
            | (d & 1) << 3
            | (d >> 5 & 1) << 2
            | (d >> 6 & 1) << 1
            | (d >> 7 & 1);
        if data >> (offset & 7) & 1 != 0 {
            0
        } else {
            0x80
        }
    }

    fn update_display(&mut self) {
        self.lines.drive(self.rows, u16::from(self.led_data));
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
            1 if address & 0xfff8 == 0x1800 => {
                let bit = address & 7;
                self.led_data = (self.led_data & !(1 << bit)) | (value & 1) << bit;
                self.update_display();
            }
            6 | 7 => {
                self.rows = ROW_OF_OUTPUT[usize::from(value & 0x0f)];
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

/// An Elegance, its time counted in its clock's cycles.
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
    /// The machine switched on, its pieces in the starting position, from its set's ROMs in
    /// order (`rom::load_set`).
    pub fn new(model: Model, set: &[u8]) -> Machine {
        let mut mem = Memory::new(fidel::rom64(&model.image(set)), 0x1000);
        mem.map.rom(0x0000, 0xffff, usize::from);
        mem.map.ram(0x0000, 0x0fff, usize::from);
        mem.map.io(0xa000, 0xbfff);
        let io = Io {
            lines: Lines {
                board: Squares::starting(),
                ..Lines::default()
            },
            rows: 0,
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

    /// Lifts the piece on `square` (or puts one there), then waits `seconds`.
    pub fn set_square(
        &mut self,
        square: Square,
        occupied: bool,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        self.m.set_square(square, occupied, seconds, stop)
    }

    /// Presses a square's sensor: its piece lifted for two thirds of `seconds`, then put back.
    pub fn press_square(
        &mut self,
        square: Square,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        let occupied = self.m.io_ref().lines_ref().board.contains(square);
        self.set_square(square, !occupied, seconds * 2.0 / 3.0, stop)?;
        self.set_square(square, occupied, seconds / 3.0, stop)
    }

    /// The LEDs since the last look.
    pub fn leds(&mut self) -> Glow {
        self.m.look()
    }

    /// The squares lit in a look: a row a file, a column a rank.
    pub fn squares(glow: &Glow) -> Bitboard {
        let mut lit = Bitboard::EMPTY;
        for square in Square::ALL {
            let (f, r) = (usize::from(square.file()), usize::from(square.rank()));
            if glow.lit(f, r, LIT) {
                lit.add(square);
            }
        }
        lit
    }

    /// The squares and status LEDs lit in the last four looks, the one now among them.
    fn seen(&mut self) -> (Bitboard, u16) {
        let glow = self.leds();
        let now = (Machine::squares(&glow), glow.row(8, LIT));
        self.recent.seen(now)
    }

    fn unsee(&mut self) {
        self.recent.clear();
    }

    /// The level shown after LV: the h-file's LEDs, rank 1 for level 1.
    fn shown_level(&mut self, stop: &dyn Fn() -> bool) -> Result<Option<u8>, Halt> {
        const CODES: [u8; 12] = [1, 2, 4, 8, 16, 32, 64, 128, 255, 63, 31, 15];
        self.leds();
        self.run(0.25, stop)?;
        let bits = (self.leds().row(7, LIT) & 0xff) as u8;
        Ok(CODES.iter().position(|&c| c == bits).map(|i| i as u8 + 1))
    }

    /// Sets the level (1 to 12) as Ronco's interface does: LV shows the level on the h-file's
    /// LEDs, LV again until it is `level`, then CL. The level shown at the end, if any.
    pub fn set_level(&mut self, level: u8, stop: &dyn Fn() -> bool) -> Result<Option<u8>, Halt> {
        self.press(Key::Lv, 1.0, stop)?;
        let mut shown = self.shown_level(stop)?;
        for _ in 0..12 {
            if shown == Some(level) {
                break;
            }
            self.press(Key::Lv, 0.5, stop)?;
            shown = self.shown_level(stop)?;
        }
        self.press(Key::Cl, 1.0, stop)?;
        Ok(shown)
    }
}

// ---- The machine as an engine ----

use femtochess_engines::{Engine, Limits, SearchResult};
use shakmaty::{Chess, Move, Position, Role};

use crate::follow::{Clocked, Follower, Hands, Shown, move_from_to};
use crate::mephisto::Key as MephistoKey;
use crate::sensors::{self, FINGER, SensorBoard};

impl SensorBoard for Machine {
    fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        Machine::run(self, seconds, stop)
    }

    fn seconds(&self) -> f64 {
        Machine::seconds(self)
    }

    /// The shared moves press CL, and a promotion's piece as the Mephistos name them (F6 the
    /// queen, E5 the rook, D4 the bishop, C3 the knight), then ENT, which this machine has not.
    fn press(
        &mut self,
        key: MephistoKey,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        let key = match key {
            MephistoKey::Cl => Key::Cl,
            MephistoKey::F6 => Key::Pv,
            MephistoKey::E5 => Key::Lv,
            MephistoKey::D4 => Key::Tb,
            MephistoKey::C3 => Key::Dm,
            _ => return Machine::run(self, seconds, stop),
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

    /// Two square LEDs lit: a piece of the side to move, and where it goes; a promotion's
    /// piece on the status LEDs (queen 6, rook 5, bishop 4, knight 3). A mate or a draw
    /// announced lights the whole first rank and waits for CL (Ronco's interface).
    fn shown_move(&mut self, position: &Chess) -> Option<Move> {
        let (lit, status) = self.seen();
        let first = Bitboard::from_rank(shakmaty::Rank::First);
        if lit & first == first {
            Machine::press(self, Key::Cl, FINGER, &|| false).ok()?;
            self.unsee();
            return None;
        }
        let from = (lit & position.us()).single_square()?;
        let to = (lit & !Bitboard::from_square(from)).single_square()?;
        let promotion = [
            (6, Role::Queen),
            (5, Role::Rook),
            (4, Role::Bishop),
            (3, Role::Knight),
        ]
        .into_iter()
        .find(|&(c, _)| status >> c & 1 != 0)
        .map(|(_, role)| role);
        move_from_to(position, from, to, promotion)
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
        self.unsee();
        sensors::answer(self, position, longest, stop)
    }
}

impl Machine {
    /// Starts a new game as Ronco's interface does: RE (the AS12: RE, d8, CL).
    pub fn new_game(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.run(1.0, stop)?;
        self.press(Key::Re, 0.3, stop)?;
        if self.model != Model::Elegance {
            self.press_square(Square::D8, 0.3, stop)?;
            self.press(Key::Cl, 0.3, stop)?;
        }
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

/// An Elegance playing the side to move, kept in step with the game.
#[derive(Clone, Debug)]
pub struct Elegance {
    model: Model,
    fresh: Machine,
    level: u8,
    follower: Follower<Machine>,
}

impl Elegance {
    /// The machine from its MAME set's ROMs in order (`rom::load_set`), at `level` (`1` to
    /// `12`).
    pub fn new(model: Model, set: &[u8], level: &str) -> Elegance {
        Elegance {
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

impl Engine for Elegance {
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
