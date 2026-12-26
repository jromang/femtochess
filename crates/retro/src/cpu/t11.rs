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

    // ---- Execution ----

    fn execute<B: Bus>(&mut self, bus: &mut B, op: u16) {
        let dmode = usize::from((op >> 3) & 7);
        match op >> 12 {
            0o00 => self.group0(bus, op),
            0o01 => {
                // MOV
                let (source, smode) = self.source_word(bus, op);
                self.clocks += SOURCE[smode] + MODIFY[dmode];
                self.set_nz_w(u32::from(source));
                self.store_word(bus, op, source);
            }
            0o02 | 0o03 => {
                // CMP, BIT
                let (source, smode) = self.source_word(bus, op);
                let (dest, _) = self.dest_word(bus, op);
                self.clocks += SOURCE[smode] + READ[dmode];
                let (s, d) = (u32::from(source), u32::from(dest));
                if op >> 12 == 0o02 {
                    self.set_nzvc_w(s, d, s.wrapping_sub(d));
                } else {
                    self.set_nz_w(s & d);
                }
            }
            0o04 | 0o05 | 0o06 | 0o16 => {
                // BIC, BIS, ADD, SUB
                let (source, smode) = self.source_word(bus, op);
                let (dest, at) = self.dest_word(bus, op);
                self.clocks += SOURCE[smode] + MODIFY[dmode];
                let (s, d) = (u32::from(source), u32::from(dest));
                let result = match op >> 12 {
                    0o04 => {
                        let r = d & !s;
                        self.set_nz_w(r);
                        r
                    }
                    0o05 => {
                        let r = d | s;
                        self.set_nz_w(r);
                        r
                    }
                    0o06 => {
                        let r = d + s;
                        self.set_nzvc_w(s, d, r);
                        r
                    }
                    _ => {
                        let r = d.wrapping_sub(s);
                        self.set_nzvc_w(s, d, r);
                        r
                    }
                };
                self.put_word(bus, op, at, result as u16);
            }
            0o07 => self.group7(bus, op),
            0o10 => self.group10(bus, op),
            0o11 => {
                // MOVB
                let (source, smode) = self.source_byte(bus, op);
                self.clocks += SOURCE[smode] + MODIFY[dmode];
                self.set_nz_b(u32::from(source));
                self.store_byte(bus, op, source as u8, true, true);
            }
            0o12 | 0o13 => {
                // CMPB, BITB
                let (source, smode) = self.source_byte(bus, op);
                let (dest, _) = self.dest_byte(bus, op);
                self.clocks += SOURCE[smode] + READ[dmode];
                let (s, d) = (u32::from(source), u32::from(dest));
                if op >> 12 == 0o12 {
                    self.set_nzvc_b(s, d, s.wrapping_sub(d));
                } else {
                    self.set_nz_b(s & d);
                }
            }
            0o14 | 0o15 => {
                // BICB, BISB
                let (source, smode) = self.source_byte(bus, op);
                let (dest, at) = self.dest_byte(bus, op);
                self.clocks += SOURCE[smode] + MODIFY[dmode];
                let (s, d) = (u32::from(source), u32::from(dest));
                let result = if op >> 12 == 0o14 { d & !s } else { d | s };
                self.set_nz_b(result);
                self.put_byte(bus, op, at, result as u16);
            }
            _ => self.illegal(bus, ILLEGAL),
        }
    }

    /// 000000 to 007777: the operate instructions, JMP, RTS, the condition codes, SWAB, the
    /// branches, JSR, the single-operand word instructions, MARK, SXT.
    #[expect(clippy::too_many_lines, reason = "one arm for each group of opcodes")]
    fn group0<B: Bus>(&mut self, bus: &mut B, op: u16) {
        let dmode = usize::from((op >> 3) & 7);
        match op >> 6 {
            0o000 => match op {
                0o000000 => {
                    // HALT
                    self.clocks += TRAP_CYCLES;
                    let psw = u16::from(self.psw);
                    self.push(bus, psw);
                    let pc = self.regs[PC];
                    self.push(bus, pc);
                    self.regs[PC] = self.start.wrapping_add(4);
                    self.psw = 0o340;
                }
                0o000001 => self.waiting = true,
                0o000002 => {
                    // RTI
                    self.clocks += 24;
                    self.regs[PC] = self.pop(bus);
                    self.psw = self.pop(bus) as u8;
                }
                0o000003 => self.illegal(bus, BPT),
                0o000004 => self.illegal(bus, IOT),
                0o000005 => {
                    bus.reset_devices();
                    self.clocks += 110;
                }
                0o000006 => {
                    // RTT
                    self.clocks += 33;
                    self.regs[PC] = self.pop(bus);
                    self.psw = self.pop(bus) as u8;
                }
                0o000007 => {
                    // MFPT: the T-11's processor type
                    self.regs[0] = (self.regs[0] & 0xff00) | 4;
                }
                _ => self.illegal(bus, ILLEGAL),
            },
            0o001 => {
                // JMP
                if dmode == 0 {
                    self.illegal(bus, TIMEOUT);
                } else {
                    self.clocks += JUMP[dmode];
                    let a = self.address(bus, (op >> 3) & 7, usize::from(op & 7), false);
                    self.regs[PC] = a;
                }
            }
            0o002 => match (op >> 3) & 7 {
                0 => {
                    // RTS
                    self.clocks += 21;
                    let r = usize::from(op & 7);
                    self.regs[PC] = self.regs[r];
                    self.regs[r] = self.pop(bus);
                }
                4 | 5 => {
                    // CCC
                    self.clocks += 18;
                    self.psw &= !(op as u8 & 15);
                }
                6 | 7 => {
                    // SCC
                    self.clocks += 18;
                    self.psw |= op as u8 & 15;
                }
                _ => self.illegal(bus, ILLEGAL),
            },
            0o003 => {
                // SWAB
                let (dest, at) = self.dest_word(bus, op);
                self.clocks += MODIFY[dmode];
                let result = dest.rotate_left(8);
                self.psw &= !(N | Z | V | C);
                self.set_nz_b(u32::from(result));
                self.put_word(bus, op, at, result);
            }
            0o004..=0o007 => self.branch(op, true),
            0o010..=0o013 => self.branch(op, self.psw & Z == 0),
            0o014..=0o017 => self.branch(op, self.psw & Z != 0),
            0o020..=0o023 => self.branch(op, !self.n_xor_v()),
            0o024..=0o027 => self.branch(op, self.n_xor_v()),
            0o030..=0o033 => self.branch(op, self.psw & Z == 0 && !self.n_xor_v()),
            0o034..=0o037 => self.branch(op, self.psw & Z != 0 || self.n_xor_v()),
            0o040..=0o047 => {
                // JSR
                if dmode == 0 {
                    self.illegal(bus, TIMEOUT);
                } else {
                    self.clocks += JUMP[dmode] + 12;
                    let a = self.address(bus, (op >> 3) & 7, usize::from(op & 7), false);
                    let r = usize::from((op >> 6) & 7);
                    let value = self.regs[r];
                    self.push(bus, value);
                    self.regs[r] = self.regs[PC];
                    self.regs[PC] = a;
                }
            }
            0o050..=0o063 => self.single_word(bus, op),
            0o067 => {
                // SXT
                self.clocks += MODIFY[dmode];
                self.psw &= !(Z | V);
                let result = if self.psw & N != 0 {
                    0xffff
                } else {
                    self.psw |= Z;
                    0
                };
                self.store_word(bus, op, result);
            }
            // MARK, and 0065 to 0066, 0070 to 0077: not the T-11's.
            _ => self.illegal(bus, ILLEGAL),
        }
    }

    #[inline(always)]
    fn n_xor_v(&self) -> bool {
        ((self.psw >> 2) ^ self.psw) & V != 0
    }

    /// CLR, COM, INC, DEC, NEG, ADC, SBC, TST, ROR, ROL, ASR, ASL on a word.
    fn single_word<B: Bus>(&mut self, bus: &mut B, op: u16) {
        let dmode = usize::from((op >> 3) & 7);
        let operation = (op >> 6) & 0o77;
        if operation == 0o50 {
            // CLR
            self.clocks += MODIFY[dmode];
            self.psw = (self.psw & !(N | V | C)) | Z;
            self.store_word(bus, op, 0);
            return;
        }
        let (dest, at) = self.dest_word(bus, op);
        let d = u32::from(dest);
        let result = match operation {
            0o51 => {
                let r = !d & 0xffff;
                self.set_nz_w(r);
                self.psw |= C;
                r
            }
            0o52 => {
                let r = d + 1;
                self.set_nz_w(r);
                if dest == 0x7fff {
                    self.psw |= V;
                }
                r
            }
            0o53 => {
                let r = d.wrapping_sub(1);
                self.set_nz_w(r);
                if dest == 0x8000 {
                    self.psw |= V;
                }
                r
            }
            0o54 => {
                let r = 0u32.wrapping_sub(d);
                self.psw &= !C;
                self.set_nz_w(r);
                if dest == 0x8000 {
                    self.psw |= V;
                }
                if r & 0xffff != 0 {
                    self.psw |= C;
                }
                r
            }
            0o55 | 0o56 => {
                let s = self.c();
                let r = if operation == 0o55 {
                    d + s
                } else {
                    d.wrapping_sub(s)
                };
                self.set_nzvc_w(s, d, r);
                r
            }
            0o57 => {
                self.clocks += READ[dmode];
                self.psw &= !C;
                self.set_nz_w(d);
                return;
            }
            0o60 => {
                let r = (d >> 1) | (self.c() << 15);
                self.shifted_w(r, d & 1)
            }
            0o61 => {
                let r = (d << 1) | self.c();
                self.shifted_w(r, (d >> 15) & 1)
            }
            0o62 => {
                let r = (d >> 1) | (d & 0x8000);
                self.shifted_w(r, d & 1)
            }
            _ => {
                let r = d << 1;
                self.shifted_w(r, (d >> 15) & 1)
            }
        };
        self.clocks += MODIFY[dmode];
        self.put_word(bus, op, at, result as u16);
    }

    /// The flags of a shift or rotation: N and Z of the result, C the bit shifted out, V as N
    /// xor C.
    #[inline(always)]
    fn shifted_w(&mut self, result: u32, carry: u32) -> u32 {
        self.psw &= !C;
        self.set_nz_w(result);
        self.psw |= carry as u8;
        self.set_v_from_nc();
        result
    }

    #[inline(always)]
    fn shifted_b(&mut self, result: u32, carry: u32) -> u32 {
        self.psw &= !C;
        self.set_nz_b(result);
        self.psw |= carry as u8;
        self.set_v_from_nc();
        result
    }

    /// 070000 to 077777: XOR and SOB (MUL, DIV, ASH, ASHC are not the T-11's).
    fn group7<B: Bus>(&mut self, bus: &mut B, op: u16) {
        match (op >> 9) & 7 {
            4 => {
                // XOR
                let dmode = usize::from((op >> 3) & 7);
                let source = u32::from(self.regs[usize::from((op >> 6) & 7)]);
                let (dest, at) = self.dest_word(bus, op);
                self.clocks += MODIFY[dmode];
                let result = u32::from(dest) ^ source;
                self.set_nz_w(result);
                self.put_word(bus, op, at, result as u16);
            }
            7 => {
                // SOB
                self.clocks += 18;
                let r = usize::from((op >> 6) & 7);
                self.regs[r] = self.regs[r].wrapping_sub(1);
                if self.regs[r] != 0 {
                    self.regs[PC] = self.regs[PC].wrapping_sub(2 * (op & 0o77));
                }
            }
            _ => self.illegal(bus, ILLEGAL),
        }
    }

    /// 100000 to 107777: the other branches, EMT, TRAP, the single-operand byte instructions,
    /// MTPS, MFPS.
    fn group10<B: Bus>(&mut self, bus: &mut B, op: u16) {
        let dmode = usize::from((op >> 3) & 7);
        match (op >> 6) & 0o77 {
            0o00..=0o03 => self.branch(op, self.psw & N == 0),
            0o04..=0o07 => self.branch(op, self.psw & N != 0),
            0o10..=0o13 => self.branch(op, self.psw & (C | Z) == 0),
            0o14..=0o17 => self.branch(op, self.psw & (C | Z) != 0),
            0o20..=0o23 => self.branch(op, self.psw & V == 0),
            0o24..=0o27 => self.branch(op, self.psw & V != 0),
            0o30..=0o33 => self.branch(op, self.psw & C == 0),
            0o34..=0o37 => self.branch(op, self.psw & C != 0),
            0o40..=0o43 => self.illegal(bus, EMT),
            0o44..=0o47 => self.illegal(bus, TRAP),
            0o50 => {
                // CLRB
                self.clocks += MODIFY[dmode];
                self.psw = (self.psw & !(N | V | C)) | Z;
                self.store_byte(bus, op, 0, false, true);
            }
            0o51..=0o63 => self.single_byte(bus, op),
            0o64 => {
                // MTPS
                let (dest, _) = self.dest_byte(bus, op);
                self.clocks += MTPS[dmode];
                self.psw = (self.psw & !0xef) | (dest as u8 & 0xef);
            }
            0o67 => {
                // MFPS
                self.clocks += MODIFY[dmode];
                let psw = self.psw;
                self.set_nz_b(u32::from(psw));
                if dmode == 0 {
                    self.regs[usize::from(op & 7)] = psw as i8 as u16;
                } else {
                    self.store_byte(bus, op, psw, false, false);
                }
            }
            _ => self.illegal(bus, ILLEGAL),
        }
    }

    /// COMB, INCB, DECB, NEGB, ADCB, SBCB, TSTB, RORB, ROLB, ASRB, ASLB.
    fn single_byte<B: Bus>(&mut self, bus: &mut B, op: u16) {
        let dmode = usize::from((op >> 3) & 7);
        let operation = (op >> 6) & 0o77;
        let (dest, at) = self.dest_byte(bus, op);
        let d = u32::from(dest);
        let result = match operation {
            0o51 => {
                let r = !d & 0xff;
                self.set_nz_b(r);
                self.psw |= C;
                r
            }
            0o52 => {
                let r = d + 1;
                self.set_nz_b(r);
                if dest == 0x7f {
                    self.psw |= V;
                }
                r
            }
            0o53 => {
                let r = d.wrapping_sub(1);
                self.set_nz_b(r);
                if dest == 0x80 {
                    self.psw |= V;
                }
                r
            }
            0o54 => {
                let r = 0u32.wrapping_sub(d);
                self.psw &= !C;
                self.set_nz_b(r);
                if dest == 0x80 {
                    self.psw |= V;
                }
                if r != 0 {
                    self.psw |= C;
                }
                r
            }
            0o55 | 0o56 => {
                let s = self.c();
                let r = if operation == 0o55 {
                    d + s
                } else {
                    d.wrapping_sub(s)
                };
                self.set_nzvc_b(s, d, r);
                r
            }
            0o57 => {
                self.clocks += READ[dmode];
                self.psw &= !C;
                self.set_nz_b(d);
                return;
            }
            0o60 => {
                let r = (d >> 1) | (self.c() << 7);
                self.shifted_b(r, d & 1)
            }
            0o61 => {
                let r = (d << 1) | self.c();
                self.shifted_b(r, (d >> 7) & 1)
            }
            0o62 => {
                let r = (d >> 1) | (d & 0x80);
                self.shifted_b(r, d & 1)
            }
            _ => {
                let r = d << 1;
                self.shifted_b(r, (d >> 7) & 1)
            }
        };
        self.clocks += MODIFY[dmode];
        self.put_byte(bus, op, at, result as u16);
    }
}

