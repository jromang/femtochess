//! David Kittinger's program on Novag's Primo (1987), Supremo (1988), Beluga (1990) and Super
//! Nova (1990), on a Hitachi HD6301Y0 or HD6303Y ([`crate::cpu::hd6301`]). The hardware follows
//! MAME's driver (`src/mame/novag/primo.cpp`, BSD-3-Clause, copyright hap, thanks to Berger and
//! bataais):
//!
//! - the Primo and the Beluga: an HD6301Y0 running its own 16 KB of mask ROM, 2 KB of RAM at
//!   `$4000` (mirrored up to `$7FFF`), at 8 and 16 MHz; the Supremo and the Super Nova: an HD6303Y
//!   with a 32 KB ROM at `$8000`, 2 KB (Supremo, 8 MHz) or 8 KB (Super Nova, 16 MHz) of RAM;
//! - port 6 drives the LEDs' columns and picks the files of the button board, port 5 the LEDs'
//!   two rows (a LED beside each rank, one below each file), the two rows of keys and the LCD's
//!   commons; P25 to P27 choose the rank (or the key) a 4051 reads into P20;
//! - an LCD of four 7-segment digits and some symbols, no LCD chip: on each falling edge of P21
//!   its four commons and ten segments take the ports' levels ([`Lcd`]).
//!
//! The ROMs are the user's own (`engines/retro/nprimo.zip`… on the card), never in this
//! repository.

use std::sync::Arc;

use shakmaty::{Bitboard, File, Rank, Role, Square};

use crate::cpu::bus8::{Io63, Map};
use crate::cpu::hd6301::{Cpu, Variant};
use crate::cpu::run::hitachi::{Core, Memories};
use crate::devices::board::Buttons;
use crate::devices::leds::{Duty, LedMatrix};
use crate::devices::seg7;
pub use crate::follow::Halt;
use crate::opponent::Program;
use crate::panel::{Controls, Manual};
use crate::rom::VerifiedSet;
use femtochess_engines::panel::{Display, Failure, Panel};

models! {
    /// The machines of this driver, by their MAME set.
    pub enum Model {
        Primo = "nprimo",
        Beluga = "beluga",
        Supremo = "supremo",
        SuperNova = "nsnova",
        /// The Super Nova's other ROM: one byte differs.
        SuperNovaB = "nsnovaa",
    }
}

impl Model {
    /// The crystal: 8 MHz, 16 MHz on the Beluga and the Super Nova.
    pub(crate) fn crystal(self) -> u64 {
        match self {
            Model::Primo | Model::Supremo => 8_000_000,
            Model::Beluga | Model::SuperNova | Model::SuperNovaB => 16_000_000,
        }
    }

    /// Whether the program is the MCU's own (at `$C000`) rather than an external ROM's (at
    /// `$8000`).
    fn mask_rom(self) -> bool {
        matches!(self, Model::Primo | Model::Beluga)
    }

    fn super_nova(self) -> bool {
        matches!(self, Model::SuperNova | Model::SuperNovaB)
    }

    /// The 32 KB at `$8000` (the mask ROM in its last 16 KB), from the set's ROM
    /// (`rom::load_set`).
    pub fn image(self, set: &[u8]) -> Arc<[u8; 0x8000]> {
        if self.mask_rom() {
            crate::image::placed(&[(0x4000, set)])
        } else {
            crate::image::placed(&[(0, set)])
        }
    }

    /// The RAM's window: its end (it starts at `$4000`) and the mask of its size.
    fn ram(self) -> (u16, u16) {
        match self {
            Model::Primo | Model::Beluga => (0x8000, 0x07ff),
            Model::Supremo => (0x6000, 0x07ff),
            Model::SuperNova | Model::SuperNovaB => (0x6000, 0x1fff),
        }
    }
}

