//! Fidelity's Elite family, Dan and Kathe Spracklen's programs on a 65C02 and a board of magnets
//! (the one of AVE's Auto Response Board): the Prestige Challenger (1982), the Elite A/S
//! Challenger (1983) with its Budapest (1983) and Glasgow (1984) programs and an experimental
//! one (1985), and the Elite Avant Garde (1986) with its 2100 and Private Line versions. The
//! hardware follows MAME's driver (`src/mame/fidelity/elite.cpp`, BSD-3-Clause, copyright hap,
//! thanks to Berger):
//!
//! - an R65C02 at 3 to 5 MHz, slowed to a half or a quarter of its clock while A13 or A14 is
//!   high (`clockdiv.cpp`); an IRQ 600 times a second;
//! - 4 to 16 KB of RAM, the program's ROMs at the top of memory (the Avant Garde 2100's book in
//!   four banks of 8 KB at `$A000`);
//! - an 8255 PPI (the Prestige: plain latches): its port C selects, through a 7442, a file of
//!   the board (a rank on the Avant Garde, whose board is turned), a row of LEDs and digits, or
//!   the keys; port B reads three more keys;
//! - 8 × 8 LEDs on the squares and a row of status LEDs, four (or eight) 7-segment digits.
//!
//! The ROMs are the user's own (`engines/retro/feag.zip`… on the card), never in this
//! repository.

use std::sync::Arc;
use std::time::Duration;

use crate::bus65::{Io65, Mem, Memory};
use shakmaty::{Bitboard, Square};

use crate::fidel::{self, Chip, Clocks, DIGITS, Glow, Lines, Machine6502, Recent, Squares, Wiring};
pub use crate::follow::Halt;

/// The machines of this family, by their MAME set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Model {
    /// The Prestige Challenger's original program, its six known sets.
    Prestige,
    Prestige2,
    Prestige3,
    Prestige4,
    Prestige5,
    Prestige6,
    PrestigeBudapest,
    PrestigeGlasgow,
    /// The Elite A/S Challenger's original program.
    EliteAs,
    EliteAsBudapest,
    /// The Budapest program on model EWC, at 3.58 MHz.
    EliteAsBudapestEwc,
    EliteAsGlasgow,
    EliteAsGlasgow2,
    EliteAsGlasgow3,
    /// The experimental Elite A/S of 1985, a prototype at 5 MHz.
    EliteAsExperimental,
    AvantGarde,
    /// Fidelity Deutschland's conversion of the Avant Garde, its board in a box of its own.
    PrivateLine,
    AvantGarde2100,
    AvantGarde2100b,
}

/// The boards, by their memory map.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Board {
    /// The Prestige: 6 + 8 KB of RAM, latches instead of the PPI.
    Prestige,
    /// The Elite A/S: 4 KB of RAM, ROM at `$8000`.
    Eas,
    /// The Avant Garde's: 8 + 8 KB of RAM, ROM from `$A000`.
    Eag,
    /// The Avant Garde 2100's: its ROM at `$A000` in banks.
    Eag2100,
}

impl Model {
    pub const ALL: [Model; 19] = [
        Model::Prestige,
        Model::Prestige2,
        Model::Prestige3,
        Model::Prestige4,
        Model::Prestige5,
        Model::Prestige6,
        Model::PrestigeBudapest,
        Model::PrestigeGlasgow,
        Model::EliteAs,
        Model::EliteAsBudapest,
        Model::EliteAsBudapestEwc,
        Model::EliteAsGlasgow,
        Model::EliteAsGlasgow2,
        Model::EliteAsGlasgow3,
        Model::EliteAsExperimental,
        Model::AvantGarde,
        Model::PrivateLine,
        Model::AvantGarde2100,
        Model::AvantGarde2100b,
    ];

