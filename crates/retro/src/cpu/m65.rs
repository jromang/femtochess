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

use std::fmt;
use std::marker::PhantomData;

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

/// A member of the family: its instruction set and timing, by MAME's tables.
pub trait Model: Clone + Copy + fmt::Debug + PartialEq + Eq + Default + 'static {
    /// MAME's device.
    const NAME: &'static str;
    /// A CMOS 65C02: its instructions, NOPs for the undefined opcodes, its read-modify-write
    /// cycles, its decimal mode, D cleared by interrupts.
    const CMOS: bool;
    /// RMB, SMB, BBR, BBS.
    const BIT_INSTRUCTIONS: bool;
    /// WAI and STP.
    const WAIT_STOP: bool;
    /// The W65C02S's dummy accesses (an indexed mode's extra cycle reads the last operand byte
    /// again) and its read-modify-write `abs,X` in 6 cycles plus a page crossing.
    const WDC: bool;
    /// The address lines.
    const ADDRESS_MASK: u16;
}

/// MOS Technology's NMOS 6502 (MAME's `m6502`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct M6502;

impl Model for M6502 {
    const NAME: &'static str = "m6502";
    const CMOS: bool = false;
    const BIT_INSTRUCTIONS: bool = false;
    const WAIT_STOP: bool = false;
    const WDC: bool = false;
    const ADDRESS_MASK: u16 = 0xffff;
}

/// The 6504: a 6502 with 13 address lines (and no NMI or SO pin), MAME's `m6504`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct M6504;

impl Model for M6504 {
    const NAME: &'static str = "m6504";
    const CMOS: bool = false;
    const BIT_INSTRUCTIONS: bool = false;
    const WAIT_STOP: bool = false;
    const WDC: bool = false;
    const ADDRESS_MASK: u16 = 0x1fff;
}

/// GTE's G65SC02 (and G65SC102): MAME's `g65sc02`, the `w65c02` table.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct G65sc02;

impl Model for G65sc02 {
    const NAME: &'static str = "g65sc02";
    const CMOS: bool = true;
    const BIT_INSTRUCTIONS: bool = false;
    const WAIT_STOP: bool = false;
    const WDC: bool = false;
    const ADDRESS_MASK: u16 = 0xffff;
}

/// WDC's W65C02 as MAME has it (`w65c02`): the CMOS instructions without the bit instructions.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct W65c02;

impl Model for W65c02 {
    const NAME: &'static str = "w65c02";
    const CMOS: bool = true;
    const BIT_INSTRUCTIONS: bool = false;
    const WAIT_STOP: bool = false;
    const WDC: bool = false;
    const ADDRESS_MASK: u16 = 0xffff;
}

/// Rockwell's R65C02 (and R65C102, R65C112): MAME's `r65c02`, with the bit instructions and WAI
/// and STP.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct R65c02;

impl Model for R65c02 {
    const NAME: &'static str = "r65c02";
    const CMOS: bool = true;
    const BIT_INSTRUCTIONS: bool = true;
    const WAIT_STOP: bool = true;
    const WDC: bool = false;
    const ADDRESS_MASK: u16 = 0xffff;
}

/// WDC's W65C02S: MAME's `w65c02s`, the R65C02's instructions with WDC's dummy accesses.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct W65c02s;

impl Model for W65c02s {
    const NAME: &'static str = "w65c02s";
    const CMOS: bool = true;
    const BIT_INSTRUCTIONS: bool = true;
    const WAIT_STOP: bool = true;
    const WDC: bool = true;
    const ADDRESS_MASK: u16 = 0xffff;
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

    /// LDA abs,X / EOR abs,X / BNE exit / DEX / BPL loop. The caller
    /// supplies side-effect-free ROM at PC and linear RAM at address zero.
    /// Leave mismatches, page crossings and partial iterations to step.
    #[inline(never)]
    pub(crate) fn compare_ram(&mut self, code: &[u8], ram: &[u8], left: u32) -> Option<(u32, u32)> {
        let &[0xbd, al, ah, 0x5d, bl, bh, 0xd0, _, 0xca, 0x10, 0xf5, ..] = code else {
            return None;
        };
        if self.attention
            || self.pc as u8 > 244
            || self.x > 128
            || al.max(bl).checked_add(self.x).is_none()
        {
            return None;
        }
        // 4 + 4 + 2 + 2 + 3 clocks, one less on the last BPL.
        let n = (left / 15).min(u32::from(self.x) + 1) as usize;
        let window = |lo, hi| {
            let end = usize::from(u16::from_le_bytes([lo, hi])) + usize::from(self.x) + 1;
            ram.get(end - n..end)
        };
        let a = window(al, ah)?;
        let b = window(bl, bh)?;
        let matched = a.iter().zip(b).rev().take_while(|(a, b)| a == b).count();
        if matched == 0 {
            return None;
        }
        self.a = 0;
        self.x = self.x.wrapping_sub(matched as u8);
        self.nz(self.x);
        let done = self.x == 0xff;
        if done {
            self.pc += 11;
        }
        Some((15 * matched as u32 - u32::from(done), 5 * matched as u32))
    }