/// The keys, as MAME's `IN.0` and `IN.1` rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    /// Trace Back / Next Best.
    TraceBack,
    /// Trace Forward / Auto Play.
    TraceForward,
    /// Set Level / Pawn.
    Level,
    /// Info / Knight.
    Knight,
    /// Easy / Bishop.
    Bishop,
    /// Solve Mate / Rook.
    Rook,
    /// Sound / Queen.
    Queen,
    /// Referee / King.
    King,
    Go,
    Restore,
    Hint,
    /// Clear / Clear Board.
    Clear,
    Color,
    /// Verify / Set Up.
    Verify,
    Random,
    NewGame,
}

impl Key {
    fn row_bit(self) -> (usize, u8) {
        match self {
            Key::TraceBack => (0, 0x01),
            Key::TraceForward => (0, 0x02),
            Key::Level => (0, 0x04),
            Key::Knight => (0, 0x08),
            Key::Bishop => (0, 0x10),
            Key::Rook => (0, 0x20),
            Key::Queen => (0, 0x40),
            Key::King => (0, 0x80),
            Key::Go => (1, 0x01),
            Key::Restore => (1, 0x02),
            Key::Hint => (1, 0x04),
            Key::Clear => (1, 0x08),
            Key::Color => (1, 0x10),
            Key::Verify => (1, 0x20),
            Key::Random => (1, 0x40),
            Key::NewGame => (1, 0x80),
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

/// The LCD of the Primo, Supremo, Super Nova, VIP and Super VIP: four commons, ten segments,
/// on-times added up as the program drives them (MAME's `lcd_pwm`, `s<common>.<segment>`).
/// Digit `n` (0 to 3, left to right) is segments `2n` and `2n + 1`.
#[derive(Clone, Debug)]
pub(crate) struct Lcd {
    segments: LedMatrix<40>,
}

impl Default for Lcd {
    fn default() -> Self {
        Lcd {
            segments: LedMatrix::new(10),
        }
    }
}

impl Lcd {
    /// The commons `select` (bit n for common n) take segments `data`, at `now`.
    #[inline]
    pub(crate) fn drive(&mut self, now: u64, select: u8, data: u16) {
        self.segments
            .drive(now, u32::from(select & 0x0f), u32::from(data & 0x3ff));
    }

    pub(crate) fn look(&mut self, now: u64) -> Duty<40> {
        self.segments.look(now)
    }
}

/// The LCD's digits, left to right, as 7-segment patterns (bit 0 segment a … bit 6 g), from
/// its segments' duty over a look.
pub(crate) fn lcd_digits(lcd: &Duty<40>, lit: f32) -> [u8; 4] {
    std::array::from_fn(|n| {
        seg7::on_four_commons(|common, line| lcd.duty(common, 2 * n + line) > lit)
    })
}

/// The I/O.
#[derive(Clone)]
struct Io {
    model: Model,
    /// Port 5 (inverted where MAME inverts it): the LCD's commons, the LEDs' and keys' rows.
    select: u8,
    /// Port 6, inverted: the LEDs' columns, the board's files, the LCD's segments.
    led_data: u8,
    /// The 4051's channel (P25 to P27).
    inp_mux: u8,
    lcd_strobe: bool,
    keys: [u8; 2],
    pressed: Buttons,
    leds: LedMatrix<256>,
    lcd: Lcd,
    now: u64,
}

impl Io {
    fn update_leds(&mut self) {
        self.leds.drive(
            self.now,
            u32::from(self.select >> 4 & 3),
            u32::from(self.led_data),
        );
    }
}

impl Io63 for Io {
    fn port_read(&mut self, _now: u64, port: u8) -> u8 {
        if port != 2 {
            return 0xff;
        }
        // P20: the 4051's channel, the rank of the selected files (one square pressed at a
        // time) or a key of the selected rows.
        let rank = self.inp_mux & 7;
        let mut data = self.pressed.on_files(self.led_data) >> rank & 1;
        for row in 0..2 {
            if self.select >> (row + 6) & 1 != 0 {
                data |= self.keys[row] >> rank & 1;
            }
        }
        // P23: the Super Nova's serial line, idle high; the others' power switch, on.
        if self.model.super_nova() {
            data |= 0x08;
        }
        data ^= 1;
        if self.model == Model::Beluga {
            // P24 is tied to P52.
            data = (data & !0x10) | (self.select << 2 & 0x10);
        }
        data
    }

    fn port_write(&mut self, now: u64, port: u8, value: u8) {
        self.now = now;
        match port {
            2 => {
                if self.lcd_strobe && value & 2 == 0 {
                    let data = (u16::from(self.select) << 2 & 0x300) | u16::from(self.led_data);
                    self.lcd.drive(self.now, self.select & 0x0f, data);
                }
                self.lcd_strobe = value & 2 != 0;
                self.inp_mux = value >> 5 & 7;
            }
            5 => {
                self.select = value ^ 0xf0;
                self.update_leds();
            }
            6 => {
                self.led_data = !value;
                self.update_leds();
            }
            _ => {}
        }
    }

    fn next_event(&self) -> u64 {
        self.pressed.next_event()
    }

    fn service(&mut self, _cpu: &mut Cpu, now: u64) {
        self.pressed.advance(now);
    }
}

/// How long a pressed square reads pressed (MAME's sensor board delay: 350 ms), in seconds.
const PRESSED: f64 = 0.35;

/// A Primo, Supremo, Beluga or Super Nova, its time counted in its E cycles.
#[derive(Clone)]
pub struct Machine {
    model: Model,
    core: Core<Io>,
    /// The LCD at the last look.
    last_lcd: Option<Duty<40>>,
    /// The last square pressed.
    last_pressed: Option<Square>,
}

debug_by_time!(Machine);

impl Machine {
    /// The machine switched on for the first time (its memory blank), from its set's ROM
    /// (`rom::load_set`).
    pub fn new(model: Model, set: &VerifiedSet) -> Machine {
        let io = Io {
            model,
            select: 0,
            led_data: 0,
            inp_mux: 0,
            lcd_strobe: false,
            keys: [0; 2],
            pressed: Buttons::default(),
            leds: LedMatrix::new(16),
            lcd: Lcd::default(),
            now: 0,
        };
        let variant = if model.mask_rom() {
            Variant::Hd6301Y0
        } else {
            Variant::Hd6303Y
        };
        // The ROM at $8000, the RAM from $4000.
        let (ram_end, ram_mask) = model.ram();
        let memories = Memories {
            map: Map::new().window(0x8000..0x1_0000, 0).ram(
                0x4000..u32::from(ram_end),
                0,
                u32::from(ram_mask),
            ),
            rom: model.image(set.bytes()),
            ram: 0x2000,
        };
        Machine {
            model,
            core: Core::new(variant, io, model.crystal(), memories),
            last_lcd: None,
            last_pressed: None,
        }
    }

    pub fn model(&self) -> Model {
        self.model
    }

    /// Presses a key for two thirds of `seconds`, then lets it go for the rest.
    pub fn press(&mut self, key: Key, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.key(key, true);
        self.run(seconds * 2.0 / 3.0, stop)?;
        self.key(key, false);
        self.run(seconds / 3.0, stop)
    }

    /// Presses `square` for a moment, then waits for the rest of `seconds`.
    pub(crate) fn press_square(
        &mut self,
        square: Square,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        let (now, delay) = (self.core.cycles(), self.core.cycles_in(PRESSED));
        self.core.board.pressed.press(square, now, delay);
        self.last_pressed = Some(square);
        self.run(seconds, stop)
    }

    /// The LEDs and the LCD since the last look: LED row 0 the ranks (column 0 the eighth),
    /// row 1 the files (column 0 the a-file); the LCD's commons and segments.
    pub(crate) fn leds_and_lcd(&mut self) -> (Duty<256>, Duty<40>) {
        let now = self.core.cycles();
        let board = &mut self.core.board;
        (board.leds.look(now), board.lcd.look(now))
    }

    /// The LCD's four digits since the last look, left to right, as 7-segment patterns.
    pub(crate) fn lcd(&mut self) -> [u8; 4] {
        let (_, lcd) = self.leds_and_lcd();
        lcd_digits(&lcd, LIT)
    }
}

/// An LED or a segment on for this share of a look is lit.
const LIT: f32 = 0.03;

// ---- The machine as an engine ----

use shakmaty::{Chess, Move};

use crate::follow::{Clocked, FollowError, Hands, Shown};
use crate::player::sensory::{self, FINGER, Sensory};

/// A segment on for this share of a look is lit (a lit segment is on a sixth of the time).
pub(crate) const SEGMENT: f32 = 0.08;
/// A press while setting a level or asking a promotion, as Ronco's interfaces press.
const TAP: f64 = 0.5;

/// The groups of the Novag levels, as their names start (Ronco's interfaces): a level `n`
/// (1 to 48) is the group `(n − 1) / 8` and the number `(n − 1) % 8 + 1`.
const GROUPS: [&str; 6] = ["TR", "FT", "SD", "FD", "AN", "EA"];

/// A level as a number from 1 to 48: given as one (`"10"`) or by its group and number
/// (`"FT 2"`).
pub(crate) fn level_number(level: &str) -> Option<u8> {
    let level = level.trim().to_ascii_uppercase();
    if let Ok(n) = level.parse::<u8>() {
        return (1..=48).contains(&n).then_some(n);
    }
    let group = GROUPS.iter().position(|g| level.starts_with(g))?;
    let n = crate::opponent::number_in(level.get(2..)?, 1..=8)?;
    Some(group as u8 * 8 + n)
}

/// The groups' names on the LCD: `tr`, `Ft`, `Sd`, `Fd`, `An`, `EA`.
const GROUP_NAMES: [[u8; 2]; 6] = [
    [0x78, 0x50],
    [0x71, 0x78],
    [0x6d, 0x5e],
    [0x71, 0x5e],
    [0x77, 0x54],
    [0x79, 0x77],
];

/// The number a digit shows, 0 to 9; a blank one is 0.
fn digit_value(digit: u8) -> Option<u8> {
    match digit & 0x7f {
        0x00 => Some(0),
        shown => seg7::digit(shown),
    }
}

/// The level the LCD's digits show: `LE` and a number, or a group's name and a number.
pub(crate) fn level_shown(d: [u8; 4]) -> Option<u8> {
    if d[0] & 0x7f == 0x38 && d[1] & 0x7f == 0x79 {
        let n = digit_value(d[2])? * 10 + digit_value(d[3])?;
        return (1..=48).contains(&n).then_some(n);
    }
    let group = GROUP_NAMES
        .iter()
        .position(|g| g[0] == d[0] & 0x7f && g[1] == d[1] & 0x7f)?;
    let n = digit_value(d[3])?;
    (1..=8).contains(&n).then_some(group as u8 * 8 + n)
}

impl Machine {
    /// Sets the level as Ronco's interface does: Set Level, the level's square (its group the
    /// file, its number the rank), Go.
    pub fn set_level(&mut self, level: u8, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let level = level.clamp(1, 48) - 1;
        let square = Square::from_coords(
            File::new(u32::from(level / 8)),
            Rank::new(u32::from(level % 8)),
        );
        self.press(Key::Level, TAP, stop)?;
        self.press_square(square, TAP, stop)?;
        self.press(Key::Go, TAP, stop)
    }

    /// The level the LCD shows after Set Level (its digits read over a look): the Primo's and
    /// the Beluga's `LE` and the level's number, the others' group and number (`Ft 2`).
    pub fn shown_level(&mut self) -> Result<Option<u8>, Halt> {
        self.lcd();
        self.run(0.25, &|| false)?;
        Ok(level_shown(self.lcd()))
    }

    /// The squares the LEDs show: a file's LED and a rank's.
    fn lit_squares(leds: &Duty<256>) -> Bitboard {
        let mut lit = Bitboard::EMPTY;
        for file in 0..8usize {
            if leds.duty(1, file) <= LIT {
                continue;
            }
            for rank in 0..8usize {
                if leds.duty(0, 7 - rank) > LIT {
                    lit.add(Square::from_coords(
                        File::new(file as u32),
                        Rank::new(rank as u32),
                    ));
                }
            }
        }
        lit
    }

    /// The piece of the Primo's promotion on `to`, once the pawn is down (Ronco's interface):
    /// Verify, the square, the piece in the LCD's first digit, Go.
    fn verified_piece(
        &mut self,
        to: Square,
        stop: &dyn Fn() -> bool,
    ) -> Result<Option<Role>, Halt> {
        self.press(Key::Verify, TAP, stop)?;
        self.press_square(to, TAP, stop)?;
        self.leds_and_lcd();
        self.run(TAP, stop)?;
        let piece = seg7::piece(lcd_digits(&self.leds_and_lcd().1, SEGMENT)[0]);
        self.press(Key::Go, TAP, stop)?;
        Ok(piece)
    }
}

impl Sensory for Machine {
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
        let (leds, lcd) = self.leds_and_lcd();
        self.last_lcd = Some(lcd);
        Machine::lit_squares(&leds)
    }

    /// The piece in the LCD's first digit (the Supremo and the Super Nova show it with the
    /// move); on the Primo and the Beluga, once the pawn is down, the piece Verify tells.
    fn promotion(&mut self, to: Square) -> Result<Option<Role>, Halt> {
        let shown = self
            .last_lcd
            .and_then(|lcd| seg7::piece(lcd_digits(&lcd, SEGMENT)[0]));
        if shown.is_some() || !self.model.mask_rom() || self.last_pressed != Some(to) {
            return Ok(shown);
        }
        self.verified_piece(to, &|| false)
    }
}

impl Clocked for Machine {
    fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.core.run(seconds, stop)
    }

    fn seconds(&self) -> f64 {
        self.core.seconds()
    }
}

impl Hands for Machine {
    fn play(&mut self, position: &Chess, m: Move, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        sensory::play(self, position, m, stop)
    }