    /// The MAME set, the name on the card (`feag.zip`…).
    pub fn set(self) -> &'static str {
        match self {
            Model::Prestige => "fpres",
            Model::Prestige2 => "fpresa",
            Model::Prestige3 => "fpresb",
            Model::Prestige4 => "fpresc",
            Model::Prestige5 => "fpresd",
            Model::Prestige6 => "fprese",
            Model::PrestigeBudapest => "fpresbu",
            Model::PrestigeGlasgow => "fpresgla",
            Model::EliteAs => "feas",
            Model::EliteAsBudapest => "feasbu",
            Model::EliteAsBudapestEwc => "feasbua",
            Model::EliteAsGlasgow => "feasgla",
            Model::EliteAsGlasgow2 => "feasglaa",
            Model::EliteAsGlasgow3 => "feasglab",
            Model::EliteAsExperimental => "feasx",
            Model::AvantGarde => "feag",
            Model::PrivateLine => "feagpriv",
            Model::AvantGarde2100 => "feag2100",
            Model::AvantGarde2100b => "feag2100a",
        }
    }

    /// The machine's name for the screens.
    pub fn name(self) -> &'static str {
        match self {
            Model::Prestige => "Prestige 1982",
            Model::Prestige2 => "Prestige (set 2) 1982",
            Model::Prestige3 => "Prestige (set 3) 1982",
            Model::Prestige4 => "Prestige (set 4) 1982",
            Model::Prestige5 => "Prestige (set 5) 1982",
            Model::Prestige6 => "Prestige (set 6) 1982",
            Model::PrestigeBudapest => "Prestige Budapest 1983",
            Model::PrestigeGlasgow => "Prestige Glasgow 1984",
            Model::EliteAs => "Elite A/S 1983",
            Model::EliteAsBudapest => "Elite A/S Budapest 1983",
            Model::EliteAsBudapestEwc => "Elite A/S Budapest EWC 1983",
            Model::EliteAsGlasgow => "Elite A/S Glasgow 1984",
            Model::EliteAsGlasgow2 => "Elite A/S Glasgow (set 2) 1984",
            Model::EliteAsGlasgow3 => "Elite A/S Glasgow (set 3) 1984",
            Model::EliteAsExperimental => "Elite A/S Experimental 1985",
            Model::AvantGarde => "Elite Avant Garde 1986",
            Model::PrivateLine => "Elite Private Line 1986",
            Model::AvantGarde2100 => "Elite Avant Garde 2100 1986",
            Model::AvantGarde2100b => "Elite Avant Garde 2100 (set 2) 1986",
        }
    }

    pub fn of_set(set: &str) -> Option<Model> {
        Model::ALL.into_iter().find(|m| m.set() == set)
    }

    fn board(self) -> Board {
        match self {
            Model::Prestige
            | Model::Prestige2
            | Model::Prestige3
            | Model::Prestige4
            | Model::Prestige5
            | Model::Prestige6
            | Model::PrestigeBudapest
            | Model::PrestigeGlasgow => Board::Prestige,
            Model::EliteAsExperimental | Model::AvantGarde | Model::PrivateLine => Board::Eag,
            Model::AvantGarde2100 | Model::AvantGarde2100b => Board::Eag2100,
            _ => Board::Eas,
        }
    }

    /// The Avant Garde's board, turned: the 7442 selects ranks, and its keys are laid out
    /// differently.
    fn avant_garde(self) -> bool {
        matches!(
            self,
            Model::AvantGarde | Model::AvantGarde2100 | Model::AvantGarde2100b
        )
    }

    /// The CPU clock.
    pub fn clock(self) -> u32 {
        match self {
            Model::EliteAs | Model::EliteAsBudapest => 3_000_000,
            Model::EliteAsBudapestEwc => 3_579_545,
            _ if self.board() == Board::Prestige => 4_000_000,
            Model::EliteAsGlasgow | Model::EliteAsGlasgow2 | Model::EliteAsGlasgow3 => 4_000_000,
            _ => 5_000_000,
        }
    }

    fn clocks(self) -> Clocks {
        let eag = matches!(self.board(), Board::Eag | Board::Eag2100);
        Clocks {
            chip: Chip::Rockwell,
            clock: self.clock(),
            irq_hz: 600,
            irq_ns: if eag { 15_250 } else { 13_700 },
            // MAME's factory setting: by two at 3 MHz, by four above.
            divider: if self.clock() == 3_000_000 { 2 } else { 4 },
        }
    }

    /// The CPU's 64 KB, and the 2100's 32 KB of banks, from the set's ROMs in order
    /// (`rom::load_set`). The Elite A/S's ROMs are loaded a 2 KB quarter at a time, at
    /// scattered addresses (MAME's `ROM_CONTINUE`).
    pub fn image(self, set: &[u8]) -> (Vec<u8>, Vec<u8>) {
        let mut image = fidel::blank();
        let mut bank = vec![0xff; 0x8000];
        let file = |i: usize, size: usize| set.get(i * size..(i + 1) * size).unwrap_or(&[]);
        // The quarters of an 8 KB ROM at `at`, `at + $1000`, `at + $800`, `at + $1800`.
        let quarters = |image: &mut [u8], at: usize, rom: &[u8]| {
            for (q, to) in [0, 0x1000, 0x800, 0x1800].into_iter().enumerate() {
                let part = rom.get(q * 0x800..(q + 1) * 0x800).unwrap_or(&[]);
                fidel::put(image, at + to, part);
            }
        };
        match self {
            _ if self.board() == Board::Prestige => fidel::put(&mut image, 0xb000, set),
            Model::EliteAs | Model::EliteAsBudapest => {
                quarters(&mut image, 0x8000, file(0, 0x2000));
                fidel::put(&mut image, 0xc000, set.get(0x2000..).unwrap_or(&[]));
            }
            Model::EliteAsBudapestEwc
            | Model::EliteAsGlasgow
            | Model::EliteAsGlasgow2
            | Model::EliteAsGlasgow3 => {
                for (i, at) in [0x8000, 0xc000, 0xe000].into_iter().enumerate() {
                    quarters(&mut image, at, file(i, 0x2000));
                }
            }
            Model::PrivateLine => fidel::put(&mut image, 0x8000, set),
            Model::AvantGarde2100 | Model::AvantGarde2100b => {
                fidel::put(&mut image, 0xc000, set.get(..0x4000).unwrap_or(&[]));
                fidel::put(&mut bank, 0, set.get(0x4000..).unwrap_or(&[]));
            }
            _ => fidel::put(&mut image, 0xa000, set),
        }
        (image, bank)
    }

    /// The square of the level it starts at.
    fn first_level(self) -> &'static str {
        "a1"
    }
}