    /// Whole iterations of two read-only loops on a board with periodic NMI.
    /// PC stays at the loop head. The ordinary interpreter handles exits,
    /// partial iterations, pending interrupts and reads outside linear RAM.
    #[inline(never)]
    pub(crate) fn scan_ram(&mut self, code: &[u8], ram: &[u8], left: u32) -> Option<(u32, u32)> {
        // The opcode fetch already advanced PC by one.
        let head = self.pc.wrapping_sub(1);
        match *code {
            // LDA zp / BMI exit / LDA zp / BMI loop.
            [0xa5, a, 0x30, _, 0xa5, b, 0x30, 0xf8, ..] => {
                let value = *ram.get(b as usize)?;
                if *ram.get(a as usize)? >= 0x80 || value < 0x80 {
                    return None;
                }
                let cost = 11 + u32::from(head as u8 >= 248);
                let count = left / cost;
                if count == 0 {
                    return None;
                }
                self.lda(value);
                Some((count * cost, count * 4))
            }
            // INY / LDA (zp),Y / BMI exit / CMP zp / BMI loop.
            [0xc8, 0xb1, zp, 0x30, _, 0xc5, bound, 0x30, 0xf7, ..] => {
                let base = u16::from_le_bytes([
                    *ram.get(zp as usize)?,
                    *ram.get(zp.wrapping_add(1) as usize)?,
                ]);
                let bound = *ram.get(bound as usize)?;
                let cost = 15 + u32::from(head as u8 >= 247);
                let mut elapsed = 0;
                let mut count = 0;
                loop {
                    let y = self.y.wrapping_add(1);
                    let addr = base.wrapping_add(u16::from(y));
                    let next = elapsed + cost + u32::from((addr ^ base) >> 8 != 0);
                    if next > left {
                        break;
                    }
                    let Some(&v) = ram.get(addr as usize) else {
                        break;
                    };
                    if v >= 0x80 || v.wrapping_sub(bound) < 0x80 {
                        break;
                    }
                    self.y = y;
                    self.a = v;
                    self.cmp(bound);
                    elapsed = next;
                    count += 5;
                }
                (count != 0).then_some((elapsed, count))
            }
            _ => None,
        }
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

    // ---- Bus ----

    #[inline(always)]
    fn read<B: Bus>(bus: &mut B, address: u16) -> u8 {
        bus.read(address & M::ADDRESS_MASK)
    }

    #[inline(always)]
    fn write<B: Bus>(bus: &mut B, address: u16, value: u8) {
        bus.write(address & M::ADDRESS_MASK, value);
    }

    #[inline(always)]
    fn dummy<B: Bus>(bus: &mut B, address: u16) {
        bus.dummy_read(address & M::ADDRESS_MASK);
    }

    #[inline(always)]
    fn dummy_write<B: Bus>(bus: &mut B, address: u16, value: u8) {
        bus.dummy_write(address & M::ADDRESS_MASK, value);
    }

    fn read16<B: Bus>(bus: &mut B, address: u16) -> u16 {
        let low = Self::read(bus, address);
        let high = Self::read(bus, address.wrapping_add(1));
        u16::from_le_bytes([low, high])
    }

    /// The next instruction byte.
    #[inline(always)]
    fn arg<B: Bus>(&mut self, bus: &mut B) -> u8 {
        let value = bus.fetch_arg(self.pc & M::ADDRESS_MASK);
        self.pc = self.pc.wrapping_add(1);
        value
    }

    /// A dummy read of the next instruction byte (an implied instruction's second cycle).
    #[inline(always)]
    fn dummy_pc<B: Bus>(&self, bus: &mut B) {
        Self::dummy(bus, self.pc);
    }

    #[inline(always)]
    fn push<B: Bus>(&mut self, bus: &mut B, value: u8) {
        Self::write(bus, 0x0100 | u16::from(self.s), value);
        self.s = self.s.wrapping_sub(1);
    }

    #[inline(always)]
    fn pull<B: Bus>(&mut self, bus: &mut B) -> u8 {
        self.s = self.s.wrapping_add(1);
        Self::read(bus, 0x0100 | u16::from(self.s))
    }

    /// A pull's first two cycles: the next instruction byte, then the stack (the W65C02S reads
    /// the instruction byte again).
    #[inline(always)]
    fn before_pull<B: Bus>(&self, bus: &mut B) {
        self.dummy_pc(bus);
        if M::WDC {
            self.dummy_pc(bus);
        } else {
            Self::dummy(bus, 0x0100 | u16::from(self.s));
        }
    }

    // ---- Addressing ----

    #[inline(always)]
    fn zp<B: Bus>(&mut self, bus: &mut B) -> u16 {
        u16::from(self.arg(bus))
    }

    #[inline(always)]
    fn abs<B: Bus>(&mut self, bus: &mut B) -> u16 {
        let address = self.pc;
        self.pc = address.wrapping_add(2);
        bus.fetch_pair(
            address & M::ADDRESS_MASK,
            address.wrapping_add(1) & M::ADDRESS_MASK,
        )
    }

    /// `zp,X` or `zp,Y`: the base read first (the W65C02S reads the operand again).
    #[inline(always)]
    fn zp_indexed<B: Bus>(&mut self, bus: &mut B, index: u8) -> u16 {
        let base = self.arg(bus);
        if M::WDC {
            Self::dummy(bus, self.pc.wrapping_sub(1));
        } else {
            Self::dummy(bus, u16::from(base));
        }
        u16::from(base.wrapping_add(index))
    }

    /// The extra cycle of an index added to `high:low`: the address with the low byte carried
    /// but not the high one (the W65C02S reads the last operand byte again).
    #[inline(always)]
    fn fix_up<B: Bus>(&self, bus: &mut B, high: u8, sum: u16) {
        if M::WDC {
            Self::dummy(bus, self.pc.wrapping_sub(1));
        } else {
            Self::dummy(bus, (u16::from(high) << 8) | (sum & 0xff));
        }
    }

    /// `abs,X` or `abs,Y`: the address, and 1 if the index crossed a page. The extra cycle is
    /// there when a page is crossed, always when `ALWAYS` (stores, read-modify-writes).
    #[inline(always)]
    fn abs_indexed<const ALWAYS: bool, B: Bus>(&mut self, bus: &mut B, index: u8) -> (u16, u32) {
        let [low, high] = self.abs(bus).to_le_bytes();
        let sum = u16::from(low) + u16::from(index);
        let crossed = u32::from(sum >> 8);
        if ALWAYS || crossed != 0 {
            self.fix_up(bus, high, sum);
        }
        ((u16::from(high) << 8).wrapping_add(sum), crossed)
    }

    /// `(zp,X)`.
    #[inline(always)]
    fn izx<B: Bus>(&mut self, bus: &mut B) -> u16 {
        let pointer = self.arg(bus);
        if M::WDC {
            Self::dummy(bus, self.pc.wrapping_sub(1));
        } else {
            Self::dummy(bus, u16::from(pointer));
        }
        let pointer = pointer.wrapping_add(self.x);
        let low = Self::read(bus, u16::from(pointer));
        let high = Self::read(bus, u16::from(pointer.wrapping_add(1)));
        u16::from_le_bytes([low, high])
    }

    /// `(zp),Y`: the address, and 1 if the index crossed a page (the extra cycle always there
    /// when `ALWAYS`).
    #[inline(always)]
    fn izy<const ALWAYS: bool, B: Bus>(&mut self, bus: &mut B) -> (u16, u32) {
        let pointer = self.arg(bus);
        let low = Self::read(bus, u16::from(pointer));
        let high = Self::read(bus, u16::from(pointer.wrapping_add(1)));
        let sum = u16::from(low) + u16::from(self.y);
        let crossed = u32::from(sum >> 8);
        if ALWAYS || crossed != 0 {
            self.fix_up(bus, high, sum);
        }
        ((u16::from(high) << 8).wrapping_add(sum), crossed)
    }

    /// `(zp)`, CMOS.
    #[inline(always)]
    fn zpi<B: Bus>(&mut self, bus: &mut B) -> u16 {
        let pointer = self.arg(bus);
        let low = Self::read(bus, u16::from(pointer));
        let high = Self::read(bus, u16::from(pointer.wrapping_add(1)));
        u16::from_le_bytes([low, high])
    }

    /// A read's operand in mode `MODE`, and the instruction's cycles.
    #[inline(always)]
    fn operand<const MODE: u8, B: Bus>(&mut self, bus: &mut B) -> (u8, u32) {
        match MODE {
            IMM => (self.arg(bus), 2),
            ZP => {
                let address = self.zp(bus);
                (Self::read(bus, address), 3)
            }
            ZPX => {
                let address = self.zp_indexed(bus, self.x);
                (Self::read(bus, address), 4)
            }
            ZPY => {
                let address = self.zp_indexed(bus, self.y);
                (Self::read(bus, address), 4)
            }
            ABS => {
                let address = self.abs(bus);
                (Self::read(bus, address), 4)
            }
            ABX => {
                let (address, crossed) = self.abs_indexed::<false, B>(bus, self.x);
                (Self::read(bus, address), 4 + crossed)
            }
            ABY => {
                let (address, crossed) = self.abs_indexed::<false, B>(bus, self.y);
                (Self::read(bus, address), 4 + crossed)
            }
            IZX => {
                let address = self.izx(bus);
                (Self::read(bus, address), 6)
            }
            IZY => {
                let (address, crossed) = self.izy::<false, B>(bus);
                (Self::read(bus, address), 5 + crossed)
            }
            _ => {
                let address = self.zpi(bus);
                (Self::read(bus, address), 5)
            }
        }
    }

    /// A read in mode `MODE`, then `f`; the cycles.
    #[inline(always)]
    fn load<const MODE: u8, B: Bus>(&mut self, bus: &mut B, f: impl FnOnce(&mut Self, u8)) -> u32 {
        let (value, cycles) = self.operand::<MODE, B>(bus);
        f(self, value);
        cycles
    }

    /// A write in mode `MODE`; the cycles.
    #[inline(always)]
    fn store<const MODE: u8, B: Bus>(&mut self, bus: &mut B, value: u8) -> u32 {
        let (address, cycles) = match MODE {
            ZP => (self.zp(bus), 3),
            ZPX => (self.zp_indexed(bus, self.x), 4),
            ZPY => (self.zp_indexed(bus, self.y), 4),
            ABS => (self.abs(bus), 4),
            ABX => (self.abs_indexed::<true, B>(bus, self.x).0, 5),
            ABY => (self.abs_indexed::<true, B>(bus, self.y).0, 5),
            IZX => (self.izx(bus), 6),
            IZY => (self.izy::<true, B>(bus).0, 6),
            _ => (self.zpi(bus), 5),
        };
        Self::write(bus, address, value);
        cycles
    }

    /// Reads, changes and writes back the byte at `address`: the NMOS writes the unchanged byte
    /// first, the CMOS reads `cmos_dummy`.
    #[inline(always)]
    fn modify_at<B: Bus>(
        &mut self,
        bus: &mut B,
        address: u16,
        cmos_dummy: u16,
        f: impl FnOnce(&mut Self, u8) -> u8,
    ) {
        let value = Self::read(bus, address);
        if M::CMOS {
            Self::dummy(bus, cmos_dummy);
        } else {
            Self::dummy_write(bus, address, value);
        }
        let result = f(self, value);
        Self::write(bus, address, result);
    }

    /// A read-modify-write in mode `MODE`; the cycles.
    #[inline(always)]
    fn modify<const MODE: u8, B: Bus>(
        &mut self,
        bus: &mut B,
        f: impl FnOnce(&mut Self, u8) -> u8,
    ) -> u32 {
        let (address, cycles, cmos_dummy) = match MODE {
            ZP => {
                let address = self.zp(bus);
                let dummy = if M::WDC {
                    (address + 1) & 0xff
                } else {
                    address
                };
                (address, 5, dummy)
            }
            ZPX => {
                let address = self.zp_indexed(bus, self.x);
                let dummy = if M::WDC {
                    (address + 1) & 0xff
                } else {
                    address
                };
                (address, 6, dummy)
            }
            ABS => {
                let address = self.abs(bus);
                (address, 6, address)
            }
            ABX => {
                if M::WDC {
                    let (address, crossed) = self.abs_indexed::<false, B>(bus, self.x);
                    (address, 6 + crossed, address.wrapping_add(1))
                } else {
                    let (address, _) = self.abs_indexed::<true, B>(bus, self.x);
                    (address, 7, address)
                }
            }
            // The NMOS's undocumented modes.
            ABY => {
                let (address, _) = self.abs_indexed::<true, B>(bus, self.y);
                (address, 7, address)
            }
            IZX => {
                let address = self.izx(bus);
                (address, 8, address)
            }
            _ => {
                let (address, _) = self.izy::<true, B>(bus);
                (address, 8, address)
            }
        };
        self.modify_at(bus, address, cmos_dummy, f);
        cycles
    }

    // ---- Operations ----

    #[inline(always)]
    fn nz(&mut self, value: u8) {
        self.n = value;
        self.z = value;
    }

    #[inline(always)]
    fn ora(&mut self, value: u8) {
        self.a |= value;
        self.nz(self.a);
    }

    #[inline(always)]
    fn and(&mut self, value: u8) {
        self.a &= value;
        self.nz(self.a);
    }

    #[inline(always)]
    fn eor(&mut self, value: u8) {
        self.a ^= value;
        self.nz(self.a);
    }

    #[inline(always)]
    fn lda(&mut self, value: u8) {
        self.a = value;
        self.nz(value);
    }

    #[inline(always)]
    fn ldx(&mut self, value: u8) {
        self.x = value;
        self.nz(value);
    }

    #[inline(always)]
    fn ldy(&mut self, value: u8) {
        self.y = value;
        self.nz(value);
    }

    #[inline(always)]
    fn compare(&mut self, register: u8, value: u8) {
        self.nz(register.wrapping_sub(value));
        self.c = register >= value;
    }

    #[inline(always)]
    fn cmp(&mut self, value: u8) {
        self.compare(self.a, value);
    }

    #[inline(always)]
    fn cpx(&mut self, value: u8) {
        self.compare(self.x, value);
    }

    #[inline(always)]
    fn cpy(&mut self, value: u8) {
        self.compare(self.y, value);
    }

    #[inline(always)]
    fn bit(&mut self, value: u8) {
        self.z = self.a & value;
        self.n = value;
        self.v = value << 1;
    }

    #[inline(always)]
    fn asl(&mut self, value: u8) -> u8 {
        self.c = value & 0x80 != 0;
        let result = value << 1;
        self.nz(result);
        result
    }

    #[inline(always)]
    fn lsr(&mut self, value: u8) -> u8 {
        self.c = value & 1 != 0;
        let result = value >> 1;
        self.nz(result);
        result
    }

    #[inline(always)]
    fn rol(&mut self, value: u8) -> u8 {
        let result = (value << 1) | u8::from(self.c);
        self.c = value & 0x80 != 0;
        self.nz(result);
        result
    }

    #[inline(always)]
    fn ror(&mut self, value: u8) -> u8 {
        let result = (value >> 1) | (u8::from(self.c) << 7);
        self.c = value & 1 != 0;
        self.nz(result);
        result
    }

    #[inline(always)]
    fn inc(&mut self, value: u8) -> u8 {
        let result = value.wrapping_add(1);
        self.nz(result);
        result
    }

    #[inline(always)]
    fn dec(&mut self, value: u8) -> u8 {
        let result = value.wrapping_sub(1);
        self.nz(result);
        result
    }

    /// Binary addition with carry (SBC adds the complement).
    #[inline(always)]
    fn add(&mut self, value: u8) {
        let a = self.a;
        let sum = u16::from(a) + u16::from(value) + u16::from(self.c);
        let result = sum as u8;
        self.v = !(a ^ value) & (a ^ result);
        self.c = sum > 0xff;
        self.a = result;
        self.nz(result);
    }

    /// ADC as the NMOS runs it (decimal mode with its flags).
    #[inline(always)]
    fn adc_nmos(&mut self, value: u8) {
        if self.d {
            self.adc_decimal(value);
        } else {
            self.add(value);
        }
    }

    /// SBC as the NMOS runs it.
    #[inline(always)]
    fn sbc_nmos(&mut self, value: u8) {
        if self.d {
            self.sbc_decimal_nmos(value);
        } else {
            self.add(!value);
        }
    }

    /// MAME's `do_adc_d`: A and C decimal; Z from the binary sum; N and V from the intermediate
    /// high digit.
    #[inline(never)]
    fn adc_decimal(&mut self, value: u8) {
        let a = self.a;
        let carry = u8::from(self.c);
        let mut low = (a & 15) + (value & 15) + carry;
        if low > 9 {
            low += 6;
        }
        let mut high = (a >> 4) + (value >> 4) + u8::from(low > 15);
        let binary = a.wrapping_add(value).wrapping_add(carry);
        self.z = binary;
        self.n = if binary == 0 { 0 } else { (high & 8) << 4 };
        self.v = !(a ^ value) & (a ^ (high << 4));
        if high > 9 {
            high += 6;
        }
        self.c = high > 15;
        self.a = (high << 4) | (low & 15);
    }

    /// MAME's `do_sbc_d`: A decimal, the flags from the binary difference.
    #[inline(never)]
    fn sbc_decimal_nmos(&mut self, value: u8) {
        let a = self.a;
        let borrow = u8::from(!self.c);
        let difference = u16::from(a)
            .wrapping_sub(u16::from(value))
            .wrapping_sub(u16::from(borrow));
        let mut low = (a & 15).wrapping_sub(value & 15).wrapping_sub(borrow);
        let mut high = (a >> 4)
            .wrapping_sub(value >> 4)
            .wrapping_sub(u8::from((low as i8) < 0));
        let binary = difference as u8;
        self.nz(binary);
        self.v = (a ^ value) & (a ^ binary);
        self.c = difference & 0xff00 == 0;
        if (low as i8) < 0 {
            low = low.wrapping_sub(6);
        }
        if (high as i8) < 0 {
            high = high.wrapping_sub(6);
        }
        self.a = (high << 4) | (low & 15);
    }

    /// MAME's `do_sbc_cd`: the CMOS's decimal subtraction (N and Z set after).
    #[inline(never)]
    fn sbc_decimal_cmos(&mut self, value: u8) {
        let a = self.a;
        let borrow = u8::from(!self.c);
        let difference = u16::from(a)
            .wrapping_sub(u16::from(value))
            .wrapping_sub(u16::from(borrow));
        let low = (a & 15).wrapping_sub(value & 15).wrapping_sub(borrow);
        let high = (a >> 4)
            .wrapping_sub(value >> 4)
            .wrapping_sub(u8::from((low as i8) < 0));
        self.v = (a ^ value) & (a ^ difference as u8);
        self.c = difference & 0xff00 == 0;
        let mut result = (high << 4) | (low & 15);
        if (low as i8) < 0 {
            result = result.wrapping_sub(6);
        }
        if (high as i8) < 0 {
            result = result.wrapping_sub(0x60);
        }
        self.a = result;
    }

    /// ADC in mode `MODE`: the CMOS takes a cycle more in decimal mode (its N and Z then set
    /// from the result).
    #[inline(always)]
    fn adc<const MODE: u8, B: Bus>(&mut self, bus: &mut B) -> u32 {
        let (value, cycles) = self.operand::<MODE, B>(bus);
        if !self.d {
            self.add(value);
            cycles
        } else if M::CMOS {
            self.adc_decimal(value);
            self.nz(self.a);
            self.decimal_cycle::<MODE, B>(bus);
            cycles + 1
        } else {
            self.adc_decimal(value);
            cycles
        }
    }

    /// SBC in mode `MODE`.
    #[inline(always)]
    fn sbc<const MODE: u8, B: Bus>(&mut self, bus: &mut B) -> u32 {
        let (value, cycles) = self.operand::<MODE, B>(bus);
        if !self.d {
            self.add(!value);
            cycles
        } else if M::CMOS {
            self.sbc_decimal_cmos(value);
            self.nz(self.a);
            self.decimal_cycle::<MODE, B>(bus);
            cycles + 1
        } else {
            self.sbc_decimal_nmos(value);
            cycles
        }
    }

    /// The CMOS's decimal cycle: a dummy read of the next instruction byte (the W65C02S's own
    /// indexed modes read the last operand byte again).
    #[inline(always)]
    fn decimal_cycle<const MODE: u8, B: Bus>(&self, bus: &mut B) {
        if M::WDC && wdc_late(MODE) {
            Self::dummy(bus, self.pc.wrapping_sub(1));
        } else {
            self.dummy_pc(bus);
        }
    }

    /// A conditional branch; the cycles.
    #[inline(always)]
    fn branch<B: Bus>(&mut self, bus: &mut B, taken: bool) -> u32 {
        let offset = self.arg(bus);
        if !taken {
            return 2;
        }
        2 + self.jump_relative(bus, offset)
    }

    /// A taken branch's extra cycles: the next byte read, then the target with the low byte
    /// carried but not the high one if a page is crossed.
    #[inline(always)]
    fn jump_relative<B: Bus>(&mut self, bus: &mut B, offset: u8) -> u32 {
        self.dummy_pc(bus);
        let target = self.pc.wrapping_add(offset as i8 as u16);
        let crossed = (target ^ self.pc) >> 8 != 0;
        if crossed {
            Self::dummy(bus, (self.pc & 0xff00) | (target & 0x00ff));
        }
        self.pc = target;
        1 + u32::from(crossed)
    }

    /// BBR and BBS: branches if bit `bit` of a zero page byte is `set`.
    #[inline(always)]
    fn branch_on_bit<B: Bus>(&mut self, bus: &mut B, bit: u8, set: bool) -> u32 {
        let address = self.zp(bus);
        let value = Self::read(bus, address);
        Self::dummy(bus, address);
        let offset = self.arg(bus);
        if (value >> bit) & 1 != u8::from(set) {
            return 5;
        }
        5 + self.jump_relative(bus, offset)
    }

    /// RMB and SMB: the zero page byte changed by `f`.
    #[inline(always)]
    fn modify_bit<B: Bus>(&mut self, bus: &mut B, f: impl FnOnce(u8) -> u8) -> u32 {
        let address = self.zp(bus);
        self.modify_at(bus, address, address, |_, value| f(value));
        5
    }

    /// TSB: Z from A AND the byte, A's bits set in it.
    #[inline(always)]
    fn tsb(&mut self, value: u8) -> u8 {
        self.z = self.a & value;
        value | self.a
    }

    /// TRB: Z from A AND the byte, A's bits cleared in it.
    #[inline(always)]
    fn trb(&mut self, value: u8) -> u8 {
        self.z = self.a & value;
        value & !self.a
    }

    /// An implied instruction of 2 cycles: the next byte read.
    #[inline(always)]
    fn implied<B: Bus>(&mut self, bus: &mut B, f: impl FnOnce(&mut Self)) -> u32 {
        self.dummy_pc(bus);
        f(self);
        2
    }

    /// CLI, SEI, PLP: the I flag as the interrupts see it changes after the next look.
    #[inline(always)]
    fn set_i_late(&mut self, i: bool) {
        self.i = i;
        self.update_attention();
    }

    fn php<B: Bus>(&mut self, bus: &mut B) -> u32 {
        self.dummy_pc(bus);
        self.push(bus, self.p());
        3
    }

    fn plp<B: Bus>(&mut self, bus: &mut B) -> u32 {
        self.before_pull(bus);
        let p = self.pull(bus);
        let seen = self.seen_i;
        self.set_flags(p);
        self.seen_i = seen;
        self.update_attention();
        4
    }

    #[inline(always)]
    fn push_register<B: Bus>(&mut self, bus: &mut B, value: u8) -> u32 {
        self.dummy_pc(bus);
        self.push(bus, value);
        3
    }

    #[inline(always)]
    fn pull_register<B: Bus>(&mut self, bus: &mut B) -> u8 {
        self.before_pull(bus);
        let value = self.pull(bus);
        self.nz(value);
        value
    }

    fn brk<B: Bus>(&mut self, bus: &mut B) -> u32 {
        self.dummy_pc(bus);
        self.pc = self.pc.wrapping_add(1);
        self.push(bus, (self.pc >> 8) as u8);
        self.push(bus, self.pc as u8);
        self.push(bus, self.p());
        self.i = true;
        self.seen_i = true;
        if M::CMOS {
            self.d = false;
        }
        self.update_attention();
        self.pc = Self::read16(bus, VECTOR_IRQ);
        7
    }

    fn rti<B: Bus>(&mut self, bus: &mut B) -> u32 {
        self.dummy_pc(bus);
        if !M::WDC {
            Self::dummy(bus, 0x0100 | u16::from(self.s));
        }
        let p = self.pull(bus);
        self.set_flags(p);
        self.seen_i = self.i;
        self.update_attention();
        let low = self.pull(bus);
        let high = self.pull(bus);
        if M::WDC {
            self.dummy_pc(bus);
        }
        self.pc = u16::from_le_bytes([low, high]);
        6
    }

    #[inline(always)]
    fn rts<B: Bus>(&mut self, bus: &mut B) -> u32 {
        self.before_pull(bus);
        let low = self.pull(bus);
        let high = self.pull(bus);
        if M::WDC {
            self.dummy_pc(bus);
            self.pc = u16::from_le_bytes([low, high]);
        } else {
            self.pc = u16::from_le_bytes([low, high]);
            self.dummy_pc(bus);
        }
        self.pc = self.pc.wrapping_add(1);
        6
    }

    #[inline(always)]
    fn jsr<B: Bus>(&mut self, bus: &mut B) -> u32 {
        let low = self.arg(bus);
        Self::dummy(bus, 0x0100 | u16::from(self.s));
        self.push(bus, (self.pc >> 8) as u8);
        self.push(bus, self.pc as u8);
        let high = bus.fetch_arg(self.pc & M::ADDRESS_MASK);
        self.pc = u16::from_le_bytes([low, high]);
        6
    }

    #[inline(always)]
    fn jmp<B: Bus>(&mut self, bus: &mut B) -> u32 {
        let low = self.arg(bus);
        let high = bus.fetch_arg(self.pc & M::ADDRESS_MASK);
        self.pc = u16::from_le_bytes([low, high]);
        3
    }

    /// JMP (abs): the NMOS takes the high byte from the pointer's page; the CMOS a cycle more.
    fn jmp_indirect<B: Bus>(&mut self, bus: &mut B) -> u32 {
        let pointer = self.abs(bus);
        if M::WDC {
            Self::dummy(bus, self.pc.wrapping_sub(1));
        }
        let low = Self::read(bus, pointer);
        let next = (pointer & 0xff00) | (pointer.wrapping_add(1) & 0x00ff);
        if M::CMOS {
            if !M::WDC {
                Self::dummy(bus, next);
            }
            let high = Self::read(bus, pointer.wrapping_add(1));
            self.pc = u16::from_le_bytes([low, high]);
            6
        } else {
            let high = Self::read(bus, next);
            self.pc = u16::from_le_bytes([low, high]);
            5
        }
    }

    /// JMP (abs,X), CMOS.
    fn jmp_indexed_indirect<B: Bus>(&mut self, bus: &mut B) -> u32 {
        let (pointer, _) = self.abs_indexed::<true, B>(bus, self.x);
        self.pc = Self::read16(bus, pointer);
        6
    }

    /// The NMOS's KIL: a few reads, then locked up until a reset.
    fn kil<B: Bus>(&mut self, bus: &mut B) -> u32 {
        self.dummy_pc(bus);
        self.pc = self.pc.wrapping_add(1);
        Self::dummy(bus, 0xffff);
        Self::dummy(bus, 0xfffe);
        Self::dummy(bus, 0xfffe);
        self.state = State::Jammed;
        self.attention = true;
        5
    }

    /// WAI: waits for an interrupt line unless one is already active.
    fn wai<B: Bus>(&mut self, bus: &mut B) -> u32 {
        self.dummy_pc(bus);
        self.dummy_pc(bus);
        if !self.nmi_pending && !self.irq {
            self.state = State::Waiting;
            self.attention = true;
        }
        3
    }

    fn stp(&mut self) -> u32 {
        self.state = State::Stopped;
        self.attention = true;
        1
    }

    // ---- NOPs ----

    /// A NOP with an immediate operand: the operand read and ignored.
    #[inline(always)]
    fn nop_immediate<B: Bus>(&mut self, bus: &mut B) -> u32 {
        self.dummy_pc(bus);
        self.pc = self.pc.wrapping_add(1);
        2
    }

    /// A NOP reading a zero page byte.
    #[inline(always)]
    fn nop_zp<B: Bus>(&mut self, bus: &mut B) -> u32 {
        let address = self.zp(bus);
        Self::dummy(bus, address);
        3
    }

    #[inline(always)]
    fn nop_zpx<B: Bus>(&mut self, bus: &mut B) -> u32 {
        let address = self.zp_indexed(bus, self.x);
        Self::dummy(bus, address);
        4
    }

    /// The NMOS's NOP `abs,X`: 4 cycles, 5 across a page.
    fn nop_abx<B: Bus>(&mut self, bus: &mut B) -> u32 {
        let (address, crossed) = self.abs_indexed::<false, B>(bus, self.x);
        Self::dummy(bus, address);
        4 + crossed
    }

    /// The CMOS's NOP `abs,X` (0xDC, 0xFC): 4 cycles.
    fn nop_abx_cmos<B: Bus>(&mut self, bus: &mut B) -> u32 {
        if M::WDC {
            self.dummy_pc(bus);
            self.pc = self.pc.wrapping_add(1);
            self.dummy_pc(bus);
            self.dummy_pc(bus);
            self.pc = self.pc.wrapping_add(1);
        } else {
            let low = self.arg(bus);
            let high = self.arg(bus);
            let sum = u16::from(low) + u16::from(self.x);
            Self::dummy(bus, (u16::from(high) << 8) | (sum & 0xff));
        }
        4
    }

    /// The CMOS's 0x5C: 8 cycles.
    fn nop_5c<B: Bus>(&mut self, bus: &mut B) -> u32 {
        self.dummy_pc(bus);
        self.pc = self.pc.wrapping_add(1);
        self.dummy_pc(bus);
        self.pc = self.pc.wrapping_add(1);
        for _ in 0..5 {
            self.dummy_pc(bus);
        }
        8
    }

    // ---- NMOS undocumented ----

    /// SHA, SHX, SHY, SHS: `value` AND (the base's high byte + 1) written at the indexed address,
    /// whose high byte becomes that value when a page is crossed.
    #[inline(always)]
    fn store_high<B: Bus>(&mut self, bus: &mut B, base: u16, index: u8, value: u8) {
        let stored = value & ((base >> 8) as u8).wrapping_add(1);
        let address = base.wrapping_add(u16::from(index));
        let address = if (address ^ base) & 0xff00 != 0 {
            (address & 0x00ff) | (u16::from(stored) << 8)
        } else {
            address
        };
        Self::write(bus, address, stored);
    }

    /// The base of `abs,Y` or `abs,X` with its extra cycle, for the SH* stores.
    #[inline(always)]
    fn abs_base<B: Bus>(&mut self, bus: &mut B, index: u8) -> u16 {
        let low = self.arg(bus);
        let high = self.arg(bus);
        let sum = u16::from(low) + u16::from(index);
        self.fix_up(bus, high, sum);
        u16::from_le_bytes([low, high])
    }

    fn sha_izy<B: Bus>(&mut self, bus: &mut B) -> u32 {
        let pointer = self.arg(bus);
        let low = Self::read(bus, u16::from(pointer));
        let high = Self::read(bus, u16::from(pointer.wrapping_add(1)));
        let sum = u16::from(low) + u16::from(self.y);
        self.fix_up(bus, high, sum);
        let base = u16::from_le_bytes([low, high]);
        self.store_high(bus, base, self.y, self.a & self.x);
        6
    }

    /// ARR: AND, then ROR with the NMOS's odd flags (decimal mode its own).
    fn arr(&mut self, value: u8) {
        let a = self.a & value;
        let carry = u8::from(self.c) << 7;
        if self.d {
            let mut result = (a >> 1) | carry;
            self.nz(result);
            self.v = (result ^ a) << 1;
            if (a & 0x0f) >= 0x05 {
                result = (result.wrapping_add(6) & 0x0f) | (result & 0xf0);
            }
            self.c = (a & 0xf0) >= 0x50;
            if self.c {
                result = result.wrapping_add(0x60);
            }
            self.a = result;
        } else {
            let result = (a >> 1) | carry;
            self.nz(result);
            // C is bit 6, V bit 6 XOR bit 5.
            self.c = result & 0x40 != 0;
            self.v = ((result << 1) ^ (result << 2)) & 0x80;
            self.a = result;
        }
    }

    /// SBX (AXS): X = (A AND X) - value, C as a compare.
    fn sbx(&mut self, value: u8) {
        let x = self.x & self.a;
        self.c = x >= value;
        self.x = x.wrapping_sub(value);
        self.nz(self.x);
    }

    /// LAS as MAME runs it: A = value OR `$51`, X = `$FF`, N and Z from the value.
    fn las(&mut self, value: u8) {
        self.a = value | 0x51;
        self.x = 0xff;
        self.nz(value);
    }

    // ---- The instructions ----

    /// Runs the instruction at PC; returns its cycles. The opcodes are matched by exact values:
    /// one jump table.
    #[inline(always)]
    #[expect(clippy::too_many_lines, reason = "one arm for each group of opcodes")]
    fn execute<B: Bus>(
        &mut self,
        bus: &mut B,
        scan: impl FnOnce(&mut Self, &mut B) -> Option<u32>,
    ) -> u32 {
        let op = bus.fetch(self.pc & M::ADDRESS_MASK);
        self.pc = self.pc.wrapping_add(1);
        let cmos = M::CMOS;
        let bits = M::BIT_INSTRUCTIONS;
        match op {
            0x00 => self.brk(bus),
            0x01 => self.load::<IZX, B>(bus, Self::ora),
            0x02 => {
                if cmos {
                    self.nop_immediate(bus)
                } else {
                    self.kil(bus)
                }
            }
            0x03 => {
                if cmos {
                    1
                } else {
                    self.modify::<IZX, B>(bus, |cpu, m| {
                        let r = cpu.asl(m);
                        cpu.ora(r);
                        r
                    })
                }
            }
            0x04 => {
                if cmos {
                    self.modify::<ZP, B>(bus, Self::tsb)
                } else {
                    self.nop_zp(bus)
                }
            }
            0x05 => self.load::<ZP, B>(bus, Self::ora),
            0x06 => self.modify::<ZP, B>(bus, Self::asl),
            0x07 => {
                if bits {
                    self.modify_bit(bus, |m| m & !0x01)
                } else if cmos {
                    1
                } else {
                    self.modify::<ZP, B>(bus, Self::slo)
                }
            }
            0x08 => self.php(bus),
            0x09 => self.load::<IMM, B>(bus, Self::ora),
            0x0a => self.implied(bus, |cpu| cpu.a = cpu.asl(cpu.a)),
            0x0b => {
                if cmos {
                    1
                } else {
                    self.load::<IMM, B>(bus, Self::anc)
                }
            }
            0x0c => {
                if cmos {
                    self.modify::<ABS, B>(bus, Self::tsb)
                } else {
                    let address = self.abs(bus);
                    Self::dummy(bus, address);
                    4
                }
            }
            0x0d => self.load::<ABS, B>(bus, Self::ora),
            0x0e => self.modify::<ABS, B>(bus, Self::asl),
            0x0f => {
                if bits {
                    self.branch_on_bit(bus, 0, false)
                } else if cmos {
                    1
                } else {
                    self.modify::<ABS, B>(bus, Self::slo)
                }
            }
            0x10 => self.branch(bus, self.n & 0x80 == 0),
            0x11 => self.load::<IZY, B>(bus, Self::ora),
            0x12 => {
                if cmos {
                    self.load::<ZPI, B>(bus, Self::ora)
                } else {
                    self.kil(bus)
                }
            }
            0x13 => {
                if cmos {
                    1
                } else {
                    self.modify::<IZY, B>(bus, Self::slo)
                }
            }
            0x14 => {
                if cmos {
                    self.modify::<ZP, B>(bus, Self::trb)
                } else {
                    self.nop_zpx(bus)
                }
            }
            0x15 => self.load::<ZPX, B>(bus, Self::ora),
            0x16 => self.modify::<ZPX, B>(bus, Self::asl),
            0x17 => {
                if bits {
                    self.modify_bit(bus, |m| m & !0x02)
                } else if cmos {
                    1
                } else {
                    self.modify::<ZPX, B>(bus, Self::slo)
                }
            }
            0x18 => self.implied(bus, |cpu| cpu.c = false),
            0x19 => self.load::<ABY, B>(bus, Self::ora),
            0x1a => {
                if cmos {
                    self.implied(bus, |cpu| cpu.a = cpu.inc(cpu.a))
                } else {
                    self.implied(bus, |_| {})
                }
            }
            0x1b => {
                if cmos {
                    1
                } else {
                    self.modify::<ABY, B>(bus, Self::slo)
                }
            }
            0x1c => {
                if cmos {
                    self.modify::<ABS, B>(bus, Self::trb)
                } else {
                    self.nop_abx(bus)
                }
            }
            0x1d => self.load::<ABX, B>(bus, Self::ora),
            0x1e => self.modify::<ABX, B>(bus, Self::asl),
            0x1f => {
                if bits {
                    self.branch_on_bit(bus, 1, false)
                } else if cmos {
                    1
                } else {
                    self.modify::<ABX, B>(bus, Self::slo)
                }
            }
            0x20 => self.jsr(bus),
            0x21 => self.load::<IZX, B>(bus, Self::and),
            0x22 => {
                if cmos {
                    self.nop_immediate(bus)
                } else {
                    self.kil(bus)
                }
            }
            0x23 => {
                if cmos {
                    1
                } else {
                    self.modify::<IZX, B>(bus, Self::rla)
                }
            }
            0x24 => self.load::<ZP, B>(bus, Self::bit),
            0x25 => self.load::<ZP, B>(bus, Self::and),
            0x26 => self.modify::<ZP, B>(bus, Self::rol),
            0x27 => {
                if bits {
                    self.modify_bit(bus, |m| m & !0x04)
                } else if cmos {
                    1
                } else {
                    self.modify::<ZP, B>(bus, Self::rla)
                }
            }
            0x28 => self.plp(bus),
            0x29 => self.load::<IMM, B>(bus, Self::and),
            0x2a => self.implied(bus, |cpu| cpu.a = cpu.rol(cpu.a)),
            0x2b => {
                if cmos {
                    1
                } else {
                    self.load::<IMM, B>(bus, Self::anc)
                }
            }
            0x2c => self.load::<ABS, B>(bus, Self::bit),
            0x2d => self.load::<ABS, B>(bus, Self::and),
            0x2e => self.modify::<ABS, B>(bus, Self::rol),
            0x2f => {
                if bits {
                    self.branch_on_bit(bus, 2, false)
                } else if cmos {
                    1
                } else {
                    self.modify::<ABS, B>(bus, Self::rla)
                }
            }
            0x30 => self.branch(bus, self.n & 0x80 != 0),
            0x31 => self.load::<IZY, B>(bus, Self::and),
            0x32 => {
                if cmos {
                    self.load::<ZPI, B>(bus, Self::and)
                } else {
                    self.kil(bus)
                }
            }
            0x33 => {
                if cmos {
                    1
                } else {
                    self.modify::<IZY, B>(bus, Self::rla)
                }
            }
            0x34 => {
                if cmos {
                    self.load::<ZPX, B>(bus, Self::bit)
                } else {
                    self.nop_zpx(bus)
                }
            }
            0x35 => self.load::<ZPX, B>(bus, Self::and),
            0x36 => self.modify::<ZPX, B>(bus, Self::rol),
            0x37 => {
                if bits {
                    self.modify_bit(bus, |m| m & !0x08)
                } else if cmos {
                    1
                } else {
                    self.modify::<ZPX, B>(bus, Self::rla)
                }
            }
            0x38 => self.implied(bus, |cpu| cpu.c = true),
            0x39 => self.load::<ABY, B>(bus, Self::and),
            0x3a => {
                if cmos {
                    self.implied(bus, |cpu| cpu.a = cpu.dec(cpu.a))
                } else {
                    self.implied(bus, |_| {})
                }
            }
            0x3b => {
                if cmos {
                    1
                } else {
                    self.modify::<ABY, B>(bus, Self::rla)
                }
            }
            0x3c => {
                if cmos {
                    self.load::<ABX, B>(bus, Self::bit)
                } else {
                    self.nop_abx(bus)
                }
            }
            0x3d => self.load::<ABX, B>(bus, Self::and),
            0x3e => self.modify::<ABX, B>(bus, Self::rol),
            0x3f => {
                if bits {
                    self.branch_on_bit(bus, 3, false)
                } else if cmos {
                    1
                } else {
                    self.modify::<ABX, B>(bus, Self::rla)
                }
            }
            0x40 => self.rti(bus),
            0x41 => self.load::<IZX, B>(bus, Self::eor),
            0x42 => {
                if cmos {
                    self.nop_immediate(bus)
                } else {
                    self.kil(bus)
                }
            }
            0x43 => {
                if cmos {
                    1
                } else {
                    self.modify::<IZX, B>(bus, Self::sre)
                }
            }
            0x44 => self.nop_zp(bus),
            0x45 => self.load::<ZP, B>(bus, Self::eor),
            0x46 => self.modify::<ZP, B>(bus, Self::lsr),
            0x47 => {
                if bits {
                    self.modify_bit(bus, |m| m & !0x10)
                } else if cmos {
                    1
                } else {
                    self.modify::<ZP, B>(bus, Self::sre)
                }
            }
            0x48 => self.push_register(bus, self.a),
            0x49 => self.load::<IMM, B>(bus, Self::eor),
            0x4a => self.implied(bus, |cpu| cpu.a = cpu.lsr(cpu.a)),
            0x4b => {
                if cmos {
                    1
                } else {
                    self.load::<IMM, B>(bus, |cpu, m| cpu.a = cpu.lsr(cpu.a & m))
                }
            }
            0x4c => self.jmp(bus),
            0x4d => self.load::<ABS, B>(bus, Self::eor),
            0x4e => self.modify::<ABS, B>(bus, Self::lsr),
            0x4f => {
                if bits {
                    self.branch_on_bit(bus, 4, false)
                } else if cmos {
                    1
                } else {
                    self.modify::<ABS, B>(bus, Self::sre)
                }
            }
            0x50 => self.branch(bus, self.v & 0x80 == 0),
            0x51 => self.load::<IZY, B>(bus, Self::eor),
            0x52 => {
                if cmos {
                    self.load::<ZPI, B>(bus, Self::eor)
                } else {
                    self.kil(bus)
                }
            }
            0x53 => {
                if cmos {
                    1
                } else {
                    self.modify::<IZY, B>(bus, Self::sre)
                }
            }
            0x54 => self.nop_zpx(bus),
            0x55 => self.load::<ZPX, B>(bus, Self::eor),
            0x56 => self.modify::<ZPX, B>(bus, Self::lsr),
            0x57 => {
                if bits {
                    self.modify_bit(bus, |m| m & !0x20)
                } else if cmos {
                    1
                } else {
                    self.modify::<ZPX, B>(bus, Self::sre)
                }
            }
            0x58 => self.implied(bus, |cpu| cpu.set_i_late(false)),
            0x59 => self.load::<ABY, B>(bus, Self::eor),
            0x5a => {
                if cmos {
                    self.push_register(bus, self.y)
                } else {
                    self.implied(bus, |_| {})
                }
            }
            0x5b => {
                if cmos {
                    1
                } else {
                    self.modify::<ABY, B>(bus, Self::sre)
                }
            }
            0x5c => {
                if cmos {
                    self.nop_5c(bus)
                } else {
                    self.nop_abx(bus)
                }
            }
            0x5d => self.load::<ABX, B>(bus, Self::eor),
            0x5e => {
                if M::WDC {
                    // MAME's W65C02S reads the zero page byte after the operand here.
                    let (address, crossed) = self.abs_indexed::<false, B>(bus, self.x);
                    self.modify_at(bus, address, address.wrapping_add(1) & 0xff, Self::lsr);
                    6 + crossed
                } else {
                    self.modify::<ABX, B>(bus, Self::lsr)
                }
            }
            0x5f => {
                if bits {
                    self.branch_on_bit(bus, 5, false)
                } else if cmos {
                    1
                } else {
                    self.modify::<ABX, B>(bus, Self::sre)
                }
            }
            0x60 => self.rts(bus),
            0x61 => self.adc::<IZX, B>(bus),
            0x62 => {
                if cmos {
                    self.nop_immediate(bus)
                } else {
                    self.kil(bus)
                }
            }
            0x63 => {
                if cmos {
                    1
                } else {
                    self.modify::<IZX, B>(bus, Self::rra)
                }
            }
            0x64 => {
                if cmos {
                    self.store::<ZP, B>(bus, 0)
                } else {
                    self.nop_zp(bus)
                }
            }
            0x65 => self.adc::<ZP, B>(bus),
            0x66 => self.modify::<ZP, B>(bus, Self::ror),
            0x67 => {
                if bits {
                    self.modify_bit(bus, |m| m & !0x40)
                } else if cmos {
                    1
                } else {
                    self.modify::<ZP, B>(bus, Self::rra)
                }
            }
            0x68 => {
                let value = self.pull_register(bus);
                self.a = value;
                4
            }
            0x69 => self.adc::<IMM, B>(bus),
            0x6a => self.implied(bus, |cpu| cpu.a = cpu.ror(cpu.a)),
            0x6b => {
                if cmos {
                    1
                } else {
                    self.load::<IMM, B>(bus, Self::arr)
                }
            }
            0x6c => self.jmp_indirect(bus),
            0x6d => self.adc::<ABS, B>(bus),
            0x6e => self.modify::<ABS, B>(bus, Self::ror),
            0x6f => {
                if bits {
                    self.branch_on_bit(bus, 6, false)
                } else if cmos {
                    1
                } else {
                    self.modify::<ABS, B>(bus, Self::rra)
                }
            }
            0x70 => self.branch(bus, self.v & 0x80 != 0),
            0x71 => self.adc::<IZY, B>(bus),
            0x72 => {
                if cmos {
                    self.adc::<ZPI, B>(bus)
                } else {
                    self.kil(bus)
                }
            }
            0x73 => {
                if cmos {
                    1
                } else {
                    self.modify::<IZY, B>(bus, Self::rra)
                }
            }
            0x74 => {
                if cmos {
                    self.store::<ZPX, B>(bus, 0)
                } else {
                    self.nop_zpx(bus)
                }
            }
            0x75 => self.adc::<ZPX, B>(bus),
            0x76 => self.modify::<ZPX, B>(bus, Self::ror),
            0x77 => {
                if bits {
                    self.modify_bit(bus, |m| m & !0x80)
                } else if cmos {
                    1
                } else {
                    self.modify::<ZPX, B>(bus, Self::rra)
                }
            }
            0x78 => self.implied(bus, |cpu| cpu.set_i_late(true)),
            0x79 => self.adc::<ABY, B>(bus),
            0x7a => {
                if cmos {
                    let value = self.pull_register(bus);
                    self.y = value;
                    4
                } else {
                    self.implied(bus, |_| {})
                }
            }
            0x7b => {
                if cmos {
                    1
                } else {
                    self.modify::<ABY, B>(bus, Self::rra)
                }
            }
            0x7c => {
                if cmos {
                    self.jmp_indexed_indirect(bus)
                } else {
                    self.nop_abx(bus)
                }
            }
            0x7d => self.adc::<ABX, B>(bus),
            0x7e => self.modify::<ABX, B>(bus, Self::ror),
            0x7f => {
                if bits {
                    self.branch_on_bit(bus, 7, false)
                } else if cmos {
                    1
                } else {
                    self.modify::<ABX, B>(bus, Self::rra)
                }
            }
            0x80 => {
                if cmos {
                    let offset = self.arg(bus);
                    2 + self.jump_relative(bus, offset)
                } else {
                    self.nop_immediate(bus)
                }
            }
            0x81 => self.store::<IZX, B>(bus, self.a),
            0x82 => self.nop_immediate(bus),
            0x83 => {
                if cmos {
                    1
                } else {
                    self.store::<IZX, B>(bus, self.a & self.x)
                }
            }
            0x84 => self.store::<ZP, B>(bus, self.y),
            0x85 => self.store::<ZP, B>(bus, self.a),
            0x86 => self.store::<ZP, B>(bus, self.x),
            0x87 => {
                if bits {
                    self.modify_bit(bus, |m| m | 0x01)
                } else if cmos {
                    1
                } else {
                    self.store::<ZP, B>(bus, self.a & self.x)
                }
            }
            0x88 => self.implied(bus, |cpu| cpu.y = cpu.dec(cpu.y)),
            0x89 => {
                if cmos {
                    self.load::<IMM, B>(bus, |cpu, m| cpu.z = cpu.a & m)
                } else {
                    self.nop_immediate(bus)
                }
            }
            0x8a => self.implied(bus, |cpu| cpu.lda(cpu.x)),
            0x8b => {
                if cmos {
                    1
                } else {
                    self.load::<IMM, B>(bus, |cpu, m| cpu.lda(cpu.a & m & cpu.x))
                }
            }
            0x8c => self.store::<ABS, B>(bus, self.y),
            0x8d => self.store::<ABS, B>(bus, self.a),
            0x8e => self.store::<ABS, B>(bus, self.x),
            0x8f => {
                if bits {
                    self.branch_on_bit(bus, 0, true)
                } else if cmos {
                    1
                } else {
                    self.store::<ABS, B>(bus, self.a & self.x)
                }
            }
            0x90 => self.branch(bus, !self.c),
            0x91 => self.store::<IZY, B>(bus, self.a),
            0x92 => {
                if cmos {
                    self.store::<ZPI, B>(bus, self.a)
                } else {
                    self.kil(bus)
                }
            }
            0x93 => {
                if cmos {
                    1
                } else {
                    self.sha_izy(bus)
                }
            }
            0x94 => self.store::<ZPX, B>(bus, self.y),
            0x95 => self.store::<ZPX, B>(bus, self.a),
            0x96 => self.store::<ZPY, B>(bus, self.x),
            0x97 => {
                if bits {
                    self.modify_bit(bus, |m| m | 0x02)
                } else if cmos {
                    1
                } else {
                    self.store::<ZPY, B>(bus, self.a & self.x)
                }
            }
            0x98 => self.implied(bus, |cpu| cpu.lda(cpu.y)),
            0x99 => self.store::<ABY, B>(bus, self.a),
            0x9a => self.implied(bus, |cpu| cpu.s = cpu.x),
            0x9b => {
                if cmos {
                    1
                } else {
                    let base = self.abs_base(bus, self.y);
                    self.s = self.a & self.x;
                    self.store_high(bus, base, self.y, self.a & self.x);
                    5
                }
            }
            0x9c => {
                if cmos {
                    self.store::<ABS, B>(bus, 0)
                } else {
                    let base = self.abs_base(bus, self.x);
                    self.store_high(bus, base, self.x, self.y);
                    5
                }
            }
            0x9d => self.store::<ABX, B>(bus, self.a),
            0x9e => {
                if cmos {
                    self.store::<ABX, B>(bus, 0)
                } else {
                    let base = self.abs_base(bus, self.y);
                    self.store_high(bus, base, self.y, self.x);
                    5
                }
            }
            0x9f => {
                if bits {
                    self.branch_on_bit(bus, 1, true)
                } else if cmos {
                    1
                } else {
                    let base = self.abs_base(bus, self.y);
                    self.store_high(bus, base, self.y, self.a & self.x);
                    5
                }
            }
            0xa0 => self.load::<IMM, B>(bus, Self::ldy),
            0xa1 => self.load::<IZX, B>(bus, Self::lda),
            0xa2 => self.load::<IMM, B>(bus, Self::ldx),
            0xa3 => {
                if cmos {
                    1
                } else {
                    self.load::<IZX, B>(bus, Self::lax)
                }
            }
            0xa4 => self.load::<ZP, B>(bus, Self::ldy),
            0xa5 => scan(self, bus).unwrap_or_else(|| self.load::<ZP, B>(bus, Self::lda)),
            0xa6 => self.load::<ZP, B>(bus, Self::ldx),
            0xa7 => {
                if bits {
                    self.modify_bit(bus, |m| m | 0x04)
                } else if cmos {
                    1
                } else {
                    self.load::<ZP, B>(bus, Self::lax)
                }
            }
            0xa8 => self.implied(bus, |cpu| cpu.ldy(cpu.a)),
            0xa9 => self.load::<IMM, B>(bus, Self::lda),
            0xaa => self.implied(bus, |cpu| cpu.ldx(cpu.a)),
            0xab => {
                if cmos {
                    1
                } else {
                    self.load::<IMM, B>(bus, Self::lax)
                }
            }
            0xac => self.load::<ABS, B>(bus, Self::ldy),
            0xad => self.load::<ABS, B>(bus, Self::lda),
            0xae => self.load::<ABS, B>(bus, Self::ldx),
            0xaf => {
                if bits {
                    self.branch_on_bit(bus, 2, true)
                } else if cmos {
                    1
                } else {
                    self.load::<ABS, B>(bus, Self::lax)
                }
            }
            0xb0 => self.branch(bus, self.c),
            0xb1 => self.load::<IZY, B>(bus, Self::lda),
            0xb2 => {
                if cmos {
                    self.load::<ZPI, B>(bus, Self::lda)
                } else {
                    self.kil(bus)
                }
            }
            0xb3 => {
                if cmos {
                    1
                } else {
                    self.load::<IZY, B>(bus, Self::lax)
                }
            }
            0xb4 => self.load::<ZPX, B>(bus, Self::ldy),
            0xb5 => self.load::<ZPX, B>(bus, Self::lda),
            0xb6 => self.load::<ZPY, B>(bus, Self::ldx),
            0xb7 => {
                if bits {
                    self.modify_bit(bus, |m| m | 0x08)
                } else if cmos {
                    1
                } else {
                    self.load::<ZPY, B>(bus, Self::lax)
                }
            }
            0xb8 => self.implied(bus, |cpu| cpu.v = 0),
            0xb9 => self.load::<ABY, B>(bus, Self::lda),
            0xba => self.implied(bus, |cpu| cpu.ldx(cpu.s)),
            0xbb => {
                if cmos {
                    1
                } else {
                    self.load::<ABY, B>(bus, Self::las)
                }
            }
            0xbc => self.load::<ABX, B>(bus, Self::ldy),
            0xbd => self.load::<ABX, B>(bus, Self::lda),
            0xbe => self.load::<ABY, B>(bus, Self::ldx),
            0xbf => {
                if bits {
                    self.branch_on_bit(bus, 3, true)
                } else if cmos {
                    1
                } else {
                    self.load::<ABY, B>(bus, Self::lax)
                }
            }
            0xc0 => self.load::<IMM, B>(bus, Self::cpy),
            0xc1 => self.load::<IZX, B>(bus, Self::cmp),
            0xc2 => self.nop_immediate(bus),
            0xc3 => {
                if cmos {
                    1
                } else {
                    self.modify::<IZX, B>(bus, Self::dcp)
                }
            }
            0xc4 => self.load::<ZP, B>(bus, Self::cpy),
            0xc5 => self.load::<ZP, B>(bus, Self::cmp),
            0xc6 => self.modify::<ZP, B>(bus, Self::dec),
            0xc7 => {
                if bits {
                    self.modify_bit(bus, |m| m | 0x10)
                } else if cmos {
                    1
                } else {
                    self.modify::<ZP, B>(bus, Self::dcp)
                }
            }
            0xc8 => {
                scan(self, bus).unwrap_or_else(|| self.implied(bus, |cpu| cpu.y = cpu.inc(cpu.y)))
            }
            0xc9 => self.load::<IMM, B>(bus, Self::cmp),
            0xca => self.implied(bus, |cpu| cpu.x = cpu.dec(cpu.x)),
            0xcb => {
                if M::WAIT_STOP {
                    self.wai(bus)
                } else if cmos {
                    1
                } else {
                    self.load::<IMM, B>(bus, Self::sbx)
                }
            }
            0xcc => self.load::<ABS, B>(bus, Self::cpy),
            0xcd => self.load::<ABS, B>(bus, Self::cmp),
            0xce => self.modify::<ABS, B>(bus, Self::dec),
            0xcf => {
                if bits {
                    self.branch_on_bit(bus, 4, true)
                } else if cmos {
                    1
                } else {
                    self.modify::<ABS, B>(bus, Self::dcp)
                }
            }
            0xd0 => self.branch(bus, self.z != 0),
            0xd1 => self.load::<IZY, B>(bus, Self::cmp),
            0xd2 => {
                if cmos {
                    self.load::<ZPI, B>(bus, Self::cmp)
                } else {
                    self.kil(bus)
                }
            }
            0xd3 => {
                if cmos {
                    1
                } else {
                    self.modify::<IZY, B>(bus, Self::dcp)
                }
            }
            0xd4 => self.nop_zpx(bus),
            0xd5 => self.load::<ZPX, B>(bus, Self::cmp),
            0xd6 => self.modify::<ZPX, B>(bus, Self::dec),
            0xd7 => {
                if bits {
                    self.modify_bit(bus, |m| m | 0x20)
                } else if cmos {
                    1
                } else {
                    self.modify::<ZPX, B>(bus, Self::dcp)
                }
            }
            0xd8 => self.implied(bus, |cpu| cpu.d = false),
            0xd9 => self.load::<ABY, B>(bus, Self::cmp),
            0xda => {
                if cmos {
                    self.push_register(bus, self.x)
                } else {
                    self.implied(bus, |_| {})
                }
            }
            0xdb => {
                if M::WAIT_STOP {
                    self.stp()
                } else if cmos {
                    1
                } else {
                    self.modify::<ABY, B>(bus, Self::dcp)
                }
            }
            0xdc => {
                if cmos {
                    self.nop_abx_cmos(bus)
                } else {
                    self.nop_abx(bus)
                }
            }
            0xdd => self.load::<ABX, B>(bus, Self::cmp),
            0xde => self.modify::<ABX, B>(bus, Self::dec),
            0xdf => {
                if bits {
                    self.branch_on_bit(bus, 5, true)
                } else if cmos {
                    1
                } else {
                    self.modify::<ABX, B>(bus, Self::dcp)
                }
            }
            0xe0 => self.load::<IMM, B>(bus, Self::cpx),
            0xe1 => self.sbc::<IZX, B>(bus),
            0xe2 => self.nop_immediate(bus),
            0xe3 => {
                if cmos {
                    1
                } else {
                    self.modify::<IZX, B>(bus, Self::isb)
                }
            }
            0xe4 => self.load::<ZP, B>(bus, Self::cpx),
            0xe5 => self.sbc::<ZP, B>(bus),
            0xe6 => self.modify::<ZP, B>(bus, Self::inc),
            0xe7 => {
                if bits {
                    self.modify_bit(bus, |m| m | 0x40)
                } else if cmos {
                    1
                } else {
                    self.modify::<ZP, B>(bus, Self::isb)
                }
            }
            0xe8 => self.implied(bus, |cpu| cpu.x = cpu.inc(cpu.x)),
            0xe9 => self.sbc::<IMM, B>(bus),
            0xea => self.implied(bus, |_| {}),
            0xeb => {
                if cmos {
                    1
                } else {
                    self.load::<IMM, B>(bus, Self::sbc_nmos)
                }
            }
            0xec => self.load::<ABS, B>(bus, Self::cpx),
            0xed => self.sbc::<ABS, B>(bus),
            0xee => self.modify::<ABS, B>(bus, Self::inc),
            0xef => {
                if bits {
                    self.branch_on_bit(bus, 6, true)
                } else if cmos {
                    1
                } else {
                    self.modify::<ABS, B>(bus, Self::isb)
                }
            }
            0xf0 => self.branch(bus, self.z == 0),
            0xf1 => self.sbc::<IZY, B>(bus),
            0xf2 => {
                if cmos {
                    self.sbc::<ZPI, B>(bus)
                } else {
                    self.kil(bus)
                }
            }
            0xf3 => {
                if cmos {
                    1
                } else {
                    self.modify::<IZY, B>(bus, Self::isb)
                }
            }
            0xf4 => self.nop_zpx(bus),
            0xf5 => self.sbc::<ZPX, B>(bus),
            0xf6 => self.modify::<ZPX, B>(bus, Self::inc),
            0xf7 => {
                if bits {
                    self.modify_bit(bus, |m| m | 0x80)
                } else if cmos {
                    1
                } else {
                    self.modify::<ZPX, B>(bus, Self::isb)
                }
            }
            0xf8 => self.implied(bus, |cpu| cpu.d = true),
            0xf9 => self.sbc::<ABY, B>(bus),
            0xfa => {
                if cmos {
                    let value = self.pull_register(bus);
                    self.x = value;
                    4
                } else {
                    self.implied(bus, |_| {})
                }
            }
            0xfb => {
                if cmos {
                    1
                } else {
                    self.modify::<ABY, B>(bus, Self::isb)
                }
            }
            0xfc => {
                if cmos {
                    self.nop_abx_cmos(bus)
                } else {
                    self.nop_abx(bus)
                }
            }
            0xfd => self.sbc::<ABX, B>(bus),
            0xfe => self.modify::<ABX, B>(bus, Self::inc),
            0xff => {
                if bits {
                    self.branch_on_bit(bus, 7, true)
                } else if cmos {
                    1
                } else {
                    self.modify::<ABX, B>(bus, Self::isb)
                }
            }
        }
    }

    // The NMOS's combined read-modify-write operations.

    #[inline(always)]
    fn slo(&mut self, value: u8) -> u8 {
        let result = self.asl(value);
        self.ora(result);
        result
    }

    #[inline(always)]
    fn rla(&mut self, value: u8) -> u8 {
        let result = self.rol(value);
        self.and(result);
        result
    }

    #[inline(always)]
    fn sre(&mut self, value: u8) -> u8 {
        let result = self.lsr(value);
        self.eor(result);
        result
    }

    #[inline(always)]
    fn rra(&mut self, value: u8) -> u8 {
        let result = self.ror(value);
        self.adc_nmos(result);
        result
    }

    #[inline(always)]
    fn dcp(&mut self, value: u8) -> u8 {
        let result = value.wrapping_sub(1);
        self.cmp(result);
        result
    }

    #[inline(always)]
    fn isb(&mut self, value: u8) -> u8 {
        let result = value.wrapping_add(1);
        self.sbc_nmos(result);
        result
    }

    #[inline(always)]
    fn lax(&mut self, value: u8) {
        self.a = value;
        self.x = value;
        self.nz(value);
    }

    #[inline(always)]
    fn anc(&mut self, value: u8) {
        self.and(value);
        self.c = self.a & 0x80 != 0;
    }
}

#[cfg(test)]
mod tests {
    mod conformance;

