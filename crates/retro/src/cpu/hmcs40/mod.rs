//! Hitachi HMCS44 through HMCS47. The 44 and 45 have an 11-bit PC and
//! 160 RAM nibbles. The 46 and 47 have a 12-bit PC, a bank latch on R70
//! and 256 independent nibbles. The 45 and 47 expose extra I/O pins.
//! Follows MAME's `src/devices/cpu/hmcs40/` (BSD-3-Clause, copyright hap).
//!
//! - [`Cpu`]: the 4-bit accumulator A and register B, the RAM pointers X and Y with their
//!   spares SPX and SPY, the status flip-flop S that the conditional jumps test, the carry, the
//!   four-level return stack, the program counter whose low six bits count as a shift
//!   register (as on the TI TMS1000), and RAM on the 44/45 (`$00`–`$7F`, `$80`–`$8F`
//!   mirrored to `$BF`, `$C0`–`$CF` mirrored to `$FF`). A clone is a snapshot.
//! - The ROM: 2048 or 4096 words of 10 bits that the program runs, then the pattern data the P
//!   instruction reads (4096 words in all, as MAME loads them: little-endian 16-bit words).
//! - LPU loads the upper bits of the PC for the jump after the next instruction (a BR or CAL),
//!   and holds interrupts off for that instruction, as CAL does for the next.
//! - The timer/counter: a 6-bit prescaler clocked every cycle carries into the 4-bit counter
//!   (in timer mode; in counter mode INT1's rising edges count), whose overflow requests the
//!   timer interrupt if its mask TF is clear (and sets TF). INT0 and INT1 request the external
//!   interrupt on their rising edges if their masks are clear. With I/E set, a request is taken
//!   before an instruction (the external one first): the PC pushed, I/E cleared, a jump to
//!   `$3F` (timer) or `$7F` (external), one cycle more.
//! - The R ports and the 16 D lines reach the [`Bus`];
//!   a read gives the pins ANDed with the latch on CMOS parts (ORed on PMOS ones), as MAME
//!   reads them. The HLT input stops the clock.
//!
//! Time is counted in instruction cycles, a quarter of the oscillator's frequency: every
//! instruction takes one, P two. [`Cpu::step`] runs one instruction (after an interrupt's
//! entry, if one is due) and returns its cycles.

use super::Halt;
use std::sync::Arc;

mod exec;

/// Program and pattern words visible to the CPU, excluding factory test banks.
pub const ROM_WORDS: usize = 0x1000;

/// The successor of each value of the PC's low six bits, a shift register (MAME's
/// `increment_pc`).
const NEXT_LOW: [u8; 64] = next_low();

const fn next_low() -> [u8; 64] {
    let mut table = [0u8; 64];
    let mut low = 0;
    while low < 64 {
        let mut feedback = ((low << 1) & 0x20 == low & 0x20) as u8;
        if low == 0x1f {
            feedback = 1;
        } else if low == 0x3f {
            feedback = 0;
        }
        table[low] = ((low << 1) as u8 | feedback) & 0x3f;
        low += 1;
    }
    table
}

/// The CMOS and PMOS parts: their I/O lines' polarity.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    /// HD38800, HD38805: a pin reads its latch ORed with what drives it; reset sets the
    /// outputs to 0.
    Pmos,
    /// HD44801, HD44808: a pin reads its latch ANDed with what drives it; reset sets the
    /// outputs to 1.
    Cmos,
    /// HMCS45, extended ports.
    Hd44820,
    /// HMCS46, extended memory.
    Hd44840,
    /// HMCS47, extended ports and memory.
    Hd44868,
}

impl Part {
    fn banked(self) -> bool {
        matches!(self, Self::Hd44840 | Self::Hd44868)
    }
    fn pc_mask(self) -> u16 {
        if self.banked() { 0xfff } else { 0x7ff }
    }
    fn extended_ports(self) -> bool {
        matches!(self, Self::Hd44820 | Self::Hd44868)
    }
    fn writable(self, port: usize) -> bool {
        match port {
            6 => self.extended_ports(),
            7 => self.banked(),
            _ => true,
        }
    }