#[cfg(test)]
mod tests {
    mod conformance;

    use super::*;

    /// 64 KB of RAM; a write to 0xFFF0 raises a bus error; logs of the acknowledges and RESETs.
    struct TestBus {
        memory: Vec<u8>,
        bus_error: bool,
        vector: Option<u16>,
        acks: Vec<u8>,
        resets: usize,
    }

    impl TestBus {
        fn new() -> TestBus {
            TestBus {
                memory: vec![0; 0x10000],
                bus_error: false,
                vector: None,
                acks: Vec::new(),
                resets: 0,
            }
        }

        fn load(&mut self, at: u16, words: &[u16]) {
            for (i, &w) in words.iter().enumerate() {
                self.set_word(at.wrapping_add(2 * i as u16), w);
            }
        }

        fn word(&self, at: u16) -> u16 {
            u16::from_le_bytes([
                self.memory[usize::from(at)],
                self.memory[usize::from(at) + 1],
            ])
        }

        fn set_word(&mut self, at: u16, value: u16) {
            let [low, high] = value.to_le_bytes();
            self.memory[usize::from(at)] = low;
            self.memory[usize::from(at) + 1] = high;
        }
    }

    impl Bus for TestBus {
        fn read_word(&mut self, address: u16) -> u16 {
            self.word(address)
        }

