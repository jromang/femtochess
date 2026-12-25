//! The Intel MCS-48 microcontrollers (8035, 8039, 8040, 8048, 8049, 8050) as MAME models them:
//! the CPU of the Fidelity Classic, Gambit, Mini Sensory and Eldorado, of Mattel's Computer Chess
//! and of the Novag Micro II. Follows MAME's `src/devices/cpu/mcs48/mcs48.cpp` (BSD-3-Clause,
//! copyright Dan Boris, Mirko Buffoni, Aaron Giles, Couriersud).
//!
//! - an accumulator, eight registers in two banks of internal RAM (0–7 and 24–31) and an
//!   eight-level stack (RAM 8–23: the PC and the PSW's upper nibble); 64, 128 or 256 bytes of
//!   RAM by part ([`Part`]);
//! - a 12-bit program counter that counts within its 2 KB bank: JMP and CALL take bit 11 from
//!   the memory bank flip-flop (SEL MB0, SEL MB1); conditional jumps, JMPP and MOVP stay in the
//!   page of the byte after their opcode, MOVP3 reads page 3;
//! - the PSW: carry, auxiliary carry, F0, the register bank and the stack pointer (F1 apart);
//! - a timer that counts every 32 machine cycles, or a counter of T1's falling edges; its
//!   overflow sets the flag JTF tests and, when enabled, interrupts (vector 7);
//! - the external interrupt INT, level-sensitive (vector 3), before the timer's; an interrupt
//!   runs in bank 0 and holds the others off until RETR;
//! - P1 and P2 quasi-bidirectional: the CPU reads the pins ANDed with its latch, and ANL and ORL
//!   change the latch; BUS reads and writes the pins as they are; MOVD, ANLD and ORLD talk to an
//!   8243 expander over P20–P23 and PROG;
//! - 15 clock cycles a machine cycle, one or two machine cycles an instruction.
//!
//! The machine supplies program memory, internal ROM and external memory alike, as its EA pin
//! decides ([`Bus::program_read`]). Not modelled: the UPI-41 and 8021/8022 variants, the clock
//! ENT0 CLK puts out on T0, single step and power down.

use super::Halt;
use exec::{CYCLES, next};

mod exec;
mod peripherals;

/// Clock cycles in a machine cycle: the crystal's frequency divided by 3, then by 5.
pub const CLOCKS_PER_CYCLE: u32 = 15;

const CARRY: u8 = 0x80;
const AUX_CARRY: u8 = 0x40;
const F0: u8 = 0x20;
const BANK: u8 = 0x10;
/// PSW bit 3: unused, it reads as 1.
const PSW_UNUSED: u8 = 0x08;

/// The timer/counter's modes.
const TIMER: u8 = 1;
const COUNTER: u8 = 2;

/// The timer counts every 32 machine cycles: its value sits above a 5-bit prescaler.
const TIMER_SHIFT: u32 = 5;
const PRESCALER_MASK: u16 = (1 << TIMER_SHIFT) - 1;
/// The timer's overflow, from 0xFF to 0.
const TIMER_WRAP: u16 = 0x100 << TIMER_SHIFT;

/// The 8243 expander's operations, as the CPU puts them on P22–P23.
const EXPANDER_READ: u8 = 0;
const EXPANDER_WRITE: u8 = 1;
const EXPANDER_OR: u8 = 2;
const EXPANDER_AND: u8 = 3;

/// The interrupt vectors.
const EXTERNAL_VECTOR: u16 = 0x003;
const TIMER_VECTOR: u16 = 0x007;

/// The parts of the family: they differ in internal RAM and ROM.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    /// No ROM, 64 bytes of RAM.
    I8035,
    /// 1 KB of ROM, 64 bytes of RAM.
    I8048,
    /// No ROM, 128 bytes of RAM.
    I8039,
    /// 2 KB of ROM, 128 bytes of RAM.
    I8049,
    /// No ROM, 256 bytes of RAM.
    I8040,
    /// 4 KB of ROM, 256 bytes of RAM.
    I8050,
}

impl Part {
    /// Bytes of internal RAM.
    pub fn ram_size(self) -> usize {
        match self {
            Part::I8035 | Part::I8048 => 64,
            Part::I8039 | Part::I8049 => 128,
            Part::I8040 | Part::I8050 => 256,
        }
    }

    /// Bytes of internal ROM (0: none). The machine reads it for the CPU, below this address
    /// while EA is low ([`Bus::program_read`]).
    pub fn rom_size(self) -> usize {
        match self {
            Part::I8035 | Part::I8039 | Part::I8040 => 0,
            Part::I8048 => 0x400,
            Part::I8049 => 0x800,
            Part::I8050 => 0x1000,
        }
    }
}

