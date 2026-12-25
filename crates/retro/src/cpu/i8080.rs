//! The Intel 8080 (and 8080A) as MAME's `i8085` core runs it in 8080 mode: the CPU of Fidelity's
//! first Chess Challenger, its upgraded version (CC3) and the UCC10 (Chess Challenger 10
//! version C). Follows MAME's `src/devices/cpu/i8085/i8085.cpp` (BSD-3-Clause, copyright
//! Juergen Buchmueller, Roberto Fresca, Grull Osgo).
//!
//! - [`Cpu`]: A, the flags, B, C, D, E, H, L, SP and PC; the interrupt enable flip-flop (INTE)
//!   and the HALT state.
//! - [`Bus`]: memory, opcode fetches (M1) apart if the machine wants them, the I/O ports, and the
//!   interrupt acknowledge cycles that supply the instruction an interrupt runs.
//!
//! The flags are the 8080's: S, Z, the auxiliary carry, P (always parity: the 8080 has no
//! overflow flag) and C, with bit 1 always set and bits 3 and 5 always clear, as `PUSH PSW`
//! shows them. The auxiliary carry is the 8080's own: a subtraction sets it when no borrow
//! leaves bit 3 (a carry out of the complement addition), ANA to bit 3 of the operands ORed,
//! DCR when the low nibble was not 0. The undocumented opcodes run as MAME runs them on an
//! 8080: 08, 10, 18, 20, 28, 30 and 38 are NOPs, CB is JMP, D9 is RET, DD, ED and FD are CALL.
//!
//! [`Cpu::step`] runs one instruction (or takes an interrupt) and returns its clock cycles
//! (states), the counts of MAME's table: 4 to 18, a conditional RET 6 more and a conditional
//! CALL 6 more when taken. A halted CPU runs HLT again, 7 states a step, until an interrupt.
//!
//! Interrupts: INT is a level ([`Cpu::set_irq`], or [`Cpu::hold_irq`] for MAME's `HOLD_LINE`),
//! taken before an instruction while interrupts are enabled, but not right after EI. Taking it
//! disables interrupts and runs the opcode the bus supplies in the acknowledge cycle
//! ([`Bus::interrupt_ack`], 0xff when nothing drives the bus: RST 7), its operand bytes read
//! from the acknowledge cycles too (a CALL's address); the PC it pushes is that of the
//! interrupted instruction, or of the one after HLT. Not modelled: the status byte of each
//! machine cycle (MAME's `out_status`), READY and HOLD.

/// The carry flag.
pub const CARRY: u8 = 0x01;
/// Bit 1 of the flags: always set.
pub const ALWAYS_SET: u8 = 0x02;
/// The parity flag: set when the result has an even number of ones.
pub const PARITY: u8 = 0x04;
/// The auxiliary carry flag: a carry out of bit 3.
pub const AUX_CARRY: u8 = 0x10;
/// The zero flag.
pub const ZERO: u8 = 0x40;
/// The sign flag: bit 7 of the result.
pub const SIGN: u8 = 0x80;

/// The registers' places in `regs`: the order of the opcodes' register fields, with the flags
/// where M would be.
const B: usize = 0;
const C: usize = 1;
const D: usize = 2;
const E: usize = 3;
const H: usize = 4;
const L: usize = 5;
const F: usize = 6;
const A: usize = 7;

/// S, Z and P of a byte, bit 1 included.
static SZP: [u8; 256] = {
    let mut table = [0; 256];
    let mut i = 0;
    while i < 256 {
        let value = i as u8;
        let mut flags = (value & SIGN) | ALWAYS_SET;
        if value == 0 {
            flags |= ZERO;
        }
        if value.count_ones().is_multiple_of(2) {
            flags |= PARITY;
        }
        table[i] = flags;
        i += 1;
    }
    table
};

/// The flag each condition code (bits 3–5 of the opcode, halved) tests: NZ/Z, NC/C, PO/PE,
/// P/M; an odd code wants it set.
const CONDITION_FLAGS: [u8; 4] = [ZERO, CARRY, PARITY, SIGN];

/// What the CPU sees of its machine. The calls are monomorphised: a machine's bus is a plain
/// struct, its devices fields of it. Only memory is required.
pub trait Bus {
    /// Reads memory: operands, data, the stack.
    fn read(&mut self, address: u16) -> u8;

    /// Writes memory.
    fn write(&mut self, address: u16, value: u8);

    /// Reads an opcode (an M1 cycle). Memory by default.
    #[inline(always)]
    fn fetch(&mut self, address: u16) -> u8 {
        self.read(address)
    }

    /// Reads an I/O port (`IN`). The 8080 puts the port number on both halves of the address
    /// bus: `port` is it twice (`n * 0x101`).
    fn input(&mut self, _port: u16) -> u8 {
        0xff
    }

    /// Writes an I/O port (`OUT`), the address as for [`Bus::input`].
    fn output(&mut self, _port: u16, _value: u8) {}

    /// An interrupt acknowledge cycle: the byte the interrupting device puts on the data bus,
    /// first the opcode, then its operands if it has any (an RST usually, or a CALL and its
    /// address). 0xff when nothing drives the bus: RST 7. A device that interrupts until
    /// acknowledged drops its request here.
    fn interrupt_ack(&mut self) -> u8 {
        0xff
    }
}

/// An 8080: its registers and interrupt state. A clone is a snapshot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cpu {
    /// B, C, D, E, H, L, the flags, A.
    regs: [u8; 8],
    sp: u16,
    pc: u16,
    /// INTE: interrupts enabled.
    inte: bool,
    halted: bool,
    /// EI ran: the next instruction runs before an interrupt is taken.
    after_ei: bool,
    irq_line: bool,
    /// The INT line drops when the CPU acknowledges it.
    irq_hold: bool,
    /// The instruction under way came from an interrupt acknowledge: its operands too.
    acknowledging: bool,
    cycles: u64,
}

impl Default for Cpu {
    fn default() -> Cpu {
        Cpu::new()
    }
}

impl Cpu {
    /// The CPU at power-on: every register clear, interrupts disabled, PC 0.
    pub fn new() -> Cpu {
        let mut regs = [0; 8];
        regs[F] = ALWAYS_SET;
        Cpu {
            regs,
            sp: 0,
            pc: 0,
            inte: false,
            halted: false,
            after_ei: false,
            irq_line: false,
            irq_hold: false,
            acknowledging: false,
            cycles: 0,
        }
    }

    /// The RESET line: PC 0, interrupts disabled, out of HALT. The other registers keep their
    /// contents, and INT its level.
    pub fn reset(&mut self) {
        self.pc = 0;
        self.inte = false;
        self.halted = false;
        self.after_ei = false;
    }

    /// Sets the INT line: true while it is asserted.
    pub fn set_irq(&mut self, asserted: bool) {
        self.irq_line = asserted;
        self.irq_hold = false;
    }

    /// Asserts INT until the CPU acknowledges the interrupt (MAME's `HOLD_LINE`).
    pub fn hold_irq(&mut self) {
        self.irq_line = true;
        self.irq_hold = true;
    }

    /// Runs one instruction, or takes an interrupt, and returns the clock cycles it took.
    pub fn step<B: Bus>(&mut self, bus: &mut B) -> u32 {
        let clocks = if self.irq_line && self.inte && !self.after_ei {
            self.take_interrupt(bus)
        } else {
            self.after_ei = false;
            let op = bus.fetch(self.pc);
            self.pc = self.pc.wrapping_add(1);
            self.execute(bus, op)
        };
        self.cycles += u64::from(clocks);
        clocks
    }

    #[inline(never)]
    fn take_interrupt<B: Bus>(&mut self, bus: &mut B) -> u32 {
        if self.halted {
            self.pc = self.pc.wrapping_add(1);
            self.halted = false;
        }
        let op = bus.interrupt_ack();
        if self.irq_hold {
            self.set_irq(false);
        }
        self.inte = false;
        self.acknowledging = true;
        let clocks = self.execute(bus, op);
        self.acknowledging = false;
        clocks
    }

