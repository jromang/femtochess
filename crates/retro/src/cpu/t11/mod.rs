//! The DEC T-11 (DC310), the PDP-11 on a chip, as MAME models it: the CPU MAME runs for the
//! Soviet К1801ВМ1 and КМ1801ВМ2 of Svetlana's Elektronika IM-01, IM-01T and IM-05. Follows
//! MAME's `src/devices/cpu/t11/` (`t11.cpp`, `t11ops.hxx`, `t11table.hxx`; BSD-3-Clause,
//! copyright Aaron Giles).
//!
//! - [`Cpu`]: the eight registers (R0 to R5, SP, PC), the processor status word (the
//!   condition codes N, Z, V and C, the trace bit and the priority in bits 5 to 7), the four
//!   coded interrupt lines CP0 to CP3 and the WAIT state.
//! - [`Bus`]: the machine around it: 16-bit memory and I/O (the PDP-11's I/O is memory),
//!   addressed in words or bytes, the interrupt acknowledge (a vector, when the device supplies
//!   one), the bus error a device raises, and the RESET instruction's output.
//!
//! The instruction set is the T-11's, as MAME runs it: the PDP-11's basic set with all eight
//! addressing modes on every register (the PC's: immediate, absolute, relative and relative
//! deferred), and of the later additions SOB, XOR, SXT, RTT, MTPS, MFPS and MFPT. The extended
//! instructions (MUL, DIV, ASH, ASHC), MARK and the floating point ones trap as illegal (vector
//! 010), as on the chip; JMP and JSR to a register trap to vector 004. MOV, CLR, SXT, MOVB and
//! CLRB read their destination before writing it, as the T-11 does on its bus. A byte
//! immediate operand keeps its whole word as MAME's does (CMPB's carry sees its high byte).
//!
//! [`Cpu::step`] runs one instruction (or takes an interrupt, or waits) and returns its clock
//! cycles as MAME counts them: 12 for a register operand, a source and a destination cost per
//! mode (rgd 6, in 6, ind 12, de 9, ded 15, ix 15, ixd 21 for a source; 12, 21, 21, 27, 24,
//! 30, 30, 36 for a destination read and written, 3 less a mode for one only read), 12 a branch,
//! 48 a trap, 114 an interrupt.
//!
//! Interrupts: the CP lines carry a 4-bit code ([`Cpu::set_cp`], or [`Cpu::hold_cp`] for lines
//! dropped when the CPU acknowledges), its priority and vector from the T-11's table (codes 1
//! to 3: priority 4, vectors 070 to 060; 4 to 7: 5, 0134 to 0120; 8 to 11: 6, 0114 to 0100;
//! 12 to 15: 7, 0154 to 0140), taken before an instruction when the priority is above the
//! PSW's. A bus error ([`Bus::take_bus_error`]) traps to 004 after the instruction that caused
//! it.
//!
//! Left out, as no machine's program here uses them: the trace trap (the T bit is kept, never
//! taken), power fail, the HALT line and the T-11's mode register beyond the start address
//! (the machine gives it to [`Cpu::new`]).

use super::Halt;

mod exec;

/// The PSW's carry bit.
pub const C: u8 = 0x01;
/// The PSW's overflow bit.
pub const V: u8 = 0x02;
/// The PSW's zero bit.
pub const Z: u8 = 0x04;
/// The PSW's negative bit.
pub const N: u8 = 0x08;
/// The PSW's trace bit.
pub const T: u8 = 0x10;

/// The stack pointer and the program counter's places among the registers.
pub const SP: usize = 6;
pub const PC: usize = 7;

/// Trap vectors.
const TIMEOUT: u16 = 0o004;
const ILLEGAL: u16 = 0o010;
const BPT: u16 = 0o014;
const IOT: u16 = 0o020;
const EMT: u16 = 0o030;
const TRAP: u16 = 0o034;

/// The cycles of a trap and of an interrupt.
const TRAP_CYCLES: u32 = 48;
const INTERRUPT_CYCLES: u32 = 114;

