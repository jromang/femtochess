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

use super::Halt;

mod exec;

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
impl<B: Bus> super::Cpu<B> for Cpu {
    #[inline(always)]
    fn step(&mut self, bus: &mut B) -> Result<u32, Halt> {
        Ok(Cpu::step(self, bus))
    }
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
}

#[cfg(test)]
mod tests;