    /// Clock cycles run since power-on.
    pub fn cycles(&self) -> u64 {
        self.cycles
    }

    /// The program counter: while halted, the address of the HLT.
    pub fn pc(&self) -> u16 {
        self.pc
    }

    /// Sets the program counter.
    pub fn set_pc(&mut self, pc: u16) {
        self.pc = pc;
    }

    /// The stack pointer.
    pub fn sp(&self) -> u16 {
        self.sp
    }

    /// Sets the stack pointer.
    pub fn set_sp(&mut self, sp: u16) {
        self.sp = sp;
    }

    /// The accumulator.
    pub fn a(&self) -> u8 {
        self.regs[A]
    }

    /// The flags as `PUSH PSW` writes them: [`SIGN`], [`ZERO`], [`AUX_CARRY`], [`PARITY`],
    /// [`ALWAYS_SET`], [`CARRY`].
    pub fn flags(&self) -> u8 {
        self.regs[F]
    }

    /// Register B.
    pub fn b(&self) -> u8 {
        self.regs[B]
    }

    /// Register C.
    pub fn c(&self) -> u8 {
        self.regs[C]
    }

    /// Register D.
    pub fn d(&self) -> u8 {
        self.regs[D]
    }

    /// Register E.
    pub fn e(&self) -> u8 {
        self.regs[E]
    }

    /// Register H.
    pub fn h(&self) -> u8 {
        self.regs[H]
    }

    /// Register L.
    pub fn l(&self) -> u8 {
        self.regs[L]
    }

    /// The program status word: A and the flags.
    pub fn psw(&self) -> u16 {
        u16::from_be_bytes([self.regs[A], self.regs[F]])
    }

    /// The pair BC.
    pub fn bc(&self) -> u16 {
        u16::from_be_bytes([self.regs[B], self.regs[C]])
    }

    /// The pair DE.
    pub fn de(&self) -> u16 {
        u16::from_be_bytes([self.regs[D], self.regs[E]])
    }

    /// The pair HL.
    pub fn hl(&self) -> u16 {
        u16::from_be_bytes([self.regs[H], self.regs[L]])
    }

    /// Sets A and the flags as `POP PSW` does (bits 1, 3 and 5 of the flags as the 8080 has
    /// them).
    pub fn set_psw(&mut self, value: u16) {
        let [a, flags] = value.to_be_bytes();
        self.regs[A] = a;
        self.regs[F] = (flags & !0x28) | ALWAYS_SET;
    }

    /// Sets BC.
    pub fn set_bc(&mut self, value: u16) {
        [self.regs[B], self.regs[C]] = value.to_be_bytes();
    }

    /// Sets DE.
    pub fn set_de(&mut self, value: u16) {
        [self.regs[D], self.regs[E]] = value.to_be_bytes();
    }

    /// Sets HL.
    pub fn set_hl(&mut self, value: u16) {
        [self.regs[H], self.regs[L]] = value.to_be_bytes();
    }

    /// INTE: interrupts are enabled (the 8080's INTE pin).
    pub fn inte(&self) -> bool {
        self.inte
    }

    /// The CPU is halted: it runs HLT until an interrupt or a reset.
    pub fn halted(&self) -> bool {
        self.halted
    }

    // ---- bus cycles ----

    /// An operand byte: at PC, or from the bus during an interrupt acknowledge.
    #[inline(always)]
    fn arg<B: Bus>(&mut self, bus: &mut B) -> u8 {
        if self.acknowledging {
            return bus.interrupt_ack();
        }
        let value = bus.read(self.pc);
        self.pc = self.pc.wrapping_add(1);
        value
    }

    #[inline(always)]
    fn arg16<B: Bus>(&mut self, bus: &mut B) -> u16 {
        let low = self.arg(bus);
        let high = self.arg(bus);
        u16::from_le_bytes([low, high])
    }

    /// Pushes the high byte, then the low one.
    #[inline(always)]
    fn push<B: Bus>(&mut self, bus: &mut B, value: u16) {
        let [low, high] = value.to_le_bytes();
        self.sp = self.sp.wrapping_sub(1);
        bus.write(self.sp, high);
        self.sp = self.sp.wrapping_sub(1);
        bus.write(self.sp, low);
    }

    #[inline(always)]
    fn pop<B: Bus>(&mut self, bus: &mut B) -> u16 {
        let low = bus.read(self.sp);
        self.sp = self.sp.wrapping_add(1);
        let high = bus.read(self.sp);
        self.sp = self.sp.wrapping_add(1);
        u16::from_le_bytes([low, high])
    }

    // ---- registers ----

    /// BC, DE, HL or SP by the pair field (bits 4–5 of the opcode).
    #[inline(always)]
    fn pair(&self, n: u8) -> u16 {
        match n & 3 {
            0 => self.bc(),
            1 => self.de(),
            2 => self.hl(),
            _ => self.sp,
        }
    }

    #[inline(always)]
    fn set_pair(&mut self, n: u8, value: u16) {
        match n & 3 {
            0 => self.set_bc(value),
            1 => self.set_de(value),
            2 => self.set_hl(value),
            _ => self.sp = value,
        }
    }

    /// Condition code `cc` (0 to 7: NZ, Z, NC, C, PO, PE, P, M).
    #[inline(always)]
    fn condition(&self, cc: u8) -> bool {
        let set = self.regs[F] & CONDITION_FLAGS[usize::from((cc >> 1) & 3)] != 0;
        set == (cc & 1 != 0)
    }

    // ---- arithmetic and logic ----

    /// One of the eight operations of the ALU block (bits 3–5 of the opcode) on A: ADD, ADC,
    /// SUB, SBB, ANA, XRA, ORA, CMP.
    #[inline(always)]
    fn alu(&mut self, operation: u8, value: u8) {
        let a = u32::from(self.regs[A]);
        let v = u32::from(value);
        let carry = u32::from(self.regs[F] & CARRY);
        let operation = operation & 7;
        match operation {
            0 | 1 => {
                let carry = if operation == 1 { carry } else { 0 };
                let result = a + v + carry;
                self.regs[F] = SZP[(result & 0xff) as usize]
                    | ((result >> 8) as u8 & CARRY)
                    | ((a ^ v ^ result) as u8 & AUX_CARRY);
                self.regs[A] = result as u8;
            }
            2 | 3 | 7 => {
                let carry = if operation == 3 { carry } else { 0 };
                let result = a.wrapping_sub(v).wrapping_sub(carry);
                self.regs[F] = SZP[(result & 0xff) as usize]
                    | ((result >> 8) as u8 & CARRY)
                    | (!(a ^ v ^ result) as u8 & AUX_CARRY);
                if operation != 7 {
                    self.regs[A] = result as u8;
                }
            }
            4 => {
                let half = ((a | v) << 1) as u8 & AUX_CARRY;
                self.regs[A] &= value;
                self.regs[F] = SZP[usize::from(self.regs[A])] | half;
            }
            5 => {
                self.regs[A] ^= value;
                self.regs[F] = SZP[usize::from(self.regs[A])];
            }
            _ => {
                self.regs[A] |= value;
                self.regs[F] = SZP[usize::from(self.regs[A])];
            }
        }
    }

    #[inline(always)]
    fn inr(&mut self, value: u8) -> u8 {
        let result = value.wrapping_add(1);
        let half = if value & 0x0f == 0x0f { AUX_CARRY } else { 0 };
        self.regs[F] = (self.regs[F] & CARRY) | SZP[usize::from(result)] | half;
        result
    }

    #[inline(always)]
    fn dcr(&mut self, value: u8) -> u8 {
        let result = value.wrapping_sub(1);
        let half = if value & 0x0f != 0 { AUX_CARRY } else { 0 };
        self.regs[F] = (self.regs[F] & CARRY) | SZP[usize::from(result)] | half;
        result
    }

