//! The Intel 8086 (and 8088) and the NEC V20, as MAME models them: the CPU of Energopribor's
//! Debut-M (the Soviet КР1810ВМ86, an 8086) and of I-Star's Chess King (a V20). Follows MAME's
//! `src/devices/cpu/i86/` for the 8086 (`i86.cpp`, `i86inline.h`; BSD-3-Clause, copyright
//! Carl) and `src/devices/cpu/nec/` for the V20 (`nec.cpp`, `necinstr.hxx`, `necmacro.h`,
//! `necea.h`; BSD-3-Clause, copyright Bryan McPhail).
//!
//! - [`Cpu`]: the registers (AX, CX, DX, BX, SP, BP, SI, DI, the segment registers ES, CS, SS
//!   and DS, IP), the flags, kept as MAME keeps them (the last results they come from), the
//!   interrupt lines and, for the V20, the prefetch queue as MAME counts it. [`I8086`] and
//!   [`V20`] are its two kinds: one core, the differences settled when it is compiled.
//! - [`Bus`]: the machine around it: memory (20-bit addresses), the I/O ports, the interrupt
//!   acknowledge cycle (the vector the interrupting device puts on the bus), and the 8086's S5
//!   status pin, which shows the interrupt flag (MAME's `if_handler`).
//!
//! What the instructions compute is checked against real chips (SingleStepTests, `tests/conformance`),
//! which MAME's do not all follow: where they differ on a documented instruction, the chip is right.
//!
//! The 8086 runs its whole instruction set as MAME's `i8086_cpu_device` does, its undocumented
//! opcodes included (0x60 to 0x6F as conditional jumps, 0xC0, 0xC1, 0xC8 and 0xC9 as returns,
//! SALC, POP CS, 0xF1 as LOCK), with MAME's flags (MUL and IMUL set the zero flag, DIV and IDIV
//! too) and MAME's cycle table (`m_i8086_timing`, which MAME uses for the 8088 as well, and its
//! effective address table); MAME's timings are not the data sheet's everywhere (an interrupt
//! costs nothing, INT n nothing, a NOP 2), and are kept as they are. The V20 runs the 8086's
//! set with NEC's flags (MUL leaves the zero flag, DIV sets the carry and overflow flags, AAD
//! always works in base 10, shifts by more than one leave the overflow flag), the 80186
//! instructions NEC added (PUSH immediate, PUSHA, POPA, IMUL immediate, shifts by an immediate,
//! PREPARE/ENTER, DISPOSE/LEAVE, CHKIND/BOUND, INM/INS and OUTM/OUTS, REPC and REPNC) and its
//! own 0x0F group (TEST1, CLR1, SET1, NOT1, ADD4S, SUB4S, CMP4S, ROL4, ROR4, INS and EXT), with
//! the V20 column of MAME's cycle counts and MAME's model of its 4-byte prefetch queue.
//!
//! [`Cpu::step`] runs one instruction (with its prefixes; a repeated string instruction runs
//! for a few hundred cycles at most, then goes on at the next step, as MAME's go on at the next
//! time slice) and returns the clock cycles it took:
//!
//! ```text
//! let clocks = cpu.step(&mut bus);
//! ```
//!
//! Interrupts: INTR is a level ([`Cpu::set_irq`], or [`Cpu::hold_irq`] for MAME's `HOLD_LINE`:
//! asserted until acknowledged; the V20 drops its request when it takes it, as MAME's does),
//! taken before an instruction while the interrupt flag is set, never right after STI on the
//! 8086, nor after a load of SS or a segment register. NMI latches on its rising edge
//! ([`Cpu::set_nmi`]) and calls vector 2. An interrupt is taken at the start of a step, which
//! then runs the first instruction of its handler.
//!
//! Left out, as neither machine's program uses them: the V20's 8080 emulation mode (BRKEM,
//! RETEM, CALLN: BRKEM stops the CPU and sets [`Cpu::fault`]), the V30 (its flag quirks and
//! cycle column), the trap flag's single step (the flag is kept, the trap not taken), the
//! 8086's TEST pin (WAIT goes on at once) and the LOCK pin, and the 8087 escape opcodes' data
//! (they read their operand and do nothing, as in MAME).
use super::Halt;

use alu::PARITY_TABLE;
use string::RepState;
use timing::EA_TIMING;

mod alu;
mod exec;
mod nec;
mod string;
mod timing;

