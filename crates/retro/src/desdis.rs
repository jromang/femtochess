//! Fidelity's Designer Display machines, Dan and Kathe Spracklen's programs: the Designer 2000
//! and 2100 Display (1988) on a 65C02, the Designer Mach III Master 2265 (1989) on a 68000 and
//! the Designer Mach IV Master 2325 (1991) on a 68020. The hardware follows MAME's driver
//! (`src/mame/fidelity/desdis.cpp`, BSD-3-Clause, copyright hap, thanks to Berger and
//! yoyo_chessboard):
//!
//! - a W65C02 at 6 MHz (the 2000: an R65C02 at 3 MHz), 8 KB of RAM, the program's ROM at
//!   `$8000` and the 2100's opening book banked in 16 KB at `$4000`; or a 68000 at 16 MHz (its
//!   ROM's address and data lines scrambled), or a 68020 at 20 MHz with RAM for a hash table;
//! - an interrupt 600 times a second, a pulse of a few µs;
//! - a 74259 latch written a bit at a time: bits 4 to 7 drive a 7442 whose outputs 0 to 7
//!   select a rank of the board and a column of LEDs, 8 the keys, 9 the beeper; bits 0 and 1,
//!   low, light the row of rank LEDs and the row of file LEDs; bit 2 the book's bank; bit 3 the
//!   LCD's polarity;
//! - a pressure-sensory board: a pressed square reads as pressed for a moment;
//! - a 4-digit LCD driven through four more 74259s;
//! - eight keys, read like the board.
//!
//! The ROMs are the user's own (`engines/retro/fdes2100d.zip`… on the card), never in this
//! repository.

use std::sync::Arc;
use std::time::Duration;

use crate::cpu::m65::{Cpu, R65c02, W65c02s};
use crate::m6502::{self, Bus as Bus6502, Pins};
use m68k::{Bus as Bus68k, BusFault, FunctionCode, IackResponse, Processor, Size};
use shakmaty::{File, Rank, Square};

use crate::bus68k::{self, Lines, Matrix, Shared};
pub use crate::follow::Halt;

/// The Mach IV's hash table.
const HASH: usize = 0x8_0000;

/// The machines of the driver, by their MAME set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Model {
    Designer2000,
    Designer2100,
    Designer2100B,
    MachIII,
    MachIIIB,
    MachIV,
}

impl Model {
    pub const ALL: [Model; 6] = [
        Model::Designer2000,
        Model::Designer2100,
        Model::Designer2100B,
        Model::MachIII,
        Model::MachIIIB,
        Model::MachIV,
    ];

    /// The MAME set, the name on the card (`fdes2100d.zip`…).
    pub fn set(self) -> &'static str {
        match self {
            Model::Designer2000 => "fdes2000d",
            Model::Designer2100 => "fdes2100d",
            Model::Designer2100B => "fdes2100da",
            Model::MachIII => "fdes2265",
            Model::MachIIIB => "fdes2265a",
            Model::MachIV => "fdes2325",
        }
    }

    /// The machine's name for the screens.
    pub fn name(self) -> &'static str {
        match self {
            Model::Designer2000 => "Designer 2000 Display 1988",
            Model::Designer2100 => "Designer 2100 Display 1988",
            Model::Designer2100B => "Designer 2100 Display (2) 1988",
            Model::MachIII => "Designer Mach III 1989",
            Model::MachIIIB => "Designer Mach III (2) 1989",
            Model::MachIV => "Designer Mach IV 1991",
        }
    }

    pub fn of_set(set: &str) -> Option<Model> {
        Model::ALL.into_iter().find(|m| m.set() == set)
    }

    /// On a 65C02.
    fn m6502(self) -> bool {
        matches!(
            self,
            Model::Designer2000 | Model::Designer2100 | Model::Designer2100B
        )
    }

    /// The CPU clock, in the clocks its core counts (the 68020's raised to its speed on the
    /// family engine: 7.35 clocks counted an instruction where it takes 3.4).
    pub fn clock(self) -> u64 {
        match self {
            Model::Designer2000 => 3_000_000,
            Model::Designer2100 | Model::Designer2100B => 6_000_000,
            Model::MachIII | Model::MachIIIB => 16_000_000,
            Model::MachIV => bus68k::m68020_clock(20_000_000),
        }
    }

    /// How long the interrupt pulse lasts, in nanoseconds.
    fn pulse_ns(self) -> u64 {
        if self.m6502() { 15_250 } else { 6_000 }
    }

    /// The memory the CPU reads, from the set's ROMs in order (`rom::load_set`): the 65C02's
    /// 32 KB program and its 32 KB book (blank on the 2000), the 68000's 64 KB descrambled,
    /// the 68020's 64 KB as it is.
    pub fn image(self, set: &[u8]) -> Vec<u8> {
        match self {
            Model::Designer2000 => {
                let mut image = set.to_vec();
                image.resize(0x1_0000, 0xff);
                image
            }
            Model::MachIII | Model::MachIIIB => descramble(&crate::mephisto68k::interleave(
                &set[..set.len() / 2],
                &set[set.len() / 2..],
            )),
            _ => set.to_vec(),
        }
    }
}

