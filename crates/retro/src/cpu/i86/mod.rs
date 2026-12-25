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

/// A repeated string instruction runs this many cycles in a step at most.
const REP_BUDGET: u32 = 256;

/// The V20's prefetch queue: its size in bytes and the cycles a byte takes to fetch.
const PREFETCH_SIZE: i32 = 4;
const PREFETCH_CYCLES: u32 = 4;

/// Even parity of each byte.
static PARITY_TABLE: [bool; 256] = {
    let mut table = [false; 256];
    let mut i = 0;
    while i < 256 {
        table[i] = (i as u8).count_ones().is_multiple_of(2);
        i += 1;
    }
    table
};

/// MAME's 8086 cycle counts (`m_i8086_timing`), by the names of its table.
mod t {
    pub(super) const IRET: u32 = 32;
    pub(super) const INT3: u32 = 2;
    pub(super) const INT_IMM: u32 = 0;
    pub(super) const INTO_NT: u32 = 4;
    pub(super) const INTO_T: u32 = 2;
    pub(super) const OVERRIDE: u32 = 2;
    pub(super) const FLAG_OPS: u32 = 2;
    pub(super) const LAHF: u32 = 4;
    pub(super) const SAHF: u32 = 4;
    pub(super) const AAA: u32 = 4;
    pub(super) const AAS: u32 = 4;
    pub(super) const AAM: u32 = 83;
    pub(super) const AAD: u32 = 60;
    pub(super) const DAA: u32 = 4;
    pub(super) const DAS: u32 = 4;
    pub(super) const CBW: u32 = 2;
    pub(super) const CWD: u32 = 5;
    pub(super) const LOAD_PTR: u32 = 24;
    pub(super) const LEA: u32 = 2;
    pub(super) const NOP: u32 = 2;
    pub(super) const WAIT: u32 = 3;
    pub(super) const XLAT: u32 = 11;
    pub(super) const JMP_SHORT: u32 = 15;
    pub(super) const JMP_NEAR: u32 = 15;
    pub(super) const JMP_FAR: u32 = 15;
    pub(super) const JMP_R16: u32 = 11;
    pub(super) const JMP_M16: u32 = 18;
    pub(super) const JMP_M32: u32 = 24;
    pub(super) const CALL_NEAR: u32 = 19;
    pub(super) const CALL_FAR: u32 = 28;
    pub(super) const CALL_R16: u32 = 16;
    pub(super) const CALL_M16: u32 = 21;
    pub(super) const CALL_M32: u32 = 37;
    pub(super) const RET_NEAR: u32 = 20;
    pub(super) const RET_FAR: u32 = 32;
    pub(super) const RET_NEAR_IMM: u32 = 24;
    pub(super) const RET_FAR_IMM: u32 = 31;
    pub(super) const JCC_NT: u32 = 4;
    pub(super) const JCC_T: u32 = 16;
    pub(super) const JCXZ_NT: u32 = 6;
    pub(super) const JCXZ_T: u32 = 18;
    pub(super) const LOOP_NT: u32 = 5;
    pub(super) const LOOP_T: u32 = 17;
    pub(super) const LOOPE_NT: u32 = 6;
    pub(super) const LOOPE_T: u32 = 18;
    pub(super) const IN_IMM8: u32 = 10;
    pub(super) const IN_IMM16: u32 = 14;
    pub(super) const IN_DX8: u32 = 8;
    pub(super) const IN_DX16: u32 = 12;
    pub(super) const OUT_IMM8: u32 = 10;
    pub(super) const OUT_IMM16: u32 = 14;
    pub(super) const OUT_DX8: u32 = 8;
    pub(super) const OUT_DX16: u32 = 12;
    pub(super) const MOV_RR8: u32 = 2;
    pub(super) const MOV_RM8: u32 = 8;
    pub(super) const MOV_MR8: u32 = 9;
    pub(super) const MOV_RI8: u32 = 4;
    pub(super) const MOV_MI8: u32 = 10;
    pub(super) const MOV_RR16: u32 = 2;
    pub(super) const MOV_RM16: u32 = 8;
    pub(super) const MOV_MR16: u32 = 9;
    pub(super) const MOV_RI16: u32 = 4;
    pub(super) const MOV_MI16: u32 = 10;
    pub(super) const MOV_AM8: u32 = 10;
    pub(super) const MOV_AM16: u32 = 10;
    pub(super) const MOV_MA8: u32 = 10;
    pub(super) const MOV_MA16: u32 = 10;
    pub(super) const MOV_SR: u32 = 2;
    pub(super) const MOV_SM: u32 = 8;
    pub(super) const MOV_RS: u32 = 2;
    pub(super) const MOV_MS: u32 = 9;
    pub(super) const XCHG_RR8: u32 = 4;
    pub(super) const XCHG_RM8: u32 = 17;
    pub(super) const XCHG_RR16: u32 = 4;
    pub(super) const XCHG_RM16: u32 = 17;
    pub(super) const XCHG_AR16: u32 = 3;
    pub(super) const PUSH_R16: u32 = 15;
    pub(super) const PUSH_M16: u32 = 24;
    pub(super) const PUSH_SEG: u32 = 14;
    pub(super) const PUSHF: u32 = 14;
    pub(super) const POP_R16: u32 = 12;
    pub(super) const POP_M16: u32 = 25;
    pub(super) const POP_SEG: u32 = 12;
    pub(super) const POPF: u32 = 12;
    pub(super) const ALU_RR8: u32 = 3;
    pub(super) const ALU_RM8: u32 = 9;
    pub(super) const ALU_MR8: u32 = 16;
    pub(super) const ALU_RI8: u32 = 4;
    pub(super) const ALU_MI8: u32 = 17;
    pub(super) const ALU_MI8_RO: u32 = 10;
    pub(super) const ALU_RR16: u32 = 3;
    pub(super) const ALU_RM16: u32 = 9;
    pub(super) const ALU_MR16: u32 = 16;
    pub(super) const ALU_RI16: u32 = 4;
    pub(super) const ALU_MI16: u32 = 17;
    pub(super) const ALU_MI16_RO: u32 = 10;
    pub(super) const ALU_R16I8: u32 = 4;
    pub(super) const ALU_M16I8: u32 = 17;
    pub(super) const ALU_M16I8_RO: u32 = 10;
    pub(super) const MUL_R8: u32 = 70;
    pub(super) const MUL_R16: u32 = 118;
    pub(super) const MUL_M8: u32 = 76;
    pub(super) const MUL_M16: u32 = 128;
    pub(super) const IMUL_R8: u32 = 80;
    pub(super) const IMUL_R16: u32 = 128;
    pub(super) const IMUL_M8: u32 = 86;
    pub(super) const IMUL_M16: u32 = 138;
    pub(super) const DIV_R8: u32 = 80;
    pub(super) const DIV_R16: u32 = 144;
    pub(super) const DIV_M8: u32 = 86;
    pub(super) const DIV_M16: u32 = 154;
    pub(super) const IDIV_R8: u32 = 101;
    pub(super) const IDIV_R16: u32 = 165;
    pub(super) const IDIV_M8: u32 = 107;
    pub(super) const IDIV_M16: u32 = 175;
    pub(super) const INCDEC_R8: u32 = 3;
    pub(super) const INCDEC_R16: u32 = 2;
    pub(super) const INCDEC_M8: u32 = 15;
    pub(super) const INCDEC_M16: u32 = 15;
    pub(super) const NEGNOT_R8: u32 = 3;
    pub(super) const NEGNOT_R16: u32 = 3;
    pub(super) const NEGNOT_M8: u32 = 16;
    pub(super) const NEGNOT_M16: u32 = 16;
    pub(super) const ROT_REG_1: u32 = 2;
    pub(super) const ROT_REG_BASE: u32 = 8;
    pub(super) const ROT_REG_BIT: u32 = 4;
    pub(super) const ROT_M8_1: u32 = 15;
    pub(super) const ROT_M8_BASE: u32 = 20;
    pub(super) const ROT_M16_BASE: u32 = 20;
    pub(super) const CMPS8: u32 = 22;
    pub(super) const CMPS16: u32 = 22;
    pub(super) const SCAS8: u32 = 15;
    pub(super) const SCAS16: u32 = 15;
    pub(super) const LODS8: u32 = 12;
    pub(super) const LODS16: u32 = 12;
    pub(super) const STOS8: u32 = 11;
    pub(super) const STOS16: u32 = 11;
    pub(super) const MOVS8: u32 = 18;
    pub(super) const MOVS16: u32 = 18;
}

/// MAME's 8086 effective address cycles (`m_i8086_ea_timing`), by mod (0 to 2) and r/m.
const EA_TIMING: [[u32; 8]; 3] = [
    [7, 8, 8, 7, 5, 5, 6, 5],
    [11, 12, 12, 11, 9, 9, 9, 9],
    [11, 12, 11, 11, 9, 9, 9, 9],
];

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

/// A repeated string instruction to go on with at the next step (the V20's way).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct RepState {
    /// The prefix: 0xF2 (REPNE), 0xF3 (REPE), 0x64 (REPNC), 0x65 (REPC).
    kind: u8,
    /// The string instruction.
    op: u8,
    /// The segment override, or `NO_PREFIX`.
    prefix: u8,
    /// Where the instruction ends.
    ip: u16,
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

/// A byte adjusted after an addition (`add`) or a subtraction of decimal digits, from its carry out
/// of the low digit and out of the byte: the result, and whether each digit was corrected.
fn adjusted(value: u8, half: bool, carry: bool, add: bool) -> (u8, bool, bool) {
    let low = half || value & 0x0f > 9;
    let high = carry || value > if half { 0x9f } else { 0x99 };
    let correction = u8::from(low) * 6 + u8::from(high) * 0x60;
    let value = if add {
        value.wrapping_add(correction)
    } else {
        value.wrapping_sub(correction)
    };
    (value, low, high)
}

