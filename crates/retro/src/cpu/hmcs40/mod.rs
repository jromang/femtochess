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

use std::sync::Arc;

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

/// The 4-bit immediate of most instructions: the opcode's low bits reversed.
#[inline(always)]
fn immediate(op: u16) -> u8 {
    let op = op as u8;
    (op & 1) << 3 | (op & 2) << 1 | (op >> 1) & 2 | (op >> 3) & 1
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
    fn ram_r(&self) -> u8 {
        self.ram[self.part.ram_index(self.address())]
    }

    #[inline(always)]
    fn ram_w(&mut self, value: u8) {
        self.ram[self.part.ram_index(self.address())] = value & 0xf;
    }

    /// XSP's exchanges, as bits 0 (X with SPX) and 1 (Y with SPY) of `op` ask.
    #[inline(always)]
    fn exchange(&mut self, op: u16) {
        if op & 1 != 0 {
            std::mem::swap(&mut self.x, &mut self.spx);
        }
        if op & 2 != 0 {
            std::mem::swap(&mut self.y, &mut self.spy);
        }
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

    /// Runs `op`: whether it took a cycle more (P).
    #[inline(always)]
    #[expect(clippy::too_many_lines, reason = "one arm for each group of opcodes")]
    fn execute<B: Bus>(&mut self, bus: &mut B, op: u16) -> bool {
        let i = immediate(op);
        match op {
            // XSP (NOP when it exchanges nothing)
            0x000..=0x003 => self.exchange(op),
            // SEM n
            0x004..=0x007 => {
                let m = self.ram_r() | 1 << (op & 3);
                self.ram_w(m);
            }
            // LAM
            0x008..=0x00b => {
                self.a = self.ram_r();
                self.exchange(op);
            }
            // LMIIY i
            0x010..=0x01f => {
                self.ram_w(i);
                self.increment_y();
            }
            // LBM
            0x020..=0x023 => {
                self.b = self.ram_r();
                self.exchange(op);
            }
            // BLEM
            0x024 => self.s = self.b <= self.ram_r(),
            // AMC
            0x030 => {
                let sum = self.a + self.ram_r() + self.c;
                self.c = sum >> 4 & 1;
                self.s = self.c != 0;
                self.a = sum & 0xf;
            }
            // AM
            0x034 => {
                let sum = self.a + self.ram_r();
                self.s = sum & 0x10 != 0;
                self.a = sum & 0xf;
            }
            // LTA
            0x03c => {
                self.tc = self.a;
                self.prescaler = 0;
            }
            // LXA
            0x040 => self.x = self.a,
            // DAS
            0x045 => {
                if self.c == 0 || self.a > 9 {
                    self.a = (self.a + 10) & 0xf;
                    self.c = 0;
                }
            }
            // DAA
            0x046 => {
                if self.c != 0 || self.a > 9 {
                    self.a = (self.a + 6) & 0xf;
                    self.c = 1;
                }
            }
            // REC
            0x04c => self.c = 0,
            // SEC
            0x04f => self.c = 1,
            // LYA
            0x050 => self.y = self.a,
            // IY
            0x054 => self.increment_y(),
            // AYY
            0x058 => {
                let sum = self.y + self.a;
                self.s = sum & 0x10 != 0;
                self.y = sum & 0xf;
            }
            // LBA
            0x060 => self.b = self.a,
            // IB
            0x064 => {
                self.b = (self.b + 1) & 0xf;
                self.s = self.b != 0;
            }
            // LAI i
            0x070..=0x07f => self.a = i,
            // AI i
            0x080..=0x08f => {
                let sum = self.a + i;
                self.s = sum & 0x10 != 0;
                self.a = sum & 0xf;
            }
            // SED
            0x090 => self.write_d(bus, self.y, true),
            // TD
            0x094 => self.s = self.read_d(bus, self.y),
            // SEIF1, SECF, SEIF0, SEIE, SETF
            0x0a0 => self.if_mask[1] = true,
            0x0a1 => self.cf = true,
            0x0a2 => self.if_mask[0] = true,
            0x0a4 => self.ie = true,
            0x0a5 => self.tf = true,
            // LAR p
            0x0c0..=0x0c7 => self.a = self.read_r(bus, usize::from(op & 7)),
            // SEDD n
            0x0d0..=0x0d3 => self.write_d(bus, (op & 3) as u8, true),
            // LBR p
            0x0e0..=0x0e7 => self.b = self.read_r(bus, usize::from(op & 7)),
            // XAMR m: the memory registers, in the last file
            0x0f0..=0x0ff => {
                let at = self.part.ram_index(0xf0 | (op & 0xf) as u8);
                std::mem::swap(&mut self.a, &mut self.ram[at]);
            }
            // LMAIY
            0x110 | 0x111 => {
                self.ram_w(self.a);
                self.increment_y();
                self.exchange(op);
            }
            // LMADY
            0x114 | 0x115 => {
                self.ram_w(self.a);
                self.decrement_y();
                self.exchange(op);
            }
            // LAY
            0x118 => self.a = self.y,
            // OR
            0x120 => self.a |= self.b,
            // ANEM
            0x124 => self.s = self.a != self.ram_r(),
            // LXI i, LYI i, LBI i
            0x140..=0x14f => self.x = i,
            0x150..=0x15f => self.y = i,
            0x160..=0x16f => self.b = i,
            // LTI i
            0x170..=0x17f => {
                self.tc = i;
                self.prescaler = 0;
            }
            // TIF1, TI1, TIF0, TI0, TTF
            0x1a0 => self.s = self.if_mask[1],
            0x1a1 => self.s = self.int[1],
            0x1a2 => self.s = self.if_mask[0],
            0x1a3 => self.s = self.int[0],
            0x1a5 => self.s = self.tf,
            // BR a
            0x1c0..=0x1ff => {
                if self.s {
                    self.pc = (self.pc & !0x3f) | (op & 0x3f);
                } else {
                    self.s = true;
                }
            }
            // TM n
            0x200..=0x203 => self.s = self.ram_r() >> (op & 3) & 1 != 0,
            // REM n
            0x204..=0x207 => {
                let m = self.ram_r() & !(1 << (op & 3));
                self.ram_w(m);
            }
            // XMA
            0x208..=0x20b => {
                let m = self.ram_r();
                self.ram_w(self.a);
                self.a = m;
                self.exchange(op);
            }
            // MNEI i
            0x210..=0x21f => self.s = i != self.ram_r(),
            // XMB
            0x220..=0x223 => {
                let m = self.ram_r();
                self.ram_w(self.b);
                self.b = m;
                self.exchange(op);
            }
            // ROTR
            0x224 => {
                let c = self.a & 1;
                self.a = self.a >> 1 | self.c << 3;
                self.c = c;
            }
            // ROTL
            0x225 => {
                let a = self.a << 1 | self.c;
                self.c = a >> 4 & 1;
                self.a = a & 0xf;
            }
            // SMC
            0x230 => {
                let diff = self.ram_r().wrapping_sub(self.a).wrapping_sub(self.c ^ 1);
                self.c = !diff >> 4 & 1;
                self.s = self.c != 0;
                self.a = diff & 0xf;
            }
            // ALEM
            0x234 => self.s = self.a <= self.ram_r(),
            // LAT
            0x23c => self.a = self.tc,
            // LASPX
            0x240 => self.a = self.spx,
            // NEGA
            0x244 => self.a = self.a.wrapping_neg() & 0xf,
            // TC
            0x24f => self.s = self.c != 0,
            // LASPY
            0x250 => self.a = self.spy,
            // DY
            0x254 => self.decrement_y(),
            // SYY
            0x258 => {
                let diff = self.y.wrapping_sub(self.a);
                self.s = !diff & 0x10 != 0;
                self.y = diff & 0xf;
            }
            // LAB
            0x260 => self.a = self.b,
            // DB
            0x267 => {
                self.b = self.b.wrapping_sub(1) & 0xf;
                self.s = self.b != 0xf;
            }
            // ALEI i
            0x270..=0x27f => self.s = self.a <= i,
            // YNEI i
            0x280..=0x28f => self.s = self.y != i,
            // RED
            0x290 => self.write_d(bus, self.y, false),
            // REIF1, RECF, REIF0, REIE, RETF
            0x2a0 => self.if_mask[1] = false,
            0x2a1 => self.cf = false,
            0x2a2 => self.if_mask[0] = false,
            0x2a4 => self.ie = false,
            0x2a5 => self.tf = false,
            // LRA p
            0x2c0..=0x2c7 => self.write_r(bus, usize::from(op & 7), self.a),
            // REDD n
            0x2d0..=0x2d3 => self.write_d(bus, (op & 3) as u8, false),
            // LRB p
            0x2e0..=0x2e7 => self.write_r(bus, usize::from(op & 7), self.b),
            // COMB
            0x320 => self.b ^= 0xf,
            // BNEM
            0x324 => self.s = self.b != self.ram_r(),
            // LPU u
            0x340..=0x35f => {
                if self.s {
                    self.block_int = true;
                    self.pc_upper = (op & 0x1f) as u8;
                    // Sample the active-low bank select now, before the delay slot.
                    if self.part.banked() {
                        self.pc_upper |= (!self.r[7] & 1) << 5;
                    }
                    self.lpu |= 1;
                }
            }
            // TBR p
            0x360..=0x367 => self.pc = self.table_address(op) & self.part.pc_mask(),
            // P p
            0x368..=0x36f => {
                self.cycle();
                let data = self.rom[usize::from(self.table_address(op)) & (ROM_WORDS - 1)];
                if data & 0x100 != 0 {
                    self.a = immediate(data);
                    self.b = (data >> 4) as u8 & 0xf;
                }
                if data & 0x200 != 0 {
                    let pattern = (data as u8).reverse_bits();
                    self.write_r(bus, 2, pattern & 0xf);
                    self.write_r(bus, 3, pattern >> 4);
                }
                return true;
            }
            // RTNI
            0x3a4 => {
                self.ie = true;
                self.pop();
            }
            // RTN
            0x3a7 => self.pop(),
            // CAL a: a call into page 0
            0x3c0..=0x3ff => {
                if self.s {
                    self.block_int = true;
                    self.push();
                    self.pc = op & 0x3f;
                } else {
                    self.s = true;
                }
            }
            // The opcodes that do nothing.
            _ => {}
        }
        false
    }

    #[inline(always)]
    fn increment_y(&mut self) {
        self.y = (self.y + 1) & 0xf;
        self.s = self.y != 0;
    }

    #[inline(always)]
    fn decrement_y(&mut self) {
        self.y = self.y.wrapping_sub(1) & 0xf;
        self.s = self.y != 0xf;
    }

    /// The address TBR jumps to and P reads: A, B and the carry, the opcode's three bits, ORed
    /// with the PC's page.
    #[inline(always)]
    fn table_address(&self, op: u16) -> u16 {
        u16::from(self.a)
            | u16::from(self.b) << 4
            | u16::from(self.c) << 8
            | (op & 7) << 9
            | (self.pc & !0x3f)
    }
}

#[cfg(test)]
mod tests {
    mod conformance;

    use super::*;

    #[derive(Debug, Default)]
    struct TestBus {
        r_pins: [u8; 4],
        d_pins: u16,
        r_writes: Vec<(u8, u8)>,
        d_writes: Vec<u16>,
    }

    impl Bus for TestBus {
        fn read_r(&mut self, port: u8) -> u8 {
            self.r_pins[usize::from(port & 3)]
        }

        fn write_r(&mut self, port: u8, value: u8) {
            self.r_writes.push((port, value));
        }

        fn read_d(&mut self) -> u16 {
            self.d_pins
        }

        fn write_d(&mut self, value: u16) {
            self.d_writes.push(value);
        }
    }

    /// The PC's successive addresses from `start`, through the shift register.
    fn addresses(start: u16, count: usize) -> Vec<u16> {
        let mut pc = start;
        let mut out = Vec::new();
        for _ in 0..count {
            out.push(pc);
            pc = (pc & !0x3f) | u16::from(NEXT_LOW[usize::from(pc & 0x3f)]);
        }
        out
    }

    /// A CMOS chip with `code` laid out from `start` in the PC's order; the bus set up.
    fn chip(start: u16, code: &[u16]) -> (Cpu, TestBus) {
        let mut words = vec![0u16; ROM_WORDS];
        for (&at, &op) in addresses(start, code.len()).iter().zip(code) {
            words[usize::from(at)] = op;
        }
        chip_with(&words, start)
    }

    fn chip_with(words: &[u16], start: u16) -> (Cpu, TestBus) {
        let mut bytes = Vec::new();
        for w in words {
            bytes.extend_from_slice(&w.to_le_bytes());
        }
        let mut bus = TestBus {
            r_pins: [0xf; 4],
            d_pins: 0xffff,
            ..TestBus::default()
        };
        let mut cpu = Cpu::new(Part::Cmos, rom_image(&bytes), &mut bus);
        cpu.pc = start;
        bus.r_writes.clear();
        bus.d_writes.clear();
        (cpu, bus)
    }

    fn run(cpu: &mut Cpu, bus: &mut TestBus, count: usize) -> u32 {
        (0..count).map(|_| cpu.step(bus)).sum()
    }

    // Encoders.
    fn rev(i: u8) -> u16 {
        u16::from(immediate(u16::from(i)))
    }
    fn lai(i: u8) -> u16 {
        0x070 | rev(i)
    }
    fn lbi(i: u8) -> u16 {
        0x160 | rev(i)
    }
    fn lxi(i: u8) -> u16 {
        0x140 | rev(i)
    }
    fn lyi(i: u8) -> u16 {
        0x150 | rev(i)
    }
    fn ai(i: u8) -> u16 {
        0x080 | rev(i)
    }
    fn lti(i: u8) -> u16 {
        0x170 | rev(i)
    }
    fn br(a: u16) -> u16 {
        0x1c0 | a
    }
    fn cal(a: u16) -> u16 {
        0x3c0 | a
    }
    fn lpu(u: u16) -> u16 {
        0x340 | u
    }
    const NOP: u16 = 0x000;
    const XMA: u16 = 0x208;
    const AMC: u16 = 0x030;
    const SMC: u16 = 0x230;
    const DAA: u16 = 0x046;
    const DAS: u16 = 0x045;
    const SEC: u16 = 0x04f;
    const REC: u16 = 0x04c;
    const RTN: u16 = 0x3a7;
    const RTNI: u16 = 0x3a4;
    const SEIE: u16 = 0x0a4;
    const RETF: u16 = 0x2a5;
    const LAT: u16 = 0x23c;
    const ROTL: u16 = 0x225;
    const ROTR: u16 = 0x224;
    const NEGA: u16 = 0x244;
    const IY: u16 = 0x054;
    const DY: u16 = 0x254;
    const TD: u16 = 0x094;
    const SED: u16 = 0x090;
    const RED: u16 = 0x290;

    #[test]
    fn the_pc_counts_through_all_64_addresses_of_its_page() {
        let seen = addresses(0x7c0, 64);
        let mut sorted = seen.clone();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), 64);
        assert!(seen.iter().all(|&a| a & !0x3f == 0x7c0));
        // MAME's disassembler starts its sequence at $3F.
        assert_eq!(addresses(0x3f, 3), [0x3f, 0x3e, 0x3d]);
        // Back to the start after 64.
        assert_eq!(addresses(0x7c0, 65)[64], 0x7c0);
    }

    #[test]
    fn immediates_are_bit_reversed() {
        assert_eq!(immediate(0x071), 8);
        assert_eq!(immediate(0x07e), 7);
        let (mut cpu, mut bus) = chip(0, &[lai(5), lbi(0xc), lxi(3), lyi(9)]);
        run(&mut cpu, &mut bus, 4);
        assert_eq!((cpu.a, cpu.b, cpu.x, cpu.y), (5, 0xc, 3, 9));
    }

    #[test]
    fn arithmetic_and_its_status() {
        let (mut cpu, mut bus) = chip(0, &[lai(9), ai(8), SEC, AMC, DAA, lai(3), REC, SMC, DAS]);
        cpu.set_ram(0x00, 7);
        run(&mut cpu, &mut bus, 2);
        // 9 + 8 = 17: A = 1, S set (carry out), the carry unchanged.
        assert_eq!((cpu.a, cpu.s, cpu.c), (1, true, 0));
        run(&mut cpu, &mut bus, 2);
        // 1 + 7 + 1 = 9.
        assert_eq!((cpu.a, cpu.s, cpu.c), (9, false, 0));
        cpu.step(&mut bus);
        assert_eq!((cpu.a, cpu.c), (9, 0));
        run(&mut cpu, &mut bus, 3);
        // 7 - 3 - 1 (no carry: a borrow) = 3, no borrow out: C set.
        assert_eq!((cpu.a, cpu.c, cpu.s), (3, 1, true));
        cpu.step(&mut bus);
        assert_eq!((cpu.a, cpu.c), (3, 1));
        // A borrow: 0 - 1 = 15, C clear; DAS adds 10.
        let (mut cpu, mut bus) = chip(0, &[lai(1), SEC, SMC, DAS]);
        run(&mut cpu, &mut bus, 3);
        assert_eq!((cpu.a, cpu.c, cpu.s), (15, 0, false));
        cpu.step(&mut bus);
        assert_eq!((cpu.a, cpu.c), (9, 0));
    }

    #[test]
    fn rotations_and_negation() {
        let (mut cpu, mut bus) = chip(0, &[lai(0x9), SEC, ROTL, ROTR, ROTR, NEGA]);
        run(&mut cpu, &mut bus, 3);
        assert_eq!((cpu.a, cpu.c), (0x3, 1));
        cpu.step(&mut bus);
        assert_eq!((cpu.a, cpu.c), (0x9, 1));
        cpu.step(&mut bus);
        assert_eq!((cpu.a, cpu.c), (0xc, 1));
        cpu.step(&mut bus);
        assert_eq!(cpu.a, 0x4);
    }

    #[test]
    fn memory_and_ports_vary_independently() {
        for (part, banked, extended) in [
            (Part::Cmos, false, false),
            (Part::Hd44820, false, true),
            (Part::Hd44840, true, false),
            (Part::Hd44868, true, true),
        ] {
            let mut bus = TestBus::default();
            let mut cpu = Cpu::new(part, rom_image(&[]), &mut bus);
            assert_eq!(cpu.pc(), if banked { 0xfff } else { 0x7ff });
            cpu.set_ram(0x80, 3);
            cpu.set_ram(0xb0, 7);
            assert_eq!(cpu.ram(0x80), if banked { 3 } else { 7 });
            cpu.write_r(&mut bus, 6, 2);
            cpu.write_r(&mut bus, 7, 0);
            assert_eq!(cpu.r_latch(6), if extended { 2 } else { 15 });
            assert_eq!(cpu.r_latch(7), if banked { 0 } else { 15 });
            assert_eq!(cpu.read_r(&mut bus, 4), if extended { 0 } else { 15 });
        }
    }

    #[test]
    fn bank_select_is_latched_before_the_delay_slot() {
        let mut bus = TestBus::default();
        let mut cpu = Cpu::new(Part::Hd44868, rom_image(&[]), &mut bus);
        cpu.write_r(&mut bus, 7, 0);
        cpu.execute(&mut bus, lpu(3));
        cpu.write_r(&mut bus, 7, 1);
        cpu.step(&mut bus);
        cpu.step(&mut bus);
        assert_eq!(cpu.pc() >> 6, 0x23);
    }

    #[test]
    fn ram_mirrors_and_the_memory_registers() {
        let (mut cpu, mut bus) = chip(
            0,
            &[
                lxi(0xb),
                lyi(5),
                lai(6),
                XMA,
                lxi(0xf),
                lyi(2),
                lai(4),
                0x0f3,
                IY,
                lai(7),
                0x111,
            ],
        );
        run(&mut cpu, &mut bus, 4);
        // $B5 is $85.
        assert_eq!(cpu.ram(0x85), 6);
        assert_eq!(cpu.ram(0xa5), 6);
        assert_eq!(cpu.a, 0);
        run(&mut cpu, &mut bus, 4);
        // XAMR 3: MR3 is $F3, that is $C3.
        assert_eq!(cpu.ram(0xc3), 4);
        assert_eq!(cpu.a, 0);
        // IY from 2 to 3; LMAIY X: writes at $F3 (that is $C3), Y + 1, X ⇄ SPX.
        run(&mut cpu, &mut bus, 3);
        assert_eq!(cpu.ram(0xc3), 7);
        assert_eq!((cpu.x, cpu.spx, cpu.y), (0, 0xf, 4));
    }

    #[test]
    fn y_counts_with_its_status() {
        let (mut cpu, mut bus) = chip(0, &[lyi(0xf), IY, DY]);
        run(&mut cpu, &mut bus, 2);
        assert_eq!((cpu.y, cpu.s), (0, false));
        cpu.step(&mut bus);
        assert_eq!((cpu.y, cpu.s), (0xf, false));
    }

    #[test]
    fn branches_stay_in_their_page() {
        // At $105: BR $2A goes to $12A, then a BR not taken sets S.
        let mut words = vec![0u16; ROM_WORDS];
        words[0x105] = br(0x2a);
        let (mut cpu, mut bus) = chip_with(&words, 0x105);
        cpu.step(&mut bus);
        assert_eq!(cpu.pc, 0x12a);
        cpu.s = false;
        cpu.pc = 0x105;
        cpu.step(&mut bus);
        assert!(cpu.s);
        assert_eq!(cpu.pc, 0x100 | u16::from(NEXT_LOW[5]));
    }

    #[test]
    fn long_jumps_and_calls_through_lpu() {
        // LPU $1A, BR $05: to $685; there CAL $10 (page 0, with LPU $0C: $310); RTN back.
        let mut words = vec![0u16; ROM_WORDS];
        let at = addresses(0x040, 2);
        words[usize::from(at[0])] = lpu(0x1a);
        words[usize::from(at[1])] = br(0x05);
        let there = addresses(0x685, 2);
        words[usize::from(there[0])] = lpu(0x0c);
        words[usize::from(there[1])] = cal(0x10);
        words[0x310] = RTN;
        let (mut cpu, mut bus) = chip_with(&words, 0x040);
        run(&mut cpu, &mut bus, 2);
        assert_eq!(cpu.pc, 0x045, "the upper bits not yet");
        cpu.step(&mut bus);
        // The step applied them, then ran the instruction at $685 (LPU).
        assert_eq!(cpu.pc, there[1]);
        cpu.step(&mut bus);
        assert_eq!(
            cpu.stack[0],
            0x680 | u16::from(NEXT_LOW[usize::from(there[1] & 0x3f)])
        );
        // RTN at $310, run after the upper bits apply.
        let back = cpu.stack[0];
        cpu.step(&mut bus);
        assert_eq!(cpu.pc, back);
    }

    #[test]
    fn the_stack_has_four_levels() {
        let (mut cpu, mut bus) = chip(0x000, &[NOP]);
        for pc in [0x100, 0x200, 0x300, 0x400, 0x500] {
            cpu.pc = pc;
            cpu.push();
        }
        assert_eq!(cpu.stack, [0x500, 0x400, 0x300, 0x200]);
        cpu.pop();
        cpu.pop();
        cpu.pop();
        cpu.pop();
        assert_eq!(cpu.pc, 0x200);
        // The last level is repeated as the stack empties.
        cpu.pop();
        assert_eq!(cpu.pc, 0x200);
        let _ = &mut bus;
    }

    #[test]
    fn the_timer_interrupts_after_its_overflow() {
        // TF cleared, I/E set, the timer loaded with 14: 2 counts of 64 cycles to the overflow.
        let mut words = vec![0u16; ROM_WORDS];
        let main = addresses(0x400, 4);
        words[usize::from(main[0])] = lti(14);
        words[usize::from(main[1])] = RETF;
        words[usize::from(main[2])] = SEIE;
        words[usize::from(main[3])] = br(main[3] & 0x3f); // loop
        // The timer's vector at $3F: LAT, RTNI.
        let vector = addresses(0x3f, 2);
        words[usize::from(vector[0])] = LAT;
        words[usize::from(vector[1])] = RTNI;
        let (mut cpu, mut bus) = chip_with(&words, 0x400);
        let mut cycles = 0;
        // LTI clears the prescaler: the overflow 128 cycles after it.
        cycles += cpu.step(&mut bus);
        let loaded = cycles;
        while cpu.pc & !0x3f != 0 {
            cycles += cpu.step(&mut bus);
        }
        // The step that took the interrupt (one cycle more) ran LAT.
        assert_eq!(cycles - loaded, 128 + 2);
        assert_eq!(cpu.a, 0);
        assert!(cpu.tf);
        assert!(!cpu.ie);
        cpu.step(&mut bus);
        assert!(cpu.ie);
        assert_eq!(cpu.pc, main[3]);
        // TF set: no second interrupt.
        cycles = 0;
        while cycles < 64 * 16 * 2 {
            cycles += cpu.step(&mut bus);
            assert_eq!(cpu.pc & !0x3f, 0x400);
        }
    }

    #[test]
    fn interrupts_wait_after_cal_and_lpu() {
        let mut words = vec![0u16; ROM_WORDS];
        let main = addresses(0x400, 2);
        words[usize::from(main[0])] = lpu(0x15);
        words[usize::from(main[1])] = br(0x00);
        let (mut cpu, mut bus) = chip_with(&words, 0x400);
        cpu.ie = true;
        cpu.irt = true;
        cpu.block_int = true;
        cpu.step(&mut bus);
        // Held off once, then the LPU holds it off again; after the BR, taken.
        assert_eq!(cpu.pc, main[1]);
        cpu.step(&mut bus);
        assert_eq!(cpu.pc, 0x400);
        assert_eq!(cpu.step(&mut bus), 2);
        // The PC pushed is the BR's target with LPU's upper bits.
        assert_eq!(cpu.stack[0], 0x540);
    }

    #[test]
    fn external_interrupts_on_rising_edges() {
        let mut words = vec![0u16; ROM_WORDS];
        words[0x400] = NOP;
        let (mut cpu, mut bus) = chip_with(&words, 0x400);
        cpu.ie = true;
        // Masked: no request.
        cpu.set_int(0, true);
        assert!(!cpu.iri);
        cpu.set_int(0, false);
        cpu.if_mask[0] = false;
        cpu.set_int(0, true);
        assert!(cpu.iri && cpu.if_mask[0]);
        assert_eq!(cpu.step(&mut bus), 2);
        assert_eq!(cpu.stack[0], 0x400);
        assert_eq!(cpu.pc, 0x7f & !0x3f | u16::from(NEXT_LOW[0x3f]));
    }

    #[test]
    fn the_pattern_instruction_reads_the_upper_rom() {
        // P 1 with A = 2, B = 3, C = 1: word $2|$30|$100|$200 = $332 (page 0 ORed in).
        let mut words = vec![0u16; ROM_WORDS];
        let main = addresses(0, 4);
        words[usize::from(main[0])] = lai(2);
        words[usize::from(main[1])] = lbi(3);
        words[usize::from(main[2])] = SEC;
        words[usize::from(main[3])] = 0x369;
        // To A and B (bit 8) and to R2, R3 (bit 9).
        words[0x332] = 0x300 | 0x5c;
        let (mut cpu, mut bus) = chip_with(&words, 0);
        assert_eq!(run(&mut cpu, &mut bus, 3), 3);
        assert_eq!(cpu.step(&mut bus), 2);
        // A = the low bits reversed (C = 1100 → 0011), B = 5.
        assert_eq!((cpu.a, cpu.b), (3, 5));
        // R20–R23, R30–R33 = the data's bits 7 to 0.
        assert_eq!(bus.r_writes, [(2, 0xa), (3, 0x3)]);
    }

    #[test]
    fn table_branch() {
        let mut words = vec![0u16; ROM_WORDS];
        let main = addresses(0x040, 3);
        words[usize::from(main[0])] = lai(0xa);
        words[usize::from(main[1])] = lbi(0x1);
        words[usize::from(main[2])] = 0x361; // TBR 1
        let (mut cpu, mut bus) = chip_with(&words, 0x040);
        run(&mut cpu, &mut bus, 3);
        // $A | $10 | $200 | $040.
        assert_eq!(cpu.pc, 0x25a);
    }

    #[test]
    fn ports_read_their_pins_and_latches() {
        let mut words = vec![0u16; ROM_WORDS];
        let main = addresses(0, 8);
        words[usize::from(main[0])] = lai(0x6);
        words[usize::from(main[1])] = 0x2c2; // LRA 2
        words[usize::from(main[2])] = 0x0c2; // LAR 2
        words[usize::from(main[3])] = lyi(5);
        words[usize::from(main[4])] = RED;
        words[usize::from(main[5])] = TD;
        words[usize::from(main[6])] = SED;
        words[usize::from(main[7])] = TD;
        let (mut cpu, mut bus) = chip_with(&words, 0);
        bus.r_pins[2] = 0xc;
        run(&mut cpu, &mut bus, 3);
        // CMOS: the pins ANDed with the latch.
        assert_eq!(cpu.a, 0x4);
        assert_eq!(bus.r_writes, [(2, 6)]);
        run(&mut cpu, &mut bus, 3);
        assert!(!cpu.s);
        run(&mut cpu, &mut bus, 2);
        assert!(cpu.s);
        assert_eq!(bus.d_writes, [0xffdf, 0xffff]);
    }

    #[test]
    fn reset_sets_the_outputs_and_masks() {
        let mut bus = TestBus::default();
        let cpu = Cpu::new(Part::Cmos, rom_image(&[]), &mut bus);
        assert_eq!(cpu.pc, 0x7ff);
        assert_eq!(bus.d_writes, [0xffff]);
        assert_eq!(bus.r_writes.len(), 6);
        assert!(cpu.tf && cpu.if_mask == [true, true] && !cpu.ie);
        let mut bus = TestBus::default();
        let cpu = Cpu::new(Part::Pmos, rom_image(&[]), &mut bus);
        assert_eq!(bus.d_writes, [0]);
        assert_eq!(cpu.r_latch(0), 0);
    }

    #[test]
    fn halted_the_clock_stops() {
        let (mut cpu, mut bus) = chip(0, &[lai(1)]);
        cpu.set_halt(true);
        assert_eq!(cpu.step(&mut bus), 1);
        assert_eq!(cpu.a, 0);
        cpu.set_halt(false);
        cpu.step(&mut bus);
        assert_eq!(cpu.a, 1);
    }
}