/// The Designer Mach III's ROM, its data and address lines put back in order (MAME's
/// `init_fdes2265`).
fn descramble(rom: &[u8]) -> Vec<u8> {
    let words: Vec<u16> = rom
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&w| {
            let w = u16::from_be_bytes(w);
            // bitswap<16>(w, 15,14,8,13,9,12,10,11, 3,4,5,7,6,0,1,2)
            const FROM: [u32; 16] = [2, 1, 0, 6, 7, 5, 4, 3, 11, 10, 12, 9, 13, 8, 14, 15];
            (0..16).fold(0u16, |v, bit| v | ((w >> FROM[bit]) & 1) << bit)
        })
        .collect();
    let mut out = Vec::with_capacity(rom.len());
    for i in 0..words.len() {
        // bitswap<24>(i, ..., 15,14,13,12,11,8,10,9, 7..0)
        let j = (i & !0x700) | (i >> 8 & 1) << 10 | (i >> 10 & 1) << 9 | (i >> 9 & 1) << 8;
        let w = words.get(j).copied().unwrap_or(0);
        out.extend(w.to_be_bytes());
    }
    out
}

/// The keys, as MAME's `IN.0` port; each tells a piece too.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Clear,
    /// Move, Alternate; a pawn.
    Move,
    /// Hint, Info; a knight.
    Hint,
    /// Take Back, Replay; a bishop.
    TakeBack,
    /// Level, New; a rook.
    Level,
    /// Option, Time; a queen.
    Option,
    /// Verify, Problem; a king.
    Verify,
    Shift,
}

impl Key {
    fn bit(self) -> u8 {
        match self {
            Key::Clear => 0x01,
            Key::Move => 0x02,
            Key::Hint => 0x04,
            Key::TakeBack => 0x08,
            Key::Level => 0x10,
            Key::Option => 0x20,
            Key::Verify => 0x40,
            Key::Shift => 0x80,
        }
    }

    /// The key of a piece.
    fn of(role: Role) -> Key {
        match role {
            Role::Pawn => Key::Move,
            Role::Knight => Key::Hint,
            Role::Bishop => Key::TakeBack,
            Role::Rook => Key::Level,
            Role::Queen => Key::Option,
            Role::King => Key::Verify,
        }
    }
}

/// The I/O both CPUs share: the latch, the board, the keys, the LEDs and the LCD.
#[derive(Clone)]
struct Panel {
    /// The 74259 latch.
    select: u8,
    /// The LCD's segments, a byte a digit (set for a segment off, as written).
    lcd: u32,
    keys: u8,
    /// The square pressed now.
    pressed: Option<Square>,
    matrix: Matrix,
    irq: bool,
    /// The cycle the slice started at, and the cycles run in it.
    base: u64,
    elapsed: u32,
}

impl Panel {
    fn now(&self) -> u64 {
        self.base + u64::from(self.elapsed)
    }

    /// The 7442's output: a rank (0 to 7), the keys (8), the beeper (9).
    fn line(&self) -> u8 {
        self.select >> 4
    }

    /// The LEDs lit now: rows 0 and 1 (ranks, files) for the board's columns, 2 and 3 for the
    /// ninth.
    fn settle(&mut self) {
        let rows = u16::from(!self.select & 3);
        let line = self.line();
        let (rows, leds) = match line {
            0..8 => (rows, 1u8 << line),
            8 => (rows << 2, 1),
            _ => (0, 0),
        };
        let now = self.now();
        self.matrix.settle(now, rows, leds, 0);
    }

