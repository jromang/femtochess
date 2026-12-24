//! Dan and Kathe Spracklen's Sargon on AVE Micro Systems' Auto Response Board (1980), the first
//! board to see its pieces by magnets: Sargon 2.5 (1980) and Sargon 3.5 (1983) from their
//! modules, and Sargon 4.0 on Steve Braid's ARB V2 (2012). The hardware follows MAME's driver
//! (`src/mame/chess/ave_arb.cpp`, BSD-3-Clause, copyright hap, thanks to Berger):
//!
//! - an NMOS 6502 at 2 MHz, 2 KB of RAM (2 KB more on Sargon 3.5's module), the module's ROM
//!   from `$0000` to `$7FFF` and again above `$A000`; a 6522 VIA at `$8000` clocked at 1 MHz,
//!   whose timers give the program its interrupts;
//! - the VIA's port B selects a file of the board (0 to 7) or the keys (8) through a 74145, and
//!   which groups of LED columns the port A latch lights; its port A reads the selected file's
//!   magnets (a low bit per occupied rank) or the keys;
//! - 8 × 8 LEDs on the squares (the file selected, a bit per rank) and a row of status LEDs
//!   (the promotion's piece among them).
//!
//! The ARB V2: a W65C02S and a W65C22S at 16 MHz, 32 KB of RAM, Sargon 4.0's ROM above `$A000`.
//!
//! The ROMs are the user's own (`engines/retro/sargon25.zip`… on the card), never in this
//! repository.

use std::sync::Arc;
use std::time::Duration;

use crate::bus65::{self, Cpu65, Io65, Mem, Memory, Pins};
use crate::m6502;
use shakmaty::{Bitboard, File, Rank, Square};

pub use crate::follow::Halt;

/// The programs, by their MAME set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Model {
    Sargon25,
    Sargon35,
    Sargon40,
    /// AVE's Grand Master Series modules: Sargon 3.0 and 4.0.
    Gms3,
    Gms4,
}

impl Model {
    pub const ALL: [Model; 5] = [
        Model::Sargon25,
        Model::Sargon35,
        Model::Sargon40,
        Model::Gms3,
        Model::Gms4,
    ];

    /// The MAME set: the module's software, or the ARB V2's.
    pub fn set(self) -> &'static str {
        match self {
            Model::Sargon25 => "sargon25",
            Model::Sargon35 => "sargon35",
            Model::Sargon40 => "arbv2",
            Model::Gms3 => "gms30",
            Model::Gms4 => "gms40",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Model::Sargon25 => "Sargon 2.5 1980",
            Model::Sargon35 => "Sargon 3.5 1983",
            Model::Sargon40 => "Sargon 4.0",
            Model::Gms3 => "Sargon 3.0 GMS 1981",
            Model::Gms4 => "Sargon 4.0 GMS 1984",
        }
    }

    pub fn of_set(set: &str) -> Option<Model> {
        Model::ALL.into_iter().find(|m| m.set() == set)
    }

    fn v2(self) -> bool {
        self == Model::Sargon40
    }

    /// The CPU clock.
    pub fn clock(self) -> u64 {
        if self.v2() { 16_000_000 } else { 2_000_000 }
    }

    /// CPU cycles a VIA cycle lasts.
    fn via_divider(self) -> u64 {
        if self.v2() { 1 } else { 2 }
    }

    /// The 64 KB the CPU's addresses read, from the set's ROMs in order (`rom::load_set`): the
    /// module's 32 KB mirrored, or the ARB V2's 64 KB.
    fn image(self, set: &[u8]) -> Vec<u8> {
        let mut module = vec![0; 0x8000];
        let mut put = |at: usize, bytes: &[u8]| {
            let end = (at + bytes.len()).min(module.len());
            module[at..end].copy_from_slice(&bytes[..end - at]);
        };
        match self {
            Model::Sargon40 => return set.to_vec(),
            // Each 4 KB ROM twice: at $4000 and $6000, at $5000 and $7000.
            Model::Sargon25 if set.len() >= 0x2000 => {
                put(0x4000, &set[..0x1000]);
                put(0x6000, &set[..0x1000]);
                put(0x5000, &set[0x1000..0x2000]);
                put(0x7000, &set[0x1000..0x2000]);
            }
            Model::Sargon35 | Model::Gms3 => put(0x5000, set),
            // 4 KB twice ($2000, $3000), then 8 KB and 8 KB.
            Model::Gms4 if set.len() >= 0x5000 => {
                put(0x2000, &set[..0x1000]);
                put(0x3000, &set[..0x1000]);
                put(0x4000, &set[0x1000..0x5000]);
            }
            Model::Sargon25 | Model::Gms4 => {}
        }
        let mut image = module.clone();
        image.extend(module);
        image
    }

    /// Its module brings 2 KB of RAM more (`$0800`).
    fn more_ram(self) -> bool {
        matches!(self, Model::Sargon35 | Model::Gms4)
    }

    /// Played as Ronco's interface for GMS 4.0 plays it (Sargon 4.0 too): started with
    /// Options, d8 and Clear, its level shown on the status LEDs, its announcements cleared.
    fn gms(self) -> bool {
        matches!(self, Model::Sargon40 | Model::Gms4)
    }

    /// The levels it offers: 0 to 6, or 0 to 8 played as GMS 4.0.
    pub fn top_level(self) -> u8 {
        if self.gms() { 8 } else { 6 }
    }
}

