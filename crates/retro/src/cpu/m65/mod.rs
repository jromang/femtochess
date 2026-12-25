//! The MOS Technology 6502 family, fast on the ESP32-P4: the NMOS 6502 (its undocumented
//! opcodes as MAME runs them), the M6504, and the CMOS 65C02s (GTE G65SC02, WDC W65C02, Rockwell
//! R65C02, WDC W65C02S). Follows MAME's `src/devices/cpu/m6502/` (BSD-3-Clause, copyright Olivier
//! Galibert): the opcode lists `om6502.lst`, `ow65c02.lst` and `ow65c02s.lst`, the dispatch tables
//! `dm6502.lst`, `dw65c02.lst`, `dr65c02.lst` and `dw65c02s.lst`, and `m6502.cpp`'s arithmetic.
//!
//! - [`Model`]: the variant, a type parameter so that its differences cost nothing at run time:
//!   [`M6502`], [`M6504`] (the 6502 with 13 address lines: every address the core puts on the
//!   bus is masked to `0x1FFF`, the program counter and the stack pointer stay 16 and 8 bits, as
//!   in MAME), [`G65sc02`] and [`W65c02`] (MAME runs both with the same table: the CMOS
//!   instructions without the bit instructions, the undefined opcodes as NOPs of 1 to 8
//!   cycles), [`R65c02`] (with RMB, SMB, BBR, BBS, and WAI and STP: MAME gives its R65C02 both),
//!   [`W65c02s`] (the same instructions, the WDC part's dummy accesses, its read-modify-write
//!   `abs,X` in 6 cycles plus 1 across a page).
//! - Exact as MAME counts it: every instruction's cycles (the page crossings of indexed reads,
//!   the taken branch and its page crossing, the CMOS's extra cycle in decimal mode), the flags
//!   in decimal mode (the NMOS's N, V and Z from its intermediate and binary results, the CMOS's
//!   valid N and Z), the NMOS's `JMP ($xxFF)` reading the pointer's high byte from `$xx00`, and
//!   every access's address, the dummy ones among them (through [`Bus::dummy_read`] and
//!   [`Bus::dummy_write`], nothing by default).
//! - [`Cpu::step`] runs one instruction, or an interrupt's entry, or one cycle of a CPU that
//!   waits (WAI), is stopped (STP) or jammed (an NMOS KIL), and returns its cycles. Each step
//!   counts its own opcode fetch (MAME counts it with the instruction before: the totals are the
//!   same). It is always inlined: a machine calls it from one loop (each call site is a copy of
//!   the core).
//! - Interrupts: [`Cpu::set_irq`] is the IRQ line's level (taken while the I flag is clear),
//!   [`Cpu::hold_irq`] raises it until the CPU takes it (MAME's `HOLD_LINE`), [`Cpu::set_nmi`]
//!   the NMI line, whose rising edge is latched (the 6504 has neither NMI nor SO pin: its
//!   machine leaves them alone). They are looked at between two instructions, only when they
//!   can matter, as they are then: a line that changed during an instruction counts at its end
//!   (MAME's NMOS samples the lines a cycle before the end: a change in an instruction's very
//!   last cycle waits one more instruction there). As in MAME, CLI, SEI and PLP change the I
//!   flag after the interrupts are looked at: one more instruction runs before an IRQ that CLI
//!   unmasks, and an IRQ pending at SEI is taken with I set in the pushed flags; RTI's and
//!   BRK's flags count at once. The NMI goes first; an entry takes 7 cycles and pushes the flags
//!   with B clear; the CMOS clears D on an interrupt and BRK. WAI waits for either line, masked
//!   or not; STP and KIL wait for [`Cpu::reset`].
//! - [`Cpu`] is `Clone` (a clone is a snapshot), `Debug` and `PartialEq` (on the architectural
//!   state: the flags compare as the status byte reads).
//!
//! Left out: the RDY line, the SYNC output (but [`Bus::fetch`] is the opcode fetch), the SO pin's
//! timing within an instruction ([`Cpu::set_so`] sets V before the next one), the NMI and BRK
//! that meet within one instruction (MAME's hijacked BRK: here a line changes between two
//! instructions).
//!
//! The flags are kept apart, N and Z as the last result (cheap to set, cheap to branch on); the
//! status byte is made when it is pushed or read.
//!
//! # Moving a machine from the `mos6502` crate
//!
//! - The CPU no longer owns the bus: keep the bus beside it (`cpu.memory` becomes that field) and
//!   pass it to [`Cpu::step`] and [`Cpu::reset`]. `CPU::new(io, Nmos6502)` then `cpu.reset()`
//!   becomes `Cpu::<M6502>::new()` then `cpu.reset(&mut io)`; `Mos65C02<false, false>` is
//!   [`G65sc02`], `<true, false>` [`R65c02`] (it gains WAI and STP, as MAME's), `<true, true>`
//!   [`W65c02s`].
//! - `impl mos6502::memory::Bus`: `get_byte` and `set_byte` become [`Bus::read`] and
//!   [`Bus::write`]; `irq_pending` and `nmi_pending`, polled before each instruction, become calls
//!   to [`Cpu::set_irq`] and [`Cpu::set_nmi`] where the machine changes the lines (calling them
//!   before each step works too, at a small cost); an `irq_vector` that clears a held line is
//!   [`Cpu::hold_irq`].
//! - `cpu.single_step()` becomes `cpu.step(&mut io)`, which returns the cycles; its `false` (a
//!   CPU that cannot go on) is [`Cpu::state`] other than [`State::Running`] after the step;
//!   `cpu.wait_state()` is [`Cpu::state`]. `cpu.cycles` is [`Cpu::cycles`]; setting it forward
//!   (to skip a WAI's wait) is [`Cpu::idle`].
//! - `cpu.registers.accumulator`, `index_x`, `index_y`, `stack_pointer`, `program_counter` are
//!   [`Cpu::a`], [`Cpu::x`], [`Cpu::y`], [`Cpu::s`], [`Cpu::pc`]; `status` is [`Cpu::p`] and
//!   [`Cpu::set_p`].
//! - The differences a machine may notice: a line set before a step is looked at before that
//!   step's instruction (`mos6502` looked at it after); an interrupt's entry takes its 7 cycles
//!   (`mos6502` counts none) and is a step of its own; the reset counts its 7 cycles; the CMOS's
//!   decimal mode takes its extra cycle; the read-modify-write `abs,X` takes MAME's 7 cycles
//!   (6, 7 across a page on the W65C02S; `mos6502` adds one across a page); after RTI or BRK an
//!   IRQ is recognised with the I flag they leave (`mos6502` with the one from before). The
//!   differential test against `mos6502` lists all the differences it finds, each checked
//!   against MAME.

