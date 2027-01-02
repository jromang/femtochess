//! Fidelity's chess computers on a 68000, 68020, 68030 or 68040, Dan and Kathe Spracklen's programs:
//! the Excel 68000 (1987) and its Mach II, Mach III and Mach IV upgrades, the Elite Avant
//! Garde 2265 (1989) and 2325 (1989, 1990, and Wilfried Bucke's V11 of 2001), and the Elite
//! Premiere (1992) with Richard Lang's Vancouver program. The hardware follows MAME's driver
//! (`src/mame/fidelity/eag68k.cpp`, BSD-3-Clause, copyright hap, thanks to Berger and
//! yoyo_chessboard):
//!
//! - the CPU at 12 to 72 MHz, the program's ROM at 0, RAM for the program and RAM for its hash
//!   table;
//!   the 2265 models V2, V3 and V4 have 128 KiB, 512 KiB and 1 MiB of hash RAM, respectively;
//!   the V6 has 512 KiB and the V7 and V9 have 1 MiB.
//! - an interrupt 600 times a second at level 2, a pulse of a few µs;
//! - a 74259 latch written a bit at a time: its low four bits drive a 74145 whose outputs 0 to
//!   7 select a line of the board (and of the LEDs and digits), 8 the keys, 9 the beeper;
//! - the Excel 68000: a pressure-sensory board read a file at a time, an LED on each square,
//!   four 7-segment digits, eight keys;
//! - the Elite Avant Garde: the magnet board of the Elite A/S read a rank at a time, an LED on
//!   each square and a row of eight more (the promotion's piece among them), eight digits, eleven
//!   keys, three of them read through the DSR line of an 8251 USART, and EEPROM for its
//!   settings. The V5 has a second 68000 that searches with the first, through two latches.
//!
//! The 68040 runs the V10's program on rc-m68k's integer unit: the program sets the transparent
//! translation registers (its caches) and uses neither the FPU nor the MMU's instructions. The
//! hash tables are shared by a machine's snapshots (`bus68k::Shared`): a takeback finds
//! the entries of the line taken back, as a real machine would.
//!
//! The ROMs are the user's own (`engines/retro/feagv7.zip`… on the card), never in this
//! repository.

mod dual;
mod model;
mod play;
#[cfg(all(test, feature = "m68k-jit"))]
mod tests;

pub use dual::install_v5_worker;
use model::{Chip, Hardware, Kind};
pub use model::{Key, Model};

use std::sync::Arc;

use m68k::{IackResponse, Processor, Size};
use shakmaty::{Bitboard, File, Rank, Role, Square};

pub use crate::cpu::bus68k::link::LINK_SLICE;
use crate::cpu::bus68k::{self, Bus68k, FastRam, Io68k, Pins, Shared, link};
use crate::devices::board::{Buttons, START};
use crate::devices::leds;
use crate::devices::periodic::{Periodic, Pulse};
use crate::devices::steady_leds::{Glow, SteadyLeds};
use crate::follow::Clocked;
pub use crate::follow::Halt;
use crate::rom::VerifiedSet;

/// The hash table's largest size.
const HASH: usize = 0x10_0000;

/// The addresses of a board's memories and I/O.
#[derive(Clone, Copy, Debug)]
struct Map {
    rom_end: u32,
    hash_base: u32,
    hash_len: u32,
    /// The program's 16 KB of RAM (Excel, Elite Avant Garde).
    ram_base: u32,
    ram_len: u32,
    /// 32 KB more (the 68020, 68030 and 68040 boards; the Premiere's program state).
    fast_base: u32,
    fast_len: u32,
    nvram_base: u32,
    nvram_len: u32,
    /// The battery-backed RAM's addresses: the Premiere's 32 KB bank, mirrored.
    nvram_mask: u32,
    /// The address lines: 24, 25 on the 68040's board.
    address_mask: u32,
    /// The digits and LEDs (writes), the board and keys (reads).
    io_base: u32,
    /// The 74259 latch.
    mux_base: u32,
    usart_base: u32,
    /// The V5's latches to its second CPU at `$500000`.
    v5: bool,
}

const NONE: u32 = u32::MAX;