        fn write_word(&mut self, address: u16, value: u16) {
            if address == 0xfff0 {
                self.bus_error = true;
            }
            self.set_word(address, value);
        }

        fn write_byte(&mut self, address: u16, value: u8) {
            self.memory[usize::from(address)] = value;
        }

        fn take_bus_error(&mut self) -> bool {
            std::mem::take(&mut self.bus_error)
        }

        fn interrupt_ack(&mut self, code: u8) -> Option<u16> {
            self.acks.push(code);
            self.vector
        }

        fn reset_devices(&mut self) {
            self.resets += 1;
        }
    }

    /// Code at 0o1000, the stack at 0o776, the PSW at priority 0.
    fn machine(code: &[u16]) -> (Cpu, TestBus) {
        let mut bus = TestBus::new();
        bus.load(0o1000, code);
        let mut cpu = Cpu::new(0o1000);
        cpu.set_reg(SP, 0o776);
        cpu.set_psw(0);
        (cpu, bus)
    }

    fn run(cpu: &mut Cpu, bus: &mut TestBus, steps: usize) -> u64 {
        (0..steps).map(|_| u64::from(cpu.step(bus))).sum()
    }

    /// N, Z, V, C of a word result by the book.
    fn nz(result: u32, bits: u32) -> u8 {
        let mask = (1u32 << bits) - 1;
        let mut f = 0;
        if result & (1 << (bits - 1)) != 0 {
            f |= N;
        }
        if result & mask == 0 {
            f |= Z;
        }
        f
    }