    use super::*;

    /// A bus access, as the test bus logs it.
    #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
    enum Access {
        Fetch(u16),
        Arg(u16),
        Read(u16),
        Write(u16, u8),
        DummyRead(u16),
        DummyWrite(u16, u8),
    }

    /// 64 KB of memory, its accesses logged when `logging`.
    #[derive(Clone, Debug)]
    struct TestBus {
        mem: Vec<u8>,
        log: Vec<Access>,
        logging: bool,
    }

    impl TestBus {
        fn new() -> TestBus {
            TestBus {
                mem: vec![0; 0x1_0000],
                log: Vec::new(),
                logging: true,
            }
        }

        fn load(&mut self, address: u16, bytes: &[u8]) {
            let at = usize::from(address);
            self.mem[at..at + bytes.len()].copy_from_slice(bytes);
        }

        fn set_vector(&mut self, vector: u16, address: u16) {
            self.load(vector, &address.to_le_bytes());
        }

        fn byte(&self, address: u16) -> u8 {
            self.mem[usize::from(address)]
        }

        fn take_log(&mut self) -> Vec<Access> {
            std::mem::take(&mut self.log)
        }

        fn note(&mut self, access: Access) {
            if self.logging {
                self.log.push(access);
            }
        }
    }

    impl Bus for TestBus {
        fn read(&mut self, address: u16) -> u8 {
            self.note(Access::Read(address));
            self.mem[usize::from(address)]
        }