impl Map {
    fn of(hardware: &Hardware, model: Model) -> Map {
        let mut map = Map {
            rom_end: 0x2_0000,
            hash_base: match hardware.kind {
                Kind::Eag040 => 0x28_0000,
                Kind::Premiere => 0x10_0000,
                Kind::Excel if hardware.hash_kib.is_none() => NONE,
                _ => 0x20_0000,
            },
            hash_len: hardware.hash_kib.unwrap_or_default() * 1024,
            ram_base: 0x10_4000,
            ram_len: 0x4000,
            fast_base: NONE,
            fast_len: 0,
            nvram_base: 0x60_4000,
            nvram_len: 0x4000,
            nvram_mask: 0x3fff,
            address_mask: 0xff_ffff,
            io_base: 0x30_0000,
            mux_base: 0x40_0000,
            usart_base: 0x70_0000,
            v5: model == Model::EagV5,
        };
        match hardware.kind {
            Kind::Excel => {
                map.rom_end = 0x1_0000;
                map.ram_base = 0x4_4000;
                map.nvram_base = NONE;
                map.nvram_len = 0;
                map.io_base = 0x10_0000;
                map.mux_base = 0x14_0000;
                map.usart_base = NONE;
                if matches!(hardware.chip, Chip::M68020(_)) {
                    map.fast_base = 0x40_0000;
                    map.fast_len = 0x8000;
                }
            }
            Kind::Eag if matches!(hardware.chip, Chip::M68020(_) | Chip::M68030(_)) => {
                map.fast_base = 0x80_0000;
                map.fast_len = 0x8000;
            }
            Kind::Eag => {}
            Kind::Eag040 => {
                map.ram_base = NONE;
                map.ram_len = 0;
                map.fast_base = 0x101_8000;
                map.fast_len = 0x8000;
                map.nvram_base = 0xe0_4000;
                map.address_mask = 0x1ff_ffff;
                map.io_base = 0xb0_0000;
                map.mux_base = 0xc0_0000;
                map.usart_base = 0xf0_0000;
            }
            Kind::Premiere => {
                map.ram_base = NONE;
                map.ram_len = 0;
                // Vancouver's state, in its 256 KB of RAM (the rest is `hash`).
                map.fast_base = 0x12_0000;
                map.fast_len = 0x8000;
                // 32 KB of the battery-backed RAM's 64 KB (the program's bank), twice.
                map.nvram_base = 0x60_0000;
                map.nvram_len = 0x1_0000;
                map.nvram_mask = 0x7fff;
            }
        }
        map
    }
}

/// The same two nine-bit latches in local memory and in the worker reply.
/// Each carries a byte followed by a full bit. A read clears only that bit.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Link(u32);

impl Link {
    fn full(self, shift: u32) -> bool {
        self.0 & (link::FULL << shift) != 0
    }

    /// The reader saw the old value. A simultaneous write wins and
    /// leaves the new byte waiting for the next slice.
    fn merged(self, main: &Port, sub: &Port) -> Self {
        if main.actions | sub.actions == 0 {
            return self;
        }
        let mut bits = self.0;
        for (shift, sender, receiver) in [(link::TO_SUB, main, sub), (link::TO_MAIN, sub, main)] {
            if sender.actions & link::WRITE != 0 {
                let latch = (sender.actions >> 16) & link::LATCH;
                bits = (bits & !(link::LATCH << shift)) | (latch << shift);
            } else if receiver.actions & link::READ != 0 {
                bits &= !(link::FULL << shift);
            }
        }
        Self(bits)
    }
}

/// Keep pending accesses in the same bits as the worker request. Only
/// the last byte written in the slice is visible to the other CPU.
#[derive(Clone, Copy, Debug, Default)]
struct Port {
    view: Link,
    actions: u32,
}

impl Port {
    fn write(&mut self, value: u8) {
        self.actions =
            (self.actions & (link::READ | link::RESET)) | link::WRITE | (u32::from(value) << 16);
    }

    fn read(&mut self, shift: u32) -> u8 {
        self.actions |= link::READ;
        self.view.0 &= !(link::FULL << shift);
        (self.view.0 >> shift) as u8
    }
}