    /// The upper half of the 44/45 RAM has two mirrored rows.
    fn ram_index(self, address: u8) -> usize {
        usize::from(if !self.banked() && address >= 0x80 {
            address & !0x30
        } else {
            address
        })
    }
}

/// The chip's surroundings: the R ports and the D lines. Pins nothing drives read 1 (what a
/// CMOS part expects); a PMOS part's machine returns 0 for them.
pub trait Bus {
    /// The pins of R port `port` (0 to 3 or 5), 4 bits.
    fn read_r(&mut self, _port: u8) -> u8 {
        0xf
    }

    /// R latch written, including internal registers.
    fn write_r(&mut self, _port: u8, _value: u8) {}

    /// Optional wiring of the two interrupt inputs to a scanned key matrix.
    fn interrupt_pins(&self) -> Option<u8> {
        None
    }

    /// The D pins, D0 in bit 0.
    fn read_d(&mut self) -> u16 {
        0xffff
    }

    /// The D latches, after one of them changed.
    fn write_d(&mut self, _value: u16) {}
}

/// An HMCS40 part: its registers, RAM, ROM, timer and interrupt logic. A clone is a snapshot.
#[derive(Clone)]
pub struct Cpu {
    rom: Arc<[u16; ROM_WORDS]>,
    ram: [u8; 256],
    /// All ones on CMOS parts, 0 on PMOS ones.
    polarity: u16,
    part: Part,
    pc: u16,
    stack: [u16; 4],
    a: u8,
    b: u8,
    x: u8,
    spx: u8,
    y: u8,
    spy: u8,
    s: bool,
    c: u8,
    /// The upper PC bits LPU loaded.
    pc_upper: u8,
    /// Bit 0: the last instruction was an LPU taken; bit 1: the one before.
    lpu: u8,
    /// No interrupt before the next instruction (after CAL and LPU).
    block_int: bool,
    tc: u8,
    prescaler: u8,
    /// Counter mode (INT1's edges) rather than timer mode.
    cf: bool,
    ie: bool,
    /// An external interrupt is pending (I/RI), and from which line.
    iri: bool,
    eint_line: u8,
    /// A timer interrupt is pending (I/RT).
    irt: bool,
    /// The external interrupts' masks IF0 and IF1, the timer's TF.
    if_mask: [bool; 2],
    tf: bool,
    int: [bool; 2],
    halt: bool,
    r: [u8; 8],
    d: u16,
}

impl std::fmt::Debug for Cpu {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Cpu")
            .field("pc", &self.pc)
            .field("a", &self.a)
            .field("b", &self.b)
            .field("x", &self.x)
            .field("y", &self.y)
            .field("s", &self.s)
            .field("c", &self.c)
            .field("stack", &self.stack)
            .finish_non_exhaustive()
    }
}

/// The ROM image of a program as MAME loads it: little-endian 16-bit words.
pub fn rom_image(bytes: &[u8]) -> Arc<[u16; ROM_WORDS]> {
    let mut words = vec![0; ROM_WORDS];
    for (word, pair) in words.iter_mut().zip(bytes.chunks(2)) {
        *word = u16::from(pair[0]) | u16::from(pair.get(1).copied().unwrap_or(0)) << 8;
    }
    let words: Arc<[u16]> = Arc::from(words);
    Arc::<[u16; ROM_WORDS]>::try_from(words)
        .unwrap_or_else(|_| unreachable!("the image has ROM_WORDS words"))
}