use super::Halt;
pub use model::{G65sc02, M6502, M6504, Model, R65c02, W65c02, W65c02s};
use std::fmt;
use std::marker::PhantomData;

mod exec;
mod idioms;
mod memory;
mod model;
mod ops;

/// The NMI vector.
pub const VECTOR_NMI: u16 = 0xfffa;
/// The reset vector.
pub const VECTOR_RESET: u16 = 0xfffc;
/// The IRQ and BRK vector.
pub const VECTOR_IRQ: u16 = 0xfffe;

/// The status register's negative flag.
pub const FLAG_N: u8 = 0x80;
/// The overflow flag.
pub const FLAG_V: u8 = 0x40;
/// Bit 5: always reads 1.
pub const FLAG_UNUSED: u8 = 0x20;
/// The break bit: reads 1, but in the flags an interrupt pushes.
pub const FLAG_B: u8 = 0x10;
/// The decimal mode flag.
pub const FLAG_D: u8 = 0x08;
/// The interrupt mask.
pub const FLAG_I: u8 = 0x04;
/// The zero flag.
pub const FLAG_Z: u8 = 0x02;
/// The carry flag.
pub const FLAG_C: u8 = 0x01;

/// What the CPU sees of its machine. The calls are monomorphised and inlined: a machine's bus is
/// a plain struct.
pub trait Bus {
    /// Reads a byte: data, and by default the instructions too.
    fn read(&mut self, address: u16) -> u8;

    /// Writes a byte.
    fn write(&mut self, address: u16, value: u8);

    /// Fetches an opcode (the SYNC cycle; an interrupt's entry fetches the opcode it then
    /// drops). By default a read.
    #[inline(always)]
    fn fetch(&mut self, address: u16) -> u8 {
        self.read(address)
    }

    /// Reads an instruction's operand byte. By default a read.
    #[inline(always)]
    fn fetch_arg(&mut self, address: u16) -> u8 {
        self.read(address)
    }