/// The carry flag.
pub const CARRY: u16 = 0x0001;
/// The parity flag: even parity of the result's low byte.
pub const PARITY: u16 = 0x0004;
/// The auxiliary carry flag: a carry or borrow out of bit 3.
pub const AUX: u16 = 0x0010;
/// The zero flag.
pub const ZERO: u16 = 0x0040;
/// The sign flag.
pub const SIGN: u16 = 0x0080;
/// The trap flag.
pub const TRAP: u16 = 0x0100;
/// The interrupt flag: INTR is taken while it is set.
pub const INTERRUPT: u16 = 0x0200;
/// The direction flag: string instructions step down while it is set.
pub const DIRECTION: u16 = 0x0400;
/// The overflow flag.
pub const OVERFLOW: u16 = 0x0800;

/// The word registers' places.
pub const AX: usize = 0;
pub const CX: usize = 1;
pub const DX: usize = 2;
pub const BX: usize = 3;
pub const SP: usize = 4;
pub const BP: usize = 5;
pub const SI: usize = 6;
pub const DI: usize = 7;

/// The segment registers' places.
pub const ES: usize = 0;
pub const CS: usize = 1;
pub const SS: usize = 2;
pub const DS: usize = 3;

/// No segment override.
const NO_PREFIX: u8 = 0xff;

/// The 20-bit address space.
const ADDRESS_MASK: u32 = 0xf_ffff;

/// The V20's prefetch queue: its size in bytes and the cycles a byte takes to fetch.
const PREFETCH_SIZE: i32 = 4;
const PREFETCH_CYCLES: u32 = 4;

/// What the CPU sees of its machine. The calls are monomorphised: a machine's bus is a plain
/// struct, its devices fields of it. Only memory is required.
pub trait Bus {
    /// Reads memory at a 20-bit address.
    fn read(&mut self, address: u32) -> u8;

    /// Writes memory.
    fn write(&mut self, address: u32, value: u8);

    /// Reads a word, low byte first (the next address wraps at 1 MB).
    #[inline(always)]
    fn read_word(&mut self, address: u32) -> u16 {
        let low = self.read(address);
        let high = self.read((address + 1) & ADDRESS_MASK);
        u16::from_le_bytes([low, high])
    }

    /// Writes a word, low byte first.
    #[inline(always)]
    fn write_word(&mut self, address: u32, value: u16) {
        let [low, high] = value.to_le_bytes();
        self.write(address, low);
        self.write((address + 1) & ADDRESS_MASK, high);
    }

    /// Reads an instruction byte: memory by default.
    #[inline(always)]
    fn fetch(&mut self, address: u32) -> u8 {
        self.read(address)
    }

    /// Reads an I/O port (a byte).
    fn input(&mut self, _port: u16) -> u8 {
        0xff
    }

    /// Writes an I/O port (a byte).
    fn output(&mut self, _port: u16, _value: u8) {}

    /// Reads a word from two I/O ports, `port` the low byte.
    fn input_word(&mut self, port: u16) -> u16 {
        let low = self.input(port);
        let high = self.input(port.wrapping_add(1));
        u16::from_le_bytes([low, high])
    }

    /// Writes a word to two I/O ports, `port` the low byte.
    fn output_word(&mut self, port: u16, value: u16) {
        let [low, high] = value.to_le_bytes();
        self.output(port, low);
        self.output(port.wrapping_add(1), high);
    }

    /// The interrupt acknowledge cycle: the vector the interrupting device puts on the bus.
    fn interrupt_ack(&mut self) -> u8 {
        0xff
    }

    /// The interrupt flag changed (the 8086's S5 status pin, MAME's `if_handler`): called after
    /// the instruction that changed it. The V20 does not call it.
    fn interrupt_flag(&mut self, _set: bool) {}
}

/// An 8086 (`NEC` false) or a V20 (`NEC` true): its registers and interrupt state. A clone is
/// a snapshot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cpu<const NEC: bool> {
    regs: [u16; 8],
    sregs: [u16; 4],
    ip: u16,
    /// Where the instruction under way started (its prefixes included).
    prev_ip: u16,
    // The flags, as the results they come from.
    carry: u32,
    overflow: u32,
    aux: u32,
    sign: u16,
    zero: u16,
    parity: u8,
    trap: bool,
    iflag: bool,
    direction: bool,
    // The instruction under way.
    modrm: u8,
    prefix: u8,
    ea: u32,
    eo: u16,
    /// The segment base of the last effective address (for the second word of a pointer).
    ea_base: u32,
    clocks: u32,
    // Interrupts.
    irq_line: bool,
    irq_hold: bool,
    nmi_line: bool,
    nmi_pending: bool,
    /// Instructions to run before an interrupt can be taken.
    no_interrupt: u8,
    halted: bool,
    // The V20's prefetch queue, as MAME counts it.
    prefetch_count: i32,
    prefetch_reset: bool,
    cur_cycles: u32,
    rep: Option<RepState>,
    /// An instruction the core does not run was met.
    fault: bool,
    cycles: u64,
}