    /// ADD, SUB, CMP, BIT, BIC, BIS of `s` and `d` (`bits` wide) by the book: the result
    /// stored (CMP's and BIT's: `d`) and N, Z, V, C (C `c_in` where kept).
    fn reference_double(op: u16, s: u32, d: u32, c_in: bool, bits: u32) -> (u32, u8) {
        let mask = (1u32 << bits) - 1;
        let sign = 1u32 << (bits - 1);
        let keep_c = if c_in { C } else { 0 };
        match op {
            0o06 => {
                let r = (s + d) & mask;
                let mut f = nz(r, bits);
                if (s ^ r) & (d ^ r) & sign != 0 {
                    f |= V;
                }
                if s + d > mask {
                    f |= C;
                }
                (r, f)
            }
            0o16 => {
                let r = d.wrapping_sub(s) & mask;
                let mut f = nz(r, bits);
                if (d ^ s) & (d ^ r) & sign != 0 {
                    f |= V;
                }
                if d < s {
                    f |= C;
                }
                (r, f)
            }
            0o02 => {
                let r = s.wrapping_sub(d) & mask;
                let mut f = nz(r, bits);
                if (s ^ d) & (s ^ r) & sign != 0 {
                    f |= V;
                }
                if s < d {
                    f |= C;
                }
                (d, f)
            }
            0o03 => (d, nz(s & d, bits) | keep_c),
            0o04 => (d & !s & mask, nz(d & !s, bits) | keep_c),
            _ => ((d | s) & mask, nz(d | s, bits) | keep_c),
        }
    }

    #[test]
    fn reset_state() {
        let cpu = Cpu::new(0x2000);
        assert_eq!(cpu.reg(PC), 0x2000);
        assert_eq!(cpu.reg(SP), 0o376);
        assert_eq!(cpu.psw(), 0o340);
    }

    #[test]
    fn double_operand_instructions_match_the_reference() {
        let values = [
            0u32, 1, 0x7f, 0x80, 0xff, 0x7fff, 0x8000, 0x8001, 0xffff, 0x1234,
        ];
        for op in [0o02u16, 0o03, 0o04, 0o05, 0o06, 0o16] {
            for &s in &values {
                for &d in &values {
                    for c in [false, true] {
                        // op R1,R2 (word); then the byte form on R3,R4 (not for ADD, SUB)
                        let word = op << 12 | 0o0102;
                        let (mut cpu, mut bus) = machine(&[word, (op | 0o10) << 12 | 0o0304]);
                        cpu.set_reg(1, s as u16);
                        cpu.set_reg(2, d as u16);
                        cpu.set_psw(if c { C } else { 0 });
                        cpu.step(&mut bus);
                        let (r, f) = reference_double(op, s, d, c, 16);
                        assert_eq!(u32::from(cpu.reg(2)), r, "{op:o} {s:x} {d:x}");
                        assert_eq!(cpu.psw() & 15, f, "{op:o} {s:x} {d:x}");
                        if op == 0o06 || op == 0o16 {
                            continue;
                        }
                        cpu.set_reg(3, s as u16 | 0xab00);
                        cpu.set_reg(4, d as u16 | 0xcd00);
                        cpu.set_psw(if c { C } else { 0 });
                        cpu.step(&mut bus);
                        let (r, f) = reference_double(op, s & 0xff, d & 0xff, c, 8);
                        // A byte result to a register keeps its high byte.
                        assert_eq!(u32::from(cpu.reg(4)), (d & 0xff00) | 0xcd00 | r);
                        assert_eq!(cpu.psw() & 15, f, "byte {op:o} {s:x} {d:x}");
                    }
                }
            }
        }
    }

    #[test]
    fn moves_set_flags_and_movb_extends_into_registers() {
        // MOV R1,R2; MOVB R1,R3; MOVB R1,(R4)
        let (mut cpu, mut bus) = machine(&[0o010102, 0o110103, 0o110114]);
        cpu.set_reg(1, 0x1280);
        cpu.set_reg(4, 0o2001);
        cpu.set_psw(C | V);
        cpu.step(&mut bus);
        assert_eq!(cpu.reg(2), 0x1280);
        assert_eq!(cpu.psw() & 15, C);
        cpu.step(&mut bus);
        assert_eq!(cpu.reg(3), 0xff80);
        assert_eq!(cpu.psw() & 15, N | C);
        cpu.step(&mut bus);
        assert_eq!(bus.memory[0o2001], 0x80);
        assert_eq!(bus.memory[0o2000], 0);
    }

