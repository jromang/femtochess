//! Saitek's Stratos family, Julio Kaplan and Craig Barnes's programs (Heuristic Software) on a
//! 65C02 and Saitek's HELIOS gate array: Stratos (1987), Turbo King (1988, 1990), Simultano
//! (1989), Chess Champion 2150 (1988, for Tandy) and Corona (1988, 1990). The hardware follows
//! MAME's drivers (`src/mame/saitek/stratos.cpp`, `corona.cpp`, `simultano.cpp`; BSD-3-Clause,
//! copyright Olivier Galibert, hap, thanks to Berger, Achim, bataais):
//!
//! - a W65C02 at 5 MHz (the 2150: an R65C02 at 3 MHz), 8 KB of RAM, the program's 64 KB in two
//!   banks of 32 KB at `$8000`;
//! - a periodic interrupt held until taken: 76 Hz (Stratos, the first Turbo King, Simultano),
//!   107 Hz (Turbo King II), 91.6 Hz (2150), 183 Hz (Corona);
//! - a pressure-sensory board (a pressed square reads pressed for a moment, 350 or 200 ms) whose
//!   files are selected by a mux, and the keys read through the same mux; the Corona has magnets
//!   instead;
//! - the LEDs beside and below the board, one rank and one file showing a square (two colours
//!   on the Stratos and Turbo King), or an LED on each square (Corona); the keys' LEDs show a
//!   promotion's piece (on the Simultano and 2150: its LCD);
//! - an LCD the program waits on (its ready flag) on the Stratos and the Corona.
//!
//! Played as Sandro Ronco's `mame-chessengine` interfaces play them (BSD-3-Clause): New Game, the
//! level chosen as a square of the board after Level (Tab steps a file, + and − a rank), then
//! Normal; Play to start as White, the board then turned round.
//!
//! The ROMs are the user's own (`engines/retro/stratos.zip`… on the card), never in this
//! repository.

use std::sync::Arc;
use std::time::Duration;

use crate::bus65::{Io65, Map, Mem, Memory, Pins};
use shakmaty::{Bitboard, File, Rank, Square};

use crate::board::{Buttons, Click, Magnets};
pub use crate::follow::Halt;
use crate::leds::{Duty, Matrix};
use crate::m6502::{self, Chip, Core, Every, Hardware};

/// The machines of this family, by their ROM set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Model {
    Stratos,
    /// Another revision of the Stratos's program.
    StratosB,
    /// Turbo King, version D (known as Turbo King II).
    TurboKing2,
    /// Turbo King II, modified D++ program.
    TurboKing2Dpp,
    /// Turbo King, version B.
    TurboKing,
    /// Another revision of version B.
    TurboKingB,
    Simultano,
    /// Simultano, version B.
    SimultanoB,
    /// Tandy's Chess Champion 2150, a Simultano.
    Cc2150,
    /// Corona, version D+ (known as Corona II).
    Corona2,
    /// Corona II, modified D++ program.
    Corona2Dpp,
    /// Corona, version C.
    Corona,
    /// Another revision of version C.
    CoronaB,
}

/// The three boards of the family.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Board {
    /// Stratos and Turbo King: one HELIOS, LEDs of two colours beside and below the board.
    Stratos,
    /// Simultano and 2150: an LCD of its own (SED1502), LEDs beside and below the board.
    Simultano,
    /// Corona: two HELIOS, magnets, an LED on each square.
    Corona,
}

impl Model {
    pub const ALL: [Model; 13] = [
        Model::Stratos,
        Model::StratosB,
        Model::TurboKing2,
        Model::TurboKing2Dpp,
        Model::TurboKing,
        Model::TurboKingB,
        Model::Simultano,
        Model::SimultanoB,
        Model::Cc2150,
        Model::Corona2,
        Model::Corona2Dpp,
        Model::Corona,
        Model::CoronaB,
    ];