    /// Writes bit `bit` of the latch.
    fn control(&mut self, offset: u32, bit: bool) {
        self.settle();
        let mask = 1u8 << (offset & 7);
        if bit {
            self.select |= mask;
        } else {
            self.select &= !mask;
        }
    }

    /// The board (a rank, file h in bit 0) or the keys at `offset`, in bit 7, low when set.
    fn input(&self, offset: u32) -> u8 {
        let data = match self.line() {
            line @ 0..8 => self.pressed.map_or(0, |square| {
                if u32::from(square.rank()) == 7 - u32::from(line) {
                    0x80 >> u32::from(square.file())
                } else {
                    0
                }
            }),
            8 => self.keys,
            _ => 0,
        };
        if data >> (offset & 7) & 1 != 0 {
            0
        } else {
            0x80
        }
    }

    /// Four 74259s to the LCD: bit `offset` of each digit, from data bits 0 to 3 (set for a
    /// segment off).
    fn lcd_write(&mut self, offset: u32, data: u8) {
        // bitswap<8>(1 << offset, 3,7,6,0,1,2,4,5)
        const SEGMENT: [u32; 8] = [4, 3, 2, 7, 1, 0, 5, 6];
        let mut mask = 1u32 << SEGMENT[(offset & 7) as usize];
        for i in 0..4 {
            if data >> i & 1 != 0 {
                self.lcd &= !mask;
            } else {
                self.lcd |= mask;
            }
            mask <<= 8;
        }
    }

    /// The LCD's digits, left to right, as 7-segment patterns.
    fn digits(&self) -> [u8; 4] {
        let invert = if self.select & 8 != 0 { 0 } else { 0xff };
        [0, 1, 2, 3].map(|i| ((self.lcd >> (8 * i)) as u8 ^ invert) & 0x7f)
    }
}

/// The 65C02's memory and I/O.
#[derive(Clone)]
struct Io8 {
    ram: Box<[u8; 0x2000]>,
    /// The program at `$8000`, then the book's two banks.
    rom: Arc<[u8; 0x1_0000]>,
    panel: Panel,
    /// The CPU's cycles at the instruction running.
    now: u64,
}

impl Bus6502 for Io8 {
    #[inline]
    fn read(&mut self, address: u16) -> u8 {
        match address {
            0x0000..=0x1fff => self.ram[usize::from(address & 0x1fff)],
            0x2000..=0x3fff => self.panel.input(u32::from(address)),
            0x4000..=0x7fff => {
                let bank = usize::from(self.panel.select >> 2 & 1) << 14;
                self.rom[(0x8000 | bank | usize::from(address & 0x3fff)) & 0xffff]
            }
            _ => self.rom[usize::from(address & 0x7fff)],
        }
    }

    #[inline]
    fn write(&mut self, address: u16, value: u8) {
        match address {
            0x0000..=0x1fff => self.ram[usize::from(address & 0x1fff)] = value,
            0x2000..=0x3fff => {
                self.panel.elapsed = 0;
                self.panel.base = self.now;
                self.panel.control(u32::from(address), value & 0x80 != 0);
            }
            0x6000..=0x7fff => self.panel.lcd_write(u32::from(address), value),
            _ => {}
        }
    }
}

impl Pins for Io8 {
    fn irq(&mut self) -> bool {
        self.panel.irq
    }
}

/// The 68000's and 68020's memory and I/O but the hash table.
#[derive(Clone)]
struct Io16 {
    mach4: bool,
    rom: Arc<[u8; 0x1_0000]>,
    /// The Mach III's 16 KB at `$44000`, the Mach IV's 32 KB at `$500000`.
    ram: Box<[u8; 0x8000]>,
    /// The Mach III's 64 KB at `$100000`.
    ram2: Option<Box<[u8; 0x1_0000]>>,
    panel: Panel,
}

/// The 68000's and 68020's bus.
struct Board16<'a> {
    io: &'a mut Io16,
    hash: &'a mut [u8; HASH],
}

impl Board16<'_> {
    fn read_io(&mut self, a: u32) -> u8 {
        let panel = &mut self.io.panel;
        let input = if self.io.mach4 { 0x18_0000 } else { 0x14_0000 };
        if a & !0xf == input && a & 1 == 0 {
            return panel.input(a >> 1);
        }
        // Unmapped: high.
        0xff
    }

    fn write_io(&mut self, a: u32, value: u8) {
        let panel = &mut self.io.panel;
        let lcd = if self.io.mach4 { 0x10_0000 } else { 0 };
        if a & 1 == 0 {
            return;
        }
        if a & !0xf == lcd {
            panel.lcd_write(a >> 1, value);
        } else if a & !0xf == 0x14_0000 {
            panel.control(a >> 1, value & 1 != 0);
        }
    }
}