    #[test]
    fn addressing_modes() {
        let (mut cpu, mut bus) = machine(&[
            0o011100, // MOV (R1),R0
            0o012100, // MOV (R1)+,R0
            0o112100, // MOVB (R1)+,R0
            0o013100, // MOV @(R1)+,R0
            0o014100, // MOV -(R1),R0
            0o015100, // MOV @-(R1),R0
            0o016100, 0o000004, // MOV 4(R1),R0
            0o017100, 0o000006, // MOV @6(R1),R0
            0o012700, 0o123456, // MOV #123456,R0
            0o013700, 0o002000, // MOV @#2000,R0
            0o016700, 0o000000, // MOV 0(PC),R0: the next word
            0o017700, 0o177772, // MOV @-6(PC),R0: through the word 0 before
            0o112600, // MOVB (SP)+,R0
            0o114600, // MOVB -(SP),R0
        ]);
        bus.load(0o2000, &[0o2010, 0o4444, 0o2020, 0o2020, 0, 0]);
        bus.set_word(0o2010, 0o5555);
        bus.set_word(0o2020, 0o6666);
        cpu.set_reg(1, 0o2000);
        cpu.step(&mut bus);
        assert_eq!(cpu.reg(0), 0o2010);
        cpu.step(&mut bus);
        assert_eq!((cpu.reg(0), cpu.reg(1)), (0o2010, 0o2002));
        cpu.step(&mut bus);
        assert_eq!((cpu.reg(0), cpu.reg(1)), (0o4444 & 0xff, 0o2003));
        cpu.set_reg(1, 0o2000);
        cpu.step(&mut bus);
        assert_eq!((cpu.reg(0), cpu.reg(1)), (0o5555, 0o2002));
        cpu.step(&mut bus);
        assert_eq!((cpu.reg(0), cpu.reg(1)), (0o2010, 0o2000));
        cpu.set_reg(1, 0o2006);
        cpu.step(&mut bus);
        assert_eq!((cpu.reg(0), cpu.reg(1)), (0o6666, 0o2004));
        cpu.set_reg(1, 0o2000);
        cpu.step(&mut bus);
        assert_eq!(cpu.reg(0), 0o2020);
        cpu.step(&mut bus);
        assert_eq!(cpu.reg(0), 0o6666);
        cpu.step(&mut bus);
        assert_eq!(cpu.reg(0), 0o123456);
        cpu.step(&mut bus);
        assert_eq!(cpu.reg(0), 0o2010);
        // 0(PC): the PC after the index word, 0o1040, holds the next instruction.
        cpu.step(&mut bus);
        assert_eq!(cpu.reg(0), 0o017700);
        // @-6(PC): PC 0o1044 - 6 = 0o1036 holds 0 (the index word before), a pointer to 0.
        bus.set_word(0, 0o7070);
        cpu.step(&mut bus);
        assert_eq!(cpu.reg(0), 0o7070);
        // Byte modes on SP step by two.
        cpu.set_reg(SP, 0o700);
        bus.set_word(0o700, 0x00ff);
        cpu.step(&mut bus);
        assert_eq!((cpu.reg(0), cpu.reg(SP)), (0xffff, 0o702));
        cpu.step(&mut bus);
        assert_eq!(cpu.reg(SP), 0o700);
    }

    /// Single-operand word instructions by the book: (result, N Z V C).
    fn reference_single(op: u16, d: u32, c_in: bool, bits: u32) -> (u32, u8) {
        let mask = (1u32 << bits) - 1;
        let sign = 1u32 << (bits - 1);
        let c = u32::from(c_in);
        let keep_c = if c_in { C } else { 0 };
        let shift_flags = |r: u32, carry: bool| {
            let mut f = nz(r, bits);
            if carry {
                f |= C;
            }
            if (f & N != 0) != carry {
                f |= V;
            }
            f
        };
        match op {
            0o50 => (0, Z),
            0o51 => (!d & mask, nz(!d & mask, bits) | C),
            0o52 => {
                let r = (d + 1) & mask;
                (r, nz(r, bits) | if d == sign - 1 { V } else { 0 } | keep_c)
            }
            0o53 => {
                let r = d.wrapping_sub(1) & mask;
                (r, nz(r, bits) | if d == sign { V } else { 0 } | keep_c)
            }
            0o54 => {
                let r = 0u32.wrapping_sub(d) & mask;
                let mut f = nz(r, bits);
                if d == sign {
                    f |= V;
                }
                if r != 0 {
                    f |= C;
                }
                (r, f)
            }
            0o55 => {
                let r = (d + c) & mask;
                let mut f = nz(r, bits);
                if d == sign - 1 && c_in {
                    f |= V;
                }
                if d == mask && c_in {
                    f |= C;
                }
                (r, f)
            }
            0o56 => {
                let r = d.wrapping_sub(c) & mask;
                let mut f = nz(r, bits);
                if d == sign && c_in {
                    f |= V;
                }
                if d == 0 && c_in {
                    f |= C;
                }
                (r, f)
            }
            0o57 => (d, nz(d, bits)),
            0o60 => {
                let r = (d >> 1) | (c << (bits - 1));
                (r, shift_flags(r, d & 1 != 0))
            }
            0o61 => {
                let r = ((d << 1) | c) & mask;
                (r, shift_flags(r, d & sign != 0))
            }
            0o62 => {
                let r = (d >> 1) | (d & sign);
                (r, shift_flags(r, d & 1 != 0))
            }
            _ => {
                let r = (d << 1) & mask;
                (r, shift_flags(r, d & sign != 0))
            }
        }
    }