/// The keys, as MAME's `IN.0` port: each has several uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    /// Hint, Black.
    Black,
    /// Variable, Clear, White, 6.
    White,
    /// Monitor, Take Back, King, 5.
    King,
    /// Self Play, Verify, Queen, 4.
    Queen,
    /// Change Board, Rook, 3.
    Rook,
    /// Change Color, Bishop, 2.
    ChangeColor,
    /// Change Level, Knight, 1.
    ChangeLevel,
    /// New Game, Options, Pawn, 0.
    NewGame,
}

impl Key {
    fn bit(self) -> u8 {
        match self {
            Key::Black => 0x01,
            Key::White => 0x02,
            Key::King => 0x04,
            Key::Queen => 0x08,
            Key::Rook => 0x10,
            Key::ChangeColor => 0x20,
            Key::ChangeLevel => 0x40,
            Key::NewGame => 0x80,
        }
    }

    /// The key of digit `n` (0 to 7).
    fn digit(n: u8) -> u8 {
        0x80 >> n.min(7)
    }
}

/// A 6522 VIA: its ports and two timers, as the program uses them.
#[derive(Clone, Debug, Default)]
struct Via {
    out_a: u8,
    out_b: u8,
    ddr_a: u8,
    ddr_b: u8,
    /// Timer 1: its latch and counter, running or not.
    t1_latch: u16,
    t1: i32,
    t1_armed: bool,
    t2_latch_low: u8,
    t2: i32,
    t2_armed: bool,
    acr: u8,
    pcr: u8,
    ifr: u8,
    ier: u8,
}

const T1: u8 = 0x40;
const T2: u8 = 0x20;

impl Via {
    fn irq(&self) -> bool {
        self.ifr & self.ier & 0x7f != 0
    }

    /// The CPU cycle from which an armed timer has run out (its interrupt flag set), the VIA
    /// at CPU cycle `at`, a VIA cycle lasting `divider` CPU cycles; `u64::MAX` if none runs.
    fn next_event(&self, at: u64, divider: u64) -> u64 {
        // A timer runs out once it has counted its value and one more.
        let out = |count: i32| at + (u64::try_from(count.max(0)).unwrap_or(0) + 1) * divider;
        let mut next = u64::MAX;
        if self.t1_armed {
            next = out(self.t1);
        }
        if self.t2_armed && self.acr & 0x20 == 0 {
            next = next.min(out(self.t2));
        }
        next
    }

    /// Port A's pins as the CPU writes them: inputs read high.
    fn port_a(&self) -> u8 {
        (self.out_a & self.ddr_a) | !self.ddr_a
    }

    fn port_b(&self) -> u8 {
        (self.out_b & self.ddr_b) | !self.ddr_b
    }