impl Bus68k for Board16<'_> {
    #[inline]
    fn read(&mut self, addr: u32, size: Size, _fc: FunctionCode) -> Result<u32, BusFault> {
        let a = addr & 0xff_ffff;
        let io = &mut *self.io;
        if a < 0x1_0000 {
            return Ok(bus68k::read(&io.rom, a, size));
        }
        if io.mach4 {
            if a.wrapping_sub(0x30_0000) < 0x8_0000 {
                return Ok(bus68k::read(self.hash, a, size));
            }
            if a.wrapping_sub(0x50_0000) < 0x8000 {
                return Ok(bus68k::read(&io.ram, a, size));
            }
        } else {
            if a.wrapping_sub(0x10_0000) < 0x1_0000
                && let Some(ram2) = &io.ram2
            {
                return Ok(bus68k::read(ram2, a, size));
            }
            if a.wrapping_sub(0x4_4000) < 0x4000 {
                return Ok(bus68k::read(&io.ram, a & 0x3fff, size));
            }
        }
        let mut value = 0;
        for k in 0..size.bytes() {
            value = value << 8 | u32::from(self.read_io(a.wrapping_add(k)));
        }
        Ok(value)
    }

    #[inline]
    fn write(
        &mut self,
        addr: u32,
        size: Size,
        value: u32,
        _fc: FunctionCode,
    ) -> Result<(), BusFault> {
        let a = addr & 0xff_ffff;
        let io = &mut *self.io;
        if io.mach4 {
            if a.wrapping_sub(0x30_0000) < 0x8_0000 {
                bus68k::write(self.hash, a, size, value);
                return Ok(());
            }
            if a.wrapping_sub(0x50_0000) < 0x8000 {
                bus68k::write(&mut io.ram, a, size, value);
                return Ok(());
            }
        } else {
            if a.wrapping_sub(0x10_0000) < 0x1_0000
                && let Some(ram2) = &mut io.ram2
            {
                bus68k::write(ram2, a, size, value);
                return Ok(());
            }
            if a.wrapping_sub(0x4_4000) < 0x4000 {
                bus68k::write(&mut io.ram, a & 0x3fff, size, value);
                return Ok(());
            }
        }
        let n = size.bytes();
        for k in 0..n {
            self.write_io(a.wrapping_add(k), (value >> (8 * (n - 1 - k))) as u8);
        }
        Ok(())
    }

    fn iack(&mut self, _level: u8) -> IackResponse {
        IackResponse::Autovector
    }
}

impl Lines for Board16<'_> {
    #[inline(always)]
    fn ipl(&self) -> u8 {
        if self.io.panel.irq { 4 } else { 0 }
    }

    #[inline(always)]
    fn set_elapsed(&mut self, cycles: u32) {
        self.io.panel.elapsed = cycles;
    }
}

/// The CPU and its memory.
#[derive(Clone)]
enum Core {
    /// The 2000's R65C02.
    Rockwell { cpu: Cpu<R65c02>, io: Io8 },
    /// The 2100's W65C02.
    Wdc { cpu: Cpu<W65c02s>, io: Io8 },
    M68k {
        cpu: Processor,
        io: Box<Io16>,
        hash: Shared<HASH>,
    },
}

/// A machine of the driver, its time counted in its CPU's cycles.
#[derive(Clone)]
pub struct Machine {
    model: Model,
    core: Core,
    cycles: u64,
    ticks: u64,
    next_tick: u64,
    irq_until: u64,
    pressed_until: u64,
}

impl std::fmt::Debug for Machine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Machine")
            .field("model", &self.model)
            .field("seconds", &self.seconds())
            .finish_non_exhaustive()
    }
}

/// How long a pressed square reads pressed: 150 ms (MAME's sensor board delay).
const PRESSED_MS: u64 = 150;
/// An LED off for longer than this has gone off.
const GAP_MS: u64 = 50;