    /// Two consecutive operand bytes. `next` already accounts for the
    /// CPU address mask, including the 6504 wrap at $1FFF.
    #[inline(always)]
    fn fetch_pair(&mut self, address: u16, next: u16) -> u16 {
        u16::from_le_bytes([self.fetch_arg(address), self.fetch_arg(next)])
    }

    /// A read whose byte the CPU ignores: the 6502's dummy cycles (an index added across a page,
    /// a pull's first cycle, an implied instruction's second, a NOP's operand...). Nothing by
    /// default; a bus whose reads have side effects can make it a read, as MAME has it.
    #[inline(always)]
    fn dummy_read(&mut self, address: u16) {
        let _ = address;
    }

    /// The NMOS read-modify-write instructions' write of the unchanged byte, before the changed
    /// one. Nothing by default; a bus can make it a write, as MAME has it.
    #[inline(always)]
    fn dummy_write(&mut self, address: u16, value: u8) {
        let _ = (address, value);
    }
}

/// What the CPU is doing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum State {
    /// Running instructions.
    #[default]
    Running,
    /// WAI: waiting for an interrupt line.
    Waiting,
    /// STP: stopped until a reset.
    Stopped,
    /// An NMOS KIL (JAM): locked up until a reset.
    Jammed,
}

// Addressing modes, for the generic operand helpers.
const IMM: u8 = 0;
const ZP: u8 = 1;
const ZPX: u8 = 2;
const ZPY: u8 = 3;
const ABS: u8 = 4;
const ABX: u8 = 5;
const ABY: u8 = 6;
const IZX: u8 = 7;
const IZY: u8 = 8;
/// `(zp)`, CMOS.
const ZPI: u8 = 9;

/// The modes the W65C02S runs with its own microcode, which advances the program counter after
/// the operation: its decimal cycle reads the last operand byte again.
const fn wdc_late(mode: u8) -> bool {
    matches!(mode, ZPX | ABX | ABY | IZX | IZY)
}

/// A 6502 family CPU of model `M`.
#[derive(Clone)]
pub struct Cpu<M: Model> {
    /// The program counter.
    pub pc: u16,
    /// The accumulator.
    pub a: u8,
    /// The X index.
    pub x: u8,
    /// The Y index.
    pub y: u8,
    /// The stack pointer: the stack is at `$0100 + s`.
    pub s: u8,
    /// N: bit 7.
    n: u8,
    /// V: bit 7.
    v: u8,
    /// Z: set when this is 0.
    z: u8,
    c: bool,
    d: bool,
    i: bool,
    /// The I flag as the next look at the interrupts sees it: CLI, SEI and PLP change it one
    /// instruction late.
    seen_i: bool,
    irq: bool,
    /// The IRQ line falls when the interrupt is taken.
    irq_hold: bool,
    nmi: bool,
    nmi_pending: bool,
    so: bool,
    /// Something to look at before the next instruction: an interrupt that may be taken, the
    /// I flag's late change, a halt.
    attention: bool,
    state: State,
    /// The cycles: 32 bits and their carries, cheaper on a 32-bit host than one 64-bit count.
    cycles_low: u32,
    cycles_high: u32,
    model: PhantomData<M>,
}

impl<M: Model> Default for Cpu<M> {
    fn default() -> Self {
        Cpu::new()
    }
}

impl<M: Model> fmt::Debug for Cpu<M> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Cpu")
            .field("model", &M::NAME)
            .field("pc", &format_args!("{:04x}", self.pc))
            .field("a", &format_args!("{:02x}", self.a))
            .field("x", &format_args!("{:02x}", self.x))
            .field("y", &format_args!("{:02x}", self.y))
            .field("s", &format_args!("{:02x}", self.s))
            .field("p", &format_args!("{:02x}", self.p()))
            .field("state", &self.state)
            .field("irq", &self.irq)
            .field("nmi", &self.nmi)
            .field("nmi_pending", &self.nmi_pending)
            .field("cycles", &self.cycles())
            .finish_non_exhaustive()
    }
}

impl<M: Model> PartialEq for Cpu<M> {
    fn eq(&self, other: &Self) -> bool {
        self.pc == other.pc
            && self.a == other.a
            && self.x == other.x
            && self.y == other.y
            && self.s == other.s
            && self.p() == other.p()
            && self.seen_i == other.seen_i
            && self.irq == other.irq
            && self.irq_hold == other.irq_hold
            && self.nmi == other.nmi
            && self.nmi_pending == other.nmi_pending
            && self.so == other.so
            && self.state == other.state
            && self.cycles() == other.cycles()
    }
}

