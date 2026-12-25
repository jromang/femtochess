//! The RCA COSMAC: the CDP1802 of the Mephisto I to III, and the CDP1806 of the Mephisto MM I and
//! Mirage. Follows MAME's `src/devices/cpu/cosmac/cosmac.cpp` (BSD-3-Clause, copyright Curt
//! Coder):
//!
//! - sixteen 16-bit registers R0–RF, P naming the program counter among them and X the data
//!   pointer; D the accumulator and DF its carry; T, where an interrupt and MARK save X and P;
//!   IE, the interrupt enable; Q, an output line;
//! - a machine cycle lasts 8 clocks; an instruction takes two (fetch, execute), three for the long
//!   branches, the long skips and NOP; [`Cpu::step`] returns clocks;
//! - between two instructions, when IE is set and the interrupt line asserted, an interrupt takes a
//!   machine cycle: T ← X,P; X ← 2; P ← 1; IE ← 0. RET and DIS take X and P back from M(R(X));
//! - IDL stops the program until an interrupt, a machine cycle (a step) at a time;
//! - the CDP1806 ([`Model::Cdp1806`]: the instruction set MAME gives the CDP1804A, 1805A and 1806A)
//!   has more instructions behind a 0x68 prefix, three to ten machine cycles long: DBNZ, register
//!   loads, stores and calls (RLDI, RLXA, RSXD, RNX, SCAL, SRET, DSAV), decimal arithmetic, and an
//!   8-bit counter with its own interrupt latch (CIL), clocked by the machine cycles ÷ 32 (timer),
//!   by EF1 or EF2 being asserted (event counter), or at each machine cycle while EF1 or EF2 is
//!   asserted (pulse duration). Its IDL stops the timer.
//!
//! The machine's side is a [`Bus`]: memory, the ports of INP and OUT, the EF lines, Q. Each call
//! happens in the machine cycle where MAME's core makes it. Not emulated, as none of the Mephistos
//! needs them: DMA, the WAIT line (pause and load modes), the TPA, TPB and state code outputs, the
//! CDP1804's and 1805's internal ROM and RAM (the bus can map them), the first CDP1804's smaller
//! instruction set.

use super::Halt;

mod exec;
mod peripherals;

/// Clocks in a machine cycle.
pub const MACHINE_CYCLE: u32 = 8;

/// Clocks of the initialisation cycle that follows a reset.
const INIT_CLOCKS: u32 = 9;

/// The machine around the CPU.
pub trait Bus {
    /// Reads memory: instructions, their operands and data.
    fn read(&mut self, address: u16) -> u8;

    /// Writes memory.
    fn write(&mut self, address: u16, value: u8);

    /// INP 1 to 7 read port `port` (INP 0, 0x68, on the CDP1802). Unmapped ports read 0, as in
    /// MAME.
    fn input(&mut self, _port: u8) -> u8 {
        0
    }

    /// OUT 1 to 7 write port `port`.
    fn output(&mut self, _port: u8, _value: u8) {}

    /// Whether EF`line` (1 to 4) is asserted, its pin low: B1 to B4 branch on it, the CDP1806's
    /// counter counts on EF1 and EF2.
    fn ef(&mut self, _line: u8) -> bool {
        false
    }

    /// Q is set: by SEQ and REQ (also to the value it has, as in MAME), by the counter's toggle
    /// (ETQ), and to off at the initialisation cycle after a reset.
    fn q(&mut self, _on: bool) {}
}

/// The chips.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Model {
    /// The CDP1802.
    Cdp1802,
    /// The CDP1806A: the CDP1802's instructions, more behind the 0x68 prefix (the CDP1802's INP 0),
    /// and the counter/timer.
    Cdp1806,
}

/// What the next step does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    /// The initialisation cycle.
    Reset,
    /// An instruction, interrupts not looked at before it (after the initialisation cycle).
    Fetch,
    /// An interrupt if one is pending, else an instruction.
    Ready,
    /// After IDL: an interrupt if one is pending, else an idle machine cycle.
    Idle,
}