impl Machine {
    /// The machine switched on (`image`: its memory, [`Model::image`]).
    pub fn new(model: Model, image: &[u8]) -> Machine {
        let panel = Panel {
            select: 0,
            lcd: 0,
            keys: 0,
            pressed: None,
            matrix: Matrix::new(model.clock() * GAP_MS / 1000),
            irq: false,
            base: 0,
            elapsed: 0,
        };
        let core = if model.m6502() {
            // The program at $8000 and the book's banks after it.
            let mut memory = vec![0xff; 0x1_0000];
            let program = image.len().min(0x8000);
            memory[..program].copy_from_slice(&image[..program]);
            let book = &image[program..];
            memory[0x8000..0x8000 + book.len().min(0x8000)]
                .copy_from_slice(&book[..book.len().min(0x8000)]);
            let io = Io8 {
                ram: bus68k::zeroed(),
                rom: bus68k::rom(&memory, 0xff),
                panel,
                now: 0,
            };
            let mut core = if model == Model::Designer2000 {
                Core::Rockwell {
                    cpu: Cpu::new(),
                    io,
                }
            } else {
                Core::Wdc {
                    cpu: Cpu::new(),
                    io,
                }
            };
            match &mut core {
                Core::Rockwell { cpu, io } => cpu.reset(io),
                Core::Wdc { cpu, io } => cpu.reset(io),
                Core::M68k { .. } => {}
            }
            core
        } else {
            let mut io = Box::new(Io16 {
                mach4: model == Model::MachIV,
                rom: bus68k::rom(image, 0xff),
                ram: bus68k::zeroed(),
                ram2: (model != Model::MachIV).then(bus68k::zeroed),
                panel,
            });
            let hash = Shared::new();
            let mut cpu = if model == Model::MachIV {
                bus68k::family(m68k::Model::M68020)
            } else {
                Processor::new(m68k::Model::M68000)
            };
            {
                let mut guard = hash.lock();
                cpu.reset(&mut Board16 {
                    io: &mut io,
                    hash: &mut guard,
                });
            }
            Core::M68k { cpu, io, hash }
        };
        Machine {
            model,
            core,
            cycles: 0,
            ticks: 0,
            next_tick: model.clock() / 600,
            irq_until: 0,
            pressed_until: 0,
        }
    }

    pub fn model(&self) -> Model {
        self.model
    }

    /// The machine's time since it was switched on.
    pub fn seconds(&self) -> f64 {
        self.cycles as f64 / self.model.clock() as f64
    }

    fn panel(&mut self) -> &mut Panel {
        match &mut self.core {
            Core::Rockwell { io, .. } => &mut io.panel,
            Core::Wdc { io, .. } => &mut io.panel,
            Core::M68k { io, .. } => &mut io.panel,
        }
    }

    /// Runs the CPU for at least `cycles` from `self.cycles`; the cycles it ran.
    fn run_slice(&mut self, cycles: u32) -> Result<u32, Halt> {
        let start = self.cycles;
        macro_rules! run6502 {
            ($cpu:expr, $io:expr) => {{
                let (cpu, io) = ($cpu, $io);
                let first = cpu.cycles();
                let end = first + u64::from(cycles);
                while cpu.cycles() < end {
                    io.now = start + (cpu.cycles() - first);
                    m6502::step(cpu, io);
                    if m6502::halted(cpu) {
                        return Err(Halt::Crashed);
                    }
                }
                Ok((cpu.cycles() - first) as u32)
            }};
        }
        match &mut self.core {
            Core::Rockwell { cpu, io } => run6502!(cpu, io),
            Core::Wdc { cpu, io } => run6502!(cpu, io),
            Core::M68k { cpu, io, hash } => {
                io.panel.base = start;
                let mut hash = hash.lock();
                let used = bus68k::run_slice(
                    cpu,
                    &mut Board16 {
                        io,
                        hash: &mut hash,
                    },
                    cycles,
                );
                if bus68k::halted(cpu) {
                    return Err(Halt::Crashed);
                }
                Ok(used)
            }
        }
    }