/// The cycles of an operand by its mode (rg, rgd, in, ind, de, ded, ix, ixd): a source, a
/// destination read and written, a destination only read.
const SOURCE: [u32; 8] = [0, 6, 6, 12, 9, 15, 15, 21];
const MODIFY: [u32; 8] = [12, 21, 21, 27, 24, 30, 30, 36];
const READ: [u32; 8] = [12, 18, 18, 24, 21, 27, 27, 33];
const JUMP: [u32; 8] = [0, 15, 18, 18, 18, 21, 21, 27];
const MTPS: [u32; 8] = [24, 30, 30, 36, 33, 39, 39, 45];

/// The priority (in the PSW's bits 5 to 7) and the vector of each code on the CP lines.
const IRQ_TABLE: [(u8, u16); 16] = [
    (0, 0),
    (4 << 5, 0o070),
    (4 << 5, 0o064),
    (4 << 5, 0o060),
    (5 << 5, 0o134),
    (5 << 5, 0o130),
    (5 << 5, 0o124),
    (5 << 5, 0o120),
    (6 << 5, 0o114),
    (6 << 5, 0o110),
    (6 << 5, 0o104),
    (6 << 5, 0o100),
    (7 << 5, 0o154),
    (7 << 5, 0o150),
    (7 << 5, 0o144),
    (7 << 5, 0o140),
];

/// What the CPU sees of its machine. The calls are monomorphised: a machine's bus is a plain
/// struct, its devices fields of it.
pub trait Bus {
    /// Reads the word at an even address.
    fn read_word(&mut self, address: u16) -> u16;

    /// Writes the word at an even address.
    fn write_word(&mut self, address: u16, value: u16);

    /// Reads a byte: the low byte of the word at an even address, the high one at an odd
    /// address, by default.
    #[inline(always)]
    fn read_byte(&mut self, address: u16) -> u8 {
        let word = self.read_word(address & !1);
        if address & 1 != 0 {
            (word >> 8) as u8
        } else {
            word as u8
        }
    }

    /// Writes a byte.
    fn write_byte(&mut self, address: u16, value: u8);

    /// Reads an instruction word: memory by default.
    #[inline(always)]
    fn fetch(&mut self, address: u16) -> u16 {
        self.read_word(address)
    }

    /// A bus error happened since the last call (an access no device answered): the CPU traps
    /// to vector 004 after the instruction.
    #[inline(always)]
    fn take_bus_error(&mut self) -> bool {
        false
    }

    /// The interrupt acknowledge for code `code` of the CP lines: the vector, if the device
    /// supplies one (MAME's VEC line); otherwise the T-11's own for the code.
    fn interrupt_ack(&mut self, _code: u8) -> Option<u16> {
        None
    }

    /// The RESET instruction pulses the reset line.
    fn reset_devices(&mut self) {}
}

/// A T-11: its registers and interrupt state. A clone is a snapshot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cpu {
    regs: [u16; 8],
    psw: u8,
    /// Where the program starts (the mode register's choice): HALT goes there plus 4.
    start: u16,
    /// The code on the CP lines.
    cp: u8,
    /// The CP lines drop when the CPU acknowledges.
    cp_hold: bool,
    bus_error: bool,
    waiting: bool,
    clocks: u32,
    cycles: u64,
}

impl Cpu {
    /// The CPU after a reset, starting its program at `start` (0xC000, 0x8000, 0x4000, 0x2000,
    /// 0x1000, 0, 0xF600 or 0xF400 by the mode register): SP 0376, PSW 0340 (priority 7).
    pub fn new(start: u16) -> Cpu {
        let mut regs = [0; 8];
        regs[SP] = 0o376;
        regs[PC] = start;
        Cpu {
            regs,
            psw: 0o340,
            start,
            cp: 0,
            cp_hold: false,
            bus_error: false,
            waiting: false,
            clocks: 0,
            cycles: 0,
        }
    }

    /// Sets the CP lines' code (0 to 15; 0 for none).
    pub fn set_cp(&mut self, code: u8) {
        self.cp = code & 15;
        self.cp_hold = false;
    }

    /// Sets the CP lines' code until the CPU acknowledges the interrupt (as a machine whose
    /// acknowledge callback clears the lines).
    pub fn hold_cp(&mut self, code: u8) {
        self.cp = code & 15;
        self.cp_hold = true;
    }