impl<M: Model> Eq for Cpu<M> {}

impl<M: Model> Cpu<M> {
    /// The CPU at power-on, before its reset: MAME's values (A 0, X `$80`, Y 0, the flags `$36`,
    /// S 0, PC 0).
    pub fn new() -> Cpu<M> {
        let mut cpu = Cpu {
            pc: 0,
            a: 0,
            x: 0x80,
            y: 0,
            s: 0,
            n: 0,
            v: 0,
            z: 0,
            c: false,
            d: false,
            i: false,
            seen_i: false,
            irq: false,
            irq_hold: false,
            nmi: false,
            nmi_pending: false,
            so: false,
            attention: false,
            state: State::Running,
            cycles_low: 0,
            cycles_high: 0,
            model: PhantomData,
        };
        cpu.set_p(0x36);
        cpu
    }

    /// The reset sequence: 7 cycles, the stack pointer down by 3 (reads, not writes), I set (and
    /// D cleared on the CMOS), the program counter from [`VECTOR_RESET`]. Ends a wait, a stop or
    /// a jam, and forgets a latched NMI; the lines stay as they are.
    pub fn reset<B: Bus>(&mut self, bus: &mut B) {
        if M::CMOS {
            Self::dummy(bus, 0xffff);
        } else {
            Self::dummy(bus, self.pc);
        }
        Self::dummy(bus, self.pc);
        for _ in 0..3 {
            Self::dummy(bus, 0x0100 | u16::from(self.s));
            self.s = self.s.wrapping_sub(1);
        }
        self.i = true;
        self.seen_i = true;
        if M::CMOS {
            self.d = false;
        }
        self.pc = Self::read16(bus, VECTOR_RESET);
        self.state = State::Running;
        self.nmi_pending = false;
        self.count(7);
        self.update_attention();
    }

    /// The status register: `NV1BDIZC`, B and bit 5 reading 1.
    pub fn p(&self) -> u8 {
        (self.n & FLAG_N)
            | ((self.v >> 1) & FLAG_V)
            | FLAG_UNUSED
            | FLAG_B
            | (u8::from(self.d) << 3)
            | (u8::from(self.i) << 2)
            | (u8::from(self.z == 0) << 1)
            | u8::from(self.c)
    }

    /// Sets the status register (B and bit 5 ignored); the I flag counts at once.
    pub fn set_p(&mut self, p: u8) {
        self.set_flags(p);
        self.seen_i = self.i;
        self.update_attention();
    }

    /// The flags from a status byte, the I flag as the interrupts see it left alone.
    #[inline(always)]
    fn set_flags(&mut self, p: u8) {
        self.n = p;
        self.v = p << 1;
        self.z = !p & FLAG_Z;
        self.c = p & FLAG_C != 0;
        self.d = p & FLAG_D != 0;
        self.i = p & FLAG_I != 0;
    }

    /// The cycles run since the CPU was made, its resets and waits included.
    pub fn cycles(&self) -> u64 {
        (u64::from(self.cycles_high) << 32) | u64::from(self.cycles_low)
    }

    /// Lets `cycles` go by without running: a halted CPU's time up to the machine's next event
    /// (instead of one-cycle steps).
    pub fn idle(&mut self, cycles: u64) {
        let total = self.cycles().wrapping_add(cycles);
        self.cycles_low = total as u32;
        self.cycles_high = (total >> 32) as u32;
    }

    /// What the CPU is doing: running, or waiting (WAI), stopped (STP), jammed (KIL).
    pub fn state(&self) -> State {
        self.state
    }

    /// The IRQ line, active when `true` (a level: the interrupt is taken while it is active and
    /// the I flag is clear).
    #[inline]
    pub fn set_irq(&mut self, level: bool) {
        if level != self.irq || self.irq_hold {
            self.irq = level;
            self.irq_hold = false;
            self.update_attention();
        }
    }

    /// Raises the IRQ line until the CPU takes the interrupt (MAME's `HOLD_LINE`).
    pub fn hold_irq(&mut self) {
        self.irq = true;
        self.irq_hold = true;
        self.update_attention();
    }

    /// The IRQ line's level.
    pub fn irq(&self) -> bool {
        self.irq
    }

    /// The NMI line, active when `true`: its rising edge requests the interrupt.
    #[inline]
    pub fn set_nmi(&mut self, level: bool) {
        if level && !self.nmi {
            self.nmi_pending = true;
            self.attention = true;
        }
        self.nmi = level;
    }