/// The ports the CPU reads and writes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Port {
    /// DB0–DB7, read and written as the pins are (INS, OUTL, ANL, ORL).
    Bus,
    /// P10–P17.
    P1,
    /// P20–P27; P20–P23 also carry the 8243 expander's transfers.
    P2,
}

/// The CPU's surroundings. Only program memory is required: the other reads default to 0xff
/// (nothing drives the lines) and T0 and T1 to low, the writes to nothing.
pub trait Bus {
    /// Program memory at a 12-bit address: internal ROM or external memory, as the machine's EA
    /// pin and the part's ROM size decide. MOVP, MOVP3 and JMPP read here too.
    fn program_read(&mut self, address: u16) -> u8;

    /// External data memory (MOVX A,@Rr).
    fn data_read(&mut self, _address: u8) -> u8 {
        0xff
    }

    /// External data memory (MOVX @Rr,A).
    fn data_write(&mut self, _address: u8, _value: u8) {}

    /// The pins of a port. The CPU ANDs those of P1 and P2 with its latch (a bit written 0 reads
    /// 0), and reads those of BUS as they are.
    fn port_read(&mut self, _port: Port) -> u8 {
        0xff
    }

    /// A port's new output: P1's or P2's latch (a bit at 1 is an input, pulled high), or the
    /// value put on BUS.
    fn port_write(&mut self, _port: Port, _value: u8) {}

    /// The T0 (0) or T1 (1) input: true when high.
    fn test(&mut self, _n: u8) -> bool {
        false
    }

    /// The PROG pin, the 8243 expander's strobe: the CPU puts the operation (0 read, 1 write,
    /// 2 OR, 3 AND, in P22–P23) and the port (0 to 3 for P4 to P7, in P20–P21) on P2, takes PROG
    /// low, transfers the data on P20–P23, then takes PROG high.
    fn prog_write(&mut self, _level: bool) {}
}

/// An MCS-48 CPU: its registers, internal RAM, timer and interrupt logic. A clone is a snapshot.
#[derive(Clone, Debug)]
pub struct Cpu {
    part: Part,
    pc: u16,
    /// The address of the last instruction, for the JNI case of the external interrupt.
    prev_pc: u16,
    a: u8,
    /// Carry, auxiliary carry, F0, register bank, then the stack pointer (bit 3 always clear).
    psw: u8,
    f1: bool,
    /// The memory bank flip-flop: 0 or 0x800.
    a11: u16,
    p1: u8,
    p2: u8,
    /// The timer/counter's value (bits 5 to 12) and its prescaler, the machine cycles towards
    /// its next count (bits 0 to 4): a count is a carry out of the prescaler, an overflow one out
    /// of bit 12.
    timer: u16,
    /// T1's last samples, a bit per machine cycle, for the counter.
    t1_history: u8,
    /// [`TIMER`], [`COUNTER`] or 0.
    timecount: u8,
    /// The INT line, asserted (low on the pin) or not.
    irq_line: bool,
    /// The last instruction was a JNI that did not jump.
    irq_polled: bool,
    irq_in_progress: bool,
    /// A timer overflow waits for its interrupt.
    timer_overflow: bool,
    /// The flag JTF tests and clears.
    timer_flag: bool,
    timer_irq_enabled: bool,
    external_irq_enabled: bool,
    ram: [u8; 256],
    /// Internal RAM's size less 1: addresses wrap around it.
    ram_mask: u8,
    /// The register bank's address in RAM: 0 or 24.
    bank: u8,
    /// Machine cycles run (cheaper to count than clock cycles).
    machine_cycles: u64,
}

impl Cpu {
    /// A part at power-on: registers and RAM cleared, then reset (without writing to the ports).
    pub fn new(part: Part) -> Cpu {
        let mut cpu = Cpu {
            part,
            pc: 0,
            prev_pc: 0,
            a: 0,
            psw: 0,
            f1: false,
            a11: 0,
            p1: 0xff,
            p2: 0xff,
            timer: 0,
            t1_history: 0,
            timecount: 0,
            irq_line: false,
            irq_polled: false,
            irq_in_progress: false,
            timer_overflow: false,
            timer_flag: false,
            timer_irq_enabled: false,
            external_irq_enabled: false,
            ram: [0; 256],
            ram_mask: (part.ram_size() - 1) as u8,
            bank: 0,
            machine_cycles: 0,
        };
        cpu.reset_state();
        cpu
    }