/// An Intel 8086 or 8088 (MAME times both alike).
pub type I8086 = Cpu<false>;
/// A NEC V20.
pub type V20 = Cpu<true>;

impl<const NEC: bool> Default for Cpu<NEC> {
    fn default() -> Self {
        Cpu::new()
    }
}

impl<const NEC: bool> Cpu<NEC> {
    /// The CPU after a reset: CS 0xFFFF, IP 0, the other segment registers 0, the general
    /// registers clear, the interrupt flag clear.
    pub fn new() -> Self {
        let mut cpu = Cpu {
            regs: [0; 8],
            sregs: [0; 4],
            ip: 0,
            prev_ip: 0,
            carry: 0,
            overflow: 0,
            aux: 0,
            sign: 0,
            zero: 1,
            parity: 1,
            trap: false,
            iflag: false,
            direction: false,
            modrm: 0,
            prefix: NO_PREFIX,
            ea: 0,
            eo: 0,
            ea_base: 0,
            clocks: 0,
            irq_line: false,
            irq_hold: false,
            nmi_line: false,
            nmi_pending: false,
            no_interrupt: 0,
            halted: false,
            prefetch_count: 0,
            prefetch_reset: false,
            cur_cycles: 0,
            rep: None,
            fault: false,
            cycles: 0,
        };
        cpu.reset();
        cpu
    }

    /// The RESET line: CS 0xFFFF, IP, DS, SS and ES 0, the flags clear (the V20 clears its
    /// general registers too, as MAME's does; the 8086 keeps them), out of HLT. The interrupt
    /// lines keep their levels.
    pub fn reset(&mut self) {
        if NEC {
            self.regs = [0; 8];
        }
        self.sregs = [0, 0xffff, 0, 0];
        self.ip = 0;
        self.prev_ip = 0;
        self.carry = 0;
        self.overflow = 0;
        self.aux = 0;
        self.sign = 0;
        self.zero = 1;
        self.parity = 1;
        self.trap = false;
        self.iflag = false;
        self.direction = false;
        self.prefix = NO_PREFIX;
        self.nmi_pending = false;
        self.no_interrupt = 0;
        self.halted = false;
        self.prefetch_count = 0;
        self.prefetch_reset = true;
        self.cur_cycles = 0;
        self.rep = None;
        self.fault = false;
    }

    /// Sets the INTR line: true while it is asserted.
    pub fn set_irq(&mut self, asserted: bool) {
        self.irq_line = asserted;
        self.irq_hold = false;
        if NEC && asserted {
            self.halted = false;
        }
    }

    /// Asserts INTR until the CPU acknowledges the interrupt (MAME's `HOLD_LINE`).
    pub fn hold_irq(&mut self) {
        self.irq_line = true;
        self.irq_hold = true;
        if NEC {
            self.halted = false;
        }
    }

    /// Sets the NMI line: its rising edge latches a non-maskable interrupt (vector 2).
    pub fn set_nmi(&mut self, asserted: bool) {
        if asserted && !self.nmi_line {
            self.nmi_pending = true;
            if NEC {
                self.halted = false;
            }
        }
        self.nmi_line = asserted;
    }

    /// The INTR line is asserted.
    pub fn irq(&self) -> bool {
        self.irq_line
    }

    /// Clock cycles run since power-on.
    pub fn cycles(&self) -> u64 {
        self.cycles
    }

    /// The CPU waits in HLT for an interrupt.
    pub fn halted(&self) -> bool {
        self.halted
    }

    /// The CPU met an instruction this core does not run (the V20's BRKEM): it stopped there.
    pub fn fault(&self) -> bool {
        self.fault
    }

    /// The instruction pointer.
    pub fn ip(&self) -> u16 {
        self.ip
    }

    /// Sets the instruction pointer.
    pub fn set_ip(&mut self, ip: u16) {
        self.ip = ip;
        self.prefetch_reset = true;
    }