    /// Runs the machine for `seconds` of its time; `stop` is looked at now and then.
    pub fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let clock = self.model.clock();
        let end = self.cycles + (seconds * clock as f64) as u64;
        let pulse = clock * self.model.pulse_ns() / 1_000_000_000;
        while self.cycles < end {
            let now = self.cycles;
            if now >= self.next_tick {
                self.panel().irq = true;
                self.irq_until = self.next_tick + pulse;
                self.ticks += 1;
                self.next_tick = (self.ticks + 1) * clock / 600;
            }
            let (irq_until, pressed_until) = (self.irq_until, self.pressed_until);
            let mut deadline = end.min(self.next_tick);
            let panel = self.panel();
            if panel.irq && now >= irq_until {
                panel.irq = false;
            }
            if panel.pressed.is_some() && now >= pressed_until {
                panel.pressed = None;
            }
            if panel.irq {
                deadline = deadline.min(irq_until);
            }
            if panel.pressed.is_some() {
                deadline = deadline.min(pressed_until);
            }
            let used = self.run_slice((deadline - now).max(1) as u32)?;
            self.cycles += u64::from(used);
            if stop() {
                return Err(Halt::Stopped);
            }
        }
        Ok(())
    }

    /// Presses a key for two thirds of `seconds`, then lets it go for the rest.
    pub fn press(&mut self, key: Key, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.panel().keys |= key.bit();
        self.run(seconds * 2.0 / 3.0, stop)?;
        self.panel().keys &= !key.bit();
        self.run(seconds / 3.0, stop)
    }

    /// Presses a piece down on `square`, then waits for the rest of `seconds`.
    pub fn press_square(
        &mut self,
        square: Square,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        self.panel().pressed = Some(square);
        self.pressed_until = self.cycles + self.model.clock() * PRESSED_MS / 1000;
        self.run(seconds, stop)
    }

    /// The LEDs since the last look, and the LCD.
    pub fn leds(&mut self) -> Leds {
        let now = self.cycles;
        let panel = self.panel();
        panel.base = now;
        panel.elapsed = 0;
        panel.settle();
        Leds {
            look: panel.matrix.look(now),
            digits: panel.digits(),
        }
    }
}

/// The LEDs over a look, and the LCD.
#[derive(Clone, Debug)]
pub struct Leds {
    look: bus68k::Look,
    /// The LCD's digits, left to right.
    pub digits: [u8; 4],
}

impl Leds {
    /// The LED of `row` (0 the ranks, 1 the files) and `column` was on all through the look.
    pub fn steady(&self, row: usize, column: usize) -> bool {
        self.look.steady[(row * 8 + column) & 127]
    }

    /// The share of the look the LED of `row` and `column` was on.
    pub fn duty(&self, row: usize, column: usize) -> f32 {
        self.look.duty[(row * 8 + column) & 127]
    }

    /// The square shown: one rank and one file lit all through the look.
    pub fn square(&self) -> Option<Square> {
        let ranks: Vec<usize> = (0..8).filter(|&c| self.steady(0, c)).collect();
        let files: Vec<usize> = (0..8).filter(|&c| self.steady(1, c)).collect();
        match (ranks.as_slice(), files.as_slice()) {
            ([rank], [file]) => Some(Square::from_coords(
                File::new(*file as u32),
                Rank::new(*rank as u32),
            )),
            _ => None,
        }
    }

    /// `square`'s LEDs were on during the look, flashing or not.
    fn shows(&self, square: Square) -> bool {
        self.duty(0, usize::from(square.rank())) > 0.01
            && self.duty(1, usize::from(square.file())) > 0.01
    }

    /// The LCD announces a mate found or a draw, and waits for Clear (Ronco's interface):
    /// `?M?x` (a mate in x; the Designer 2000 shows its ` M  ` alone), `dr?3` (a threefold
    /// repetition), `dr50` (the fifty-move rule).
    fn announcement(&self) -> bool {
        let [a, b, c, d] = self.digits;
        ((b == 0x54 || b == 0x37) && (d != 0 || a == 0 && c == 0))
            || (a == 0x5e && b == 0x50 && d == 0x4f)
            || (a == 0x5e && b == 0x50 && c == 0x6d && d == 0x3f)
    }
}

// ---- The machine as an engine ----

use femtochess_engines::{Engine, Limits, SearchResult};
use shakmaty::{Chess, Move, Role};

use crate::follow::{Clocked, Follower, Hands, Shown};
use crate::pressure::{self, FINGER, PressureBoard};

/// How long to wait around a key or a square while a level is set (Ronco's interface).
const TYPING: f64 = 0.5;

/// A level: the square pressed after Level (`a1` to `h8`).
fn level_square(level: &str) -> Option<Square> {
    level.trim().parse().ok()
}