    /// The RESET pin: PC 0; the PSW cleared but for the carries (register bank 0, stack empty);
    /// F1 clear, memory bank 0, timer and counter stopped, interrupts disabled and none in
    /// progress. BUS floats and P1 and P2 turn to inputs: the bus sees 0xff written to each.
    /// The accumulator, the timer's value and RAM stay.
    pub fn reset<B: Bus>(&mut self, bus: &mut B) {
        self.reset_state();
        bus.port_write(Port::Bus, 0xff);
        bus.port_write(Port::P1, self.p1);
        bus.port_write(Port::P2, self.p2);
    }

    fn reset_state(&mut self) {
        self.pc = 0;
        self.psw &= CARRY | AUX_CARRY;
        self.update_bank();
        self.f1 = false;
        self.a11 = 0;
        self.timer_irq_enabled = false;
        self.external_irq_enabled = false;
        self.timecount = 0;
        self.timer_flag = false;
        self.irq_in_progress = false;
        self.timer_overflow = false;
        self.irq_polled = false;
        self.p1 = 0xff;
        self.p2 = 0xff;
    }

    /// Sets the INT line: true while it is asserted (low on the pin). The CPU takes the
    /// interrupt before its next instruction if it is enabled and none is in progress, and again
    /// after RETR while the line stays asserted.
    pub fn set_interrupt(&mut self, asserted: bool) {
        self.irq_line = asserted;
    }

    /// Runs one instruction, after taking a pending interrupt if any (2 machine cycles more), and
    /// returns the clock cycles it took. Always inlined: in the machine's loop, the step saves and
    /// restores no host registers; each call site is a copy of the core, so a machine calls it
    /// from its loop only.
    #[inline(always)]
    pub fn step<B: Bus>(&mut self, bus: &mut B) -> u32 {
        let mut count = 0;
        if !self.irq_in_progress {
            if self.irq_line && self.external_irq_enabled {
                self.burn(bus, 2);
                count = 2;
                self.irq_in_progress = true;
                // A JNI that just missed the line jumps after all (as MAME does).
                if self.irq_polled {
                    self.pc = next(self.prev_pc);
                    self.jump_if(bus, true);
                }
                self.call(EXTERNAL_VECTOR);
            } else if self.timer_overflow && self.timer_irq_enabled {
                self.burn(bus, 2);
                count = 2;
                self.irq_in_progress = true;
                self.call(TIMER_VECTOR);
                self.timer_overflow = false;
            }
        }
        self.irq_polled = false;
        self.prev_pc = self.pc;
        let op = self.fetch(bus);
        // The instruction's machine cycles go by first, as in MAME: the timer they advance is
        // what the instruction sees (JTF, MOV A,T).
        let cycles = CYCLES[usize::from(op)];
        self.burn(bus, cycles);
        self.execute(bus, op);
        u32::from(count + cycles) * CLOCKS_PER_CYCLE
    }

    /// Clock cycles run since power-on.
    pub fn cycles(&self) -> u64 {
        self.machine_cycles * u64::from(CLOCKS_PER_CYCLE)
    }

    /// The part emulated.
    pub fn part(&self) -> Part {
        self.part
    }

    /// The program counter (12 bits).
    pub fn pc(&self) -> u16 {
        self.pc
    }

    /// The accumulator.
    pub fn a(&self) -> u8 {
        self.a
    }

    /// The PSW as MOV A,PSW reads it: carry, auxiliary carry, F0, register bank, 1, stack pointer.
    pub fn psw(&self) -> u8 {
        self.psw | PSW_UNUSED
    }

    /// The F1 flag, outside the PSW.
    pub fn f1(&self) -> bool {
        self.f1
    }

    /// Register `n` (0 to 7) of the selected bank.
    pub fn register(&self, n: u8) -> u8 {
        self.ram[usize::from(self.bank | (n & 7))]
    }

    /// P1's latch.
    pub fn p1(&self) -> u8 {
        self.p1
    }

    /// P2's latch.
    pub fn p2(&self) -> u8 {
        self.p2
    }

    /// The timer/counter's value.
    pub fn timer(&self) -> u8 {
        (self.timer >> TIMER_SHIFT) as u8
    }

    /// An interrupt is being served (until RETR).
    pub fn in_interrupt(&self) -> bool {
        self.irq_in_progress
    }

    /// Internal RAM.
    pub fn ram(&self) -> &[u8] {
        &self.ram[..self.part.ram_size()]
    }

    /// Internal RAM, to set up or inspect.
    pub fn ram_mut(&mut self) -> &mut [u8] {
        &mut self.ram[..self.part.ram_size()]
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
