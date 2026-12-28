//! The Fairchild F8: the 3850 CPU, and the timer and interrupt logic of the support chips around
//! it (the 3853 SMI, the 38T56 inside the 3870 microcontroller), for the chess
//! computers built on them: Applied Concepts' Boris and Boris Diplomat, DataCash's CompuChess,
//! Conic's Computer Chess, SciSys's Chess Partner 2000, Delta-1, Executive Chess and Chess
//! Traveler, Novag's Micro Chess, Tryom's Electronic Chess. Follows MAME's
//! `src/devices/cpu/f8/f8.cpp` and `src/devices/machine/f3853.cpp` (BSD-3-Clause, copyright
//! Juergen Buchmueller, and Wilbert Pol and hap).
//!
//! - [`Cpu`]: the 3850's accumulator, status register W, ISAR and 64-byte scratchpad, and the
//!   memory pointers PC0, PC1, DC0 and DC1. These live in the support chips, each keeping its own
//!   copy in step through the ROMC lines; the core keeps the one copy, as MAME does (a 3851 has no
//!   DC1 and ignores `XDC`: not modelled, as in MAME).
//! - [`Bus`]: the machine around it: program memory (a 3851's mask ROM is part of it), the I/O
//!   ports, and the interrupt request with the vector of the device that makes it.
//! - [`Timer`]: the timer, interrupt control and vector of a 3853 or a 38T56.
//!
//! The clock is the CPU's Φ, as in MAME: a short machine cycle is 4 clock cycles, a long one 6. A
//! machine runs the pair like this, its timer clocked with the cycles of each step:
//!
//! ```text
//! let cycles = cpu.step(&mut io);
//! io.timer.clock(cycles);
//! ```
//!
//! with `io.interrupt()` returning `self.timer.acknowledge()`, and the timer's four ports routed
//! to [`Timer::read`] and [`Timer::write`] (0x0C to 0x0F for a 3853 in the chess machines, 4 to 7
//! for a 3870's 38T56, whose ports 4 and 5 are its I/O ports A and B, the machine's own).

use super::Halt;

pub use peripherals::{Chip, Timer};

mod exec;
mod peripherals;

/// The status register's sign flag: set when the result's bit 7 is clear (a positive result).
pub(crate) const SIGN: u8 = 0x01;
/// The status register's carry flag.
pub(crate) const CARRY: u8 = 0x02;
/// The status register's zero flag.
pub const ZERO: u8 = 0x04;
/// The status register's overflow flag.
pub(crate) const OVERFLOW: u8 = 0x08;
/// The status register's interrupt control bit: interrupts are taken while it is set.
pub(crate) const ICB: u8 = 0x10;

/// A short machine cycle, in clock cycles.
const SHORT: u32 = 4;
/// A long machine cycle, in clock cycles.
const LONG: u32 = 6;

/// The scratchpad registers with names.
const J: usize = 9;
const H: usize = 10;
const K: usize = 12;
const Q: usize = 14;

/// What the CPU sees of its machine. The calls are monomorphised: a machine's bus is a plain
/// struct, its devices fields of it.
pub trait Bus {
    /// Reads program memory: ROM (a 3851's mask ROM among it), RAM, devices.
    fn read(&mut self, address: u16) -> u8;

    /// Writes program memory.
    fn write(&mut self, address: u16, value: u8);

    /// Reads an I/O port (`IN`, `INS`): 0 and 1 are the 3850's own, the others the support
    /// chips'.
    fn port_read(&mut self, port: u8) -> u8;

    /// Writes an I/O port (`OUT`, `OUTS`).
    fn port_write(&mut self, port: u8, value: u8);

    /// Acknowledges the interrupt request, if a device makes one: returns the vector the device
    /// supplies, the device dropping its request. Asked at the end of an instruction when the ICB
    /// is set and the instruction is not a privileged one; the CPU then always takes it. A machine
    /// with a [`Timer`] returns its [`Timer::acknowledge`].
    fn interrupt(&mut self) -> Option<u16> {
        None
    }
}

/// The 3850 CPU, with the memory pointers of its support chips.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cpu {
    /// The accumulator.
    pub a: u8,
    /// The status register W: [`SIGN`], [`CARRY`], [`ZERO`], [`OVERFLOW`], [`ICB`].
    pub w: u8,
    /// The indirect scratchpad address register, 6 bits: an octal bank (upper 3) and a register
    /// in it (lower 3).
    pub(crate) isar: u8,
    /// The scratchpad: r0 to r8, J (r9), H (r10, r11), K (r12, r13), Q (r14, r15), the rest
    /// reached through the ISAR only.
    pub(crate) scratchpad: [u8; 64],
    /// The program counter.
    pub(crate) pc0: u16,
    /// The stack register: the return address of a call or an interrupt.
    pub(crate) pc1: u16,
    /// The data counter.
    pub(crate) dc0: u16,
    /// The auxiliary data counter.
    pub(crate) dc1: u16,
    /// The clock cycles run since power-on.
    pub cycles: u64,
    /// Where an undefined opcode last ran (as a no-operation, as in MAME): a crashed program's
    /// sign.
    pub illegal: Option<u16>,
}

impl Default for Cpu {
    fn default() -> Cpu {
        Cpu::new()
    }
}

impl Cpu {
    /// The program address on the next instruction fetch.
    pub fn program_counter(&self) -> u16 {
        self.pc0
    }

    /// Start a cartridge after the console has recognised its header.
    pub fn at_entry(entry: u16) -> Self {
        Self {
            pc0: entry,
            ..Self::new()
        }
    }

    /// The CPU at power-on: every register clear (MAME's choice).
    pub fn new() -> Cpu {
        Cpu {
            a: 0,
            w: 0,
            isar: 0,
            scratchpad: [0; 64],
            pc0: 0,
            pc1: 0,
            dc0: 0,
            dc1: 0,
            cycles: 0,
            illegal: None,
        }
    }

    /// The reset line: PC0 goes to PC1 and restarts at 0, interrupts are disabled; the other
    /// registers keep their contents.
    pub fn reset(&mut self) {
        self.pc1 = self.pc0;
        self.pc0 = 0;
        self.w &= !ICB;
    }
}

impl<B: Bus> super::Cpu<B> for Cpu {
    #[inline(always)]
    fn step(&mut self, bus: &mut B) -> Result<u32, Halt> {
        Ok(Cpu::step(self, bus))
    }
}

#[cfg(test)]
mod tests;