/// The V5's second CPU: a 68000 with its own ROM and RAM and a 1 kHz interrupt, held until
/// acknowledged. It runs a slice of [`LINK_SLICE`] cycles on its own, and meets the
/// first through [`Link`] between slices (on the board, each CPU on its own core).
#[derive(Clone)]
struct Sub {
    wait: Option<link::Wait>,
    cpu: Processor,
    rom: Arc<[u8; 0x1_0000]>,
    ram: Box<[u8; 0x4000]>,
    /// Its interrupt at level 2, held until acknowledged.
    pins: Pins,
    port: Port,
    /// Held in reset until this cycle.
    reset_until: u64,
    /// The cycles it ran (both CPUs run at 16 MHz).
    cycles: u64,
    next_tick: u64,
}

/// The memories but the hash table.
#[derive(Clone)]
struct Memory {
    rom: Arc<[u8; 0x2_0000]>,
    /// The memories a model has: 16 KB for the program, 32 KB more, 16 KB of EEPROM (the
    /// Premiere's battery-backed bank: 32 KB).
    ram: Option<Box<[u8; 0x4000]>>,
    fast: Option<FastRam>,
    nvram: Option<Box<[u8; 0x8000]>>,
}

impl Memory {
    /// The CPU's bus: the ROM at 0; the fast RAM (where the 68020, 68030 and 68040 programs keep their
    /// stack and variables, the Premiere's state inside its hash table's addresses) and the
    /// program's RAM (the 68000's), read inline, the first of them there is; the hash table and
    /// the EEPROM; the I/O.
    fn bus<'a>(
        &'a mut self,
        pins: &'a mut Pins,
        io: &'a mut Io,
        hash: &'a mut [u8; HASH],
    ) -> Bus68k<'a> {
        let m = io.map;
        let rom = &self.rom[..m.rom_end as usize];
        let mut bus = Bus68k::new(m.address_mask, pins, io).rom(0, rom, 0);
        if let Some(fast) = &mut self.fast {
            bus = bus.ram(m.fast_base, &mut fast.bytes()[..m.fast_len as usize], 0);
        }
        if let Some(ram) = &mut self.ram {
            bus = bus.ram(m.ram_base, &mut ram[..m.ram_len as usize], 0);
        }
        #[cfg(feature = "m68k-jit")]
        if m.fast_base == NONE || m.fast_base == 0x12_0000 {
            crate::cpu::jit68k::Classic::attach(
                &mut bus,
                &self.rom,
                if m.v5 || m.rom_end == 0x1_0000 {
                    0
                } else {
                    0x3000
                },
            );
        }
        bus = bus.ram(m.hash_base, &mut hash[..m.hash_len as usize], 0);
        if let Some(nvram) = &mut self.nvram {
            let bank = (m.nvram_mask + 1) as usize;
            bus = bus.mirror(m.nvram_base, m.nvram_len, &mut nvram[..bank]);
        }
        bus
    }
}

/// The I/O.
#[derive(Clone)]
struct Io {
    kind: Kind,
    map: Map,
    /// The 74259 latch.
    select: u8,
    /// The digits' segments and the LEDs, as written a bit at a time.
    seg: u8,
    leds: u8,
    /// Keys held down: `IN.0` and `IN.1`.
    keys: [u8; 2],
    /// The magnets: occupied squares.
    occupied: Bitboard,
    /// The pressure sensors: the square pressed now.
    pressed: Buttons,
    matrix: SteadyLeds,
    /// The periodic interrupt's pulse.
    irq: bool,
    /// The cycle the slice started at, and the cycles run in it.
    base: u64,
    elapsed: u32,
    /// The V5's: its side of the link to the sub CPU.
    port: Port,
}

impl Io {
    fn now(&self) -> u64 {
        self.base + u64::from(self.elapsed)
    }

    /// The interrupt level on the CPU's pins: IPL1 from the timer, IPL0 from the V5's latch.
    fn ipl(&self) -> u8 {
        u8::from(self.irq) << 1 | u8::from(self.port.view.full(link::TO_MAIN))
    }

    /// The 74145's output: a line of the board (0 to 7), the keys (8), the beeper (9).
    fn line(&self) -> u8 {
        self.select & 0x0f
    }