    /// The linear address of the next instruction: CS × 16 + IP.
    pub fn pc(&self) -> u32 {
        ((u32::from(self.sregs[CS]) << 4) + u32::from(self.ip)) & ADDRESS_MASK
    }

    /// A word register (`AX` … `DI`).
    pub fn reg(&self, r: usize) -> u16 {
        self.regs[r & 7]
    }

    /// Sets a word register.
    pub fn set_reg(&mut self, r: usize, value: u16) {
        self.regs[r & 7] = value;
    }

    /// A segment register (`ES`, `CS`, `SS`, `DS`).
    pub fn sreg(&self, s: usize) -> u16 {
        self.sregs[s & 3]
    }

    /// Sets a segment register.
    pub fn set_sreg(&mut self, s: usize, value: u16) {
        self.sregs[s & 3] = value;
    }

    /// The flags as PUSHF pushes them (bits 12 to 15 set).
    pub fn flags(&self) -> u16 {
        self.compress_flags()
    }

    /// Sets the flags as POPF does.
    pub fn set_flags(&mut self, flags: u16) {
        self.expand_flags(flags);
    }

    // ---- Registers ----

    #[inline(always)]
    fn r8(&self, r: u8) -> u8 {
        let word = self.regs[usize::from(r & 3)];
        if r & 4 != 0 {
            (word >> 8) as u8
        } else {
            word as u8
        }
    }

    #[inline(always)]
    fn set_r8(&mut self, r: u8, value: u8) {
        let i = usize::from(r & 3);
        if r & 4 != 0 {
            self.regs[i] = (self.regs[i] & 0x00ff) | u16::from(value) << 8;
        } else {
            self.regs[i] = (self.regs[i] & 0xff00) | u16::from(value);
        }
    }

    #[inline(always)]
    fn al(&self) -> u8 {
        self.regs[AX] as u8
    }

    #[inline(always)]
    fn ah(&self) -> u8 {
        (self.regs[AX] >> 8) as u8
    }

    #[inline(always)]
    fn set_al(&mut self, value: u8) {
        self.set_r8(0, value);
    }

    #[inline(always)]
    fn set_ah(&mut self, value: u8) {
        self.set_r8(4, value);
    }

    // ---- Flags ----

    #[inline(always)]
    fn cf(&self) -> bool {
        self.carry != 0
    }

    #[inline(always)]
    fn zf(&self) -> bool {
        self.zero == 0
    }

    #[inline(always)]
    fn sf(&self) -> bool {
        self.sign & 0x8000 != 0
    }

    #[inline(always)]
    fn of(&self) -> bool {
        self.overflow != 0
    }

    #[inline(always)]
    fn pf(&self) -> bool {
        PARITY_TABLE[usize::from(self.parity)]
    }

    #[inline(always)]
    fn af(&self) -> bool {
        self.aux != 0
    }

    fn compress_flags(&self) -> u16 {
        u16::from(self.cf())
            | 0x0002
            | u16::from(self.pf()) << 2
            | u16::from(self.af()) << 4
            | u16::from(self.zf()) << 6
            | u16::from(self.sf()) << 7
            | u16::from(self.trap) << 8
            | u16::from(self.iflag) << 9
            | u16::from(self.direction) << 10
            | u16::from(self.of()) << 11
            | 0xf000
    }

    fn expand_flags(&mut self, flags: u16) {
        self.carry = u32::from(flags & CARRY);
        self.parity = u8::from(flags & PARITY == 0);
        self.aux = u32::from(flags & AUX);
        self.zero = u16::from(flags & ZERO == 0);
        self.sign = if flags & SIGN != 0 { 0x8000 } else { 0 };
        self.trap = flags & TRAP != 0;
        self.iflag = flags & INTERRUPT != 0;
        self.direction = flags & DIRECTION != 0;
        self.overflow = u32::from(flags & OVERFLOW);
    }

    // ---- Memory ----

    #[inline(always)]
    fn clk(&mut self, cycles: u32) {
        self.clocks += cycles;
        if NEC {
            self.cur_cycles += cycles;
        }
    }

    /// The 8086's count, or the V20's.
    #[inline(always)]
    fn ck(&mut self, i86: u32, v20: u32) {
        self.clk(if NEC { v20 } else { i86 });
    }