        fn write(&mut self, address: u16, value: u8) {
            self.note(Access::Write(address, value));
            self.mem[usize::from(address)] = value;
        }

        fn fetch(&mut self, address: u16) -> u8 {
            self.note(Access::Fetch(address));
            self.mem[usize::from(address)]
        }

        fn fetch_arg(&mut self, address: u16) -> u8 {
            self.note(Access::Arg(address));
            self.mem[usize::from(address)]
        }

        fn dummy_read(&mut self, address: u16) {
            self.note(Access::DummyRead(address));
        }

        fn dummy_write(&mut self, address: u16, value: u8) {
            self.note(Access::DummyWrite(address, value));
        }
    }

    const START: u16 = 0x0200;
    const IRQ_HANDLER: u16 = 0x0800;
    const NMI_HANDLER: u16 = 0x0900;

    /// A CPU of model `M` reset into `program` at [`START`], the interrupt vectors set.
    fn boot<M: Model>(program: &[u8]) -> (Cpu<M>, TestBus) {
        let mut bus = TestBus::new();
        bus.load(START, program);
        bus.set_vector(VECTOR_RESET, START);
        bus.set_vector(VECTOR_IRQ, IRQ_HANDLER);
        bus.set_vector(VECTOR_NMI, NMI_HANDLER);
        let mut cpu = Cpu::<M>::new();
        cpu.reset(&mut bus);
        bus.take_log();
        (cpu, bus)
    }