    /// The display's rows lit now (one bit), its LEDs and segments: MAME's `update_display`.
    fn settle(&mut self) {
        let line = self.line();
        let rows = if line < 9 { 1u16 << line } else { 0 };
        let seg = self.seg;
        let segments = (seg & 1) << 7
            | (seg >> 1 & 1) << 6
            | (seg >> 3 & 1) << 5
            | (seg >> 2 & 1) << 4
            | (seg >> 7 & 1) << 3
            | (seg >> 5 & 1) << 2
            | (seg >> 6 & 1) << 1
            | (seg >> 4 & 1);
        let now = self.now();
        self.matrix.settle(now, rows, self.leds, segments & 0x7f);
    }

    /// The board's sensors on the selected line, a set bit for a piece: a rank of the Elite
    /// Avant Garde (file a in bit 0), a file of the Excel (rank 1 in bit 7).
    fn sensors(&self, line: u8) -> u8 {
        if self.kind == Kind::Excel {
            self.pressed.file(line).reverse_bits()
        } else {
            (self.occupied.0 >> (8 * u32::from(line))) as u8
        }
    }

    /// The board or the keys at `offset`, in bit 7, low when set.
    fn input(&self, offset: u32) -> u8 {
        let data = match self.line() {
            line @ 0..8 => self.sensors(line),
            8 => self.keys[0],
            _ => 0,
        };
        (!data << offset) & 0x80
    }

    /// The 8251's status: ready to send, and DSR set by the `IN.1` key of the selected line.
    fn usart_status(&self) -> u8 {
        let line = self.line();
        let dsr = line < 8 && self.keys[1] & (1 << line) != 0;
        0x05 | if dsr { 0x80 } else { 0 }
    }

    fn read_io(&mut self, a: u32) -> u8 {
        let m = self.map;
        if self.kind == Kind::Excel {
            if (0x10_0000..0x14_0000).contains(&a) && a & 1 != 0 {
                return self.input(a >> 1 & 7);
            }
            return 0;
        }
        if a & !0x1f == m.io_base {
            return if a & 1 != 0 {
                self.input(a >> 1 & 7)
            } else {
                0
            };
        }
        if a == m.usart_base + 3 {
            return self.usart_status();
        }
        if self.kind != Kind::Premiere && a & !0x7fff == m.mux_base && a & 1 == 0 {
            // No module in the slot.
            return 0xff;
        }
        let port = &mut self.port;
        match a {
            _ if !m.v5 => 0,
            0x50_0000 => port.read(link::TO_MAIN),
            // Bit 1: its own latch read; bit 0: the sub CPU's written.
            0x50_0002 => port.main_status(),
            _ => 0,
        }
    }

    fn write_io(&mut self, a: u32, value: u8) {
        let m = self.map;
        let bit = value & 1;
        let offset = a >> 1 & 7;
        let (digits, mux) = if self.kind == Kind::Excel {
            (a < 0x1_0000, (0x14_0000..0x18_0000).contains(&a))
        } else {
            (a & !0x1f == m.io_base, a & !0xf == m.mux_base)
        };
        if digits {
            self.settle();
            let mask = 1 << offset;
            if a & 1 == 0 {
                self.seg = self.seg & !mask | bit << offset;
            } else {
                self.leds = self.leds & !mask | bit << offset;
            }
        } else if mux && a & 1 != 0 {
            self.settle();
            self.select = self.select & !(1 << offset) | bit << offset;
        } else if a == 0x50_0000 && self.map.v5 {
            self.port.write(value);
        } else if a == 0x50_0002 && self.map.v5 {
            self.port.actions |= link::RESET;
        }
    }
}

impl Io68k for Io {
    #[cfg(feature = "m68k-jit")]
    fn display_ports(&self) -> Option<(u32, u32)> {
        (self.kind == Kind::Eag040 || (self.kind == Kind::Eag && self.map.fast_base == NONE))
            .then_some((self.map.io_base, self.map.mux_base))
    }