/// The keys, by what they do (the Elite A/S's labels; some have another use on the other
/// boards).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    /// Game Control (Reset on the Prestige), Option on the Avant Garde.
    Control,
    /// Speaker (Elite A/S, Prestige).
    Speaker,
    /// New Game (Avant Garde).
    NewGame,
    Rv,
    Dm,
    Cl,
    /// LV, Pawn.
    Lv,
    /// TB, Knight.
    Tb,
    /// ST, Bishop.
    St,
    /// TM, Rook.
    Tm,
    /// PV, Queen.
    Pv,
    /// PB, King.
    Pb,
}

impl Key {
    /// The key's bit: the low byte MAME's `IN.0`, the next its `IN.1`.
    fn bit(self, avant_garde: bool) -> u32 {
        if avant_garde {
            match self {
                Key::Rv => 0x01,
                Key::Control => 0x02,
                Key::Lv => 0x04,
                Key::Tb => 0x08,
                Key::St => 0x10,
                Key::Tm => 0x20,
                Key::Pv => 0x40,
                Key::Pb => 0x80,
                Key::Cl => 0x100,
                Key::Dm => 0x200,
                Key::NewGame => 0x400,
                Key::Speaker => 0,
            }
        } else {
            match self {
                Key::Control => 0x01,
                Key::Speaker => 0x02,
                Key::Pb => 0x04,
                Key::Pv => 0x08,
                Key::Tm => 0x10,
                Key::St => 0x20,
                Key::Tb => 0x40,
                Key::Lv => 0x80,
                Key::Dm => 0x100,
                Key::Cl => 0x200,
                Key::Rv => 0x400,
                Key::NewGame => 0,
            }
        }
    }
}