/// The CDP1806's counter modes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Counter {
    Stopped,
    /// Machine cycles ÷ 32.
    Timer,
    /// EF1 asserted.
    Event1,
    /// EF2 asserted.
    Event2,
    /// Machine cycles while EF1 is asserted; stops when it is no longer.
    Pulse1,
    /// The same on EF2.
    Pulse2,
}

/// A COSMAC and its registers. A clone is a snapshot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cpu {
    /// The scratchpad registers R0–RF.
    pub r: [u16; 16],
    /// The accumulator.
    pub d: u8,
    /// The data flag: the carry out of additions and shifts; after a subtraction, set when it did
    /// not borrow.
    pub df: bool,
    /// The program counter's register (its low 4 bits count).
    pub p: u8,
    /// The data pointer's register (its low 4 bits count).
    pub x: u8,
    /// X and P as an interrupt or MARK saved them (X in the high nibble).
    pub t: u8,
    /// The interrupt enable.
    pub ie: bool,
    /// Clocks run since the CPU was made.
    pub cycles: u64,
    model: Model,
    state: State,
    q: bool,
    /// The holding register of the instructions that take several machine cycles.
    b: u8,
    /// The interrupt line.
    irq: bool,
    /// The line is released when the CPU takes an interrupt.
    irq_hold: bool,
    /// CDP1806: external interrupts enabled.
    xie: bool,
    /// CDP1806: counter interrupts enabled.
    cie: bool,
    /// CDP1806: the counter interrupt latch.
    cil: bool,
    /// CDP1806: Q toggles at each counter underflow.
    etq: bool,
    counter: Counter,
    /// The value the counter takes back at an underflow.
    load: u8,
    count: u8,
    /// The timer's ÷ 32 prescaler.
    prescaler: u8,
    /// EF1 and EF2 as the counter last saw them.
    counter_ef: [bool; 2],
}

impl Cpu {
    /// A CPU just reset, its registers cleared: its first step is the initialisation cycle.
    pub fn new(model: Model) -> Cpu {
        let mut cpu = Cpu {
            r: [0; 16],
            d: 0,
            df: false,
            p: 0,
            x: 0,
            t: 0,
            ie: true,
            cycles: 0,
            model,
            state: State::Reset,
            q: false,
            b: 0,
            irq: false,
            irq_hold: false,
            xie: true,
            cie: true,
            cil: false,
            etq: false,
            counter: Counter::Stopped,
            load: 0,
            count: 0,
            prescaler: 0,
            counter_ef: [false; 2],
        };
        cpu.reset();
        cpu
    }

    /// The chip.
    pub fn model(&self) -> Model {
        self.model
    }

    /// The CLEAR line: Q off, IE on; on the CDP1806, both interrupt enables on, the counter
    /// stopped, CIL and ETQ off. The next step is the initialisation cycle (9 clocks): T ← X,P;
    /// X, P and R0 ← 0. The other registers keep their values.
    pub fn reset(&mut self) {
        self.state = State::Reset;
        self.q = false;
        self.ie = true;
        self.xie = true;
        self.cie = true;
        self.cil = false;
        self.etq = false;
        self.counter = Counter::Stopped;
        self.prescaler = 0;
    }

    /// Sets the interrupt line, a level: asserted, the CPU takes an interrupt after each
    /// instruction while IE (and XIE on the CDP1806) is set.
    pub fn set_interrupt(&mut self, asserted: bool) {
        self.irq = asserted;
        self.irq_hold = false;
    }

    /// Asserts the interrupt line until the CPU takes an interrupt (MAME's `HOLD_LINE`; on the
    /// CDP1806, an interrupt of the counter releases it too, as in MAME).
    pub fn hold_interrupt(&mut self) {
        self.irq = true;
        self.irq_hold = true;
    }

    /// Q, the output line.
    pub fn q(&self) -> bool {
        self.q
    }

    /// R(P): the address of the next instruction.
    pub fn pc(&self) -> u16 {
        self.r[usize::from(self.p & 0xf)]
    }

    /// Whether IDL stopped the program: steps are idle machine cycles until an interrupt.
    pub fn is_idle(&self) -> bool {
        self.state == State::Idle
    }