    /// The MAME set, the name on the card (`stratos.zip`…).
    pub fn set(self) -> &'static str {
        match self {
            Model::Stratos => "stratos",
            Model::StratosB => "stratosa",
            Model::TurboKing2 => "tking",
            Model::TurboKing2Dpp => "tkingx",
            Model::TurboKing => "tkinga",
            Model::TurboKingB => "tkingb",
            Model::Simultano => "simultano",
            Model::SimultanoB => "simultanoa",
            Model::Cc2150 => "cc2150",
            Model::Corona2 => "corona",
            Model::Corona2Dpp => "coronax",
            Model::Corona => "coronaa",
            Model::CoronaB => "coronab",
        }
    }

    /// The machine's name for the screens.
    pub fn name(self) -> &'static str {
        match self {
            Model::Stratos => "Stratos 1987",
            Model::StratosB => "Stratos (2) 1987",
            Model::TurboKing2 => "Turbo King II 1990",
            Model::TurboKing2Dpp => "Turbo King II D++ 1990",
            Model::TurboKing => "Turbo King 1988",
            Model::TurboKingB => "Turbo King (2) 1988",
            Model::Simultano => "Simultano 1989",
            Model::SimultanoB => "Simultano B 1989",
            Model::Cc2150 => "Chess Champion 2150 1988",
            Model::Corona2 => "Corona II 1990",
            Model::Corona2Dpp => "Corona II D++ 1990",
            Model::Corona => "Corona 1988",
            Model::CoronaB => "Corona (2) 1988",
        }
    }

    /// The model of a ROM set.
    pub fn of_set(set: &str) -> Option<Model> {
        Model::ALL.into_iter().find(|m| m.set() == set)
    }

    // CB-Emu's modified D++ sets replace one ROM on the same board.
    fn hardware(self) -> Self {
        match self {
            Self::Corona2Dpp => Self::Corona2,
            Self::TurboKing2Dpp => Self::TurboKing2,
            model => model,
        }
    }

    fn board(self) -> Board {
        match self.hardware() {
            Model::Simultano | Model::SimultanoB | Model::Cc2150 => Board::Simultano,
            Model::Corona2 | Model::Corona | Model::CoronaB => Board::Corona,
            _ => Board::Stratos,
        }
    }

    /// The CPU clock.
    pub fn clock(self) -> u64 {
        if self == Model::Cc2150 {
            3_000_000
        } else {
            5_000_000
        }
    }

    fn chip(self) -> Chip {
        if self == Model::Cc2150 {
            Chip::Rockwell
        } else {
            Chip::Wdc
        }
    }

    /// The periodic interrupt's rate.
    fn irq_hz(self) -> f64 {
        match self.hardware() {
            Model::TurboKing2 => 107.0,
            Model::Cc2150 => 91.6,
            Model::Corona2 | Model::Corona | Model::CoronaB => 183.0,
            _ => 76.0,
        }
    }

    /// How long a pressed square reads pressed (MAME's sensor board delay), in ms.
    fn pressed_ms(self) -> u64 {
        match self.hardware() {
            Model::TurboKing2 => 200,
            _ => 350,
        }
    }

    /// The program's 64 KB, from its set's ROMs in order (`rom::load_set`): the two 32 KB ROMs,
    /// or the 2150's one 64 KB ROM whose halves MAME loads the other way round.
    pub fn image(self, set: &[u8]) -> Vec<u8> {
        let mut image = vec![0xff; 0x10000];
        if self == Model::Cc2150 && set.len() >= 0x10000 {
            image[..0x8000].copy_from_slice(&set[0x8000..0x10000]);
            image[0x8000..].copy_from_slice(&set[..0x8000]);
        } else {
            let n = set.len().min(0x10000);
            image[..n].copy_from_slice(&set[..n]);
        }
        image
    }

    /// The bits the hardware puts on the key ports besides the keys: the frequency selection
    /// diodes, one per port read.
    fn diodes(self) -> [u8; 9] {
        let mut d = [0; 9];
        match self.board() {
            Board::Stratos => {
                d[6] = 0x04;
                if self.hardware() == Model::TurboKing2 {
                    d[5] = 0x04;
                }
            }
            Board::Simultano => {
                if self != Model::Cc2150 {
                    d[5] = 0x04;
                }
                // The battery's line, read with the keys.
                d[8] = 0x01;
            }
            Board::Corona => {}
        }
        d
    }

    /// The LCD's ready flag reads back (Stratos and the first Turbo King); the Turbo King II
    /// reads it low.
    fn lcd_status(self) -> bool {
        matches!(
            self,
            Model::Stratos | Model::StratosB | Model::TurboKing | Model::TurboKingB
        )
    }

    /// Seconds the machine needs after it is switched on for the first time before it takes a
    /// key: its LEDs run round the board, then it checks itself.
    fn boot(self) -> f64 {
        match self {
            Model::Corona | Model::CoronaB => 22.0,
            Model::Simultano | Model::SimultanoB | Model::Cc2150 => 5.0,
            _ => 15.0,
        }
    }

    /// Whether its board has magnets: a move is lifts and puts, not presses.
    pub fn magnets(self) -> bool {
        self.board() == Board::Corona
    }
}