    #[test]
    fn single_operand_instructions_match_the_reference() {
        let values = [
            0u32, 1, 0x7f, 0x80, 0x81, 0xff, 0x7fff, 0x8000, 0x8001, 0xffff,
        ];
        for op in 0o50..=0o63u16 {
            for &d in &values {
                for c in [false, true] {
                    // op R1 (word), then op R2 (byte)
                    let (mut cpu, mut bus) = machine(&[op << 6 | 1, 0o100000 | op << 6 | 2]);
                    cpu.set_reg(1, d as u16);
                    cpu.set_reg(2, d as u16);
                    cpu.set_psw(if c { C } else { 0 });
                    cpu.step(&mut bus);
                    let (r, f) = reference_single(op, d, c, 16);
                    assert_eq!(u32::from(cpu.reg(1)), r, "{op:o} {d:x} {c}");
                    assert_eq!(cpu.psw() & 15, f, "{op:o} {d:x} {c}");
                    cpu.set_psw(if c { C } else { 0 });
                    cpu.step(&mut bus);
                    let (r, f) = reference_single(op, d & 0xff, c, 8);
                    assert_eq!(
                        u32::from(cpu.reg(2)),
                        (d & 0xff00) | r,
                        "byte {op:o} {d:x} {c}"
                    );
                    assert_eq!(cpu.psw() & 15, f, "byte {op:o} {d:x} {c}");
                }
            }
        }
    }

    #[test]
    fn swab_sxt_and_xor() {
        // SWAB R1; SXT R2; XOR R3,R4
        let (mut cpu, mut bus) = machine(&[0o000301, 0o006702, 0o074304]);
        cpu.set_reg(1, 0x80ff);
        cpu.set_reg(3, 0x0ff0);
        cpu.set_reg(4, 0x00ff);
        cpu.set_psw(C | V);
        cpu.step(&mut bus);
        assert_eq!(cpu.reg(1), 0xff80);
        assert_eq!(cpu.psw() & 15, N);
        cpu.step(&mut bus);
        assert_eq!(cpu.reg(2), 0xffff);
        assert_eq!(cpu.psw() & 15, N);
        cpu.set_psw(C);
        cpu.step(&mut bus);
        assert_eq!(cpu.reg(4), 0x0f0f);
        assert_eq!(cpu.psw() & 15, C);
        // SXT with N clear: 0 and Z.
        let (mut cpu, mut bus) = machine(&[0o006702]);
        cpu.set_reg(2, 0x1234);
        cpu.step(&mut bus);
        assert_eq!((cpu.reg(2), cpu.psw() & 15), (0, Z));
    }

    #[test]
    fn branches() {
        type Taken = fn(u8) -> bool;
        let branches: [(u16, Taken); 15] = [
            (0o000400, |_| true),
            (0o001000, |p| p & Z == 0),
            (0o001400, |p| p & Z != 0),
            (0o002000, |p| (p & N != 0) == (p & V != 0)),
            (0o002400, |p| (p & N != 0) != (p & V != 0)),
            (0o003000, |p| p & Z == 0 && (p & N != 0) == (p & V != 0)),
            (0o003400, |p| p & Z != 0 || (p & N != 0) != (p & V != 0)),
            (0o100000, |p| p & N == 0),
            (0o100400, |p| p & N != 0),
            (0o101000, |p| p & (C | Z) == 0),
            (0o101400, |p| p & (C | Z) != 0),
            (0o102000, |p| p & V == 0),
            (0o102400, |p| p & V != 0),
            (0o103000, |p| p & C == 0),
            (0o103400, |p| p & C != 0),
        ];
        for (op, taken) in branches {
            for psw in 0..16u8 {
                // Bxx +3 words; then -2 words.
                let (mut cpu, mut bus) = machine(&[op | 3]);
                cpu.set_psw(psw);
                assert_eq!(cpu.step(&mut bus), 12);
                let expected = if taken(psw) { 0o1010 } else { 0o1002 };
                assert_eq!(cpu.reg(PC), expected, "{op:o} {psw:o}");
                let (mut cpu, mut bus) = machine(&[op | 0o376]);
                cpu.set_psw(psw);
                cpu.step(&mut bus);
                let expected = if taken(psw) { 0o776 } else { 0o1002 };
                assert_eq!(cpu.reg(PC), expected);
            }
        }
    }

    #[test]
    fn subroutines_jumps_and_sob() {
        // JSR PC,@#1100; HALT … at 1100: MOV #3,R0; loop: INC R1; SOB R0,loop; RTS PC
        let (mut cpu, mut bus) = machine(&[0o004737, 0o001100]);
        bus.load(0o1100, &[0o012700, 3, 0o005201, 0o077002, 0o000207]);
        cpu.step(&mut bus);
        assert_eq!(cpu.reg(PC), 0o1100);
        assert_eq!(bus.word(0o774), 0o1004);
        run(&mut cpu, &mut bus, 1 + 2 * 3);
        assert_eq!(cpu.reg(1), 3);
        assert_eq!(cpu.reg(0), 0);
        cpu.step(&mut bus);
        assert_eq!(cpu.reg(PC), 0o1004);
        assert_eq!(cpu.reg(SP), 0o776);
        // JSR R5,(R2): the old R5 pushed, R5 the return address.
        let (mut cpu, mut bus) = machine(&[0o004512]);
        cpu.set_reg(2, 0o3000);
        cpu.set_reg(5, 0o1234);
        cpu.step(&mut bus);
        assert_eq!((cpu.reg(PC), cpu.reg(5)), (0o3000, 0o1002));
        assert_eq!(bus.word(0o774), 0o1234);
        // JMP (R3)+ and JMP @#addr.
        let (mut cpu, mut bus) = machine(&[0o000123]);
        cpu.set_reg(3, 0o2000);
        cpu.step(&mut bus);
        assert_eq!((cpu.reg(PC), cpu.reg(3)), (0o2000, 0o2002));
    }