    /// Go: the machine plays the side to move.
    fn go(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.press(Key::Go, TAP, stop)
    }

    fn answer_within(
        &mut self,
        position: &Chess,
        longest: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<Shown, FollowError> {
        sensory::answer(self, position, longest, stop)
    }
}

impl Controls for Machine {
    type Key = Key;
    const KEYS: &'static [Key] = &[
        Key::Knight,
        Key::Level,
        Key::Queen,
        Key::Hint,
        Key::Clear,
        Key::Go,
        Key::TraceBack,
        Key::TraceForward,
        Key::Restore,
        Key::Color,
        Key::Verify,
        Key::Random,
        Key::Bishop,
        Key::Rook,
        Key::King,
    ];
    const LABELS: &'static [&'static str] = &[
        "key-info",
        "key-level",
        "key-sound",
        "hint",
        "clear",
        "key-go",
        "key-back",
        "key-forward",
        "key-restore",
        "key-colour",
        "key-verify",
        "random",
        "key-easy",
        "key-mate",
        "key-referee",
    ];
    const LEVELS: u8 = 48;

    fn key(&mut self, key: Key, down: bool) {
        let (row, bit) = key.row_bit();
        if down {
            self.core.board.keys[row & 1] |= bit;
        } else {
            self.core.board.keys[row & 1] &= !bit;
        }
    }
    fn reset(&mut self) -> Result<(), Halt> {
        self.press(Key::NewGame, TAP, &|| false)
    }
    fn level_square(&mut self, square: Square) -> Result<(), Halt> {
        self.press_square(square, TAP, &|| false)?;
        self.press(Key::Go, TAP, &|| false)
    }
    fn display(&mut self) -> Display {
        Display::Digits(self.lcd())
    }
}

impl Program for Machine {
    fn into_panel(self) -> Result<Box<dyn Panel>, Failure> {
        Ok(Box::new(Manual::new(self)))
    }

    type Model = Model;
    type Level = u8;

    /// `Level`: a number from 1 to 48, or a group and a number (`FT 2`).
    fn level(&self, text: &str) -> Option<u8> {
        level_number(text)
    }

    fn first_level(&self) -> u8 {
        1
    }

    /// The machine switched on and set to `level` (Ronco's interface: a second to wake, no New
    /// Game, the level set if it is not the first).
    fn begin(&mut self, level: u8, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.run(1.0, stop)?;
        if level != 1 {
            self.set_level(level, stop)?;
        }
        Ok(())
    }
}