    fn daa(&mut self) {
        let a = self.regs[A];
        let f = self.regs[F];
        let mut result = a;
        if f & AUX_CARRY != 0 || a & 0x0f > 9 {
            result = result.wrapping_add(0x06);
        }
        if f & CARRY != 0 || a > 0x99 {
            result = result.wrapping_add(0x60);
        }
        self.regs[F] = (f & CARRY)
            | u8::from(a > 0x99)
            | ((a ^ result) & AUX_CARRY)
            | SZP[usize::from(result)];
        self.regs[A] = result;
    }

    /// The rotations: the carry alone changes.
    #[inline(always)]
    fn rotate(&mut self, result: u8, carry: u8) {
        self.regs[A] = result;
        self.regs[F] = (self.regs[F] & !CARRY) | carry;
    }

    /// A call to `address` when `taken`: 11 states, 17 taken.
    #[inline(always)]
    fn call<B: Bus>(&mut self, bus: &mut B, taken: bool) -> u32 {
        let address = self.arg16(bus);
        if taken {
            self.push(bus, self.pc);
            self.pc = address;
            17
        } else {
            11
        }
    }

    // ---- instructions ----

    /// Runs the instruction of opcode `op`, fetched: returns its clock cycles.
    #[inline]
    #[expect(clippy::too_many_lines, reason = "one arm for each group of opcodes")]
    fn execute<B: Bus>(&mut self, bus: &mut B, op: u8) -> u32 {
        match op {
            // NOP, and its undocumented copies
            0x00 | 0x08 | 0x10 | 0x18 | 0x20 | 0x28 | 0x30 | 0x38 => 4,
            // LXI rp,nn
            0x01 | 0x11 | 0x21 | 0x31 => {
                let value = self.arg16(bus);
                self.set_pair(op >> 4, value);
                10
            }
            // STAX B; STAX D
            0x02 | 0x12 => {
                bus.write(self.pair(op >> 4), self.regs[A]);
                7
            }
            // INX rp
            0x03 | 0x13 | 0x23 | 0x33 => {
                self.set_pair(op >> 4, self.pair(op >> 4).wrapping_add(1));
                5
            }
            // DCX rp
            0x0b | 0x1b | 0x2b | 0x3b => {
                self.set_pair(op >> 4, self.pair(op >> 4).wrapping_sub(1));
                5
            }
            // INR r
            0x04 | 0x0c | 0x14 | 0x1c | 0x24 | 0x2c | 0x3c => {
                let r = usize::from((op >> 3) & 7);
                self.regs[r] = self.inr(self.regs[r]);
                5
            }
            // DCR r
            0x05 | 0x0d | 0x15 | 0x1d | 0x25 | 0x2d | 0x3d => {
                let r = usize::from((op >> 3) & 7);
                self.regs[r] = self.dcr(self.regs[r]);
                5
            }
            // INR M
            0x34 => {
                let hl = self.hl();
                let value = bus.read(hl);
                let value = self.inr(value);
                bus.write(hl, value);
                10
            }
            // DCR M
            0x35 => {
                let hl = self.hl();
                let value = bus.read(hl);
                let value = self.dcr(value);
                bus.write(hl, value);
                10
            }
            // MVI r,n
            0x06 | 0x0e | 0x16 | 0x1e | 0x26 | 0x2e | 0x3e => {
                self.regs[usize::from((op >> 3) & 7)] = self.arg(bus);
                7
            }
            // MVI M,n
            0x36 => {
                let value = self.arg(bus);
                bus.write(self.hl(), value);
                10
            }
            // RLC
            0x07 => {
                let a = self.regs[A];
                self.rotate(a.rotate_left(1), a >> 7);
                4
            }
            // RRC
            0x0f => {
                let a = self.regs[A];
                self.rotate(a.rotate_right(1), a & 1);
                4
            }
            // RAL
            0x17 => {
                let a = self.regs[A];
                self.rotate((a << 1) | (self.regs[F] & CARRY), a >> 7);
                4
            }
            // RAR
            0x1f => {
                let a = self.regs[A];
                self.rotate((a >> 1) | (self.regs[F] << 7), a & 1);
                4
            }
            // DAD rp
            0x09 | 0x19 | 0x29 | 0x39 => {
                let result = u32::from(self.hl()) + u32::from(self.pair(op >> 4));
                self.set_hl(result as u16);
                self.regs[F] = (self.regs[F] & !CARRY) | (result >> 16) as u8;
                10
            }
            // LDAX B; LDAX D
            0x0a | 0x1a => {
                self.regs[A] = bus.read(self.pair(op >> 4));
                7
            }
            // SHLD nn
            0x22 => {
                let address = self.arg16(bus);
                bus.write(address, self.regs[L]);
                bus.write(address.wrapping_add(1), self.regs[H]);
                16
            }
            // LHLD nn
            0x2a => {
                let address = self.arg16(bus);
                self.regs[L] = bus.read(address);
                self.regs[H] = bus.read(address.wrapping_add(1));
                16
            }
            // STA nn
            0x32 => {
                let address = self.arg16(bus);
                bus.write(address, self.regs[A]);
                13
            }
            // LDA nn
            0x3a => {
                let address = self.arg16(bus);
                self.regs[A] = bus.read(address);
                13
            }
            // DAA
            0x27 => {
                self.daa();
                4
            }
            // CMA: no flags.
            0x2f => {
                self.regs[A] = !self.regs[A];
                4
            }
            // STC
            0x37 => {
                self.regs[F] |= CARRY;
                4
            }
            // CMC
            0x3f => {
                self.regs[F] ^= CARRY;
                4
            }
            // HLT: the PC stays on it.
            0x76 => {
                self.pc = self.pc.wrapping_sub(1);
                self.halted = true;
                7
            }
            // MOV r,r'; MOV r,M; MOV M,r
            0x40..=0x7f => {
                let destination = usize::from((op >> 3) & 7);
                let source = usize::from(op & 7);
                if source == 6 {
                    self.regs[destination] = bus.read(self.hl());
                    7
                } else if destination == 6 {
                    bus.write(self.hl(), self.regs[source]);
                    7
                } else {
                    self.regs[destination] = self.regs[source];
                    5
                }
            }
            // ADD, ADC, SUB, SBB, ANA, XRA, ORA, CMP with r or M
            0x80..=0xbf => {
                let source = usize::from(op & 7);
                if source == 6 {
                    let value = bus.read(self.hl());
                    self.alu(op >> 3, value);
                    7
                } else {
                    self.alu(op >> 3, self.regs[source]);
                    4
                }
            }
            // Rcc
            0xc0 | 0xc8 | 0xd0 | 0xd8 | 0xe0 | 0xe8 | 0xf0 | 0xf8 => {
                if self.condition(op >> 3) {
                    self.pc = self.pop(bus);
                    11
                } else {
                    5
                }
            }
            // POP B, D, H
            0xc1 | 0xd1 | 0xe1 => {
                let value = self.pop(bus);
                self.set_pair(op >> 4, value);
                10
            }
            // POP PSW
            0xf1 => {
                let value = self.pop(bus);
                self.set_psw(value);
                10
            }
            // Jcc nn: 10 states taken or not
            0xc2 | 0xca | 0xd2 | 0xda | 0xe2 | 0xea | 0xf2 | 0xfa => {
                let address = self.arg16(bus);
                if self.condition(op >> 3) {
                    self.pc = address;
                }
                10
            }
            // JMP nn, and its undocumented copy CB
            0xc3 | 0xcb => {
                self.pc = self.arg16(bus);
                10
            }
            // Ccc nn
            0xc4 | 0xcc | 0xd4 | 0xdc | 0xe4 | 0xec | 0xf4 | 0xfc => {
                let taken = self.condition(op >> 3);
                self.call(bus, taken)
            }
            // CALL nn, and its undocumented copies DD, ED, FD
            0xcd | 0xdd | 0xed | 0xfd => self.call(bus, true),
            // PUSH B, D, H
            0xc5 | 0xd5 | 0xe5 => {
                self.push(bus, self.pair(op >> 4));
                11
            }
            // PUSH PSW
            0xf5 => {
                self.push(bus, self.psw());
                11
            }
            // ADI, ACI, SUI, SBI, ANI, XRI, ORI, CPI
            0xc6 | 0xce | 0xd6 | 0xde | 0xe6 | 0xee | 0xf6 | 0xfe => {
                let value = self.arg(bus);
                self.alu(op >> 3, value);
                7
            }
            // RST n
            0xc7 | 0xcf | 0xd7 | 0xdf | 0xe7 | 0xef | 0xf7 | 0xff => {
                self.push(bus, self.pc);
                self.pc = u16::from(op & 0x38);
                11
            }
            // RET, and its undocumented copy D9
            0xc9 | 0xd9 => {
                self.pc = self.pop(bus);
                10
            }
            // OUT n
            0xd3 => {
                let port = self.arg(bus);
                bus.output(u16::from_be_bytes([port, port]), self.regs[A]);
                10
            }
            // IN n
            0xdb => {
                let port = self.arg(bus);
                self.regs[A] = bus.input(u16::from_be_bytes([port, port]));
                10
            }
            // XTHL
            0xe3 => {
                let low = bus.read(self.sp);
                let high = bus.read(self.sp.wrapping_add(1));
                bus.write(self.sp.wrapping_add(1), self.regs[H]);
                bus.write(self.sp, self.regs[L]);
                self.regs[H] = high;
                self.regs[L] = low;
                18
            }
            // PCHL
            0xe9 => {
                self.pc = self.hl();
                5
            }
            // XCHG
            0xeb => {
                let de = self.de();
                self.set_de(self.hl());
                self.set_hl(de);
                4
            }
            // DI
            0xf3 => {
                self.inte = false;
                4
            }
            // SPHL
            0xf9 => {
                self.sp = self.hl();
                5
            }
            // EI
            0xfb => {
                self.inte = true;
                self.after_ei = true;
                4
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;

    /// 64 KB of RAM (NOPs), ports that read what the test queues (else their low byte XOR
    /// 0xa5), and logs of the port writes, the acknowledges and the M1 fetches.
    struct TestBus {
        memory: Vec<u8>,
        inputs: VecDeque<u8>,
        input_ports: Vec<u16>,
        outputs: Vec<(u16, u8)>,
        vectors: VecDeque<u8>,
        acks: usize,
        fetches: usize,
    }

    impl TestBus {
        fn new() -> TestBus {
            TestBus {
                memory: vec![0; 0x10000],
                inputs: VecDeque::new(),
                input_ports: Vec::new(),
                outputs: Vec::new(),
                vectors: VecDeque::new(),
                acks: 0,
                fetches: 0,
            }
        }

        fn load(&mut self, at: u16, code: &[u8]) {
            for (i, &byte) in code.iter().enumerate() {
                self.memory[(usize::from(at) + i) & 0xffff] = byte;
            }
        }

        fn word(&self, at: u16) -> u16 {
            u16::from_le_bytes([
                self.memory[usize::from(at)],
                self.memory[usize::from(at.wrapping_add(1))],
            ])
        }
    }

    impl Bus for TestBus {
        fn read(&mut self, address: u16) -> u8 {
            self.memory[usize::from(address)]
        }

        fn write(&mut self, address: u16, value: u8) {
            self.memory[usize::from(address)] = value;
        }

        fn fetch(&mut self, address: u16) -> u8 {
            self.fetches += 1;
            self.memory[usize::from(address)]
        }

        fn input(&mut self, port: u16) -> u8 {
            self.input_ports.push(port);
            self.inputs.pop_front().unwrap_or(port as u8 ^ 0xa5)
        }

        fn output(&mut self, port: u16, value: u8) {
            self.outputs.push((port, value));
        }

        fn interrupt_ack(&mut self) -> u8 {
            self.acks += 1;
            self.vectors.pop_front().unwrap_or(0xff)
        }
    }

    /// A CPU with `code` at 0 and the stack at 0xf000.
    fn machine(code: &[u8]) -> (Cpu, TestBus) {
        let mut bus = TestBus::new();
        bus.load(0, code);
        let mut cpu = Cpu::new();
        cpu.set_sp(0xf000);
        (cpu, bus)
    }

    /// Runs `steps` steps; their clock cycles.
    fn run(cpu: &mut Cpu, bus: &mut TestBus, steps: usize) -> u64 {
        (0..steps).map(|_| u64::from(cpu.step(bus))).sum()
    }

    /// Runs until the PC is `pc`; the clock cycles.
    fn run_until(cpu: &mut Cpu, bus: &mut TestBus, pc: u16) -> u64 {
        let start = cpu.cycles();
        for _ in 0..10_000_000 {
            if cpu.pc() == pc {
                return cpu.cycles() - start;
            }
            cpu.step(bus);
        }
        panic!("the PC never reached {pc:#06x}");
    }

    /// Every flag set, as `PUSH PSW` would show them.
    const ALL: u8 = SIGN | ZERO | AUX_CARRY | PARITY | ALWAYS_SET | CARRY;

    // ---- references: Intel's descriptions, written apart from the core ----

    fn szp(r: u8) -> u8 {
        let mut f = ALWAYS_SET;
        if r & 0x80 != 0 {
            f |= SIGN;
        }
        if r == 0 {
            f |= ZERO;
        }
        if r.count_ones().is_multiple_of(2) {
            f |= PARITY;
        }
        f
    }

    /// The eight ALU operations: the new A and flags. The 8080 subtracts by adding the
    /// complement: its auxiliary carry is that addition's carry out of bit 3; ANA sets it to
    /// bit 3 of the operands ORed.
    fn reference_alu(operation: u8, a: u8, v: u8, carry_in: bool) -> (u8, u8) {
        let c = u16::from(carry_in);
        let (r, ac, cy) = match operation {
            0 | 1 => {
                let c = if operation == 1 { c } else { 0 };
                let sum = u16::from(a) + u16::from(v) + c;
                (
                    sum as u8,
                    u16::from(a & 15) + u16::from(v & 15) + c > 15,
                    sum > 255,
                )
            }
            2 | 3 | 7 => {
                let c = if operation == 3 { c } else { 0 };
                let r = a.wrapping_sub(v).wrapping_sub(c as u8);
                let ac = u16::from(a & 15) + u16::from(!v & 15) + (1 - c) > 15;
                let borrow = u16::from(a) < u16::from(v) + c;
                (if operation == 7 { a } else { r }, ac, borrow)
            }
            4 => (a & v, (a | v) & 0x08 != 0, false),
            5 => (a ^ v, false, false),
            _ => (a | v, false, false),
        };
        // CMP's flags are those of the subtraction.
        let shown = if operation == 7 { a.wrapping_sub(v) } else { r };
        let mut f = szp(shown);
        if ac {
            f |= AUX_CARRY;
        }
        if cy {
            f |= CARRY;
        }
        (r, f)
    }

    /// DAA as Intel describes it: 6 added if the low nibble is above 9 or AC is set; then 0x60
    /// if the high nibble is now above 9 or CY is set, CY set if that carries out.
    fn reference_daa(a: u8, f: u8) -> (u8, u8) {
        let low_adjust = a & 15 > 9 || f & AUX_CARRY != 0;
        let low = (a & 15) + if low_adjust { 6 } else { 0 };
        let high = (a >> 4) + (low >> 4);
        let high_adjust = high > 9 || f & CARRY != 0;
        let mut r = a;
        if low_adjust {
            r = r.wrapping_add(6);
        }
        if high_adjust {
            r = r.wrapping_add(0x60);
        }
        let mut flags = szp(r);
        if low > 15 {
            flags |= AUX_CARRY;
        }
        if f & CARRY != 0 || high > 9 {
            flags |= CARRY;
        }
        (r, flags)
    }

    /// A step with the PSW and BC set, the instruction at `pc`: the new A and flags.
    fn alu_step(cpu: &mut Cpu, bus: &mut TestBus, pc: u16, psw: u16, bc: u16) -> (u8, u8) {
        cpu.set_pc(pc);
        cpu.set_psw(psw);
        cpu.set_bc(bc);
        cpu.step(bus);
        (cpu.a(), cpu.flags())
    }

    // ---- registers ----

    #[test]
    fn power_on_and_reset() {
        let cpu = Cpu::new();
        assert_eq!((cpu.pc(), cpu.sp(), cpu.psw()), (0, 0, 0x0002));
        assert_eq!((cpu.bc(), cpu.de(), cpu.hl()), (0, 0, 0));
        assert!(!cpu.inte() && !cpu.halted());
        assert_eq!(cpu, Cpu::default());

        // MVI A,0x12; LXI B,0x3456; EI; HLT
        let (mut cpu, mut bus) = machine(&[0x3e, 0x12, 0x01, 0x56, 0x34, 0xfb, 0x76]);
        run(&mut cpu, &mut bus, 6);
        assert!(cpu.halted() && cpu.inte());
        assert_eq!(cpu.pc(), 6, "on the HLT");
        cpu.reset();
        assert_eq!((cpu.pc(), cpu.inte(), cpu.halted()), (0, false, false));
        assert_eq!((cpu.a(), cpu.bc(), cpu.sp()), (0x12, 0x3456, 0xf000));
    }

    #[test]
    fn moves_and_loads() {
        let (mut cpu, mut bus) = machine(&[
            0x01, 0x02, 0x01, // LXI B,0x0102
            0x11, 0x04, 0x03, // LXI D,0x0304
            0x21, 0x00, 0x40, // LXI H,0x4000
            0x31, 0x00, 0xe0, // LXI SP,0xe000
            0x3e, 0x5a, // MVI A,0x5a
            0x36, 0xa5, // MVI M,0xa5
            0x46, // MOV B,M
            0x77, // MOV M,A
            0x4f, // MOV C,A
            0x02, // STAX B (0xa55a)
            0x12, // STAX D (0x0304)
            0x32, 0x10, 0x40, // STA 0x4010
            0x3a, 0x00, 0x40, // LDA 0x4000
            0x22, 0x20, 0x40, // SHLD 0x4020
            0x2a, 0x10, 0x40, // LHLD 0x4010
            0x0a, // LDAX B
            0x1a, // LDAX D
            0x7d, // MOV A,L
            0xeb, // XCHG
            0xf9, // SPHL
        ]);
        run(&mut cpu, &mut bus, 5);
        assert_eq!(
            (cpu.bc(), cpu.de(), cpu.hl(), cpu.sp(), cpu.a()),
            (0x0102, 0x0304, 0x4000, 0xe000, 0x5a)
        );
        assert_eq!(
            (cpu.b(), cpu.c(), cpu.d(), cpu.e(), cpu.h(), cpu.l()),
            (1, 2, 3, 4, 0x40, 0)
        );
        run(&mut cpu, &mut bus, 6);
        assert_eq!((cpu.bc(), bus.memory[0x4000]), (0xa55a, 0x5a));
        assert_eq!((bus.memory[0xa55a], bus.memory[0x0304]), (0x5a, 0x5a));
        run(&mut cpu, &mut bus, 4);
        assert_eq!(bus.memory[0x4010], 0x5a);
        assert_eq!((bus.word(0x4020), cpu.hl()), (0x4000, 0x005a));
        run(&mut cpu, &mut bus, 3);
        assert_eq!(cpu.a(), 0x5a);
        run(&mut cpu, &mut bus, 2);
        assert_eq!((cpu.de(), cpu.hl(), cpu.sp()), (0x005a, 0x0304, 0x0304));
    }

    // ---- arithmetic and logic against the references ----

    #[test]
    fn alu_on_registers_matches_the_reference() {
        let mut bus = TestBus::new();
        let mut cpu = Cpu::new();
        for operation in 0..8u8 {
            // ADD B ... CMP B
            bus.memory[0] = 0x80 | (operation << 3);
            for a in 0..=255u8 {
                for v in 0..=255u8 {
                    for f in [0x00, CARRY, 0xfe, 0xff] {
                        let psw = u16::from_be_bytes([a, f]);
                        let got = alu_step(&mut cpu, &mut bus, 0, psw, u16::from(v) << 8);
                        let want = reference_alu(operation, a, v, f & CARRY != 0);
                        assert_eq!(got, want, "op {operation} a {a:#04x} v {v:#04x} f {f:#04x}");
                    }
                }
            }
        }
    }

    #[test]
    fn alu_on_immediates_memory_and_a() {
        let mut bus = TestBus::new();
        let mut cpu = Cpu::new();
        let mut seed = 3u32;
        for operation in 0..8u8 {
            bus.memory[0] = 0xc6 | (operation << 3); // ADI ... CPI
            bus.memory[2] = 0x86 | (operation << 3); // ADD M ... CMP M
            bus.memory[3] = 0x87 | (operation << 3); // ADD A ... CMP A
            for _ in 0..20_000 {
                seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
                let [a, v, f, _] = seed.to_be_bytes();
                let carry = f & CARRY != 0;
                let psw = u16::from_be_bytes([a, f]);
                bus.memory[1] = v;
                let want = reference_alu(operation, a, v, carry);
                assert_eq!(alu_step(&mut cpu, &mut bus, 0, psw, 0), want);
                cpu.set_hl(0x8000 | u16::from(v));
                bus.memory[0x8000 | usize::from(v)] = v;
                assert_eq!(alu_step(&mut cpu, &mut bus, 2, psw, 0), want);
                let want = reference_alu(operation, a, a, carry);
                assert_eq!(alu_step(&mut cpu, &mut bus, 3, psw, 0), want);
            }
        }
    }

    #[test]
    fn inr_and_dcr_match_the_reference() {
        let mut bus = TestBus::new();
        let mut cpu = Cpu::new();
        bus.load(0, &[0x04, 0x05]); // INR B; DCR B
        for v in 0..=255u8 {
            for f in [0x00, 0xff] {
                let psw = u16::from(f);
                let bc = u16::from(v) << 8;
                alu_step(&mut cpu, &mut bus, 0, psw, bc);
                let r = v.wrapping_add(1);
                let mut want = szp(r) | (f & CARRY);
                if (v & 15) + 1 > 15 {
                    want |= AUX_CARRY;
                }
                assert_eq!((cpu.b(), cpu.flags()), (r, want), "INR {v:#04x}");
                alu_step(&mut cpu, &mut bus, 1, psw, bc);
                let r = v.wrapping_sub(1);
                // DCR adds 0xff: a carry out of bit 3 unless the low nibble is 0.
                let mut want = szp(r) | (f & CARRY);
                if (v & 15) + 15 > 15 {
                    want |= AUX_CARRY;
                }
                assert_eq!((cpu.b(), cpu.flags()), (r, want), "DCR {v:#04x}");
            }
        }
        // INR M; DCR M; INR A
        let (mut cpu, mut bus) = machine(&[0x21, 0x00, 0x40, 0x34, 0x34, 0x35, 0x3c]);
        bus.memory[0x4000] = 0xff;
        run(&mut cpu, &mut bus, 5);
        assert_eq!((bus.memory[0x4000], cpu.a()), (0x00, 0x01));
    }

    #[test]
    fn daa_matches_the_reference() {
        let mut bus = TestBus::new();
        let mut cpu = Cpu::new();
        bus.memory[0] = 0x27;
        for a in 0..=255u8 {
            for f in [0x00, CARRY, AUX_CARRY, CARRY | AUX_CARRY] {
                for junk in [0, SIGN | ZERO | PARITY] {
                    let psw = u16::from_be_bytes([a, f | junk]);
                    let got = alu_step(&mut cpu, &mut bus, 0, psw, 0);
                    assert_eq!(got, reference_daa(a, f), "DAA {a:#04x} f {f:#04x}");
                }
            }
        }
        // Decimal sums with ADD and DAA.
        bus.load(0, &[0x80, 0x27]);
        let bcd = |n: u32| (n / 10 * 16 + n % 10) as u8;
        for x in 0..100 {
            for y in 0..100 {
                cpu.set_pc(0);
                cpu.set_psw(u16::from(bcd(x)) << 8);
                cpu.set_bc(u16::from(bcd(y)) << 8);
                run(&mut cpu, &mut bus, 2);
                assert_eq!(cpu.a(), bcd((x + y) % 100));
                assert_eq!(cpu.flags() & CARRY != 0, x + y >= 100);
            }
        }
    }

    #[test]
    fn rotations_and_carry() {
        let mut bus = TestBus::new();
        let mut cpu = Cpu::new();
        // RLC, RRC, RAL, RAR, STC, CMC, CMA
        bus.load(0, &[0x07, 0x0f, 0x17, 0x1f, 0x37, 0x3f, 0x2f]);
        for a in 0..=255u8 {
            for f in [0x00, 0xff] {
                let psw = u16::from_be_bytes([a, f]);
                let c = f & CARRY;
                let kept = (f & !CARRY & !0x28) | ALWAYS_SET;
                let cases = [
                    (a.rotate_left(1), a >> 7),
                    (a.rotate_right(1), a & 1),
                    ((a << 1) | c, a >> 7),
                    ((a >> 1) | (c << 7), a & 1),
                    (a, 1),
                    (a, c ^ 1),
                ];
                for (pc, (r, carry)) in cases.into_iter().enumerate() {
                    let got = alu_step(&mut cpu, &mut bus, pc as u16, psw, 0);
                    assert_eq!(got, (r, kept | carry), "{pc} a {a:#04x} f {f:#04x}");
                }
                let got = alu_step(&mut cpu, &mut bus, 6, psw, 0);
                assert_eq!(got, (!a, kept | c), "CMA leaves the flags");
            }
        }
    }

    #[test]
    fn dad_sets_the_carry_alone() {
        let (mut cpu, mut bus) = machine(&[0x09, 0x19, 0x29, 0x39]);
        cpu.set_hl(0x8000);
        cpu.set_bc(0x8000);
        cpu.set_de(0x1234);
        cpu.set_psw(0x00d6);
        run(&mut cpu, &mut bus, 1);
        assert_eq!((cpu.hl(), cpu.flags()), (0x0000, 0xd7));
        run(&mut cpu, &mut bus, 1);
        assert_eq!((cpu.hl(), cpu.flags()), (0x1234, 0xd6));
        run(&mut cpu, &mut bus, 2);
        // DAD H, then DAD SP: 0x2468 + 0xf000 carries out.
        assert_eq!((cpu.hl(), cpu.flags()), (0x1468, 0xd7));
    }

    #[test]
    fn the_psw_keeps_bits_1_3_and_5() {
        // POP PSW of 0xffff, PUSH PSW: the 8080's bits 1, 3 and 5 as they are.
        let (mut cpu, mut bus) = machine(&[0xf1, 0xf5, 0xf1, 0xf5]);
        bus.load(0xf000, &[0xff, 0xff]);
        run(&mut cpu, &mut bus, 2);
        assert_eq!((cpu.psw(), bus.word(0xf000)), (0xffd7, 0xffd7));
        bus.load(0xf000, &[0x00, 0x00]);
        run(&mut cpu, &mut bus, 2);
        assert_eq!(bus.word(0xf000), 0x0002);
    }

    // ---- clock cycles ----

    /// MAME's 8080 table: the states of each opcode, conditional CALLs and RETs not taken.
    const CYCLES: [u8; 256] = [
        4, 10, 7, 5, 5, 5, 7, 4, 4, 10, 7, 5, 5, 5, 7, 4, // 0x
        4, 10, 7, 5, 5, 5, 7, 4, 4, 10, 7, 5, 5, 5, 7, 4, // 1x
        4, 10, 16, 5, 5, 5, 7, 4, 4, 10, 16, 5, 5, 5, 7, 4, // 2x
        4, 10, 13, 5, 10, 10, 10, 4, 4, 10, 13, 5, 5, 5, 7, 4, // 3x
        5, 5, 5, 5, 5, 5, 7, 5, 5, 5, 5, 5, 5, 5, 7, 5, // 4x
        5, 5, 5, 5, 5, 5, 7, 5, 5, 5, 5, 5, 5, 5, 7, 5, // 5x
        5, 5, 5, 5, 5, 5, 7, 5, 5, 5, 5, 5, 5, 5, 7, 5, // 6x
        7, 7, 7, 7, 7, 7, 7, 7, 5, 5, 5, 5, 5, 5, 7, 5, // 7x
        4, 4, 4, 4, 4, 4, 7, 4, 4, 4, 4, 4, 4, 4, 7, 4, // 8x
        4, 4, 4, 4, 4, 4, 7, 4, 4, 4, 4, 4, 4, 4, 7, 4, // 9x
        4, 4, 4, 4, 4, 4, 7, 4, 4, 4, 4, 4, 4, 4, 7, 4, // Ax
        4, 4, 4, 4, 4, 4, 7, 4, 4, 4, 4, 4, 4, 4, 7, 4, // Bx
        5, 10, 10, 10, 11, 11, 7, 11, 5, 10, 10, 10, 11, 11, 7, 11, // Cx
        5, 10, 10, 10, 11, 11, 7, 11, 5, 10, 10, 10, 11, 11, 7, 11, // Dx
        5, 10, 10, 18, 11, 11, 7, 11, 5, 5, 10, 4, 11, 11, 7, 11, // Ex
        5, 10, 10, 4, 11, 11, 7, 11, 5, 5, 10, 4, 11, 11, 7, 11, // Fx
    ];

    /// The states a taken condition adds: 6 for a RET or a CALL (CALL and its copies are
    /// always taken).
    fn taken_extra(op: u8, f: u8) -> u32 {
        let cc = (op >> 3) & 7;
        let flag = [ZERO, CARRY, PARITY, SIGN][usize::from(cc >> 1)];
        let holds = (f & flag != 0) == (cc & 1 != 0);
        match op & 0xc7 {
            0xc0 | 0xc4 if holds => 6,
            _ if matches!(op, 0xcd | 0xdd | 0xed | 0xfd) => 6,
            _ => 0,
        }
    }

    #[test]
    fn opcode_cycles() {
        let mut total = 0;
        for op in 0..=255u8 {
            for f in [ALWAYS_SET, ALL] {
                let mut bus = TestBus::new();
                bus.load(0x1000, &[op, 0x00, 0x20]);
                let mut cpu = Cpu::new();
                cpu.set_pc(0x1000);
                cpu.set_sp(0x8000);
                cpu.set_psw(u16::from(f));
                cpu.set_hl(0x4000);
                let clocks = cpu.step(&mut bus);
                let want = u32::from(CYCLES[usize::from(op)]) + taken_extra(op, f);
                assert_eq!(clocks, want, "{op:#04x} f {f:#04x}");
                assert_eq!(cpu.cycles(), u64::from(clocks));
                total += clocks;
            }
        }
        assert_eq!(total, 3402);
    }

    #[test]
    fn undocumented_opcodes() {
        // 08, 10, 18, 20, 28, 30, 38: NOPs.
        for op in [0x08, 0x10, 0x18, 0x20, 0x28, 0x30, 0x38] {
            let (mut cpu, mut bus) = machine(&[op]);
            let before = cpu.clone();
            assert_eq!(cpu.step(&mut bus), 4);
            assert_eq!(cpu.pc(), 1);
            assert_eq!((cpu.psw(), cpu.hl(), cpu.de()), (before.psw(), 0, 0));
        }
        // CB: JMP; DD, ED, FD: CALL; D9: RET.
        for op in [0xcd, 0xdd, 0xed, 0xfd] {
            let (mut cpu, mut bus) = machine(&[0xcb, 0x00, 0x10]);
            bus.load(0x1000, &[op, 0x00, 0x20]);
            bus.load(0x2000, &[0xd9]);
            assert_eq!(cpu.step(&mut bus), 10);
            assert_eq!(cpu.pc(), 0x1000);
            assert_eq!(cpu.step(&mut bus), 17);
            assert_eq!((cpu.pc(), bus.word(cpu.sp())), (0x2000, 0x1003));
            assert_eq!(cpu.step(&mut bus), 10);
            assert_eq!((cpu.pc(), cpu.sp()), (0x1003, 0xf000));
        }
    }

    // ---- jumps, calls, the stack ----

    #[test]
    fn conditions() {
        // JZ, JNZ, JC, JNC, JPE, JPO, JM, JP after each flag alone.
        for (cc, flag) in [(0u8, ZERO), (2, CARRY), (4, PARITY), (6, SIGN)] {
            for set in [false, true] {
                let f = ALWAYS_SET | if set { flag } else { 0 };
                for (op, taken) in [(0xc2 | cc << 3, !set), (0xca | cc << 3, set)] {
                    let (mut cpu, mut bus) = machine(&[op, 0x00, 0x20]);
                    cpu.set_psw(u16::from(f));
                    cpu.step(&mut bus);
                    assert_eq!(
                        cpu.pc(),
                        if taken { 0x2000 } else { 3 },
                        "{op:#04x} {f:#04x}"
                    );
                    // The call and the return of the same condition.
                    let (mut cpu, mut bus) = machine(&[op + 2, 0x00, 0x20]);
                    bus.load(0x2000, &[op - 2]);
                    cpu.set_psw(u16::from(f));
                    cpu.step(&mut bus);
                    assert_eq!(cpu.pc(), if taken { 0x2000 } else { 3 });
                    if taken {
                        assert_eq!(cpu.step(&mut bus), 11);
                        assert_eq!((cpu.pc(), cpu.sp()), (3, 0xf000));
                    }
                }
            }
        }
    }

    #[test]
    fn stack_and_exchanges() {
        let (mut cpu, mut bus) = machine(&[
            0xc5, // PUSH B
            0xd5, // PUSH D
            0xe5, // PUSH H
            0xf5, // PUSH PSW
            0xe1, // POP H
            0xc1, // POP B
            0xd1, // POP D
            0xe3, // XTHL
            0xe9, // PCHL
        ]);
        cpu.set_bc(0x1122);
        cpu.set_de(0x3344);
        cpu.set_hl(0x5566);
        cpu.set_psw(0x77d7);
        run(&mut cpu, &mut bus, 4);
        assert_eq!(cpu.sp(), 0xeff8);
        run(&mut cpu, &mut bus, 3);
        assert_eq!((cpu.hl(), cpu.bc(), cpu.de()), (0x77d7, 0x5566, 0x3344));
        // XTHL: H and L with the word at SP (B's push, 0x1122).
        assert_eq!(cpu.step(&mut bus), 18);
        assert_eq!(
            (cpu.hl(), bus.word(0xeffe), cpu.sp()),
            (0x1122, 0x77d7, 0xeffe)
        );
        assert_eq!(cpu.step(&mut bus), 5);
        assert_eq!(cpu.pc(), 0x1122);
        // RST 5; RET
        let (mut cpu, mut bus) = machine(&[0xef]);
        bus.load(0x28, &[0xc9]);
        assert_eq!(cpu.step(&mut bus), 11);
        assert_eq!((cpu.pc(), bus.word(cpu.sp())), (0x28, 1));
        assert_eq!(cpu.step(&mut bus), 10);
        assert_eq!((cpu.pc(), cpu.sp()), (1, 0xf000));
    }

    #[test]
    fn io_ports_put_the_number_on_both_halves() {
        // MVI A,0x12; OUT 0x34; IN 0x56
        let (mut cpu, mut bus) = machine(&[0x3e, 0x12, 0xd3, 0x34, 0xdb, 0x56]);
        bus.inputs.push_back(0x9a);
        assert_eq!(run(&mut cpu, &mut bus, 3), 7 + 10 + 10);
        assert_eq!(bus.outputs, [(0x3434, 0x12)]);
        assert_eq!((bus.input_ports[0], cpu.a()), (0x5656, 0x9a));
    }

    // ---- interrupts ----

    /// `main` at 0x0100 (SP 0xf000), RST 1's routine at 0x0008 (INR D; EI; RET), RST 7's at
    /// 0x0038 (INR E; EI; RET).
    fn interrupt_machine(main: &[u8]) -> (Cpu, TestBus) {
        let mut bus = TestBus::new();
        bus.load(0x0008, &[0x14, 0xfb, 0xc9]);
        bus.load(0x0038, &[0x1c, 0xfb, 0xc9]);
        bus.load(0x0100, main);
        let mut cpu = Cpu::new();
        cpu.set_pc(0x0100);
        cpu.set_sp(0xf000);
        (cpu, bus)
    }

    #[test]
    fn interrupt_runs_the_rst_on_the_bus_after_the_ei_delay() {
        // NOP; EI; NOP; NOP
        let (mut cpu, mut bus) = interrupt_machine(&[0x00, 0xfb, 0x00, 0x00]);
        cpu.set_irq(true);
        bus.vectors.push_back(0xcf); // RST 1
        run(&mut cpu, &mut bus, 2);
        assert!(cpu.inte());
        assert_eq!(bus.acks, 0, "not while disabled");
        assert_eq!(cpu.step(&mut bus), 4, "the instruction after EI runs first");
        assert_eq!(cpu.pc(), 0x0103);
        assert_eq!(cpu.step(&mut bus), 11);
        assert_eq!(
            (cpu.pc(), bus.word(cpu.sp()), cpu.inte()),
            (0x0008, 0x0103, false)
        );
        assert_eq!(bus.acks, 1);
        // INR D; EI; RET: the line still asserted, the next interrupt right after RET (RST 7:
        // nothing on the bus).
        run(&mut cpu, &mut bus, 3);
        assert_eq!((cpu.pc(), cpu.d()), (0x0103, 1));
        assert_eq!(cpu.step(&mut bus), 11);
        assert_eq!(cpu.pc(), 0x0038);
        cpu.set_irq(false);
        run(&mut cpu, &mut bus, 4);
        assert_eq!((cpu.pc(), cpu.e()), (0x0104, 1));
    }

    #[test]
    fn interrupt_runs_a_call_on_the_bus() {
        let (mut cpu, mut bus) = interrupt_machine(&[0xfb, 0x00, 0x00]);
        run(&mut cpu, &mut bus, 2);
        cpu.hold_irq();
        bus.vectors.extend([0xcd, 0x34, 0x12]);
        let pc = cpu.pc();
        assert_eq!(cpu.step(&mut bus), 17);
        assert_eq!((cpu.pc(), bus.word(cpu.sp()), bus.acks), (0x1234, pc, 3));
        // The line dropped at the acknowledge; DI blocks the next.
        cpu.set_pc(0x0100);
        bus.load(0x0100, &[0xfb, 0xf3, 0x00, 0x00]);
        run(&mut cpu, &mut bus, 2);
        cpu.set_irq(true);
        assert_eq!(run(&mut cpu, &mut bus, 2), 8);
        assert_eq!((cpu.pc(), bus.acks), (0x0104, 3));
    }

    #[test]
    fn halt_until_an_interrupt() {
        // EI; HLT; INR A
        let (mut cpu, mut bus) = interrupt_machine(&[0xfb, 0x76, 0x3c]);
        run(&mut cpu, &mut bus, 2);
        assert!(cpu.halted());
        assert_eq!(cpu.pc(), 0x0101);
        let fetches = bus.fetches;
        for _ in 0..5 {
            assert_eq!(cpu.step(&mut bus), 7, "HLT again");
        }
        assert_eq!((cpu.pc(), bus.fetches - fetches, cpu.a()), (0x0101, 5, 0));
        cpu.hold_irq();
        assert_eq!(cpu.step(&mut bus), 11);
        assert!(!cpu.halted());
        assert_eq!((cpu.pc(), bus.word(cpu.sp())), (0x0038, 0x0102));
        run(&mut cpu, &mut bus, 4);
        assert_eq!((cpu.pc(), cpu.a()), (0x0103, 1));
    }

    // ---- programs ----

    #[test]
    fn program_bcd_counter() {
        // LXI H,0x4000; XRA A; loop: MOV M,A; INX H; ADI 1; DAA; JNC loop; HLT
        let (mut cpu, mut bus) = machine(&[
            0x21, 0x00, 0x40, 0xaf, 0x77, 0x23, 0xc6, 0x01, 0x27, 0xd2, 0x04, 0x00, 0x76,
        ]);
        run_until(&mut cpu, &mut bus, 0x0c);
        cpu.step(&mut bus);
        for n in 0..100usize {
            assert_eq!(bus.memory[0x4000 + n], (n / 10 * 16 + n % 10) as u8);
        }
        assert_eq!((cpu.a(), cpu.hl()), (0x00, 0x4064));
        assert!(cpu.halted());
    }

    #[test]
    fn program_multiply() {
        // HL = DE × A (8 × 16 → 16 bits): LXI H,0; MVI B,8; loop: DAD H; RAL; JNC skip;
        // DAD D; skip: DCR B; JNZ loop; HLT
        let code = [
            0x21, 0x00, 0x00, 0x06, 0x08, 0x29, 0x17, 0xd2, 0x0c, 0x00, 0x19, 0x00, 0x05, 0xc2,
            0x05, 0x00, 0x76,
        ];
        for (a, de) in [
            (0u8, 0u16),
            (1, 1),
            (13, 17),
            (255, 255),
            (200, 300),
            (7, 9000),
        ] {
            let (mut cpu, mut bus) = machine(&code);
            cpu.set_psw(u16::from(a) << 8);
            cpu.set_de(de);
            run_until(&mut cpu, &mut bus, 0x10);
            assert_eq!(cpu.hl(), u16::from(a).wrapping_mul(de), "{a} × {de}");
        }
    }

    #[test]
    fn program_block_copy() {
        // LXI H,0x4000; LXI D,0x5000; MVI C,0; loop: MOV A,M; STAX D; INX H; INX D; DCR C;
        // JNZ loop; HLT
        let (mut cpu, mut bus) = machine(&[
            0x21, 0x00, 0x40, 0x11, 0x00, 0x50, 0x0e, 0x00, 0x7e, 0x12, 0x23, 0x13, 0x0d, 0xc2,
            0x08, 0x00, 0x76,
        ]);
        for i in 0..256 {
            bus.memory[0x4000 + i] = (i * 13) as u8;
        }
        let clocks = run_until(&mut cpu, &mut bus, 0x10);
        assert_eq!(bus.memory[0x4000..0x4100], bus.memory[0x5000..0x5100]);
        assert_eq!(clocks, 10 + 10 + 7 + 256 * (7 + 7 + 5 + 5 + 5 + 10));
    }

    #[test]
    fn snapshots_by_clone() {
        let code = [
            0x21, 0x00, 0x40, 0xaf, 0x77, 0x23, 0xc6, 0x01, 0x27, 0xd2, 0x04, 0x00, 0x76,
        ];
        let (mut cpu, mut bus) = machine(&code);
        run(&mut cpu, &mut bus, 100);
        let snapshot = cpu.clone();
        let memory = bus.memory.clone();
        assert_eq!(snapshot, cpu);
        run(&mut cpu, &mut bus, 300);
        let mut again = snapshot.clone();
        let mut bus2 = TestBus::new();
        bus2.memory = memory;
        run(&mut again, &mut bus2, 300);
        assert_eq!(again, cpu);
        assert_eq!(bus2.memory, bus.memory);
        assert_ne!(snapshot, cpu);
    }

    // ---- the CP/M exercisers, on request ----

    /// Runs a CP/M program (`.COM`) with BDOS functions 2 and 9 on the console: its output and
    /// the instructions run.
    fn run_cpm(program: &[u8]) -> (String, u64) {
        let mut bus = TestBus::new();
        bus.load(0x0100, program);
        bus.memory[0x0000] = 0x76; // HLT on exit
        bus.memory[0x0005] = 0xc9; // BDOS: RET
        bus.memory[0x0006] = 0x00; // the TPA's top, for the exercisers' stack
        bus.memory[0x0007] = 0xf0;
        let mut cpu = Cpu::new();
        cpu.set_pc(0x0100);
        cpu.set_sp(0xf000);
        let mut output = String::new();
        let mut instructions = 0;
        while !cpu.halted() {
            if cpu.pc() == 0x0005 {
                match cpu.c() {
                    2 => output.push(char::from(cpu.e())),
                    9 => {
                        let mut address = cpu.de();
                        while bus.memory[usize::from(address)] != b'$' {
                            output.push(char::from(bus.memory[usize::from(address)]));
                            address = address.wrapping_add(1);
                        }
                    }
                    _ => {}
                }
            }
            cpu.step(&mut bus);
            instructions += 1;
        }
        (output, instructions)
    }

    /// `I8080_TESTS=dir cargo test --release -p femtochess-retro --lib cpu::i8080 --
    /// --ignored --nocapture`: the usual 8080 test programs (TST8080.COM, 8080PRE.COM,
    /// CPUTEST.COM, 8080EXM.COM) from a directory, never from the repository.
    #[test]
    #[ignore = "needs the CP/M exercisers (#271)"]
    fn measure_cpm_exercisers() {
        let Ok(dir) = std::env::var("I8080_TESTS") else {
            println!("I8080_TESTS not set");
            return;
        };
        for name in ["TST8080.COM", "8080PRE.COM", "CPUTEST.COM", "8080EXM.COM"] {
            let path = std::path::Path::new(&dir).join(name);
            let Ok(program) = std::fs::read(&path) else {
                println!("{name}: not found");
                continue;
            };
            let start = std::time::Instant::now();
            let (output, instructions) = run_cpm(&program);
            println!("{output}");
            println!(
                "{name}: {instructions} instructions in {:?}",
                start.elapsed()
            );
            assert!(
                !output.contains("ERROR") && !output.contains("FAILED"),
                "{name}"
            );
        }
    }

    /// Instructions per second on this machine (`--ignored --nocapture`, in release).
    #[test]
    #[ignore = "a measure, read by hand"]
    fn measure_speed() {
        // The multiply loop, over and over.
        let (mut cpu, mut bus) = machine(&[
            0x21, 0x00, 0x00, 0x06, 0x08, 0x29, 0x17, 0xd2, 0x0c, 0x00, 0x19, 0x00, 0x05, 0xc2,
            0x05, 0x00, 0x3c, 0xc3, 0x00, 0x00,
        ]);
        cpu.set_de(0x1234);
        let steps = 50_000_000u64;
        let start = std::time::Instant::now();
        for _ in 0..steps {
            cpu.step(&mut bus);
        }
        let seconds = start.elapsed().as_secs_f64();
        println!(
            "8080: {:.1} M instructions/s, {:.0} MHz of 8080 clock",
            steps as f64 / seconds / 1e6,
            cpu.cycles() as f64 / seconds / 1e6
        );
    }
}