    #[cfg(feature = "m68k-jit")]
    fn jit_profile(&self) -> Option<&'static crate::cpu::jit68k::JitProfile> {
        Some(if self.kind == Kind::Eag040 {
            &crate::cpu::jit68k::EAG_040
        } else {
            &crate::cpu::jit68k::FAST_RAM
        })
    }

    #[cfg(feature = "m68k-jit")]
    fn link_status(&self) -> bus68k::link::LinkStatus {
        if self.map.v5 {
            bus68k::link::LinkStatus::new(0x50_0002, self.port.main_status())
        } else {
            bus68k::link::LinkStatus::ABSENT
        }
    }

    fn read(&mut self, pins: &mut Pins, a: u32, size: Size) -> u32 {
        self.elapsed = pins.elapsed;
        let mut value = 0;
        for k in 0..size.bytes() {
            value = value << 8 | u32::from(self.read_io(a.wrapping_add(k)));
        }
        // A read of the V5's latch from the second CPU drops IPL0.
        pins.ipl = self.ipl();
        value
    }

    fn write(&mut self, pins: &mut Pins, a: u32, size: Size, value: u32) {
        self.elapsed = pins.elapsed;
        let n = size.bytes();
        for k in 0..n {
            self.write_io(a.wrapping_add(k), (value >> (8 * (n - 1 - k))) as u8);
        }
        pins.ipl = self.ipl();
    }
}

/// A machine of the driver, its time counted in its CPU's cycles.
#[derive(Clone)]
pub struct Machine {
    model: Model,
    clock: u64,
    cpu: Processor,
    mem: Memory,
    pins: Pins,
    io: Io,
    hash: Shared<HASH>,
    /// The V5's second CPU, the link between them as of the last slice, and the slice.
    sub: Option<Box<Sub>>,
    link: Link,
    link_slice: u32,
    cycles: u64,
    irq: Pulse,
}

debug_by_time!(Machine);

/// How long a pressed square of the Excel reads pressed: 200 ms (MAME's sensor board delay).
const PRESSED_MS: u64 = 200;
/// An LED off for longer than this has gone off: longer than the program's scan of its lines.
const GAP_MS: u64 = 50;

impl Machine {
    /// The machine switched on, its pieces in the starting position (`image`: the CPU's
    /// memory from 0, [`Model::image`]).
    pub fn new(model: Model, set: &VerifiedSet) -> Machine {
        let image = &model.image(set.bytes())[..];
        let hardware = model.hardware();
        let clock = hardware.chip.clock();
        let map = Map::of(&hardware, model);
        let mut mem = Memory {
            rom: bus68k::rom(image, 0),
            ram: (map.ram_len > 0).then(bus68k::zeroed),
            fast: (map.fast_len > 0).then(FastRam::new),
            nvram: (map.nvram_len > 0).then(|| bus68k::filled(0xff)),
        };
        let mut pins = Pins::default();
        let mut io = Io {
            kind: hardware.kind,
            map,
            select: 0,
            seg: 0,
            leds: 0,
            keys: [0; 2],
            occupied: START,
            pressed: Buttons::default(),
            matrix: SteadyLeds::new(clock * GAP_MS / 1000),
            irq: false,
            base: 0,
            elapsed: 0,
            port: Port::default(),
        };
        let hash = Shared::new();
        let mut cpu = hardware.chip.processor();
        cpu.reset(&mut mem.bus(&mut pins, &mut io, &mut hash.lock()));
        let sub = (model == Model::EagV5).then(|| Box::new(Sub::new(image)));
        Machine {
            model,
            clock,
            cpu,
            mem,
            pins,
            io,
            hash,
            sub,
            link: Link::default(),
            link_slice: LINK_SLICE,
            cycles: 0,
            irq: Pulse::fleeting(
                Periodic::new(clock, 600),
                clock * hardware.pulse_ns() / 1_000_000_000,
            ),
        }
    }

    pub fn model(&self) -> Model {
        self.model
    }