/// Everything the CPU sees: memory and the I/O.
#[derive(Clone)]
struct Io {
    lines: Lines,
    /// RAM from `$0000` (up to `low_end`) and at `$8000` (if `high_ram`): the bus's RAM and
    /// second RAM.
    low_end: u16,
    high_ram: bool,
    board: Board,
    rotated: bool,
    bank: Arc<[u8; 0x8000]>,
    /// The PPI's port A and C latches (C: the 7442, and the 2100's bank).
    port_a: u8,
    port_c: u8,
    /// The LEDs' and digits' latches.
    led_data: u8,
    segments: u8,
}

impl Io {
    fn mux(&self) -> u8 {
        self.port_c & 0x0f
    }

    fn update_display(&mut self) {
        let s = self.segments;
        // MAME's bitswap<8>(data, 0,1,3,2,7,5,6,4): segments a to g and the dot.
        let seg = (s & 1) << 7
            | (s >> 1 & 1) << 6
            | (s >> 3 & 1) << 5
            | (s >> 2 & 1) << 4
            | (s >> 7 & 1) << 3
            | (s >> 5 & 1) << 2
            | (s >> 6 & 1) << 1
            | (s >> 4 & 1);
        let rows = (1u16 << self.mux()) & 0x1ff;
        let columns = u16::from(self.led_data) << 8 | u16::from(seg);
        self.lines.drive(rows, columns);
    }

    fn set_port_c(&mut self, value: u8) {
        self.port_c = value;
        self.update_display();
    }

    /// The board or the keys, low when occupied or held: a file (rank 1 in bit 7) or, on the
    /// Avant Garde, a rank (the a-file in bit 0).
    fn input(&self) -> u8 {
        let mux = usize::from(self.mux());
        let data = match mux {
            0..8 if self.rotated => self.lines.board.rank(mux),
            0..8 => self.lines.board.file(mux).reverse_bits(),
            8 => self.lines.keys as u8,
            _ => 0,
        };
        !data
    }

    /// Port B: the three other keys (one per 7442 output), the printer, the speech chip idle,
    /// the language jumpers (English).
    fn port_b(&self) -> u8 {
        let held = (self.lines.keys >> 8) >> self.mux() & 1 != 0;
        if held { 0xdd } else { 0xfd }
    }

    fn read_io(&mut self, address: u16) -> u8 {
        if self.board == Board::Prestige {
            return match address {
                0x7010 => self.port_b(),
                0x7050 => self.input(),
                _ => 0xff,
            };
        }
        match address {
            0x7000 => self.port_a,
            0x7001 => self.port_b(),
            0x7002 => self.port_c,
            0x7050 => self.input(),
            _ => 0xff,
        }
    }

    fn write_io(&mut self, address: u16, value: u8) {
        match address {
            0x7020..=0x7027 => {
                let mask = 1 << (address & 7);
                self.segments = (self.segments & !mask) | if value & 0x80 != 0 { mask } else { 0 };
                self.update_display();
            }
            0x7030..=0x7037 => {
                let bit = address & 7;
                self.led_data = (self.led_data & !(1 << bit)) | (value & 1) << bit;
                self.update_display();
            }
            _ if self.board == Board::Prestige => match address {
                0x7000 => self.port_a = value,
                0x7040 => self.set_port_c(value),
                _ => {}
            },
            0x7000 => self.port_a = value,
            0x7002 => self.set_port_c(value),
            // The PPI's control: a mode set clears the outputs; else one bit of port C.
            0x7003 => {
                if value & 0x80 != 0 {
                    self.port_a = 0;
                    self.set_port_c(0);
                } else {
                    let bit = 1 << (value >> 1 & 7);
                    let c = if value & 1 != 0 {
                        self.port_c | bit
                    } else {
                        self.port_c & !bit
                    };
                    self.set_port_c(c);
                }
            }
            _ => {}
        }
    }
}