impl Cpu {
    /// The chip switched on with its ROM: registers cleared (S set), RAM cleared, then reset.
    pub fn new<B: Bus>(part: Part, rom: Arc<[u16; ROM_WORDS]>, bus: &mut B) -> Cpu {
        let mut cpu = Cpu {
            rom,
            ram: [0; 256],
            part,
            polarity: if part == Part::Pmos { 0 } else { 0xffff },
            pc: 0,
            stack: [0; 4],
            a: 0,
            b: 0,
            x: 0,
            spx: 0,
            y: 0,
            spy: 0,
            s: true,
            c: 0,
            pc_upper: 0,
            lpu: 0,
            block_int: false,
            tc: 0,
            prescaler: 0,
            cf: false,
            ie: false,
            iri: false,
            eint_line: 0,
            irt: false,
            if_mask: [false; 2],
            tf: false,
            int: [false; 2],
            halt: false,
            r: [0; 8],
            d: 0,
        };
        cpu.reset(bus);
        cpu
    }

    /// The RESET pin: the PC at its last address (`$7FF` or `$FFF`), the interrupts disabled and masked,
    /// timer mode, the I/O latches set to their idle level (all ones on CMOS parts) and the
    /// bus told. The registers and RAM stay.
    pub fn reset<B: Bus>(&mut self, bus: &mut B) {
        self.pc = self.part.pc_mask();
        self.lpu = 0;
        self.block_int = false;
        self.cf = false;
        self.ie = false;
        self.iri = false;
        self.irt = false;
        self.if_mask = [true; 2];
        self.tf = true;
        self.d = self.polarity;
        bus.write_d(self.d);
        let level = self.polarity as u8 & 0xf;
        for port in 0..8u8 {
            self.r[usize::from(port)] = level;
            if self.part.writable(port as usize) {
                bus.write_r(port, level);
            }
        }
    }

    /// The HLT input: while it is active the clock stops (a step lets a cycle go by).
    pub fn set_halt(&mut self, halted: bool) {
        self.halt = halted;
    }

    /// An INT0 (0) or INT1 (1) input's level: its rising edge requests the external interrupt
    /// if the line's mask is clear (and sets it), and counts in counter mode (INT1).
    pub fn set_int(&mut self, line: usize, level: bool) {
        let line = line & 1;
        if level && !self.int[line] {
            if !self.if_mask[line] {
                self.eint_line = line as u8;
                self.iri = true;
                self.if_mask[line] = true;
            }
            if self.cf && line == 1 {
                self.clock_timer();
            }
        }
        self.int[line] = level;
    }

    pub fn pc(&self) -> u16 {
        self.pc
    }

    pub fn a(&self) -> u8 {
        self.a
    }

    pub fn b(&self) -> u8 {
        self.b
    }

    pub fn x(&self) -> u8 {
        self.x
    }

    pub fn y(&self) -> u8 {
        self.y
    }

    pub fn s(&self) -> bool {
        self.s
    }

    pub fn carry(&self) -> bool {
        self.c != 0
    }

    /// The timer/counter.
    pub fn tc(&self) -> u8 {
        self.tc
    }

    /// The RAM's nibble at `address` (with its mirrors).
    pub fn ram(&self, address: u8) -> u8 {
        self.ram[self.part.ram_index(address)]
    }

    pub fn set_ram(&mut self, address: u8, value: u8) {
        self.ram[self.part.ram_index(address)] = value & 0xf;
    }

    /// R port `port`'s latch.
    pub fn r_latch(&self, port: usize) -> u8 {
        self.r[port & 7]
    }

    /// The D latches.
    pub fn d_latch(&self) -> u16 {
        self.d
    }