    fn run_slices(
        &mut self,
        seconds: f64,
        stop: &dyn Fn() -> bool,
        worker: Option<&dual::Exchange>,
    ) -> Result<(), Halt> {
        let clock = self.clock;
        let end = self.cycles + (seconds * clock as f64) as u64;
        let shared = self.hash.clone();
        let mut hash = shared.lock();
        // A V5 slice lasts just 64 clocks. Keep both memory maps borrowed
        // through all the rendezvous in this run.
        let mut bus = self.mem.bus(&mut self.pins, &mut self.io, &mut hash);
        let mut cpu = bus68k::Slices::new(&mut self.cpu, &bus);
        let mut other = self.sub.as_deref_mut().map(Sub::runner);
        let mut cursor = dual::Cursor::default();
        let limit = if other.is_some() || worker.is_some() {
            u64::from(self.link_slice)
        } else {
            u64::MAX
        };
        let mut io = bus.device::<Io>();
        while self.cycles < end {
            let now = self.cycles;
            if let Some(level) = self.irq.update(now) {
                io.irq = level;
            }
            io.pressed.advance(now);
            let deadline = end.min(self.irq.at()).min(io.pressed.next_event());
            // Timer and keyboard deadlines stay fixed across latch changes.
            // Recompute only IPL and the remaining clocks at each handoff.
            loop {
                let now = self.cycles;
                let slice = (deadline - now).min(limit).max(1) as u32;
                io.base = now;
                bus.pins.ipl = io.ipl();
                let used = if let Some(w) = worker {
                    cursor.start(w, slice);
                    #[cfg(feature = "m68k-jit")]
                    let chain = if self.link_slice == LINK_SLICE && bus.pins.ipl == 0 {
                        cursor.run_primary(w, &mut cpu, &mut bus, self.link, deadline - now)
                    } else {
                        None
                    };
                    #[cfg(not(feature = "m68k-jit"))]
                    let chain: Option<(u32, u32)> = None;
                    if let Some((through, last)) = chain {
                        self.cycles += u64::from(through);
                        last
                    } else {
                        cpu.run(&mut bus, slice)
                    }
                } else {
                    cpu.run(&mut bus, slice)
                };
                io = bus.device::<Io>();
                let port = &mut io.port;
                self.cycles += u64::from(used);
                let halted = cpu.halted();
                let stopped = !halted && stop();
                if let Some(w) = worker {
                    // An instruction may overshoot its slice. Only promise a
                    // full next slice after measuring the actual end and
                    // checking all input, IRQ and cancellation boundaries.
                    let drain = self.cycles >= end || halted || stopped;
                    let next = !drain
                        && self.link_slice == LINK_SLICE
                        && deadline.saturating_sub(self.cycles) >= u64::from(LINK_SLICE);
                    self.link = cursor.finish(w, used, port, drain, next);
                    *port = Port {
                        view: self.link,
                        ..Port::default()
                    };
                } else if let Some(sub) = &mut other {
                    // The second CPU's slice, on its own; then the two meet.
                    sub.run_to(self.cycles);
                    if port.actions & link::RESET != 0 {
                        // A 555 holds its reset 52 ms.
                        *sub.reset_until = self.cycles + clock * 52 / 1000;
                    }
                    let other_port = sub.port();
                    self.link = self.link.merged(port, other_port);
                    *port = Port {
                        view: self.link,
                        ..Port::default()
                    };
                    *other_port = *port;
                }
                if halted {
                    return Err(Halt::Crashed);
                }
                if stopped {
                    return Err(Halt::Stopped);
                }
                if self.cycles >= deadline {
                    break;
                }
            }
        }
        Ok(())
    }

    /// The cycles the V5's two CPUs run on their own between two meetings ([`LINK_SLICE`]
    /// unless changed here).
    pub fn set_link_slice(&mut self, cycles: u32) {
        self.link_slice = cycles.max(1);
    }

    /// Presses a key for two thirds of `seconds`, then lets it go for the rest.
    pub fn press(&mut self, key: Key, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let Some((port, bit)) = key.port_bit(self.io.kind) else {
            return self.run(seconds, stop);
        };
        crate::player::key(self, bit, |m| &mut m.io.keys[port], seconds, stop)
    }

    /// Lifts the piece on `square` (or puts one there), then waits `seconds` (the Elite Avant
    /// Garde's magnets).
    pub fn set_square(
        &mut self,
        square: Square,
        occupied: bool,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        self.io.occupied.set(square, occupied);
        self.run(seconds, stop)
    }

    /// Presses a piece down on `square` (the Excel's sensors), then waits for the rest of
    /// `seconds`.
    pub fn press_square(
        &mut self,
        square: Square,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        if self.io.kind == Kind::Excel {
            let delay = self.clock * PRESSED_MS / 1000;
            self.io.pressed.press(square, self.cycles, delay);
            return self.run(seconds, stop);
        }
        // A magnet's sensor forced the other way for a moment.
        let occupied = self.io.occupied.contains(square);
        crate::player::press(self, seconds, stop, |m, down| {
            m.io.occupied.set(square, occupied ^ down);
        })
    }