    #[test]
    fn traps_and_returns() {
        // EMT 5; TRAP 7; BPT; IOT; MUL (illegal on the T-11); JMP R0 (trap to 4)
        for (op, vector) in [
            (0o104005u16, 0o30u16),
            (0o104407, 0o34),
            (0o000003, 0o14),
            (0o000004, 0o20),
            (0o070102, 0o10),
            (0o000100, 0o04),
            (0o106500, 0o10),
            (0o170000, 0o10),
            (0o006400, 0o10),
        ] {
            let (mut cpu, mut bus) = machine(&[op]);
            bus.set_word(vector, 0o4000);
            bus.set_word(vector + 2, 0o345);
            cpu.set_psw(N | C);
            assert_eq!(cpu.step(&mut bus), 48, "{op:o}");
            assert_eq!(cpu.reg(PC), 0o4000);
            assert_eq!(cpu.psw(), 0o345);
            assert_eq!(bus.word(0o772), 0o1002);
            assert_eq!(bus.word(0o774), u16::from(N | C));
            // RTI back.
            bus.set_word(0o4000, 0o000002);
            assert_eq!(cpu.step(&mut bus), 24);
            assert_eq!((cpu.reg(PC), cpu.psw()), (0o1002, N | C));
        }
        // HALT on the T-11: to the start address + 4, priority 7.
        let (mut cpu, mut bus) = machine(&[0o000000]);
        cpu.step(&mut bus);
        assert_eq!((cpu.reg(PC), cpu.psw()), (0o1004, 0o340));
        // RESET pulses the devices; MFPT gives 4 in R0's low byte.
        let (mut cpu, mut bus) = machine(&[0o000005, 0o000007]);
        cpu.set_reg(0, 0xab00);
        assert_eq!(cpu.step(&mut bus), 110);
        cpu.step(&mut bus);
        assert_eq!(bus.resets, 1);
        assert_eq!(cpu.reg(0), 0xab04);
    }

    #[test]
    fn processor_status_instructions() {
        // SEC; SEN; CLC; MFPS R1; MTPS #0347; MFPS (R2); NOP (CCC 0)
        let (mut cpu, mut bus) = machine(&[
            0o000261, 0o000270, 0o000241, 0o106701, 0o106427, 0o000357, 0o106712, 0o000240,
        ]);
        cpu.set_reg(2, 0o2001);
        cpu.set_psw(0);
        run(&mut cpu, &mut bus, 3);
        assert_eq!(cpu.psw(), N);
        cpu.step(&mut bus);
        assert_eq!(cpu.reg(1), 0o10);
        // MTPS keeps the T bit and sets the rest.
        cpu.set_psw(T);
        cpu.step(&mut bus);
        assert_eq!(cpu.psw(), 0o377);
        cpu.step(&mut bus);
        assert_eq!(bus.memory[0o2001], 0o377);
        assert_eq!(cpu.step(&mut bus), 18);
    }

    #[test]
    fn interrupts_by_priority() {
        // NOP; MTPS #0; NOP; NOP — the handler at 0o3000: RTI
        let (mut cpu, mut bus) = machine(&[0o000240, 0o106427, 0, 0o000240, 0o000240]);
        bus.set_word(0o100, 0o3000);
        bus.set_word(0o102, 0o340);
        bus.set_word(0o3000, 0o000002);
        cpu.set_psw(0o340);
        // Code 11 (CP0, CP1, CP3): priority 6, vector 0100; masked at priority 7.
        cpu.hold_cp(0b1011);
        cpu.step(&mut bus);
        assert_eq!(cpu.reg(PC), 0o1002);
        cpu.step(&mut bus);
        assert_eq!(cpu.psw(), 0);
        assert_eq!(cpu.step(&mut bus), 114);
        assert_eq!(cpu.reg(PC), 0o3000);
        assert_eq!(cpu.psw(), 0o340);
        assert_eq!(cpu.cp(), 0, "held lines drop when acknowledged");
        assert_eq!(bus.acks, [11]);
        cpu.step(&mut bus);
        assert_eq!((cpu.reg(PC), cpu.psw()), (0o1006, 0));
        // A level code stays: it comes again after RTI (priority 4 at vector 070).
        let (mut cpu, mut bus) = machine(&[0o000240]);
        bus.set_word(0o70, 0o3000);
        bus.set_word(0o72, 0o200);
        bus.set_word(0o3000, 0o000002);
        cpu.set_cp(1);
        cpu.step(&mut bus);
        assert_eq!(cpu.reg(PC), 0o3000);
        cpu.step(&mut bus);
        cpu.step(&mut bus);
        assert_eq!(cpu.reg(PC), 0o3000);
        // A device's vector.
        let (mut cpu, mut bus) = machine(&[0o000240]);
        bus.vector = Some(0o330);
        bus.set_word(0o330, 0o3100);
        cpu.hold_cp(15);
        cpu.step(&mut bus);
        assert_eq!(cpu.reg(PC), 0o3100);
    }

    #[test]
    fn wait_until_an_interrupt() {
        // WAIT; INC R0
        let (mut cpu, mut bus) = machine(&[0o000001, 0o005200]);
        bus.set_word(0o120, 0o3000);
        bus.set_word(0o3000, 0o000002);
        cpu.step(&mut bus);
        run(&mut cpu, &mut bus, 10);
        assert!(cpu.waiting());
        assert_eq!(cpu.reg(0), 0);
        cpu.hold_cp(7);
        run(&mut cpu, &mut bus, 3);
        assert!(!cpu.waiting());
        assert_eq!(cpu.reg(0), 1);
    }