    /// The code on the CP lines.
    pub fn cp(&self) -> u8 {
        self.cp
    }

    /// Clock cycles run since power-on.
    pub fn cycles(&self) -> u64 {
        self.cycles
    }

    /// The CPU waits (WAIT) for an interrupt.
    pub fn waiting(&self) -> bool {
        self.waiting
    }

    /// A register (0 to 7: R0 to R5, SP, PC).
    pub fn reg(&self, r: usize) -> u16 {
        self.regs[r & 7]
    }

    /// Sets a register.
    pub fn set_reg(&mut self, r: usize, value: u16) {
        self.regs[r & 7] = value;
    }

    /// The processor status word.
    pub fn psw(&self) -> u8 {
        self.psw
    }

    /// Sets the processor status word.
    pub fn set_psw(&mut self, psw: u8) {
        self.psw = psw;
    }

    /// Runs one instruction (or takes an interrupt, or waits) and returns the clock cycles it
    /// took.
    pub fn step<B: Bus>(&mut self, bus: &mut B) -> u32 {
        self.clocks = 0;
        if self.bus_error {
            self.bus_error = false;
            self.take_interrupt(bus, TIMEOUT);
        } else if self.cp != 0 {
            let (priority, vector) = IRQ_TABLE[usize::from(self.cp)];
            if priority > self.psw & 0o340 {
                let code = self.cp;
                if self.cp_hold {
                    self.cp = 0;
                    self.cp_hold = false;
                }
                let vector = bus.interrupt_ack(code).map_or(vector, |v| v & !3);
                self.take_interrupt(bus, vector);
            }
        }
        if self.waiting {
            self.cycles += 4;
            return 4;
        }
        if self.clocks == 0 {
            let op = self.fetch(bus);
            self.execute(bus, op);
            if bus.take_bus_error() {
                self.bus_error = true;
            }
        }
        self.cycles += u64::from(self.clocks);
        self.clocks
    }

    // ---- Memory ----

    #[inline(always)]
    fn fetch<B: Bus>(&mut self, bus: &mut B) -> u16 {
        let pc = self.regs[PC];
        self.regs[PC] = pc.wrapping_add(2);
        bus.fetch(pc & !1)
    }

    #[inline(always)]
    fn read_word<B: Bus>(bus: &mut B, address: u16) -> u16 {
        bus.read_word(address & !1)
    }

    #[inline(always)]
    fn write_word<B: Bus>(bus: &mut B, address: u16, value: u16) {
        bus.write_word(address & !1, value);
    }

    #[inline(always)]
    fn push<B: Bus>(&mut self, bus: &mut B, value: u16) {
        self.regs[SP] = self.regs[SP].wrapping_sub(2);
        Self::write_word(bus, self.regs[SP], value);
    }

    #[inline(always)]
    fn pop<B: Bus>(&mut self, bus: &mut B) -> u16 {
        let value = Self::read_word(bus, self.regs[SP]);
        self.regs[SP] = self.regs[SP].wrapping_add(2);
        value
    }

    /// The address of a memory operand: `mode` 1 to 7 on register `r`, a byte operand stepping
    /// R0 to R5 by one in modes 2 and 4.
    #[inline(always)]
    fn address<B: Bus>(&mut self, bus: &mut B, mode: u16, r: usize, byte: bool) -> u16 {
        let step = if byte && r < 6 { 1 } else { 2 };
        match mode {
            1 => self.regs[r],
            2 => {
                let a = self.regs[r];
                self.regs[r] = a.wrapping_add(step);
                a
            }
            3 => {
                let a = self.regs[r];
                self.regs[r] = a.wrapping_add(2);
                Self::read_word(bus, a)
            }
            4 => {
                self.regs[r] = self.regs[r].wrapping_sub(step);
                self.regs[r]
            }
            5 => {
                self.regs[r] = self.regs[r].wrapping_sub(2);
                Self::read_word(bus, self.regs[r])
            }
            6 => {
                let index = self.fetch(bus);
                index.wrapping_add(self.regs[r])
            }
            _ => {
                let index = self.fetch(bus);
                Self::read_word(bus, index.wrapping_add(self.regs[r]))
            }
        }
    }