impl Io65 for Io {
    fn read(&mut self, mem: &mut Mem<'_>, address: u16) -> u8 {
        self.lines.now = mem.pins.now();
        if address < self.low_end {
            return mem.ram[usize::from(address & 0x1fff)];
        }
        match address >> 12 {
            0x7 => self.read_io(address),
            0x8 | 0x9 if self.high_ram => mem.ram2[usize::from(address & 0x1fff)],
            0xa | 0xb if self.board == Board::Eag2100 => {
                let at = usize::from(self.port_c >> 6) << 13 | usize::from(address & 0x1fff);
                self.bank[at & 0x7fff]
            }
            _ => mem.rom[usize::from(address)],
        }
    }

    fn write(&mut self, mem: &mut Mem<'_>, address: u16, value: u8) {
        self.lines.now = mem.pins.now();
        if address < self.low_end {
            mem.ram[usize::from(address & 0x1fff)] = value;
            return;
        }
        match address >> 12 {
            0x7 => self.write_io(address, value),
            0x8 | 0x9 if self.high_ram => mem.ram2[usize::from(address & 0x1fff)] = value,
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

/// An LED or a digit's segment lit this share of a look is lit: nine rows share the time.
const LIT: f32 = 0.02;

/// A machine of the Elite family, its time counted in its clock's cycles.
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
        let (image, bank) = model.image(set);
        let board = model.board();
        let mut banks = crate::image::exact::<0x8000>(Vec::new(), 0xff);
        fidel::put(&mut banks[..], 0, &bank);
        let io = Io {
            lines: Lines {
                board: Squares::starting(),
                ..Lines::default()
            },
            low_end: match board {
                Board::Prestige => 0x1800,
                Board::Eas => 0x1000,
                Board::Eag | Board::Eag2100 => 0x2000,
            },
            high_ram: board != Board::Eas,
            board,
            rotated: model.avant_garde(),
            bank: Arc::from(banks),
            port_a: 0,
            port_c: 0,
            led_data: 0,
            segments: 0,
        };
        let mut mem = Memory::new(fidel::rom64(&image), 0x2000);
        mem.ram2 = vec![0; 0x2000].into_boxed_slice();
        mem.map.rom(0x0000, 0xffff, usize::from);
        mem.map
            .ram(0x0000, io.low_end - 1, |a| usize::from(a & 0x1fff));
        mem.map.io(0x7000, 0x7fff);
        if io.high_ram {
            mem.map.ram2(0x8000, 0x9fff, |a| usize::from(a & 0x1fff));
        }
        if board == Board::Eag2100 {
            // The bank: through the I/O.
            mem.map.io(0xa000, 0xbfff);
        }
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
        let bit = key.bit(self.model.avant_garde());
        self.m.press_keys(bit, seconds, stop)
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

    /// Presses a square's sensor, as a finger on a piece: its state turned for two thirds of
    /// `seconds`, then back (MAME's forced sensor).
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

    /// The LEDs and digits since the last look.
    pub fn leds(&mut self) -> Glow {
        self.m.look()
    }

    /// The board LEDs of a look: row (the 7442's output) and column of `square`.
    fn led_of(&self, square: Square) -> (usize, usize) {
        let (f, r) = (usize::from(square.file()), usize::from(square.rank()));
        if self.model.avant_garde() {
            (r, 8 + f)
        } else {
            (f, 15 - r)
        }
    }

    /// The squares lit in a look.
    pub fn squares(&self, glow: &Glow) -> Bitboard {
        let mut lit = Bitboard::EMPTY;
        for square in Square::ALL {
            let (row, column) = self.led_of(square);
            if glow.lit(row, column, LIT) {
                lit.add(square);
            }
        }
        lit
    }

    /// The piece of the machine's promotion, on the status LEDs (their columns lit, `status`).
    fn promotion(&self, status: u16) -> Option<Role> {
        let columns = if self.model.avant_garde() {
            [12, 11, 10, 9]
        } else {
            [9, 10, 11, 12]
        };
        [Role::Queen, Role::Rook, Role::Bishop, Role::Knight]
            .into_iter()
            .zip(columns)
            .find(|&(_, c)| status >> c & 1 != 0)
            .map(|(role, _)| role)
    }

    /// What the last four looks showed, the one now among them: the squares and the status
    /// LEDs lit in any.
    fn seen(&mut self) -> (Bitboard, u16) {
        let glow = self.leds();
        let now = (self.squares(&glow), glow.row(8, LIT));
        self.recent.seen(now)
    }

    /// Forgets the looks before.
    fn unsee(&mut self) {
        self.recent.clear();
    }
}

// ---- The machine as an engine ----

use femtochess_engines::{Engine, Limits, SearchResult};
use shakmaty::{Chess, Move, Position, Role};

use crate::follow::{Clocked, Follower, Hands, Shown, move_from_to};
use crate::mephisto::Key as MephistoKey;
use crate::sensors::{self, FINGER, SensorBoard};

/// How long a finger stays on a key or a square while a level is set.
const TYPING: f64 = 0.5;

impl Machine {
    /// The digit shown on `row` now.
    fn digit(&mut self, row: usize, stop: &dyn Fn() -> bool) -> Result<u8, Halt> {
        self.leds();
        self.run(0.1, stop)?;
        Ok(self.leds().digit(row, LIT))
    }

    /// Sets a digit of a level's time as Ronco's interface does: the digit's key (ST, TB, LV
    /// for the first, second, third) until the digit shows `d`. Whether it does.
    fn set_digit(&mut self, n: usize, d: u8, stop: &dyn Fn() -> bool) -> Result<bool, Halt> {
        let (row, key) = match n {
            1 => (0, Key::St),
            2 => (2, Key::Tb),
            _ => (3, Key::Lv),
        };
        let wanted = DIGITS[usize::from(d.min(9))];
        for _ in 0..12 {
            if self.digit(row, stop)? == wanted {
                return Ok(true);
            }
            self.press(key, 0.25, stop)?;
        }
        Ok(false)
    }

    /// Sets the level as Ronco's interfaces do (BSD-3-Clause): LV, the level's square
    /// (`a1`…), then its times digit by digit (`b2 0:05 0:05`: the square again for each next
    /// time), and CL. Whether the display showed each digit typed.
    pub fn set_level(&mut self, level: &str, stop: &dyn Fn() -> bool) -> Result<bool, Halt> {
        let Some(square) = level_square(level) else {
            return Ok(false);
        };
        let mut shown = true;
        self.press(Key::Lv, TYPING, stop)?;
        self.press_square(square, TYPING, stop)?;
        let rest = level.get(3..).unwrap_or("").trim();
        if !rest.is_empty() && rest.len() <= 2 {
            let number = format!("{rest:0>2}");
            for (i, c) in number.chars().enumerate() {
                if let Some(d) = c.to_digit(10) {
                    shown &= self.set_digit(i + 2, d as u8, stop)?;
                }
            }
        } else {
            let mut k = 1;
            for c in rest.chars() {
                match c {
                    ' ' => {
                        self.press_square(square, TYPING, stop)?;
                        k = 1;
                    }
                    '/' => {
                        self.press_square(square, TYPING, stop)?;
                        k = 2;
                    }
                    ':' => {}
                    _ => {
                        if let Some(d) = c.to_digit(10) {
                            shown &= self.set_digit(k, d as u8, stop)?;
                            k += 1;
                        }
                    }
                }
            }
        }
        self.run(0.5, stop)?;
        self.press(Key::Cl, TYPING, stop)?;
        Ok(shown)
    }
}

/// The square of a level (`a1`, `b2 0:05 0:05`…).
fn level_square(level: &str) -> Option<Square> {
    let level = level.trim().to_ascii_lowercase();
    let mut chars = level.chars();
    let file = shakmaty::File::from_char(chars.next()?)?;
    let rank = shakmaty::Rank::from_char(chars.next()?)?;
    Some(Square::from_coords(file, rank))
}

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
            MephistoKey::E5 => Key::Tm,
            MephistoKey::D4 => Key::St,
            MephistoKey::C3 => Key::Tb,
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

    /// No display to ask: the promotion is read on the status LEDs, in `shown_move`.
    fn promotion_pages(&self) -> Option<(&'static [MephistoKey], MephistoKey, MephistoKey)> {
        None
    }

    /// Two square LEDs lit: a piece of the side to move, and where it goes; a promotion's
    /// piece on the status LEDs. A mate or a draw announced lights the whole first rank and
    /// waits for CL (Ronco's interfaces).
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
        move_from_to(position, from, to, self.promotion(status))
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
    /// Starts a new game as Ronco's interfaces do: Game Control, d8 and CL on the Elite A/S and
    /// the Prestige; New Game on the Avant Garde (on the Private Line, the key of Game Control).
    pub fn new_game(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        if self.model.avant_garde() {
            self.run(2.0, stop)?;
            self.press(Key::NewGame, 1.0, stop)?;
            self.run(2.0, stop)
        } else if self.model == Model::PrivateLine {
            self.run(2.0, stop)?;
            self.press(Key::Control, 1.0, stop)?;
            self.run(2.0, stop)
        } else {
            self.run(1.0, stop)?;
            self.press(Key::Control, TYPING, stop)?;
            self.press_square(Square::D8, 1.0, stop)?;
            self.press(Key::Cl, TYPING, stop)?;
            self.run(3.0, stop)
        }
    }

    /// The level's square the machine shows after LV (then CL).
    pub fn shown_level(&mut self, stop: &dyn Fn() -> bool) -> Result<Option<Square>, Halt> {
        self.press(Key::Lv, TYPING, stop)?;
        self.leds();
        self.run(0.25, stop)?;
        let glow = self.leds();
        let square = self.squares(&glow).single_square();
        self.press(Key::Cl, TYPING, stop)?;
        Ok(square)
    }
}

/// The machine switched on, its game new, and at `level`.
fn switched_on(fresh: &Machine, level: &str, stop: &dyn Fn() -> bool) -> Result<Machine, Halt> {
    let mut m = fresh.clone();
    m.new_game(stop)?;
    if !level.eq_ignore_ascii_case(m.model.first_level()) {
        m.set_level(level, stop)?;
    }
    Ok(m)
}

/// A machine of the Elite family playing the side to move, kept in step with the game.
#[derive(Clone, Debug)]
pub struct Elite {
    model: Model,
    fresh: Machine,
    /// As Ronco's interfaces take it: a square (`a1`…), then times (`b2 0:05 0:05`).
    level: String,
    follower: Follower<Machine>,
}

impl Elite {
    pub(crate) fn with_module(mut self, data: &[u8]) -> Self {
        self.fresh.m.mem().cartridge(0x2000, data);
        self
    }

    /// The machine from its MAME set's ROMs in order (`rom::load_set`), at `level`: `a1` to
    /// `a8`, `b1` to `b7`, some with their times (`b2 0:05 0:05`).
    pub fn new(model: Model, set: &[u8], level: &str) -> Elite {
        Elite {
            model,
            fresh: Machine::new(model, set),
            level: valid_level(level).unwrap_or_else(|| model.first_level().to_string()),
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

/// A level as the machine takes it: a square, then digits, spaces, colons and slashes.
fn valid_level(level: &str) -> Option<String> {
    let level = level.trim().to_ascii_lowercase();
    level_square(&level)?;
    let rest = level.get(2..)?;
    let typed = |c: char| c.is_ascii_digit() || matches!(c, ' ' | ':' | '/');
    rest.chars().all(typed).then_some(level)
}

impl Engine for Elite {
    fn name(&self) -> &str {
        self.model.name()
    }

    /// `Level`: a square (`a1` to `a8`, `b1` to `b7`), then times (`b2 0:05 0:05`).
    fn set_option(&mut self, name: &str, value: &str) {
        if self.follower.set_option(name, value) {
            return;
        }
        if !name.eq_ignore_ascii_case("level") {
            return;
        }
        if let Some(level) = valid_level(value)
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