/// The keys, as MAME's `IN.0` to `IN.7` ports: (port, bit).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    SetUp,
    Level,
    Sound,
    Stop,
    NewGame,
    Rook,
    Pawn,
    Bishop,
    Queen,
    Knight,
    King,
    Play,
    /// Tab, Color.
    Tab,
    Minus,
    Plus,
    Function,
    Library,
    Info,
    Analysis,
    Normal,
}

impl Key {
    fn port_bit(self) -> (usize, u8) {
        match self {
            Key::SetUp => (0, 0x01),
            Key::Level => (0, 0x02),
            Key::Sound => (1, 0x01),
            Key::Stop => (1, 0x02),
            Key::NewGame => (1, 0x04),
            Key::Rook => (2, 0x01),
            Key::Pawn => (2, 0x02),
            Key::Bishop => (2, 0x04),
            Key::Queen => (3, 0x01),
            Key::Knight => (3, 0x02),
            Key::King => (3, 0x04),
            Key::Play => (4, 0x01),
            Key::Tab => (4, 0x02),
            Key::Minus => (4, 0x04),
            Key::Plus => (5, 0x01),
            Key::Function => (5, 0x02),
            Key::Library => (6, 0x01),
            Key::Info => (6, 0x02),
            Key::Analysis => (7, 0x02),
            Key::Normal => (7, 0x04),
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

/// The board's LEDs: on the Stratos 4 a mux position (two colours of rank, two of file), on the
/// Simultano 2 (rank, file), on the Corona 8 a file (a bit a rank).
const BOARD_LEDS: usize = 16 * 4;
/// The keys' LEDs: two rows of nine.
const KEY_LEDS: usize = 2 * 9;

/// Everything the CPU sees: memory and the HELIOS's I/O.
#[derive(Clone)]
struct Io {
    board: Board,
    lcd_status: bool,
    diodes: [u8; 9],
    /// The Stratos's second RAM's bank at `$2800`.
    ram2_bank: u16,
    /// The 32 KB bank at `$8000`: its offset in the program, or none (the empty slot).
    rom_bank: Option<u16>,
    egr: Option<Arc<[u8]>>,
    /// The Stratos's select (mux and board LEDs); the Corona's first one (board LEDs' file).
    select: u8,
    /// The Corona's second select: the mux, and the LCD's data.
    select2: u8,
    control: u8,
    control2: u8,
    /// The keys' LED data.
    led_data: u8,
    /// The board LEDs' data (Corona).
    led_data2: u8,
    /// The LCD's controller as the program talks to it.
    lcd_count: u8,
    lcd_command: u8,
    lcd_ready: bool,
    /// The Simultano's LCD RAM.
    lcd_ram: [u8; 0x80],
    keys: [u8; 9],
    buttons: Buttons,
    magnets: Magnets,
    tick: Every,
    now: u64,
    squares: Matrix<BOARD_LEDS>,
    key_leds: Matrix<KEY_LEDS>,
}

impl Io {
    /// The selected file's squares: a bit a rank, set when pressed or occupied.
    #[inline]
    fn file(&self, file: u8) -> u8 {
        if file >= 8 {
            return 0;
        }
        if self.board == Board::Corona {
            self.magnets.file(file)
        } else {
            self.buttons.file(file)
        }
    }

    #[inline]
    fn rom_byte(&self, rom: &[u8], address: u16) -> u8 {
        match self.rom_bank {
            Some(base) => rom[usize::from(base | (address & 0x7fff))],
            // Bank 2 is the EGR II socket, bank 3 is open. The
            // Simultano interchanges the low two bank-select pins.
            None if (self.board == Board::Simultano && self.control & 3 == 1)
                || (self.board == Board::Corona && self.control2 & 3 == 2) =>
            {
                self.egr
                    .as_ref()
                    .map_or(0xff, |rom| rom[usize::from(address & 0x7fff)])
            }
            None => 0xff,
        }
    }

    /// The banks in the page table: the ROM's 32 KB at `$8000` (none: the I/O reads the empty
    /// slot), the Stratos's second RAM's 4 KB at `$2800`.
    fn map_banks(&self, map: &mut Map) {
        match self.rom_bank {
            Some(base) => map.rom(0x8000, 0xffff, |a| usize::from(base | (a & 0x7fff))),
            None => map.io(0x8000, 0xffff),
        }
        if self.board == Board::Stratos {
            let bank = self.ram2_bank;
            map.ram2(0x2800, 0x37ff, |a| {
                usize::from((((a - 0x2800) & 0x0fff) | bank) & 0x1fff)
            });
        }
    }

    /// The keys of the selected port, in bits 5 to 7.
    #[inline]
    fn panel(&self, sel: u8) -> u8 {
        if sel < 9 {
            let sel = usize::from(sel);
            (self.keys[sel] | self.diodes[sel]) << 5
        } else {
            0
        }
    }

    fn lcd_write(&mut self, data: u8) {
        let data = data & 0x0f;
        if self.lcd_count == 0 {
            self.lcd_command = data;
        }
        // It expects so many writes a row.
        const COUNT: [u8; 5] = [0, 9, 9, 1, 12];
        let command = self.lcd_command;
        if command > 4 || self.lcd_count == COUNT[usize::from(command)] {
            if command & 8 != 0 {
                self.lcd_ready = true;
            }
            self.lcd_count = 0;
        } else {
            self.lcd_count += 1;
        }
    }

    fn update_key_leds(&mut self) {
        let row = 1 << (self.control >> 5 & 1);
        let mut data = u32::from(!self.led_data);
        if self.board == Board::Stratos {
            data |= u32::from(!self.control) << 6 & 0x100;
        }
        self.key_leds.set(self.now, row, data);
    }

    fn stratos_read(&mut self, ram2: &[u8], address: u16) -> u8 {
        match address {
            0x2200 => !self.file(self.select & 0x0f),
            0x2600 => {
                let sel = self.select & 0x0f;
                let mut data = if sel < 8 { self.panel(sel) } else { 0 };
                if sel == 8 {
                    if self.lcd_status && self.lcd_ready {
                        data |= 0x20;
                    }
                    self.lcd_ready = false;
                    data |= 0x80;
                }
                data
            }
            0x2800..=0x37ff => {
                ram2[usize::from((((address - 0x2800) & 0x0fff) | self.ram2_bank) & 0x1fff)]
            }
            0x4000..=0x7fff => self.egr.as_ref().map_or(0xff, |rom| {
                let bank = usize::from(self.control & 2) << 13;
                rom[bank | usize::from(address & 0x3fff)]
            }),
            _ => 0,
        }
    }

    fn stratos_write(&mut self, ram2: &mut [u8], address: u16, data: u8) {
        match address {
            0x2000 => {
                self.select = data;
                self.squares
                    .set(self.now, 1 << (data & 0x0f), u32::from(!data >> 4 & 0x0f));
            }
            0x2400 => {
                self.led_data = data;
                self.update_key_leds();
            }
            0x2600 => {
                self.control = data;
                self.rom_bank = Some(if data & 1 != 0 { 0x8000 } else { 0 });
                self.ram2_bank = u16::from(data >> 1 & 1) << 12;
                self.update_key_leds();
            }
            0x2800..=0x37ff => {
                ram2[usize::from((((address - 0x2800) & 0x0fff) | self.ram2_bank) & 0x1fff)] = data;
            }
            0x3800 => self.lcd_write(data),
            _ => {}
        }
    }

    fn simultano_read(&mut self, address: u16) -> u8 {
        match address {
            0x2400 => !self.file(self.select & 0x0f),
            0x2600 => self.panel(self.select & 0x0f),
            0x6000..=0x607f => self.lcd_ram[usize::from(address & 0x7f)],
            _ => 0,
        }
    }

    fn simultano_write(&mut self, address: u16, data: u8) {
        match address {
            0x2000 => {
                self.select = data;
                self.squares
                    .set(self.now, 1 << (data & 0x0f), u32::from(data >> 4 & 3));
            }
            0x2600 => {
                self.control = data;
                // The bank's two lines are swapped.
                self.rom_bank = match (data & 1, data >> 1 & 1) {
                    (0, 0) => Some(0),
                    (0, _) => Some(0x8000),
                    _ => None,
                };
            }
            0x6000..=0x607f => self.lcd_ram[usize::from(address & 0x7f)] = data,
            _ => {}
        }
    }

    fn corona_read(&mut self, address: u16) -> u8 {
        match address {
            0x2400 => !self.file(self.select2 & 0x0f),
            0x2600 => {
                let ready = if self.lcd_ready { 0x20 } else { 0 };
                ready | 0x80
            }
            0x6600 => self.panel(self.select2 & 0x0f),
            _ => 0,
        }
    }

    fn corona_write(&mut self, address: u16, data: u8) {
        match address {
            0x2000 => {
                self.select = data;
                self.squares
                    .set(self.now, 1 << (data & 0x0f), u32::from(self.led_data2));
            }
            0x2400 => {
                self.led_data = data;
                self.update_key_leds();
            }
            0x2600 => {
                self.control = data;
                self.update_key_leds();
            }
            0x6000 => self.select2 = data,
            0x6200 => {
                self.lcd_ready = true;
                self.lcd_count = 0;
            }
            0x6400 => {
                self.led_data2 = data;
                self.squares
                    .set(self.now, 1 << (self.select & 0x0f), u32::from(data));
            }
            0x6600 => {
                self.rom_bank = match data & 3 {
                    0 => Some(0),
                    1 => Some(0x8000),
                    _ => None,
                };
                if !self.control2 & data & 4 != 0 {
                    self.lcd_write(self.select2 >> 4);
                }
                self.control2 = data;
            }
            _ => {}
        }
    }
}

impl Io65 for Io {
    fn read(&mut self, mem: &mut Mem<'_>, address: u16) -> u8 {
        self.now = mem.pins.now();
        if address < 0x2000 {
            return mem.ram[usize::from(address & 0x1fff)];
        }
        if address >= 0x8000 {
            return self.rom_byte(mem.rom, address);
        }
        match self.board {
            Board::Stratos => self.stratos_read(mem.ram2, address),
            Board::Simultano => self.simultano_read(address),
            Board::Corona => self.corona_read(address),
        }
    }

    fn write(&mut self, mem: &mut Mem<'_>, address: u16, value: u8) {
        self.now = mem.pins.now();
        if address < 0x2000 {
            mem.ram[usize::from(address & 0x1fff)] = value;
            return;
        }
        let banks = (self.rom_bank, self.ram2_bank);
        match self.board {
            Board::Stratos => self.stratos_write(mem.ram2, address, value),
            Board::Simultano => self.simultano_write(address, value),
            Board::Corona => self.corona_write(address, value),
        }
        if (self.rom_bank, self.ram2_bank) != banks {
            self.map_banks(mem.map);
        }
    }
}

impl Hardware for Io {
    fn next_event(&self) -> u64 {
        self.tick.at().min(self.buttons.next_event())
    }

    /// The tick's request: the line held until the interrupt is taken.
    fn advance(&mut self, pins: &mut Pins, now: u64) {
        self.now = now;
        if self.tick.due(now) {
            pins.set_irq(true);
        }
        self.buttons.advance(now);
    }
}

/// An LED lit for this share of a look is on: up to nine LEDs share the mux's time.
const LIT: f32 = 0.02;

/// What the LEDs showed over a look.
#[derive(Clone, Debug, PartialEq)]
pub struct Leds {
    board: Board,
    squares: Duty<BOARD_LEDS>,
    keys: Duty<KEY_LEDS>,
    /// The Simultano's LCD: its piece symbol's segments.
    piece: u8,
}

impl Leds {
    /// The ranks lit beside the board (Stratos, Simultano).
    pub fn ranks(&self) -> Bitboard {
        (0..8u32)
            .filter(|&r| match self.board {
                Board::Stratos => self.squares.lit(r, 0, LIT) || self.squares.lit(r, 1, LIT),
                _ => self.squares.lit(r, 0, LIT),
            })
            .fold(Bitboard::EMPTY, |b, r| {
                b | Bitboard::from_rank(Rank::new(r))
            })
    }

    /// The files lit below the board (Stratos, Simultano).
    pub fn files(&self) -> Bitboard {
        (0..8u32)
            .filter(|&f| match self.board {
                Board::Stratos => self.squares.lit(f, 2, LIT) || self.squares.lit(f, 3, LIT),
                _ => self.squares.lit(f, 1, LIT),
            })
            .fold(Bitboard::EMPTY, |b, f| {
                b | Bitboard::from_file(File::new(f))
            })
    }

    /// The squares lit: on the Corona each its own; elsewhere where a lit rank meets a lit
    /// file.
    pub fn squares(&self) -> Bitboard {
        if self.board == Board::Corona {
            let mut lit = Bitboard::EMPTY;
            for file in 0..8u32 {
                for rank in 0..8u32 {
                    if self.squares.lit(file, rank, LIT) {
                        lit.add(Square::from_coords(File::new(file), Rank::new(rank)));
                    }
                }
            }
            lit
        } else {
            self.ranks() & self.files()
        }
    }

    /// The square shown: one rank and one file lit (or one square's LED).
    pub fn square(&self) -> Option<Square> {
        self.squares().single_square()
    }

    /// The promotion's piece shown: on the keys' LEDs (queen 6, rook 5, bishop 4, knight 3),
    /// or the Simultano's LCD.
    pub fn promotion(&self) -> Option<Role> {
        if self.board == Board::Simultano {
            return match self.piece {
                0x3e => Some(Role::Queen),
                0x3f => Some(Role::Rook),
                0x36 => Some(Role::Bishop),
                0x7c => Some(Role::Knight),
                _ => None,
            };
        }
        let lit = |col| self.keys.lit(0, col, LIT) || self.keys.lit(1, col, LIT);
        [
            (6, Role::Queen),
            (5, Role::Rook),
            (4, Role::Bishop),
            (3, Role::Knight),
        ]
        .into_iter()
        .find(|&(col, _)| lit(col))
        .map(|(_, role)| role)
    }
}

/// A machine of the family, its time counted in its own cycles.
#[derive(Clone)]
pub struct Machine {
    model: Model,
    core: Core<Io>,
    /// The board turned round: the machine plays White from the top.
    inverted: bool,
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
    /// The machine switched on for the first time (its memory blank), its pieces in the starting
    /// position, from its set's ROMs in order (`rom::load_set`).
    pub fn new(model: Model, set: &[u8]) -> Machine {
        let image: Box<[u8; 0x10000]> = model
            .image(set)
            .into_boxed_slice()
            .try_into()
            .unwrap_or_else(|_| Box::new([0xff; 0x10000]));
        let clock = model.clock();
        let io = Io {
            board: model.board(),
            lcd_status: model.lcd_status(),
            diodes: model.diodes(),
            ram2_bank: 0,
            rom_bank: Some(0),
            egr: None,
            select: 0,
            select2: 0,
            control: 0,
            control2: 0,
            led_data: 0xff,
            led_data2: 0,
            lcd_count: 0,
            lcd_command: 0,
            lcd_ready: false,
            lcd_ram: [0; 0x80],
            keys: [0; 9],
            buttons: Buttons::default(),
            magnets: Magnets::start(),
            tick: Every::new(clock, model.irq_hz()),
            now: 0,
            squares: Matrix::new(if model.board() == Board::Corona {
                8
            } else if model.board() == Board::Stratos {
                4
            } else {
                2
            }),
            key_leds: Matrix::new(9),
        };
        let mut mem = Memory::new(Arc::<[u8; 0x10000]>::from(image), 0x2000);
        mem.ram2 = vec![0; 0x2000].into_boxed_slice();
        mem.map.ram(0x0000, 0x1fff, usize::from);
        io.map_banks(&mut mem.map);
        // The tick's request: the line held until the interrupt is taken.
        mem.pins.hold_irq = true;
        Machine {
            model,
            core: Core::new(model.chip(), mem, io),
            inverted: false,
        }
    }

    pub fn model(&self) -> Model {
        self.model
    }

    /// The machine's time since it was switched on.
    pub fn seconds(&self) -> f64 {
        self.core.cycles() as f64 / self.model.clock() as f64
    }

    /// Runs the machine for `seconds` of its time; `stop` is looked at now and then.
    pub fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let cycles = (seconds * self.model.clock() as f64) as u64;
        m6502::run(&mut self.core, cycles, stop)
    }

    /// Presses a key for two thirds of `seconds`, then lets it go for the rest.
    pub fn press(&mut self, key: Key, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let (port, bit) = key.port_bit();
        self.core.io_mut().keys[port] |= bit;
        self.run(seconds * 2.0 / 3.0, stop)?;
        self.core.io_mut().keys[port] &= !bit;
        self.run(seconds / 3.0, stop)
    }

    /// The square of the machine's board where the player's `square` is.
    fn on_board(&self, square: Square) -> Square {
        if self.inverted {
            square.rotate_180()
        } else {
            square
        }
    }

    /// Presses the square `square`, then waits for the rest of `seconds`. On the Corona's board,
    /// as MAME's sensor board takes a click: a piece lifted into the hand, or the hand's piece
    /// put down (on a piece taken, whose square reads empty for 200 ms).
    pub fn press_square(
        &mut self,
        square: Square,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        let square = self.on_board(square);
        if !self.model.magnets() {
            let delay = self.model.clock() * self.model.pressed_ms() / 1000;
            let io = self.core.io_mut();
            let now = io.now;
            io.buttons.press(square, now, delay);
            return self.run(seconds, stop);
        }
        if self.core.io_mut().magnets.click(square) == Click::Take {
            self.run(0.2, stop)?;
            self.core.io_mut().magnets.set(square, true);
            return self.run((seconds - 0.2).max(0.0), stop);
        }
        self.run(seconds, stop)
    }

    /// The LEDs since the last look, as the player sees them.
    pub fn leds(&mut self) -> Leds {
        let now = self.core.cycles();
        let io = self.core.io_mut();
        Leds {
            board: io.board,
            squares: io.squares.look(now),
            keys: io.key_leds.look(now),
            piece: io.lcd_ram[0x4c] >> 1 & 0x7f,
        }
    }

    /// The square shown on the board's LEDs over a look, from the player's side.
    fn shown_square(&mut self, leds: &Leds) -> Option<Square> {
        leds.square().map(|s| self.on_board(s))
    }
}

// ---- The machine as an engine ----

use femtochess_engines::{Engine, Limits, SearchResult};
use shakmaty::{Chess, Move, Role};

use crate::follow::{Clocked, Follower, Hands, Shown, Time};
use crate::pressure::{self, FINGER, LOOK, PAUSE, PressureBoard};

impl Machine {
    /// The level shown after Level: a square of the board (its LEDs, as the machine sees them).
    fn shown_level(&mut self, stop: &dyn Fn() -> bool) -> Result<Option<Square>, Halt> {
        self.leds();
        self.run(LOOK * 2.0, stop)?;
        Ok(self.leds().square())
    }

    /// Sets the level after New Game: Level, then Tab to its file and + or − to its rank as the
    /// board's LEDs show it, then Normal.
    pub fn set_level(&mut self, level: Square, stop: &dyn Fn() -> bool) -> Result<bool, Halt> {
        self.press(Key::Level, 0.5, stop)?;
        self.run(0.5, stop)?;
        let mut taken = false;
        for _ in 0..24 {
            let Some(shown) = self.shown_level(stop)? else {
                break;
            };
            if shown == level {
                taken = true;
                break;
            }
            let key = if shown.file() != level.file() {
                Key::Tab
            } else if shown.rank() < level.rank() {
                Key::Plus
            } else {
                Key::Minus
            };
            self.press(key, 0.5, stop)?;
        }
        self.run(0.5, stop)?;
        self.press(Key::Normal, FINGER, stop)?;
        Ok(taken)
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
        self.press(Key::of_role(role), FINGER, stop)
    }

    fn look(&mut self) -> (Option<Square>, Option<Role>) {
        let leds = self.leds();
        (self.shown_square(&leds), leds.promotion())
    }
}

impl Machine {
    /// A pawn taken en passant, lifted from the Corona's board, is put aside: the hand empty.
    fn taken_en_passant(&mut self, m: Move) {
        if let Move::EnPassant { .. } = m {
            self.core.io_mut().magnets.drop_hand();
        }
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
    /// A move pressed (lifted and put on the Corona); a promotion's piece key pressed between
    /// the pawn's two squares (Ronco's interface).
    fn play(&mut self, position: &Chess, m: Move, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let (Some(role), Some(from)) = (m.promotion(), m.from()) else {
            pressure::play(self, position, m, stop)?;
            self.taken_en_passant(m);
            return Ok(());
        };
        Machine::press_square(self, from, FINGER, stop)?;
        self.run(PAUSE, stop)?;
        Machine::press(self, Key::of_role(role), FINGER, stop)?;
        Machine::press_square(self, m.to(), FINGER, stop)
    }

    /// Play: the machine takes White, the board turned round.
    fn go(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.inverted = true;
        self.press(Key::Play, FINGER, stop)
    }

    fn answer_within(
        &mut self,
        position: &Chess,
        longest: f64,
        stop: &dyn Fn() -> bool,
    ) -> Option<Shown> {
        let Shown { m, at } = pressure::answer(self, position, longest, stop)?;
        self.taken_en_passant(m);
        Some(Shown { m, at })
    }
}

/// The machine switched on, New Game pressed and set to `level`; `booted` the machine switched on
/// and ready, kept for the next game.
fn switched_on(
    booted: &mut Machine,
    ready: &mut bool,
    level: Square,
    stop: &dyn Fn() -> bool,
) -> Result<Machine, Halt> {
    if !*ready {
        booted.run(booted.model.boot(), stop)?;
        *ready = true;
    }
    let mut m = booted.clone();
    m.press(Key::NewGame, FINGER, stop)?;
    m.run(1.0, stop)?;
    m.set_level(level, stop)?;
    Ok(m)
}

/// A level as the machine's keys set it: a square of the board, `a1` to `h8`.
pub fn parse_level(level: &str) -> Option<Square> {
    level.trim().to_ascii_lowercase().parse::<Square>().ok()
}

/// A machine of the family playing the side to move, kept in step with the game.
#[derive(Clone, Debug)]
pub struct Stratos {
    model: Model,
    /// The machine switched on, and whether it is ready for a game.
    booted: Machine,
    ready: bool,
    level: Square,
    follower: Follower<Machine>,
}

impl Stratos {
    pub(crate) fn with_module(mut self, data: &[u8]) -> Self {
        self.booted.core.io_mut().egr = Some(Arc::from(data));
        self
    }

    /// The machine from its set's ROMs in order (`rom::load_set`), at `level` (a square, `a1`
    /// to `h8`; `a1` if it is not one).
    pub fn new(model: Model, set: &[u8], level: &str) -> Stratos {
        Stratos {
            model,
            booted: Machine::new(model, set),
            ready: false,
            level: parse_level(level).unwrap_or(Square::A1),
            follower: Follower::default(),
        }
    }

    /// The wall clock the machine keeps in step with in real time (the host's by default; a
    /// test's).
    pub fn set_time(&mut self, time: Arc<dyn Time>) {
        self.follower.set_time(time);
    }

    /// The machine switched on during the player's turn: its time (seconds), if it is live.
    pub fn live_seconds(&self) -> Option<f64> {
        self.follower.live_seconds()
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
        let (booted, ready, level) = (&mut self.booted, &mut self.ready, self.level);
        self.follower.find(
            || switched_on(booted, ready, level, stop),
            position,
            history,
            longest,
            stop,
        )
    }
}

impl Engine for Stratos {
    fn name(&self) -> &str {
        self.model.name()
    }

    /// `Level`: a square of the board, `a1` to `h8`.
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn endgame_rom_has_two_halves_on_stratos_and_one_bank_on_corona_and_simultano() {
        let mut data = vec![0x37; 0x8000];
        data[0x4000..].fill(0xa6);
        for model in [Model::Stratos, Model::Corona, Model::Simultano] {
            let mut machine = Stratos::new(model, &[], "").with_module(&data);
            let io = machine.booted.core.io_mut();
            match model {
                Model::Stratos => {
                    assert_eq!(io.stratos_read(&[], 0x7fff), 0x37);
                    io.stratos_write(&mut [], 0x2600, 2);
                    assert_eq!(io.stratos_read(&[], 0x4000), 0xa6);
                    continue;
                }
                Model::Corona => io.corona_write(0x6600, 2),
                _ => io.simultano_write(0x2600, 1),
            }
            assert_eq!(io.rom_byte(&[], 0x8000), 0x37);
            assert_eq!(io.rom_byte(&[], 0xffff), 0xa6);
            io.control = 3;
            io.control2 = 3;
            assert_eq!(io.rom_byte(&[], 0x8000), 0xff);
        }
    }
}
