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

    /// D, DF ← a + b + carry.
    #[inline]
    fn add(&mut self, a: u8, b: u8, carry: bool) {
        let sum = u16::from(a) + u16::from(b) + u16::from(carry);
        self.d = sum as u8;
        self.df = sum > 0xff;
    }

    /// SHRC: D, DF shifted right through DF.
    fn shift_right_carry(&mut self) {
        let carry = self.df;
        self.df = self.d & 1 != 0;
        self.d = (self.d >> 1) | (u8::from(carry) << 7);
    }

    /// The fetch and execute cycles of an instruction.
    #[expect(clippy::too_many_lines, reason = "one arm for each group of opcodes")]
    fn instruction<B: Bus + ?Sized>(&mut self, bus: &mut B) -> u32 {
        self.state = State::Ready;
        self.tick(bus);
        let op = self.immediate(bus);
        // The second machine cycle: the execute cycle, or the second fetch after 0x68 (CDP1806).
        self.tick(bus);
        let n = usize::from(op & 0xf);
        // Dispatched on the high nibble, then on the low one where the row needs it: exact values
        // only, which compile to jump tables (ranges compile to chains of comparisons).
        match op >> 4 {
            0x0 => {
                if n == 0 {
                    // IDL
                    if self.model == Model::Cdp1802 {
                        bus.read(self.r[0]);
                    }
                    self.state = State::Idle;
                } else {
                    // LDN
                    self.d = bus.read(self.r[n]);
                }
            }
            // INC
            0x1 => self.r[n] = self.r[n].wrapping_add(1),
            // DEC
            0x2 => self.r[n] = self.r[n].wrapping_sub(1),
            // BR, BQ, BZ, BDF, B1–B4, then the opposite conditions with bit 3: SKP, BNQ, BNZ,
            // BNF, BN1–BN4.
            0x3 => {
                let condition = match op & 7 {
                    0 => true,
                    1 => self.q,
                    2 => self.d == 0,
                    3 => self.df,
                    _ => bus.ef((op & 3) + 1),
                };
                self.short_branch(condition != (op & 8 != 0), bus);
            }
            // LDA
            0x4 => {
                self.d = bus.read(self.r[n]);
                self.r[n] = self.r[n].wrapping_add(1);
            }
            // STR
            0x5 => bus.write(self.r[n], self.d),
            0x6 => {
                let x = self.rx();
                match n {
                    // IRX
                    0 => self.r[x] = self.r[x].wrapping_add(1),
                    // OUT 1–7
                    1..=7 => {
                        let value = bus.read(self.r[x]);
                        bus.output(op & 7, value);
                        self.r[x] = self.r[x].wrapping_add(1);
                    }
                    8 if self.model == Model::Cdp1806 => return self.extended(bus),
                    // INP 0 (CDP1802), INP 1–7
                    _ => {
                        self.d = bus.input(op & 7);
                        bus.write(self.r[x], self.d);
                    }
                }
            }
            0x7 => {
                let x = self.rx();
                match n {
                    // RET, DIS
                    0x0 | 0x1 => {
                        let value = bus.read(self.r[x]);
                        self.r[x] = self.r[x].wrapping_add(1);
                        self.p = value & 0xf;
                        self.x = value >> 4;
                        self.ie = op == 0x70;
                    }
                    // LDXA
                    0x2 => {
                        self.d = bus.read(self.r[x]);
                        self.r[x] = self.r[x].wrapping_add(1);
                    }
                    // STXD
                    0x3 => {
                        bus.write(self.r[x], self.d);
                        self.r[x] = self.r[x].wrapping_sub(1);
                    }
                    // ADC
                    0x4 => {
                        let m = bus.read(self.r[x]);
                        self.add(m, self.d, self.df);
                    }
                    // SDB
                    0x5 => {
                        let m = bus.read(self.r[x]);
                        self.add(m, !self.d, self.df);
                    }
                    // SHRC
                    0x6 => self.shift_right_carry(),
                    // SMB
                    0x7 => {
                        let m = bus.read(self.r[x]);
                        self.add(self.d, !m, self.df);
                    }
                    // SAV
                    0x8 => bus.write(self.r[x], self.t),
                    // MARK
                    0x9 => {
                        self.t = ((self.x & 0xf) << 4) | (self.p & 0xf);
                        bus.write(self.r[2], self.t);
                        self.x = self.p;
                        self.r[2] = self.r[2].wrapping_sub(1);
                    }
                    // REQ, SEQ
                    0xa => self.set_q(false, bus),
                    0xb => self.set_q(true, bus),
                    // ADCI
                    0xc => {
                        let m = self.immediate(bus);
                        self.add(m, self.d, self.df);
                    }
                    // SDBI
                    0xd => {
                        let m = self.immediate(bus);
                        self.add(m, !self.d, self.df);
                    }
                    // SHLC
                    0xe => {
                        let carry = self.df;
                        self.df = self.d & 0x80 != 0;
                        self.d = (self.d << 1) | u8::from(carry);
                    }
                    // SMBI
                    _ => {
                        let m = self.immediate(bus);
                        self.add(self.d, !m, self.df);
                    }
                }
            }
            // GLO, GHI, PLO, PHI
            0x8 => self.d = self.r[n] as u8,
            0x9 => self.d = (self.r[n] >> 8) as u8,
            0xa => self.r[n] = (self.r[n] & 0xff00) | u16::from(self.d),
            0xb => self.r[n] = (self.r[n] & 0x00ff) | (u16::from(self.d) << 8),
            0xc => {
                self.long(op, bus);
                return 3 * MACHINE_CYCLE;
            }
            // SEP, SEX
            0xd => self.p = op & 0xf,
            0xe => self.x = op & 0xf,
            _ => {
                let x = self.rx();
                match n {
                    // LDX, OR, AND, XOR
                    0x0 => self.d = bus.read(self.r[x]),
                    0x1 => self.d |= bus.read(self.r[x]),
                    0x2 => self.d &= bus.read(self.r[x]),
                    0x3 => self.d ^= bus.read(self.r[x]),
                    // ADD, SD
                    0x4 => {
                        let m = bus.read(self.r[x]);
                        self.add(m, self.d, false);
                    }
                    0x5 => {
                        let m = bus.read(self.r[x]);
                        self.add(m, !self.d, true);
                    }
                    // SHR
                    0x6 => {
                        self.df = self.d & 1 != 0;
                        self.d >>= 1;
                    }
                    // SM
                    0x7 => {
                        let m = bus.read(self.r[x]);
                        self.add(self.d, !m, true);
                    }
                    // LDI, ORI, ANI, XRI
                    0x8 => self.d = self.immediate(bus),
                    0x9 => self.d |= self.immediate(bus),
                    0xa => self.d &= self.immediate(bus),
                    0xb => self.d ^= self.immediate(bus),
                    // ADI, SDI
                    0xc => {
                        let m = self.immediate(bus);
                        self.add(m, self.d, false);
                    }
                    0xd => {
                        let m = self.immediate(bus);
                        self.add(m, !self.d, true);
                    }
                    // SHL
                    0xe => {
                        self.df = self.d & 0x80 != 0;
                        self.d <<= 1;
                    }
                    // SMI
                    _ => {
                        let m = self.immediate(bus);
                        self.add(self.d, !m, true);
                    }
                }
            }
        }
        2 * MACHINE_CYCLE
    }

    /// A short branch: taken, R(P).0 ← M(R(P)) (the page is the operand's); else past the operand.
    #[inline]
    fn short_branch<B: Bus + ?Sized>(&mut self, taken: bool, bus: &mut B) {
        let p = self.rp();
        if taken {
            let low = bus.read(self.r[p]);
            self.r[p] = (self.r[p] & 0xff00) | u16::from(low);
        } else {
            self.r[p] = self.r[p].wrapping_add(1);
        }
    }

    /// The condition of a long branch or skip (0xC0–0xCF), looked at in each execute cycle as in
    /// MAME (the CDP1806's counter may toggle Q between them).
    fn long_condition(&self, op: u8) -> bool {
        match op {
            0xc0 | 0xc8 => true,
            0xc1 | 0xcd => self.q,
            0xc2 | 0xce => self.d == 0,
            0xc3 | 0xcf => self.df,
            0xc4 => false,
            0xc5 | 0xc9 => !self.q,
            0xc6 | 0xca => self.d != 0,
            0xc7 | 0xcb => !self.df,
            _ => self.ie,
        }
    }

    /// The two execute cycles of LBR, LBQ, LBZ, LBDF, NOP, LSNQ, LSNZ, LSNF, LSKP, LBNQ, LBNZ,
    /// LBNF, LSIE, LSQ, LSZ, LSDF.
    fn long<B: Bus + ?Sized>(&mut self, op: u8, bus: &mut B) {
        let branch = matches!(op, 0xc0..=0xc3 | 0xc9..=0xcb);
        let p = self.rp();
        // A branch taken reads its address; one not taken passes it; a skip taken skips it.
        let taken = self.long_condition(op);
        if branch && taken {
            self.b = bus.read(self.r[p]);
            self.r[p] = self.r[p].wrapping_add(1);
        } else if branch || taken {
            self.r[p] = self.r[p].wrapping_add(1);
        }
        self.tick(bus);
        let taken = self.long_condition(op);
        if branch && taken {
            self.r[p] = (u16::from(self.b) << 8) | u16::from(bus.read(self.r[p]));
        } else if branch || taken {
            self.r[p] = self.r[p].wrapping_add(1);
        }
    }

    /// The CDP1806's instructions after the 0x68 prefix: the second fetch (its machine cycle begun
    /// by the caller) and the execute cycles.
    #[expect(clippy::too_many_lines, reason = "one arm for each group of opcodes")]
    fn extended<B: Bus + ?Sized>(&mut self, bus: &mut B) -> u32 {
        let op = self.immediate(bus);
        self.tick(bus);
        let n = usize::from(op & 0xf);
        let x = self.rx();
        let p = self.rp();
        let cycles = match op {
            // STPC
            0x00 => {
                self.stop_counter();
                1
            }
            // DTC
            0x01 => {
                self.decrement_counter(bus);
                1
            }
            // SPM2, SCM2, SPM1, SCM1
            0x02 => {
                self.set_counter(Counter::Pulse2, bus);
                1
            }
            0x03 => {
                self.set_counter(Counter::Event2, bus);
                1
            }
            0x04 => {
                self.set_counter(Counter::Pulse1, bus);
                1
            }
            0x05 => {
                self.set_counter(Counter::Event1, bus);
                1
            }
            // LDC: the count itself only when the counter is stopped.
            0x06 => {
                self.load = self.d;
                if self.counter == Counter::Stopped {
                    self.count = self.d;
                    self.cil = false;
                    self.etq = false;
                }
                1
            }
            // STM
            0x07 => {
                self.set_counter(Counter::Timer, bus);
                1
            }
            // GEC
            0x08 => {
                self.d = self.count;
                1
            }
            // ETQ, XIE, XID, CIE, CID
            0x09 => {
                self.etq = true;
                1
            }
            0x0a => {
                self.xie = true;
                1
            }
            0x0b => {
                self.xie = false;
                1
            }
            0x0c => {
                self.cie = true;
                1
            }
            0x0d => {
                self.cie = false;
                1
            }
            // DBNZ: R(N) − 1; a long branch if it is not zero.
            0x20..=0x2f => {
                self.r[n] = self.r[n].wrapping_sub(1);
                self.tick(bus);
                self.b = self.immediate(bus);
                self.tick(bus);
                if self.r[n] != 0 {
                    self.r[p] = (u16::from(self.b) << 8) | u16::from(bus.read(self.r[p]));
                } else {
                    self.r[p] = self.r[p].wrapping_add(1);
                }
                3
            }
            // BCI: a short branch if CIL is set, which it clears with ETQ.
            0x3e => {
                let taken = self.cil;
                if taken {
                    self.cil = false;
                    self.etq = false;
                }
                self.short_branch(taken, bus);
                1
            }
            // BXI: a short branch if the interrupt line is asserted.
            0x3f => {
                self.short_branch(self.irq, bus);
                1
            }
            // RLXA: R(N) ← M(R(X)), M(R(X) + 1) (high byte first); R(X) + 2.
            0x60..=0x6f => {
                self.b = bus.read(self.r[x]);
                self.r[x] = self.r[x].wrapping_add(1);
                self.tick(bus);
                self.t = self.b;
                self.b = bus.read(self.r[x]);
                self.r[x] = self.r[x].wrapping_add(1);
                self.tick(bus);
                self.r[n] = (u16::from(self.t) << 8) | u16::from(self.b);
                3
            }
            // DADC
            0x74 => {
                let m = self.memory_x(bus);
                self.decimal_add(m, self.d, self.df);
                self.tick(bus);
                2
            }
            // DSAV: T, D, then D shifted right through DF, stored downwards from R(X) − 1.
            0x76 => {
                self.r[x] = self.r[x].wrapping_sub(1);
                self.tick(bus);
                bus.write(self.r[x], self.t);
                self.r[x] = self.r[x].wrapping_sub(1);
                self.tick(bus);
                bus.write(self.r[x], self.d);
                self.r[x] = self.r[x].wrapping_sub(1);
                self.shift_right_carry();
                self.tick(bus);
                bus.write(self.r[x], self.d);
                4
            }
            // DSMB
            0x77 => {
                let m = self.memory_x(bus);
                self.decimal_subtract(self.d, m, self.df);
                self.tick(bus);
                2
            }
            // DACI
            0x7c => {
                let m = self.immediate(bus);
                self.decimal_add(m, self.d, self.df);
                self.tick(bus);
                2
            }
            // DSBI
            0x7f => {
                let m = self.immediate(bus);
                self.decimal_subtract(self.d, m, self.df);
                self.tick(bus);
                2
            }
            // SCAL: R(N) pushed (low byte at R(X), high below), R(N) ← R(P), R(P) ← the address
            // R(N) points at, R(N) past it.
            0x80..=0x8f => {
                self.t = self.r[n] as u8;
                self.b = (self.r[n] >> 8) as u8;
                self.tick(bus);
                bus.write(self.r[x], self.t);
                self.r[x] = self.r[x].wrapping_sub(1);
                self.tick(bus);
                bus.write(self.r[x], self.b);
                self.r[x] = self.r[x].wrapping_sub(1);
                self.tick(bus);
                self.t = self.r[p] as u8;
                self.b = (self.r[p] >> 8) as u8;
                self.tick(bus);
                self.r[n] = (u16::from(self.b) << 8) | u16::from(self.t);
                self.tick(bus);
                self.b = bus.read(self.r[n]);
                self.r[n] = self.r[n].wrapping_add(1);
                self.tick(bus);
                self.t = self.b;
                self.b = bus.read(self.r[n]);
                self.r[n] = self.r[n].wrapping_add(1);
                self.tick(bus);
                self.r[p] = (u16::from(self.t) << 8) | u16::from(self.b);
                8
            }
            // SRET: R(P) ← R(N), R(N) popped (high byte at R(X) + 1, low above), R(X) + 2.
            0x90..=0x9f => {
                self.t = self.r[n] as u8;
                self.b = (self.r[n] >> 8) as u8;
                self.tick(bus);
                self.r[x] = self.r[x].wrapping_add(1);
                self.tick(bus);
                self.r[p] = (u16::from(self.b) << 8) | u16::from(self.t);
                self.tick(bus);
                self.b = bus.read(self.r[x]);
                self.r[x] = self.r[x].wrapping_add(1);
                self.tick(bus);
                self.t = self.b;
                self.b = bus.read(self.r[x]);
                self.tick(bus);
                self.r[n] = (u16::from(self.t) << 8) | u16::from(self.b);
                6
            }
            // RSXD: R(N) stored downwards from R(X), low byte first; R(X) − 2.
            0xa0..=0xaf => {
                self.t = self.r[n] as u8;
                self.b = (self.r[n] >> 8) as u8;
                self.tick(bus);
                bus.write(self.r[x], self.t);
                self.r[x] = self.r[x].wrapping_sub(1);
                self.tick(bus);
                bus.write(self.r[x], self.b);
                self.r[x] = self.r[x].wrapping_sub(1);
                3
            }
            // RNX: R(X) ← R(N).
            0xb0..=0xbf => {
                self.t = self.r[n] as u8;
                self.b = (self.r[n] >> 8) as u8;
                self.tick(bus);
                self.r[x] = (u16::from(self.b) << 8) | u16::from(self.t);
                2
            }
            // RLDI: R(N) ← the next two bytes, high byte first.
            0xc0..=0xcf => {
                self.b = self.immediate(bus);
                self.tick(bus);
                self.t = self.b;
                self.b = self.immediate(bus);
                self.tick(bus);
                self.r[n] = (u16::from(self.t) << 8) | u16::from(self.b);
                3
            }
            // DADD
            0xf4 => {
                let m = self.memory_x(bus);
                self.decimal_add(m, self.d, false);
                self.tick(bus);
                2
            }
            // DSM
            0xf7 => {
                let m = self.memory_x(bus);
                self.decimal_subtract(self.d, m, true);
                self.tick(bus);
                2
            }
            // DADI
            0xfc => {
                let m = self.immediate(bus);
                self.decimal_add(m, self.d, false);
                self.tick(bus);
                2
            }
            // DSMI
            0xff => {
                let m = self.immediate(bus);
                self.decimal_subtract(self.d, m, true);
                self.tick(bus);
                2
            }
            // Undefined: nothing done, in as many machine cycles as MAME's row gives.
            _ => {
                let cycles = if matches!(op >> 4, 0x7 | 0xf) { 2 } else { 1 };
                for _ in 1..cycles {
                    self.tick(bus);
                }
                cycles
            }
        };
        (2 + cycles) * MACHINE_CYCLE
    }

    /// D, DF ← a + b + carry in BCD.
    fn decimal_add(&mut self, a: u8, b: u8, carry: bool) {
        let mut sum = u16::from(a) + u16::from(b) + u16::from(carry);
        if u16::from(a & 0xf) + u16::from(b & 0xf) + u16::from(carry) > 9 {
            sum += 0x06;
        }
        if sum > 0x9f {
            sum += 0x60;
        }
        self.d = sum as u8;
        self.df = sum > 0xff;
    }

    /// D, DF ← a − b − not carry in BCD (DF set: no borrow).
    fn decimal_subtract(&mut self, a: u8, b: u8, carry: bool) {
        let borrow = i16::from(!carry);
        let mut difference = i16::from(a) - i16::from(b) - borrow;
        self.df = difference >= 0;
        if i16::from(a & 0xf) - i16::from(b & 0xf) - borrow < 0 {
            difference -= 0x06;
        }
        if !self.df {
            difference -= 0x60;
        }
        self.d = difference as u8;
    }

    fn stop_counter(&mut self) {
        self.counter = Counter::Stopped;
        self.prescaler = 0;
    }

    /// STM, SCM1, SCM2, SPM1, SPM2: the counter starts in `mode`, from EF1 and EF2 as they are.
    fn set_counter<B: Bus + ?Sized>(&mut self, mode: Counter, bus: &mut B) {
        if mode != Counter::Timer {
            self.prescaler = 0;
        }
        self.counter_ef = [bus.ef(1), bus.ef(2)];
        self.counter = mode;
    }

    /// One count: at 1, the counter takes its load value back, sets CIL and toggles Q under ETQ.
    fn decrement_counter<B: Bus + ?Sized>(&mut self, bus: &mut B) {
        if self.count == 1 {
            self.count = self.load;
            self.cil = true;
            if self.etq {
                self.set_q(!self.q, bus);
            }
        } else {
            self.count = self.count.wrapping_sub(1);
        }
    }

    /// EF1 (`line` 0) or EF2 (1) seen at `asserted`: an event counted on its assertion, a pulse
    /// measured until its end.
    fn counter_ef<B: Bus + ?Sized>(&mut self, line: usize, asserted: bool, bus: &mut B) {
        if self.counter_ef[line] == asserted {
            return;
        }
        self.counter_ef[line] = asserted;
        let (event, pulse) = if line == 0 {
            (Counter::Event1, Counter::Pulse1)
        } else {
            (Counter::Event2, Counter::Pulse2)
        };
        if asserted {
            if self.counter == event {
                self.decrement_counter(bus);
            }
        } else if self.counter == pulse {
            self.counter = Counter::Stopped;
            self.cil = true;
        }
    }

    /// The counter at the start of a machine cycle (`idle`: one after IDL's first, where the
    /// CDP1806's clock outputs stop).
    fn clock_counter<B: Bus + ?Sized>(&mut self, bus: &mut B, idle: bool) {
        if !matches!(self.counter, Counter::Stopped | Counter::Timer) {
            let ef1 = bus.ef(1);
            self.counter_ef(0, ef1, bus);
            let ef2 = bus.ef(2);
            self.counter_ef(1, ef2, bus);
        }
        if idle {
            return;
        }
        match self.counter {
            Counter::Timer => {
                self.prescaler = (self.prescaler + 1) & 0x1f;
                if self.prescaler == 0 {
                    self.decrement_counter(bus);
                }
            }
            Counter::Pulse1 if self.counter_ef[0] => self.decrement_counter(bus),
            Counter::Pulse2 if self.counter_ef[1] => self.decrement_counter(bus),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    mod conformance;

    use super::*;

    /// 64 KB of RAM, the ports and EF lines, and what the CPU did with them.
    struct TestBus {
        memory: Vec<u8>,
        inputs: [u8; 8],
        outputs: Vec<(u8, u8)>,
        ef: [bool; 4],
        q: Vec<bool>,
        reads: Vec<u16>,
    }

    impl TestBus {
        fn new() -> TestBus {
            TestBus {
                memory: vec![0; 0x10000],
                inputs: [0; 8],
                outputs: Vec::new(),
                ef: [false; 4],
                q: Vec::new(),
                reads: Vec::new(),
            }
        }

        fn load(&mut self, address: u16, bytes: &[u8]) {
            for (i, &byte) in bytes.iter().enumerate() {
                self.memory[usize::from(address.wrapping_add(i as u16))] = byte;
            }
        }
    }

    impl Bus for TestBus {
        fn read(&mut self, address: u16) -> u8 {
            self.reads.push(address);
            self.memory[usize::from(address)]
        }

        fn write(&mut self, address: u16, value: u8) {
            self.memory[usize::from(address)] = value;
        }

        fn input(&mut self, port: u8) -> u8 {
            self.inputs[usize::from(port)]
        }

        fn output(&mut self, port: u8, value: u8) {
            self.outputs.push((port, value));
        }

        fn ef(&mut self, line: u8) -> bool {
            self.ef[usize::from(line - 1)]
        }

        fn q(&mut self, on: bool) {
            self.q.push(on);
        }
    }

    /// A CPU past its initialisation cycle, its program at `at` and run by R3.
    fn machine(model: Model, at: u16, program: &[u8]) -> (Cpu, TestBus) {
        let mut bus = TestBus::new();
        bus.load(at, program);
        let mut cpu = Cpu::new(model);
        assert_eq!(cpu.step(&mut bus), 9);
        cpu.p = 3;
        cpu.r[3] = at;
        (cpu, bus)
    }

    /// Steps until the program reaches IDL; the clocks it took.
    fn run(cpu: &mut Cpu, bus: &mut TestBus) -> u64 {
        let start = cpu.cycles;
        for _ in 0..1_000_000 {
            if cpu.is_idle() {
                return cpu.cycles - start;
            }
            cpu.step(bus);
        }
        panic!("the program did not reach IDL");
    }

    /// Steps until the CPU takes an interrupt; the clocks before it.
    fn until_interrupt(cpu: &mut Cpu, bus: &mut TestBus) -> u64 {
        let start = cpu.cycles;
        for _ in 0..1_000_000 {
            let before = cpu.cycles;
            let clocks = cpu.step(bus);
            if cpu.p == 1 && cpu.x == 2 && !cpu.ie && clocks == MACHINE_CYCLE {
                return before - start;
            }
        }
        panic!("no interrupt");
    }

    /// The BCD byte of 0 to 99.
    fn bcd(n: u32) -> u8 {
        (((n / 10) << 4) | (n % 10)) as u8
    }

    #[test]
    fn reset_and_initialisation() {
        let mut bus = TestBus::new();
        bus.load(0x0100, &[0x7b]);
        let mut cpu = Cpu::new(Model::Cdp1802);
        assert_eq!(cpu.step(&mut bus), 9);
        assert_eq!((cpu.p, cpu.x, cpu.r[0], cpu.t), (0, 0, 0, 0));
        assert!(cpu.ie && !cpu.q());
        assert_eq!(bus.q, [false]);

        // SEQ, then registers as a program would leave them.
        cpu.p = 3;
        cpu.r[3] = 0x0100;
        assert_eq!(cpu.step(&mut bus), 16);
        assert!(cpu.q());
        cpu.x = 0xa;
        cpu.r[0] = 0x1234;
        cpu.r[5] = 0x5555;
        cpu.d = 0x77;
        cpu.df = true;
        cpu.ie = false;

        cpu.reset();
        assert!(!cpu.q() && cpu.ie);
        assert_eq!(cpu.step(&mut bus), 9);
        assert_eq!(cpu.t, 0xa3);
        assert_eq!((cpu.p, cpu.x, cpu.r[0], cpu.pc()), (0, 0, 0, 0));
        assert_eq!(
            (cpu.r[3], cpu.r[5], cpu.d, cpu.df),
            (0x0101, 0x5555, 0x77, true)
        );
        assert_eq!(bus.q, [false, true, false]);
        assert_eq!(cpu.cycles, 9 + 16 + 9);
    }

    #[test]
    fn the_first_instruction_runs_before_an_interrupt() {
        let mut bus = TestBus::new();
        bus.load(0, &[0xf8, 0x42]);
        let mut cpu = Cpu::new(Model::Cdp1802);
        cpu.set_interrupt(true);
        assert_eq!(cpu.step(&mut bus), 9);
        assert_eq!(cpu.step(&mut bus), 16);
        assert_eq!(cpu.d, 0x42);
        assert_eq!(cpu.step(&mut bus), 8);
        assert_eq!((cpu.p, cpu.x, cpu.t, cpu.ie), (1, 2, 0x00, false));
    }

    #[test]
    fn memory_reference() {
        let program = [
            0x05, // LDN R5
            0x45, // LDA R5
            0x45, // LDA R5
            0x55, // STR R5
            0xe6, // SEX 6
            0xf0, // LDX
            0x72, // LDXA
            0x73, // STXD
            0xf8, 0x99, // LDI 99
            0x47, // LDA R7
        ];
        let (mut cpu, mut bus) = machine(Model::Cdp1802, 0x0100, &program);
        bus.load(0x2000, &[0x11, 0x22]);
        bus.load(0x3000, &[0x33, 0x44]);
        cpu.r[5] = 0x2000;
        cpu.r[6] = 0x3000;
        cpu.r[7] = 0xffff;
        bus.memory[0xffff] = 0x5a;

        cpu.step(&mut bus);
        assert_eq!((cpu.d, cpu.r[5]), (0x11, 0x2000));
        cpu.step(&mut bus);
        assert_eq!((cpu.d, cpu.r[5]), (0x11, 0x2001));
        cpu.step(&mut bus);
        assert_eq!((cpu.d, cpu.r[5]), (0x22, 0x2002));
        cpu.step(&mut bus);
        assert_eq!(bus.memory[0x2002], 0x22);
        cpu.step(&mut bus);
        assert_eq!(cpu.x, 6);
        cpu.step(&mut bus);
        assert_eq!((cpu.d, cpu.r[6]), (0x33, 0x3000));
        cpu.step(&mut bus);
        assert_eq!((cpu.d, cpu.r[6]), (0x33, 0x3001));
        cpu.step(&mut bus);
        assert_eq!((bus.memory[0x3001], cpu.r[6]), (0x33, 0x3000));
        cpu.step(&mut bus);
        assert_eq!((cpu.d, cpu.pc()), (0x99, 0x010a));
        cpu.step(&mut bus);
        assert_eq!((cpu.d, cpu.r[7]), (0x5a, 0x0000));
    }

    #[test]
    fn register_operations() {
        for n in 0..16u8 {
            // INC Rn, DEC Rn, DEC Rn, run by R3 (R4 when n is 3).
            let pc = if n == 3 { 4 } else { 3 };
            let program = [0x10 | n, 0x20 | n, 0x20 | n];
            let (mut cpu, mut bus) = machine(Model::Cdp1802, 0x0100, &program);
            cpu.p = pc;
            cpu.r[usize::from(pc)] = 0x0100;
            cpu.r[usize::from(n)] = 0xffff;
            cpu.step(&mut bus);
            assert_eq!(cpu.r[usize::from(n)], 0x0000);
            cpu.step(&mut bus);
            assert_eq!(cpu.r[usize::from(n)], 0xffff);
            cpu.step(&mut bus);
            assert_eq!(cpu.r[usize::from(n)], 0xfffe);
        }

        let program = [
            0x85, // GLO R5
            0x95, // GHI R5
            0xa6, // PLO R6
            0xf8, 0x12, // LDI 12
            0xb6, // PHI R6
            0xe7, // SEX 7
            0x60, // IRX
        ];
        let (mut cpu, mut bus) = machine(Model::Cdp1802, 0x0100, &program);
        cpu.r[5] = 0xabcd;
        cpu.r[6] = 0x5555;
        cpu.r[7] = 0xffff;
        cpu.step(&mut bus);
        assert_eq!(cpu.d, 0xcd);
        cpu.step(&mut bus);
        assert_eq!(cpu.d, 0xab);
        cpu.step(&mut bus);
        assert_eq!(cpu.r[6], 0x55ab);
        cpu.step(&mut bus);
        cpu.step(&mut bus);
        assert_eq!(cpu.r[6], 0x12ab);
        cpu.step(&mut bus);
        cpu.step(&mut bus);
        assert_eq!(cpu.r[7], 0x0000);
    }

    #[test]
    fn logic_and_shifts() {
        let program = [
            0xf1, // OR
            0xf9, 0x0f, // ORI 0F
            0xf2, // AND
            0xfa, 0x3c, // ANI 3C
            0xf3, // XOR
            0xfb, 0xff, // XRI FF
            0xf8, 0x81, // LDI 81
            0xf6, // SHR
            0x76, // SHRC
            0x76, // SHRC
            0xfe, // SHL
            0x7e, // SHLC
            0xf8, 0x80, // LDI 80
            0x7e, // SHLC
            0x7e, // SHLC
        ];
        let (mut cpu, mut bus) = machine(Model::Cdp1802, 0x0100, &program);
        cpu.x = 4;
        cpu.r[4] = 0x2000;
        bus.memory[0x2000] = 0x50;
        cpu.d = 0x0a;
        cpu.df = true;
        let mut expect = |d: u8, df: bool| {
            cpu.step(&mut bus);
            assert_eq!((cpu.d, cpu.df), (d, df));
        };
        // The logic leaves DF alone.
        expect(0x5a, true);
        expect(0x5f, true);
        expect(0x50, true);
        expect(0x10, true);
        expect(0x40, true);
        expect(0xbf, true);
        expect(0x81, true);
        // SHR: bit 0 into DF, 0 into bit 7.
        expect(0x40, true);
        // SHRC: DF into bit 7, bit 0 into DF.
        expect(0xa0, false);
        expect(0x50, false);
        // SHL: bit 7 into DF; SHLC: DF into bit 0.
        expect(0xa0, false);
        expect(0x40, true);
        expect(0x80, true);
        expect(0x01, true);
        expect(0x03, false);
    }

    #[test]
    fn arithmetic_matches_its_definition() {
        let sum = |a: u8, b: u8, carry: bool| {
            let s = u16::from(a) + u16::from(b) + u16::from(carry);
            (s as u8, s > 0xff)
        };
        // DF set: no borrow.
        let difference = |a: u8, b: u8, borrow: bool| {
            let s = i16::from(a) - i16::from(b) - i16::from(borrow);
            (s as u8, s >= 0)
        };
        let (mut cpu, mut bus) = machine(Model::Cdp1802, 0x0100, &[]);
        cpu.x = 4;
        cpu.r[4] = 0x2000;
        let ops = [
            0xf4, 0xfc, 0x74, 0x7c, 0xf5, 0xfd, 0x75, 0x7d, 0xf7, 0xff, 0x77, 0x7f,
        ];
        for op in ops {
            for a in 0..=255u8 {
                for b in 0..=255u8 {
                    for c in [false, true] {
                        bus.load(0x0100, &[op, b]);
                        bus.memory[0x2000] = b;
                        bus.reads.clear();
                        cpu.r[3] = 0x0100;
                        cpu.d = a;
                        cpu.df = c;
                        assert_eq!(cpu.step(&mut bus), 16);
                        let expected = match op & 0xf7 {
                            // ADD, ADI; ADC, ADCI
                            0xf4 => sum(a, b, false),
                            0x74 => sum(a, b, c),
                            // SD, SDI; SDB, SDBI
                            0xf5 => difference(b, a, false),
                            0x75 => difference(b, a, !c),
                            // SM, SMI; SMB, SMBI
                            0xf7 => difference(a, b, false),
                            _ => difference(a, b, !c),
                        };
                        assert_eq!((cpu.d, cpu.df), expected, "{op:02x}: {a:02x} {b:02x} {c}");
                        let immediate = op & 0x08 != 0;
                        assert_eq!(cpu.pc(), if immediate { 0x0102 } else { 0x0101 });
                        assert_eq!(cpu.r[4], 0x2000);
                    }
                }
            }
        }
    }

    /// The conditions all true (Q, D = 0, DF, IE, EF1–4) or all false.
    fn conditions(cpu: &mut Cpu, bus: &mut TestBus, on: bool) {
        cpu.q = on;
        cpu.d = u8::from(!on);
        cpu.df = on;
        cpu.ie = on;
        bus.ef = [on; 4];
    }

    #[test]
    fn short_branches() {
        for op in 0x30..=0x3fu8 {
            for on in [true, false] {
                let (mut cpu, mut bus) = machine(Model::Cdp1802, 0x0120, &[op, 0x42]);
                conditions(&mut cpu, &mut bus, on);
                assert_eq!(cpu.step(&mut bus), 16);
                let taken = match op {
                    0x30 => true,
                    0x38 => false,
                    0x31..=0x37 => on,
                    _ => !on,
                };
                assert_eq!(
                    cpu.pc(),
                    if taken { 0x0142 } else { 0x0122 },
                    "{op:02x} {on}"
                );
            }
        }

        // B1–B4 and BN1–BN4 each look at their own line.
        for line in 1..=4u8 {
            for op in (0x34..=0x37u8).chain(0x3c..=0x3f) {
                let (mut cpu, mut bus) = machine(Model::Cdp1802, 0x0120, &[op, 0x42]);
                bus.ef[usize::from(line - 1)] = true;
                cpu.step(&mut bus);
                let own = (op & 3) + 1 == line;
                let taken = if op < 0x38 { own } else { !own };
                let pc = if taken { 0x0142 } else { 0x0122 };
                assert_eq!(cpu.pc(), pc, "{op:02x} EF{line}");
            }
        }

        // The page is the operand's.
        let (mut cpu, mut bus) = machine(Model::Cdp1802, 0x01fe, &[0x30, 0x42]);
        cpu.step(&mut bus);
        assert_eq!(cpu.pc(), 0x0142);
        let (mut cpu, mut bus) = machine(Model::Cdp1802, 0x01ff, &[0x30, 0x42]);
        cpu.step(&mut bus);
        assert_eq!(cpu.pc(), 0x0242);
        let (mut cpu, mut bus) = machine(Model::Cdp1802, 0x01ff, &[0x38, 0x42]);
        cpu.step(&mut bus);
        assert_eq!(cpu.pc(), 0x0201);
    }

    #[test]
    fn long_branches_and_skips() {
        for op in 0xc0..=0xcfu8 {
            for on in [true, false] {
                let (mut cpu, mut bus) = machine(Model::Cdp1802, 0x0120, &[op, 0x12, 0x34]);
                conditions(&mut cpu, &mut bus, on);
                assert_eq!(cpu.step(&mut bus), 24);
                let branch = matches!(op, 0xc0..=0xc3 | 0xc9..=0xcb);
                let taken = match op {
                    0xc0 | 0xc8 => true,
                    0xc4 => false,
                    0xc1..=0xc3 | 0xcc..=0xcf => on,
                    _ => !on,
                };
                let pc = match (branch, taken) {
                    (true, true) => 0x1234,
                    (true, false) | (false, true) => 0x0123,
                    (false, false) => 0x0121,
                };
                assert_eq!(cpu.pc(), pc, "{op:02x} {on}");
            }
        }
    }

    #[test]
    fn sep_and_sex() {
        // SEP 4 to a subroutine run by R4, which comes back by SEP 3.
        let (mut cpu, mut bus) = machine(Model::Cdp1802, 0x0100, &[0xd4, 0xe5, 0x00]);
        bus.load(0x0200, &[0xf8, 0x77, 0xd3]);
        cpu.r[4] = 0x0200;
        run(&mut cpu, &mut bus);
        assert_eq!((cpu.d, cpu.p, cpu.x), (0x77, 3, 5));
        assert_eq!((cpu.r[3], cpu.r[4]), (0x0103, 0x0203));
    }

    #[test]
    fn input_and_output() {
        let program = [
            0x61, 0x62, 0x63, 0x64, 0x65, 0x66, 0x67, // OUT 1–7
            0x69, 0x6a, 0x6b, 0x6c, 0x6d, 0x6e, 0x6f, // INP 1–7
        ];
        let (mut cpu, mut bus) = machine(Model::Cdp1802, 0x0100, &program);
        cpu.x = 2;
        cpu.r[2] = 0x3000;
        bus.load(0x3000, &[0xa0, 0xa1, 0xa2, 0xa3, 0xa4, 0xa5, 0xa6]);
        bus.inputs = [0xee, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77];
        for _ in 0..7 {
            assert_eq!(cpu.step(&mut bus), 16);
        }
        let expected: Vec<(u8, u8)> = (1..=7).map(|n| (n, 0x9f + n)).collect();
        assert_eq!(bus.outputs, expected);
        assert_eq!(cpu.r[2], 0x3007);
        for n in 1..=7u8 {
            assert_eq!(cpu.step(&mut bus), 16);
            assert_eq!(cpu.d, n * 0x11);
            assert_eq!(bus.memory[0x3007], n * 0x11);
            assert_eq!(cpu.r[2], 0x3007);
        }
    }

    #[test]
    fn inp_0_on_the_1802_is_the_prefix_on_the_1806() {
        let (mut cpu, mut bus) = machine(Model::Cdp1802, 0x0100, &[0x68, 0xc5, 0x12, 0x34]);
        cpu.x = 2;
        cpu.r[2] = 0x3000;
        bus.inputs[0] = 0x99;
        assert_eq!(cpu.step(&mut bus), 16);
        assert_eq!((cpu.d, bus.memory[0x3000], cpu.pc()), (0x99, 0x99, 0x0101));
        // 0xC5: LSNQ, Q off: a skip.
        assert_eq!(cpu.step(&mut bus), 24);
        assert_eq!(cpu.pc(), 0x0104);

        let (mut cpu, mut bus) = machine(Model::Cdp1806, 0x0100, &[0x68, 0xc5, 0x12, 0x34]);
        assert_eq!(cpu.step(&mut bus), 40);
        assert_eq!((cpu.r[5], cpu.pc()), (0x1234, 0x0104));
    }

    #[test]
    fn q_line() {
        let program = [
            0x7b, // SEQ
            0x31, 0x04, // BQ 04
            0x00, // IDL
            0x7b, // SEQ
            0x7a, // REQ
            0x39, 0x09, // BNQ 09
            0x00, // IDL
            0xf8, 0x01, // LDI 01
            0x00, // IDL
        ];
        let (mut cpu, mut bus) = machine(Model::Cdp1802, 0x0100, &program);
        run(&mut cpu, &mut bus);
        assert_eq!((cpu.d, cpu.pc()), (0x01, 0x010c));
        assert!(!cpu.q());
        assert_eq!(bus.q, [false, true, true, false]);
    }

    /// An interrupt routine: back to the program by RET, X and P from the stack.
    const RETURN: [u8; 3] = [
        0x22, // DEC R2
        0x78, // SAV
        0x70, // RET
    ];

    #[test]
    fn interrupt_entry_and_return() {
        let program = [0xf8, 0x01, 0xf8, 0x02, 0x00];
        let (mut cpu, mut bus) = machine(Model::Cdp1802, 0x0100, &program);
        bus.load(0x0300, &RETURN);
        cpu.x = 7;
        cpu.r[1] = 0x0300;
        cpu.r[2] = 0x0fff;
        assert_eq!(cpu.step(&mut bus), 16);
        cpu.set_interrupt(true);
        assert_eq!(cpu.step(&mut bus), 8);
        assert_eq!(
            (cpu.t, cpu.x, cpu.p, cpu.ie, cpu.pc()),
            (0x73, 2, 1, false, 0x0300)
        );
        // Masked by IE: the routine runs, the line still asserted.
        cpu.step(&mut bus);
        cpu.step(&mut bus);
        assert_eq!(bus.memory[0x0ffe], 0x73);
        cpu.set_interrupt(false);
        cpu.step(&mut bus);
        assert_eq!(
            (cpu.x, cpu.p, cpu.ie, cpu.r[2], cpu.pc()),
            (7, 3, true, 0x0fff, 0x0102)
        );
        cpu.step(&mut bus);
        assert_eq!(cpu.d, 0x02);

        // A line still asserted at RET: the interrupt comes back at once.
        let (mut cpu, mut bus) = machine(Model::Cdp1802, 0x0100, &program);
        bus.load(0x0300, &RETURN);
        cpu.r[1] = 0x0300;
        cpu.r[2] = 0x0fff;
        cpu.set_interrupt(true);
        // The first instruction after the initialisation cycle runs first.
        assert_eq!(cpu.step(&mut bus), 16);
        assert_eq!(cpu.step(&mut bus), 8);
        for _ in 0..3 {
            cpu.step(&mut bus);
        }
        assert_eq!((cpu.p, cpu.ie), (3, true));
        assert_eq!(cpu.step(&mut bus), 8);
        assert_eq!((cpu.p, cpu.ie, cpu.r[3]), (1, false, 0x0102));
    }

    #[test]
    fn a_held_interrupt_is_released_when_taken() {
        let program = [0xf8, 0x01, 0xf8, 0x02, 0x00];
        let (mut cpu, mut bus) = machine(Model::Cdp1802, 0x0100, &program);
        bus.load(0x0300, &RETURN);
        cpu.r[1] = 0x0300;
        cpu.r[2] = 0x0fff;
        assert_eq!(cpu.step(&mut bus), 16);
        cpu.hold_interrupt();
        assert_eq!(cpu.step(&mut bus), 8);
        for _ in 0..3 {
            cpu.step(&mut bus);
        }
        // Back to the program, the line released: LDI 02 and IDL run.
        assert_eq!(run(&mut cpu, &mut bus), 16 + 16);
        assert_eq!(cpu.d, 0x02);
    }

    #[test]
    fn dis_ret_mark_and_sav() {
        let program = [
            0x71, // DIS: X, P ← 2, 3; IE off
            0xf8, 0x11, // LDI 11
            0xcc, // LSIE: IE off, no skip
            0x79, // MARK: T ← 23, M(R2) ← 23, X ← 3, R2 − 1
            0xe2, // SEX 2
            0x60, // IRX
            0x70, // RET: X, P ← 2, 3; IE on
            0xf8, 0x22, // LDI 22, not reached: the interrupt comes first
        ];
        let (mut cpu, mut bus) = machine(Model::Cdp1802, 0x0100, &program);
        cpu.x = 2;
        cpu.r[1] = 0x0300;
        cpu.r[2] = 0x0fff;
        bus.memory[0x0fff] = 0x23;
        cpu.step(&mut bus);
        assert_eq!((cpu.x, cpu.p, cpu.ie, cpu.r[2]), (2, 3, false, 0x1000));
        cpu.set_interrupt(true);
        cpu.step(&mut bus);
        assert_eq!(cpu.d, 0x11);
        assert_eq!(cpu.step(&mut bus), 24);
        assert_eq!(cpu.pc(), 0x0104);
        cpu.step(&mut bus);
        assert_eq!(
            (cpu.t, bus.memory[0x1000], cpu.x, cpu.r[2]),
            (0x23, 0x23, 3, 0x0fff)
        );
        cpu.step(&mut bus);
        cpu.step(&mut bus);
        assert_eq!(cpu.r[2], 0x1000);
        cpu.step(&mut bus);
        assert_eq!((cpu.x, cpu.p, cpu.ie, cpu.r[2]), (2, 3, true, 0x1001));
        assert_eq!(cpu.step(&mut bus), 8);
        assert_eq!((cpu.t, cpu.p, cpu.r[3]), (0x23, 1, 0x0108));

        // SAV: T to M(R(X)).
        let (mut cpu, mut bus) = machine(Model::Cdp1802, 0x0100, &[0x78]);
        cpu.x = 9;
        cpu.r[9] = 0x2345;
        cpu.t = 0x5a;
        cpu.step(&mut bus);
        assert_eq!((bus.memory[0x2345], cpu.r[9]), (0x5a, 0x2345));
    }

    #[test]
    fn idle_waits_for_an_interrupt() {
        for model in [Model::Cdp1802, Model::Cdp1806] {
            let (mut cpu, mut bus) = machine(model, 0x0100, &[0x00, 0xf8, 0x5a, 0x00]);
            bus.load(0x0300, &RETURN);
            cpu.r[0] = 0x4000;
            cpu.r[1] = 0x0300;
            cpu.r[2] = 0x0fff;
            bus.reads.clear();
            assert_eq!(cpu.step(&mut bus), 16);
            assert!(cpu.is_idle());
            // The CDP1802 reads M(R0) in each idle machine cycle, the CDP1806 not.
            let idle_reads = if model == Model::Cdp1802 {
                vec![0x4000]
            } else {
                vec![]
            };
            let mut expected = vec![0x0100];
            expected.extend(&idle_reads);
            assert_eq!(bus.reads, expected);
            for _ in 0..100 {
                bus.reads.clear();
                assert_eq!(cpu.step(&mut bus), 8);
                assert_eq!(bus.reads, idle_reads);
            }
            assert_eq!(cpu.pc(), 0x0101);
            cpu.set_interrupt(true);
            assert_eq!(cpu.step(&mut bus), 8);
            assert!(!cpu.is_idle());
            assert_eq!((cpu.p, cpu.t), (1, 0x03));
            cpu.set_interrupt(false);
            assert_eq!(run(&mut cpu, &mut bus), 3 * 16 + 2 * 16);
            assert_eq!(cpu.d, 0x5a);
        }
    }

    #[test]
    fn instruction_clocks() {
        for op in 0..=255u8 {
            let (mut cpu, mut bus) = machine(Model::Cdp1802, 0x0100, &[op, 0x00, 0x00]);
            let expected = if op >> 4 == 0xc { 24 } else { 16 };
            assert_eq!(cpu.step(&mut bus), expected, "{op:02x}");
        }
        // The CDP1806's: MAME's machine cycles after the two fetches.
        for op in 0..=255u8 {
            let (mut cpu, mut bus) = machine(Model::Cdp1806, 0x0100, &[0x68, op, 0x00, 0x00]);
            let execute = match op >> 4 {
                0x2 | 0x6 | 0xa | 0xc => 3,
                0x7 if op == 0x76 => 4,
                0x8 => 8,
                0x9 => 6,
                0x7 | 0xb | 0xf => 2,
                _ => 1,
            };
            assert_eq!(cpu.step(&mut bus), (2 + execute) * 8, "68 {op:02x}");
            assert_eq!(cpu.cycles, 9 + u64::from(2 + execute) * 8);
        }
    }

    #[test]
    fn the_timer_sees_every_machine_cycle() {
        let timer = |cpu: &mut Cpu| {
            cpu.counter = Counter::Timer;
            cpu.count = 200;
            cpu.load = 200;
            cpu.prescaler = 0;
        };
        let program = |op: u8| [op, 0x00, 0x00, 0x00];
        for op in (0..=255u8).filter(|&op| op != 0x68) {
            let (mut cpu, mut bus) = machine(Model::Cdp1806, 0x0100, &program(op));
            timer(&mut cpu);
            let clocks = cpu.step(&mut bus);
            assert_eq!(u32::from(cpu.prescaler) * 8, clocks, "{op:02x}");
        }
        // STPC and the other modes excepted.
        for op in (0..=255u8).filter(|op| !matches!(op, 0x00 | 0x02..=0x05)) {
            let (mut cpu, mut bus) = machine(Model::Cdp1806, 0x0100, &[0x68, op, 0x00, 0x00]);
            timer(&mut cpu);
            let clocks = cpu.step(&mut bus);
            assert_eq!(u32::from(cpu.prescaler) * 8, clocks, "68 {op:02x}");
        }
        // The interrupt and initialisation cycles.
        let (mut cpu, mut bus) = machine(Model::Cdp1806, 0x0100, &[0xf8, 0x00]);
        cpu.step(&mut bus);
        timer(&mut cpu);
        cpu.set_interrupt(true);
        assert_eq!(cpu.step(&mut bus), 8);
        assert_eq!(cpu.prescaler, 1);
        cpu.reset();
        timer(&mut cpu);
        assert_eq!(cpu.step(&mut bus), 9);
        assert_eq!(cpu.prescaler, 1);
    }

    #[test]
    fn register_loads_and_stores() {
        let program = [
            0x68, 0xc5, 0x12, 0x34, // RLDI R5, 1234
            0x68, 0xa5, // RSXD R5
            0x60, // IRX
            0x68, 0x66, // RLXA R6
            0x68, 0xb5, // RNX R5
        ];
        let (mut cpu, mut bus) = machine(Model::Cdp1806, 0x0100, &program);
        cpu.x = 2;
        cpu.r[2] = 0x2000;
        assert_eq!(cpu.step(&mut bus), 40);
        assert_eq!((cpu.r[5], cpu.t, cpu.pc()), (0x1234, 0x12, 0x0104));
        assert_eq!(cpu.step(&mut bus), 40);
        assert_eq!((bus.memory[0x2000], bus.memory[0x1fff]), (0x34, 0x12));
        assert_eq!((cpu.r[2], cpu.t), (0x1ffe, 0x34));
        cpu.step(&mut bus);
        assert_eq!(cpu.step(&mut bus), 40);
        assert_eq!((cpu.r[6], cpu.r[2], cpu.t), (0x1234, 0x2001, 0x12));
        assert_eq!(cpu.step(&mut bus), 32);
        assert_eq!((cpu.r[2], cpu.r[5], cpu.t), (0x1234, 0x1234, 0x34));
    }

    #[test]
    fn dbnz() {
        let (mut cpu, mut bus) = machine(Model::Cdp1806, 0x0100, &[0x68, 0x25, 0x01, 0x00]);
        cpu.r[5] = 3;
        for (r5, pc) in [(2, 0x0100), (1, 0x0100), (0, 0x0104)] {
            assert_eq!(cpu.step(&mut bus), 40);
            assert_eq!((cpu.r[5], cpu.pc()), (r5, pc));
        }
        let (mut cpu, mut bus) = machine(Model::Cdp1806, 0x0100, &[0x68, 0x25, 0x12, 0x34]);
        cpu.step(&mut bus);
        assert_eq!((cpu.r[5], cpu.pc()), (0xffff, 0x1234));
    }

    #[test]
    fn scal_and_sret() {
        let program = [0x68, 0x86, 0x02, 0x00, 0x00];
        let (mut cpu, mut bus) = machine(Model::Cdp1806, 0x0100, &program);
        bus.load(0x0200, &[0xf8, 0x99, 0x68, 0x96]);
        cpu.x = 2;
        cpu.r[2] = 0x0fff;
        cpu.r[6] = 0xabcd;
        assert_eq!(cpu.step(&mut bus), 80);
        assert_eq!(
            (cpu.pc(), cpu.r[6], cpu.r[2], cpu.t),
            (0x0200, 0x0104, 0x0ffd, 0x02)
        );
        assert_eq!((bus.memory[0x0fff], bus.memory[0x0ffe]), (0xcd, 0xab));
        cpu.step(&mut bus);
        assert_eq!(cpu.step(&mut bus), 64);
        assert_eq!(
            (cpu.pc(), cpu.r[6], cpu.r[2], cpu.t),
            (0x0104, 0xabcd, 0x0fff, 0xab)
        );
        assert_eq!(cpu.d, 0x99);
    }

    #[test]
    fn dsav() {
        let (mut cpu, mut bus) = machine(Model::Cdp1806, 0x0100, &[0x68, 0x76]);
        cpu.x = 2;
        cpu.r[2] = 0x1000;
        cpu.t = 0x5a;
        cpu.d = 0x81;
        cpu.df = true;
        assert_eq!(cpu.step(&mut bus), 48);
        assert_eq!(&bus.memory[0x0ffd..0x1000], &[0xc0, 0x81, 0x5a]);
        assert_eq!((cpu.r[2], cpu.d, cpu.df), (0x0ffd, 0xc0, true));
    }

    #[test]
    fn decimal_arithmetic() {
        let (mut cpu, mut bus) = machine(Model::Cdp1806, 0x0100, &[]);
        cpu.x = 4;
        cpu.r[4] = 0x2000;
        for op in [0xf4, 0xfc, 0x74, 0x7c, 0xf7, 0xff, 0x77, 0x7f] {
            for a in 0..100 {
                for b in 0..100 {
                    for c in [false, true] {
                        bus.load(0x0100, &[0x68, op, bcd(b)]);
                        bus.memory[0x2000] = bcd(b);
                        bus.reads.clear();
                        cpu.r[3] = 0x0100;
                        cpu.d = bcd(a);
                        cpu.df = c;
                        assert_eq!(cpu.step(&mut bus), 32);
                        let borrow = u32::from(!c);
                        let (value, df) = match op & 0xf7 {
                            // DADD, DADI; DADC, DACI
                            0xf4 => ((a + b) % 100, a + b > 99),
                            0x74 => ((a + b + 1 - borrow) % 100, a + b + 1 - borrow > 99),
                            // DSM, DSMI; DSMB, DSBI
                            0xf7 => ((a + 100 - b) % 100, a >= b),
                            _ => ((a + 200 - b - borrow) % 100, a >= b + borrow),
                        };
                        let got = (cpu.d, cpu.df);
                        assert_eq!(got, (bcd(value), df), "68 {op:02x}: {a} {b} {c}");
                        let immediate = op & 0x08 != 0;
                        assert_eq!(cpu.pc(), if immediate { 0x0103 } else { 0x0102 });
                    }
                }
            }
        }
    }

    #[test]
    fn timer_interrupt() {
        // LDI 2, LDC, STM, then a loop of BR.
        let program = [0xf8, 0x02, 0x68, 0x06, 0x68, 0x07, 0x30, 0x06];
        let (mut cpu, mut bus) = machine(Model::Cdp1806, 0x0100, &program);
        cpu.r[1] = 0x0300;
        assert_eq!(cpu.step(&mut bus), 16);
        assert_eq!(cpu.step(&mut bus), 24);
        assert_eq!((cpu.count, cpu.load), (2, 2));
        assert_eq!(cpu.step(&mut bus), 24);
        // A count every 32 machine cycles; the interrupt at the end of the instruction in which
        // the count of 1 goes back to the load value.
        assert_eq!(until_interrupt(&mut cpu, &mut bus), 64 * 8);
        assert_eq!((cpu.count, cpu.cil, cpu.t), (2, true, 0x03));
        assert_eq!(bus.q, [false]);
    }

    #[test]
    fn gec_reads_the_count() {
        // LDI 5, LDC, GEC, STM, a loop of BR.
        let program = [0xf8, 0x05, 0x68, 0x06, 0x68, 0x08, 0x68, 0x07, 0x30, 0x08];
        let (mut cpu, mut bus) = machine(Model::Cdp1806, 0x0100, &program);
        for _ in 0..3 {
            cpu.step(&mut bus);
        }
        assert_eq!(cpu.d, 5);
        cpu.step(&mut bus);
        // 2 × 32 machine cycles later.
        for _ in 0..32 {
            assert_eq!(cpu.step(&mut bus), 16);
        }
        assert_eq!((cpu.count, cpu.prescaler), (3, 0));
        bus.load(cpu.pc(), &[0x68, 0x08]);
        cpu.step(&mut bus);
        assert_eq!(cpu.d, 3);
    }

    #[test]
    fn etq_toggles_q_at_each_underflow() {
        // LDI 1, LDC, ETQ, CID, STM, a loop of BR.
        let program = [
            0xf8, 0x01, 0x68, 0x06, 0x68, 0x09, 0x68, 0x0d, 0x68, 0x07, 0x30, 0x0a,
        ];
        let (mut cpu, mut bus) = machine(Model::Cdp1806, 0x0100, &program);
        for _ in 0..5 {
            cpu.step(&mut bus);
        }
        for _ in 0..16 * 8 {
            assert_eq!(cpu.step(&mut bus), 16);
        }
        assert_eq!(
            bus.q,
            [false, true, false, true, false, true, false, true, false]
        );
        assert!(!cpu.q() && cpu.cil && cpu.p == 3);
    }

    #[test]
    fn bci_branches_on_cil_and_clears_it() {
        let program = [
            0xf8, 0x01, // LDI 1
            0x68, 0x06, // LDC
            0x68, 0x09, // ETQ
            0x68, 0x0d, // CID
            0x68, 0x07, // STM
            0x68, 0x3e, 0x0f, // BCI 0F
            0x30, 0x0a, // BR 0A
            0x00, // IDL
        ];
        let (mut cpu, mut bus) = machine(Model::Cdp1806, 0x0100, &program);
        run(&mut cpu, &mut bus);
        assert_eq!(cpu.pc(), 0x0110);
        assert!(!cpu.cil && !cpu.etq && cpu.q());
        assert_eq!(cpu.p, 3);
    }

    #[test]
    fn cie_lets_a_latched_counter_interrupt_in() {
        let program = [
            0xf8, 0x01, // LDI 1
            0x68, 0x06, // LDC
            0x68, 0x0d, // CID
            0x68, 0x01, // DTC: from 1 back to 1, CIL set
            0xf8, 0x11, // LDI 11
            0x68, 0x0c, // CIE
        ];
        let (mut cpu, mut bus) = machine(Model::Cdp1806, 0x0100, &program);
        for _ in 0..4 {
            cpu.step(&mut bus);
        }
        assert!(cpu.cil);
        assert_eq!(cpu.step(&mut bus), 16);
        assert_eq!(cpu.step(&mut bus), 24);
        assert_eq!(cpu.step(&mut bus), 8);
        assert_eq!((cpu.p, cpu.t), (1, 0x03));
    }

    #[test]
    fn dtc_counts_down() {
        // LDI 3, LDC, DTC × 3.
        let program = [0xf8, 0x03, 0x68, 0x06, 0x68, 0x01, 0x68, 0x01, 0x68, 0x01];
        let (mut cpu, mut bus) = machine(Model::Cdp1806, 0x0100, &program);
        cpu.ie = false;
        cpu.step(&mut bus);
        cpu.step(&mut bus);
        for (count, cil) in [(2, false), (1, false), (3, true)] {
            assert_eq!(cpu.step(&mut bus), 24);
            assert_eq!((cpu.count, cpu.cil), (count, cil));
        }
    }

    #[test]
    fn xid_masks_the_external_interrupt_and_bxi_sees_it() {
        let program = [
            0x68, 0x0b, // XID
            0x68, 0x3f, 0x06, // BXI 06
            0x00, // IDL
            0x68, 0x0a, // XIE
        ];
        let (mut cpu, mut bus) = machine(Model::Cdp1806, 0x0100, &program);
        cpu.r[1] = 0x0300;
        assert_eq!(cpu.step(&mut bus), 24);
        cpu.set_interrupt(true);
        assert_eq!(cpu.step(&mut bus), 24);
        assert_eq!(cpu.pc(), 0x0106);
        assert_eq!(cpu.step(&mut bus), 24);
        assert_eq!(cpu.step(&mut bus), 8);
        assert_eq!(cpu.p, 1);

        // BXI without the line.
        let (mut cpu, mut bus) = machine(Model::Cdp1806, 0x0100, &program);
        cpu.step(&mut bus);
        cpu.step(&mut bus);
        assert_eq!(cpu.pc(), 0x0105);
    }

    #[test]
    fn event_counter() {
        // LDI 3, LDC, SCM1, a loop of BR.
        let program = [0xf8, 0x03, 0x68, 0x06, 0x68, 0x05, 0x30, 0x06];
        let (mut cpu, mut bus) = machine(Model::Cdp1806, 0x0100, &program);
        cpu.r[1] = 0x0300;
        // EF1 asserted already when the counter starts: no event.
        bus.ef[0] = true;
        for _ in 0..13 {
            cpu.step(&mut bus);
        }
        assert_eq!(cpu.count, 3);
        for count in [2, 1] {
            bus.ef[0] = false;
            cpu.step(&mut bus);
            // EF2 does not count.
            bus.ef[1] = !bus.ef[1];
            cpu.step(&mut bus);
            bus.ef[0] = true;
            cpu.step(&mut bus);
            assert_eq!(cpu.count, count);
            assert_eq!(cpu.p, 3);
        }
        bus.ef[0] = false;
        cpu.step(&mut bus);
        bus.ef[0] = true;
        assert_eq!(cpu.step(&mut bus), 16);
        assert_eq!((cpu.count, cpu.cil), (3, true));
        assert_eq!(cpu.step(&mut bus), 8);
        assert_eq!(cpu.p, 1);

        // SCM2 counts on EF2.
        let program = [0xf8, 0x02, 0x68, 0x06, 0x68, 0x03, 0x30, 0x06];
        let (mut cpu, mut bus) = machine(Model::Cdp1806, 0x0100, &program);
        for _ in 0..3 {
            cpu.step(&mut bus);
        }
        bus.ef[0] = true;
        cpu.step(&mut bus);
        assert_eq!(cpu.count, 2);
        bus.ef[1] = true;
        cpu.step(&mut bus);
        assert_eq!(cpu.count, 1);
    }

    #[test]
    fn pulse_counter() {
        // LDI 0 (256), LDC, SPM2, a loop of BR.
        let program = [0xf8, 0x00, 0x68, 0x06, 0x68, 0x02, 0x30, 0x06];
        let (mut cpu, mut bus) = machine(Model::Cdp1806, 0x0100, &program);
        cpu.r[1] = 0x0300;
        bus.ef[1] = true;
        for _ in 0..3 {
            cpu.step(&mut bus);
        }
        // A count each machine cycle while EF2 is asserted.
        for _ in 0..10 {
            assert_eq!(cpu.step(&mut bus), 16);
        }
        assert_eq!(cpu.count, 236);
        // EF1 does not stop it.
        bus.ef[0] = true;
        cpu.step(&mut bus);
        bus.ef[0] = false;
        cpu.step(&mut bus);
        assert_eq!(cpu.count, 232);
        // The pulse ends: the counter stops and sets CIL.
        bus.ef[1] = false;
        assert_eq!(cpu.step(&mut bus), 16);
        assert_eq!(
            (cpu.count, cpu.cil, cpu.counter),
            (232, true, Counter::Stopped)
        );
        assert_eq!(cpu.step(&mut bus), 8);
        assert_eq!(cpu.p, 1);
    }

    #[test]
    fn ldc_on_a_running_counter_sets_its_load_value() {
        // LDI 4, LDC, STM, LDI 9, LDC, a loop of BR.
        let program = [
            0xf8, 0x04, 0x68, 0x06, 0x68, 0x07, 0xf8, 0x09, 0x68, 0x06, 0x30, 0x0a,
        ];
        let (mut cpu, mut bus) = machine(Model::Cdp1806, 0x0100, &program);
        cpu.r[1] = 0x0300;
        for _ in 0..5 {
            cpu.step(&mut bus);
        }
        assert_eq!((cpu.count, cpu.load, cpu.prescaler), (4, 9, 5));
        // The count runs out 4 × 32 machine cycles after STM, in the fetch of a BR: the interrupt
        // after its execute cycle.
        assert_eq!(until_interrupt(&mut cpu, &mut bus), (4 * 32 - 5 + 1) * 8);
        assert_eq!(cpu.count, 9);
    }

    #[test]
    fn stpc_stops_the_counter() {
        // LDI 1, LDC, STM, STPC, a loop of BR.
        let program = [0xf8, 0x01, 0x68, 0x06, 0x68, 0x07, 0x68, 0x00, 0x30, 0x08];
        let (mut cpu, mut bus) = machine(Model::Cdp1806, 0x0100, &program);
        cpu.r[1] = 0x0300;
        for _ in 0..1000 {
            cpu.step(&mut bus);
        }
        assert_eq!((cpu.p, cpu.count, cpu.prescaler, cpu.cil), (3, 1, 0, false));
    }

    #[test]
    fn reset_on_the_1806() {
        let program = [
            0xf8, 0x01, // LDI 1
            0x68, 0x06, // LDC
            0x68, 0x09, // ETQ
            0x68, 0x0b, // XID
            0x68, 0x0d, // CID
            0x68, 0x01, // DTC
            0x68, 0x07, // STM
        ];
        let (mut cpu, mut bus) = machine(Model::Cdp1806, 0x0100, &program);
        for _ in 0..7 {
            cpu.step(&mut bus);
        }
        assert!(cpu.etq && !cpu.xie && !cpu.cie && cpu.cil && cpu.counter == Counter::Timer);
        assert!(cpu.q());
        cpu.reset();
        assert!(!cpu.etq && cpu.xie && cpu.cie && !cpu.cil && cpu.counter == Counter::Stopped);
        assert_eq!(cpu.step(&mut bus), 9);
        assert!(!cpu.q());
        assert_eq!(bus.q, [false, true, false]);
    }

    #[test]
    fn idle_stops_the_1806_timer() {
        // LDI 1, LDC, STM, IDL.
        let program = [0xf8, 0x01, 0x68, 0x06, 0x68, 0x07, 0x00, 0xf8, 0x77, 0x00];
        let (mut cpu, mut bus) = machine(Model::Cdp1806, 0x0100, &program);
        bus.load(0x0300, &RETURN);
        cpu.r[1] = 0x0300;
        cpu.r[2] = 0x0fff;
        run(&mut cpu, &mut bus);
        // Counted in IDL's fetch and execute cycles, then no more.
        assert_eq!(cpu.prescaler, 2);
        for _ in 0..1000 {
            assert_eq!(cpu.step(&mut bus), 8);
        }
        assert_eq!((cpu.prescaler, cpu.count, cpu.cil, cpu.p), (2, 1, false, 3));
        // An external interrupt still ends it.
        cpu.hold_interrupt();
        assert_eq!(cpu.step(&mut bus), 8);
        assert_eq!(cpu.p, 1);
        run(&mut cpu, &mut bus);
        assert_eq!(cpu.d, 0x77);
    }

    #[test]
    fn long_branch_looks_at_its_condition_in_each_cycle() {
        // LDI 1, LDC, ETQ, CID, SPM1 with EF1 asserted: Q toggles in every machine cycle.
        let program = [
            0xf8, 0x01, 0x68, 0x06, 0x68, 0x09, 0x68, 0x0d, 0x68, 0x04, // set-up
            0xc1, 0x12, 0x34, // LBQ 1234
        ];
        let (mut cpu, mut bus) = machine(Model::Cdp1806, 0x0100, &program);
        bus.ef[0] = true;
        for _ in 0..5 {
            cpu.step(&mut bus);
        }
        assert!(!cpu.q());
        cpu.b = 0x77;
        // Q on at the fetch, off in the first execute cycle (the address's first byte passed), on
        // in the second (a branch with the holding register as it was), as in MAME.
        assert_eq!(cpu.step(&mut bus), 24);
        assert!(cpu.q());
        assert_eq!(cpu.pc(), 0x7734);
    }

    /// The RCA interrupt routine: D and T saved on the R2 stack, R7 counting the interrupts, R1
    /// left at the entry by RET. `extra` runs before the count.
    fn counting_routine(extra: &[u8]) -> Vec<u8> {
        let mut routine = vec![
            0x72, // LDXA: D back
            0x70, // RET
            0x22, // entry: DEC R2
            0x78, // SAV
            0x22, // DEC R2
            0x52, // STR R2: D saved
        ];
        routine.extend(extra);
        routine.extend([0x17, 0x30, 0x00]); // INC R7, BR to the exit
        routine
    }

    #[test]
    fn periodic_interrupts_on_the_1802() {
        // As on the Mephisto I–III: an interrupt held every 0x10000 clocks.
        let (mut cpu, mut bus) = machine(Model::Cdp1802, 0x0100, &[0x30, 0x00]);
        bus.load(0x0300, &counting_routine(&[]));
        cpu.x = 2;
        cpu.r[1] = 0x0302;
        cpu.r[2] = 0x0fff;
        let period = 0x10000;
        let mut next = period;
        while cpu.cycles < 10 * period + period / 2 {
            if cpu.cycles >= next {
                cpu.hold_interrupt();
                next += period;
            }
            cpu.step(&mut bus);
        }
        assert_eq!((cpu.r[7], cpu.r[2], cpu.r[1]), (10, 0x0fff, 0x0302));
        assert_eq!((cpu.p, cpu.x, cpu.ie), (3, 2, true));
    }

    #[test]
    fn timer_interrupts_on_the_1806() {
        // As on the MM I: the timer's interrupt, its latch cleared by BCI in the routine.
        let program = [0xf8, 0x04, 0x68, 0x06, 0x68, 0x07, 0x30, 0x06];
        let (mut cpu, mut bus) = machine(Model::Cdp1806, 0x0100, &program);
        bus.load(0x0300, &counting_routine(&[0x68, 0x3e, 0x09]));
        cpu.x = 2;
        cpu.r[1] = 0x0302;
        cpu.r[2] = 0x0fff;
        for _ in 0..3 {
            cpu.step(&mut bus);
        }
        let start = cpu.cycles;
        while cpu.cycles - start < (10 * 4 * 32 + 64) * 8 {
            cpu.step(&mut bus);
        }
        assert_eq!((cpu.r[7], cpu.r[2], cpu.r[1]), (10, 0x0fff, 0x0302));
        assert_eq!((cpu.p, cpu.x, cpu.ie, cpu.cil), (3, 2, true, false));
    }

    #[test]
    fn a_clone_is_a_snapshot() {
        let program = [0xf8, 0x04, 0x68, 0x06, 0x68, 0x07, 0x30, 0x06];
        let (mut cpu, mut bus) = machine(Model::Cdp1806, 0x0100, &program);
        bus.load(0x0300, &counting_routine(&[0x68, 0x3e, 0x09]));
        cpu.x = 2;
        cpu.r[1] = 0x0302;
        cpu.r[2] = 0x0fff;
        for _ in 0..100 {
            cpu.step(&mut bus);
        }
        let mut copy = cpu.clone();
        let mut copy_bus = TestBus::new();
        copy_bus.memory.clone_from(&bus.memory);
        for _ in 0..1000 {
            assert_eq!(cpu.step(&mut bus), copy.step(&mut copy_bus));
        }
        assert_eq!(cpu, copy);
        assert_eq!(bus.memory, copy_bus.memory);
    }
}