    /// Lets `cycles` VIA cycles go by.
    fn tick(&mut self, cycles: u64) {
        let cycles = cycles as i32;
        self.t1 -= cycles;
        if self.t1 < 0 {
            if self.t1_armed {
                self.ifr |= T1;
                // Free-running: reloaded from the latch (period: the latch and 2 cycles).
                if self.acr & 0x40 != 0 {
                    let period = i32::from(self.t1_latch) + 2;
                    while self.t1 < 0 {
                        self.t1 += period;
                    }
                } else {
                    self.t1_armed = false;
                }
            }
            if !self.t1_armed {
                self.t1 = self.t1.rem_euclid(0x1_0000);
            }
        }
        // Timer 2 counts phi2 cycles unless it counts pulses on PB6.
        if self.acr & 0x20 == 0 {
            self.t2 -= cycles;
            if self.t2 < 0 {
                if self.t2_armed {
                    self.ifr |= T2;
                    self.t2_armed = false;
                }
                self.t2 = self.t2.rem_euclid(0x1_0000);
            }
        }
    }

    /// Reads register `reg`; `input_a` gives port A's pins.
    fn read(&mut self, reg: u8, input_a: u8) -> u8 {
        let flags = |ifr: u8, ier: u8| ifr | if ifr & ier & 0x7f != 0 { 0x80 } else { 0 };
        match reg & 0x0f {
            0x0 => self.out_b & self.ddr_b | !self.ddr_b,
            0x1 | 0xf => (input_a & !self.ddr_a) | (self.out_a & self.ddr_a),
            0x2 => self.ddr_b,
            0x3 => self.ddr_a,
            0x4 => {
                self.ifr &= !T1;
                self.t1.max(0) as u8
            }
            0x5 => (self.t1.max(0) >> 8) as u8,
            0x6 => self.t1_latch as u8,
            0x7 => (self.t1_latch >> 8) as u8,
            0x8 => {
                self.ifr &= !T2;
                self.t2.max(0) as u8
            }
            0x9 => (self.t2.max(0) >> 8) as u8,
            0xb => self.acr,
            0xc => self.pcr,
            0xd => flags(self.ifr, self.ier),
            0xe => self.ier | 0x80,
            _ => 0,
        }
    }

    /// Writes register `reg`; whether port A or B was written.
    fn write(&mut self, reg: u8, value: u8) -> (bool, bool) {
        match reg & 0x0f {
            0x0 => {
                self.out_b = value;
                return (false, true);
            }
            0x1 | 0xf => {
                self.out_a = value;
                return (true, false);
            }
            0x2 => {
                self.ddr_b = value;
                return (false, true);
            }
            0x3 => {
                self.ddr_a = value;
                return (true, false);
            }
            0x4 | 0x6 => self.t1_latch = (self.t1_latch & 0xff00) | u16::from(value),
            0x5 => {
                self.t1_latch = (self.t1_latch & 0x00ff) | u16::from(value) << 8;
                self.t1 = i32::from(self.t1_latch) + 1;
                self.t1_armed = true;
                self.ifr &= !T1;
            }
            0x7 => {
                self.t1_latch = (self.t1_latch & 0x00ff) | u16::from(value) << 8;
                self.ifr &= !T1;
            }
            0x8 => self.t2_latch_low = value,
            0x9 => {
                self.t2 = (i32::from(value) << 8 | i32::from(self.t2_latch_low)) + 1;
                self.t2_armed = true;
                self.ifr &= !T2;
            }
            0xb => self.acr = value,
            0xc => self.pcr = value,
            0xd => self.ifr &= !(value & 0x7f),
            0xe => {
                if value & 0x80 != 0 {
                    self.ier |= value & 0x7f;
                } else {
                    self.ier &= !value;
                }
            }
            _ => {}
        }
        (false, false)
    }
}

/// The I/O the CPU sees: the VIA and what it drives.
#[derive(Clone)]
struct Io {
    v2: bool,
    more_ram: bool,
    via: Via,
    /// The 74145's input: a file (0 to 7) or the keys (8).
    mux: u8,
    /// Its decoded row (bits 0 to 8), and the LED column groups latched.
    led_rows: u16,
    led_group: u8,
    led_latch: u8,
    led_data: u16,
    keys: u8,
    occupied: Bitboard,
    /// The CPU's cycle count at the instruction running.
    now: u64,
    /// The VIA's time, in CPU cycles, brought up to date; CPU cycles a VIA cycle lasts.
    via_at: u64,
    divider: u64,
    /// When the LEDs' on-times were last brought up to date.
    since: u64,
    /// Cycles each LED was on since the last look: row (0 to 8) × 12 + column.
    on: Vec<u64>,
}