    /// The LEDs and digits since the last look.
    pub fn leds(&mut self) -> Leds {
        self.io.base = self.cycles;
        self.io.elapsed = 0;
        self.io.settle();
        Leds {
            kind: self.io.kind,
            look: self.io.matrix.look(self.cycles),
            digits: self.io.matrix.digits,
        }
    }
}

impl Sub {
    fn new(image: &[u8]) -> Sub {
        let rom = bus68k::rom(image.get(0x2_0000..).unwrap_or(&[]), 0);
        let mut sub = Sub {
            wait: link::Wait::decode(&rom[..]),
            cpu: Processor::new(m68k::Model::M68000),
            rom,
            ram: bus68k::zeroed(),
            pins: Pins::default(),
            port: Port::default(),
            reset_until: 0,
            cycles: 0,
            next_tick: 0x4000,
        };
        sub.reset();
        sub
    }

    /// Its bus: the ROM at 0, the RAM at `$44000`, the latches.
    fn bus<'a>(
        rom: &'a Arc<[u8; 0x1_0000]>,
        ram: &'a mut [u8; 0x4000],
        pins: &'a mut Pins,
        port: &'a mut Port,
    ) -> Bus68k<'a> {
        let bus =
            Bus68k::new(0xff_ffff, pins, port)
                .rom(0, &rom[..], 0)
                .ram(0x4_4000, &mut ram[..], 0);
        #[cfg(feature = "m68k-jit")]
        let bus = {
            let mut bus = bus;
            crate::cpu::jit68k::Classic::attach(&mut bus, rom, 0);
            bus
        };
        bus
    }

    fn reset(&mut self) {
        let bus = &mut Sub::bus(&self.rom, &mut self.ram, &mut self.pins, &mut self.port);
        self.cpu.reset(bus);
    }

    fn runner(&mut self) -> SubRun<'_> {
        let bus = Sub::bus(&self.rom, &mut self.ram, &mut self.pins, &mut self.port);
        SubRun {
            wait: self.wait,
            cpu: bus68k::Slices::new(&mut self.cpu, &bus),
            bus,
            cycles: &mut self.cycles,
            next_tick: &mut self.next_tick,
            reset_until: &mut self.reset_until,
        }
    }
}

struct SubRun<'a> {
    wait: Option<link::Wait>,
    bus: Bus68k<'a>,
    cpu: bus68k::Slices<'a>,
    cycles: &'a mut u64,
    next_tick: &'a mut u64,
    reset_until: &'a mut u64,
}

impl SubRun<'_> {
    fn port(&mut self) -> &mut Port {
        self.bus.device()
    }

    /// Runs the CPU up to `cycles`, on its own: what it does to the link stays in its port.
    fn run_to(&mut self, cycles: u64) {
        while *self.cycles < cycles {
            if *self.cycles < *self.reset_until {
                *self.cycles = (*self.reset_until).min(cycles);
                if *self.cycles == *self.reset_until {
                    self.cpu.reset(&mut self.bus);
                }
                continue;
            }
            if *self.cycles >= *self.next_tick {
                // Its timer ran through its reset too.
                self.bus.pins.ipl = 2;
                while *self.next_tick <= *self.cycles {
                    *self.next_tick += 0x4000;
                }
            }
            let slice = (cycles.min(*self.next_tick) - *self.cycles).max(1) as u32;
            *self.cycles += u64::from(self.cpu.run(&mut self.bus, slice));
        }
    }
}

/// The V5's second CPU's I/O: its side of the latches.
impl Port {
    fn main_status(&self) -> u8 {
        let waits = self.view.full(link::TO_SUB) || self.actions & link::WRITE != 0;
        u8::from(!waits) << 1 | u8::from(self.view.full(link::TO_MAIN))
    }
    fn status(&self) -> u8 {
        let waits = self.view.full(link::TO_MAIN) || self.actions & link::WRITE != 0;
        u8::from(!waits) << 1 | u8::from(self.view.full(link::TO_SUB))
    }
}
impl Io68k for Port {
    #[cfg(feature = "m68k-jit")]
    fn link_status(&self) -> bus68k::link::LinkStatus {
        bus68k::link::LinkStatus::new(0x14_0000, self.status())
    }
    fn read(&mut self, _pins: &mut Pins, a: u32, size: Size) -> u32 {
        let mut value = 0;
        for k in 0..size.bytes() {
            let byte = match a + k {
                // Bit 1: its own latch read; bit 0: the main CPU's written.
                0x14_0000 => self.status(),
                0x14_0001 => Port::read(self, link::TO_SUB),
                _ => 0,
            };
            value = value << 8 | u32::from(byte);
        }
        value
    }