    /// Whether an NMI edge waits to be taken.
    pub fn nmi_pending(&self) -> bool {
        self.nmi_pending
    }

    /// The SO (set overflow) pin, active when `true`: its rising edge sets V.
    pub fn set_so(&mut self, level: bool) {
        if level && !self.so {
            self.v = 0x80;
        }
        self.so = level;
    }

    #[inline(always)]
    fn update_attention(&mut self) {
        self.attention = self.nmi_pending
            || (self.irq && !self.seen_i)
            || self.seen_i != self.i
            || self.state != State::Running;
    }

    #[inline(always)]
    fn count(&mut self, cycles: u32) {
        let (low, carry) = self.cycles_low.overflowing_add(cycles);
        self.cycles_low = low;
        if carry {
            self.cycles_high = self.cycles_high.wrapping_add(1);
        }
    }

    /// Runs one instruction, or takes an interrupt (7 cycles), or lets one cycle go by while the
    /// CPU waits, is stopped or jammed; returns the cycles. Always inlined: the machine calls it
    /// from one loop.
    #[inline(always)]
    pub fn step<B: Bus>(&mut self, bus: &mut B) -> u32 {
        let cycles = self.step_uncounted(bus);
        self.count(cycles);
        cycles
    }

    /// The shared bus already keeps elapsed time for each access. It commits
    /// that time to the CPU in one addition at the end of the slice.
    #[inline(always)]
    pub(crate) fn step_uncounted<B: Bus>(&mut self, bus: &mut B) -> u32 {
        if self.attention
            && let Some(cycles) = self.attend(bus)
        {
            return cycles;
        }
        self.execute(bus, |_, _| None)
    }

    /// The fixed-ROM loop can batch two read-only loops. Check only in
    /// the handlers for their first opcodes, after servicing interrupts.
    /// A stopped CPU needs no further steps until reset.
    #[inline(always)]
    pub(crate) fn step_with_scan<B: Bus>(
        &mut self,
        bus: &mut B,
        scan: impl FnOnce(&mut Self, &mut B) -> Option<u32>,
    ) -> Option<u32> {
        if self.attention {
            if matches!(self.state, State::Stopped | State::Jammed) {
                return None;
            }
            if let Some(cycles) = self.attend(bus) {
                return Some(cycles);
            }
        }
        Some(self.execute(bus, scan))
    }

    /// Before an instruction, when something may need it: a halt, the interrupts, the I flag's
    /// late change. The step's cycles if it is not an instruction.
    #[inline(never)]
    fn attend<B: Bus>(&mut self, bus: &mut B) -> Option<u32> {
        match self.state {
            State::Running => {}
            State::Waiting => {
                if self.nmi_pending || self.irq {
                    self.state = State::Running;
                } else {
                    return Some(1);
                }
            }
            State::Stopped | State::Jammed => return Some(1),
        }
        let masked = self.seen_i;
        self.seen_i = self.i;
        let cycles = if self.nmi_pending {
            self.nmi_pending = false;
            Some(self.interrupt(bus, VECTOR_NMI))
        } else if self.irq && !masked {
            if self.irq_hold {
                self.irq = false;
                self.irq_hold = false;
            }
            Some(self.interrupt(bus, VECTOR_IRQ))
        } else {
            None
        };
        self.update_attention();
        cycles
    }

    /// An interrupt's entry: the opcode fetched and dropped, a dummy read, the return address
    /// and the flags (B clear) pushed, I set (D cleared on the CMOS), the vector read.
    fn interrupt<B: Bus>(&mut self, bus: &mut B, vector: u16) -> u32 {
        bus.fetch(self.pc & M::ADDRESS_MASK);
        Self::dummy(bus, self.pc);
        self.push(bus, (self.pc >> 8) as u8);
        self.push(bus, self.pc as u8);
        self.push(bus, self.p() & !FLAG_B);
        self.i = true;
        self.seen_i = true;
        if M::CMOS {
            self.d = false;
        }
        self.pc = Self::read16(bus, vector);
        7
    }
}

impl<M: Model, B: Bus> super::Cpu<B> for Cpu<M> {
    #[inline(always)]
    fn step(&mut self, bus: &mut B) -> Result<u32, Halt> {
        Ok(Cpu::step(self, bus))
    }
}

#[cfg(test)]
mod tests;