impl Io {
    /// Brings the VIA up to CPU cycle `now`: the whole VIA cycles since (counted at each
    /// instruction or at once, its timers come to the same).
    fn catch_up(&mut self, now: u64) {
        let via_cycles = (now - self.via_at) / self.divider;
        self.via_at += via_cycles * self.divider;
        self.via.tick(via_cycles);
    }

    /// The VIA's interrupt on the line; the slice ends where a timer runs out.
    fn lines(&self, pins: &mut Pins) {
        pins.set_irq(self.via.irq());
        pins.set_deadline(
            pins.deadline
                .min(self.via.next_event(self.via_at, self.divider)),
        );
    }

    /// Port A's pins: the selected file's magnets (a low bit per occupied rank, rank 1 in
    /// bit 0), or the keys (low when held).
    fn input_a(&self) -> u8 {
        let data = match self.mux {
            file @ 0..8 => (0..8u32)
                .filter(|&rank| {
                    self.occupied.contains(Square::from_coords(
                        File::new(u32::from(file)),
                        Rank::new(rank),
                    ))
                })
                .fold(0, |bits, rank| bits | 1 << rank),
            8 => self.keys,
            _ => 0,
        };
        !data
    }

    /// Adds the time since the last change to the LEDs that were on.
    fn settle(&mut self) {
        let elapsed = self.now.saturating_sub(self.since);
        self.since = self.now;
        if elapsed == 0 {
            return;
        }
        for row in 0..9 {
            if self.led_rows & (1 << row) == 0 {
                continue;
            }
            for column in 0..12 {
                if self.led_data & (1 << column) != 0 {
                    self.on[row * 12 + column] += elapsed;
                }
            }
        }
    }

    /// What the VIA's ports drive now: the 74145, the LED latch and its groups.
    fn ports_changed(&mut self) {
        self.settle();
        let b = self.via.port_b();
        self.mux = b & 0x0f;
        self.led_rows = (1u16 << self.mux) & 0x1ff;
        self.led_group = (b >> 4) & 3;
        self.led_latch = !self.via.port_a();
        let mut mask = 0;
        if self.led_group & 1 != 0 {
            mask |= 0xf00;
        }
        if self.led_group & 2 != 0 {
            mask |= 0x0ff;
        }
        let latch = u16::from(self.led_latch);
        self.led_data = (self.led_data & !mask) | ((latch << 8 | latch) & mask);
    }

    fn via_register(address: u16) -> Option<u8> {
        (0x8000..=0x9fff)
            .contains(&address)
            .then_some((address & 0x0f) as u8)
    }

    /// The RAM's index of `address`, if it is RAM.
    fn ram_index(&self, address: u16) -> Option<usize> {
        if self.v2 {
            return (address < 0x8000).then_some(usize::from(address));
        }
        let a = address & 0xefff;
        match a {
            0x0000..=0x07ff => Some(usize::from(a)),
            0x0800..=0x0fff if self.more_ram => Some(usize::from(a)),
            _ => None,
        }
    }
}

impl Io {
    /// A read as the machine's bus answers it.
    fn bus_read(&mut self, mem: &mut Mem<'_>, address: u16) -> u8 {
        if let Some(reg) = Io::via_register(address) {
            let input = self.input_a();
            return self.via.read(reg, input);
        }
        if let Some(i) = self.ram_index(address) {
            return mem.ram[i];
        }
        mem.rom.get(usize::from(address)).copied().unwrap_or(0)
    }

    /// A write as the machine's bus takes it.
    fn bus_write(&mut self, mem: &mut Mem<'_>, address: u16, value: u8) {
        if let Some(reg) = Io::via_register(address) {
            let (a, b) = self.via.write(reg, value);
            if a || b {
                self.ports_changed();
            }
            return;
        }
        if let Some(i) = self.ram_index(address) {
            mem.ram[i] = value;
        }
    }
}

/// An access out of the RAM and the ROM: the VIA brought up to the instruction's time first, its
/// interrupt and next event set after.
impl Io65 for Io {
    fn read(&mut self, mem: &mut Mem<'_>, address: u16) -> u8 {
        self.now = mem.pins.now();
        self.catch_up(self.now);
        let value = self.bus_read(mem, address);
        self.lines(mem.pins);
        value
    }

