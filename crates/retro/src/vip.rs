//! David Kittinger's program on Novag's VIP (1987) and Super VIP (1989), portable machines
//! without a board: moves are typed on a keypad and the machine's shows on its LCD. On a
//! Hitachi HD6301Y0 ([`crate::cpu::hd6301`]); the hardware follows MAME's driver
//! (`src/mame/novag/vip.cpp`, BSD-3-Clause, copyright hap, thanks to Berger):
//!
//! - the VIP: the MCU's own 16 KB of mask ROM at `$C000`, 2 KB of RAM at `$4000` (mirrored up to
//!   `$7FFF`), at 8 MHz; the Super VIP: the same MCU at 9.8304 MHz, a 32 KB EPROM at `$4000`
//!   (its halves swapped), 2 KB of RAM at `$2000` (mirrored up to `$3FFF`);
//! - port 6 drives the keypad's lines and the LCD's segments, P25 to P27 read three rows of
//!   keys, port 5 the LCD's commons;
//! - the LCD of the Primo ([`crate::primo`]): four 7-segment digits and some symbols, their
//!   commons and segments taking the ports' levels on each falling edge of P21.
//!
//! The ROMs are the user's own (`engines/retro/nvip.zip`… on the card), never in this
//! repository.

use std::sync::Arc;
use std::time::Duration;

use shakmaty::{File, Rank, Role, Square};

use crate::cpu::hd6301::{Bus, Variant};
pub use crate::follow::Halt;
use crate::hitachi::{Board, Core, Lights};
use crate::primo::{Lcd, SEGMENT, lcd_digits};

/// The machines of this driver, by their MAME set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Model {
    Vip,
    /// Super VIP, program version 3.7.
    SuperVip,
    /// Super VIP 3.6.
    SuperVipV36,
    /// Super VIP 1.03.
    SuperVipV103,
    /// Super VIP 1.01.
    SuperVipV101,
}

impl Model {
    pub const ALL: [Model; 5] = [
        Model::Vip,
        Model::SuperVip,
        Model::SuperVipV36,
        Model::SuperVipV103,
        Model::SuperVipV101,
    ];

    /// The MAME set, the name on the card (`nvip.zip`…).
    pub fn set(self) -> &'static str {
        match self {
            Model::Vip => "nvip",
            Model::SuperVip => "nsvip",
            Model::SuperVipV36 => "nsvipa",
            Model::SuperVipV103 => "nsvipb",
            Model::SuperVipV101 => "nsvipc",
        }
    }

    /// The machine's name for the screens.
    pub fn name(self) -> &'static str {
        match self {
            Model::Vip => "VIP 1987",
            Model::SuperVip => "Super VIP 3.7 1989",
            Model::SuperVipV36 => "Super VIP 3.6 1989",
            Model::SuperVipV103 => "Super VIP 1.03 1989",
            Model::SuperVipV101 => "Super VIP 1.01 1989",
        }
    }

    /// The model of a MAME set.
    pub fn of_set(set: &str) -> Option<Model> {
        Model::ALL.into_iter().find(|m| m.set() == set)
    }

    fn super_vip(self) -> bool {
        self != Model::Vip
    }

    /// The crystal: 8 MHz, 9.8304 MHz on the Super VIP.
    pub fn crystal(self) -> u64 {
        if self.super_vip() {
            9_830_400
        } else {
            8_000_000
        }
    }

    /// The 64 KB address space's ROMs, from the set's ROM (`rom::load_set`): the mask ROM at
    /// `$C000`; the Super VIP's EPROM at `$4000`, the second half of its file first (MAME's
    /// `ROM_CONTINUE`).
    pub fn image(self, set: &[u8]) -> Arc<[u8; 0x10000]> {
        let mcu = &set[..set.len().min(0x4000)];
        let eprom = set.get(0x4000..).unwrap_or(&[]);
        let (low, high) = eprom.split_at(eprom.len().min(0x4000));
        crate::hitachi::image(&[(0xc000, mcu), (0x4000, high), (0x8000, low)])
    }

    /// The RAM's window: its first address and its end.
    fn ram(self) -> (u16, u16) {
        if self.super_vip() {
            (0x2000, 0x4000)
        } else {
            (0x4000, 0x8000)
        }
    }
}