    fn write(&mut self, _pins: &mut Pins, a: u32, size: Size, value: u32) {
        let n = size.bytes();
        for k in 0..n {
            if (a + k) < 0x1_0000 && (a + k) & 1 != 0 {
                Port::write(self, (value >> (8 * (n - 1 - k))) as u8);
            }
        }
    }

    fn iack(&mut self, pins: &mut Pins, _level: u8) -> IackResponse {
        pins.ipl = 0;
        IackResponse::Autovector
    }
}

/// The LEDs and digits over a look.
#[derive(Clone, Debug)]
pub struct Leds {
    kind: Kind,
    look: Glow,
    /// The segments each line showed last.
    digits: [u8; 16],
}

impl Leds {
    /// The share of the look the LED of `line` and `bit` (of the LED byte) was on.
    pub(crate) fn duty(&self, line: usize, bit: usize) -> f32 {
        self.look.duty(line, bit)
    }

    /// The LED of `line` and `bit` was on all through the look.
    pub(crate) fn steady(&self, line: usize, bit: usize) -> bool {
        self.look.steady(line, bit)
    }

    /// The square of `line` and `bit`: the Excel's lines are its files, rank 1 the LED byte's
    /// bit 0; the Elite Avant Garde's are its ranks, file a bit 7.
    fn square(&self, line: usize, bit: usize) -> Square {
        let (file, rank) = if self.kind == Kind::Excel {
            (line, bit)
        } else {
            (7 - bit, line)
        };
        Square::from_coords(File::new(file as u32), Rank::new(rank as u32))
    }

    /// The squares lit all through the look.
    pub fn squares(&self) -> Bitboard {
        leds::squares(|file, rank| {
            if self.kind == Kind::Excel {
                self.steady(file, rank)
            } else {
                self.steady(rank, 7 - file)
            }
        })
    }

    /// The piece the Elite Avant Garde's row of LEDs beside the board shows (the piece moved,
    /// a promotion's).
    pub(crate) fn piece(&self) -> Option<Role> {
        [
            (3, Role::Queen),
            (4, Role::Rook),
            (5, Role::Bishop),
            (6, Role::Knight),
            (7, Role::Pawn),
            (2, Role::King),
        ]
        .into_iter()
        .find(|&(bit, _)| self.steady(8, bit))
        .map(|(_, role)| role)
    }

    /// The segments of digit `line` (bit 0 the top segment).
    pub(crate) fn digit(&self, line: usize) -> u8 {
        self.digits[line & 15]
    }

    /// The displays' digits, left to right: the Excel's one, the Elite Avant Garde's two.
    pub fn panels(&self) -> Vec<[u8; 4]> {
        let d = |lines: [usize; 4]| lines.map(|line| self.digit(line));
        if self.kind == Kind::Excel {
            vec![d([6, 4, 2, 0])]
        } else {
            vec![d([1, 0, 2, 3]), d([6, 5, 7, 8])]
        }
    }

    /// The digits announce a mate found or a draw, and wait for Clear (Ronco's interfaces):
    /// `?M?x` (a mate in x), `dr?3` (a threefold repetition), `dr50` (the fifty-move rule).
    /// The Premiere's ` MAt` is not one: its move mates, and shows on the board.
    fn announcement(&self) -> bool {
        let d = |line: usize| self.digit(line);
        let panel = |a: usize, b: usize, c: usize, e: usize| {
            (d(b) == 0x37 && d(e) != 0 && !(d(c) == 0x77 && d(e) == 0x78))
                || (d(a) == 0x5e && d(b) == 0x50 && d(e) == 0x4f)
                || (d(a) == 0x5e && d(b) == 0x50 && d(c) == 0x6d && d(e) == 0x3f)
        };
        if self.kind == Kind::Excel {
            // Left to right: lines 6, 4, 2, 0.
            panel(6, 4, 2, 0)
        } else {
            // Two panels: lines 1, 0, 2, 3 and 6, 5, 7, 8.
            panel(1, 0, 2, 3) || panel(6, 5, 7, 8)
        }
    }
}