    fn write(&mut self, mem: &mut Mem<'_>, address: u16, value: u8) {
        self.now = mem.pins.now();
        self.catch_up(self.now);
        self.bus_write(mem, address, value);
        self.lines(mem.pins);
    }
}

/// The CPU, its memory (the module's ROM, or the ARB V2's) and its I/O, on the shared bus.
#[derive(Clone)]
struct Core {
    cpu: Cpu65,
    mem: Memory,
    io: Io,
}

impl Core {
    fn io(&mut self) -> &mut Io {
        &mut self.io
    }

    fn cycles(&self) -> u64 {
        self.cpu.cycles()
    }

    /// Runs until cycle `end` at most, the VIA brought up to date first; `false` if the CPU
    /// stopped for good. The slice ends where a timer runs out, and the run with it: the VIA
    /// counts at the instruction that sees its interrupt. A CPU that waits (WAI) steps a cycle
    /// at a time.
    fn run_until(&mut self, end: u64) -> bool {
        let now = self.cpu.cycles();
        self.io.catch_up(now);
        self.mem.pins.deadline = end;
        self.io.lines(&mut self.mem.pins);
        let bus = &mut self.mem.bus(&mut self.io);
        match &mut self.cpu {
            Cpu65::W65c02s(cpu) => bus65::run_flat::<_, 0xa000, true>(cpu, bus),
            other => other.run(bus),
        }
    }
}

/// The board LEDs over a look: the share of the time each was on.
#[derive(Clone, Debug, PartialEq)]
pub struct Leds {
    duty: Vec<f32>,
}

/// An LED on for this share of a look is lit: nine rows share the time, and a move's square
/// may flash.
const LIT: f32 = 0.02;

impl Leds {
    fn lit(&self, row: usize, column: usize) -> bool {
        self.duty[row * 12 + column] > LIT
    }

    /// The squares lit.
    pub fn squares(&self) -> Bitboard {
        let mut lit = Bitboard::EMPTY;
        for file in 0..8 {
            for rank in 0..8 {
                if self.lit(file, rank) {
                    lit.add(Square::from_coords(
                        File::new(file as u32),
                        Rank::new(rank as u32),
                    ));
                }
            }
        }
        lit
    }

    /// The status LED `column` (the row of the keys' line).
    pub fn status(&self, column: usize) -> bool {
        self.lit(8, column)
    }
}

/// An ARB with its program, its time counted in its own cycles.
#[derive(Clone)]
pub struct Machine {
    model: Model,
    cpu: Core,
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
    /// The machine switched on, its pieces in the starting position, from its set's ROMs in
    /// order (`rom::load_set`).
    pub fn new(model: Model, set: &[u8]) -> Machine {
        let mut mem = Memory::new(
            Arc::from(model.image(set)),
            if model.v2() { 0x8000 } else { 0x1000 },
        );
        mem.map.rom(0x0000, 0xffff, usize::from);
        if model.v2() {
            mem.map.ram(0x0000, 0x7fff, usize::from);
        } else {
            // A12 not decoded for the RAM.
            let end = if model.more_ram() { 0x0fff } else { 0x07ff };
            mem.map.ram(0x0000, end, usize::from);
            mem.map
                .ram(0x1000, 0x1000 + end, |a| usize::from(a & 0xefff));
        }
        mem.map.io(0x8000, 0x9fff);
        let io = Io {
            v2: model.v2(),
            more_ram: model.more_ram(),
            via: Via::default(),
            mux: 0,
            led_rows: 0,
            led_group: 0,
            led_latch: 0,
            led_data: 0,
            keys: 0,
            occupied: Bitboard::from_rank(Rank::First)
                | Bitboard::from_rank(Rank::Second)
                | Bitboard::from_rank(Rank::Seventh)
                | Bitboard::from_rank(Rank::Eighth),
            now: 0,
            via_at: 0,
            divider: model.via_divider(),
            since: 0,
            on: vec![0; 9 * 12],
        };
        let mut cpu = Core {
            cpu: Cpu65::new(if model.v2() {
                bus65::Chip::W65c02s
            } else {
                bus65::Chip::M6502
            }),
            mem,
            io,
        };
        cpu.cpu.reset(&mut cpu.mem.bus(&mut cpu.io));
        Machine {
            model,
            cpu,
            looked: 0,
        }
    }