/// The segment register a prefix byte selects, if it is one.
#[inline(always)]
fn segment_prefix(op: u8) -> Option<u8> {
    match op {
        0x26 => Some(ES as u8),
        0x2e => Some(CS as u8),
        0x36 => Some(SS as u8),
        0x3e => Some(DS as u8),
        _ => None,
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

    #[inline(always)]
    fn set_szp8(&mut self, value: u32) {
        self.sign = value as u8 as i8 as u16;
        self.zero = u16::from(value as u8);
        self.parity = value as u8;
    }

    #[inline(always)]
    fn set_szp16(&mut self, value: u32) {
        self.sign = value as u16;
        self.zero = value as u16;
        self.parity = value as u8;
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

    // ---- Arithmetic, as MAME's macros ----

    #[inline(always)]
    fn add8(&mut self, dst: u32, src: u32, carry: u32) -> u8 {
        let res = dst + src + carry;
        self.overflow = (res ^ src) & (res ^ dst) & 0x80;
        self.aux = (res ^ src ^ dst) & 0x10;
        self.carry = res & 0x100;
        self.set_szp8(res);
        res as u8
    }

    #[inline(always)]
    fn add16(&mut self, dst: u32, src: u32, carry: u32) -> u16 {
        let res = dst + src + carry;
        self.overflow = (res ^ src) & (res ^ dst) & 0x8000;
        self.aux = (res ^ src ^ dst) & 0x10;
        self.carry = res & 0x10000;
        self.set_szp16(res);
        res as u16
    }

    #[inline(always)]
    fn sub8(&mut self, dst: u32, src: u32, borrow: u32) -> u8 {
        let res = dst.wrapping_sub(src).wrapping_sub(borrow);
        self.overflow = (dst ^ src) & (dst ^ res) & 0x80;
        self.aux = (res ^ src ^ dst) & 0x10;
        self.carry = res & 0x100;
        self.set_szp8(res);
        res as u8
    }

    #[inline(always)]
    fn sub16(&mut self, dst: u32, src: u32, borrow: u32) -> u16 {
        let res = dst.wrapping_sub(src).wrapping_sub(borrow);
        self.overflow = (dst ^ src) & (dst ^ res) & 0x8000;
        self.aux = (res ^ src ^ dst) & 0x10;
        self.carry = res & 0x10000;
        self.set_szp16(res);
        res as u16
    }

    #[inline(always)]
    fn logic8(&mut self, res: u32) -> u8 {
        self.carry = 0;
        self.overflow = 0;
        self.aux = 0;
        self.set_szp8(res);
        res as u8
    }

    #[inline(always)]
    fn logic16(&mut self, res: u32) -> u16 {
        self.carry = 0;
        self.overflow = 0;
        self.aux = 0;
        self.set_szp16(res);
        res as u16
    }

    /// The ALU operation of bits 3–5 of an opcode (ADD, OR, ADC, SBB, AND, SUB, XOR, CMP) on
    /// bytes; the result (CMP's is not stored).
    #[inline(always)]
    fn alu8(&mut self, operation: u8, dst: u8, src: u8) -> u8 {
        let (d, s) = (u32::from(dst), u32::from(src));
        match operation & 7 {
            0 => self.add8(d, s, 0),
            1 => self.logic8(d | s),
            2 => {
                let c = u32::from(self.cf());
                self.add8(d, s, c)
            }
            3 => {
                let c = u32::from(self.cf());
                self.sub8(d, s, c)
            }
            4 => self.logic8(d & s),
            6 => self.logic8(d ^ s),
            _ => self.sub8(d, s, 0),
        }
    }

    /// The ALU operation of bits 3–5 of an opcode on words.
    #[inline(always)]
    fn alu16(&mut self, operation: u8, dst: u16, src: u16) -> u16 {
        let (d, s) = (u32::from(dst), u32::from(src));
        match operation & 7 {
            0 => self.add16(d, s, 0),
            1 => self.logic16(d | s),
            2 => {
                let c = u32::from(self.cf());
                self.add16(d, s, c)
            }
            3 => {
                let c = u32::from(self.cf());
                self.sub16(d, s, c)
            }
            4 => self.logic16(d & s),
            6 => self.logic16(d ^ s),
            _ => self.sub16(d, s, 0),
        }
    }

    #[inline(always)]
    fn inc8(&mut self, value: u8) -> u8 {
        let (tmp, res) = (u32::from(value), u32::from(value) + 1);
        self.overflow = u32::from(value == 0x7f);
        self.aux = (res ^ tmp ^ 1) & 0x10;
        self.set_szp8(res);
        res as u8
    }

    #[inline(always)]
    fn dec8(&mut self, value: u8) -> u8 {
        let (tmp, res) = (u32::from(value), u32::from(value).wrapping_sub(1));
        self.overflow = u32::from(value == 0x80);
        self.aux = (res ^ tmp ^ 1) & 0x10;
        self.set_szp8(res);
        res as u8
    }

    #[inline(always)]
    fn inc16(&mut self, value: u16) -> u16 {
        let (tmp, res) = (u32::from(value), u32::from(value) + 1);
        self.overflow = u32::from(value == 0x7fff);
        self.aux = (res ^ tmp ^ 1) & 0x10;
        self.set_szp16(res);
        res as u16
    }

    #[inline(always)]
    fn dec16(&mut self, value: u16) -> u16 {
        let (tmp, res) = (u32::from(value), u32::from(value).wrapping_sub(1));
        self.overflow = u32::from(value == 0x8000);
        self.aux = (res ^ tmp ^ 1) & 0x10;
        self.set_szp16(res);
        res as u16
    }

    /// DAA (`add`) or DAS, as real 8086s and V20s do them (SingleStepTests): both digits' corrections
    /// follow from the value before either. MAME's `ADJ4` differs where no decimal digits lead.
    fn decimal_adjust(&mut self, add: bool) {
        let (al, low, high) = adjusted(self.al(), self.af(), self.cf(), add);
        self.aux = low.into();
        self.carry = high.into();
        self.set_al(al);
        self.set_szp8(u32::from(al));
    }

    /// AAA (`add`) or AAS. MAME's `ADJB` has the 8086 change AH by 2 when AL overflows; real ones
    /// change it by 1 (SingleStepTests), as the V20 does.
    fn ascii_adjust(&mut self, add: bool) {
        let (mut al, mut ah) = (self.al(), self.ah());
        let adjust = self.af() || al & 0x0f > 9;
        if adjust && add {
            al = al.wrapping_add(6);
            ah = ah.wrapping_add(1);
        } else if adjust {
            al = al.wrapping_sub(6);
            ah = ah.wrapping_sub(1);
        }
        self.aux = adjust.into();
        self.carry = adjust.into();
        self.set_al(al & 0x0f);
        self.set_ah(ah);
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

    /// Runs one instruction (or takes a pending interrupt and runs the first instruction of its
    /// handler, or idles while halted) and returns the clock cycles it took.
    pub fn step<B: Bus>(&mut self, bus: &mut B) -> u32 {
        self.clocks = 0;
        let iflag = self.iflag;
        self.prev_ip = self.ip;
        if self.nmi_pending || self.irq_line || self.halted || self.no_interrupt != 0 {
            if self.no_interrupt == 0 {
                if self.nmi_pending {
                    self.nmi_pending = false;
                    self.halted = false;
                    self.interrupt(bus, Some(2));
                } else if self.irq_line && self.iflag {
                    self.halted = false;
                    self.interrupt(bus, None);
                }
            }
            if self.halted {
                self.cycles += 2;
                return 2;
            }
            if self.no_interrupt != 0 {
                self.no_interrupt -= 1;
            }
        }
        if self.fault {
            self.cycles += 2;
            return 2;
        }
        self.prefix = NO_PREFIX;
        if NEC {
            self.cur_cycles = 0;
            if let Some(rep) = self.rep {
                self.rep = None;
                self.ip = rep.ip;
                self.prefix = rep.prefix;
                self.repeat(bus, rep.kind, rep.op);
                self.prefix = NO_PREFIX;
                self.do_prefetch();
                self.cycles += u64::from(self.clocks);
                return self.clocks;
            }
        }
        let mut op = self.fetch8(bus);
        if !NEC {
            // The 8086 takes its segment prefixes as instructions of their own, with no
            // interrupt between them and the next.
            if segment_prefix(op).is_some() {
                op = self.prefixes(bus, op);
            }
        }
        self.execute(bus, op);
        self.prefix = NO_PREFIX;
        if NEC {
            self.do_prefetch();
        } else if self.iflag != iflag {
            bus.interrupt_flag(self.iflag);
        }
        self.cycles += u64::from(self.clocks);
        self.clocks
    }

    /// The V20's prefetch queue after an instruction, as MAME counts it: bytes fetched beyond
    /// the queue cost 4 cycles each unless the instruction's own cycles covered them; the
    /// instruction's spare cycles fill the queue again.
    #[inline(always)]
    fn do_prefetch(&mut self) {
        while self.prefetch_count < 0 {
            self.prefetch_count += 1;
            if self.cur_cycles > PREFETCH_CYCLES {
                self.cur_cycles -= PREFETCH_CYCLES;
            } else {
                self.clocks += PREFETCH_CYCLES;
            }
        }
        if self.prefetch_reset {
            self.prefetch_count = 0;
            self.prefetch_reset = false;
            return;
        }
        while self.cur_cycles >= PREFETCH_CYCLES && self.prefetch_count < PREFETCH_SIZE {
            self.cur_cycles -= PREFETCH_CYCLES;
            self.prefetch_count += 1;
        }
    }

    // ---- Execution ----

    /// A conditional jump: the 8086's 16 cycles taken, 4 not; the V20's 10 and 4 (it empties its
    /// queue either way, as MAME's does).
    #[inline(always)]
    fn jump_if<B: Bus>(&mut self, bus: &mut B, condition: bool) {
        if NEC {
            self.prefetch_reset = true;
        }
        let disp = self.fetch8(bus) as i8 as u16;
        if condition {
            self.ip = self.ip.wrapping_add(disp);
            self.ck(t::JCC_T, 10);
        } else {
            self.ck(t::JCC_NT, 4);
        }
    }

    /// The condition of a conditional jump's low nibble.
    #[inline(always)]
    fn condition(&self, code: u8) -> bool {
        let c = match code >> 1 & 7 {
            0 => self.of(),
            1 => self.cf(),
            2 => self.zf(),
            3 => self.cf() || self.zf(),
            4 => self.sf(),
            5 => self.pf(),
            6 => self.sf() != self.of(),
            _ => self.zf() || self.sf() != self.of(),
        };
        c != (code & 1 != 0)
    }

    #[expect(clippy::too_many_lines, reason = "one arm for each group of opcodes")]
    fn execute<B: Bus>(&mut self, bus: &mut B, op: u8) {
        match op {
            // ALU r/m8, r8
            0x00 | 0x08 | 0x10 | 0x18 | 0x20 | 0x28 | 0x30 | 0x38 => {
                self.fetch_modrm(bus);
                let src = self.r8(self.reg_field());
                let dst = self.get_rm8(bus);
                let operation = op >> 3;
                let res = self.alu8(operation, dst, src);
                if operation == 7 {
                    self.ckm(t::ALU_RR8, t::ALU_RM8, 2, 11);
                } else {
                    self.put_back_rm8(bus, res);
                    self.ckm(t::ALU_RR8, t::ALU_MR8, 2, 16);
                }
            }
            // ALU r/m16, r16
            0x01 | 0x09 | 0x11 | 0x19 | 0x21 | 0x29 | 0x31 | 0x39 => {
                self.fetch_modrm(bus);
                let src = self.regs[usize::from(self.reg_field())];
                let dst = self.get_rm16(bus);
                let operation = op >> 3;
                let res = self.alu16(operation, dst, src);
                if operation == 7 {
                    self.ckm(t::ALU_RR16, t::ALU_RM16, 2, 15);
                } else {
                    self.put_back_rm16(bus, res);
                    // MAME's 8086 counts XOR to memory as a read.
                    let i86_mem = if operation == 6 {
                        t::ALU_RM16
                    } else {
                        t::ALU_MR16
                    };
                    self.ckm(t::ALU_RR16, i86_mem, 2, 24);
                }
            }
            // ALU r8, r/m8
            0x02 | 0x0a | 0x12 | 0x1a | 0x22 | 0x2a | 0x32 | 0x3a => {
                self.fetch_modrm(bus);
                let src = self.get_rm8(bus);
                let reg = self.reg_field();
                let dst = self.r8(reg);
                let operation = op >> 3;
                let res = self.alu8(operation, dst, src);
                if operation != 7 {
                    self.set_r8(reg, res);
                }
                self.ckm(t::ALU_RR8, t::ALU_RM8, 2, 11);
            }
            // ALU r16, r/m16
            0x03 | 0x0b | 0x13 | 0x1b | 0x23 | 0x2b | 0x33 | 0x3b => {
                self.fetch_modrm(bus);
                let src = self.get_rm16(bus);
                let reg = usize::from(self.reg_field());
                let dst = self.regs[reg];
                let operation = op >> 3;
                let res = self.alu16(operation, dst, src);
                if operation != 7 {
                    self.regs[reg] = res;
                }
                self.ckm(t::ALU_RR16, t::ALU_RM16, 2, 15);
            }
            // ALU AL, imm8
            0x04 | 0x0c | 0x14 | 0x1c | 0x24 | 0x2c | 0x34 | 0x3c => {
                let src = self.fetch8(bus);
                let operation = op >> 3;
                let res = self.alu8(operation, self.al(), src);
                if operation != 7 {
                    self.set_al(res);
                }
                self.ck(t::ALU_RI8, 4);
            }
            // ALU AX, imm16
            0x05 | 0x0d | 0x15 | 0x1d | 0x25 | 0x2d | 0x35 | 0x3d => {
                let src = self.fetch16(bus);
                let operation = op >> 3;
                let res = self.alu16(operation, self.regs[AX], src);
                if operation != 7 {
                    self.regs[AX] = res;
                }
                self.ck(t::ALU_RI16, 4);
            }
            // PUSH segment
            0x06 | 0x0e | 0x16 | 0x1e => {
                let value = self.sregs[usize::from(op >> 3)];
                self.push(bus, value);
                self.ck(t::PUSH_SEG, 12);
            }
            // POP segment
            0x07 | 0x17 | 0x1f => {
                let value = self.pop(bus);
                self.sregs[usize::from(op >> 3)] = value;
                self.ck(t::POP_SEG, 12);
                if op == 0x17 {
                    self.no_interrupt = 1;
                }
            }
            0x0f => {
                if NEC {
                    self.nec_0f(bus);
                } else {
                    // POP CS
                    self.sregs[CS] = self.pop(bus);
                    self.clk(t::POP_SEG);
                }
            }
            // Segment prefixes (the V20's: the 8086's are taken in `step`)
            0x26 | 0x2e | 0x36 | 0x3e => {
                self.prefix = (op >> 3) & 3;
                self.clk(2);
                let next = self.fetch8(bus);
                self.execute(bus, next);
            }
            0x27 => {
                self.decimal_adjust(true);
                self.ck(t::DAA, 3);
            }
            0x2f => {
                self.decimal_adjust(false);
                self.ck(t::DAS, 3);
            }
            0x37 => {
                self.ascii_adjust(true);
                self.ck(t::AAA, 7);
            }
            0x3f => {
                self.ascii_adjust(false);
                self.ck(t::AAS, 7);
            }
            0x40..=0x47 => {
                let r = usize::from(op & 7);
                self.regs[r] = self.inc16(self.regs[r]);
                self.ck(t::INCDEC_R16, 2);
            }
            0x48..=0x4f => {
                let r = usize::from(op & 7);
                self.regs[r] = self.dec16(self.regs[r]);
                self.ck(t::INCDEC_R16, 2);
            }
            0x50..=0x57 => {
                // PUSH SP pushes the decremented SP.
                let r = usize::from(op & 7);
                let value = if r == SP {
                    self.regs[SP].wrapping_sub(2)
                } else {
                    self.regs[r]
                };
                self.push(bus, value);
                self.ck(t::PUSH_R16, 12);
            }
            0x58..=0x5f => {
                let value = self.pop(bus);
                self.regs[usize::from(op & 7)] = value;
                self.ck(t::POP_R16, 12);
            }
            0x60..=0x6f if !NEC => {
                // The 8086 runs these as 0x70 to 0x7F.
                let c = self.condition(op);
                self.jump_if(bus, c);
            }
            0x60..=0x6f => self.nec_186(bus, op),
            0x70..=0x7f => {
                let c = self.condition(op);
                self.jump_if(bus, c);
            }
            0x80 | 0x82 => {
                self.fetch_modrm(bus);
                let dst = self.get_rm8(bus);
                let src = self.fetch8(bus);
                let operation = self.reg_field();
                if self.modrm >= 0xc0 {
                    self.ck(t::ALU_RI8, 4);
                } else if operation == 7 {
                    self.ck(t::ALU_MI8_RO, 13);
                } else {
                    self.ck(t::ALU_MI8, 18);
                }
                let res = self.alu8(operation, dst, src);
                if operation != 7 {
                    self.put_back_rm8(bus, res);
                }
            }
            0x81 | 0x83 => {
                self.fetch_modrm(bus);
                let dst = self.get_rm16(bus);
                let src = if op == 0x81 {
                    self.fetch16(bus)
                } else {
                    self.fetch8(bus) as i8 as u16
                };
                let operation = self.reg_field();
                let (reg, mem_ro, mem) = if op == 0x81 {
                    (t::ALU_RI16, t::ALU_MI16_RO, t::ALU_MI16)
                } else {
                    (t::ALU_R16I8, t::ALU_M16I8_RO, t::ALU_M16I8)
                };
                if self.modrm >= 0xc0 {
                    self.ck(reg, 4);
                } else if operation == 7 {
                    self.ck(mem_ro, 17);
                } else {
                    self.ck(mem, 26);
                }
                let res = self.alu16(operation, dst, src);
                if operation != 7 {
                    self.put_back_rm16(bus, res);
                }
            }
            0x84 => {
                self.fetch_modrm(bus);
                let src = self.r8(self.reg_field());
                let dst = self.get_rm8(bus);
                self.logic8(u32::from(dst & src));
                self.ckm(t::ALU_RR8, t::ALU_RM8, 2, 10);
            }
            0x85 => {
                self.fetch_modrm(bus);
                let src = self.regs[usize::from(self.reg_field())];
                let dst = self.get_rm16(bus);
                self.logic16(u32::from(dst & src));
                self.ckm(t::ALU_RR16, t::ALU_RM16, 2, 14);
            }
            0x86 => {
                self.fetch_modrm(bus);
                let reg = self.reg_field();
                let src = self.r8(reg);
                let dst = self.get_rm8(bus);
                self.set_r8(reg, dst);
                self.put_back_rm8(bus, src);
                self.ckm(t::XCHG_RR8, t::XCHG_RM8, 3, 16);
            }
            0x87 => {
                self.fetch_modrm(bus);
                let reg = usize::from(self.reg_field());
                let src = self.regs[reg];
                let dst = self.get_rm16(bus);
                self.regs[reg] = dst;
                self.put_back_rm16(bus, src);
                self.ckm(t::XCHG_RR16, t::XCHG_RM16, 3, 24);
            }
            0x88 => {
                self.fetch_modrm(bus);
                let value = self.r8(self.reg_field());
                self.put_rm8(bus, value);
                self.ckm(t::MOV_RR8, t::MOV_MR8, 2, 9);
            }
            0x89 => {
                self.fetch_modrm(bus);
                let value = self.regs[usize::from(self.reg_field())];
                self.put_rm16(bus, value);
                self.ckm(t::MOV_RR16, t::MOV_MR16, 2, 13);
            }
            0x8a => {
                self.fetch_modrm(bus);
                let value = self.get_rm8(bus);
                self.set_r8(self.reg_field(), value);
                self.ckm(t::MOV_RR8, t::MOV_RM8, 2, 11);
            }
            0x8b => {
                self.fetch_modrm(bus);
                let value = self.get_rm16(bus);
                self.regs[usize::from(self.reg_field())] = value;
                self.ckm(t::MOV_RR16, t::MOV_RM16, 2, 15);
            }
            0x8c => {
                self.fetch_modrm(bus);
                // Bit 5 of the ModRM byte is ignored.
                let value = self.sregs[usize::from(self.reg_field() & 3)];
                self.put_rm16(bus, value);
                self.ckm(t::MOV_RS, t::MOV_MS, 2, 14);
            }
            0x8d => {
                self.fetch_modrm(bus);
                if self.modrm < 0xc0 {
                    self.effective_address(bus);
                    self.regs[usize::from(self.reg_field())] = self.eo;
                }
                self.ck(t::LEA, 4);
            }
            0x8e => {
                self.fetch_modrm(bus);
                let value = self.get_rm16(bus);
                self.ckm(t::MOV_SR, t::MOV_SM, 2, 15);
                self.sregs[usize::from(self.reg_field() & 3)] = value;
                self.no_interrupt = 1;
            }
            0x8f => {
                self.fetch_modrm(bus);
                let value = self.pop(bus);
                self.put_rm16(bus, value);
                self.ckm(t::POP_R16, t::POP_M16, 21, 21);
            }
            0x90 => self.ck(t::NOP, 3),
            0x91..=0x97 => {
                let r = usize::from(op & 7);
                self.regs.swap(AX, r);
                self.ck(t::XCHG_AR16, 3);
            }
            0x98 => {
                let ah = if self.al() & 0x80 != 0 { 0xff } else { 0 };
                self.set_ah(ah);
                self.ck(t::CBW, 2);
            }
            0x99 => {
                self.regs[DX] = if self.regs[AX] & 0x8000 != 0 {
                    0xffff
                } else {
                    0
                };
                self.ck(t::CWD, 4);
            }
            0x9a => {
                let offset = self.fetch16(bus);
                let segment = self.fetch16(bus);
                let cs = self.sregs[CS];
                self.push(bus, cs);
                let ip = self.ip;
                self.push(bus, ip);
                self.ip = offset;
                self.sregs[CS] = segment;
                self.change_pc();
                self.ck(t::CALL_FAR, 29);
            }
            0x9b => self.ck(t::WAIT, 5),
            0x9c => {
                let flags = self.compress_flags();
                self.push(bus, flags);
                self.ck(t::PUSHF, 12);
            }
            0x9d => self.popf(bus),
            0x9e => {
                let flags = (self.compress_flags() & 0xff00) | u16::from(self.ah() & 0xd5);
                self.expand_flags(flags);
                self.ck(t::SAHF, 3);
            }
            0x9f => {
                self.set_ah(self.compress_flags() as u8);
                self.ck(t::LAHF, 3);
            }
            0xa0 => {
                let offset = self.fetch16(bus);
                let value = self.read8(bus, DS, offset);
                self.set_al(value);
                self.ck(t::MOV_AM8, 10);
            }
            0xa1 => {
                let offset = self.fetch16(bus);
                self.regs[AX] = self.read16(bus, DS, offset);
                self.ck(t::MOV_AM16, 14);
            }
            0xa2 => {
                let offset = self.fetch16(bus);
                let value = self.al();
                self.write8(bus, DS, offset, value);
                self.ck(t::MOV_MA8, 9);
            }
            0xa3 => {
                let offset = self.fetch16(bus);
                let value = self.regs[AX];
                self.write16(bus, DS, offset, value);
                self.ck(t::MOV_MA16, 13);
            }
            0xa4..=0xa7 | 0xaa..=0xaf => self.string_op(bus, op),
            0xa8 => {
                let src = self.fetch8(bus);
                self.logic8(u32::from(self.al() & src));
                self.ck(t::ALU_RI8, 4);
            }
            0xa9 => {
                let src = self.fetch16(bus);
                self.logic16(u32::from(self.regs[AX] & src));
                self.ck(t::ALU_RI16, 4);
            }
            0xb0..=0xb7 => {
                let value = self.fetch8(bus);
                self.set_r8(op & 7, value);
                self.ck(t::MOV_RI8, 4);
            }
            0xb8..=0xbf => {
                self.regs[usize::from(op & 7)] = self.fetch16(bus);
                self.ck(t::MOV_RI16, 4);
            }
            0xc0 | 0xc1 if NEC => {
                self.fetch_modrm(bus);
                let word = op & 1 != 0;
                let value = if word {
                    u32::from(self.get_rm16(bus))
                } else {
                    u32::from(self.get_rm8(bus))
                };
                let count = self.fetch8(bus);
                self.ckm(0, 0, 7, if word { 27 } else { 19 });
                if count != 0 {
                    self.nec_shift(bus, value, count, word, false);
                }
            }
            0xc0 | 0xc2 => {
                let count = self.fetch16(bus);
                self.ip = self.pop(bus);
                self.regs[SP] = self.regs[SP].wrapping_add(count);
                self.change_pc();
                self.ck(t::RET_NEAR_IMM, 24);
            }
            0xc1 | 0xc3 => {
                self.ip = self.pop(bus);
                self.change_pc();
                self.ck(t::RET_NEAR, 19);
            }
            0xc4 | 0xc5 => {
                self.fetch_modrm(bus);
                let offset = self.get_rm16(bus);
                self.regs[usize::from(self.reg_field())] = offset;
                let segment = self.next_rm16(bus);
                self.sregs[if op == 0xc4 { ES } else { DS }] = segment;
                self.ck(t::LOAD_PTR, 26);
            }
            0xc6 => {
                self.fetch_modrm(bus);
                if self.modrm >= 0xc0 {
                    let value = self.fetch8(bus);
                    self.set_r8(self.modrm & 7, value);
                } else {
                    let address = self.effective_address(bus);
                    let value = self.fetch8(bus);
                    bus.write(address, value);
                }
                self.ckm(t::MOV_RI8, t::MOV_MI8, 4, 11);
            }
            0xc7 => {
                self.fetch_modrm(bus);
                if self.modrm >= 0xc0 {
                    self.regs[usize::from(self.modrm & 7)] = self.fetch16(bus);
                } else {
                    let address = self.effective_address(bus);
                    let value = self.fetch16(bus);
                    bus.write_word(address, value);
                }
                self.ckm(t::MOV_RI16, t::MOV_MI16, 4, 15);
            }
            0xc8 if NEC => self.enter(bus),
            0xc9 if NEC => {
                self.regs[SP] = self.regs[BP];
                self.regs[BP] = self.pop(bus);
                self.clk(8);
            }
            0xc8 | 0xca => {
                let count = self.fetch16(bus);
                self.ip = self.pop(bus);
                self.sregs[CS] = self.pop(bus);
                self.regs[SP] = self.regs[SP].wrapping_add(count);
                self.change_pc();
                self.ck(t::RET_FAR_IMM, 32);
            }
            0xc9 | 0xcb => {
                self.ip = self.pop(bus);
                self.sregs[CS] = self.pop(bus);
                self.change_pc();
                self.ck(t::RET_FAR, 29);
            }
            0xcc => {
                self.interrupt(bus, Some(3));
                self.ck(t::INT3, 50);
            }
            0xcd => {
                let number = self.fetch8(bus);
                self.interrupt(bus, Some(number));
                self.ck(t::INT_IMM, 50);
            }
            0xce => {
                if self.of() {
                    self.interrupt(bus, Some(4));
                    self.ck(t::INTO_T, 52);
                } else {
                    self.ck(t::INTO_NT, 3);
                }
            }
            0xcf => {
                self.ip = self.pop(bus);
                self.sregs[CS] = self.pop(bus);
                self.popf(bus);
                self.change_pc();
                self.ck(t::IRET, 39);
            }
            0xd0..=0xd3 => {
                self.fetch_modrm(bus);
                let word = op & 1 != 0;
                let value = if word {
                    u32::from(self.get_rm16(bus))
                } else {
                    u32::from(self.get_rm8(bus))
                };
                let by_cl = op & 2 != 0;
                if NEC {
                    let count = if by_cl { self.r8(1) } else { 1 };
                    let mem = match (by_cl, word) {
                        (false, false) => 16,
                        (false, true) => 24,
                        (true, false) => 19,
                        (true, true) => 27,
                    };
                    self.ckm(0, 0, if by_cl { 7 } else { 6 }, mem);
                    if count != 0 {
                        self.nec_shift(bus, value, count, word, !by_cl);
                    }
                } else {
                    self.i86_shift(bus, value, word, by_cl);
                }
            }
            0xd4 => {
                let base = self.fetch8(bus);
                let al = self.al();
                match (al.checked_div(base), al.checked_rem(base)) {
                    (Some(quotient), Some(remainder)) => {
                        self.set_ah(quotient);
                        self.set_al(remainder);
                        self.set_szp8(u32::from(remainder));
                    }
                    // The V20 does not trap: real ones leave this.
                    _ if NEC => {
                        self.set_ah(0xff);
                        self.set_szp8(u32::from(al));
                    }
                    _ => self.interrupt(bus, Some(0)),
                }
                self.ck(t::AAM, 15);
            }
            0xd5 => {
                let base = self.fetch8(bus);
                let base = if NEC { 10 } else { base };
                let al = self.ah().wrapping_mul(base).wrapping_add(self.al());
                self.set_al(al);
                self.set_ah(0);
                self.set_szp8(u32::from(al));
                self.ck(t::AAD, 7);
            }
            0xd6 if !NEC => {
                self.set_al(if self.cf() { 0xff } else { 0 });
                self.ck(t::ALU_RR8, 3);
            }
            // On the V20 0xD6 does the same.
            0xd6 | 0xd7 => {
                let offset = self.regs[BX].wrapping_add(u16::from(self.al()));
                let value = self.read8(bus, DS, offset);
                self.set_al(value);
                self.ck(t::XLAT, 9);
            }
            0xd8..=0xdf => {
                // An 8087 escape: its operand addressed (the V20 reads it), nothing done.
                self.fetch_modrm(bus);
                if NEC {
                    self.get_rm8(bus);
                } else if self.modrm < 0xc0 {
                    self.effective_address(bus);
                }
                self.ck(t::NOP, 2);
            }
            0xe0 => {
                let disp = self.fetch8(bus) as i8 as u16;
                self.regs[CX] = self.regs[CX].wrapping_sub(1);
                if !self.zf() && self.regs[CX] != 0 {
                    self.ip = self.ip.wrapping_add(disp);
                    self.ck(t::LOOP_T, 14);
                } else {
                    self.ck(t::LOOP_NT, 5);
                }
            }
            0xe1 => {
                let disp = self.fetch8(bus) as i8 as u16;
                self.regs[CX] = self.regs[CX].wrapping_sub(1);
                if self.zf() && self.regs[CX] != 0 {
                    self.ip = self.ip.wrapping_add(disp);
                    self.ck(t::LOOPE_T, 14);
                } else {
                    self.ck(t::LOOPE_NT, 5);
                }
            }
            0xe2 => {
                let disp = self.fetch8(bus) as i8 as u16;
                self.regs[CX] = self.regs[CX].wrapping_sub(1);
                if self.regs[CX] != 0 {
                    self.ip = self.ip.wrapping_add(disp);
                    self.ck(t::LOOP_T, 13);
                } else {
                    self.ck(t::LOOP_NT, 5);
                }
            }
            0xe3 => {
                let disp = self.fetch8(bus) as i8 as u16;
                if self.regs[CX] == 0 {
                    self.ip = self.ip.wrapping_add(disp);
                    self.ck(t::JCXZ_T, 13);
                } else {
                    self.ck(t::JCXZ_NT, 5);
                }
            }
            0xe4 => {
                let port = u16::from(self.fetch8(bus));
                let value = bus.input(port);
                self.set_al(value);
                self.ck(t::IN_IMM8, 9);
            }
            0xe5 => {
                let port = u16::from(self.fetch8(bus));
                self.regs[AX] = bus.input_word(port);
                self.ck(t::IN_IMM16, 13);
            }
            0xe6 => {
                let port = u16::from(self.fetch8(bus));
                bus.output(port, self.al());
                self.ck(t::OUT_IMM8, 8);
            }
            0xe7 => {
                let port = u16::from(self.fetch8(bus));
                bus.output_word(port, self.regs[AX]);
                self.ck(t::OUT_IMM16, 12);
            }
            0xe8 => {
                let disp = self.fetch16(bus);
                let ip = self.ip;
                self.push(bus, ip);
                self.ip = ip.wrapping_add(disp);
                self.change_pc();
                self.ck(t::CALL_NEAR, 24);
            }
            0xe9 => {
                let disp = self.fetch16(bus);
                self.ip = self.ip.wrapping_add(disp);
                self.change_pc();
                self.ck(t::JMP_NEAR, 15);
            }
            0xea => {
                let offset = self.fetch16(bus);
                let segment = self.fetch16(bus);
                self.sregs[CS] = segment;
                self.ip = offset;
                self.change_pc();
                self.ck(t::JMP_FAR, 27);
            }
            0xeb => {
                // The V20 keeps its queue (as MAME's does).
                let disp = self.fetch8(bus) as i8 as u16;
                self.ip = self.ip.wrapping_add(disp);
                self.ck(t::JMP_SHORT, 12);
            }
            0xec => {
                let value = bus.input(self.regs[DX]);
                self.set_al(value);
                self.ck(t::IN_DX8, 8);
            }
            0xed => {
                self.regs[AX] = bus.input_word(self.regs[DX]);
                self.ck(t::IN_DX16, 12);
            }
            0xee => {
                bus.output(self.regs[DX], self.al());
                self.ck(t::OUT_DX8, 8);
            }
            0xef => {
                bus.output_word(self.regs[DX], self.regs[AX]);
                self.ck(t::OUT_DX16, 12);
            }
            0xf0 => {
                self.no_interrupt = 1;
                self.ck(t::NOP, 2);
            }
            0xf1 => {
                if NEC {
                    self.clk(10);
                } else {
                    self.no_interrupt = 1;
                    self.clk(t::NOP);
                }
            }
            0xf2 | 0xf3 => self.rep(bus, op),
            0xf4 => self.halted = true,
            0xf5 => {
                self.carry = u32::from(!self.cf());
                self.ck(t::FLAG_OPS, 2);
            }
            0xf6 => self.group_f6(bus),
            0xf7 => self.group_f7(bus),
            0xf8 => {
                self.carry = 0;
                self.ck(t::FLAG_OPS, 2);
            }
            0xf9 => {
                self.carry = 1;
                self.ck(t::FLAG_OPS, 2);
            }
            0xfa => {
                self.iflag = false;
                self.ck(t::FLAG_OPS, 2);
            }
            0xfb => {
                self.iflag = true;
                if !NEC {
                    self.no_interrupt = 1;
                }
                self.ck(t::FLAG_OPS, 2);
            }
            0xfc => {
                self.direction = false;
                self.ck(t::FLAG_OPS, 2);
            }
            0xfd => {
                self.direction = true;
                self.ck(t::FLAG_OPS, 2);
            }
            0xfe => {
                self.fetch_modrm(bus);
                let value = self.get_rm8(bus);
                match self.reg_field() {
                    0 => {
                        let res = self.inc8(value);
                        self.put_back_rm8(bus, res);
                        self.ckm(t::INCDEC_R8, t::INCDEC_M8, 2, 16);
                    }
                    1 => {
                        let res = self.dec8(value);
                        self.put_back_rm8(bus, res);
                        self.ckm(t::INCDEC_R8, t::INCDEC_M8, 2, 16);
                    }
                    _ => {}
                }
            }
            0xff => self.group_ff(bus),
        }
    }

    fn popf<B: Bus>(&mut self, bus: &mut B) {
        let flags = self.pop(bus);
        self.expand_flags(flags | 0xf000);
        self.ck(t::POPF, 12);
    }

    /// The 8086's shifts and rotations (0xD0 to 0xD3), MAME's way: by one, the overflow flag set
    /// (cleared by SAR); by CL, the count not masked, the overflow flag left.
    fn i86_shift<B: Bus>(&mut self, bus: &mut B, value: u32, word: bool, by_cl: bool) {
        let (sign, mask, carry_bit) = if word {
            (0x8000u32, 0xffffu32, 0x10000u32)
        } else {
            (0x80, 0xff, 0x100)
        };
        let count = if by_cl {
            let c = self.r8(1);
            let mem_base = if word {
                t::ROT_M16_BASE
            } else {
                t::ROT_M8_BASE
            };
            self.ckm(t::ROT_REG_BASE, mem_base, 0, 0);
            self.clk(t::ROT_REG_BIT * u32::from(c));
            if c == 0 {
                return;
            }
            u32::from(c)
        } else {
            // MAME counts a word in memory as a byte.
            self.ckm(t::ROT_REG_1, t::ROT_M8_1, 0, 0);
            1
        };
        let operation = self.reg_field();
        let mut dst = value;
        match operation {
            0 => {
                for _ in 0..count {
                    self.carry = dst & sign;
                    dst = ((dst << 1) | u32::from(self.cf())) & mask;
                }
            }
            1 => {
                for _ in 0..count {
                    self.carry = dst & 1;
                    dst = (dst >> 1) | if self.cf() { sign } else { 0 };
                }
            }
            2 => {
                for _ in 0..count {
                    dst = (dst << 1) | u32::from(self.cf());
                    self.carry = dst & carry_bit;
                    dst &= mask;
                }
            }
            3 => {
                for _ in 0..count {
                    dst |= if self.cf() { carry_bit } else { 0 };
                    self.carry = dst & 1;
                    dst >>= 1;
                }
            }
            4 | 6 => {
                let shifted = if count >= 32 { 0 } else { dst << count };
                self.carry = shifted & carry_bit;
                dst = shifted & mask;
            }
            5 => {
                for _ in 0..count.min(32) {
                    self.carry = dst & 1;
                    dst >>= 1;
                }
            }
            _ => {
                for _ in 0..count.min(32) {
                    self.carry = dst & 1;
                    dst = (dst >> 1) | (dst & sign);
                }
            }
        }
        if operation >= 4 {
            if word {
                self.set_szp16(dst);
            } else {
                self.set_szp8(dst);
            }
        }
        if !by_cl {
            self.overflow = if operation == 7 {
                0
            } else {
                (value ^ dst) & sign
            };
        }
        if word {
            self.put_back_rm16(bus, dst as u16);
        } else {
            self.put_back_rm8(bus, dst as u8);
        }
    }

    /// The V20's shifts and rotations (MAME's `shift_rotate`): the overflow flag set by a
    /// shift by one only; each step of a rotation by more than one 1 cycle, a shift `count`
    /// cycles; the SAL encoding (/6) does nothing.
    fn nec_shift<B: Bus>(&mut self, bus: &mut B, value: u32, count: u8, word: bool, one: bool) {
        // 6 is not documented, and does what 4 does.
        let operation = match self.reg_field() {
            6 => 4,
            operation => operation,
        };
        let (sign, mask) = if word {
            (0x8000u32, 0xffffu32)
        } else {
            (0x80, 0xff)
        };
        if operation >= 4 {
            self.clk(u32::from(count));
        }
        let mut value = value;
        for _ in 0..count {
            let before = value;
            let carry = u32::from(self.cf());
            match operation {
                0 => {
                    self.carry = value & sign;
                    value = (value << 1) | u32::from(self.cf());
                }
                1 => {
                    self.carry = value & 1;
                    value = (value >> 1) | if self.cf() { sign } else { 0 };
                }
                2 => {
                    self.carry = value & sign;
                    value = (value << 1) | carry;
                }
                3 => {
                    self.carry = value & 1;
                    value = (value >> 1) | if carry != 0 { sign } else { 0 };
                }
                4 => {
                    self.carry = value & sign;
                    value <<= 1;
                }
                5 => {
                    self.carry = value & 1;
                    value >>= 1;
                }
                _ => {
                    self.carry = value & 1;
                    value = (value >> 1) | (value & sign);
                }
            }
            value &= mask;
            if one {
                self.overflow = if operation == 7 {
                    0
                } else {
                    (before ^ value) & sign
                };
            }
            if operation < 4 && !one {
                self.clk(1);
            }
        }
        if count != 0 && operation >= 4 {
            if word {
                self.set_szp16(value);
            } else {
                self.set_szp8(value);
            }
        }
        if word {
            self.put_back_rm16(bus, value as u16);
        } else {
            self.put_back_rm8(bus, value as u8);
        }
    }

    #[expect(clippy::too_many_lines, reason = "one arm for each group of opcodes")]
    fn group_f6<B: Bus>(&mut self, bus: &mut B) {
        self.fetch_modrm(bus);
        let value = self.get_rm8(bus);
        match self.reg_field() {
            0 | 1 => {
                let src = self.fetch8(bus);
                let res = u32::from(value & src);
                self.carry = 0;
                self.overflow = 0;
                if NEC {
                    self.aux = 0;
                }
                self.set_szp8(res);
                self.ckm(t::ALU_RI8, t::ALU_MI8_RO, 4, 11);
            }
            2 => {
                self.put_back_rm8(bus, !value);
                self.ckm(t::NEGNOT_R8, t::NEGNOT_M8, 2, 16);
            }
            3 => {
                let res = self.sub8(0, u32::from(value), 0);
                self.put_back_rm8(bus, res);
                self.ckm(t::NEGNOT_R8, t::NEGNOT_M8, 2, 16);
            }
            4 => {
                let res = u16::from(self.al()) * u16::from(value);
                self.regs[AX] = res;
                let high = u32::from(self.ah() != 0);
                self.carry = high;
                self.overflow = high;
                if !NEC {
                    self.zero = res;
                }
                self.ckm(t::MUL_R8, t::MUL_M8, 30, 36);
            }
            5 => {
                let res = i16::from(self.al() as i8) * i16::from(value as i8);
                self.regs[AX] = res as u16;
                let flag = u32::from(res != i16::from(self.al() as i8));
                self.carry = flag;
                self.overflow = flag;
                if !NEC {
                    self.zero = res as u16;
                }
                self.ckm(t::IMUL_R8, t::IMUL_M8, 47, 57);
            }
            6 => {
                if value == 0 {
                    if NEC {
                        self.carry = 0;
                        self.overflow = 0;
                    }
                    self.interrupt(bus, Some(0));
                } else {
                    let ax = u32::from(self.regs[AX]);
                    let divisor = u32::from(value);
                    let (quotient, remainder) = (ax / divisor, ax % divisor);
                    let overflow = quotient > 0xff;
                    if NEC {
                        self.carry = u32::from(!overflow);
                        self.overflow = u32::from(!overflow);
                    }
                    if overflow {
                        self.interrupt(bus, Some(0));
                    } else {
                        self.set_al(quotient as u8);
                        self.set_ah(remainder as u8);
                        if !NEC {
                            self.zero = u16::from(quotient as u8);
                        }
                    }
                }
                self.ckm(t::DIV_R8, t::DIV_M8, 25, 35);
            }
            _ => {
                if value == 0 {
                    if NEC {
                        self.carry = 0;
                        self.overflow = 0;
                    }
                    self.interrupt(bus, Some(0));
                } else {
                    let ax = i32::from(self.regs[AX] as i16);
                    let divisor = i32::from(value as i8);
                    let (quotient, remainder) = (ax / divisor, ax % divisor);
                    let overflow = !(-0x7f..=0x7f).contains(&quotient);
                    if NEC {
                        self.carry = u32::from(!overflow);
                        self.overflow = u32::from(!overflow);
                    }
                    if overflow {
                        self.interrupt(bus, Some(0));
                    } else {
                        self.set_al(quotient as u8);
                        self.set_ah(remainder as u8);
                        if !NEC {
                            self.zero = u16::from(quotient as u8);
                        }
                    }
                }
                self.ckm(t::IDIV_R8, t::IDIV_M8, 43, 53);
            }
        }
    }

    #[expect(clippy::too_many_lines, reason = "one arm for each group of opcodes")]
    fn group_f7<B: Bus>(&mut self, bus: &mut B) {
        self.fetch_modrm(bus);
        let value = self.get_rm16(bus);
        match self.reg_field() {
            0 | 1 => {
                let src = self.fetch16(bus);
                let res = u32::from(value & src);
                self.carry = 0;
                self.overflow = 0;
                if NEC {
                    self.aux = 0;
                }
                self.set_szp16(res);
                self.ckm(t::ALU_RI16, t::ALU_MI16_RO, 4, 11);
            }
            2 => {
                self.put_back_rm16(bus, !value);
                self.ckm(t::NEGNOT_R16, t::NEGNOT_M16, 2, 16);
            }
            3 => {
                let res = self.sub16(0, u32::from(value), 0);
                self.put_back_rm16(bus, res);
                self.ckm(t::NEGNOT_R16, t::NEGNOT_M16, 2, 16);
            }
            4 => {
                let res = u32::from(self.regs[AX]) * u32::from(value);
                self.regs[AX] = res as u16;
                self.regs[DX] = (res >> 16) as u16;
                let high = u32::from(self.regs[DX] != 0);
                self.carry = high;
                self.overflow = high;
                if !NEC {
                    self.zero = self.regs[AX] | self.regs[DX];
                }
                self.ckm(t::MUL_R16, t::MUL_M16, 30, 36);
            }
            5 => {
                let res = i32::from(self.regs[AX] as i16) * i32::from(value as i16);
                self.regs[AX] = res as u16;
                self.regs[DX] = (res >> 16) as u16;
                let flag = u32::from(res != i32::from(res as i16));
                self.carry = flag;
                self.overflow = flag;
                if !NEC {
                    self.zero = self.regs[AX] | self.regs[DX];
                }
                self.ckm(t::IMUL_R16, t::IMUL_M16, 47, 57);
            }
            6 => {
                if value == 0 {
                    if NEC {
                        self.carry = 0;
                        self.overflow = 0;
                    }
                    self.interrupt(bus, Some(0));
                } else {
                    let dividend = u32::from(self.regs[DX]) << 16 | u32::from(self.regs[AX]);
                    let divisor = u32::from(value);
                    let (quotient, remainder) = (dividend / divisor, dividend % divisor);
                    let overflow = quotient > 0xffff;
                    if NEC {
                        self.carry = u32::from(!overflow);
                        self.overflow = u32::from(!overflow);
                    }
                    if overflow {
                        self.interrupt(bus, Some(0));
                    } else {
                        self.regs[AX] = quotient as u16;
                        self.regs[DX] = remainder as u16;
                        if !NEC {
                            self.zero = quotient as u16;
                        }
                    }
                }
                self.ckm(t::DIV_R16, t::DIV_M16, 25, 35);
            }
            _ => {
                if value == 0 {
                    if NEC {
                        self.carry = 0;
                        self.overflow = 0;
                    }
                    self.interrupt(bus, Some(0));
                } else {
                    // 32-bit arithmetic (a 64-bit division is a library call on the target);
                    // the one quotient that does not fit, -2^31 / -1, overflows anyway.
                    let dividend =
                        (u32::from(self.regs[DX]) << 16 | u32::from(self.regs[AX])) as i32;
                    let divisor = i32::from(value as i16);
                    let (quotient, remainder) = match dividend.checked_div(divisor) {
                        Some(q) => (q, dividend.wrapping_rem(divisor)),
                        None => (i32::MIN, 0),
                    };
                    let overflow = !(-0x7fff..=0x7fff).contains(&quotient);
                    if NEC {
                        self.carry = u32::from(!overflow);
                        self.overflow = u32::from(!overflow);
                    }
                    if overflow {
                        self.interrupt(bus, Some(0));
                    } else {
                        self.regs[AX] = quotient as u16;
                        self.regs[DX] = remainder as u16;
                        if !NEC {
                            self.zero = quotient as u16;
                        }
                    }
                }
                self.ckm(t::IDIV_R16, t::IDIV_M16, 43, 53);
            }
        }
    }

    fn group_ff<B: Bus>(&mut self, bus: &mut B) {
        self.fetch_modrm(bus);
        let value = self.get_rm16(bus);
        match self.reg_field() {
            0 => {
                let res = self.inc16(value);
                self.put_back_rm16(bus, res);
                self.ckm(t::INCDEC_R16, t::INCDEC_M16, 2, 24);
            }
            1 => {
                let res = self.dec16(value);
                self.put_back_rm16(bus, res);
                self.ckm(t::INCDEC_R16, t::INCDEC_M16, 2, 24);
            }
            2 => {
                let ip = self.ip;
                self.push(bus, ip);
                self.ip = value;
                self.change_pc();
                self.ckm(t::CALL_R16, t::CALL_M16, 16, 20);
            }
            3 => {
                let cs = self.sregs[CS];
                self.sregs[CS] = self.next_rm16(bus);
                self.push(bus, cs);
                let ip = self.ip;
                self.push(bus, ip);
                self.ip = value;
                self.change_pc();
                self.ckm(t::CALL_M32, t::CALL_M32, 16, 26);
            }
            4 => {
                self.ip = value;
                self.change_pc();
                self.ckm(t::JMP_R16, t::JMP_M16, 13, 13);
            }
            5 => {
                self.ip = value;
                self.sregs[CS] = self.next_rm16(bus);
                self.change_pc();
                self.ck(t::JMP_M32, 15);
            }
            // 6, and 7, which does the same.
            _ => {
                // SP is pushed as it is after the push.
                let value = if matches!(self.modrm, 0xf4 | 0xfc) {
                    self.regs[SP].wrapping_sub(2)
                } else {
                    value
                };
                self.push(bus, value);
                self.ckm(t::PUSH_R16, t::PUSH_M16, 4, 4);
            }
        }
    }

    /// One string instruction (MOVS, CMPS, STOS, LODS, SCAS; the V20's INS and OUTS).
    #[inline]
    #[expect(clippy::too_many_lines, reason = "one arm for each group of opcodes")]
    fn string_op<B: Bus>(&mut self, bus: &mut B, op: u8) {
        let step1: u16 = if self.direction { 0xffff } else { 1 };
        let step2: u16 = if self.direction { 0xfffe } else { 2 };
        match op {
            0xa4 => {
                let value = self.read8(bus, DS, self.regs[SI]);
                let address = self.es_address(self.regs[DI]);
                bus.write(address, value);
                self.regs[DI] = self.regs[DI].wrapping_add(step1);
                self.regs[SI] = self.regs[SI].wrapping_add(step1);
                self.ck(t::MOVS8, 8);
            }
            0xa5 => {
                let value = self.read16(bus, DS, self.regs[SI]);
                let address = self.es_address(self.regs[DI]);
                bus.write_word(address, value);
                self.regs[DI] = self.regs[DI].wrapping_add(step2);
                self.regs[SI] = self.regs[SI].wrapping_add(step2);
                self.ck(t::MOVS16, 16);
            }
            0xa6 => {
                let address = self.es_address(self.regs[DI]);
                let src = bus.read(address);
                let dst = self.read8(bus, DS, self.regs[SI]);
                self.sub8(u32::from(dst), u32::from(src), 0);
                self.regs[DI] = self.regs[DI].wrapping_add(step1);
                self.regs[SI] = self.regs[SI].wrapping_add(step1);
                self.ck(t::CMPS8, 14);
            }
            0xa7 => {
                let address = self.es_address(self.regs[DI]);
                let src = bus.read_word(address);
                let dst = self.read16(bus, DS, self.regs[SI]);
                self.sub16(u32::from(dst), u32::from(src), 0);
                self.regs[DI] = self.regs[DI].wrapping_add(step2);
                self.regs[SI] = self.regs[SI].wrapping_add(step2);
                self.ck(t::CMPS16, 14);
            }
            0xaa => {
                let address = self.es_address(self.regs[DI]);
                bus.write(address, self.al());
                self.regs[DI] = self.regs[DI].wrapping_add(step1);
                self.ck(t::STOS8, 4);
            }
            0xab => {
                let address = self.es_address(self.regs[DI]);
                bus.write_word(address, self.regs[AX]);
                self.regs[DI] = self.regs[DI].wrapping_add(step2);
                self.ck(t::STOS16, 8);
            }
            0xac => {
                let value = self.read8(bus, DS, self.regs[SI]);
                self.set_al(value);
                self.regs[SI] = self.regs[SI].wrapping_add(step1);
                self.ck(t::LODS8, 4);
            }
            0xad => {
                self.regs[AX] = self.read16(bus, DS, self.regs[SI]);
                self.regs[SI] = self.regs[SI].wrapping_add(step2);
                self.ck(t::LODS16, 8);
            }
            0xae => {
                let address = self.es_address(self.regs[DI]);
                let src = bus.read(address);
                self.sub8(u32::from(self.al()), u32::from(src), 0);
                self.regs[DI] = self.regs[DI].wrapping_add(step1);
                self.ck(t::SCAS8, 4);
            }
            0xaf => {
                let address = self.es_address(self.regs[DI]);
                let src = bus.read_word(address);
                self.sub16(u32::from(self.regs[AX]), u32::from(src), 0);
                self.regs[DI] = self.regs[DI].wrapping_add(step2);
                self.ck(t::SCAS16, 8);
            }
            0x6c => {
                let value = bus.input(self.regs[DX]);
                let address = self.es_address(self.regs[DI]);
                bus.write(address, value);
                self.regs[DI] = self.regs[DI].wrapping_add(step1);
                self.clk(8);
            }
            0x6d => {
                let value = bus.input_word(self.regs[DX]);
                let address = self.es_address(self.regs[DI]);
                bus.write_word(address, value);
                self.regs[DI] = self.regs[DI].wrapping_add(step2);
                self.clk(18);
            }
            0x6e => {
                let value = self.read8(bus, DS, self.regs[SI]);
                bus.output(self.regs[DX], value);
                self.regs[SI] = self.regs[SI].wrapping_add(step1);
                self.clk(8);
            }
            _ => {
                let value = self.read16(bus, DS, self.regs[SI]);
                bus.output_word(self.regs[DX], value);
                self.regs[SI] = self.regs[SI].wrapping_add(step2);
                self.clk(18);
            }
        }
    }

    /// A repeat prefix (0xF2, 0xF3; the V20's 0x64 and 0x65): its segment override, then the
    /// string instruction, repeated.
    fn rep<B: Bus>(&mut self, bus: &mut B, kind: u8) {
        let next = self.fetch8(bus);
        let next = self.prefixes(bus, next);
        let string =
            matches!(next, 0xa4..=0xa7 | 0xaa..=0xaf) || (NEC && matches!(next, 0x6c..=0x6f));
        if !string {
            // Not a string instruction: it runs once.
            self.execute(bus, next);
            return;
        }
        self.repeat(bus, kind, next);
    }

    /// Takes the segment prefixes and the LOCKs from `op` on: the last segment counts. The opcode
    /// after them.
    fn prefixes<B: Bus>(&mut self, bus: &mut B, mut op: u8) -> u8 {
        loop {
            if let Some(seg) = segment_prefix(op) {
                self.prefix = seg;
            } else if op != 0xf0 && (NEC || op != 0xf1) {
                return op;
            }
            self.clk(t::OVERRIDE);
            op = self.fetch8(bus);
        }
    }

    /// Repeats string instruction `op` under prefix `kind` while CX is not zero and the
    /// prefix's condition holds, for `REP_BUDGET` cycles at most; then the 8086 starts the
    /// instruction again at the next step (its prefixes counted again, as MAME's does at a new
    /// time slice), the V20 goes on with it (2 cycles, as MAME's).
    fn repeat<B: Bus>(&mut self, bus: &mut B, kind: u8, op: u8) {
        self.clk(2);
        let compares = matches!(op, 0xa6 | 0xa7 | 0xae | 0xaf);
        let mut c = self.regs[CX];
        let start = self.clocks;
        while c != 0 {
            self.string_op(bus, op);
            c -= 1;
            if (compares && self.compared(kind)) || self.clocks - start >= REP_BUDGET {
                break;
            }
        }
        self.regs[CX] = c;
        if c == 0 {
            return;
        }
        if compares && self.compared(kind) {
            return;
        }
        if NEC {
            self.rep = Some(RepState {
                kind,
                op,
                prefix: self.prefix,
                ip: self.ip,
            });
        }
        self.ip = self.prev_ip;
    }

    /// Whether a comparison ends the repetition of a prefix.
    fn compared(&self, prefix: u8) -> bool {
        match prefix {
            0x64 => self.cf(),
            0x65 => !self.cf(),
            0xf2 => self.zf(),
            _ => !self.zf(),
        }
    }

    // ---- The V20's own instructions ----

    /// 0x60 to 0x6F on the V20: the 80186 instructions, REPNC and REPC.
    fn nec_186<B: Bus>(&mut self, bus: &mut B, op: u8) {
        match op {
            0x60 => {
                let sp = self.regs[SP];
                for r in [AX, CX, DX, BX] {
                    let value = self.regs[r];
                    self.push(bus, value);
                }
                self.push(bus, sp);
                for r in [BP, SI, DI] {
                    let value = self.regs[r];
                    self.push(bus, value);
                }
                self.clk(67);
            }
            0x61 => {
                for r in [DI, SI, BP] {
                    self.regs[r] = self.pop(bus);
                }
                // SP's own word is not read.
                self.regs[SP] = self.regs[SP].wrapping_add(2);
                for r in [BX, DX, CX, AX] {
                    self.regs[r] = self.pop(bus);
                }
                self.clk(75);
            }
            0x62 => {
                self.fetch_modrm(bus);
                let low = self.get_rm16(bus) as i16;
                let high = self.next_rm16(bus) as i16;
                let value = self.regs[usize::from(self.reg_field())] as i16;
                if value < low || value > high {
                    self.interrupt(bus, Some(5));
                }
                self.clk(20);
            }
            0x64 | 0x65 => self.rep(bus, op),
            0x68 => {
                let value = self.fetch16(bus);
                self.push(bus, value);
                self.clk(12);
            }
            0x69 | 0x6b => {
                self.fetch_modrm(bus);
                let src = self.get_rm16(bus);
                let imm = if op == 0x69 {
                    self.fetch16(bus)
                } else {
                    self.fetch8(bus) as i8 as u16
                };
                let res = i32::from(src as i16) * i32::from(imm as i16);
                let flag = u32::from(res >> 15 != 0 && res >> 15 != -1);
                self.carry = flag;
                self.overflow = flag;
                self.regs[usize::from(self.reg_field())] = res as u16;
                if op == 0x69 {
                    self.ckm(0, 0, 42, 52);
                } else {
                    self.ckm(0, 0, 34, 44);
                }
            }
            0x6a => {
                let value = self.fetch8(bus) as i8 as u16;
                self.push(bus, value);
                self.clk(11);
            }
            0x6c..=0x6f => self.string_op(bus, op),
            // FPO2, a coprocessor's instruction, as the 8087's: its operand is read.
            // 0x63, undefined, has an operand too.
            0x63 | 0x66 | 0x67 => {
                self.fetch_modrm(bus);
                self.get_rm16(bus);
                self.clk(10);
            }
            _ => self.clk(10),
        }
    }

    /// PREPARE (ENTER): a stack frame of `size` bytes, `level` levels deep.
    fn enter<B: Bus>(&mut self, bus: &mut B) {
        let size = self.fetch16(bus);
        let level = self.fetch8(bus);
        self.clk(23);
        let outer = self.regs[BP];
        self.push(bus, outer);
        let frame = self.regs[SP];
        // The outer frames' pointers, then this one's, above the frame's own memory.
        for i in 1..u16::from(level) {
            let value = self.read16(bus, SS, outer.wrapping_sub(i * 2));
            self.push(bus, value);
            self.clk(16);
        }
        if level != 0 {
            self.push(bus, frame);
        }
        self.regs[BP] = frame;
        self.regs[SP] = self.regs[SP].wrapping_sub(size);
    }

    /// The V20's 0x0F group: bit operations, packed decimal strings, nibble rotations and bit
    /// fields.
    fn nec_0f<B: Bus>(&mut self, bus: &mut B) {
        let op = self.fetch8(bus);
        match op {
            0x10..=0x1f => {
                self.fetch_modrm(bus);
                let word = op & 1 != 0;
                let value = if word {
                    u32::from(self.get_rm16(bus))
                } else {
                    u32::from(self.get_rm8(bus))
                };
                let bits = if word { 0xf } else { 0x7 };
                let (bit, cycles) = if op & 8 == 0 {
                    (
                        u32::from(self.r8(1)) & bits,
                        [3, 5, 4, 4][usize::from(op >> 1 & 3)],
                    )
                } else {
                    (
                        u32::from(self.fetch8(bus)) & bits,
                        [4, 6, 5, 5][usize::from(op >> 1 & 3)],
                    )
                };
                self.clk(cycles);
                let mask = 1u32 << bit;
                let res = match op >> 1 & 3 {
                    0 => {
                        // TEST1
                        self.zero = u16::from(value & mask != 0);
                        self.carry = 0;
                        self.overflow = 0;
                        return;
                    }
                    1 => value & !mask,
                    2 => value | mask,
                    _ => value ^ mask,
                };
                if word {
                    self.put_back_rm16(bus, res as u16);
                } else {
                    self.put_back_rm8(bus, res as u8);
                }
            }
            0x20 | 0x22 | 0x26 => {
                self.packed_decimal(bus, op);
                self.clk(7);
            }
            0x28 => {
                // ROL4: AL's low digit goes to its high one too, as on a real V20.
                self.fetch_modrm(bus);
                let (value, al) = (self.get_rm8(bus), self.al());
                self.put_back_rm8(bus, value << 4 | al & 0x0f);
                self.set_al(al << 4 | value >> 4);
                self.ckm(0, 0, 13, 28);
            }
            0x2a => {
                // ROR4: AL takes the whole operand, as on a real V20.
                self.fetch_modrm(bus);
                let (value, al) = (self.get_rm8(bus), self.al());
                self.put_back_rm8(bus, al << 4 | value >> 4);
                self.set_al(value);
                self.ckm(0, 0, 17, 32);
            }
            0x31 | 0x39 => self.bit_insert(bus, op == 0x39),
            0x33 | 0x3b => self.bit_extract(bus, op == 0x3b),
            _ => {
                // BRKEM (0xFF) enters the 8080 mode, which this core does not run; the other
                // codes are undefined.
                if op == 0xff {
                    self.fault = true;
                    self.ip = self.prev_ip;
                }
            }
        }
    }

    /// ADD4S (0x20), SUB4S (0x22), CMP4S (0x26): CL digits of packed decimal at DS1:IY (ES:DI)
    /// and DS0:IX (DS:SI), each byte added or subtracted, then adjusted as by DAA or DAS. The zero
    /// flag says that all are 0.
    fn packed_decimal<B: Bus>(&mut self, bus: &mut B, op: u8) {
        let add = op == 0x20;
        let count = u16::from(self.r8(1)).div_ceil(2);
        let (mut si, mut di) = (self.regs[SI], self.regs[DI]);
        self.zero = 0;
        self.carry = 0;
        for _ in 0..count {
            self.clk(19);
            let s = self.read8(bus, DS, si);
            let address = self.es_address(di);
            let d = bus.read(address);
            let carry = self.cf();
            let (sum, half, over) = if add {
                let (sum, first) = d.overflowing_add(s);
                let (sum, second) = sum.overflowing_add(carry.into());
                (
                    sum,
                    (d & 15) + (s & 15) + u8::from(carry) > 15,
                    first | second,
                )
            } else {
                let (sum, first) = d.overflowing_sub(s);
                let (sum, second) = sum.overflowing_sub(carry.into());
                (sum, d & 15 < (s & 15) + u8::from(carry), first | second)
            };
            let (bcd, _, carry) = adjusted(sum, half, over, add);
            self.carry = carry.into();
            if op != 0x26 {
                bus.write(address, bcd);
            }
            if bcd != 0 {
                self.zero = 1;
            }
            si = si.wrapping_add(1);
            di = di.wrapping_add(1);
        }
    }

    /// INS: AX's low bits into the bit field at DS1:IY (ES:DI), from the bit offset in the
    /// ModRM's r/m register, as long as the reg register (or the immediate) plus one.
    fn bit_insert<B: Bus>(&mut self, bus: &mut B, immediate: bool) {
        self.fetch_modrm(bus);
        let offset_reg = self.modrm & 7;
        let offset = u32::from(self.r8(offset_reg) & 0x0f);
        let length = if immediate {
            u32::from(self.fetch8(bus) & 0x0f) + 1
        } else {
            u32::from(self.r8(self.reg_field()) & 0x0f) + 1
        };
        let field = (1u32 << length) - 1;
        // Before AX is read, which may hold the offset.
        self.set_r8(offset_reg, ((offset + length) & 0x0f) as u8);
        let ax = u32::from(self.regs[AX]);
        let address = self.es_address(self.regs[DI]);
        let old = u32::from(bus.read_word(address));
        let new = (old & !(field << offset)) | ((ax & field) << offset);
        bus.write_word(address, new as u16);
        if offset + length > 15 {
            self.regs[DI] = self.regs[DI].wrapping_add(2);
        }
        if offset + length > 16 {
            let rest = (1u32 << (length - (16 - offset))) - 1;
            let address = self.es_address(self.regs[DI]);
            let old = u32::from(bus.read_word(address));
            bus.write_word(
                address,
                ((old & !rest) | ((ax >> (16 - offset)) & rest)) as u16,
            );
        }
        self.clk(if immediate { 103 } else { 113 });
    }

    /// EXT: the bit field at DS0:IX (DS:SI) into AX.
    fn bit_extract<B: Bus>(&mut self, bus: &mut B, immediate: bool) {
        self.fetch_modrm(bus);
        let offset_reg = self.modrm & 7;
        let offset = u32::from(self.r8(offset_reg) & 0x0f);
        let length = if immediate {
            u32::from(self.fetch8(bus) & 0x0f) + 1
        } else {
            u32::from(self.r8(self.reg_field()) & 0x0f) + 1
        };
        let mut ax = u32::from(self.read16(bus, DS, self.regs[SI])) >> offset;
        if offset + length > 15 {
            self.regs[SI] = self.regs[SI].wrapping_add(2);
        }
        if offset + length > 16 {
            ax |= u32::from(self.read16(bus, DS, self.regs[SI])) << (16 - offset);
        }
        self.regs[AX] = (ax & ((1u32 << length) - 1)) as u16;
        self.set_r8(offset_reg, ((offset + length) & 0x0f) as u8);
        self.clk(if immediate { 52 } else { 59 });
    }
}

#[cfg(test)]
mod tests {
    mod conformance;

    use super::*;
    use std::collections::VecDeque;

    /// 1 MB of RAM, ports that read what the test queues (else their low byte XOR 0x5a), and
    /// logs of the port writes, the acknowledges and the interrupt flag's changes.
    struct TestBus {
        memory: Vec<u8>,
        inputs: VecDeque<u8>,
        outputs: Vec<(u16, u8)>,
        vectors: VecDeque<u8>,
        acks: usize,
        iflag: Vec<bool>,
    }

    impl TestBus {
        fn new() -> TestBus {
            TestBus {
                memory: vec![0; 0x10_0000],
                inputs: VecDeque::new(),
                outputs: Vec::new(),
                vectors: VecDeque::new(),
                acks: 0,
                iflag: Vec::new(),
            }
        }

        fn load(&mut self, at: u32, bytes: &[u8]) {
            for (i, &byte) in bytes.iter().enumerate() {
                self.memory[(at as usize + i) & 0xf_ffff] = byte;
            }
        }

        fn word(&self, at: u32) -> u16 {
            u16::from_le_bytes([
                self.memory[at as usize],
                self.memory[(at as usize + 1) & 0xf_ffff],
            ])
        }

        fn set_word(&mut self, at: u32, value: u16) {
            self.load(at, &value.to_le_bytes());
        }

        /// Interrupt `n` calls `segment:offset`.
        fn set_vector(&mut self, n: u8, segment: u16, offset: u16) {
            self.set_word(u32::from(n) * 4, offset);
            self.set_word(u32::from(n) * 4 + 2, segment);
        }
    }

    impl Bus for TestBus {
        fn read(&mut self, address: u32) -> u8 {
            self.memory[address as usize]
        }

        fn write(&mut self, address: u32, value: u8) {
            self.memory[address as usize] = value;
        }

        fn input(&mut self, port: u16) -> u8 {
            self.inputs.pop_front().unwrap_or(port as u8 ^ 0x5a)
        }

        fn output(&mut self, port: u16, value: u8) {
            self.outputs.push((port, value));
        }

        fn interrupt_ack(&mut self) -> u8 {
            self.acks += 1;
            self.vectors.pop_front().unwrap_or(0xff)
        }

        fn interrupt_flag(&mut self, set: bool) {
            self.iflag.push(set);
        }
    }

    /// Code at 0000:0100, the stack at 0000:F000, DS 0x3000, ES 0x5000, SS 0.
    fn machine<const NEC: bool>(code: &[u8]) -> (Cpu<NEC>, TestBus) {
        let mut bus = TestBus::new();
        bus.load(0x100, code);
        let mut cpu = Cpu::<NEC>::new();
        cpu.set_sreg(CS, 0);
        cpu.set_ip(0x100);
        cpu.set_sreg(DS, 0x3000);
        cpu.set_sreg(ES, 0x5000);
        cpu.set_reg(SP, 0xf000);
        (cpu, bus)
    }

    fn run<const NEC: bool>(cpu: &mut Cpu<NEC>, bus: &mut TestBus, steps: usize) -> u64 {
        (0..steps).map(|_| u64::from(cpu.step(bus))).sum()
    }

    /// Steps until IP reaches `ip`; the cycles.
    fn run_to<const NEC: bool>(cpu: &mut Cpu<NEC>, bus: &mut TestBus, ip: u16) -> u64 {
        let mut cycles = 0;
        for _ in 0..1_000_000 {
            if cpu.ip() == ip {
                return cycles;
            }
            cycles += u64::from(cpu.step(bus));
        }
        panic!("IP never reached {ip:04x}");
    }

    /// The arithmetic flags.
    const ARITH: u16 = CARRY | PARITY | AUX | ZERO | SIGN | OVERFLOW;

    fn parity(value: u32) -> bool {
        (value as u8).count_ones().is_multiple_of(2)
    }

    /// The flags of a result (`bits` wide) with carry, aux and overflow.
    fn flags_of(result: u32, bits: u32, carry: bool, aux: bool, overflow: bool) -> u16 {
        let mask = (1u32 << bits) - 1;
        let sign = 1u32 << (bits - 1);
        let r = result & mask;
        let mut f = 0;
        if carry {
            f |= CARRY;
        }
        if parity(r) {
            f |= PARITY;
        }
        if aux {
            f |= AUX;
        }
        if r == 0 {
            f |= ZERO;
        }
        if r & sign != 0 {
            f |= SIGN;
        }
        if overflow {
            f |= OVERFLOW;
        }
        f
    }

    /// ADD, OR, ADC, SBB, AND, SUB, XOR, CMP by the book (the logic ones clear AF, as MAME's
    /// do): the result and the flags.
    fn reference_alu(operation: u8, a: u32, b: u32, carry_in: bool, bits: u32) -> (u32, u16) {
        let mask = (1u32 << bits) - 1;
        let sign = 1u32 << (bits - 1);
        let c = u32::from(carry_in);
        match operation {
            0 | 2 => {
                let c = if operation == 2 { c } else { 0 };
                let r = a + b + c;
                let f = flags_of(
                    r,
                    bits,
                    r > mask,
                    (a ^ b ^ r) & 0x10 != 0,
                    (a ^ r) & (b ^ r) & sign != 0,
                );
                (r & mask, f)
            }
            3 | 5 | 7 => {
                let c = if operation == 3 { c } else { 0 };
                let r = i64::from(a) - i64::from(b) - i64::from(c);
                let ru = r as u32;
                let f = flags_of(
                    ru,
                    bits,
                    r < 0,
                    (a ^ b ^ ru) & 0x10 != 0,
                    (a ^ b) & (a ^ ru) & sign != 0,
                );
                (if operation == 7 { a } else { ru & mask }, f)
            }
            _ => {
                let r = match operation {
                    1 => a | b,
                    4 => a & b,
                    _ => a ^ b,
                };
                (r, flags_of(r, bits, false, false, false))
            }
        }
    }

    fn alu_matches<const NEC: bool>() {
        let values = [
            0u32, 1, 0x0f, 0x10, 0x7f, 0x80, 0x81, 0xfe, 0xff, 0x7fff, 0x8000, 0x8001, 0xfffe,
            0xffff, 0x1234, 0x0f0f, 0x5a5a,
        ];
        for operation in 0..8u8 {
            for &a in &values {
                for &b in &values {
                    for carry in [false, true] {
                        // ALU AL,BL then ALU AX,BX.
                        let (mut cpu, mut bus) =
                            machine::<NEC>(&[operation << 3, 0xd8, operation << 3 | 1, 0xd8]);
                        cpu.set_flags(if carry { CARRY } else { 0 });
                        cpu.set_reg(AX, (a & 0xff) as u16);
                        cpu.set_reg(BX, (b & 0xff) as u16);
                        cpu.step(&mut bus);
                        let (r, f) = reference_alu(operation, a & 0xff, b & 0xff, carry, 8);
                        assert_eq!(u32::from(cpu.reg(AX)), r, "op {operation} {a:x} {b:x}");
                        assert_eq!(cpu.flags() & ARITH, f, "op {operation} {a:x} {b:x}");
                        cpu.set_flags(if carry { CARRY } else { 0 });
                        cpu.set_reg(AX, a as u16);
                        cpu.set_reg(BX, b as u16);
                        cpu.step(&mut bus);
                        let (r, f) = reference_alu(operation, a, b, carry, 16);
                        assert_eq!(u32::from(cpu.reg(AX)), r, "op {operation} {a:x} {b:x}");
                        assert_eq!(cpu.flags() & ARITH, f, "op {operation} {a:x} {b:x}");
                    }
                }
            }
        }
    }

    #[test]
    fn reset_state() {
        let cpu = I8086::new();
        assert_eq!(cpu.sreg(CS), 0xffff);
        assert_eq!(cpu.ip(), 0);
        assert_eq!(cpu.pc(), 0xffff0);
        assert_eq!(cpu.flags(), 0xf002);
        assert_eq!(V20::new().flags(), 0xf002);
    }

    #[test]
    fn alu_on_registers_matches_the_reference() {
        alu_matches::<false>();
        alu_matches::<true>();
    }

    #[test]
    fn alu_forms_memory_and_immediates() {
        // ADD [BX],AX; SUB AX,[BX+2]; CMP AL,0x12; OR AX,0x0f00; AND BYTE [BX],0x0f;
        // ADC WORD [BX+4],-1 (sign-extended); XOR BL,[BX]
        let code = [
            0x01, 0x07, 0x2b, 0x47, 0x02, 0x3c, 0x12, 0x0d, 0x00, 0x0f, 0x80, 0x27, 0x0f, 0x83,
            0x57, 0x04, 0xff, 0x32, 0x1f,
        ];
        let (mut cpu, mut bus) = machine::<false>(&code);
        cpu.set_reg(BX, 0x10);
        cpu.set_reg(AX, 0x0102);
        bus.set_word(0x30010, 0x1111);
        bus.set_word(0x30012, 0x0003);
        bus.set_word(0x30014, 0x0005);
        cpu.step(&mut bus);
        assert_eq!(bus.word(0x30010), 0x1213);
        cpu.step(&mut bus);
        assert_eq!(cpu.reg(AX), 0x00ff);
        cpu.step(&mut bus);
        assert_eq!(cpu.flags() & (ZERO | CARRY), 0);
        cpu.step(&mut bus);
        assert_eq!(cpu.reg(AX), 0x0fff);
        cpu.step(&mut bus);
        assert_eq!(bus.memory[0x30010], 0x03);
        cpu.set_flags(CARRY);
        cpu.step(&mut bus);
        assert_eq!(bus.word(0x30014), 0x0005);
        assert_ne!(cpu.flags() & CARRY, 0);
        cpu.step(&mut bus);
        assert_eq!(cpu.reg(BX) & 0xff, 0x10 ^ 0x03);
    }

    #[test]
    fn inc_and_dec_keep_the_carry() {
        for v in [0u16, 0x7f, 0x80, 0xff, 0x7fff, 0x8000, 0xffff] {
            // INC AX; DEC BX; INC CL (FE C1); DEC DL (FE CA)
            let (mut cpu, mut bus) = machine::<false>(&[0x40, 0x4b, 0xfe, 0xc1, 0xfe, 0xca]);
            cpu.set_flags(CARRY);
            cpu.set_reg(AX, v);
            cpu.set_reg(BX, v);
            cpu.set_reg(CX, v & 0xff);
            cpu.set_reg(DX, v & 0xff);
            let (r, f) = reference_alu(0, u32::from(v), 1, false, 16);
            cpu.step(&mut bus);
            assert_eq!(u32::from(cpu.reg(AX)), r);
            assert_eq!(cpu.flags() & ARITH, (f & !CARRY) | CARRY);
            let (r, f) = reference_alu(5, u32::from(v), 1, false, 16);
            cpu.step(&mut bus);
            assert_eq!(u32::from(cpu.reg(BX)), r);
            assert_eq!(cpu.flags() & ARITH, (f & !CARRY) | CARRY);
            let (r, f) = reference_alu(0, u32::from(v & 0xff), 1, false, 8);
            cpu.step(&mut bus);
            assert_eq!(u32::from(cpu.reg(CX)), r);
            assert_eq!(cpu.flags() & ARITH, (f & !CARRY) | CARRY);
            let (r, f) = reference_alu(5, u32::from(v & 0xff), 1, false, 8);
            cpu.step(&mut bus);
            assert_eq!(u32::from(cpu.reg(DX)), r);
            assert_eq!(cpu.flags() & ARITH, (f & !CARRY) | CARRY);
        }
    }

    /// DAA and DAS as MAME's `ADJ4`.
    fn reference_daa(al: u8, flags: u16, add: bool) -> (u8, u16) {
        let (cf, af) = (flags & CARRY != 0, flags & AUX != 0);
        let low = af || al & 0x0f > 9;
        // What real chips do with 0x9A to 0x9F after a half carry (cpu::i86::tests::conformance).
        let high = cf || al > 0x9f || al > 0x99 && !af;
        let sign = if add { 1 } else { -1 };
        let correction = 6 * i16::from(low) + 0x60 * i16::from(high);
        let al = (i16::from(al) + sign * correction) as u8;
        let f = flags_of(u32::from(al), 8, high, low, flags & OVERFLOW != 0);
        (al, f)
    }

    #[test]
    fn daa_and_das_match_the_reference() {
        for al in 0..=255u8 {
            for flags in [0, CARRY, AUX, CARRY | AUX] {
                for (op, add) in [(0x27u8, true), (0x2f, false)] {
                    let (mut cpu, mut bus) = machine::<false>(&[op]);
                    cpu.set_reg(AX, u16::from(al));
                    cpu.set_flags(flags);
                    cpu.step(&mut bus);
                    let (r, f) = reference_daa(al, flags, add);
                    assert_eq!(cpu.reg(AX) as u8, r);
                    assert_eq!(cpu.flags() & ARITH, f, "{al:02x} {flags:x} {add}");
                }
            }
        }
    }

    #[test]
    fn decimal_addition_with_daa() {
        // MOV AL,0x38; ADD AL,0x45; DAA; MOV BL,AL; MOV AL,0x99; ADD AL,0x01; DAA
        let (mut cpu, mut bus) = machine::<false>(&[
            0xb0, 0x38, 0x04, 0x45, 0x27, 0x88, 0xc3, 0xb0, 0x99, 0x04, 0x01, 0x27,
        ]);
        run(&mut cpu, &mut bus, 7);
        assert_eq!(cpu.reg(BX) & 0xff, 0x83);
        assert_eq!(cpu.reg(AX) & 0xff, 0x00);
        assert_ne!(cpu.flags() & CARRY, 0);
    }

    #[test]
    fn aaa_and_aas_change_ah_by_one_whatever_al_is() {
        fn run<const NEC: bool>(op: u8, ax: u16, flags: u16) -> (u16, u16) {
            let (mut cpu, mut bus) = machine::<NEC>(&[op]);
            cpu.set_reg(AX, ax);
            cpu.set_flags(flags);
            cpu.step(&mut bus);
            (cpu.reg(AX), cpu.flags() & (CARRY | AUX))
        }
        for (op, ax, flags, expected) in [
            // AL overflows; no adjustment; AL below 6 with a borrow.
            (0x37, 0x00fa, 0, (0x0100, CARRY | AUX)),
            (0x37, 0x0035, CARRY, (0x0005, 0)),
            (0x3f, 0x0502, AUX, (0x040c, CARRY | AUX)),
        ] {
            assert_eq!(run::<false>(op, ax, flags), expected, "8086, {op:02x}");
            assert_eq!(run::<true>(op, ax, flags), expected, "V20, {op:02x}");
        }
    }

    #[test]
    fn aam_and_aad() {
        // AAM 16, then AAD 16: the V20 uses the base for AAM only.
        let (mut cpu, mut bus) = machine::<false>(&[0xd4, 0x10, 0xd5, 0x10]);
        cpu.set_reg(AX, 0x0037);
        cpu.step(&mut bus);
        assert_eq!(cpu.reg(AX), 0x0307);
        cpu.step(&mut bus);
        assert_eq!(cpu.reg(AX), 0x0037);
        let (mut cpu, mut bus) = machine::<true>(&[0xd4, 0x10, 0xd5, 0x10]);
        cpu.set_reg(AX, 0x0037);
        cpu.step(&mut bus);
        assert_eq!(cpu.reg(AX), 0x0307);
        cpu.step(&mut bus);
        assert_eq!(cpu.reg(AX), 0x0025);
        assert_eq!(cpu.flags() & (ZERO | SIGN), 0);
        // AAM 0 on the 8086: a divide error.
        let (mut cpu, mut bus) = machine::<false>(&[0xd4, 0x00]);
        bus.set_vector(0, 0x0040, 0x0000);
        cpu.step(&mut bus);
        assert_eq!(cpu.pc(), 0x400);
        // On the V20, no error: AH all ones.
        let (mut cpu, mut bus) = machine::<true>(&[0xd4, 0x00]);
        cpu.set_reg(AX, 0x0037);
        cpu.step(&mut bus);
        assert_eq!(cpu.reg(AX), 0xff37);
    }

    /// Runs one instruction with AX, BX, CX set and ZF and SF set first: AX, DX, the flags.
    fn mul_case<const NEC: bool>(code: &[u8], ax: u16, bx: u16, cx: u16) -> (u16, u16, u16) {
        let (mut cpu, mut bus) = machine::<NEC>(code);
        cpu.set_reg(AX, ax);
        cpu.set_reg(BX, bx);
        cpu.set_reg(CX, cx);
        cpu.set_flags(ZERO | SIGN);
        cpu.step(&mut bus);
        (cpu.reg(AX), cpu.reg(DX), cpu.flags())
    }

    fn multiplication<const NEC: bool>() {
        // MUL BL: 0x10 × 0x20 = 0x200: CF and OF set; the 8086 clears ZF (AX not 0), the V20
        // leaves it.
        let (ax, _, f) = mul_case::<NEC>(&[0xf6, 0xe3], 0x0010, 0x0020, 0);
        assert_eq!(ax, 0x0200);
        assert_eq!(f & (CARRY | OVERFLOW), CARRY | OVERFLOW);
        assert_eq!(f & ZERO != 0, NEC);
        // IMUL CX: -2 × 3 = -6 in DX:AX. CF and OF say that the product does not fit AX.
        let (ax, dx, f) = mul_case::<NEC>(&[0xf7, 0xe9], 0xfffe, 0, 3);
        assert_eq!((ax, dx), (0xfffa, 0xffff));
        assert_eq!(f & (CARRY | OVERFLOW), 0);
        // IMUL BL (F6 EB): -1 × -1 = 1.
        let (ax, _, f) = mul_case::<NEC>(&[0xf6, 0xeb], 0x00ff, 0x00ff, 0);
        assert_eq!(ax, 1);
        assert_eq!(f & CARRY, 0);
        // MUL CX: 0x1234 × 0x100.
        let (ax, dx, f) = mul_case::<NEC>(&[0xf7, 0xe1], 0x1234, 0, 0x100);
        assert_eq!((ax, dx), (0x3400, 0x0012));
        assert_eq!(f & CARRY, CARRY);
    }

    #[test]
    fn multiplication_flags_differ() {
        multiplication::<false>();
        multiplication::<true>();
    }

    #[test]
    fn division_and_divide_errors() {
        // DIV BL (100 / 7); IDIV CX; DIV DL by zero
        let (mut cpu, mut bus) = machine::<false>(&[0xf6, 0xf3, 0xf7, 0xf9, 0xf6, 0xf2]);
        bus.set_vector(0, 0x0080, 0x0000);
        cpu.set_reg(AX, 100);
        cpu.set_reg(BX, 7);
        cpu.step(&mut bus);
        assert_eq!(cpu.reg(AX), 0x020e);
        assert_eq!(cpu.flags() & ZERO, 0);
        // -1000 / 7 = -142 remainder -6.
        cpu.set_reg(DX, 0xffff);
        cpu.set_reg(AX, (-1000i16) as u16);
        cpu.set_reg(CX, 7);
        cpu.step(&mut bus);
        assert_eq!(cpu.reg(AX), (-142i16) as u16);
        assert_eq!(cpu.reg(DX), (-6i16) as u16);
        cpu.set_reg(DX, 0);
        cpu.step(&mut bus);
        // The divide error pushes the address after the instruction.
        assert_eq!(cpu.pc(), 0x800);
        assert_eq!(bus.word(0xeffa), 0x106);
        // The V20: CF and OF set by a division that fits.
        let (mut cpu, mut bus) = machine::<true>(&[0xf6, 0xf3]);
        cpu.set_reg(AX, 100);
        cpu.set_reg(BX, 7);
        cpu.step(&mut bus);
        assert_eq!(cpu.reg(AX), 0x020e);
        assert_eq!(cpu.flags() & (CARRY | OVERFLOW), CARRY | OVERFLOW);
        // A quotient too large: the registers kept.
        let (mut cpu, mut bus) = machine::<true>(&[0xf6, 0xf3]);
        bus.set_vector(0, 0x0080, 0x0000);
        cpu.set_reg(AX, 0x1000);
        cpu.set_reg(BX, 2);
        cpu.step(&mut bus);
        assert_eq!(cpu.reg(AX), 0x1000);
        assert_eq!(cpu.pc(), 0x800);
    }

    #[test]
    fn signed_division_bounds() {
        // IDIV CX: -2^31 / -1 does not fit: a divide error; -0x7fff fits, -0x8000 does not
        // (MAME's bound for the 8086 and the V20).
        for (dx, ax, cx, fits) in [
            (0x8000u16, 0x0000u16, 0xffffu16, false),
            (0xffff, 0x8001, 0x0001, true),
            (0xffff, 0x8000, 0x0001, false),
            (0x0000, 0x7fff, 0x0001, true),
        ] {
            let (mut cpu, mut bus) = machine::<false>(&[0xf7, 0xf9]);
            bus.set_vector(0, 0x0080, 0x0000);
            cpu.set_reg(DX, dx);
            cpu.set_reg(AX, ax);
            cpu.set_reg(CX, cx);
            cpu.step(&mut bus);
            assert_eq!(cpu.pc() == 0x800, !fits, "{dx:04x}{ax:04x} / {cx:04x}");
        }
    }

    /// A shift or rotation of `bits`-wide `value` by one, by the book: result, CF, OF.
    fn reference_shift(operation: u8, value: u32, carry: bool, bits: u32) -> (u32, bool, bool) {
        let mask = (1u32 << bits) - 1;
        let sign = 1u32 << (bits - 1);
        let c = u32::from(carry);
        let (r, cf) = match operation {
            0 => (
                ((value << 1) | (value >> (bits - 1))) & mask,
                value & sign != 0,
            ),
            1 => ((value >> 1) | ((value & 1) << (bits - 1)), value & 1 != 0),
            2 => (((value << 1) | c) & mask, value & sign != 0),
            3 => ((value >> 1) | (c << (bits - 1)), value & 1 != 0),
            4 | 6 => ((value << 1) & mask, value & sign != 0),
            5 => (value >> 1, value & 1 != 0),
            _ => ((value >> 1) | (value & sign), value & 1 != 0),
        };
        let of = if operation == 7 {
            false
        } else {
            (r ^ value) & sign != 0
        };
        (r, cf, of)
    }

    fn shifts_by_one<const NEC: bool>() {
        for operation in 0..8u8 {
            for value in [
                0u32, 1, 0x40, 0x80, 0x81, 0xc3, 0xff, 0x4000, 0x8000, 0xc001,
            ] {
                for carry in [false, true] {
                    // D0 /op AL; D1 /op AX
                    let modrm = 0xc0 | operation << 3;
                    let (mut cpu, mut bus) = machine::<NEC>(&[0xd0, modrm, 0xd1, modrm]);
                    cpu.set_flags(if carry { CARRY } else { 0 });
                    cpu.set_reg(AX, (value & 0xff) as u16);
                    cpu.step(&mut bus);
                    let (r, cf, of) = reference_shift(operation, value & 0xff, carry, 8);
                    assert_eq!(u32::from(cpu.reg(AX)), r, "op {operation} {value:x}");
                    assert_eq!(cpu.flags() & CARRY != 0, cf);
                    assert_eq!(cpu.flags() & OVERFLOW != 0, of);
                    cpu.set_flags(if carry { CARRY } else { 0 });
                    cpu.set_reg(AX, value as u16);
                    cpu.step(&mut bus);
                    let (r, cf, of) = reference_shift(operation, value & 0xffff, carry, 16);
                    assert_eq!(u32::from(cpu.reg(AX)), r, "op {operation} {value:x}");
                    assert_eq!(cpu.flags() & CARRY != 0, cf);
                    assert_eq!(cpu.flags() & OVERFLOW != 0, of);
                }
            }
        }
    }

    #[test]
    fn shifts_by_one_match_the_reference() {
        shifts_by_one::<false>();
        shifts_by_one::<true>();
    }

    #[test]
    fn shifts_by_cl() {
        // SHL AL,CL (D2 E0); SAR BX,CL (D3 FB); ROL DX,CL (D3 C2)
        let (mut cpu, mut bus) = machine::<false>(&[0xd2, 0xe0, 0xd3, 0xfb, 0xd3, 0xc2]);
        cpu.set_reg(CX, 3);
        cpu.set_reg(AX, 0x00b1);
        cpu.set_reg(BX, 0x8010);
        cpu.set_reg(DX, 0x8001);
        cpu.set_flags(OVERFLOW);
        let cycles = cpu.step(&mut bus);
        assert_eq!(cpu.reg(AX), 0x0088);
        assert_ne!(cpu.flags() & CARRY, 0);
        // The 8086 leaves OF after a shift by CL.
        assert_ne!(cpu.flags() & OVERFLOW, 0);
        assert_eq!(cycles, 8 + 4 * 3);
        cpu.step(&mut bus);
        assert_eq!(cpu.reg(BX), 0xf002);
        cpu.step(&mut bus);
        assert_eq!(cpu.reg(DX), 0x000c);
        // A count of 0 changes nothing.
        let (mut cpu, mut bus) = machine::<false>(&[0xd2, 0xe0]);
        cpu.set_reg(AX, 0x0081);
        cpu.set_flags(CARRY);
        cpu.step(&mut bus);
        assert_eq!(cpu.reg(AX), 0x0081);
        assert_ne!(cpu.flags() & CARRY, 0);
        // Counts past the width: SHL AL,9 clears it and its carry.
        let (mut cpu, mut bus) = machine::<false>(&[0xd2, 0xe0]);
        cpu.set_reg(AX, 0x00ff);
        cpu.set_reg(CX, 9);
        cpu.step(&mut bus);
        assert_eq!(cpu.reg(AX), 0);
        assert_eq!(cpu.flags() & (CARRY | ZERO), ZERO);
        // /6 is SHL.
        let (mut cpu, mut bus) = machine::<false>(&[0xd0, 0xf0]);
        cpu.set_reg(AX, 0x0041);
        cpu.step(&mut bus);
        assert_eq!(cpu.reg(AX), 0x0082);
        // The V20 shifts by an immediate (C0 /4 ib, C1 /5 ib).
        let (mut cpu, mut bus) = machine::<true>(&[0xc0, 0xe0, 0x04, 0xc1, 0xeb, 0x08]);
        cpu.set_reg(AX, 0x0013);
        cpu.set_reg(BX, 0xab00);
        run(&mut cpu, &mut bus, 2);
        assert_eq!(cpu.reg(AX), 0x0030);
        assert_eq!(cpu.reg(BX), 0x00ab);
    }

    /// MOV AX,[ea] from `code`, with BX, SI, DI, BP and DS, SS set.
    fn load_ax<const NEC: bool>(bus: &mut TestBus, code: &[u8]) -> u16 {
        bus.load(0x100, code);
        let mut cpu = Cpu::<NEC>::new();
        cpu.set_sreg(CS, 0);
        cpu.set_ip(0x100);
        cpu.set_sreg(DS, 0x3000);
        cpu.set_sreg(SS, 0x4000);
        cpu.set_reg(BX, 0x1000);
        cpu.set_reg(SI, 0x0200);
        cpu.set_reg(DI, 0x0030);
        cpu.set_reg(BP, 0x2000);
        cpu.step(bus);
        cpu.reg(AX)
    }

    #[test]
    fn effective_addresses() {
        let (bx, si, di, bp) = (0x1000u16, 0x0200u16, 0x0030u16, 0x2000u16);
        let (ds, ss) = (0x3000u32, 0x4000u32);
        for mode in 0..3u8 {
            for rm in 0..8u8 {
                for disp in [0u16, 0x7f, 0xff80, 0x1234] {
                    let disp = if mode == 1 {
                        disp as u8 as i8 as u16
                    } else {
                        disp
                    };
                    let (base, seg) = match rm {
                        0 => (bx.wrapping_add(si), ds),
                        1 => (bx.wrapping_add(di), ds),
                        2 => (bp.wrapping_add(si), ss),
                        3 => (bp.wrapping_add(di), ss),
                        4 => (si, ds),
                        5 => (di, ds),
                        6 if mode == 0 => (0, ds),
                        6 => (bp, ss),
                        _ => (bx, ds),
                    };
                    let offset = if mode == 0 && rm == 6 {
                        0x1234
                    } else {
                        base.wrapping_add(if mode == 0 { 0 } else { disp })
                    };
                    let address = (seg << 4) + u32::from(offset);
                    let mut code = vec![0x8b, mode << 6 | rm];
                    match mode {
                        0 if rm == 6 => code.extend_from_slice(&0x1234u16.to_le_bytes()),
                        1 => code.push(disp as u8),
                        2 => code.extend_from_slice(&disp.to_le_bytes()),
                        _ => {}
                    }
                    let mut bus = TestBus::new();
                    bus.set_word(address, 0xbeef ^ offset);
                    assert_eq!(load_ax::<false>(&mut bus, &code), 0xbeef ^ offset);
                    assert_eq!(load_ax::<true>(&mut bus, &code), 0xbeef ^ offset);
                }
            }
        }
    }

    fn segment_overrides<const NEC: bool>() {
        // ES: MOV AX,[BX]; CS: MOV CX,[BP]; SS: MOV DX,[SI]
        let (mut cpu, mut bus) =
            machine::<NEC>(&[0x26, 0x8b, 0x07, 0x2e, 0x8b, 0x4e, 0x00, 0x36, 0x8b, 0x14]);
        bus.set_word(0x50010, 0x1111);
        bus.set_word(0x00020, 0x2222);
        bus.set_word(0x00030, 0x3333);
        cpu.set_reg(BX, 0x10);
        cpu.set_reg(BP, 0x20);
        cpu.set_reg(SI, 0x30);
        run(&mut cpu, &mut bus, 3);
        assert_eq!([AX, CX, DX].map(|r| cpu.reg(r)), [0x1111, 0x2222, 0x3333]);
    }

    #[test]
    fn segment_overrides_apply() {
        segment_overrides::<false>();
        segment_overrides::<true>();
    }

    #[test]
    fn moves_exchanges_and_pointers() {
        // MOV [0x0010],AX (A3); MOV CL,[0x0010] (8A 0E 10 00); XCHG AX,DX (92);
        // XCHG [BX],CH (86 2F); LES SI,[BX] (C4 37); LDS DI,[BX+4] (C5 7F 04);
        // MOV ES,AX (8E C0); MOV BX,ES (8C C3); LEA BP,[BX+SI+0x10] (8D 68 10)
        let code = [
            0xa3, 0x10, 0x00, 0x8a, 0x0e, 0x10, 0x00, 0x92, 0x86, 0x2f, 0xc4, 0x37, 0xc5, 0x7f,
            0x04, 0x8e, 0xc0, 0x8c, 0xc3, 0x8d, 0x68, 0x10,
        ];
        let (mut cpu, mut bus) = machine::<false>(&code);
        cpu.set_reg(AX, 0x1234);
        cpu.set_reg(DX, 0x5678);
        cpu.set_reg(CX, 0xab00);
        cpu.set_reg(BX, 0x20);
        bus.load(0x30020, &[0x99, 0x88, 0x77, 0x66, 0x55, 0x44, 0x33, 0x22]);
        cpu.step(&mut bus);
        assert_eq!(bus.word(0x30010), 0x1234);
        cpu.step(&mut bus);
        assert_eq!(cpu.reg(CX), 0xab34);
        cpu.step(&mut bus);
        assert_eq!((cpu.reg(AX), cpu.reg(DX)), (0x5678, 0x1234));
        cpu.step(&mut bus);
        assert_eq!(cpu.reg(CX), 0x9934);
        assert_eq!(bus.memory[0x30020], 0xab);
        cpu.step(&mut bus);
        assert_eq!((cpu.reg(SI), cpu.sreg(ES)), (0x88ab, 0x6677));
        cpu.step(&mut bus);
        assert_eq!((cpu.reg(DI), cpu.sreg(DS)), (0x4455, 0x2233));
        cpu.step(&mut bus);
        assert_eq!(cpu.sreg(ES), 0x5678);
        cpu.step(&mut bus);
        assert_eq!(cpu.reg(BX), 0x5678);
        cpu.step(&mut bus);
        assert_eq!(
            cpu.reg(BP),
            0x5678u16.wrapping_add(0x88ab).wrapping_add(0x10)
        );
    }

    #[test]
    fn stack_calls_and_returns() {
        // CALL +3; HLT; NOP; NOP; at 0x106: PUSH AX; POP BX; PUSH SP; POP AX; RET
        let code = [
            0xe8, 0x03, 0x00, 0xf4, 0x90, 0x90, 0x50, 0x5b, 0x54, 0x58, 0xc3,
        ];
        let (mut cpu, mut bus) = machine::<false>(&code);
        cpu.set_reg(AX, 0x4321);
        cpu.step(&mut bus);
        assert_eq!(cpu.ip(), 0x106);
        assert_eq!(bus.word(0xeffe), 0x103);
        run(&mut cpu, &mut bus, 2);
        assert_eq!(cpu.reg(BX), 0x4321);
        cpu.step(&mut bus);
        // PUSH SP pushes SP after the push.
        assert_eq!(bus.word(0xeffc), 0xeffc);
        cpu.step(&mut bus);
        assert_eq!(cpu.reg(AX), 0xeffc);
        cpu.step(&mut bus);
        assert_eq!(cpu.ip(), 0x103);
        assert_eq!(cpu.reg(SP), 0xf000);
        cpu.step(&mut bus);
        assert!(cpu.halted());
        // Far: CALL 0x0020:0x0004; at 0x204: RETF 2
        let (mut cpu, mut bus) = machine::<false>(&[0x9a, 0x04, 0x00, 0x20, 0x00]);
        bus.load(0x204, &[0xca, 0x02, 0x00]);
        cpu.step(&mut bus);
        assert_eq!((cpu.sreg(CS), cpu.ip()), (0x20, 4));
        cpu.step(&mut bus);
        assert_eq!((cpu.sreg(CS), cpu.ip()), (0, 0x105));
        assert_eq!(cpu.reg(SP), 0xf002);
        // Indirect: CALL [BX]; JMP FAR [BX+2]
        let (mut cpu, mut bus) = machine::<false>(&[0xff, 0x17]);
        bus.set_word(0x30000, 0x0300);
        cpu.step(&mut bus);
        assert_eq!(cpu.ip(), 0x300);
        bus.load(0x300, &[0xff, 0x6f, 0x02]);
        bus.set_word(0x30002, 0x0011);
        bus.set_word(0x30004, 0x0022);
        cpu.step(&mut bus);
        assert_eq!((cpu.sreg(CS), cpu.ip()), (0x22, 0x11));
    }

    #[test]
    fn conditional_jumps_and_loops() {
        let flag_sets = [
            0u16,
            CARRY,
            ZERO,
            SIGN,
            OVERFLOW,
            PARITY,
            CARRY | ZERO,
            SIGN | OVERFLOW,
        ];
        for code in 0x70..=0x7fu8 {
            for &flags in &flag_sets {
                let cf = flags & CARRY != 0;
                let zf = flags & ZERO != 0;
                let sf = flags & SIGN != 0;
                let of = flags & OVERFLOW != 0;
                let pf = flags & PARITY != 0;
                let base = match (code >> 1) & 7 {
                    0 => of,
                    1 => cf,
                    2 => zf,
                    3 => cf || zf,
                    4 => sf,
                    5 => pf,
                    6 => sf != of,
                    _ => zf || sf != of,
                };
                let taken = base != (code & 1 != 0);
                // The 8086 runs 0x60 to 0x6F as these.
                for alias in [code, code - 0x10] {
                    let (mut cpu, mut bus) = machine::<false>(&[alias, 0x10]);
                    cpu.set_flags(flags);
                    let cycles = cpu.step(&mut bus);
                    assert_eq!(cpu.ip(), if taken { 0x112 } else { 0x102 });
                    assert_eq!(cycles, if taken { 16 } else { 4 });
                }
            }
        }
        // MOV CX,3; loop: INC AX; LOOP loop; JCXZ +1; HLT; HLT
        let (mut cpu, mut bus) =
            machine::<false>(&[0xb9, 0x03, 0x00, 0x40, 0xe2, 0xfd, 0xe3, 0x01, 0xf4, 0xf4]);
        run_to(&mut cpu, &mut bus, 0x109);
        assert_eq!(cpu.reg(AX), 3);
        // LOOPE stops at a difference, LOOPNE at an equality.
        let (mut cpu, mut bus) = machine::<false>(&[0x40, 0x3c, 0x02, 0xe1, 0xfb]);
        cpu.set_reg(CX, 10);
        cpu.set_reg(AX, 1);
        run_to(&mut cpu, &mut bus, 0x105);
        assert_eq!(cpu.reg(AX), 3);
        let (mut cpu, mut bus) = machine::<false>(&[0x40, 0x3c, 0x05, 0xe0, 0xfb]);
        cpu.set_reg(CX, 10);
        run_to(&mut cpu, &mut bus, 0x105);
        assert_eq!(cpu.reg(AX), 5);
    }

    #[test]
    fn the_8086s_undocumented_opcodes() {
        // 0xC0 as RET imm; 0xC9 as RETF; SALC; POP CS
        let (mut cpu, mut bus) = machine::<false>(&[0xc0, 0x04, 0x00]);
        bus.set_word(0xf000, 0x0200);
        cpu.step(&mut bus);
        assert_eq!((cpu.ip(), cpu.reg(SP)), (0x200, 0xf006));
        let (mut cpu, mut bus) = machine::<false>(&[0xc9]);
        bus.set_word(0xf000, 0x0010);
        bus.set_word(0xf002, 0x0040);
        cpu.step(&mut bus);
        assert_eq!((cpu.sreg(CS), cpu.ip()), (0x40, 0x10));
        let (mut cpu, mut bus) = machine::<false>(&[0xd6, 0x0f]);
        cpu.set_flags(CARRY);
        bus.set_word(0xf000, 0x0050);
        cpu.step(&mut bus);
        assert_eq!(cpu.reg(AX) & 0xff, 0xff);
        cpu.step(&mut bus);
        assert_eq!(cpu.sreg(CS), 0x50);
    }

    #[test]
    fn string_instructions() {
        // CLD; MOVSB; MOVSW; STD; LODSB; CLD; STOSW; SCASB; CMPSB
        let code = [0xfc, 0xa4, 0xa5, 0xfd, 0xac, 0xfc, 0xab, 0xae, 0xa6];
        let (mut cpu, mut bus) = machine::<false>(&code);
        bus.load(0x30000, &[0x11, 0x22, 0x33, 0x44]);
        run(&mut cpu, &mut bus, 3);
        assert_eq!(&bus.memory[0x50000..0x50003], &[0x11, 0x22, 0x33]);
        assert_eq!((cpu.reg(SI), cpu.reg(DI)), (3, 3));
        run(&mut cpu, &mut bus, 2);
        assert_eq!(cpu.reg(AX) & 0xff, 0x44);
        assert_eq!(cpu.reg(SI), 2);
        cpu.set_reg(AX, 0xbbaa);
        run(&mut cpu, &mut bus, 2);
        assert_eq!(bus.word(0x50003), 0xbbaa);
        // SCASB: AL (0xAA) against ES:[5] (0).
        cpu.step(&mut bus);
        assert_eq!(cpu.flags() & (ZERO | SIGN), SIGN);
        // CMPSB: DS:[2] (0x33) against ES:[6] (0).
        cpu.step(&mut bus);
        assert_eq!(cpu.flags() & (ZERO | CARRY), 0);
    }

    fn rep_movsb<const NEC: bool>() {
        // REP MOVSB of 1000 bytes; HLT
        let (mut cpu, mut bus) = machine::<NEC>(&[0xf3, 0xa4, 0xf4]);
        for i in 0..1000usize {
            bus.memory[0x30000 + i] = (i * 7) as u8;
        }
        cpu.set_reg(CX, 1000);
        let mut steps = 0;
        while cpu.ip() != 0x102 {
            cpu.step(&mut bus);
            steps += 1;
        }
        assert!(steps > 10, "the copy takes several steps");
        assert_eq!(cpu.reg(CX), 0);
        assert_eq!((cpu.reg(SI), cpu.reg(DI)), (1000, 1000));
        assert_eq!(bus.memory[0x50000..0x503e8], bus.memory[0x30000..0x303e8]);
    }

    #[test]
    fn repeated_strings() {
        rep_movsb::<false>();
        rep_movsb::<true>();
        // REPE CMPSB stops after the first difference.
        let (mut cpu, mut bus) = machine::<false>(&[0xf3, 0xa6]);
        bus.load(0x30000, b"chess king");
        bus.load(0x50000, b"chess kong");
        cpu.set_reg(CX, 10);
        cpu.step(&mut bus);
        assert_eq!(cpu.ip(), 0x102);
        assert_eq!(cpu.reg(CX), 2);
        assert_eq!(cpu.reg(SI), 8);
        assert_eq!(cpu.flags() & ZERO, 0);
        // REPNE SCASB finds a byte.
        let (mut cpu, mut bus) = machine::<true>(&[0xf2, 0xae]);
        bus.load(0x50000, b"abcdefgh");
        cpu.set_reg(CX, 8);
        cpu.set_reg(AX, u16::from(b'e'));
        cpu.step(&mut bus);
        assert_eq!(cpu.reg(DI), 5);
        assert_eq!(cpu.reg(CX), 3);
        assert_ne!(cpu.flags() & ZERO, 0);
        // REP with CX 0 does nothing; REP STOSW with DF set steps down.
        let (mut cpu, mut bus) = machine::<false>(&[0xf3, 0xab, 0xfd, 0xf3, 0xab]);
        cpu.set_reg(AX, 0x1234);
        cpu.set_reg(DI, 0x10);
        run(&mut cpu, &mut bus, 2);
        assert_eq!(cpu.reg(DI), 0x10);
        cpu.set_reg(CX, 3);
        cpu.step(&mut bus);
        assert_eq!(cpu.reg(DI), 0x0a);
        assert_eq!(bus.word(0x5000e), 0x1234);
        assert_eq!(bus.word(0x5000c), 0x1234);
        // A segment override on the source: REP ES: MOVSB copies ES to ES.
        let (mut cpu, mut bus) = machine::<true>(&[0xf3, 0x26, 0xa4]);
        bus.load(0x50000, b"xy");
        cpu.set_reg(CX, 2);
        cpu.set_reg(DI, 0x10);
        cpu.step(&mut bus);
        assert_eq!(&bus.memory[0x50010..0x50012], b"xy");
        // The V20's REPC and REPNC look at CF after a comparison only.
        let (mut cpu, mut bus) = machine::<true>(&[0x65, 0xa4, 0x65, 0xa6]);
        cpu.set_reg(CX, 4);
        cpu.step(&mut bus);
        assert_eq!(cpu.reg(CX), 0);
        cpu.set_reg(CX, 4);
        cpu.step(&mut bus);
        assert_eq!(cpu.reg(CX), 3);
        let (mut cpu, mut bus) = machine::<true>(&[0x64, 0xa4]);
        cpu.set_reg(CX, 4);
        cpu.step(&mut bus);
        assert_eq!(cpu.reg(CX), 0);
    }

    fn interrupt_in_rep<const NEC: bool>() {
        // STI; REP STOSB of 2000 bytes, an interrupt in the middle: its handler (IRET) runs,
        // then the fill goes on.
        let (mut cpu, mut bus) = machine::<NEC>(&[0xfb, 0xf3, 0xaa, 0xf4]);
        bus.set_vector(0x20, 0x0000, 0x0400);
        bus.load(0x400, &[0xcf]);
        bus.vectors.push_back(0x20);
        cpu.set_reg(CX, 2000);
        cpu.set_reg(AX, 0x55);
        run(&mut cpu, &mut bus, 4);
        assert!(cpu.reg(CX) < 2000 && cpu.reg(CX) > 0);
        cpu.hold_irq();
        cpu.step(&mut bus);
        assert_eq!(bus.acks, 1);
        while cpu.ip() != 0x103 {
            cpu.step(&mut bus);
        }
        assert_eq!(cpu.reg(CX), 0);
        assert!(bus.memory[0x50000..0x507d0].iter().all(|&b| b == 0x55));
    }

    #[test]
    fn interrupts_during_a_repeat() {
        interrupt_in_rep::<false>();
        interrupt_in_rep::<true>();
    }

    #[test]
    fn port_input_and_output() {
        // IN AL,0x12; OUT 0x34,AL; MOV DX,0x0f; IN AX,DX; OUT DX,AX
        let (mut cpu, mut bus) =
            machine::<false>(&[0xe4, 0x12, 0xe6, 0x34, 0xba, 0x0f, 0x00, 0xed, 0xef]);
        bus.inputs.push_back(0x77);
        run(&mut cpu, &mut bus, 2);
        assert_eq!(cpu.reg(AX) & 0xff, 0x77);
        assert_eq!(bus.outputs, [(0x34, 0x77)]);
        run(&mut cpu, &mut bus, 3);
        assert_eq!(cpu.reg(AX), u16::from_le_bytes([0x0f ^ 0x5a, 0x10 ^ 0x5a]));
        assert_eq!(
            &bus.outputs[1..],
            &[(0x0f, 0x0f ^ 0x5a), (0x10, 0x10 ^ 0x5a)]
        );
    }

    fn external_interrupts<const NEC: bool>() {
        // STI; NOP; NOP; NOP; HLT — the handler at 0x0040:0000: IRET
        let (mut cpu, mut bus) = machine::<NEC>(&[0xfb, 0x90, 0x90, 0x90, 0xf4]);
        bus.set_vector(0x08, 0x0040, 0x0000);
        bus.load(0x400, &[0xcf]);
        bus.vectors.push_back(0x08);
        cpu.hold_irq();
        cpu.step(&mut bus);
        // The 8086 runs one instruction after STI first.
        if !NEC {
            assert_eq!(bus.acks, 0);
            cpu.step(&mut bus);
            assert_eq!(cpu.ip(), 0x102);
        }
        cpu.step(&mut bus);
        assert_eq!(bus.acks, 1);
        // The handler's IRET ran in the same step.
        assert_eq!(cpu.ip(), if NEC { 0x101 } else { 0x102 });
        assert!(!cpu.irq(), "a held line drops when acknowledged");
        assert_eq!(cpu.flags() & INTERRUPT, INTERRUPT);
        // IF clear: the line waits.
        let (mut cpu, mut bus) = machine::<NEC>(&[0xfa, 0x90, 0xfb, 0x90, 0x90]);
        bus.set_vector(0xff, 0x0040, 0x0000);
        bus.load(0x400, &[0xcf]);
        cpu.set_irq(true);
        run(&mut cpu, &mut bus, 2);
        assert_eq!(bus.acks, 0);
        run(&mut cpu, &mut bus, 3);
        assert!(bus.acks > 0);
        // A level line stays up after the interrupt until the machine drops it (the 8086); the
        // V20 drops its request when it takes it.
        assert_eq!(cpu.irq(), !NEC);
        // NMI: on the edge, whatever IF.
        let (mut cpu, mut bus) = machine::<NEC>(&[0x90, 0x90]);
        bus.set_vector(2, 0x0040, 0x0000);
        bus.load(0x400, &[0xf4]);
        cpu.set_nmi(true);
        cpu.step(&mut bus);
        assert_eq!(cpu.pc(), 0x401);
        assert!(cpu.halted());
    }

    #[test]
    fn interrupts() {
        external_interrupts::<false>();
        external_interrupts::<true>();
        // HLT until an interrupt.
        let (mut cpu, mut bus) = machine::<false>(&[0xfb, 0xf4, 0x90]);
        bus.set_vector(0xff, 0x0040, 0x0000);
        bus.load(0x400, &[0xcf]);
        run(&mut cpu, &mut bus, 5);
        assert!(cpu.halted());
        cpu.hold_irq();
        cpu.step(&mut bus);
        assert!(!cpu.halted());
        assert_eq!(cpu.ip(), 0x102);
        // INT 0x21 and INTO.
        let (mut cpu, mut bus) = machine::<false>(&[0xcd, 0x21, 0xce]);
        bus.set_vector(0x21, 0x0050, 0x0006);
        bus.set_vector(4, 0x0060, 0x0000);
        cpu.set_flags(OVERFLOW | INTERRUPT | CARRY);
        cpu.step(&mut bus);
        assert_eq!((cpu.sreg(CS), cpu.ip()), (0x50, 6));
        assert_eq!(bus.word(0xeffa), 0x102);
        assert_eq!(bus.word(0xeffc), 0);
        assert_eq!(bus.word(0xeffe), 0xfa03);
        assert_eq!(cpu.flags() & INTERRUPT, 0);
        bus.load(0x506, &[0xcf]);
        cpu.step(&mut bus);
        assert_eq!(cpu.flags() & (INTERRUPT | CARRY), INTERRUPT | CARRY);
        cpu.step(&mut bus);
        assert_eq!(cpu.sreg(CS), 0x60);
    }

    #[test]
    fn the_8086_shows_its_interrupt_flag() {
        // STI; CLI; STI; PUSHF; CLI; POPF (IF set again)
        let (mut cpu, mut bus) = machine::<false>(&[0xfb, 0xfa, 0xfb, 0x9c, 0xfa, 0x9d]);
        run(&mut cpu, &mut bus, 6);
        assert_eq!(bus.iflag, [true, false, true, false, true]);
        // An interrupt clears it, IRET sets it again.
        let (mut cpu, mut bus) = machine::<false>(&[0xfb, 0x90, 0x90]);
        bus.set_vector(0xff, 0x0040, 0x0000);
        bus.load(0x400, &[0x90, 0xcf]);
        run(&mut cpu, &mut bus, 2);
        cpu.hold_irq();
        run(&mut cpu, &mut bus, 2);
        assert_eq!(bus.iflag, [true, false, true]);
        // The V20 has no such pin.
        let (mut cpu, mut bus) = machine::<true>(&[0xfb, 0xfa]);
        run(&mut cpu, &mut bus, 2);
        assert!(bus.iflag.is_empty());
    }

    #[test]
    fn flags_by_lahf_sahf_pushf_popf() {
        // SAHF; LAHF; PUSHF; POP BX; PUSH CX; POPF
        let (mut cpu, mut bus) = machine::<false>(&[0x9e, 0x9f, 0x9c, 0x5b, 0x51, 0x9d]);
        cpu.set_reg(AX, 0xd5ff);
        cpu.set_reg(CX, 0x0cd5);
        run(&mut cpu, &mut bus, 4);
        assert_eq!(cpu.reg(AX) >> 8, 0xd7);
        assert_eq!(cpu.reg(BX), 0xf0d7);
        run(&mut cpu, &mut bus, 2);
        assert_eq!(cpu.flags(), 0xfcd7);
    }

    #[test]
    fn the_8086s_cycle_counts() {
        let cases: &[(&[u8], u32)] = &[
            (&[0x90], 2),
            (&[0xb8, 0x34, 0x12], 4),
            (&[0x8a, 0x07], 8 + 5),
            (&[0x88, 0x40, 0x12], 9 + 11),
            (&[0x01, 0xd8], 3),
            (&[0x01, 0x07], 16 + 5),
            (&[0x31, 0x07], 9 + 5),
            (&[0x39, 0x07], 9 + 5),
            (&[0x3c, 0x05], 4),
            (&[0x80, 0x3f, 0x05], 10 + 5),
            (&[0x80, 0x07, 0x05], 17 + 5),
            (&[0x40], 2),
            (&[0xfe, 0x07], 15 + 5),
            (&[0x50], 15),
            (&[0x58], 12),
            (&[0xff, 0x37], 24 + 5),
            (&[0xf6, 0xe3], 70),
            (&[0xf7, 0xe3], 118),
            (&[0xd0, 0xe0], 2),
            (&[0xd1, 0x27], 15 + 5),
            (&[0xd2, 0xe0], 8 + 4 * 3),
            (&[0xeb, 0x00], 15),
            (&[0xe9, 0x00, 0x00], 15),
            (&[0xe8, 0x00, 0x00], 19),
            (&[0xc3], 20),
            (&[0xa4], 18),
            (&[0xf3, 0xa4], 2 + 3 * 18),
            (&[0x8d, 0x40, 0x04], 2 + 11),
            (&[0xcd, 0x21], 0),
            (&[0x9c], 14),
            (&[0x9d], 12),
            (&[0xf8], 2),
            (&[0xd4, 0x0a], 83),
            (&[0xd5, 0x0a], 60),
            (&[0x26, 0x8a, 0x07], 2 + 8 + 5),
            (&[0xe4, 0x00], 10),
            (&[0xee], 8),
            (&[0xc4, 0x07], 24 + 5),
            (&[0x8e, 0xd8], 2),
            (&[0x06], 14),
            (&[0x98], 2),
            (&[0x99], 5),
            (&[0xd7], 11),
        ];
        for &(code, cycles) in cases {
            let (mut cpu, mut bus) = machine::<false>(code);
            cpu.set_reg(CX, 3);
            cpu.set_reg(AX, 100);
            cpu.set_reg(BX, 0x10);
            assert_eq!(cpu.step(&mut bus), cycles, "{code:02x?}");
        }
        // LOOP taken 17, not 5; IRET 32 and POPF's 12.
        let (mut cpu, mut bus) = machine::<false>(&[0xe2, 0xfe]);
        cpu.set_reg(CX, 2);
        assert_eq!(cpu.step(&mut bus), 17);
        assert_eq!(cpu.step(&mut bus), 5);
        let (mut cpu, mut bus) = machine::<false>(&[0xcf]);
        assert_eq!(cpu.step(&mut bus), 44);
    }

    #[test]
    fn the_v20s_cycles_and_prefetch_queue() {
        // MUL BL (30; the queue empty after the jump to the code), MOV AX,imm (4, three bytes
        // fetched at 4 each: 16, then a byte queued), NOP (3), NOP (3 + 4), MUL BL (30, its
        // spare cycles fill the queue), NOP, NOP (3 each).
        let (mut cpu, mut bus) = machine::<true>(&[
            0xf6, 0xe3, 0xb8, 0x34, 0x12, 0x90, 0x90, 0xf6, 0xe3, 0x90, 0x90,
        ]);
        let cycles: Vec<u32> = (0..7).map(|_| cpu.step(&mut bus)).collect();
        assert_eq!(cycles, [30, 16, 3, 7, 30, 3, 3]);
        // A near jump empties the queue: MUL (30), JMP (15), MUL (30: its two bytes fetched
        // within its cycles).
        let (mut cpu, mut bus) = machine::<true>(&[0xf6, 0xe3, 0xe9, 0x00, 0x00, 0xf6, 0xe3]);
        let cycles: Vec<u32> = (0..3).map(|_| cpu.step(&mut bus)).collect();
        assert_eq!(cycles, [30, 15, 30]);
        // An interrupt: the PUSHF it makes (12), then the handler's NOP with an empty queue.
        let (mut cpu, mut bus) = machine::<true>(&[0x90]);
        bus.set_vector(0xff, 0x0040, 0x0000);
        bus.load(0x400, &[0x90]);
        cpu.set_flags(INTERRUPT);
        cpu.hold_irq();
        assert_eq!(cpu.step(&mut bus), 12 + 3 + 4);
    }

    #[test]
    fn the_v20s_80186_instructions() {
        // PUSHA; POPA; PUSH 0x1234; PUSH -2; IMUL AX,BX,0x10 (6B C3 10); IMUL CX,DX,0x300
        // (69 CA 00 03); ENTER 8,0 (C8 08 00 00); LEAVE (C9); BOUND AX,[BX] (62 07)
        let code = [
            0x60, 0x61, 0x68, 0x34, 0x12, 0x6a, 0xfe, 0x6b, 0xc3, 0x10, 0x69, 0xca, 0x00, 0x03,
            0xc8, 0x08, 0x00, 0x00, 0xc9, 0x62, 0x07,
        ];
        let (mut cpu, mut bus) = machine::<true>(&code);
        for (r, v) in [
            (AX, 1),
            (CX, 2),
            (DX, 3),
            (BX, 4),
            (BP, 6),
            (SI, 7),
            (DI, 8),
        ] {
            cpu.set_reg(r, v);
        }
        cpu.step(&mut bus);
        assert_eq!(cpu.reg(SP), 0xf000 - 16);
        assert_eq!(bus.word(0xf000 - 10), 0xf000);
        for r in [AX, CX, DX, BX, BP, SI, DI] {
            cpu.set_reg(r, 0);
        }
        cpu.step(&mut bus);
        assert_eq!(
            [AX, CX, DX, BX, SP, BP, SI, DI].map(|r| cpu.reg(r)),
            [1, 2, 3, 4, 0xf000, 6, 7, 8]
        );
        run(&mut cpu, &mut bus, 2);
        assert_eq!(bus.word(0xeffe), 0x1234);
        assert_eq!(bus.word(0xeffc), 0xfffe);
        cpu.step(&mut bus);
        assert_eq!(cpu.reg(AX), 0x40);
        cpu.step(&mut bus);
        assert_eq!(cpu.reg(CX), 0x900);
        let sp = cpu.reg(SP);
        cpu.step(&mut bus);
        assert_eq!(cpu.reg(BP), sp - 2);
        assert_eq!(cpu.reg(SP), sp - 2 - 8);
        cpu.step(&mut bus);
        assert_eq!((cpu.reg(SP), cpu.reg(BP)), (sp, 6));
        // BOUND: AX (0x40) outside [0x10, 0x20] traps to 5.
        bus.set_word(0x30004, 0x0010);
        bus.set_word(0x30006, 0x0020);
        bus.set_vector(5, 0x0070, 0x0000);
        cpu.step(&mut bus);
        assert_eq!(cpu.sreg(CS), 0x70);
    }

    #[test]
    fn a_nested_frame_copies_the_outer_frames_pointers_above_its_memory() {
        // ENTER 8,2 with BP at an outer frame, whose own pointer to a further one is below it.
        let (mut cpu, mut bus) = machine::<true>(&[0xc8, 0x08, 0x00, 0x02]);
        let stack = u32::from(cpu.sreg(SS)) << 4;
        let sp = cpu.reg(SP);
        cpu.set_reg(BP, 0x2000);
        bus.set_word(stack + 0x1ffe, 0x3000);
        cpu.step(&mut bus);
        let at = |bus: &TestBus, below: u16| bus.word(stack + u32::from(sp - below));
        assert_eq!([2, 4, 6].map(|n| at(&bus, n)), [0x2000, 0x3000, sp - 2]);
        assert_eq!((cpu.reg(BP), cpu.reg(SP)), (sp - 2, sp - 6 - 8));
    }

    #[test]
    fn the_v20s_bit_instructions() {
        // TEST1 AL,CL (0F 10 C0); SET1 BYTE [BX],3 (0F 1C 07 03); CLR1 AX,CL (0F 13 C0);
        // NOT1 WORD [BX],15 (0F 1F 07 0F)
        let code = [
            0x0f, 0x10, 0xc0, 0x0f, 0x1c, 0x07, 0x03, 0x0f, 0x13, 0xc0, 0x0f, 0x1f, 0x07, 0x0f,
        ];
        let (mut cpu, mut bus) = machine::<true>(&code);
        cpu.set_reg(AX, 0x8004);
        cpu.set_reg(CX, 2);
        cpu.step(&mut bus);
        assert_eq!(cpu.flags() & ZERO, 0, "bit 2 of AL is set");
        cpu.step(&mut bus);
        assert_eq!(bus.memory[0x30000], 0x08);
        cpu.set_reg(CX, 15);
        cpu.step(&mut bus);
        assert_eq!(cpu.reg(AX), 0x0004);
        cpu.step(&mut bus);
        assert_eq!(bus.word(0x30000), 0x8008);
    }

    #[test]
    fn the_v20s_decimal_strings_and_nibbles() {
        // ADD4S (0F 20) of 4 digits: 1234 + 0987 = 2221 at ES:DI; SUB4S; CMP4S
        let (mut cpu, mut bus) = machine::<true>(&[0x0f, 0x20, 0x0f, 0x22, 0x0f, 0x26]);
        bus.load(0x30000, &[0x87, 0x09]);
        bus.load(0x50000, &[0x34, 0x12]);
        cpu.set_reg(CX, 4);
        cpu.step(&mut bus);
        assert_eq!(&bus.memory[0x50000..0x50002], &[0x21, 0x22]);
        assert_eq!(cpu.flags() & (CARRY | ZERO), 0);
        cpu.step(&mut bus);
        assert_eq!(&bus.memory[0x50000..0x50002], &[0x34, 0x12]);
        cpu.step(&mut bus);
        assert_eq!(&bus.memory[0x50000..0x50002], &[0x34, 0x12]);
        assert_eq!(cpu.flags() & CARRY, 0);
        // ROL4 [BX] (0F 28 07); ROR4 BL (0F 2A C3)
        let (mut cpu, mut bus) = machine::<true>(&[0x0f, 0x28, 0x07, 0x0f, 0x2a, 0xc3]);
        bus.memory[0x30000] = 0x12;
        cpu.set_reg(AX, 0x0034);
        cpu.step(&mut bus);
        assert_eq!(bus.memory[0x30000], 0x24);
        assert_eq!(cpu.reg(AX), 0x0041);
        cpu.set_reg(BX, 0x00ab);
        cpu.step(&mut bus);
        assert_eq!(cpu.reg(BX) & 0xff, 0x1a);
        assert_eq!(cpu.reg(AX), 0x00ab);
    }

    #[test]
    fn the_v20s_bit_fields() {
        // INS CL,DL (0F 31 D1): AX's low 4 bits at bit 14 of ES:[DI] (across two words); EXT
        // CL,DL (0F 33 D1) reads them back from DS:[SI].
        let (mut cpu, mut bus) = machine::<true>(&[0x0f, 0x31, 0xd1, 0x0f, 0x33, 0xd1]);
        cpu.set_reg(AX, 0x000b);
        cpu.set_reg(CX, 14);
        cpu.set_reg(DX, 3);
        cpu.step(&mut bus);
        assert_eq!(bus.word(0x50000), 0xc000);
        assert_eq!(bus.word(0x50002), 0x0002);
        assert_eq!(cpu.reg(DI), 2);
        assert_eq!(cpu.reg(CX) & 0xff, 2);
        bus.load(0x30000, &[0x00, 0xc0, 0x02, 0x00]);
        cpu.set_reg(CX, 14);
        cpu.set_reg(AX, 0);
        cpu.step(&mut bus);
        assert_eq!(cpu.reg(AX), 0x000b);
        assert_eq!(cpu.reg(SI), 2);
    }

    #[test]
    fn brkem_is_a_fault() {
        let (mut cpu, mut bus) = machine::<true>(&[0x0f, 0xff, 0x10]);
        cpu.step(&mut bus);
        assert!(cpu.fault());
        assert_eq!(cpu.ip(), 0x100);
    }

    fn sum_of_a_table<const NEC: bool>() -> u16 {
        // MOV SI,0; MOV CX,10; XOR AX,AX; loop: ADD AL,[SI]; ADC AH,0; INC SI; LOOP loop; HLT
        let code = [
            0xbe, 0x00, 0x00, 0xb9, 0x0a, 0x00, 0x31, 0xc0, 0x02, 0x04, 0x80, 0xd4, 0x00, 0x46,
            0xe2, 0xf8, 0xf4,
        ];
        let (mut cpu, mut bus) = machine::<NEC>(&code);
        bus.load(0x30000, &[200, 150, 100, 250, 1, 2, 3, 4, 5, 6]);
        run_to(&mut cpu, &mut bus, 0x111);
        cpu.reg(AX)
    }

    #[test]
    fn program_sum_of_a_table() {
        assert_eq!(sum_of_a_table::<false>(), 721);
        assert_eq!(sum_of_a_table::<true>(), 721);
    }

    #[test]
    fn snapshots_by_clone() {
        let code = [
            0xbe, 0x00, 0x00, 0xb9, 0x0a, 0x00, 0x31, 0xc0, 0x02, 0x04, 0x80, 0xd4, 0x00, 0x46,
            0xe2, 0xf8, 0xeb, 0xee,
        ];
        let (mut cpu, mut bus) = machine::<true>(&code);
        run(&mut cpu, &mut bus, 20);
        let snapshot = cpu.clone();
        let memory = bus.memory.clone();
        run(&mut cpu, &mut bus, 500);
        let mut again = snapshot.clone();
        let mut bus2 = TestBus::new();
        bus2.memory = memory;
        run(&mut again, &mut bus2, 500);
        assert_eq!(again, cpu);
        assert_ne!(snapshot, cpu);
    }

    /// Instructions per second on this machine (`--ignored --nocapture`, in release).
    #[test]
    #[ignore = "a measure, read by hand"]
    fn measure_speed() {
        let code = [
            0xbe, 0x00, 0x00, 0xb9, 0x0a, 0x00, 0x31, 0xc0, 0x02, 0x04, 0x80, 0xd4, 0x00, 0x46,
            0xe2, 0xf8, 0xeb, 0xee,
        ];
        let (mut cpu, mut bus) = machine::<false>(&code);
        let steps = 50_000_000u64;
        let start = std::time::Instant::now();
        for _ in 0..steps {
            cpu.step(&mut bus);
        }
        let seconds = start.elapsed().as_secs_f64();
        println!(
            "8086: {:.1} M instructions/s, {:.0} MHz of clock",
            steps as f64 / seconds / 1e6,
            cpu.cycles() as f64 / seconds / 1e6
        );
    }
}