    /// Runs the next instruction, interrupt, idle or initialisation cycle; returns its clocks.
    /// Always inlined: in the machine's loop, the step saves and restores no host registers;
    /// each call site is a copy of the core, so a machine calls it from its loop only.
    #[inline(always)]
    pub fn step<B: Bus + ?Sized>(&mut self, bus: &mut B) -> u32 {
        let clocks = match self.state {
            State::Ready if self.interrupt_pending() => self.interrupt(bus),
            State::Ready | State::Fetch => self.instruction(bus),
            State::Idle if self.interrupt_pending() => self.interrupt(bus),
            State::Idle => self.idle(bus),
            State::Reset => self.initialize(bus),
        };
        self.cycles += u64::from(clocks);
        clocks
    }

    /// The request lines first: they are seldom active, so that the usual case is one test.
    #[inline]
    fn interrupt_pending(&self) -> bool {
        (self.irq | self.cil) && self.ie && ((self.irq && self.xie) || (self.cil && self.cie))
    }

    /// The register P names.
    #[inline]
    fn rp(&self) -> usize {
        usize::from(self.p & 0xf)
    }

    /// The register X names.
    #[inline]
    fn rx(&self) -> usize {
        usize::from(self.x & 0xf)
    }

    /// M(R(P)), R(P) + 1: an instruction or an immediate byte.
    #[inline]
    fn immediate<B: Bus + ?Sized>(&mut self, bus: &mut B) -> u8 {
        let p = self.rp();
        let address = self.r[p];
        self.r[p] = address.wrapping_add(1);
        bus.read(address)
    }

    /// M(R(X)).
    #[inline]
    fn memory_x<B: Bus + ?Sized>(&mut self, bus: &mut B) -> u8 {
        bus.read(self.r[self.rx()])
    }

    /// The start of a machine cycle: the CDP1806's counter. The timer's prescaler inline, but
    /// for its wrap-around (a count).
    #[inline]
    fn tick<B: Bus + ?Sized>(&mut self, bus: &mut B) {
        if self.counter != Counter::Stopped {
            if self.counter == Counter::Timer && self.prescaler != 0x1f {
                self.prescaler += 1;
            } else {
                self.clock_counter(bus, false);
            }
        }
    }

    fn initialize<B: Bus + ?Sized>(&mut self, bus: &mut B) -> u32 {
        self.tick(bus);
        self.t = ((self.x & 0xf) << 4) | (self.p & 0xf);
        self.x = 0;
        self.p = 0;
        self.r[0] = 0;
        bus.q(self.q);
        self.state = State::Fetch;
        INIT_CLOCKS
    }

    fn interrupt<B: Bus + ?Sized>(&mut self, bus: &mut B) -> u32 {
        self.tick(bus);
        self.t = ((self.x & 0xf) << 4) | (self.p & 0xf);
        self.x = 2;
        self.p = 1;
        self.ie = false;
        if self.irq_hold {
            self.irq = false;
            self.irq_hold = false;
        }
        self.state = State::Fetch;
        MACHINE_CYCLE
    }

impl<B: Bus + ?Sized> super::Cpu<B> for Cpu {
    #[inline(always)]
    fn step(&mut self, bus: &mut B) -> Result<u32, Halt> {
        Ok(Cpu::step(self, bus))
    }
}

    /// A machine cycle of IDL: the CDP1802 reads M(R0); the CDP1806 stops its clock outputs, so
    /// that only its event counter counts.
    fn idle<B: Bus + ?Sized>(&mut self, bus: &mut B) -> u32 {
        match self.model {
            Model::Cdp1802 => {
                bus.read(self.r[0]);
            }
            Model::Cdp1806 => {
                if self.counter != Counter::Stopped {
                    self.clock_counter(bus, true);
                }
            }
        }
        MACHINE_CYCLE
    }

    fn set_q<B: Bus + ?Sized>(&mut self, on: bool, bus: &mut B) {
        self.q = on;
        bus.q(on);
    }
}

#[cfg(test)]
mod tests;