    pub fn seconds(&self) -> f64 {
        self.cpu.cycles() as f64 / self.model.clock() as f64
    }

    /// Runs the machine for `seconds` of its time; `stop` is looked at now and then.
    pub fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let end = self.cpu.cycles() + (seconds * self.model.clock() as f64) as u64;
        let mut check = self.cpu.cycles() + m6502::STOP_EVERY;
        while self.cpu.cycles() < end {
            let now = self.cpu.cycles();
            if now >= check {
                check = now + m6502::STOP_EVERY;
                if stop() {
                    return Err(Halt::Stopped);
                }
            }
            if !self.cpu.run_until(end.min(check)) {
                return Err(Halt::Crashed);
            }
        }
        Ok(())
    }

    /// Presses a key for two thirds of `seconds`, then lets it go for the rest.
    pub fn press(&mut self, key: Key, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.press_bits(key.bit(), seconds, stop)
    }

    fn press_bits(&mut self, bits: u8, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.cpu.io().keys |= bits;
        self.run(seconds * 2.0 / 3.0, stop)?;
        self.cpu.io().keys &= !bits;
        self.run(seconds / 3.0, stop)
    }

    /// Lifts the piece on `square` (or puts one there), then waits `seconds`.
    pub fn set_square(
        &mut self,
        square: Square,
        occupied: bool,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        self.cpu.io().occupied.set(square, occupied);
        self.run(seconds, stop)
    }

    /// The LEDs since the last look.
    pub fn leds(&mut self) -> Leds {
        let now = self.cpu.cycles();
        let io = self.cpu.io();
        io.now = now;
        io.settle();
        let span = (now - self.looked).max(1) as f32;
        self.looked = now;
        let on = std::mem::replace(&mut self.cpu.io().on, vec![0; 9 * 12]);
        Leds {
            duty: on.iter().map(|&t| t as f32 / span).collect(),
        }
    }
}

// ---- The machine as an engine ----

use femtochess_engines::{Engine, Limits, SearchResult};
use shakmaty::{Chess, Move, Position, Role};

use crate::follow::{Clocked, Follower, Hands, Shown, move_from_to};
use crate::mephisto::Key as MephistoKey;
use crate::sensors::{self, FINGER, SensorBoard};

/// How long a look at the LEDs lasts.
const LOOK: f64 = 0.25;