    /// Runs one instruction, after an interrupt's entry if one is due, and returns the cycles
    /// it took. Always inlined: in the machine's loop, the step saves and restores no host
    /// registers; each call site is a copy of the core, so a machine calls it from its loop
    /// only.
    #[inline(always)]
    pub fn step<B: Bus>(&mut self, bus: &mut B) -> u32 {
        if self.halt {
            return 1;
        }
        if let Some(pins) = bus.interrupt_pins() {
            self.set_int(0, pins & 1 != 0);
            self.set_int(1, pins & 2 != 0);
        }
        // LPU's upper bits take effect after the instruction that follows it.
        if self.lpu & 2 != 0 {
            self.pc = ((u16::from(self.pc_upper) << 6) | (self.pc & 0x3f)) & self.part.pc_mask();
        }
        self.lpu = (self.lpu << 1) & 2;
        let mut cycles = 1;
        if self.ie && (self.iri || self.irt) && !self.block_int {
            self.take_interrupt();
            cycles += 1;
        }
        self.block_int = false;
        let op = self.rom[usize::from(self.pc) & (ROM_WORDS - 1)] & 0x3ff;
        self.pc = (self.pc & !0x3f) | u16::from(NEXT_LOW[usize::from(self.pc & 0x3f)]);
        self.cycle();
        if self.execute(bus, op) {
            cycles += 1;
        }
        cycles
    }

    /// One cycle of the prescaler: its overflow clocks the timer in timer mode.
    #[inline(always)]
    fn cycle(&mut self) {
        self.prescaler = (self.prescaler + 1) & 0x3f;
        if self.prescaler == 0 && !self.cf {
            self.clock_timer();
        }
    }

    fn clock_timer(&mut self) {
        self.tc = (self.tc + 1) & 0xf;
        if self.tc == 0 && !self.tf {
            self.irt = true;
            self.tf = true;
        }
    }

    #[cold]
    fn take_interrupt(&mut self) {
        self.push();
        self.ie = false;
        if self.iri {
            self.iri = false;
            self.pc = 0x7f;
        } else {
            self.irt = false;
            self.pc = 0x3f;
        }
        self.cycle();
    }

    fn push(&mut self) {
        self.stack = [self.pc, self.stack[0], self.stack[1], self.stack[2]];
    }

    fn pop(&mut self) {
        self.pc = self.stack[0] & self.part.pc_mask();
        self.stack = [self.stack[1], self.stack[2], self.stack[3], self.stack[3]];
    }

    #[inline(always)]
    fn address(&self) -> u8 {
        self.x << 4 | self.y
    }

    #[inline(always)]
impl<B: Bus> super::Cpu<B> for Cpu {
    #[inline(always)]
    fn step(&mut self, bus: &mut B) -> Result<u32, Halt> {
        Ok(Cpu::step(self, bus))
    }
}

    fn ram_r(&self) -> u8 {
        self.ram[self.part.ram_index(self.address())]
    }

    #[inline(always)]
    fn ram_w(&mut self, value: u8) {
        self.ram[self.part.ram_index(self.address())] = value & 0xf;
    }

    fn read_r<B: Bus>(&mut self, bus: &mut B, port: usize) -> u8 {
        let port = port & 7;
        let pins = if port < 4 || (port < 6 && self.part.extended_ports()) {
            bus.read_r(port as u8)
        } else {
            self.polarity as u8
        };
        if self.polarity != 0 {
            pins & self.r[port] & 0xf
        } else {
            (pins | self.r[port]) & 0xf
        }
    }

    fn write_r<B: Bus>(&mut self, bus: &mut B, port: usize, value: u8) {
        let port = port & 7;
        if self.part.writable(port) {
            self.r[port] = value & 0xf;
            bus.write_r(port as u8, value & 0xf);
        }
    }

    fn read_d<B: Bus>(&mut self, bus: &mut B, line: u8) -> bool {
        let pins = bus.read_d();
        let level = if self.polarity != 0 {
            pins & self.d
        } else {
            pins | self.d
        };
        level >> (line & 15) & 1 != 0
    }

    fn write_d<B: Bus>(&mut self, bus: &mut B, line: u8, level: bool) {
        let mask = 1 << (line & 15);
        self.d = if level { self.d | mask } else { self.d & !mask };
        bus.write_d(self.d);
    }
}

#[cfg(test)]
mod tests;