    /// Runs `steps` steps; their cycles.
    fn run<M: Model>(cpu: &mut Cpu<M>, bus: &mut TestBus, steps: usize) -> Vec<u32> {
        (0..steps).map(|_| cpu.step(bus)).collect()
    }

    fn hex(digit: u8) -> u32 {
        char::from(digit).to_digit(16).unwrap_or(99)
    }

    // ---- Cycles ----

    /// MAME's cycles for every opcode, counted from its microcode (`om6502.lst`, `ow65c02.lst`,
    /// `ow65c02s.lst` and the dispatch tables), one hex digit per opcode, in the four scenarios
    /// of [`scenario`]: plain (taken: BPL, BVC, BCC, BNE, BBR); indexes and branches across a
    /// page; decimal mode; N, V, Z, C set and memory `$FF` (taken: BMI, BVS, BCS, BEQ, BBS).
    const NMOS_CYCLES: [&str; 4] = [
        "7658335532224466355844662427447766583355422244662558446624274477665833553222346635584466242744776658335542225466255844662427447726263333222244443656444425255555262633332222444425554444242444442628335522224466355844662427447726283355222244662558446624274477",
        "7658335532224466365844662527557766583355422244662658446625275577665833553222346636584466252755776658335542225466265844662527557726263333222244443656444425255555262633332222444426564444252555552628335522224466365844662527557726283355222244662658446625275577",
        "7658335532224466355844662427447766583355422244662558446624274477665833553222346635584466242744776658335542225466255844662427447726263333222244443656444425255555262633332222444425554444242444442628335522224466355844662427447726283355222244662558446624274477",
        "7658335532224466255844662427447766583355422244663558446624274477665833553222346625584466242744776658335542225466355844662427447726263333222244442656444425255555262633332222444435554444242444442628335522224466255844662427447726283355222244663558446624274477",
    ];

    /// MAME's `w65c02` table: the G65SC02 and the W65C02.
    const W65C02_CYCLES: [&str; 4] = [
        "7621535132216461355154612421647166213351422144612551446124214471662133513221346135514461243184716621335142216461255144612441647136213331222144413651444125214551262133312221444125514441242144412621335122214461355144612431447126213351222144612551446124414471",
        "7621535132216461365154612521657166213351422144612651446125215571662133513221346136514461253185716621335142216461265144612541657136213331222144413651444125214551262133312221444126514441252155512621335122214461365144612531457126213351222144612651446125414571",
        "7621535132216461355154612421647166213351422144612551446124214471662133513221346135514461243184716721345143216561266145612541657136213331222144413651444125214551262133312221444125514441242144412621335122214461355144612431447127213451232145612661456125414571",
        "7621535132216461255154612421647166213351422144613551446124214471662133513221346125514461243184716621335142216461355144612441647136213331222144412651444125214551262133312221444135514441242144412621335122214461255144612431447126213351222144613551446124414471",
    ];

    const R65C02_CYCLES: [&str; 4] = [
        "7621535532216466355154652421647666213355422144662551446524214476662133553221346635514465243184766621335542216465255144652441647636213335222144453651444525214555262133352221444525514445242144452621335522234465355144652431447526213355222144662551446524414475",
        "7621535532216467365154652521657766213355422144672651446525215577662133553221346736514465253185776621335542216467265144652541657536213335222144453651444525214555262133352221444526514445252155552621335522234465365144652531457526213355222144652651446525414577",
        "7621535532216466355154652421647666213355422144662551446524214476662133553221346635514465243184766721345543216565266145652541657636213335222144453651444525214555262133352221444525514445242144452621335522234465355144652431447527213455232145662661456525414575",
        "7621535532216466255154652421647666213355422144663551446524214476662133553221346625514465243184766621335542216465355144652441647636213335222144452651444525214555262133352221444535514445242144452621335522234465255144652431447526213355222144663551446524414475",
    ];

    const W65C02S_CYCLES: [&str; 4] = [
        "7621535532216466355154652421646666213355422144662551446524214466662133553221346635514465243184666621335542216465255144652441646636213335222144453651444525214555262133352221444525514445242144452621335522234465355144652431446526213355222144662551446524414465",
        "7621535532216467365154652521657766213355422144672651446525215577662133553221346736514465253185776621335542216467265144652541657536213335222144453651444525214555262133352221444526514445252155552621335522234465365144652531457526213355222144652651446525414577",
        "7621535532216466355154652421646666213355422144662551446524214466662133553221346635514465243184666721345543216565266145652541656636213335222144453651444525214555262133352221444525514445242144452621335522234465355144652431446527213455232145662661456525414565",
        "7621535532216466255154652421646666213355422144663551446524214466662133553221346625514465243184666621335542216465355144652441646636213335222144452651444525214555262133352221444535514445242144452621335522234465255144652431446526213355222144663551446524414465",
    ];

    /// The memory and the registers (A, X, Y, P, S) before the reset, for `op` in scenario
    /// `scenario`: CLD (SED in decimal mode), then `op` with the operand bytes `$40 $12` (`$80
    /// $12` across a page, the program then at `$02F0`), the pointer at the zero page operand
    /// pointing to `$1240` (`$1280`).
    fn scenario(op: u8, scenario: usize) -> (TestBus, [u8; 5]) {
        let mut bus = TestBus::new();
        bus.logging = false;
        bus.mem.fill(if scenario == 3 { 0xff } else { 0 });
        let origin: u16 = if scenario == 1 { 0x02f0 } else { 0x0200 };
        let operand: u8 = if scenario == 1 { 0x80 } else { 0x40 };
        let first = if scenario == 2 { 0xf8 } else { 0xd8 };
        bus.load(origin, &[first, op, operand, 0x12, 0xea, 0xea]);
        bus.load(u16::from(operand), &[operand, 0x12]);
        // The 6504 reads its vector at $1FFC.
        bus.set_vector(VECTOR_RESET, origin);
        bus.set_vector(VECTOR_RESET & 0x1fff, origin);
        let index = if scenario == 1 { 0xff } else { 0 };
        let p = if scenario == 3 { 0xf3 } else { 0x30 };
        (bus, [0, index, index, p, 0xfd])
    }

    fn check_cycles<M: Model>(table: &[&str; 4]) {
        for (number, expected) in table.iter().enumerate() {
            for op in 0..=255u8 {
                let (mut bus, [a, x, y, p, s]) = scenario(op, number);
                let mut cpu = Cpu::<M>::new();
                cpu.a = a;
                cpu.x = x;
                cpu.y = y;
                cpu.set_p(p);
                cpu.s = s;
                cpu.reset(&mut bus);
                cpu.step(&mut bus);
                let cycles = cpu.step(&mut bus);
                assert_eq!(
                    cycles,
                    hex(expected.as_bytes()[usize::from(op)]),
                    "{} opcode {op:02x} scenario {number}",
                    M::NAME
                );
            }
        }
    }

    #[test]
    fn every_opcode_takes_mames_cycles() {
        check_cycles::<M6502>(&NMOS_CYCLES);
        check_cycles::<M6504>(&NMOS_CYCLES);
        check_cycles::<G65sc02>(&W65C02_CYCLES);
        check_cycles::<W65c02>(&W65C02_CYCLES);
        check_cycles::<R65c02>(&R65C02_CYCLES);
        check_cycles::<W65c02s>(&W65C02S_CYCLES);
    }

    #[test]
    fn a_step_counts_as_many_cycles_as_bus_accesses() {
        // Every cycle of the 6502 is a bus access: a step's cycles are its accesses, the dummy
        // ones among them (checked on random code, interrupts included).
        fn check<M: Model>() {
            let mut rng = Rng(model_seed::<M>(0x6502));
            for _ in 0..20 {
                let mut bus = TestBus::new();
                for byte in &mut bus.mem {
                    *byte = rng.byte();
                }
                let mut cpu = Cpu::<M>::new();
                cpu.reset(&mut bus);
                bus.take_log();
                for _ in 0..2000 {
                    if cpu.state() == State::Jammed || cpu.state() == State::Stopped {
                        break;
                    }
                    cpu.set_irq(rng.next().is_multiple_of(16));
                    cpu.set_nmi(rng.next().is_multiple_of(64));
                    let cycles = cpu.step(&mut bus);
                    let accesses = bus.take_log().len() as u32;
                    if cpu.state() != State::Waiting || accesses > 0 {
                        assert_eq!(cycles, accesses.max(1), "{}", M::NAME);
                    }
                }
            }
        }
        check::<M6502>();
        check::<M6504>();
        check::<G65sc02>();
        check::<R65c02>();
        check::<W65c02s>();
    }

    // ---- Flags ----

    /// MAME's arithmetic on a packed status byte (`m6502.cpp`'s `do_adc_d`, `do_adc_nd`,
    /// `do_sbc_d`, `do_sbc_nd`, `do_arr_*`, `do_cmp`, `do_bit`, the shifts; `w65c02.cpp`'s
    /// `do_sbc_cd`; the CMOS's N and Z set again after a decimal ADC or SBC): the reference for
    /// the sweeps, written apart from the core's unpacked flags.
    mod mame {
        pub(super) const N: u8 = 0x80;
        pub(super) const V: u8 = 0x40;
        pub(super) const D: u8 = 0x08;
        pub(super) const Z: u8 = 0x02;
        pub(super) const C: u8 = 0x01;

        pub(super) fn set_nz(p: u8, v: u8) -> u8 {
            let mut p = p & !(Z | N);
            if v & 0x80 != 0 {
                p |= N;
            }
            if v == 0 {
                p |= Z;
            }
            p
        }

        pub(super) fn adc(a: u8, p: u8, val: u8, cmos: bool) -> (u8, u8) {
            let c = u8::from(p & C != 0);
            let mut p = p & !(N | V | Z | C);
            if p & D == 0 {
                let sum = u16::from(a) + u16::from(val) + u16::from(c);
                if sum as u8 == 0 {
                    p |= Z;
                } else if sum & 0x80 != 0 {
                    p |= N;
                }
                if !(a ^ val) & (a ^ sum as u8) & 0x80 != 0 {
                    p |= V;
                }
                if sum & 0xff00 != 0 {
                    p |= C;
                }
                return (sum as u8, p);
            }
            let mut al = (a & 15) + (val & 15) + c;
            if al > 9 {
                al += 6;
            }
            let mut ah = (a >> 4) + (val >> 4) + u8::from(al > 15);
            if a.wrapping_add(val).wrapping_add(c) == 0 {
                p |= Z;
            } else if ah & 8 != 0 {
                p |= N;
            }
            if !(a ^ val) & (a ^ (ah << 4)) & 0x80 != 0 {
                p |= V;
            }
            if ah > 9 {
                ah += 6;
            }
            if ah > 15 {
                p |= C;
            }
            let a = (ah << 4) | (al & 15);
            (a, if cmos { set_nz(p, a) } else { p })
        }

        pub(super) fn sbc(a: u8, p: u8, val: u8, cmos: bool) -> (u8, u8) {
            let c = u8::from(p & C == 0);
            let mut p = p & !(N | V | Z | C);
            let diff = u16::from(a)
                .wrapping_sub(u16::from(val))
                .wrapping_sub(u16::from(c));
            if (a ^ val) & (a ^ diff as u8) & 0x80 != 0 {
                p |= V;
            }
            if diff & 0xff00 == 0 {
                p |= C;
            }
            if p & D == 0 || !cmos {
                if diff as u8 == 0 {
                    p |= Z;
                } else if diff & 0x80 != 0 {
                    p |= N;
                }
            }
            if p & D == 0 {
                return (diff as u8, p);
            }
            let mut al = (a & 15).wrapping_sub(val & 15).wrapping_sub(c);
            let mut ah = (a >> 4)
                .wrapping_sub(val >> 4)
                .wrapping_sub(u8::from((al as i8) < 0));
            if cmos {
                let mut a = (ah << 4) | (al & 15);
                if (al as i8) < 0 {
                    a = a.wrapping_sub(6);
                }
                if (ah as i8) < 0 {
                    a = a.wrapping_sub(0x60);
                }
                return (a, set_nz(p, a));
            }
            if (al as i8) < 0 {
                al = al.wrapping_sub(6);
            }
            if (ah as i8) < 0 {
                ah = ah.wrapping_sub(6);
            }
            ((ah << 4) | (al & 15), p)
        }