/// The keys, as MAME's `IN.0` to `IN.2` rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Go,
    Restore,
    Hint,
    /// C/CB: Clear, Clear Board.
    Clear,
    Color,
    /// Verify / Set Up.
    Verify,
    Random,
    NewGame,
    /// Left / Next Best.
    Left,
    /// Right / Auto Play.
    Right,
    /// Pawn / Level.
    Level,
    /// Knight / Info.
    Knight,
    /// Bishop / Easy.
    Bishop,
    /// Rook / Solve Mate.
    Rook,
    /// Queen / Sound.
    Queen,
    /// King / Referee.
    King,
    /// A 1 to H 8: `Square(0)` to `Square(7)`.
    Square(u8),
}

impl Key {
    fn row_bit(self) -> (usize, u8) {
        match self {
            Key::Go => (0, 0x01),
            Key::Restore => (0, 0x02),
            Key::Hint => (0, 0x04),
            Key::Clear => (0, 0x08),
            Key::Color => (0, 0x10),
            Key::Verify => (0, 0x20),
            Key::Random => (0, 0x40),
            Key::NewGame => (0, 0x80),
            Key::Left => (1, 0x01),
            Key::Right => (1, 0x02),
            Key::Level => (1, 0x04),
            Key::Knight => (1, 0x08),
            Key::Bishop => (1, 0x10),
            Key::Rook => (1, 0x20),
            Key::Queen => (1, 0x40),
            Key::King => (1, 0x80),
            Key::Square(n) => (2, 1 << (n & 7)),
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

/// Everything the CPU sees: memory and the I/O.
#[derive(Clone)]
struct Io {
    super_vip: bool,
    ram: [u8; 0x800],
    ram_start: u16,
    ram_end: u16,
    rom: Arc<[u8; 0x10000]>,
    /// Port 5: the LCD's commons and two of its segments.
    select: u8,
    /// Port 6, inverted: the keypad's lines, the LCD's segments.
    inp_mux: u8,
    lcd_strobe: bool,
    keys: [u8; 3],
    lcd: Lcd,
    /// The speaker's changes since the machine was switched on.
    speaker: u32,
    now: u64,
}

impl Bus for Io {
    #[inline]
    fn read(&mut self, address: u16) -> u8 {
        if (self.ram_start..self.ram_end).contains(&address) {
            return self.ram[usize::from(address) & 0x7ff];
        }
        self.rom[usize::from(address)]
    }

    #[inline]
    fn write(&mut self, address: u16, value: u8) {
        if (self.ram_start..self.ram_end).contains(&address) {
            self.ram[usize::from(address) & 0x7ff] = value;
        }
    }

    fn port_read(&mut self, port: u8) -> u8 {
        if port != 2 {
            return 0xff;
        }
        // P20: the keyboard lock, off; the power switch, on (P23, the Super VIP's P22); the
        // Super VIP's serial line in (P23), idle.
        let mut data = if self.super_vip { 0x04 } else { 0x08 };
        for row in 0..3 {
            if self.inp_mux & self.keys[row] != 0 {
                data |= 0x20 << row;
            }
        }
        !data
    }

    fn port_write(&mut self, port: u8, value: u8) {
        match port {
            2 => {
                if self.lcd_strobe && value & 2 == 0 {
                    let data = (u16::from(!self.select) << 2 & 0x300) | u16::from(self.inp_mux);
                    self.lcd.drive(self.now, self.select & 0x0f, data);
                }
                self.lcd_strobe = value & 2 != 0;
            }
            5 => {
                // P54, P55: the speaker; each change counted.
                if (value ^ self.select) & 0x30 != 0 {
                    self.speaker = self.speaker.wrapping_add(1);
                }
                self.select = value;
            }
            6 => self.inp_mux = !value,
            _ => {}
        }
    }
}

impl Board for Io {
    #[inline]
    fn set_now(&mut self, now: u64) {
        self.now = now;
    }
}

/// A VIP or Super VIP, its time counted in its E cycles.
#[derive(Clone)]
pub struct Machine {
    model: Model,
    core: Core<Io>,
    looked: u64,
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
        let (ram_start, ram_end) = model.ram();
        let io = Io {
            super_vip: model.super_vip(),
            ram: [0; 0x800],
            ram_start,
            ram_end,
            rom: model.image(set),
            select: 0,
            inp_mux: 0,
            lcd_strobe: false,
            keys: [0; 3],
            lcd: Lcd::default(),
            speaker: 0,
            now: 0,
        };
        Machine {
            model,
            core: Core::new(Variant::Hd6301Y0, io, model.crystal()),
            looked: 0,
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

    /// Presses a key for two thirds of `seconds`, then lets it go for the rest.
    pub fn press(&mut self, key: Key, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let (row, bit) = key.row_bit();
        self.core.board.keys[row % 3] |= bit;
        self.run(seconds * 2.0 / 3.0, stop)?;
        self.core.board.keys[row % 3] &= !bit;
        self.run(seconds / 3.0, stop)
    }

    /// The LCD's commons and segments since the last look.
    pub fn lcd_lights(&mut self) -> Lights {
        let now = self.core.cycles();
        let since = std::mem::replace(&mut self.looked, now);
        self.core.board.lcd.take(since, now)
    }

    /// The speaker's changes since the machine was switched on (a beep is many).
    pub fn speaker(&self) -> u32 {
        self.core.board.speaker
    }

    /// The LCD's four digits since the last look, left to right, as 7-segment patterns.
    pub fn lcd(&mut self) -> [u8; 4] {
        lcd_digits(&self.lcd_lights(), SEGMENT)
    }
}

// ---- The machine as an engine ----

use femtochess_engines::{Engine, Limits, SearchResult};
use shakmaty::{Chess, Move, Position};

use crate::follow::{Clocked, Follower, Hands, Shown, move_from_to, target};
use crate::primo::{DIGITS, level_number, level_shown, promotion_piece};

/// A key press, as Ronco's interfaces press them.
const TAP: f64 = 0.6;
/// A promotion's piece key, held longer.
const FINGER: f64 = 1.0;
/// How often the LCD is looked at while the machine thinks.
const LOOK: f64 = 0.25;
/// A move shown for this many looks is the machine's.
const STEADY: u32 = 3;

/// The square a letter and a digit of the LCD show (`h` and `c` in either case).
fn square_shown(letter: u8, digit: u8) -> Option<Square> {
    const LETTERS: [&[u8]; 8] = [
        &[0x77],
        &[0x7c],
        &[0x39, 0x58],
        &[0x5e],
        &[0x79],
        &[0x71],
        &[0x3d],
        &[0x74, 0x76],
    ];
    let file = LETTERS.iter().position(|l| l.contains(&(letter & 0x7f)))?;
    let rank = DIGITS.iter().position(|&d| d == digit & 0x7f)?;
    Some(Square::from_coords(
        File::new(file as u32),
        Rank::new(rank as u32),
    ))
}

/// What the LCD shows of the side to move's move in `position`: its squares (`E2E4`, a
/// castling as the king's move), or a promotion's piece and square (`q C8`); with the piece if
/// shown.
fn move_shown(position: &Chess, d: [u8; 4]) -> Option<(Move, bool)> {
    if let (Some(piece), 0, Some(to)) =
        (promotion_piece(d[0]), d[1] & 0x7f, square_shown(d[2], d[3]))
    {
        let mut moves = position
            .legal_moves()
            .into_iter()
            .filter(|m| m.promotion() == Some(piece) && m.to() == to);
        let m = moves.next()?;
        return moves.next().is_none().then_some((m, true));
    }
    let from = square_shown(d[0], d[1])?;
    let to = square_shown(d[2], d[3])?;
    move_from_to(position, from, to, None).map(|m| (m, false))
}

impl Machine {
    /// The level the LCD shows after Level (its group and number, `Ft 2`), as a number from 1 to
    /// 48.
    pub fn shown_level(&mut self) -> Option<u8> {
        self.lcd();
        self.run(LOOK, &|| false).ok()?;
        level_shown(self.lcd())
    }

    /// Sets the level as Ronco's interfaces do: Level, Level again until its group shows, the
    /// number's key if it differs, Go.
    pub fn set_level(&mut self, level: u8, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let level = level.clamp(1, 48) - 1;
        let (group, number) = (level / 8, level % 8);
        self.press(Key::Level, TAP, stop)?;
        self.run(1.0, stop)?;
        let shown = self.shown_level().map_or(0, |n| n - 1);
        for _ in 0..(6 + group - shown / 8) % 6 {
            self.press(Key::Level, TAP, stop)?;
        }
        if number != shown % 8 {
            self.press(Key::Square(number), TAP, stop)?;
        }
        self.press(Key::Go, TAP, stop)
    }

    /// The piece of the machine's promotion on `to`, as Ronco's interface asks the VIP: Verify,
    /// the square's keys, the piece in the LCD's first digit, Go.
    fn verified_piece(
        &mut self,
        to: Square,
        stop: &dyn Fn() -> bool,
    ) -> Result<Option<Role>, Halt> {
        self.press(Key::Verify, TAP, stop)?;
        self.press(Key::Square(to.file() as u8), TAP, stop)?;
        self.press(Key::Square(to.rank() as u8), TAP, stop)?;
        self.lcd();
        self.run(TAP, stop)?;
        let piece = promotion_piece(self.lcd()[0]);
        self.press(Key::Go, TAP, stop)?;
        Ok(piece)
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
    /// The other side's move typed in: its squares' keys (a castling as the king's move), then a
    /// promotion's piece.
    fn play(&mut self, position: &Chess, m: Move, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let Some(from) = m.from() else {
            return Ok(());
        };
        let to = target(position, m);
        for square in [from, to] {
            self.press(Key::Square(square.file() as u8), TAP, stop)?;
            self.press(Key::Square(square.rank() as u8), TAP, stop)?;
        }
        if let Some(role) = m.promotion() {
            self.press(Key::of_role(role), FINGER, stop)?;
        }
        Ok(())
    }

    /// Go: the machine plays the side to move.
    fn go(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.press(Key::Go, TAP, stop)
    }

    /// Lets the machine think until it beeps (while it thinks, its LCD shows the line it
    /// considers), then reads the move its LCD shows for a few looks; a promotion's piece read
    /// on the LCD, else asked with Verify.
    fn answer_within(
        &mut self,
        position: &Chess,
        longest: f64,
        stop: &dyn Fn() -> bool,
    ) -> Option<Shown> {
        let start = self.seconds();
        let quiet = self.speaker();
        let mut steady = 0;
        let mut last = None;
        let mut since = start;
        self.lcd();
        while self.seconds() - start < longest {
            self.run(LOOK, stop).ok()?;
            let digits = self.lcd();
            if self.speaker() == quiet {
                continue;
            }
            let shown = move_shown(position, digits);
            if shown.is_some() && shown == last {
                steady += 1;
            } else {
                steady = 0;
                since = self.seconds();
            }
            last = shown;
            if steady >= STEADY {
                let (m, told) = shown?;
                if !m.is_promotion() || told {
                    return Some(Shown { m, at: since });
                }
                // The piece may follow on the LCD; else Verify tells it.
                for _ in 0..8 {
                    self.run(LOOK, stop).ok()?;
                    if let Some((p, true)) = move_shown(position, self.lcd())
                        && p.from() == m.from()
                    {
                        return Some(Shown { m: p, at: since });
                    }
                }
                let piece = self.verified_piece(m.to(), stop).ok()?;
                let (from, to) = (m.from()?, m.to());
                return move_from_to(position, from, to, piece).map(|m| Shown { m, at: since });
            }
        }
        None
    }
}

/// The machine switched on and set to `level` (Ronco's interfaces: a second to wake, no New
/// Game, the level set if it is not the first).
fn switched_on(fresh: &Machine, level: u8, stop: &dyn Fn() -> bool) -> Result<Machine, Halt> {
    let mut m = fresh.clone();
    m.run(1.0, stop)?;
    if level != 1 {
        m.set_level(level, stop)?;
    }
    Ok(m)
}

/// A VIP or Super VIP playing the side to move, kept in step with the game.
#[derive(Clone, Debug)]
pub struct Vip {
    model: Model,
    fresh: Machine,
    /// 1 to 48.
    level: u8,
    follower: Follower<Machine>,
}

impl Vip {
    /// The machine from its set's ROM (`rom::load_set`), at `level`: a group and a number
    /// (`FT 2` plays 5 s a move), or a number from 1 to 48 (`10`).
    pub fn new(model: Model, set: &[u8], level: &str) -> Vip {
        Vip {
            model,
            fresh: Machine::new(model, set),
            level: level_number(level).unwrap_or(1),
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

impl Engine for Vip {
    fn name(&self) -> &str {
        self.model.name()
    }

    /// `Level`: a group and a number (`FT 2`), or a number from 1 to 48.
    fn set_option(&mut self, name: &str, value: &str) {
        if self.follower.set_option(name, value) {
            return;
        }
        if !name.eq_ignore_ascii_case("level") {
            return;
        }
        if let Some(level) = level_number(value)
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