    /// A source operand (bits 6 to 11 of `op`), a word: `(value, mode)`. `#n` (mode 2 on the
    /// PC) is the word after the instruction.
    #[inline(always)]
    fn source_word<B: Bus>(&mut self, bus: &mut B, op: u16) -> (u16, usize) {
        let mode = (op >> 9) & 7;
        let r = usize::from((op >> 6) & 7);
        let value = match mode {
            0 => self.regs[r],
            2 if r == PC => self.fetch(bus),
            _ => {
                let a = self.address(bus, mode, r, false);
                Self::read_word(bus, a)
            }
        };
        (value, usize::from(mode))
    }

    /// A source operand, a byte (an immediate keeps its whole word, as MAME's does).
    #[inline(always)]
    fn source_byte<B: Bus>(&mut self, bus: &mut B, op: u16) -> (u16, usize) {
        let mode = (op >> 9) & 7;
        let r = usize::from((op >> 6) & 7);
        let value = match mode {
            0 => self.regs[r] & 0xff,
            2 if r == PC => self.fetch(bus),
            _ => {
                let a = self.address(bus, mode, r, true);
                u16::from(bus.read_byte(a))
            }
        };
        (value, usize::from(mode))
    }

    /// The destination operand (bits 0 to 5 of `op`), a word: its value and where it is
    /// (`None` for a register).
    #[inline(always)]
    fn dest_word<B: Bus>(&mut self, bus: &mut B, op: u16) -> (u16, Option<u16>) {
        let mode = (op >> 3) & 7;
        let r = usize::from(op & 7);
        if mode == 0 {
            (self.regs[r], None)
        } else {
            let a = self.address(bus, mode, r, false);
            (Self::read_word(bus, a), Some(a))
        }
    }

    /// The destination operand, a byte.
    #[inline(always)]
    fn dest_byte<B: Bus>(&mut self, bus: &mut B, op: u16) -> (u16, Option<u16>) {
        let mode = (op >> 3) & 7;
        let r = usize::from(op & 7);
        if mode == 0 {
            (self.regs[r] & 0xff, None)
        } else {
            let a = self.address(bus, mode, r, true);
            (u16::from(bus.read_byte(a)), Some(a))
        }
    }

    /// Writes a word result back where `dest_word` read it.
    #[inline(always)]
    fn put_word<B: Bus>(&mut self, bus: &mut B, op: u16, at: Option<u16>, value: u16) {
        match at {
            None => self.regs[usize::from(op & 7)] = value,
            Some(a) => Self::write_word(bus, a, value),
        }
    }

    /// Writes a byte result back where `dest_byte` read it (a register's low byte).
    #[inline(always)]
    fn put_byte<B: Bus>(&mut self, bus: &mut B, op: u16, at: Option<u16>, value: u16) {
        match at {
            None => {
                let r = usize::from(op & 7);
                self.regs[r] = (self.regs[r] & 0xff00) | (value & 0xff);
            }
            Some(a) => bus.write_byte(a, value as u8),
        }
    }

    /// Writes a word to the destination without using its value (MOV, CLR, SXT): the T-11
    /// reads it first.
    #[inline(always)]
    fn store_word<B: Bus>(&mut self, bus: &mut B, op: u16, value: u16) {
        let mode = (op >> 3) & 7;
        let r = usize::from(op & 7);
        if mode == 0 {
            self.regs[r] = value;
        } else {
            let a = self.address(bus, mode, r, false);
            Self::read_word(bus, a);
            Self::write_word(bus, a, value);
        }
    }

    /// Writes a byte to the destination without using its value (MOVB, CLRB): the T-11 reads
    /// it first; MOVB to a register sign-extends (`extend`), CLRB clears the low byte.
    #[inline(always)]
    fn store_byte<B: Bus>(&mut self, bus: &mut B, op: u16, value: u8, extend: bool, read: bool) {
        let mode = (op >> 3) & 7;
        let r = usize::from(op & 7);
        if mode == 0 {
            if extend {
                self.regs[r] = value as i8 as u16;
            } else {
                self.regs[r] = (self.regs[r] & 0xff00) | u16::from(value);
            }
        } else {
            let a = self.address(bus, mode, r, true);
            if read {
                bus.read_byte(a);
            }
            bus.write_byte(a, value);
        }
    }