        /// ARR: `a` already ANDed with the operand.
        pub(super) fn arr(a: u8, p: u8) -> (u8, u8) {
            let c = p & C != 0;
            let mut p = p & !(N | Z | C | V);
            if p & D == 0 {
                let mut a = a >> 1;
                if c {
                    a |= 0x80;
                }
                p = set_nz(p, a);
                if a & 0x40 != 0 {
                    p |= V | C;
                }
                if a & 0x20 != 0 {
                    p ^= V;
                }
                return (a, p);
            }
            let mut r = a >> 1;
            if c {
                r |= 0x80;
            }
            p = set_nz(p, r);
            if (r ^ a) & 0x40 != 0 {
                p |= V;
            }
            if (a & 0x0f) >= 0x05 {
                r = (r.wrapping_add(6) & 0x0f) | (r & 0xf0);
            }
            if (a & 0xf0) >= 0x50 {
                r = r.wrapping_add(0x60);
                p |= C;
            }
            (r, p)
        }

        pub(super) fn cmp(p: u8, register: u8, val: u8) -> u8 {
            let mut p = p & !(N | Z | C);
            let r = u16::from(register).wrapping_sub(u16::from(val));
            if r == 0 {
                p |= Z;
            } else if r & 0x80 != 0 {
                p |= N;
            }
            if r & 0xff00 == 0 {
                p |= C;
            }
            p
        }

        pub(super) fn bit(p: u8, a: u8, val: u8) -> u8 {
            let mut p = p & !(N | Z | V);
            if a & val == 0 {
                p |= Z;
            }
            p | (val & (N | V))
        }

        /// ASL, LSR, ROL, ROR (`kind` 0 to 3).
        pub(super) fn shift(p: u8, v: u8, kind: usize) -> (u8, u8) {
            let c = u8::from(p & C != 0);
            let (r, out) = match kind {
                0 => (v << 1, v >> 7),
                1 => (v >> 1, v & 1),
                2 => ((v << 1) | c, v >> 7),
                _ => ((v >> 1) | (c << 7), v & 1),
            };
            let p = set_nz(p & !C, r) | out;
            (r, p)
        }
    }

    /// Runs the one instruction `program` at [`START`] with A and the flags given; its cycles.
    fn one<M: Model>(cpu: &mut Cpu<M>, bus: &mut TestBus, a: u8, p: u8) -> u32 {
        cpu.pc = START;
        cpu.a = a;
        cpu.set_p(p);
        cpu.step(bus)
    }