impl SensorBoard for Machine {
    fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        Machine::run(self, seconds, stop)
    }

    fn seconds(&self) -> f64 {
        Machine::seconds(self)
    }

    /// The shared moves press only CL (on a display the ARB has not) and a promotion's piece
    /// (as the Mephistos name them: F6 the queen, E5 the rook, D4 the bishop, C3 the knight):
    /// Sargon 4.0 takes it from its piece keys; Sargon 2.5 and 3.5 take a queen whatever is
    /// pressed (Ronco's interface), so nothing is pressed.
    fn press(
        &mut self,
        key: MephistoKey,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        let piece = match key {
            MephistoKey::F6 => Some(Key::Queen),
            MephistoKey::E5 => Some(Key::Rook),
            MephistoKey::D4 => Some(Key::ChangeColor),
            MephistoKey::C3 => Some(Key::ChangeLevel),
            _ => None,
        };
        match piece {
            Some(key) if self.model.gms() => Machine::press(self, key, seconds, stop),
            _ => Machine::run(self, seconds, stop),
        }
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

    /// GMS 4.0 flashes its move's square once a second (on half the time): a look lasts a
    /// whole flash.
    fn look(&self) -> f64 {
        if self.model == Model::Gms4 { 1.0 } else { LOOK }
    }

    /// No display: its promotion is read on its status LEDs instead, in `shown_move`.
    fn promotion_pages(&self) -> Option<(&'static [MephistoKey], MephistoKey, MephistoKey)> {
        None
    }

    /// Two square LEDs lit: a piece of the side to move, and where it goes; a promotion's
    /// piece on the status LEDs (queen 3, rook 4, bishop 5, knight 6: Ronco's interface).
    fn shown_move(&mut self, position: &Chess) -> Option<Move> {
        let leds = self.leds();
        let lit = leds.squares();
        // Sargon 4.0 announces a mate or a draw with both long diagonals lit, and waits for
        // Clear (Ronco's interface).
        let diagonals = Bitboard(0x8142_2418_1824_4281);
        if self.model.gms() && lit & diagonals == diagonals {
            Machine::press(self, Key::White, LOOK * 2.0, &|| false).ok()?;
            return None;
        }
        let from = (lit & position.us()).single_square()?;
        let to = (lit & !Bitboard::from_square(from)).single_square()?;
        let promotion = [
            (3, Role::Queen),
            (4, Role::Rook),
            (5, Role::Bishop),
            (6, Role::Knight),
        ]
        .into_iter()
        .find(|&(column, _)| leds.status(column))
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

    /// Change Color, then (Sargon 2.5 and 3.5) the colour the machine now plays, as a status
    /// LED shows it (Ronco's interfaces).
    fn go(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.press(Key::ChangeColor, FINGER, stop)?;
        if self.model.gms() {
            return Ok(());
        }
        self.leds();
        self.run(LOOK, stop)?;
        let key = if self.leds().status(1) {
            Key::Black
        } else {
            Key::White
        };
        self.press(key, FINGER, stop)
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

impl Machine {
    /// Sargon 4.0's level, as its status LEDs show it after Change Level (Ronco's interface
    /// for GMS 4.0: one LED a level, the last two together).
    fn shown_level(&mut self, stop: &dyn Fn() -> bool) -> Result<Option<u8>, Halt> {
        const CODES: [u8; 9] = [1, 2, 4, 8, 16, 32, 64, 128, 129];
        self.leds();
        self.run(LOOK, stop)?;
        let leds = self.leds();
        let bits = (0..8)
            .filter(|&y| leds.status(7 - y))
            .fold(0u8, |b, y| b | 1 << y);
        Ok(CODES.iter().position(|&c| c == bits).map(|i| i as u8))
    }

    /// Presses a square, as a finger on a piece: lifted for a moment, then put back.
    fn press_square(&mut self, square: Square, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.set_square(square, false, 0.3, stop)?;
        self.set_square(square, true, 0.5, stop)
    }
}

/// The machine switched on, its game new, and at `level` (Ronco's interfaces): New Game, then
/// Change Level and the level's digit (Sargon 2.5 and 3.5, at level 1 after New Game); Options,
/// d8 and Clear, then Change Level until its LEDs show the level, and Clear (Sargon 4.0, at
/// level 0).
fn switched_on(fresh: &Machine, level: u8, stop: &dyn Fn() -> bool) -> Result<Machine, Halt> {
    let mut m = fresh.clone();
    m.run(1.0, stop)?;
    m.press(Key::NewGame, FINGER, stop)?;
    if !m.model.gms() {
        m.run(1.0, stop)?;
        if level != 1 {
            m.press(Key::ChangeLevel, FINGER, stop)?;
            m.press_bits(Key::digit(level), FINGER, stop)?;
        }
        return Ok(m);
    }
    m.press_square(Square::D8, stop)?;
    m.press(Key::White, FINGER, stop)?;
    m.run(0.5, stop)?;
    if level != 0 {
        m.press(Key::ChangeLevel, FINGER, stop)?;
        for _ in 0..9 {
            if m.shown_level(stop)? == Some(level) {
                break;
            }
            m.press(Key::ChangeLevel, FINGER, stop)?;
        }
        m.press(Key::White, FINGER, stop)?;
    }
    Ok(m)
}

/// Sargon on its ARB, playing the side to move, kept in step with the game.
#[derive(Clone, Debug)]
pub struct Sargon {
    model: Model,
    fresh: Machine,
    level: u8,
    follower: Follower<Machine>,
}

impl Sargon {
    /// The program from its set's ROMs in order (`rom::load_set`), at `level` (0 to
    /// [`Model::top_level`]).
    pub fn new(model: Model, set: &[u8], level: u8) -> Sargon {
        Sargon {
            model,
            fresh: Machine::new(model, set),
            level: level.min(model.top_level()),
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

impl Engine for Sargon {
    fn name(&self) -> &str {
        self.model.name()
    }

    /// `Level`: 0 to 6, or 8 for Sargon 4.0.
    fn set_option(&mut self, name: &str, value: &str) {
        if self.follower.set_option(name, value) {
            return;
        }
        if !name.eq_ignore_ascii_case("level") {
            return;
        }
        if let Ok(level) = value.trim().parse::<u8>()
            && level <= self.model.top_level()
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