    /// The counts for a register operand and for a memory one, the 8086's and the V20's.
    #[inline(always)]
    fn ckm(&mut self, i86_reg: u32, i86_mem: u32, v20_reg: u32, v20_mem: u32) {
        if self.modrm >= 0xc0 {
            self.ck(i86_reg, v20_reg);
        } else {
            self.ck(i86_mem, v20_mem);
        }
    }

    #[inline(always)]
    fn fetch8<B: Bus>(&mut self, bus: &mut B) -> u8 {
        if NEC {
            self.prefetch_count -= 1;
        }
        let address = ((u32::from(self.sregs[CS]) << 4) + u32::from(self.ip)) & ADDRESS_MASK;
        self.ip = self.ip.wrapping_add(1);
        bus.fetch(address)
    }

    #[inline(always)]
    fn fetch16<B: Bus>(&mut self, bus: &mut B) -> u16 {
        let low = self.fetch8(bus);
        let high = self.fetch8(bus);
        u16::from_le_bytes([low, high])
    }

    /// The linear address of `offset` in segment `seg`, a segment override applied to DS and
    /// SS.
    #[inline(always)]
    fn address(&self, seg: usize, offset: u16) -> u32 {
        let seg = if self.prefix != NO_PREFIX && (seg == DS || seg == SS) {
            usize::from(self.prefix & 3)
        } else {
            seg
        };
        ((u32::from(self.sregs[seg]) << 4) + u32::from(offset)) & ADDRESS_MASK
    }

    #[inline(always)]
    fn read8<B: Bus>(&mut self, bus: &mut B, seg: usize, offset: u16) -> u8 {
        let address = self.address(seg, offset);
        bus.read(address)
    }

    #[inline(always)]
    fn read16<B: Bus>(&mut self, bus: &mut B, seg: usize, offset: u16) -> u16 {
        let address = self.address(seg, offset);
        bus.read_word(address)
    }

    #[inline(always)]
    fn write8<B: Bus>(&mut self, bus: &mut B, seg: usize, offset: u16, value: u8) {
        let address = self.address(seg, offset);
        bus.write(address, value);
    }

    #[inline(always)]
    fn write16<B: Bus>(&mut self, bus: &mut B, seg: usize, offset: u16, value: u16) {
        let address = self.address(seg, offset);
        bus.write_word(address, value);
    }

    /// The linear address of ES:`offset` (string destinations: never overridden).
    #[inline(always)]
    fn es_address(&self, offset: u16) -> u32 {
        ((u32::from(self.sregs[ES]) << 4) + u32::from(offset)) & ADDRESS_MASK
    }

    #[inline(always)]
    fn push<B: Bus>(&mut self, bus: &mut B, value: u16) {
        let sp = self.regs[SP].wrapping_sub(2);
        self.regs[SP] = sp;
        let address = ((u32::from(self.sregs[SS]) << 4) + u32::from(sp)) & ADDRESS_MASK;
        bus.write_word(address, value);
    }

    #[inline(always)]
    fn pop<B: Bus>(&mut self, bus: &mut B) -> u16 {
        let sp = self.regs[SP];
        self.regs[SP] = sp.wrapping_add(2);
        let address = ((u32::from(self.sregs[SS]) << 4) + u32::from(sp)) & ADDRESS_MASK;
        bus.read_word(address)
    }

    /// Computes the effective address of the ModRM byte's memory operand (its displacement
    /// fetched), the 8086's address cycles counted.
    #[inline]
    fn effective_address<B: Bus>(&mut self, bus: &mut B) -> u32 {
        let m = self.modrm;
        let r = &self.regs;
        let (base, seg) = match m & 7 {
            0 => (r[BX].wrapping_add(r[SI]), DS),
            1 => (r[BX].wrapping_add(r[DI]), DS),
            2 => (r[BP].wrapping_add(r[SI]), SS),
            3 => (r[BP].wrapping_add(r[DI]), SS),
            4 => (r[SI], DS),
            5 => (r[DI], DS),
            6 => {
                if m & 0xc0 == 0 {
                    (0, DS)
                } else {
                    (r[BP], SS)
                }
            }
            _ => (r[BX], DS),
        };
        let offset = match m >> 6 {
            0 => {
                if m & 7 == 6 {
                    self.fetch16(bus)
                } else {
                    base
                }
            }
            1 => base.wrapping_add(self.fetch8(bus) as i8 as u16),
            _ => base.wrapping_add(self.fetch16(bus)),
        };
        if !NEC {
            self.clk(EA_TIMING[usize::from(m >> 6).min(2)][usize::from(m & 7)]);
        }
        let seg = if self.prefix != NO_PREFIX && (seg == DS || seg == SS) {
            usize::from(self.prefix & 3)
        } else {
            seg
        };
        self.eo = offset;
        self.ea_base = u32::from(self.sregs[seg]) << 4;
        self.ea = (self.ea_base + u32::from(offset)) & ADDRESS_MASK;
        self.ea
    }