impl Machine {
    /// Sets the level: Level, the level's square, Clear (Ronco's interface).
    pub fn set_level(&mut self, level: &str, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let Some(square) = level_square(level) else {
            return Ok(());
        };
        self.press(Key::Level, FINGER, stop)?;
        self.run(TYPING, stop)?;
        self.press_square(square, FINGER, stop)?;
        self.run(TYPING, stop)?;
        self.press(Key::Clear, FINGER, stop)
    }

    /// Clears an announcement the LCD shows.
    fn clear_announcement(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        if self.leds().announcement() {
            self.press(Key::Clear, FINGER, stop)?;
        }
        Ok(())
    }
}

impl PressureBoard for Machine {
    fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        Machine::run(self, seconds, stop)
    }

    fn seconds(&self) -> f64 {
        Machine::seconds(self)
    }

    /// An announcement is cleared before a square is pressed (Ronco's interface).
    fn press_square(
        &mut self,
        square: Square,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        self.clear_announcement(stop)?;
        Machine::press_square(self, square, seconds, stop)
    }

    fn press_promotion(&mut self, role: Role, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.press(Key::of(role), FINGER, stop)
    }

    fn look(&mut self) -> (Option<Square>, Option<Role>) {
        (self.leds().square(), None)
    }

    fn between_looks(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.clear_announcement(stop)
    }

    /// Verify, then each piece key a few times until the square's LEDs light for one (it shows
    /// the pieces of that kind one by one), then Clear (Ronco's interface).
    fn promotion_after(
        &mut self,
        to: Square,
        stop: &dyn Fn() -> bool,
    ) -> Result<Option<Role>, Halt> {
        self.run(FINGER, stop)?;
        self.press(Key::Verify, FINGER, stop)?;
        let mut found = None;
        'pieces: for role in [Role::Queen, Role::Knight, Role::Bishop, Role::Rook] {
            for _ in 0..8 {
                self.leds();
                self.press(Key::of(role), TYPING, stop)?;
                for _ in 0..4 {
                    self.run(0.15, stop)?;
                    if self.leds().shows(to) {
                        found = Some(role);
                        break 'pieces;
                    }
                }
            }
        }
        self.run(FINGER, stop)?;
        self.press(Key::Clear, FINGER, stop)?;
        Ok(found)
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
        pressure::play(self, position, m, stop)
    }

    /// Move: the machine plays the side to move.
    fn go(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.press(Key::Move, FINGER, stop)
    }

    fn answer_within(
        &mut self,
        position: &Chess,
        longest: f64,
        stop: &dyn Fn() -> bool,
    ) -> Option<Shown> {
        pressure::answer(self, position, longest, stop)
    }
}

/// The machine switched on and set to `level` (Ronco's interface: it starts at `a1`).
fn switched_on(fresh: &Machine, level: &str, stop: &dyn Fn() -> bool) -> Result<Machine, Halt> {
    let mut m = fresh.clone();
    m.run(2.0, stop)?;
    if level != "a1" {
        m.set_level(level, stop)?;
    }
    Ok(m)
}

/// A Designer playing the side to move, kept in step with the game.
#[derive(Clone, Debug)]
pub struct Designer {
    model: Model,
    fresh: Machine,
    /// The square pressed after Level (`a1`…).
    level: String,
    follower: Follower<Machine>,
}

impl Designer {
    /// The machine from its MAME set's ROMs in order (`rom::load_set`, made into its memory by
    /// [`Model::image`]), at `level`: the square pressed after Level (`a1` to `h8`).
    pub fn new(model: Model, set: &[u8], level: &str) -> Designer {
        let level = match level_square(level) {
            Some(_) => level.trim().to_ascii_lowercase(),
            None => "a1".to_string(),
        };
        Designer {
            model,
            fresh: Machine::new(model, &model.image(set)),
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
        self.follower.find(
            || switched_on(fresh, level, stop),
            position,
            history,
            longest,
            stop,
        )
    }
}

impl Engine for Designer {
    fn name(&self) -> &str {
        self.model.name()
    }

    /// `Level`: the square pressed after Level, `a1` to `h8`.
    fn set_option(&mut self, name: &str, value: &str) {
        if self.follower.set_option(name, value) {
            return;
        }
        let value = value.trim().to_ascii_lowercase();
        if name.eq_ignore_ascii_case("level")
            && level_square(&value).is_some()
            && value != self.level
        {
            self.level = value;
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