    fn sweep_arithmetic<M: Model>() {
        let mut bus = TestBus::new();
        bus.logging = false;
        let mut cpu = Cpu::<M>::new();
        for decimal in [false, true] {
            for carry in [false, true] {
                let p = 0x30 | if decimal { mame::D } else { 0 } | u8::from(carry);
                for m in 0..=255u8 {
                    for (op, name) in [(0x69, "ADC"), (0xe9, "SBC")] {
                        bus.load(START, &[op, m]);
                        for a in 0..=255u8 {
                            let cycles = one(&mut cpu, &mut bus, a, p);
                            let (ea, ep) = if op == 0x69 {
                                mame::adc(a, p, m, M::CMOS)
                            } else {
                                mame::sbc(a, p, m, M::CMOS)
                            };
                            assert_eq!(
                                (cpu.a, cpu.p()),
                                (ea, ep | 0x30),
                                "{} {name} #{m:02x} with A {a:02x} P {p:02x}",
                                M::NAME
                            );
                            assert_eq!(cycles, 2 + u32::from(M::CMOS && decimal));
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn adc_and_sbc_flags_match_mame_in_binary_and_decimal_mode() {
        sweep_arithmetic::<M6502>();
        sweep_arithmetic::<M6504>();
        sweep_arithmetic::<G65sc02>();
        sweep_arithmetic::<W65c02>();
        sweep_arithmetic::<R65c02>();
        sweep_arithmetic::<W65c02s>();
    }

    #[test]
    fn the_nmos_undocumented_arithmetic_matches_mame() {
        let mut bus = TestBus::new();
        bus.logging = false;
        let mut cpu = Cpu::<M6502>::new();
        for p in [0x30, 0x31, 0x38, 0x39] {
            for m in 0..=255u8 {
                for a in 0..=255u8 {
                    // ARR #m
                    bus.load(START, &[0x6b, m]);
                    one(&mut cpu, &mut bus, a, p);
                    assert_eq!((cpu.a, cpu.p()), {
                        let (ea, ep) = mame::arr(a & m, p);
                        (ea, ep | 0x30)
                    });
                    // SBX #m: X = (A AND X) - m, C as a compare.
                    bus.load(START, &[0xcb, m]);
                    cpu.x = a ^ 0x5a;
                    one(&mut cpu, &mut bus, a, p);
                    let x = a & (a ^ 0x5a);
                    assert_eq!(cpu.x, x.wrapping_sub(m));
                    assert_eq!(cpu.p(), mame::set_nz(mame::cmp(p, x, m), x.wrapping_sub(m)));
                    // ISB $40: INC then SBC (decimal mode as the NMOS has it).
                    bus.load(START, &[0xe7, 0x40]);
                    bus.mem[0x40] = m;
                    one(&mut cpu, &mut bus, a, p);
                    assert_eq!(bus.mem[0x40], m.wrapping_add(1));
                    let (ea, ep) = mame::sbc(a, p, m.wrapping_add(1), false);
                    assert_eq!((cpu.a, cpu.p()), (ea, ep | 0x30));
                    // RRA $40: ROR then ADC.
                    bus.load(START, &[0x67, 0x40]);
                    bus.mem[0x40] = m;
                    one(&mut cpu, &mut bus, a, p);
                    let (r, p1) = mame::shift(p, m, 3);
                    assert_eq!(bus.mem[0x40], r);
                    let (ea, ep) = mame::adc(a, p1, r, false);
                    assert_eq!((cpu.a, cpu.p()), (ea, ep | 0x30));
                }
            }
        }
    }

    fn sweep_logic<M: Model>() {
        let mut bus = TestBus::new();
        bus.logging = false;
        let mut cpu = Cpu::<M>::new();
        for p in [0x30, 0xf3] {
            for r in 0..=255u8 {
                for m in 0..=255u8 {
                    // CMP, CPX, CPY.
                    for op in [0xc9, 0xe0, 0xc0] {
                        bus.load(START, &[op, m]);
                        cpu.x = r;
                        cpu.y = r;
                        one(&mut cpu, &mut bus, r, p);
                        assert_eq!(cpu.p(), mame::cmp(p, r, m) | 0x30, "{op:02x}");
                    }
                    // BIT zp.
                    bus.load(START, &[0x24, 0x40]);
                    bus.mem[0x40] = m;
                    one(&mut cpu, &mut bus, r, p);
                    assert_eq!(cpu.p(), mame::bit(p, r, m) | 0x30);
                    if M::CMOS {
                        // BIT #imm: Z only.
                        bus.load(START, &[0x89, m]);
                        one(&mut cpu, &mut bus, r, p);
                        assert_eq!(cpu.p(), (mame::bit(p, r, m) & mame::Z) | (p & !mame::Z));
                    }
                }
                // ASL, LSR, ROL, ROR A.
                for (kind, op) in [0x0a, 0x4a, 0x2a, 0x6a].into_iter().enumerate() {
                    bus.load(START, &[op]);
                    one(&mut cpu, &mut bus, r, p);
                    let (er, ep) = mame::shift(p, r, kind);
                    assert_eq!((cpu.a, cpu.p()), (er, ep | 0x30), "{op:02x}");
                }
                // INC, DEC zp.
                for (op, result) in [(0xe6, r.wrapping_add(1)), (0xc6, r.wrapping_sub(1))] {
                    bus.load(START, &[op, 0x40]);
                    bus.mem[0x40] = r;
                    one(&mut cpu, &mut bus, 0, p);
                    assert_eq!(bus.mem[0x40], result);
                    assert_eq!(cpu.p(), mame::set_nz(p, result) | 0x30);
                }
                if M::CMOS {
                    // INC A, DEC A.
                    for (op, result) in [(0x1a, r.wrapping_add(1)), (0x3a, r.wrapping_sub(1))] {
                        bus.load(START, &[op]);
                        one(&mut cpu, &mut bus, r, p);
                        assert_eq!((cpu.a, cpu.p()), (result, mame::set_nz(p, result) | 0x30));
                    }
                }
            }
        }
    }

    #[test]
    fn compares_shifts_bit_inc_and_dec_set_mames_flags() {
        sweep_logic::<M6502>();
        sweep_logic::<G65sc02>();
        sweep_logic::<R65c02>();
        sweep_logic::<W65c02s>();
    }

    #[test]
    fn the_status_register_reads_and_writes_every_flag() {
        let mut cpu = Cpu::<M6502>::new();
        for p in 0..=255u8 {
            cpu.set_p(p);
            assert_eq!(cpu.p(), p | 0x30);
        }
    }

    /// A seed of its own for each model.
    fn model_seed<M: Model>(seed: u64) -> u64 {
        M::NAME
            .bytes()
            .fold(seed, |h, b| h.wrapping_mul(31).wrapping_add(u64::from(b)))
    }

    /// A small random generator (SplitMix64) for the random programs.
    struct Rng(u64);

    impl Rng {
        fn next(&mut self) -> u64 {
            self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
            let mut z = self.0;
            z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
            z ^ (z >> 31)
        }

        fn byte(&mut self) -> u8 {
            self.next() as u8
        }
    }

    // ---- Addressing ----

    #[test]
    fn zero_page_indexes_and_pointers_wrap_in_page_zero() {
        // LDA $F0,X with X = $20 reads $10; LDX $F8,Y wraps too; LDA ($FF,X) takes its pointer
        // from $FF and $00; LDA ($FF),Y too; the CMOS's LDA ($FF) as well.
        let program = [
            0xa2, 0x20, // LDX #$20
            0xb5, 0xf0, // LDA $F0,X
            0xa0, 0x18, // LDY #$18
            0xb6, 0xf8, // LDX $F8,Y
            0xa2, 0x00, // LDX #0
            0xa1, 0xff, // LDA ($FF,X)
            0xa0, 0x01, // LDY #1
            0xb1, 0xff, // LDA ($FF),Y
            0xb2, 0xff, // LDA ($FF) (CMOS)
        ];
        fn check<M: Model>(program: &[u8]) {
            let (mut cpu, mut bus) = boot::<M>(program);
            bus.mem[0x10] = 0x11;
            bus.mem[0xff] = 0x34;
            bus.mem[0x00] = 0x12;
            bus.mem[0x1234] = 0x77;
            bus.mem[0x1235] = 0x88;
            let cycles = run(&mut cpu, &mut bus, 2);
            assert_eq!((cpu.a, cycles[1]), (0x11, 4));
            run(&mut cpu, &mut bus, 2);
            assert_eq!(cpu.x, 0x11);
            let cycles = run(&mut cpu, &mut bus, 2);
            assert_eq!((cpu.a, cycles[1]), (0x77, 6));
            let cycles = run(&mut cpu, &mut bus, 2);
            assert_eq!((cpu.a, cycles[1]), (0x88, 5));
            if M::CMOS {
                cpu.a = 0;
                let cycles = run(&mut cpu, &mut bus, 1);
                assert_eq!((cpu.a, cycles[0]), (0x77, 5));
            }
        }
        check::<M6502>(&program);
        check::<R65c02>(&program);
        check::<W65c02s>(&program);
    }

    #[test]
    fn indexed_reads_take_a_cycle_more_across_a_page() {
        let program = [
            0xa2, 0x20, // LDX #$20
            0xbd, 0xe0, 0x12, // LDA $12E0,X: $1300, crossed
            0xbd, 0x00, 0x12, // LDA $1200,X: not crossed
            0x9d, 0x00, 0x12, // STA $1200,X: a store always takes 5
            0xa0, 0x10, // LDY #$10
            0xb1, 0x40, // LDA ($40),Y: $12F0 + $10, crossed
        ];
        fn check<M: Model>(program: &[u8]) {
            let (mut cpu, mut bus) = boot::<M>(program);
            bus.mem[0x1300] = 0x13;
            bus.mem[0x1220] = 0x12;
            bus.load(0x40, &[0xf0, 0x12]);
            let cycles = run(&mut cpu, &mut bus, 6);
            assert_eq!(cycles, [2, 5, 4, 5, 2, 6], "{}", M::NAME);
            assert_eq!((cpu.a, bus.byte(0x1220)), (0x13, 0x12));
        }
        check::<M6502>(&program);
        check::<G65sc02>(&program);
        check::<W65c02s>(&program);
    }

    #[test]
    fn jmp_indirect_takes_its_high_byte_from_the_same_page_on_the_nmos_only() {
        // JMP ($12FF): the NMOS reads the high byte at $1200, the CMOS at $1300 (a cycle more).
        fn check<M: Model>() -> (u16, u32) {
            let (mut cpu, mut bus) = boot::<M>(&[0x6c, 0xff, 0x12]);
            bus.mem[0x12ff] = 0x34;
            bus.mem[0x1200] = 0x56;
            bus.mem[0x1300] = 0x78;
            let cycles = cpu.step(&mut bus);
            (cpu.pc, cycles)
        }
        assert_eq!(check::<M6502>(), (0x5634, 5));
        assert_eq!(check::<G65sc02>(), (0x7834, 6));
        assert_eq!(check::<W65c02s>(), (0x7834, 6));
    }

    #[test]
    fn the_6504_puts_13_address_lines_on_the_bus() {
        // Its reset vector at $1FFC; STA $E123 writes at $0123; JMP $C000 runs from $0000 with
        // the program counter at $C000.
        let mut bus = TestBus::new();
        bus.set_vector(0x1ffc, 0xe200);
        bus.load(0x0200, &[0xa9, 0x5a, 0x8d, 0x23, 0xe1, 0x4c, 0x00, 0xc0]);
        bus.load(0x0000, &[0xe8]);
        let mut cpu = Cpu::<M6504>::new();
        cpu.reset(&mut bus);
        assert_eq!(cpu.pc, 0xe200);
        run(&mut cpu, &mut bus, 4);
        assert_eq!(bus.byte(0x0123), 0x5a);
        assert_eq!(cpu.pc, 0xc001);
        assert!(bus.log.iter().all(|a| match *a {
            Access::Fetch(x) | Access::Arg(x) | Access::Read(x) | Access::DummyRead(x) =>
                x < 0x2000,
            Access::Write(x, _) | Access::DummyWrite(x, _) => x < 0x2000,
        }));
    }

    #[test]
    fn the_dummy_accesses_are_mames() {
        use Access::*;
        // INC $1234: the NMOS writes the byte back unchanged first, the CMOS reads it again.
        let (mut cpu, mut bus) = boot::<M6502>(&[0xee, 0x34, 0x12]);
        bus.mem[0x1234] = 9;
        cpu.step(&mut bus);
        assert_eq!(
            bus.take_log(),
            [
                Fetch(0x200),
                Arg(0x201),
                Arg(0x202),
                Read(0x1234),
                DummyWrite(0x1234, 9),
                Write(0x1234, 10)
            ]
        );
        let (mut cpu, mut bus) = boot::<R65c02>(&[0xee, 0x34, 0x12]);
        cpu.step(&mut bus);
        assert_eq!(
            bus.take_log(),
            [
                Fetch(0x200),
                Arg(0x201),
                Arg(0x202),
                Read(0x1234),
                DummyRead(0x1234),
                Write(0x1234, 1)
            ]
        );
        // STA $12F0,X with X = $20: first a read at $1210 (the high byte not yet carried); the
        // W65C02S reads its last operand byte again instead.
        let program = [0xa2, 0x20, 0x9d, 0xf0, 0x12];
        let (mut cpu, mut bus) = boot::<M6502>(&program);
        run(&mut cpu, &mut bus, 2);
        assert_eq!(bus.log[5..], [DummyRead(0x1210), Write(0x1310, 0)]);
        let (mut cpu, mut bus) = boot::<W65c02s>(&program);
        run(&mut cpu, &mut bus, 2);
        assert_eq!(bus.log[5..], [DummyRead(0x0204), Write(0x1310, 0)]);
        // A branch taken across a page: the next opcode, then the target in the old page.
        let (mut cpu, mut bus) = boot::<M6502>(&[]);
        bus.load(0x02f0, &[0x18, 0x90, 0x20]);
        cpu.pc = 0x02f0;
        run(&mut cpu, &mut bus, 2);
        assert_eq!(
            bus.log[2..],
            [Fetch(0x2f1), Arg(0x2f2), DummyRead(0x2f3), DummyRead(0x213)]
        );
        assert_eq!(cpu.pc, 0x0313);
        // An implied instruction reads the next byte; a pull reads the stack first.
        let (mut cpu, mut bus) = boot::<M6502>(&[0x68]);
        cpu.step(&mut bus);
        assert_eq!(
            bus.take_log(),
            [
                Fetch(0x200),
                DummyRead(0x201),
                DummyRead(0x1fd),
                Read(0x1fe)
            ]
        );
    }

    // ---- Interrupts ----

    #[test]
    fn an_irq_waits_for_the_i_flag_and_takes_7_cycles() {
        // SEI masked by the reset; CLI then lets one more instruction run (MAME's delay).
        let program = [0xea, 0x58, 0xe8, 0xe8, 0xe8];
        fn check<M: Model>(program: &[u8]) {
            let (mut cpu, mut bus) = boot::<M>(program);
            cpu.set_irq(true);
            assert_eq!(run(&mut cpu, &mut bus, 3), [2, 2, 2]);
            assert_eq!((cpu.pc, cpu.x), (0x0203, 0x81));
            assert_eq!(cpu.step(&mut bus), 7);
            assert_eq!(cpu.pc, IRQ_HANDLER);
            // The return address, the flags with B clear and I clear, I now set.
            assert_eq!(bus.byte(0x01fd), 0x02);
            assert_eq!(bus.byte(0x01fc), 0x03);
            assert_eq!(bus.byte(0x01fb) & (FLAG_B | FLAG_I), 0);
            assert_eq!(cpu.p() & FLAG_I, FLAG_I);
            assert_eq!(cpu.s, 0xfa);
        }
        check::<M6502>(&program);
        check::<G65sc02>(&program);
        check::<W65c02s>(&program);
    }

    #[test]
    fn sei_lets_a_pending_irq_in_with_i_set_in_the_pushed_flags() {
        // The line rises while SEI runs: the interrupt is looked at with I as it was.
        let (mut cpu, mut bus) = boot::<M6502>(&[0x58, 0xea, 0x78, 0xea]);
        run(&mut cpu, &mut bus, 3);
        cpu.set_irq(true);
        assert_eq!(cpu.step(&mut bus), 7);
        assert_eq!(cpu.pc, IRQ_HANDLER);
        assert_eq!(bus.byte(0x01fb) & FLAG_I, FLAG_I);
    }

    #[test]
    fn rti_unmasks_at_once_and_plp_one_instruction_late() {
        // RTI to flags with I clear: the IRQ is taken before the next instruction.
        let (mut cpu, mut bus) = boot::<M6502>(&[0xea]);
        bus.load(IRQ_HANDLER, &[0x40]);
        cpu.pc = IRQ_HANDLER;
        cpu.s = 0xfa;
        bus.load(0x01fb, &[0x30, 0x00, 0x02]);
        cpu.set_irq(true);
        assert_eq!(cpu.step(&mut bus), 6);
        assert_eq!(cpu.pc, START);
        assert_eq!(cpu.step(&mut bus), 7);
        assert_eq!(cpu.pc, IRQ_HANDLER);
        // PLP clearing I: one more instruction first.
        let (mut cpu, mut bus) = boot::<R65c02>(&[0xa9, 0x00, 0x48, 0x28, 0xe8, 0xe8]);
        run(&mut cpu, &mut bus, 2);
        cpu.set_irq(true);
        assert_eq!(run(&mut cpu, &mut bus, 2), [4, 2]);
        assert_eq!(cpu.x, 0x81);
        assert_eq!(cpu.step(&mut bus), 7);
        assert_eq!(cpu.pc, IRQ_HANDLER);
    }

    #[test]
    fn the_nmi_is_an_edge_and_goes_first() {
        let (mut cpu, mut bus) = boot::<M6502>(&[0x58, 0xea, 0xea, 0xea]);
        bus.load(NMI_HANDLER, &[0xea, 0xea, 0xea, 0xea]);
        cpu.step(&mut bus);
        cpu.set_irq(true);
        cpu.set_nmi(true);
        // CLI's delay is the IRQ's only; the NMI goes first.
        assert_eq!(cpu.step(&mut bus), 7);
        assert_eq!(cpu.pc, NMI_HANDLER);
        assert_eq!(cpu.p() & FLAG_I, FLAG_I);
        // Held, it is not taken again.
        cpu.set_irq(false);
        cpu.set_nmi(true);
        assert_eq!(run(&mut cpu, &mut bus, 2), [2, 2]);
        // A new edge is.
        cpu.set_nmi(false);
        cpu.set_nmi(true);
        assert_eq!(cpu.step(&mut bus), 7);
        assert_eq!(cpu.pc, NMI_HANDLER);
    }

    #[test]
    fn a_held_irq_falls_when_taken() {
        let (mut cpu, mut bus) = boot::<M6502>(&[0x58, 0xea, 0xea]);
        bus.load(IRQ_HANDLER, &[0x40]);
        cpu.hold_irq();
        assert_eq!(run(&mut cpu, &mut bus, 3), [2, 2, 7]);
        assert!(!cpu.irq());
        assert_eq!(run(&mut cpu, &mut bus, 2), [6, 2]);
        assert_eq!(cpu.pc, 0x0203);
    }

    #[test]
    fn brk_pushes_b_and_skips_its_padding_byte_and_the_cmos_clears_d() {
        fn check<M: Model>() -> (u8, u8) {
            let (mut cpu, mut bus) = boot::<M>(&[0xf8, 0x00, 0xff, 0xea]);
            bus.load(IRQ_HANDLER, &[0x40]);
            assert_eq!(run(&mut cpu, &mut bus, 2), [2, 7]);
            assert_eq!(cpu.pc, IRQ_HANDLER);
            assert_eq!((bus.byte(0x01fd), bus.byte(0x01fc)), (0x02, 0x03));
            let pushed = bus.byte(0x01fb);
            let p = cpu.p();
            assert_eq!(run(&mut cpu, &mut bus, 1), [6]);
            assert_eq!(cpu.pc, 0x0203);
            (pushed, p)
        }
        let (pushed, p) = check::<M6502>();
        assert_eq!(pushed & (FLAG_B | FLAG_D), FLAG_B | FLAG_D);
        assert_eq!(p & (FLAG_I | FLAG_D), FLAG_I | FLAG_D);
        let (pushed, p) = check::<R65c02>();
        assert_eq!(pushed & (FLAG_B | FLAG_D), FLAG_B | FLAG_D);
        assert_eq!(p & (FLAG_I | FLAG_D), FLAG_I);
    }

    #[test]
    fn an_interrupt_clears_d_on_the_cmos_only() {
        fn check<M: Model>() -> u8 {
            let (mut cpu, mut bus) = boot::<M>(&[0xf8, 0x58, 0xea, 0xea]);
            run(&mut cpu, &mut bus, 3);
            cpu.set_irq(true);
            assert_eq!(cpu.step(&mut bus), 7);
            cpu.p() & FLAG_D
        }
        assert_eq!(check::<M6502>(), FLAG_D);
        assert_eq!(check::<G65sc02>(), 0);
        assert_eq!(check::<W65c02s>(), 0);
    }

    #[test]
    fn wai_waits_for_a_line_masked_or_not() {
        fn check<M: Model>() {
            // Masked: the line ends the wait, the program goes on.
            let (mut cpu, mut bus) = boot::<M>(&[0xcb, 0xe8, 0x58, 0xcb, 0xe8]);
            assert_eq!(cpu.step(&mut bus), 3);
            assert_eq!(cpu.state(), State::Waiting);
            assert_eq!(run(&mut cpu, &mut bus, 3), [1, 1, 1]);
            let before = cpu.cycles();
            cpu.idle(100);
            assert_eq!(cpu.cycles(), before + 100);
            cpu.set_irq(true);
            assert_eq!(cpu.step(&mut bus), 2);
            assert_eq!((cpu.state(), cpu.x), (State::Running, 0x81));
            // Unmasked: the interrupt is taken.
            cpu.set_irq(false);
            run(&mut cpu, &mut bus, 2);
            assert_eq!(cpu.state(), State::Waiting);
            cpu.set_irq(true);
            assert_eq!(cpu.step(&mut bus), 7);
            assert_eq!(cpu.pc, IRQ_HANDLER);
            // An NMI ends it too.
            let (mut cpu, mut bus) = boot::<M>(&[0xcb, 0xe8]);
            run(&mut cpu, &mut bus, 2);
            cpu.set_nmi(true);
            assert_eq!(cpu.step(&mut bus), 7);
            assert_eq!(cpu.pc, NMI_HANDLER);
        }
        check::<R65c02>();
        check::<W65c02s>();
        // MAME's W65C02 and G65SC02 run $CB as a NOP of one cycle.
        let (mut cpu, mut bus) = boot::<G65sc02>(&[0xcb, 0xdb, 0xe8]);
        assert_eq!(run(&mut cpu, &mut bus, 3), [1, 1, 2]);
        assert_eq!(cpu.state(), State::Running);
    }

    #[test]
    fn stp_and_kil_halt_until_a_reset() {
        let (mut cpu, mut bus) = boot::<W65c02s>(&[0xdb, 0xe8]);
        assert_eq!(cpu.step(&mut bus), 1);
        cpu.set_irq(true);
        cpu.set_nmi(true);
        assert_eq!(run(&mut cpu, &mut bus, 3), [1, 1, 1]);
        assert_eq!((cpu.state(), cpu.pc), (State::Stopped, 0x0201));
        cpu.reset(&mut bus);
        assert_eq!((cpu.state(), cpu.pc), (State::Running, START));
        let (mut cpu, mut bus) = boot::<M6502>(&[0x02, 0xe8]);
        assert_eq!(cpu.step(&mut bus), 5);
        assert_eq!(run(&mut cpu, &mut bus, 2), [1, 1]);
        assert_eq!(cpu.state(), State::Jammed);
        cpu.reset(&mut bus);
        assert_eq!(cpu.state(), State::Running);
    }

    #[test]
    fn the_so_pin_sets_v_on_its_rising_edge() {
        let (mut cpu, mut bus) = boot::<M6502>(&[0xb8, 0xea]);
        cpu.set_so(true);
        assert_eq!(cpu.p() & FLAG_V, FLAG_V);
        cpu.step(&mut bus);
        cpu.set_so(true);
        assert_eq!(cpu.p() & FLAG_V, 0);
        cpu.set_so(false);
        cpu.set_so(true);
        assert_eq!(cpu.p() & FLAG_V, FLAG_V);
    }

    // ---- Reset, snapshots ----

    #[test]
    fn the_reset_takes_7_cycles_and_sets_i_and_the_cmos_clears_d() {
        fn check<M: Model>() -> Cpu<M> {
            let mut bus = TestBus::new();
            bus.set_vector(VECTOR_RESET, 0x1234);
            let mut cpu = Cpu::<M>::new();
            assert_eq!((cpu.a, cpu.x, cpu.y, cpu.s, cpu.p()), (0, 0x80, 0, 0, 0x36));
            cpu.set_p(0x38);
            cpu.set_nmi(true);
            cpu.reset(&mut bus);
            assert_eq!(bus.take_log().len(), 7);
            assert_eq!((cpu.pc, cpu.s, cpu.cycles()), (0x1234, 0xfd, 7));
            assert!(!cpu.nmi_pending());
            cpu
        }
        assert_eq!(check::<M6502>().p(), 0x3c);
        assert_eq!(check::<R65c02>().p(), 0x34);
    }

    #[test]
    fn a_clone_is_a_snapshot() {
        let mut rng = Rng(2026);
        let mut bus = TestBus::new();
        bus.logging = false;
        for byte in &mut bus.mem {
            *byte = rng.byte();
        }
        bus.set_vector(VECTOR_RESET, START);
        let mut cpu = Cpu::<R65c02>::new();
        cpu.reset(&mut bus);
        let mut taken = Vec::new();
        for i in 0..5000 {
            if i % 1000 == 0 {
                taken.push((cpu.clone(), bus.clone()));
            }
            cpu.set_irq(i % 300 < 20);
            cpu.step(&mut bus);
        }
        let end = (cpu.clone(), bus.mem.clone());
        // Each snapshot, run again with the same lines, ends in the same state.
        for (n, (mut cpu, mut bus)) in taken.into_iter().enumerate() {
            for i in n * 1000..5000 {
                cpu.set_irq(i % 300 < 20);
                cpu.step(&mut bus);
            }
            assert_eq!(cpu, end.0);
            assert_eq!(bus.mem, end.1);
        }
        // Equality is on the flags as they read, however they were set.
        let mut a = Cpu::<M6502>::new();
        let mut b = Cpu::<M6502>::new();
        a.set_p(0x30);
        b.set_p(0x30);
        a.n = 0x12;
        a.z = 0x34;
        assert_eq!(a, b);
    }

    // ---- Against the mos6502 crate ----

    /// The `mos6502` crate's bus: the same memory, every access logged, the lines it polls.
    #[derive(Clone, Default)]
    struct TheirBus {
        mem: Vec<u8>,
        log: Vec<Access>,
        irq: bool,
        nmi: bool,
    }

    impl mos6502::memory::Bus for TheirBus {
        fn get_byte(&mut self, address: u16) -> u8 {
            self.log.push(Access::Read(address));
            self.mem[usize::from(address)]
        }

        fn set_byte(&mut self, address: u16, value: u8) {
            self.log.push(Access::Write(address, value));
            self.mem[usize::from(address)] = value;
        }

        fn irq_pending(&mut self) -> bool {
            self.irq
        }

        fn nmi_pending(&mut self) -> bool {
            self.nmi
        }
    }

    /// How a step of the two cores differed.
    #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
    enum Difference {
        /// One took an interrupt after the instruction, the other did not.
        Interrupt,
        /// The registers after the step (the flags among them).
        Registers,
        /// Only the flags.
        Flags,
        /// The same accesses in another order.
        Order,
        /// Other accesses.
        Accesses,
        /// Other cycles.
        Cycles,
    }

    /// The key of a difference that comes from an interrupt's entry, not from an opcode.
    const ENTRY: u16 = 0x100;

    const CMOS: &[&str] = &["g65sc02", "r65c02", "w65c02s"];
    const ALL: &[&str] = &["m6502", "g65sc02", "r65c02", "w65c02s"];

    /// A difference between `mos6502` 0.10.1 and this core, checked against MAME's source (which
    /// this core follows).
    struct Known {
        /// The models (MAME's names) it shows on.
        models: &'static [&'static str],
        /// The opcodes ([`ENTRY`] for an interrupt's entry).
        ops: &'static [u16],
        /// Only in decimal mode.
        decimal: bool,
        kinds: &'static [Difference],
        /// MAME's behaviour, then `mos6502`'s.
        why: &'static str,
    }

    /// Everything `mos6502` does otherwise, as the differential test finds it. Not seen there:
    /// MAME's R65C02 has WAI and STP, `mos6502`'s runs the NMOS's SBX and DCP at `$CB` and
    /// `$DB` (the test stops at WAI and STP).
    const KNOWN: &[Known] = &[
        Known {
            models: ALL,
            ops: &[0x20],
            decimal: false,
            kinds: &[Difference::Order],
            why: "JSR: MAME (`jsr_adr`) reads the low byte, the stack, pushes, then reads the high \
                  byte; mos6502 reads both bytes first",
        },
        Known {
            models: ALL,
            ops: &[0x00, 0x40],
            decimal: false,
            kinds: &[Difference::Interrupt],
            why: "BRK, RTI: MAME looks at an IRQ with the I flag they leave (only CLI, SEI and \
                  PLP change it after the prefetch); mos6502 with the I flag from before them",
        },
        Known {
            models: &["m6502"],
            ops: &[
                0x13, 0x1b, 0x1e, 0x1f, 0x33, 0x3b, 0x3e, 0x3f, 0x53, 0x5b, 0x5e, 0x5f, 0x73, 0x7b,
                0x7e, 0x7f, 0xd3, 0xdb, 0xde, 0xdf, 0xf3, 0xfb, 0xfe, 0xff,
            ],
            decimal: false,
            kinds: &[Difference::Cycles],
            why: "read-modify-write abs,X, abs,Y, (zp),Y: MAME's extra cycle is always there (7 \
                  and 8 cycles); mos6502 adds one more across a page",
        },
        Known {
            models: CMOS,
            ops: &[0x1e, 0x3e, 0x5e, 0x7e, 0xde, 0xfe],
            decimal: false,
            kinds: &[Difference::Cycles],
            why: "read-modify-write abs,X: MAME's 65C02s take 7 cycles (`asl_c_abx`), its \
                  W65C02S 6, 7 across a page (`asl_s_abx`); mos6502 7, 8 across a page",
        },
        Known {
            models: &["m6502"],
            ops: &[
                0x02, 0x12, 0x22, 0x32, 0x42, 0x52, 0x62, 0x72, 0x92, 0xb2, 0xd2, 0xf2,
            ],
            decimal: false,
            kinds: &[
                Difference::Registers,
                Difference::Interrupt,
                Difference::Accesses,
                Difference::Cycles,
            ],
            why: "KIL: MAME (`kil_non`) locks up after 5 cycles, its program counter 2 bytes on, \
                  until a reset; mos6502 after 2, 1 byte on, and still takes interrupts",
        },
        Known {
            models: &["m6502"],
            ops: &[0x8b, 0x93, 0x9b, 0x9c, 0x9e, 0x9f, 0xab, 0xbb],
            decimal: false,
            kinds: &[
                Difference::Registers,
                Difference::Flags,
                Difference::Accesses,
            ],
            why: "the unstable undocumented ANE, SHA, SHS, SHY, SHX, LXA, LAS: MAME's \
                  (visual6502's) ANE is A AND X AND #, LXA A = X = #, LAS A = value OR $51 and \
                  X = $FF; mos6502 has other versions",
        },
        Known {
            models: &["m6502"],
            ops: &[0x6b],
            decimal: true,
            kinds: &[Difference::Registers, Difference::Flags],
            why: "ARR in decimal mode: MAME (`do_arr_d`) adjusts the digits; mos6502 does not",
        },
        Known {
            models: &["m6502"],
            ops: &[
                0x61, 0x63, 0x65, 0x67, 0x69, 0x6d, 0x6f, 0x71, 0x73, 0x75, 0x77, 0x79, 0x7b, 0x7d,
                0x7f, 0xe1, 0xe3, 0xe5, 0xe7, 0xe9, 0xeb, 0xed, 0xef, 0xf1, 0xf3, 0xf5, 0xf7, 0xf9,
                0xfb, 0xfd, 0xff,
            ],
            decimal: true,
            kinds: &[Difference::Flags],
            why: "the NMOS's decimal ADC and SBC (RRA, ISB): MAME (`do_adc_d`, `do_sbc_d`) sets \
                  ADC's N and V from the sum before the high digit's adjustment and SBC's flags \
                  from the binary difference; mos6502 otherwise, valid BCD operands too",
        },
        Known {
            models: CMOS,
            ops: &[0x61, 0x65, 0x69, 0x6d, 0x71, 0x72, 0x75, 0x79, 0x7d],
            decimal: true,
            kinds: &[Difference::Flags],
            why: "the 65C02's decimal ADC: MAME sets V as the NMOS does (`do_adc_d`); mos6502 \
                  from the binary sum",
        },
        Known {
            models: CMOS,
            ops: &[0xe1, 0xe5, 0xe9, 0xed, 0xf1, 0xf2, 0xf5, 0xf9, 0xfd],
            decimal: true,
            kinds: &[Difference::Registers],
            why: "the 65C02's decimal SBC on digits beyond 9: MAME (`do_sbc_cd`) carries the low \
                  digit's adjustment into the high one; mos6502 does not (the same on valid BCD)",
        },
        Known {
            models: CMOS,
            ops: &[ENTRY],
            decimal: false,
            kinds: &[Difference::Flags],
            why: "an interrupt's entry on the 65C02: MAME (`brk_c_imp`) clears D; mos6502 does \
                  not",
        },
        Known {
            models: CMOS,
            ops: &[0x80],
            decimal: false,
            kinds: &[Difference::Cycles],
            why: "BRA: MAME (`bra_rel`) 3 cycles, 4 across a page; mos6502 one more",
        },
        Known {
            models: CMOS,
            ops: &[0x5c],
            decimal: false,
            kinds: &[Difference::Cycles],
            why: "$5C: MAME's NOP of 8 cycles (`nop_c_aba`); mos6502 9",
        },
        Known {
            models: CMOS,
            ops: &[0xdc, 0xfc],
            decimal: false,
            kinds: &[Difference::Cycles],
            why: "$DC, $FC: MAME's NOPs of 4 cycles (`nop_c_abx`, `nop_s_abx`); mos6502 adds one \
                  across a page",
        },
        Known {
            models: &["g65sc02"],
            ops: &[
                0x07, 0x0f, 0x17, 0x1f, 0x27, 0x2f, 0x37, 0x3f, 0x47, 0x4f, 0x57, 0x5f, 0x67, 0x6f,
                0x77, 0x7f, 0x87, 0x8f, 0x97, 0x9f, 0xa7, 0xaf, 0xb7, 0xbf, 0xc7, 0xcb, 0xcf, 0xd7,
                0xdb, 0xdf, 0xe7, 0xef, 0xf7, 0xff,
            ],
            decimal: false,
            kinds: &[
                Difference::Registers,
                Difference::Flags,
                Difference::Accesses,
                Difference::Cycles,
            ],
            why: "the G65SC02 (and W65C02) without the bit instructions: MAME runs these as NOPs \
                  of 1 cycle (`nop_c_imp`); mos6502 runs the NMOS's undocumented instructions",
        },
        Known {
            models: &["r65c02", "w65c02s"],
            ops: &[
                0x0f, 0x1f, 0x2f, 0x3f, 0x4f, 0x5f, 0x6f, 0x7f, 0x8f, 0x9f, 0xaf, 0xbf, 0xcf, 0xdf,
                0xef, 0xff,
            ],
            decimal: false,
            kinds: &[Difference::Order, Difference::Cycles],
            why: "BBR, BBS: MAME (`bbr_zpb`) reads the zero page byte (twice) before the offset, \
                  and takes 5 cycles, 6 if it branches, 7 across a page; mos6502 reads the offset \
                  first and takes 5",
        },
    ];

    /// The known difference that explains `difference` at `op`, if any.
    fn known(model: &str, op: u16, decimal: bool, difference: Difference) -> Option<usize> {
        KNOWN.iter().position(|k| {
            k.models.contains(&model)
                && k.ops.contains(&op)
                && (decimal || !k.decimal)
                && k.kinds.contains(&difference)
        })
    }

    /// The accesses that reach the bus as reads and writes (not the dummy ones).
    fn real(log: &[Access]) -> Vec<Access> {
        log.iter()
            .filter_map(|a| match *a {
                Access::Fetch(x) | Access::Arg(x) | Access::Read(x) => Some(Access::Read(x)),
                Access::Write(x, v) => Some(Access::Write(x, v)),
                _ => None,
            })
            .collect()
    }

    /// Whether `short` is in `long` in order (`long` may have more), the dummy accesses of
    /// `long` taken as reads and writes.
    fn subsequence(short: &[Access], long: &[Access]) -> bool {
        let mut rest = long.iter().map(|a| match *a {
            Access::Fetch(x) | Access::Arg(x) | Access::Read(x) | Access::DummyRead(x) => {
                Access::Read(x)
            }
            Access::Write(x, v) | Access::DummyWrite(x, v) => Access::Write(x, v),
        });
        short.iter().all(|s| rest.any(|l| l == *s))
    }

    /// Whether the log ends with an interrupt entry's pushes and vector reads.
    fn ends_with_entry(log: &[Access]) -> bool {
        let n = log.len();
        n >= 5
            && matches!(log[n - 5..], [Access::Write(..), Access::Write(..), Access::Write(..), Access::Read(a), Access::Read(b)]
                if (a == VECTOR_IRQ || a == VECTOR_NMI) && b == a + 1)
    }

    /// What the differential test found: the differences by (opcode or [`ENTRY`], decimal mode,
    /// kind), and the steps compared.
    type Found = (
        std::collections::BTreeMap<(u16, bool, Difference), u64>,
        u64,
    );

    /// Runs random programs (random memory, registers, interrupt lines) on both cores, step by
    /// step, and compares the registers, the accesses that reach the bus (their order too), the
    /// cycles, and whether an interrupt is taken; after a difference, `mos6502` starts again
    /// from this core's state.
    #[expect(clippy::too_many_lines, reason = "one step compared from start to end")]
    fn differential<M: Model, V: mos6502::Variant>(
        theirs_new: impl Fn(TheirBus) -> mos6502::cpu::CPU<TheirBus, V>,
        seeds: std::ops::Range<u64>,
        steps: usize,
    ) -> Found {
        use mos6502::registers::{StackPointer, Status};
        let mut found = std::collections::BTreeMap::new();
        let mut total = 0;
        for seed in seeds {
            let mut rng = Rng(model_seed::<M>(seed));
            let mut mem: Vec<u8> = (0..0x1_0000).map(|_| rng.byte()).collect();
            // Few KILs, WAIs and STPs, which end a run.
            let ends = |b: u8| {
                if M::CMOS {
                    M::WAIT_STOP && (b == 0xcb || b == 0xdb)
                } else {
                    b & 0x0f == 0x02 && !matches!(b, 0x82 | 0xc2 | 0xe2)
                }
            };
            for byte in &mut mem {
                if ends(*byte) && !rng.next().is_multiple_of(32) {
                    *byte = 0xea;
                }
            }
            let mut ours = Cpu::<M>::new();
            ours.pc = (rng.next() as u16) | 0x0400;
            ours.a = rng.byte();
            ours.x = rng.byte();
            ours.y = rng.byte();
            ours.set_p(rng.byte());
            ours.s = rng.byte();
            let mut obus = TestBus {
                mem: mem.clone(),
                log: Vec::new(),
                logging: true,
            };
            let mut theirs = theirs_new(TheirBus {
                mem,
                ..TheirBus::default()
            });
            let sync = |theirs: &mut mos6502::cpu::CPU<TheirBus, V>, ours: &Cpu<M>, mem: &[u8]| {
                let r = &mut theirs.registers;
                r.program_counter = ours.pc;
                r.accumulator = ours.a;
                r.index_x = ours.x;
                r.index_y = ours.y;
                r.status = Status::from_bits_truncate(ours.p());
                r.stack_pointer = StackPointer(ours.s);
                theirs.memory.mem.copy_from_slice(mem);
            };
            sync(&mut theirs, &ours, &obus.mem);
            let irq_every = 1 + rng.next() % 300;
            let nmi_every = 1 + rng.next() % 3000;
            let mut lines = (false, false);
            for _ in 0..steps {
                let op = obus.byte(ours.pc);
                if ours.state() != State::Running || M::WAIT_STOP && (op == 0xcb || op == 0xdb) {
                    // KIL; WAI and STP (`mos6502` has neither on its R65C02, and waits otherwise
                    // on its W65C02S, looking at the lines after the instruction): the run ends.
                    break;
                }
                total += 1;
                let decimal = ours.d;
                // The lines as the look after this instruction sees them.
                let mut next = lines;
                next.0 ^= rng.next().is_multiple_of(irq_every);
                next.1 ^= rng.next().is_multiple_of(nmi_every);
                theirs.memory.irq = next.0;
                theirs.memory.nmi = next.1;
                let their_cycles = theirs.cycles;
                let running = theirs.single_step();
                let their_cycles = (theirs.cycles - their_cycles) as u32;
                let their_log = std::mem::take(&mut theirs.memory.log);
                let their_entry =
                    ends_with_entry(&their_log) && !(op == 0x00 && their_log.len() == 6);
                ours.set_irq(lines.0);
                ours.set_nmi(lines.1);
                let mut our_cycles = ours.step(&mut obus);
                let mut our_log = obus.take_log();
                ours.set_irq(next.0);
                ours.set_nmi(next.1);
                lines = next;
                // An interrupt before the next instruction: ours takes it as a step of its own,
                // theirs at the end of the instruction's (counting no cycles for it).
                let our_entry = ours.state() == State::Running
                    && (ours.nmi_pending || (ours.irq && !ours.seen_i));
                if our_entry {
                    our_cycles += ours.step(&mut obus);
                    let entry = obus.take_log();
                    // The opcode fetch the entry drops: not done by `mos6502`.
                    our_log.extend_from_slice(&entry[1..]);
                }
                let ours_now = (ours.pc, ours.a, ours.x, ours.y, ours.p(), ours.s);
                let r = &theirs.registers;
                let theirs_now = (
                    r.program_counter,
                    r.accumulator,
                    r.index_x,
                    r.index_y,
                    r.status.bits() | 0x30,
                    r.stack_pointer.0,
                );
                let our_real = real(&our_log);
                let mut at = u16::from(op);
                let difference = if our_entry != their_entry {
                    Some(Difference::Interrupt)
                } else if our_entry && M::CMOS && {
                    let mut cleared = theirs_now;
                    cleared.4 &= !FLAG_D;
                    cleared == ours_now && theirs_now != ours_now
                } {
                    at = ENTRY;
                    Some(Difference::Flags)
                } else if ours_now != theirs_now || !running {
                    let (mut a, mut b) = (ours_now, theirs_now);
                    a.4 = 0;
                    b.4 = 0;
                    Some(if a == b && running {
                        Difference::Flags
                    } else {
                        Difference::Registers
                    })
                } else if our_real != their_log && !subsequence(&their_log, &our_log) {
                    // (Their reads of what ours reads as dummy cycles are no difference.)
                    let (mut a, mut b) = (our_real.clone(), their_log.clone());
                    a.sort();
                    b.sort();
                    Some(if a == b {
                        Difference::Order
                    } else {
                        Difference::Accesses
                    })
                } else if our_cycles != their_cycles + 7 * u32::from(our_entry) {
                    Some(Difference::Cycles)
                } else {
                    None
                };
                if let Some(difference) = difference {
                    assert!(
                        known(M::NAME, at, decimal, difference).is_some(),
                        "{} opcode {op:02x}, decimal {decimal}: {difference:?}\n  ours {ours_now:x?}, \
                         {our_cycles} cycles, {our_log:x?}\n  theirs {theirs_now:x?}, {their_cycles} \
                         cycles, {their_log:x?}",
                        M::NAME
                    );
                    *found.entry((at, decimal, difference)).or_insert(0) += 1;
                    sync(&mut theirs, &ours, &obus.mem);
                    if theirs.wait_state() != mos6502::cpu::WaitState::Running {
                        break;
                    }
                }
            }
        }
        (found, total)
    }

    #[test]
    fn differential_against_the_mos6502_crate() {
        use mos6502::cpu::CPU;
        use mos6502::instruction::{Mos65C02, Nmos6502};
        let runs = [
            (
                "m6502",
                differential::<M6502, _>(|bus| CPU::new(bus, Nmos6502), 0..300, 3000),
            ),
            (
                "g65sc02",
                differential::<G65sc02, _>(
                    |bus| CPU::new(bus, Mos65C02::<false, false>),
                    0..150,
                    3000,
                ),
            ),
            (
                "r65c02",
                differential::<R65c02, _>(
                    |bus| CPU::new(bus, Mos65C02::<true, false>),
                    0..150,
                    3000,
                ),
            ),
            (
                "w65c02s",
                differential::<W65c02s, _>(
                    |bus| CPU::new(bus, Mos65C02::<true, true>),
                    0..150,
                    3000,
                ),
            ),
        ];
        // Every known difference shows, so that the list stays true.
        let mut seen = [false; KNOWN.len()];
        for (model, (found, total)) in &runs {
            let differing: u64 = found.values().sum();
            println!("{model}: {total} steps, {differing} with a known difference");
            assert!(*total > 100_000, "{model}: {total} steps");
            let mut counts = [0u64; KNOWN.len()];
            for (&(op, decimal, difference), count) in found {
                if let Some(k) = known(model, op, decimal, difference) {
                    counts[k] += count;
                }
            }
            for (k, count) in counts.iter().enumerate() {
                if *count > 0 {
                    seen[k] = true;
                    println!("  {count:6} {}", KNOWN[k].why);
                }
            }
        }
        for (k, seen) in seen.iter().enumerate() {
            assert!(seen, "not seen: {}", KNOWN[k].why);
        }
    }
}