    // ---- Flags ----

    #[inline(always)]
    fn c(&self) -> u32 {
        u32::from(self.psw & C)
    }

    /// N, Z, V and C of a word result (`result` with its carry in bit 16) from `source` and
    /// `dest`, as MAME's `SETW_NZVC`.
    #[inline(always)]
    fn set_nzvc_w(&mut self, source: u32, dest: u32, result: u32) {
        let mut psw = self.psw & !(N | Z | V | C);
        psw |= ((result >> 12) & 8) as u8;
        psw |= u8::from(result & 0xffff == 0) << 2;
        psw |= (((source ^ dest ^ result ^ (result >> 1)) >> 14) & 2) as u8;
        psw |= ((result >> 16) & 1) as u8;
        self.psw = psw;
    }

    /// The same for a byte result (its carry in bit 8).
    #[inline(always)]
    fn set_nzvc_b(&mut self, source: u32, dest: u32, result: u32) {
        let mut psw = self.psw & !(N | Z | V | C);
        psw |= ((result >> 4) & 8) as u8;
        psw |= u8::from(result & 0xff == 0) << 2;
        psw |= (((source ^ dest ^ result ^ (result >> 1)) >> 6) & 2) as u8;
        psw |= ((result >> 8) & 1) as u8;
        self.psw = psw;
    }

    /// N and Z of a word result, V cleared (C kept).
    #[inline(always)]
    fn set_nz_w(&mut self, result: u32) {
        let mut psw = self.psw & !(N | Z | V);
        psw |= ((result >> 12) & 8) as u8;
        psw |= u8::from(result & 0xffff == 0) << 2;
        self.psw = psw;
    }

    /// N and Z of a byte result, V cleared (C kept).
    #[inline(always)]
    fn set_nz_b(&mut self, result: u32) {
        let mut psw = self.psw & !(N | Z | V);
        psw |= ((result >> 4) & 8) as u8;
        psw |= u8::from(result & 0xff == 0) << 2;
        self.psw = psw;
    }

    /// V as N xor C, after a shift or rotation.
    #[inline(always)]
    fn set_v_from_nc(&mut self) {
        self.psw |= ((self.psw << 1) ^ (self.psw >> 2)) & V;
    }

    // ---- Traps and interrupts ----

impl<B: Bus> super::Cpu<B> for Cpu {
    #[inline(always)]
    fn step(&mut self, bus: &mut B) -> Result<u32, Halt> {
        Ok(Cpu::step(self, bus))
    }
}

    fn trap_to<B: Bus>(&mut self, bus: &mut B, vector: u16) {
        let psw = u16::from(self.psw);
        self.push(bus, psw);
        let pc = self.regs[PC];
        self.push(bus, pc);
        self.regs[PC] = Self::read_word(bus, vector);
        self.psw = Self::read_word(bus, vector + 2) as u8;
    }

    fn take_interrupt<B: Bus>(&mut self, bus: &mut B, vector: u16) {
        let new_pc = Self::read_word(bus, vector);
        let new_psw = Self::read_word(bus, vector + 2) as u8;
        let psw = u16::from(self.psw);
        self.push(bus, psw);
        let pc = self.regs[PC];
        self.push(bus, pc);
        self.regs[PC] = new_pc;
        self.psw = new_psw;
        self.clocks += INTERRUPT_CYCLES;
        self.waiting = false;
    }

    fn illegal<B: Bus>(&mut self, bus: &mut B, vector: u16) {
        self.clocks += TRAP_CYCLES;
        self.trap_to(bus, vector);
    }

    #[inline(always)]
    fn branch(&mut self, op: u16, condition: bool) {
        self.clocks += 12;
        if condition {
            let offset = (i16::from(op as u8 as i8) as u16).wrapping_mul(2);
            self.regs[PC] = self.regs[PC].wrapping_add(offset);
        }
    }
}

#[cfg(test)]
mod tests;