    #[test]
    fn a_bus_error_traps_to_4() {
        // MOV R0,@#177760; INC R1
        let (mut cpu, mut bus) = machine(&[0o010037, 0o177760, 0o005201]);
        bus.set_word(0o4, 0o3000);
        bus.set_word(0o6, 0o340);
        cpu.step(&mut bus);
        assert_eq!(cpu.reg(PC), 0o1004);
        assert_eq!(cpu.step(&mut bus), 114);
        assert_eq!(cpu.reg(PC), 0o3000);
        assert_eq!(bus.word(0o772), 0o1004);
    }

    #[test]
    fn t11_bus_cycles_of_mov_and_clr() {
        // MOV and CLR read their destination first (no change seen here but the cycles).
        let (mut cpu, mut bus) = machine(&[0o010112, 0o005012, 0o105012]);
        cpu.set_reg(1, 0o1234);
        cpu.set_reg(2, 0o2000);
        bus.set_word(0o2000, 0xffff);
        assert_eq!(cpu.step(&mut bus), 21);
        assert_eq!(bus.word(0o2000), 0o1234);
        assert_eq!(cpu.step(&mut bus), 21);
        assert_eq!(bus.word(0o2000), 0);
        assert_eq!(cpu.psw() & 15, Z);
        bus.set_word(0o2000, 0xffff);
        cpu.step(&mut bus);
        assert_eq!(bus.word(0o2000), 0xff00);
    }

    #[test]
    fn cycle_counts() {
        let cases: &[(&[u16], u32)] = &[
            (&[0o010102], 12),       // MOV R1,R2
            (&[0o011102], 18),       // MOV (R1),R2
            (&[0o012700, 5], 18),    // MOV #5,R0
            (&[0o016162, 2, 4], 45), // MOV 2(R1),4(R2)
            (&[0o017172, 2, 4], 57), // MOV @2(R1),@4(R2)
            (&[0o020102], 12),       // CMP R1,R2
            (&[0o021112], 24),       // CMP (R1),(R2)
            (&[0o061112], 27),       // ADD (R1),(R2)
            (&[0o005201], 12),       // INC R1
            (&[0o005211], 21),       // INC (R1)
            (&[0o005711], 18),       // TST (R1)
            (&[0o005771, 2], 33),    // TST @2(R1)
            (&[0o000111], 15),       // JMP (R1)
            (&[0o004711], 27),       // JSR PC,(R1)
            (&[0o000400], 12),       // BR .+2
            (&[0o077101], 18),       // SOB R1
            (&[0o000207], 21),       // RTS PC
            (&[0o106401], 24),       // MTPS R1
            (&[0o106711], 21),       // MFPS (R1)
            (&[0o000300], 12),       // SWAB R0
            (&[0o104000], 48),       // EMT
        ];
        for &(code, cycles) in cases {
            let (mut cpu, mut bus) = machine(code);
            cpu.set_reg(1, 0o2000);
            cpu.set_reg(2, 0o2002);
            bus.set_word(0o2002, 0o2004);
            bus.set_word(0o2006, 0o2010);
            assert_eq!(cpu.step(&mut bus), cycles, "{:o}", code[0]);
        }
    }

    #[test]
    fn program_multiply_by_shifts() {
        // R0 × R1 into R2 by shifts and adds:
        // CLR R2; MOV #16,R3; loop: ASL R2; ASL R1; BCC skip; ADD R0,R2; skip: SOB R3,loop; HALT
        let (mut cpu, mut bus) = machine(&[
            0o005002, 0o012703, 16, 0o006302, 0o006301, 0o103001, 0o060002, 0o077305, 0o000000,
        ]);
        cpu.set_reg(0, 123);
        cpu.set_reg(1, 45);
        for _ in 0..200 {
            if cpu.reg(PC) == 0o1020 {
                break;
            }
            cpu.step(&mut bus);
        }
        assert_eq!(cpu.reg(PC), 0o1020);
        assert_eq!(cpu.reg(2), 123 * 45);
    }

    #[test]
    fn program_string_copy() {
        // MOV #2000,R1; MOV #3000,R2; loop: MOVB (R1)+,(R2)+; BNE loop; HALT
        let (mut cpu, mut bus) = machine(&[
            0o012701, 0o2000, 0o012702, 0o3000, 0o112122, 0o001376, 0o000000,
        ]);
        let text = b"PDP-11\0";
        bus.memory[0o2000..0o2000 + text.len()].copy_from_slice(text);
        for _ in 0..100 {
            if cpu.reg(PC) == 0o1014 {
                break;
            }
            cpu.step(&mut bus);
        }
        assert_eq!(&bus.memory[0o3000..0o3000 + text.len()], text);
        assert_eq!(cpu.reg(2), 0o3000 + text.len() as u16);
    }

    #[test]
    fn snapshots_by_clone() {
        let (mut cpu, mut bus) = machine(&[
            0o005002, 0o012703, 16, 0o006302, 0o006301, 0o103001, 0o060002, 0o077305, 0o000771,
        ]);
        cpu.set_reg(0, 123);
        cpu.set_reg(1, 45);
        run(&mut cpu, &mut bus, 10);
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
        let (mut cpu, mut bus) = machine(&[
            0o005002, 0o012703, 16, 0o006302, 0o006301, 0o103001, 0o060002, 0o077305, 0o000771,
        ]);
        cpu.set_reg(0, 123);
        cpu.set_reg(1, 45);
        let steps = 50_000_000u64;
        let start = std::time::Instant::now();
        for _ in 0..steps {
            cpu.step(&mut bus);
        }
        let seconds = start.elapsed().as_secs_f64();
        println!(
            "T-11: {:.1} M instructions/s, {:.0} MHz of clock",
            steps as f64 / seconds / 1e6,
            cpu.cycles() as f64 / seconds / 1e6
        );
    }
}