    #[inline(always)]
    fn fetch_modrm<B: Bus>(&mut self, bus: &mut B) -> u8 {
        self.modrm = self.fetch8(bus);
        self.modrm
    }

    #[inline(always)]
    fn reg_field(&self) -> u8 {
        (self.modrm >> 3) & 7
    }

    #[inline(always)]
    fn get_rm8<B: Bus>(&mut self, bus: &mut B) -> u8 {
        if self.modrm >= 0xc0 {
            self.r8(self.modrm & 7)
        } else {
            let address = self.effective_address(bus);
            bus.read(address)
        }
    }

    #[inline(always)]
    fn get_rm16<B: Bus>(&mut self, bus: &mut B) -> u16 {
        if self.modrm >= 0xc0 {
            self.regs[usize::from(self.modrm & 7)]
        } else {
            let address = self.effective_address(bus);
            bus.read_word(address)
        }
    }

    /// Writes back the operand read by `get_rm8`.
    #[inline(always)]
    fn put_back_rm8<B: Bus>(&mut self, bus: &mut B, value: u8) {
        if self.modrm >= 0xc0 {
            self.set_r8(self.modrm & 7, value);
        } else {
            bus.write(self.ea, value);
        }
    }

    #[inline(always)]
    fn put_back_rm16<B: Bus>(&mut self, bus: &mut B, value: u16) {
        if self.modrm >= 0xc0 {
            self.regs[usize::from(self.modrm & 7)] = value;
        } else {
            bus.write_word(self.ea, value);
        }
    }

impl<const NEC: bool, B: Bus> super::Cpu<B> for Cpu<NEC> {
    #[inline(always)]
    fn step(&mut self, bus: &mut B) -> Result<u32, Halt> {
        Ok(Cpu::step(self, bus))
    }
}

    /// Writes an operand not read first (its address computed now).
    #[inline(always)]
    fn put_rm8<B: Bus>(&mut self, bus: &mut B, value: u8) {
        if self.modrm >= 0xc0 {
            self.set_r8(self.modrm & 7, value);
        } else {
            let address = self.effective_address(bus);
            bus.write(address, value);
        }
    }

    #[inline(always)]
    fn put_rm16<B: Bus>(&mut self, bus: &mut B, value: u16) {
        if self.modrm >= 0xc0 {
            self.regs[usize::from(self.modrm & 7)] = value;
        } else {
            let address = self.effective_address(bus);
            bus.write_word(address, value);
        }
    }

    /// The word after the memory operand (a far pointer's segment), within its segment.
    #[inline(always)]
    fn next_rm16<B: Bus>(&mut self, bus: &mut B) -> u16 {
        let address = (self.ea_base + u32::from(self.eo.wrapping_add(2))) & ADDRESS_MASK;
        bus.read_word(address)
    }

    #[inline(always)]
    fn change_pc(&mut self) {
        if NEC {
            self.prefetch_reset = true;
        }
    }

    // ---- Interrupts ----

    /// Calls interrupt `number` through the vector table: flags, CS and IP pushed, the trap and
    /// interrupt flags cleared (the V20 counts the PUSHF it makes, 12 cycles).
    fn interrupt<B: Bus>(&mut self, bus: &mut B, number: Option<u8>) {
        if NEC {
            self.rep = None;
        }
        let flags = self.compress_flags();
        self.push(bus, flags);
        if NEC {
            self.clk(12);
        }
        self.trap = false;
        self.iflag = false;
        let number = match number {
            Some(n) => n,
            None => {
                let vector = bus.interrupt_ack();
                if self.irq_hold || NEC {
                    self.irq_line = false;
                    self.irq_hold = false;
                }
                vector
            }
        };
        let vector = u32::from(number) * 4;
        let offset = bus.read_word(vector);
        let segment = bus.read_word(vector + 2);
        let cs = self.sregs[CS];
        self.push(bus, cs);
        let ip = self.ip;
        self.push(bus, ip);
        self.ip = offset;
        self.prev_ip = offset;
        self.sregs[CS] = segment;
        self.change_pc();
    }
}

#[cfg(test)]
mod tests;
