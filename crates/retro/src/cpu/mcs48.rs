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
    timer: u8,
    /// Machine cycles towards the timer's next count (5 bits).
    prescaler: u8,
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
    /// Clock cycles run.
    cycles: u64,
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
            prescaler: 0,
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
            cycles: 0,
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
    /// returns the clock cycles it took.
    pub fn step<B: Bus>(&mut self, bus: &mut B) -> u32 {
        let start = self.cycles;
        if !self.irq_in_progress {
            if self.irq_line && self.external_irq_enabled {
                self.burn(bus, 2);
                self.irq_in_progress = true;
                // A JNI that just missed the line jumps after all (as MAME does).
                if self.irq_polled {
                    self.pc = next(self.prev_pc);
                    self.jump_if(bus, true);
                }
                self.call(EXTERNAL_VECTOR);
            } else if self.timer_overflow && self.timer_irq_enabled {
                self.burn(bus, 2);
                self.irq_in_progress = true;
                self.call(TIMER_VECTOR);
                self.timer_overflow = false;
            }
        }
        self.irq_polled = false;
        self.prev_pc = self.pc;
        let op = self.fetch(bus);
        self.execute(bus, op);
        (self.cycles - start) as u32
    }

    /// Clock cycles run since power-on.
    pub fn cycles(&self) -> u64 {
        self.cycles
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
        self.timer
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

    /// Lets `count` machine cycles go by: the timer or the counter advances.
    #[inline(always)]
    fn burn<B: Bus>(&mut self, bus: &mut B, count: u8) {
        self.cycles += u64::from(count) * u64::from(CLOCKS_PER_CYCLE);
        if self.timecount == 0 {
            return;
        }
        let mut overflow = false;
        if self.timecount & TIMER != 0 {
            let old = self.timer;
            self.prescaler += count;
            self.timer = self.timer.wrapping_add(self.prescaler >> 5);
            self.prescaler &= 0x1f;
            overflow = self.timer < old;
        } else {
            // T1 sampled once a machine cycle: a high then a low sample count one.
            for _ in 0..count {
                self.t1_history = (self.t1_history << 1) | u8::from(bus.test(1));
                if self.t1_history & 3 == 2 {
                    self.timer = self.timer.wrapping_add(1);
                    overflow |= self.timer == 0;
                }
            }
        }
        if overflow {
            self.timer_flag = true;
            // With its interrupt disabled, an overflow is not kept for later.
            if self.timer_irq_enabled {
                self.timer_overflow = true;
            }
        }
    }

    /// The byte at the PC, which counts within its 2 KB bank.
    #[inline(always)]
    fn fetch<B: Bus>(&mut self, bus: &mut B) -> u8 {
        let address = self.pc;
        self.pc = next(address);
        bus.program_read(address)
    }

    fn update_bank(&mut self) {
        self.bank = if self.psw & BANK != 0 { 24 } else { 0 };
    }

    #[inline(always)]
    fn reg(&self, n: u8) -> u8 {
        self.ram[usize::from(self.bank | (n & 7))]
    }

    #[inline(always)]
    fn set_reg(&mut self, n: u8, value: u8) {
        self.ram[usize::from(self.bank | (n & 7))] = value;
    }

    /// The internal RAM address in R0 or R1 (`n`'s low bit).
    #[inline(always)]
    fn indirect(&self, n: u8) -> usize {
        usize::from(self.reg(n & 1) & self.ram_mask)
    }

    fn add(&mut self, value: u8, carry_in: u8) {
        let sum = u16::from(self.a) + u16::from(value) + u16::from(carry_in);
        let low = (self.a & 0x0f) + (value & 0x0f) + carry_in;
        self.psw &= !(CARRY | AUX_CARRY);
        if low > 0x0f {
            self.psw |= AUX_CARRY;
        }
        if sum > 0xff {
            self.psw |= CARRY;
        }
        self.a = sum as u8;
    }

    fn carry(&self) -> u8 {
        self.psw >> 7
    }

    /// Jumps within the current memory bank, or bank 0 during an interrupt.
    fn jump(&mut self, address: u16) {
        let a11 = if self.irq_in_progress { 0 } else { self.a11 };
        self.pc = address | a11;
    }

    fn call(&mut self, address: u16) {
        let sp = self.psw & 7;
        self.ram[usize::from(8 + 2 * sp)] = self.pc as u8;
        self.ram[usize::from(9 + 2 * sp)] = ((self.pc >> 8) as u8 & 0x0f) | (self.psw & 0xf0);
        self.psw = (self.psw & 0xf0) | ((sp + 1) & 7);
        self.jump(address);
    }

    /// Pops the PC (12 bits, 11 during an interrupt) and the stack entry's PSW nibble.
    fn pop(&mut self) -> u8 {
        let sp = self.psw.wrapping_sub(1) & 7;
        let low = self.ram[usize::from(8 + 2 * sp)];
        let high = self.ram[usize::from(9 + 2 * sp)];
        let mask = if self.irq_in_progress { 0x7ff } else { 0xfff };
        self.pc = ((u16::from(high) << 8) | u16::from(low)) & mask;
        self.psw = (self.psw & 0xf0) | sp;
        high & 0xf0
    }

    /// A conditional jump: its operand replaces the low byte of the PC, in the page of the
    /// operand.
    #[inline(always)]
    fn jump_if<B: Bus>(&mut self, bus: &mut B, condition: bool) {
        let page = self.pc & 0xf00;
        let offset = self.fetch(bus);
        if condition {
            self.pc = page | u16::from(offset);
        }
    }

    fn expander<B: Bus>(&mut self, bus: &mut B, operation: u8, port: u8) {
        self.p2 = (self.p2 & 0xf0) | (operation << 2) | (port & 3);
        bus.port_write(Port::P2, self.p2);
        bus.prog_write(false);
        if operation == EXPANDER_READ {
            self.p2 |= 0x0f;
            bus.port_write(Port::P2, self.p2);
            self.a = bus.port_read(Port::P2) & 0x0f;
        } else {
            self.p2 = (self.p2 & 0xf0) | (self.a & 0x0f);
            bus.port_write(Port::P2, self.p2);
        }
        bus.prog_write(true);
    }

    fn decimal_adjust(&mut self) {
        if self.a & 0x0f > 9 || self.psw & AUX_CARRY != 0 {
            if self.a > 0xf9 {
                self.psw |= CARRY;
            }
            self.a = self.a.wrapping_add(0x06);
        }
        if self.a & 0xf0 > 0x90 || self.psw & CARRY != 0 {
            self.a = self.a.wrapping_add(0x60);
            self.psw |= CARRY;
        }
    }

    fn execute<B: Bus>(&mut self, bus: &mut B, op: u8) {
        match op {
            // NOP
            0x00 => self.burn(bus, 1),
            // OUTL BUS,A
            0x02 => {
                self.burn(bus, 2);
                bus.port_write(Port::Bus, self.a);
            }
            // ADD A,#n
            0x03 => {
                self.burn(bus, 2);
                let n = self.fetch(bus);
                self.add(n, 0);
            }
            // JMP: the opcode's top three bits are the address's bits 8–10.
            0x04 | 0x24 | 0x44 | 0x64 | 0x84 | 0xa4 | 0xc4 | 0xe4 => {
                self.burn(bus, 2);
                let low = self.fetch(bus);
                self.jump((u16::from(op >> 5) << 8) | u16::from(low));
            }
            // EN I
            0x05 => {
                self.burn(bus, 1);
                self.external_irq_enabled = true;
            }
            // DEC A
            0x07 => {
                self.burn(bus, 1);
                self.a = self.a.wrapping_sub(1);
            }
            // INS A,BUS
            0x08 => {
                self.burn(bus, 2);
                self.a = bus.port_read(Port::Bus);
            }
            // IN A,P1
            0x09 => {
                self.burn(bus, 2);
                self.a = bus.port_read(Port::P1) & self.p1;
            }
            // IN A,P2
            0x0a => {
                self.burn(bus, 2);
                self.a = bus.port_read(Port::P2) & self.p2;
            }
            // MOVD A,P4–P7
            0x0c..=0x0f => {
                self.burn(bus, 2);
                self.expander(bus, EXPANDER_READ, op);
            }
            // INC @R0, @R1
            0x10 | 0x11 => {
                self.burn(bus, 1);
                let address = self.indirect(op);
                self.ram[address] = self.ram[address].wrapping_add(1);
            }
            // JB0–JB7: the opcode's top three bits are the bit.
            0x12 | 0x32 | 0x52 | 0x72 | 0x92 | 0xb2 | 0xd2 | 0xf2 => {
                self.burn(bus, 2);
                let set = self.a & (1 << (op >> 5)) != 0;
                self.jump_if(bus, set);
            }
            // ADDC A,#n
            0x13 => {
                self.burn(bus, 2);
                let n = self.fetch(bus);
                self.add(n, self.carry());
            }
            // CALL
            0x14 | 0x34 | 0x54 | 0x74 | 0x94 | 0xb4 | 0xd4 | 0xf4 => {
                self.burn(bus, 2);
                let low = self.fetch(bus);
                self.call((u16::from(op >> 5) << 8) | u16::from(low));
            }
            // DIS I
            0x15 => {
                self.burn(bus, 1);
                self.external_irq_enabled = false;
            }
            // JTF
            0x16 => {
                self.burn(bus, 2);
                let flag = self.timer_flag;
                self.jump_if(bus, flag);
                self.timer_flag = false;
            }
            // INC A
            0x17 => {
                self.burn(bus, 1);
                self.a = self.a.wrapping_add(1);
            }
            // INC Rr
            0x18..=0x1f => {
                self.burn(bus, 1);
                self.set_reg(op, self.reg(op).wrapping_add(1));
            }
            // XCH A,@R0, @R1
            0x20 | 0x21 => {
                self.burn(bus, 1);
                let address = self.indirect(op);
                std::mem::swap(&mut self.a, &mut self.ram[address]);
            }
            // MOV A,#n
            0x23 => {
                self.burn(bus, 2);
                self.a = self.fetch(bus);
            }
            // EN TCNTI
            0x25 => {
                self.burn(bus, 1);
                self.timer_irq_enabled = true;
            }
            // JNT0
            0x26 => {
                self.burn(bus, 2);
                let low = !bus.test(0);
                self.jump_if(bus, low);
            }
            // CLR A
            0x27 => {
                self.burn(bus, 1);
                self.a = 0;
            }
            // XCH A,Rr
            0x28..=0x2f => {
                self.burn(bus, 1);
                let r = self.reg(op);
                self.set_reg(op, self.a);
                self.a = r;
            }
            // XCHD A,@R0, @R1
            0x30 | 0x31 => {
                self.burn(bus, 1);
                let address = self.indirect(op);
                let old = self.ram[address];
                self.ram[address] = (old & 0xf0) | (self.a & 0x0f);
                self.a = (self.a & 0xf0) | (old & 0x0f);
            }
            // DIS TCNTI: a pending timer interrupt is dropped too.
            0x35 => {
                self.burn(bus, 1);
                self.timer_irq_enabled = false;
                self.timer_overflow = false;
            }
            // JT0
            0x36 => {
                self.burn(bus, 2);
                let high = bus.test(0);
                self.jump_if(bus, high);
            }
            // CPL A
            0x37 => {
                self.burn(bus, 1);
                self.a = !self.a;
            }
            // OUTL P1,A
            0x39 => {
                self.burn(bus, 2);
                self.p1 = self.a;
                bus.port_write(Port::P1, self.p1);
            }
            // OUTL P2,A
            0x3a => {
                self.burn(bus, 2);
                self.p2 = self.a;
                bus.port_write(Port::P2, self.p2);
            }
            // MOVD P4–P7,A
            0x3c..=0x3f => {
                self.burn(bus, 2);
                self.expander(bus, EXPANDER_WRITE, op);
            }
            // ORL A,@R0, @R1
            0x40 | 0x41 => {
                self.burn(bus, 1);
                self.a |= self.ram[self.indirect(op)];
            }
            // MOV A,T
            0x42 => {
                self.burn(bus, 1);
                self.a = self.timer;
            }
            // ORL A,#n
            0x43 => {
                self.burn(bus, 2);
                self.a |= self.fetch(bus);
            }
            // STRT CNT: T1's level is the counter's starting point.
            0x45 => {
                self.burn(bus, 1);
                if self.timecount & COUNTER == 0 {
                    self.t1_history = u8::from(bus.test(1));
                }
                self.timecount = COUNTER;
            }
            // JNT1
            0x46 => {
                self.burn(bus, 2);
                let low = !bus.test(1);
                self.jump_if(bus, low);
            }
            // SWAP A
            0x47 => {
                self.burn(bus, 1);
                self.a = self.a.rotate_left(4);
            }
            // ORL A,Rr
            0x48..=0x4f => {
                self.burn(bus, 1);
                self.a |= self.reg(op);
            }
            // ANL A,@R0, @R1
            0x50 | 0x51 => {
                self.burn(bus, 1);
                self.a &= self.ram[self.indirect(op)];
            }
            // ANL A,#n
            0x53 => {
                self.burn(bus, 2);
                self.a &= self.fetch(bus);
            }
            // STRT T: the prescaler starts from 0.
            0x55 => {
                self.burn(bus, 1);
                self.timecount = TIMER;
                self.prescaler = 0;
            }
            // JT1
            0x56 => {
                self.burn(bus, 2);
                let high = bus.test(1);
                self.jump_if(bus, high);
            }
            // DA A
            0x57 => {
                self.burn(bus, 1);
                self.decimal_adjust();
            }
            // ANL A,Rr
            0x58..=0x5f => {
                self.burn(bus, 1);
                self.a &= self.reg(op);
            }
            // ADD A,@R0, @R1
            0x60 | 0x61 => {
                self.burn(bus, 1);
                self.add(self.ram[self.indirect(op)], 0);
            }
            // MOV T,A
            0x62 => {
                self.burn(bus, 1);
                self.timer = self.a;
            }
            // STOP TCNT
            0x65 => {
                self.burn(bus, 1);
                self.timecount = 0;
            }
            // RRC A
            0x67 => {
                self.burn(bus, 1);
                let carry = self.a << 7;
                self.a = (self.a >> 1) | (self.psw & CARRY);
                self.psw = (self.psw & !CARRY) | carry;
            }
            // ADD A,Rr
            0x68..=0x6f => {
                self.burn(bus, 1);
                self.add(self.reg(op), 0);
            }
            // ADDC A,@R0, @R1
            0x70 | 0x71 => {
                self.burn(bus, 1);
                self.add(self.ram[self.indirect(op)], self.carry());
            }
            // ENT0 CLK: the clock on T0 is not modelled.
            0x75 => self.burn(bus, 1),
            // JF1
            0x76 => {
                self.burn(bus, 2);
                let f1 = self.f1;
                self.jump_if(bus, f1);
            }
            // RR A
            0x77 => {
                self.burn(bus, 1);
                self.a = self.a.rotate_right(1);
            }
            // ADDC A,Rr
            0x78..=0x7f => {
                self.burn(bus, 1);
                self.add(self.reg(op), self.carry());
            }
            // MOVX A,@R0, @R1
            0x80 | 0x81 => {
                self.burn(bus, 2);
                self.a = bus.data_read(self.reg(op & 1));
            }
            // RET: the PSW stays.
            0x83 => {
                self.burn(bus, 2);
                self.pop();
            }
            // CLR F0
            0x85 => {
                self.burn(bus, 1);
                self.psw &= !F0;
            }
            // JNI: jumps while INT is asserted.
            0x86 => {
                self.burn(bus, 2);
                self.irq_polled = !self.irq_line;
                let line = self.irq_line;
                self.jump_if(bus, line);
            }
            // ORL BUS,#n
            0x88 => {
                self.burn(bus, 2);
                let pins = bus.port_read(Port::Bus);
                let n = self.fetch(bus);
                bus.port_write(Port::Bus, pins | n);
            }
            // ORL P1,#n
            0x89 => {
                self.burn(bus, 2);
                self.p1 |= self.fetch(bus);
                bus.port_write(Port::P1, self.p1);
            }
            // ORL P2,#n
            0x8a => {
                self.burn(bus, 2);
                self.p2 |= self.fetch(bus);
                bus.port_write(Port::P2, self.p2);
            }
            // ORLD P4–P7,A
            0x8c..=0x8f => {
                self.burn(bus, 2);
                self.expander(bus, EXPANDER_OR, op);
            }
            // MOVX @R0, @R1,A
            0x90 | 0x91 => {
                self.burn(bus, 2);
                bus.data_write(self.reg(op & 1), self.a);
            }
            // RETR: the interrupt ends, the PSW's upper nibble comes back.
            0x93 => {
                self.burn(bus, 2);
                self.irq_in_progress = false;
                let flags = self.pop();
                self.psw = flags | (self.psw & 7);
                self.update_bank();
            }
            // CPL F0
            0x95 => {
                self.burn(bus, 1);
                self.psw ^= F0;
            }
            // JNZ
            0x96 => {
                self.burn(bus, 2);
                let nonzero = self.a != 0;
                self.jump_if(bus, nonzero);
            }
            // CLR C
            0x97 => {
                self.burn(bus, 1);
                self.psw &= !CARRY;
            }
            // ANL BUS,#n
            0x98 => {
                self.burn(bus, 2);
                let pins = bus.port_read(Port::Bus);
                let n = self.fetch(bus);
                bus.port_write(Port::Bus, pins & n);
            }
            // ANL P1,#n
            0x99 => {
                self.burn(bus, 2);
                self.p1 &= self.fetch(bus);
                bus.port_write(Port::P1, self.p1);
            }
            // ANL P2,#n
            0x9a => {
                self.burn(bus, 2);
                self.p2 &= self.fetch(bus);
                bus.port_write(Port::P2, self.p2);
            }
            // ANLD P4–P7,A
            0x9c..=0x9f => {
                self.burn(bus, 2);
                self.expander(bus, EXPANDER_AND, op);
            }
            // MOV @R0, @R1,A
            0xa0 | 0xa1 => {
                self.burn(bus, 1);
                let address = self.indirect(op);
                self.ram[address] = self.a;
            }
            // MOVP A,@A: in the page of the byte after the opcode.
            0xa3 => {
                self.burn(bus, 2);
                self.a = bus.program_read((self.pc & 0xf00) | u16::from(self.a));
            }
            // CLR F1
            0xa5 => {
                self.burn(bus, 1);
                self.f1 = false;
            }
            // CPL C
            0xa7 => {
                self.burn(bus, 1);
                self.psw ^= CARRY;
            }
            // MOV Rr,A
            0xa8..=0xaf => {
                self.burn(bus, 1);
                self.set_reg(op, self.a);
            }
            // MOV @R0, @R1,#n
            0xb0 | 0xb1 => {
                self.burn(bus, 2);
                let n = self.fetch(bus);
                let address = self.indirect(op);
                self.ram[address] = n;
            }
            // JMPP @A: to the byte read in the page of the byte after the opcode.
            0xb3 => {
                self.burn(bus, 2);
                let page = self.pc & 0xf00;
                self.pc = page | u16::from(bus.program_read(page | u16::from(self.a)));
            }
            // CPL F1
            0xb5 => {
                self.burn(bus, 1);
                self.f1 = !self.f1;
            }
            // JF0
            0xb6 => {
                self.burn(bus, 2);
                let f0 = self.psw & F0 != 0;
                self.jump_if(bus, f0);
            }
            // MOV Rr,#n
            0xb8..=0xbf => {
                self.burn(bus, 2);
                let n = self.fetch(bus);
                self.set_reg(op, n);
            }
            // SEL RB0
            0xc5 => {
                self.burn(bus, 1);
                self.psw &= !BANK;
                self.update_bank();
            }
            // JZ
            0xc6 => {
                self.burn(bus, 2);
                let zero = self.a == 0;
                self.jump_if(bus, zero);
            }
            // MOV A,PSW
            0xc7 => {
                self.burn(bus, 1);
                self.a = self.psw | PSW_UNUSED;
            }
            // DEC Rr
            0xc8..=0xcf => {
                self.burn(bus, 1);
                self.set_reg(op, self.reg(op).wrapping_sub(1));
            }
            // XRL A,@R0, @R1
            0xd0 | 0xd1 => {
                self.burn(bus, 1);
                self.a ^= self.ram[self.indirect(op)];
            }
            // XRL A,#n
            0xd3 => {
                self.burn(bus, 2);
                self.a ^= self.fetch(bus);
            }
            // SEL RB1
            0xd5 => {
                self.burn(bus, 1);
                self.psw |= BANK;
                self.update_bank();
            }
            // MOV PSW,A
            0xd7 => {
                self.burn(bus, 1);
                self.psw = self.a & !PSW_UNUSED;
                self.update_bank();
            }
            // XRL A,Rr
            0xd8..=0xdf => {
                self.burn(bus, 1);
                self.a ^= self.reg(op);
            }
            // MOVP3 A,@A: page 3, whatever the bank.
            0xe3 => {
                self.burn(bus, 2);
                self.a = bus.program_read(0x300 | u16::from(self.a));
            }
            // SEL MB0
            0xe5 => {
                self.burn(bus, 1);
                self.a11 = 0;
            }
            // JNC
            0xe6 => {
                self.burn(bus, 2);
                let clear = self.psw & CARRY == 0;
                self.jump_if(bus, clear);
            }
            // RL A
            0xe7 => {
                self.burn(bus, 1);
                self.a = self.a.rotate_left(1);
            }
            // DJNZ Rr
            0xe8..=0xef => {
                self.burn(bus, 2);
                let r = self.reg(op).wrapping_sub(1);
                self.set_reg(op, r);
                self.jump_if(bus, r != 0);
            }
            // MOV A,@R0, @R1
            0xf0 | 0xf1 => {
                self.burn(bus, 1);
                self.a = self.ram[self.indirect(op)];
            }
            // SEL MB1
            0xf5 => {
                self.burn(bus, 1);
                self.a11 = 0x800;
            }
            // JC
            0xf6 => {
                self.burn(bus, 2);
                let set = self.psw & CARRY != 0;
                self.jump_if(bus, set);
            }
            // RLC A
            0xf7 => {
                self.burn(bus, 1);
                let carry = self.a & 0x80;
                self.a = (self.a << 1) | self.carry();
                self.psw = (self.psw & !CARRY) | carry;
            }
            // MOV A,Rr
            0xf8..=0xff => {
                self.burn(bus, 1);
                self.a = self.reg(op);
            }
            // Not instructions: a machine cycle, nothing done.
            0x01
            | 0x06
            | 0x0b
            | 0x22
            | 0x33
            | 0x38
            | 0x3b
            | 0x63
            | 0x66
            | 0x73
            | 0x82
            | 0x87
            | 0x8b
            | 0x9b
            | 0xa2
            | 0xa6
            | 0xb7
            | 0xc0..=0xc3
            | 0xd6
            | 0xe0..=0xe2
            | 0xf3 => self.burn(bus, 1),
        }
    }
}

/// The address after `pc`, in the same 2 KB bank.
#[inline(always)]
fn next(pc: u16) -> u16 {
    ((pc + 1) & 0x7ff) | (pc & 0x800)
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOP: u8 = 0x00;
    const OUTL_BUS: u8 = 0x02;
    const ADD_N: u8 = 0x03;
    const EN_I: u8 = 0x05;
    const DEC_A: u8 = 0x07;
    const INS_BUS: u8 = 0x08;
    const IN_P1: u8 = 0x09;
    const IN_P2: u8 = 0x0a;
    const ADDC_N: u8 = 0x13;
    const DIS_I: u8 = 0x15;
    const JTF: u8 = 0x16;
    const INC_A: u8 = 0x17;
    const MOV_A_N: u8 = 0x23;
    const EN_TCNTI: u8 = 0x25;
    const JNT0: u8 = 0x26;
    const CLR_A: u8 = 0x27;
    const DIS_TCNTI: u8 = 0x35;
    const JT0: u8 = 0x36;
    const CPL_A: u8 = 0x37;
    const OUTL_P1: u8 = 0x39;
    const OUTL_P2: u8 = 0x3a;
    const MOV_A_T: u8 = 0x42;
    const ORL_N: u8 = 0x43;
    const STRT_CNT: u8 = 0x45;
    const JNT1: u8 = 0x46;
    const SWAP: u8 = 0x47;
    const ANL_N: u8 = 0x53;
    const STRT_T: u8 = 0x55;
    const JT1: u8 = 0x56;
    const DA: u8 = 0x57;
    const MOV_T_A: u8 = 0x62;
    const STOP_TCNT: u8 = 0x65;
    const RRC: u8 = 0x67;
    const JF1: u8 = 0x76;
    const RR: u8 = 0x77;
    const RET: u8 = 0x83;
    const CLR_F0: u8 = 0x85;
    const JNI: u8 = 0x86;
    const ORL_BUS: u8 = 0x88;
    const ORL_P1: u8 = 0x89;
    const ORL_P2: u8 = 0x8a;
    const RETR: u8 = 0x93;
    const CPL_F0: u8 = 0x95;
    const JNZ: u8 = 0x96;
    const CLR_C: u8 = 0x97;
    const ANL_BUS: u8 = 0x98;
    const ANL_P1: u8 = 0x99;
    const ANL_P2: u8 = 0x9a;
    const MOVP: u8 = 0xa3;
    const CLR_F1: u8 = 0xa5;
    const CPL_C: u8 = 0xa7;
    const JMPP: u8 = 0xb3;
    const CPL_F1: u8 = 0xb5;
    const JF0: u8 = 0xb6;
    const SEL_RB0: u8 = 0xc5;
    const JZ: u8 = 0xc6;
    const MOV_A_PSW: u8 = 0xc7;
    const XRL_N: u8 = 0xd3;
    const SEL_RB1: u8 = 0xd5;
    const MOV_PSW_A: u8 = 0xd7;
    const MOVP3: u8 = 0xe3;
    const SEL_MB0: u8 = 0xe5;
    const JNC: u8 = 0xe6;
    const RL: u8 = 0xe7;
    const SEL_MB1: u8 = 0xf5;
    const JC: u8 = 0xf6;
    const RLC: u8 = 0xf7;

    /// The opcodes Intel left undefined.
    const UNDEFINED: [u8; 26] = [
        0x01, 0x06, 0x0b, 0x22, 0x33, 0x38, 0x3b, 0x63, 0x66, 0x73, 0x82, 0x87, 0x8b, 0x9b, 0xa2,
        0xa6, 0xb7, 0xc0, 0xc1, 0xc2, 0xc3, 0xd6, 0xe0, 0xe1, 0xe2, 0xf3,
    ];

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum Event {
        Read(Port),
        Write(Port, u8),
        Prog(bool),
    }

    /// A machine around the CPU: 4 KB of program memory, 256 bytes of data memory, port pins
    /// that read what the test sets, and a log of the port accesses.
    #[derive(Debug)]
    struct TestBus {
        rom: Vec<u8>,
        xdata: [u8; 256],
        /// What the pins of BUS, P1 and P2 read.
        pins: [u8; 3],
        t: [bool; 2],
        events: Vec<Event>,
    }

    fn slot(port: Port) -> usize {
        match port {
            Port::Bus => 0,
            Port::P1 => 1,
            Port::P2 => 2,
        }
    }

    impl TestBus {
        fn new() -> TestBus {
            TestBus {
                rom: vec![NOP; 0x1000],
                xdata: [0; 256],
                pins: [0xff; 3],
                t: [false; 2],
                events: Vec::new(),
            }
        }

        fn load(&mut self, at: u16, code: &[u8]) {
            for (i, &byte) in code.iter().enumerate() {
                self.rom[(usize::from(at) + i) & 0xfff] = byte;
            }
        }

        fn writes(&self) -> Vec<(Port, u8)> {
            self.events
                .iter()
                .filter_map(|event| match *event {
                    Event::Write(port, value) => Some((port, value)),
                    _ => None,
                })
                .collect()
        }
    }

    impl Bus for TestBus {
        fn program_read(&mut self, address: u16) -> u8 {
            assert!(
                address < 0x1000,
                "program address {address:#x} beyond 12 bits"
            );
            self.rom[usize::from(address)]
        }

        fn data_read(&mut self, address: u8) -> u8 {
            self.xdata[usize::from(address)]
        }

        fn data_write(&mut self, address: u8, value: u8) {
            self.xdata[usize::from(address)] = value;
        }

        fn port_read(&mut self, port: Port) -> u8 {
            self.events.push(Event::Read(port));
            self.pins[slot(port)]
        }

        fn port_write(&mut self, port: Port, value: u8) {
            self.events.push(Event::Write(port, value));
        }

        fn test(&mut self, n: u8) -> bool {
            self.t[usize::from(n)]
        }

        fn prog_write(&mut self, level: bool) {
            self.events.push(Event::Prog(level));
        }
    }

    fn code(parts: &[&[u8]]) -> Vec<u8> {
        parts.concat()
    }

    fn nops(count: usize) -> Vec<u8> {
        vec![NOP; count]
    }

    /// An 8050 with `code` at 0.
    fn machine(code: &[u8]) -> (Cpu, TestBus) {
        let mut bus = TestBus::new();
        bus.load(0, code);
        (Cpu::new(Part::I8050), bus)
    }

    /// An 8050 with `main` at 0x010, its external interrupt routine at 0x040 (INC R6, RETR) and
    /// its timer interrupt routine at 0x060 (INC R7, RETR).
    fn with_interrupts(main: &[u8]) -> (Cpu, TestBus) {
        let mut bus = TestBus::new();
        bus.load(0x000, &[0x04, 0x10]);
        bus.load(0x003, &[0x04, 0x40]);
        bus.load(0x007, &[0x04, 0x60]);
        bus.load(0x010, main);
        bus.load(0x040, &[0x1e, RETR]);
        bus.load(0x060, &[0x1f, RETR]);
        (Cpu::new(Part::I8050), bus)
    }

    /// Runs `steps` instructions and returns the clock cycles they took.
    fn run(cpu: &mut Cpu, bus: &mut TestBus, steps: usize) -> u64 {
        let start = cpu.cycles();
        for _ in 0..steps {
            cpu.step(bus);
        }
        cpu.cycles() - start
    }

    /// Runs until the PC is `pc`, and returns the instructions run.
    fn run_until(cpu: &mut Cpu, bus: &mut TestBus, pc: u16) -> usize {
        for steps in 0..10_000 {
            if cpu.pc() == pc {
                return steps;
            }
            cpu.step(bus);
        }
        panic!("the PC never reached {pc:#05x}");
    }

    /// The flags ADD, ADDC and DA change.
    fn carries(cpu: &Cpu) -> u8 {
        cpu.psw() & (CARRY | AUX_CARRY)
    }

    /// Machine cycles by opcode, from Intel's instruction set summary.
    fn machine_cycles(op: u8) -> u32 {
        let jmp_call_jb = matches!(op & 0x1f, 0x04 | 0x14 | 0x12);
        let two = matches!(
            op,
            0x02 | 0x03
                | 0x08..=0x0a
                | 0x0c..=0x0f
                | 0x13
                | 0x16
                | 0x23
                | 0x26
                | 0x36
                | 0x39
                | 0x3a
                | 0x3c..=0x3f
                | 0x43
                | 0x46
                | 0x53
                | 0x56
                | 0x76
                | 0x80
                | 0x81
                | 0x83
                | 0x86
                | 0x88..=0x8a
                | 0x8c..=0x8f
                | 0x90
                | 0x91
                | 0x93
                | 0x96
                | 0x98..=0x9a
                | 0x9c..=0x9f
                | 0xa3
                | 0xb0
                | 0xb1
                | 0xb3
                | 0xb6
                | 0xb8..=0xbf
                | 0xc6
                | 0xd3
                | 0xe3
                | 0xe6
                | 0xe8..=0xef
                | 0xf6
        );
        if two || jmp_call_jb { 2 } else { 1 }
    }

    #[test]
    fn parts_differ_in_ram_and_rom() {
        for (part, ram, rom) in [
            (Part::I8035, 64, 0),
            (Part::I8048, 64, 0x400),
            (Part::I8039, 128, 0),
            (Part::I8049, 128, 0x800),
            (Part::I8040, 256, 0),
            (Part::I8050, 256, 0x1000),
        ] {
            assert_eq!((part.ram_size(), part.rom_size()), (ram, rom));
            let mut cpu = Cpu::new(part);
            let mut bus = TestBus::new();
            // MOV R0,#FF; MOV A,#5A; MOV @R0,A; MOV R1,#FF; INC @R1; MOV A,@R1
            bus.load(
                0,
                &[0xb8, 0xff, MOV_A_N, 0x5a, 0xa0, 0xb9, 0xff, 0x11, 0xf1],
            );
            run(&mut cpu, &mut bus, 6);
            assert_eq!(cpu.part(), part);
            assert_eq!(cpu.ram().len(), ram);
            assert_eq!(cpu.ram()[ram - 1], 0x5b, "{part:?}: @R0 wraps around RAM");
            assert_eq!(cpu.a(), 0x5b);
            assert_eq!(
                cpu.ram().iter().filter(|&&b| b != 0).count(),
                3,
                "R0, R1, the byte"
            );
        }
    }

    #[test]
    fn power_on_and_reset() {
        let mut cpu = Cpu::new(Part::I8049);
        assert_eq!(
            (cpu.pc(), cpu.a(), cpu.psw(), cpu.f1()),
            (0, 0, 0x08, false)
        );
        assert_eq!(
            (cpu.p1(), cpu.p2(), cpu.timer(), cpu.cycles()),
            (0xff, 0xff, 0, 0)
        );
        assert!(cpu.ram().iter().all(|&b| b == 0));
        assert!(!cpu.in_interrupt());

        let mut bus = TestBus::new();
        bus.load(
            0,
            &[
                MOV_A_N, 0xd5,      // carry, aux carry, bank 1, stack pointer 5
                MOV_PSW_A, // MOV PSW,A
                0xbf, 0x77, // MOV R7,#77: RAM 31
                CPL_F0, CPL_F1, SEL_MB1, EN_I, EN_TCNTI, STRT_T, OUTL_P1, OUTL_P2,
            ],
        );
        run(&mut cpu, &mut bus, 11);
        assert_eq!(cpu.psw(), 0xfd);
        assert!(cpu.f1());
        assert_eq!((cpu.p1(), cpu.p2(), cpu.ram()[31]), (0xd5, 0xd5, 0x77));

        bus.events.clear();
        cpu.reset(&mut bus);
        assert_eq!(
            bus.writes(),
            [(Port::Bus, 0xff), (Port::P1, 0xff), (Port::P2, 0xff)]
        );
        assert_eq!(cpu.pc(), 0);
        assert_eq!(
            cpu.psw(),
            0xc8,
            "the carries stay; F0, the bank, the stack pointer go"
        );
        assert!(!cpu.f1());
        assert_eq!((cpu.p1(), cpu.p2(), cpu.a()), (0xff, 0xff, 0xd5));
        assert_eq!((cpu.ram()[31], cpu.register(7)), (0x77, 0));

        // Memory bank 0, the timer stopped, the interrupts disabled.
        let timer = cpu.timer();
        bus.load(0, &[0x04, 0x20]);
        cpu.set_interrupt(true);
        run(&mut cpu, &mut bus, 65);
        assert_eq!(
            (cpu.pc(), cpu.in_interrupt(), cpu.timer()),
            (0x060, false, timer)
        );
    }

    #[test]
    fn instructions_take_one_or_two_machine_cycles() {
        let mut total = 0;
        for op in 0..=255u8 {
            let (mut cpu, mut bus) = machine(&[op, 0x00]);
            let clocks = cpu.step(&mut bus);
            assert_eq!(
                clocks,
                CLOCKS_PER_CYCLE * machine_cycles(op),
                "opcode {op:#04x}"
            );
            assert_eq!(cpu.cycles(), u64::from(clocks));
            total += u64::from(clocks);
        }
        assert_eq!(total, 15 * (256 + 97), "97 two-cycle opcodes");
    }

    #[test]
    fn undefined_opcodes_do_nothing() {
        for op in UNDEFINED {
            let (mut cpu, mut bus) = machine(&[op]);
            assert_eq!(cpu.step(&mut bus), 15);
            assert_eq!(
                (cpu.pc(), cpu.a(), cpu.psw(), cpu.f1()),
                (1, 0, 0x08, false)
            );
            assert!(cpu.ram().iter().all(|&b| b == 0), "{op:#04x}");
            assert!(bus.events.is_empty());
        }
    }

    #[test]
    fn add_and_addc_set_the_carries() {
        let (mut cpu, mut bus) = machine(&[
            MOV_A_N, 0x3a, ADD_N, 0xc6, ADD_N, 0x01, MOV_A_N, 0xff, ADD_N, 0x01, ADDC_N, 0x0f,
            ADDC_N, 0xf0, ADDC_N, 0x00, MOV_A_N, 0x08, ADD_N, 0x08,
        ]);
        cpu.step(&mut bus);
        for (a, flags) in [
            // 0x100, an aux carry from 0xa + 0x6.
            (0x00, CARRY | AUX_CARRY),
            (0x01, 0),
            (0xff, 0),
            (0x00, CARRY | AUX_CARRY),
            (0x10, AUX_CARRY), // 0 + 0xf + the carry
            (0x00, CARRY),
            (0x01, 0),
            (0x08, 0),
            (0x10, AUX_CARRY),
        ] {
            cpu.step(&mut bus);
            assert_eq!((cpu.a(), carries(&cpu)), (a, flags));
        }
    }

    /// A and the carries after MOV A,#x, ADD A,#y and DA A.
    fn add_then_adjust(x: u8, y: u8) -> (u8, u8) {
        let (mut cpu, mut bus) = machine(&[MOV_A_N, x, ADD_N, y, DA]);
        run(&mut cpu, &mut bus, 3);
        (cpu.a(), carries(&cpu))
    }

    #[test]
    fn da_adjusts_a_bcd_sum() {
        assert_eq!(
            add_then_adjust(0x19, 0x28),
            (0x47, AUX_CARRY),
            "DA leaves AC"
        );
        assert_eq!(add_then_adjust(0x09, 0x09), (0x18, AUX_CARRY));
        assert_eq!(add_then_adjust(0x45, 0x45), (0x90, 0));
        assert_eq!(add_then_adjust(0x99, 0x01), (0x00, CARRY));
        assert_eq!(add_then_adjust(0x50, 0x50), (0x00, CARRY));
        assert_eq!(
            add_then_adjust(0x90, 0x90),
            (0x80, CARRY),
            "the add's carry"
        );
        assert_eq!(add_then_adjust(0x99, 0x99), (0x98, CARRY | AUX_CARRY));
        assert_eq!(add_then_adjust(0x12, 0x34), (0x46, 0));
        // Above 0xf9, the low digit's adjustment sets the carry, and the high digit's follows.
        let (mut cpu, mut bus) = machine(&[MOV_A_N, 0xfa, DA, MOV_A_N, 0x9a, CLR_C, DA]);
        run(&mut cpu, &mut bus, 2);
        assert_eq!((cpu.a(), carries(&cpu)), (0x60, CARRY));
        run(&mut cpu, &mut bus, 3);
        assert_eq!((cpu.a(), carries(&cpu)), (0x00, CARRY));
    }

    fn to_bcd(mut n: u32) -> [u8; 4] {
        let mut bytes = [0; 4];
        for byte in &mut bytes {
            *byte = (n % 10) as u8 | ((((n / 10) % 10) as u8) << 4);
            n /= 100;
        }
        bytes
    }

    #[test]
    fn a_bcd_addition_routine() {
        // Adds the 8-digit number at RAM 0x30 to the one at 0x20, low byte first.
        let program = [
            0xb8, 0x20, // MOV R0,#20
            0xb9, 0x30, // MOV R1,#30
            0xba, 0x04,  // MOV R2,#4
            CLR_C, // CLR C
            0xf0,  // 0x007: MOV A,@R0
            0x71,  // ADDC A,@R1
            DA,    // DA A
            0xa0,  // MOV @R0,A
            0x18,  // INC R0
            0x19,  // INC R1
            0xea, 0x07, // DJNZ R2,0x007
            0x04, 0x0f, // JMP 0x00F
        ];
        let mut seed = 0x1234_5678u32;
        let mut random = move || {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            seed % 100_000_000
        };
        let mut cases = vec![(0, 0), (99_999_999, 1), (12_345_678, 87_654_322), (19, 28)];
        for _ in 0..200 {
            cases.push((random(), random()));
        }
        for (x, y) in cases {
            let (mut cpu, mut bus) = machine(&program);
            cpu.ram_mut()[0x20..0x24].copy_from_slice(&to_bcd(x));
            cpu.ram_mut()[0x30..0x34].copy_from_slice(&to_bcd(y));
            assert_eq!(run_until(&mut cpu, &mut bus, 0x00f), 32);
            let sum = x + y;
            assert_eq!(
                cpu.ram()[0x20..0x24],
                to_bcd(sum % 100_000_000),
                "{x} + {y}"
            );
            assert_eq!(carries(&cpu) & CARRY != 0, sum >= 100_000_000, "{x} + {y}");
        }
    }

    #[test]
    fn a_multiplication_routine() {
        // R2 × R3 by shifts and adds: the product's high byte in A, its low byte in R3.
        let program = [
            CLR_A, // CLR A
            0xbc, 0x08,  // MOV R4,#8
            CLR_C, // CLR C
            0x2b,  // XCH A,R3
            RRC,   // RRC A: the multiplier's low bit in C
            0x2b,  // XCH A,R3
            JNC, 0x0a, // 0x007: JNC 0x00A
            0x6a, // ADD A,R2
            RRC,  // 0x00A: RRC A
            0x2b, // XCH A,R3
            RRC,  // RRC A
            0x2b, // XCH A,R3
            0xec, 0x07, // DJNZ R4,0x007
            0x04, 0x10, // JMP 0x010
        ];
        let values = [
            0u8, 1, 2, 3, 5, 0x0f, 0x10, 0x55, 0x7f, 0x80, 0xaa, 0xfe, 0xff,
        ];
        for x in values {
            for y in values {
                let (mut cpu, mut bus) = machine(&program);
                cpu.ram_mut()[2] = x;
                cpu.ram_mut()[3] = y;
                run_until(&mut cpu, &mut bus, 0x010);
                let product = (u16::from(cpu.a()) << 8) | u16::from(cpu.register(3));
                assert_eq!(product, u16::from(x) * u16::from(y), "{x} × {y}");
            }
        }
    }

    #[test]
    fn rotates_swap_and_complement() {
        let (mut cpu, mut bus) = machine(&[
            MOV_A_N, 0x81, RL, RR, RLC, RLC, RRC, RRC, SWAP, CPL_A, CPL_C, CLR_A, DEC_A, INC_A,
            CLR_C,
        ]);
        cpu.step(&mut bus);
        for (a, carry) in [
            (0x03, false),
            (0x81, false),
            (0x02, true),
            (0x05, false),
            (0x02, true),
            (0x81, false),
            (0x18, false),
            (0xe7, false),
            (0xe7, true),
            (0x00, true),
            (0xff, true),
            (0x00, true),
            (0x00, false),
        ] {
            cpu.step(&mut bus);
            assert_eq!((cpu.a(), cpu.psw() & CARRY != 0), (a, carry));
        }
        assert_eq!(cpu.psw() & AUX_CARRY, 0);
    }

    #[test]
    fn logic_with_immediates() {
        let (mut cpu, mut bus) = machine(&[MOV_A_N, 0x0f, ORL_N, 0x30, ANL_N, 0xf5, XRL_N, 0xff]);
        cpu.step(&mut bus);
        for a in [0x3f, 0x35, 0xca] {
            cpu.step(&mut bus);
            assert_eq!(cpu.a(), a);
        }
    }

    #[test]
    fn register_instructions_reach_each_register_of_each_bank() {
        for (select, base) in [(SEL_RB0, 0), (SEL_RB1, 24)] {
            for n in 0..8u8 {
                let (mut cpu, mut bus) = machine(&[
                    select,
                    0xb8 | n, // MOV Rn,#5
                    5,
                    0x18 | n, // INC Rn
                    0xc8 | n, // DEC Rn
                    0xc8 | n,
                    MOV_A_N,
                    9,
                    0x28 | n, // XCH A,Rn
                    0x68 | n, // ADD A,Rn
                    0x78 | n, // ADDC A,Rn
                    0x48 | n, // ORL A,Rn
                    0x58 | n, // ANL A,Rn
                    0xd8 | n, // XRL A,Rn
                    MOV_A_N,
                    0x5c,
                    0xa8 | n, // MOV Rn,A
                    CLR_A,
                    0xf8 | n, // MOV A,Rn
                    0xe8 | n, // DJNZ Rn,0x040
                    0x40,
                ]);
                for (a, r) in [
                    (0x00, 0x00),
                    (0x00, 0x05),
                    (0x00, 0x06),
                    (0x00, 0x05),
                    (0x00, 0x04),
                    (0x09, 0x04),
                    (0x04, 0x09),
                    (0x0d, 0x09),
                    (0x16, 0x09),
                    (0x1f, 0x09),
                    (0x09, 0x09),
                    (0x00, 0x09),
                    (0x5c, 0x09),
                    (0x5c, 0x5c),
                    (0x00, 0x5c),
                    (0x5c, 0x5c),
                    (0x5c, 0x5b),
                ] {
                    cpu.step(&mut bus);
                    assert_eq!((cpu.a(), cpu.register(n)), (a, r), "R{n} at {base}");
                }
                assert_eq!(cpu.pc(), 0x040);
                let ram = cpu.ram();
                assert_eq!(ram[base + usize::from(n)], 0x5b);
                assert_eq!(ram.iter().filter(|&&b| b != 0).count(), 1, "R{n} at {base}");
            }
        }
    }

    #[test]
    fn indirect_instructions_go_through_r0_and_r1() {
        for (select, base) in [(SEL_RB0, 0), (SEL_RB1, 24)] {
            for i in 0..2u8 {
                let (mut cpu, mut bus) = machine(&[
                    select,
                    0xb8 | i, // MOV Ri,#40
                    0x40,
                    0xb0 | i, // MOV @Ri,#12
                    0x12,
                    0x10 | i, // INC @Ri
                    MOV_A_N,
                    0x30,
                    0x20 | i, // XCH A,@Ri
                    0x60 | i, // ADD A,@Ri
                    0x70 | i, // ADDC A,@Ri
                    0x40 | i, // ORL A,@Ri
                    0x50 | i, // ANL A,@Ri
                    0xd0 | i, // XRL A,@Ri
                    MOV_A_N,
                    0xa5,
                    0xa0 | i, // MOV @Ri,A
                    CLR_A,
                    0xf0 | i, // MOV A,@Ri
                    0xb0 | i, // MOV @Ri,#34
                    0x34,
                    MOV_A_N,
                    0x12,
                    0x30 | i, // XCHD A,@Ri
                ]);
                for (a, byte) in [
                    (0x00, 0x00),
                    (0x00, 0x00),
                    (0x00, 0x12),
                    (0x00, 0x13),
                    (0x30, 0x13),
                    (0x13, 0x30),
                    (0x43, 0x30),
                    (0x73, 0x30),
                    (0x73, 0x30),
                    (0x30, 0x30),
                    (0x00, 0x30),
                    (0xa5, 0x30),
                    (0xa5, 0xa5),
                    (0x00, 0xa5),
                    (0xa5, 0xa5),
                    (0xa5, 0x34),
                    (0x12, 0x34),
                    (0x14, 0x32),
                ] {
                    cpu.step(&mut bus);
                    assert_eq!((cpu.a(), cpu.ram()[0x40]), (a, byte), "@R{i} at {base}");
                }
                let ram = cpu.ram();
                assert_eq!(ram[base + usize::from(i)], 0x40);
                assert_eq!(
                    ram.iter().filter(|&&b| b != 0).count(),
                    2,
                    "@R{i} at {base}"
                );
            }
        }
    }

    #[test]
    fn register_banks_follow_the_psw() {
        let (mut cpu, mut bus) = machine(&[
            MOV_A_N, 0xf8,      // carry, aux carry, F0, bank 1
            MOV_PSW_A, // MOV PSW,A
            0xb8, 0x11,    // MOV R0,#11
            SEL_RB0, // SEL RB0
            0xb8, 0x22,      // MOV R0,#22
            MOV_A_PSW, // MOV A,PSW
            SEL_RB1,   // SEL RB1
            0xf8,      // MOV A,R0
            MOV_A_N, 0x07,      // stack pointer 7, bank 0
            MOV_PSW_A, // MOV PSW,A
            0xf8,      // MOV A,R0
        ]);
        run(&mut cpu, &mut bus, 2);
        assert_eq!(cpu.psw(), 0xf8);
        run(&mut cpu, &mut bus, 3);
        assert_eq!((cpu.ram()[24], cpu.ram()[0]), (0x11, 0x22));
        cpu.step(&mut bus);
        assert_eq!(cpu.a(), 0xe8, "bit 3 reads 1");
        run(&mut cpu, &mut bus, 2);
        assert_eq!(cpu.a(), 0x11);
        run(&mut cpu, &mut bus, 2);
        assert_eq!(cpu.psw(), 0x0f);
        cpu.step(&mut bus);
        assert_eq!(cpu.a(), 0x22);
    }

    /// Runs `setup`, then the conditional jump `op` at 0x080 aimed at 0x0c0: true if it jumps.
    fn jumps(setup: &[u8], op: u8, t: [bool; 2]) -> bool {
        let (mut cpu, mut bus) = machine(&code(&[setup, &[0x04, 0x80]]));
        bus.load(0x080, &[op, 0xc0]);
        bus.t = t;
        run_until(&mut cpu, &mut bus, 0x080);
        assert_eq!(cpu.step(&mut bus), 30);
        match cpu.pc() {
            0x0c0 => true,
            0x082 => false,
            pc => panic!("{op:#04x} went to {pc:#05x}"),
        }
    }

    #[test]
    fn conditional_jumps_test_their_condition() {
        let low = [false; 2];
        assert!(!jumps(&[], JC, low));
        assert!(jumps(&[CPL_C], JC, low));
        assert!(jumps(&[], JNC, low));
        assert!(!jumps(&[CPL_C], JNC, low));
        assert!(jumps(&[], JZ, low));
        assert!(!jumps(&[INC_A], JZ, low));
        assert!(!jumps(&[], JNZ, low));
        assert!(jumps(&[INC_A], JNZ, low));
        assert!(!jumps(&[], JF0, low));
        assert!(jumps(&[CPL_F0], JF0, low));
        assert!(!jumps(&[CPL_F0, CLR_F0], JF0, low));
        assert!(!jumps(&[], JF1, low));
        assert!(jumps(&[CPL_F1], JF1, low));
        assert!(!jumps(&[CPL_F1, CLR_F1], JF1, low));
        let jb = |bit: u8| 0x12 | (bit << 5);
        for bit in 0..8u8 {
            assert!(jumps(&[MOV_A_N, 1 << bit], jb(bit), low), "JB{bit}");
            assert!(
                !jumps(&[MOV_A_N, 1 << bit], jb((bit + 1) % 8), low),
                "JB{bit}"
            );
            assert!(!jumps(&[MOV_A_N, !(1 << bit)], jb(bit), low), "JB{bit}");
        }
        for t in [[false, false], [true, false], [false, true], [true, true]] {
            assert_eq!(jumps(&[], JT0, t), t[0]);
            assert_eq!(jumps(&[], JNT0, t), !t[0]);
            assert_eq!(jumps(&[], JT1, t), t[1]);
            assert_eq!(jumps(&[], JNT1, t), !t[1]);
        }
    }

    #[test]
    fn call_ret_and_retr_keep_the_pc_and_psw_on_the_stack() {
        let mut bus = TestBus::new();
        bus.load(0x000, &[MOV_A_N, 0xe0, MOV_PSW_A, 0x44, 0x10]); // JMP 0x210
        bus.load(0x210, &[0x34, 0x40]); // CALL 0x140
        bus.load(0x212, &[MOV_A_N, 0xe0, MOV_PSW_A, 0x14, 0x50]); // CALL 0x050
        bus.load(0x140, &[CLR_C, CLR_F0, SEL_RB1, RET]);
        bus.load(0x050, &[CLR_C, CLR_F0, SEL_RB1, RETR]);
        let mut cpu = Cpu::new(Part::I8050);
        run(&mut cpu, &mut bus, 4);
        assert_eq!((cpu.pc(), cpu.psw()), (0x140, 0xe9));
        assert_eq!(
            (cpu.ram()[8], cpu.ram()[9]),
            (0x12, 0xe2),
            "PC and PSW's nibble"
        );
        run(&mut cpu, &mut bus, 3);
        assert_eq!(cpu.psw(), 0x59);
        assert_eq!(cpu.step(&mut bus), 30);
        assert_eq!((cpu.pc(), cpu.psw()), (0x212, 0x58), "RET leaves the PSW");

        run(&mut cpu, &mut bus, 3);
        assert_eq!((cpu.pc(), cpu.ram()[8], cpu.ram()[9]), (0x050, 0x17, 0xe2));
        run(&mut cpu, &mut bus, 3);
        assert_eq!(cpu.psw(), 0x59);
        cpu.ram_mut()[0] = 0xab;
        assert_eq!(cpu.step(&mut bus), 30);
        assert_eq!((cpu.pc(), cpu.psw()), (0x217, 0xe8), "RETR restores it");
        assert_eq!(cpu.register(0), 0xab, "and the register bank");
    }

    #[test]
    fn the_stack_wraps_after_eight_levels() {
        // A routine that calls itself until R2 runs out.
        let program = |depth: u8| {
            let mut bus = TestBus::new();
            bus.load(0x000, &[0xba, depth, 0x14, 0x10, 0x04, 0x04]); // MOV R2; CALL; JMP 0x004
            bus.load(0x010, &[0xea, 0x14, RET]); // DJNZ R2,0x014
            bus.load(0x014, &[0x14, 0x10, RET]); // CALL 0x010
            (Cpu::new(Part::I8050), bus)
        };
        let (mut cpu, mut bus) = program(8);
        assert_eq!(run_until(&mut cpu, &mut bus, 0x004), 25);
        assert_eq!(cpu.psw() & 7, 0);
        // The ninth call overwrites the first one's return address.
        let (mut cpu, mut bus) = program(9);
        run(&mut cpu, &mut bus, 18);
        assert_eq!((cpu.psw() & 7, cpu.ram()[8]), (1, 0x16));
        run(&mut cpu, &mut bus, 10);
        assert_eq!((cpu.pc(), cpu.psw() & 7), (0x016, 0));
        for _ in 0..100 {
            cpu.step(&mut bus);
            assert_ne!(cpu.pc(), 0x004);
        }
    }

    #[test]
    fn jmp_and_call_take_their_bank_from_sel_mb() {
        let mut bus = TestBus::new();
        bus.load(0x000, &[SEL_MB1, NOP, 0x04, 0x20]); // JMP 0x820
        bus.load(0x820, &[SEL_MB0, 0x14, 0x30, 0x04, 0x40]); // CALL 0x030; JMP 0x040
        bus.load(0x030, &[RET]);
        let mut cpu = Cpu::new(Part::I8050);
        for pc in [0x001, 0x002, 0x820, 0x821, 0x030] {
            cpu.step(&mut bus);
            assert_eq!(cpu.pc(), pc);
        }
        assert_eq!(
            (cpu.ram()[8], cpu.ram()[9]),
            (0x23, 0x08),
            "the return address keeps A11"
        );
        for pc in [0x823, 0x040] {
            cpu.step(&mut bus);
            assert_eq!(cpu.pc(), pc);
        }
    }

    #[test]
    fn the_pc_counts_within_its_2k_bank() {
        let mut bus = TestBus::new();
        bus.load(0x000, &[0x24, 0x00]); // JMP 0x100
        bus.load(0x100, &[0xe4, 0xff]); // JMP 0x7FF
        let mut cpu = Cpu::new(Part::I8050);
        run(&mut cpu, &mut bus, 3);
        assert_eq!(cpu.pc(), 0x000);

        let mut bus = TestBus::new();
        bus.load(0x000, &[SEL_MB1, 0xe4, 0xff]); // JMP 0xFFF
        bus.load(0xfff, &[MOV_A_N]);
        bus.load(0x800, &[0x42]);
        let mut cpu = Cpu::new(Part::I8050);
        run(&mut cpu, &mut bus, 3);
        assert_eq!((cpu.a(), cpu.pc()), (0x42, 0x801));
    }

    #[test]
    fn conditional_jumps_stay_in_the_page_of_their_operand() {
        for (at, taken, not_taken) in [(0xfe, 0x020, 0x100), (0xff, 0x120, 0x101)] {
            for zero in [true, false] {
                let (mut cpu, mut bus) = machine(&[if zero { CLR_A } else { INC_A }, 0x04, at]);
                bus.load(u16::from(at), &[JZ, 0x20]);
                run(&mut cpu, &mut bus, 3);
                assert_eq!(cpu.pc(), if zero { taken } else { not_taken });
            }
        }
        // In bank 1, the page includes A11.
        let (mut cpu, mut bus) = machine(&[SEL_MB1, 0x04, 0xfe]); // JMP 0x8FE
        bus.load(0x8fe, &[JZ, 0x20]);
        run(&mut cpu, &mut bus, 3);
        assert_eq!(cpu.pc(), 0x820);
    }

    #[test]
    fn jmpp_movp_and_movp3_read_program_memory() {
        let mut bus = TestBus::new();
        bus.load(0x000, &[MOV_A_N, 0x02, 0x24, 0xf0]); // JMP 0x1F0
        bus.load(0x1f0, &[JMPP]);
        bus.load(0x102, &[0x50]);
        bus.load(
            0x150,
            &[MOV_A_N, 0x05, MOVP, MOV_A_N, 0x06, MOVP3, 0x24, 0xff],
        ); // JMP 0x1FF
        bus.load(0x105, &[0x77]);
        bus.load(0x306, &[0x99]);
        bus.load(0x1ff, &[MOVP]);
        bus.load(0x299, &[0x3c]);
        bus.load(0x200, &[MOV_A_N, 0x01, 0x44, 0xff]); // JMP 0x2FF
        bus.load(0x2ff, &[JMPP]);
        bus.load(0x301, &[0x80]);
        bus.load(0x380, &[SEL_MB1, 0x04, 0xf0]); // JMP 0x8F0
        bus.load(0x8f0, &[MOV_A_N, 0x06, MOVP3, MOV_A_N, 0x07, MOVP]);
        bus.load(0xb06, &[0x11]); // MOVP3 reads bank 0's page 3
        bus.load(0x807, &[0x44]);
        bus.load(0x007, &[0x55]); // MOVP reads its own page
        let mut cpu = Cpu::new(Part::I8050);
        for (pc, a) in [
            (0x002, 0x02),
            (0x1f0, 0x02),
            (0x150, 0x02),
            (0x152, 0x05),
            (0x153, 0x77),
            (0x155, 0x06),
            (0x156, 0x99),
            (0x1ff, 0x99),
            (0x200, 0x3c), // MOVP at a page's end reads the next page
            (0x202, 0x01),
            (0x2ff, 0x01),
            (0x380, 0x01), // JMPP too
            (0x381, 0x01),
            (0x8f0, 0x01),
            (0x8f2, 0x06),
            (0x8f3, 0x99),
            (0x8f5, 0x07),
            (0x8f6, 0x44),
        ] {
            cpu.step(&mut bus);
            assert_eq!((cpu.pc(), cpu.a()), (pc, a));
        }
    }

    #[test]
    fn movx_reaches_external_data_memory() {
        let mut bus = TestBus::new();
        bus.load(
            0,
            &[
                0xb8, 0x12, // MOV R0,#12
                MOV_A_N, 0x34, // MOV A,#34
                0x90, // MOVX @R0,A
                0xb9, 0x12,  // MOV R1,#12
                CLR_A, // CLR A
                0x81,  // MOVX A,@R1
                0xb9, 0xff, // MOV R1,#FF
                0x91, // MOVX @R1,A
            ],
        );
        // An 8048: the address is not cut to its 64 bytes of RAM.
        let mut cpu = Cpu::new(Part::I8048);
        run(&mut cpu, &mut bus, 2);
        assert_eq!(cpu.step(&mut bus), 30);
        assert_eq!(bus.xdata[0x12], 0x34);
        run(&mut cpu, &mut bus, 2);
        assert_eq!(cpu.step(&mut bus), 30);
        assert_eq!(cpu.a(), 0x34);
        run(&mut cpu, &mut bus, 2);
        assert_eq!(bus.xdata[0xff], 0x34);
        assert!(bus.events.is_empty());
    }

    #[test]
    fn ports_are_quasi_bidirectional_and_bus_is_not() {
        let (mut cpu, mut bus) = machine(&[
            IN_P1, MOV_A_N, 0x3c, OUTL_P1, IN_P1, ANL_P1, 0x0f, ORL_P1, 0x80, IN_P2, OUTL_P2,
            ORL_P2, 0xf0, ANL_P2, 0x3c, IN_P2, INS_BUS, OUTL_BUS, ANL_BUS, 0x0f, ORL_BUS, 0x81,
        ]);
        bus.pins = [0x5a, 0xf0, 0x0f];
        for a in [
            0xf0, // the pins, the latch all 1
            0x3c, 0x3c, 0x30, // the pins and the latch
            0x30, 0x30, // ANL and ORL work on the latch, whatever the pins
            0x0f, 0x0f, 0x0f, 0x0f, 0x0c, // P2 the same
            0x5a, 0x5a, 0x5a, 0x5a, // BUS: the pins as they are
        ] {
            cpu.step(&mut bus);
            assert_eq!(cpu.a(), a);
        }
        assert_eq!(
            bus.writes(),
            [
                (Port::P1, 0x3c),
                (Port::P1, 0x0c),
                (Port::P1, 0x8c),
                (Port::P2, 0x0f),
                (Port::P2, 0xff),
                (Port::P2, 0x3c),
                (Port::Bus, 0x5a),
                (Port::Bus, 0x0a),
                (Port::Bus, 0xdb),
            ]
        );
        assert_eq!((cpu.p1(), cpu.p2()), (0x8c, 0x3c));
        assert_eq!(cpu.cycles(), 15 * 2 * 15);
    }

    #[test]
    fn the_8243_expander_goes_through_p2_and_prog() {
        let (mut cpu, mut bus) = machine(&[
            MOV_A_N, 0x50,    // MOV A,#50
            OUTL_P2, // OUTL P2,A
            0x0d,    // MOVD A,P5
            MOV_A_N, 0x3c, // MOV A,#3C
            0x3e, // MOVD P6,A
            0x8f, // ORLD P7,A
            0x9c, // ANLD P4,A
        ]);
        bus.pins[slot(Port::P2)] = 0xa7;
        run(&mut cpu, &mut bus, 2);
        bus.events.clear();
        assert_eq!(cpu.step(&mut bus), 30);
        assert_eq!((cpu.a(), cpu.p2()), (0x07, 0x5f));
        cpu.step(&mut bus);
        for _ in 0..3 {
            assert_eq!(cpu.step(&mut bus), 30);
        }
        use Event::{Prog, Read, Write};
        let p2 = |value| Write(Port::P2, value);
        assert_eq!(
            bus.events,
            [
                p2(0x51), // read, P5
                Prog(false),
                p2(0x5f),
                Read(Port::P2),
                Prog(true),
                p2(0x56), // write, P6
                Prog(false),
                p2(0x5c),
                Prog(true),
                p2(0x5b), // OR, P7
                Prog(false),
                p2(0x5c),
                Prog(true),
                p2(0x5c), // AND, P4
                Prog(false),
                p2(0x5c),
                Prog(true),
            ]
        );
    }

    /// The timer read by MOV A,T after STRT T from 0 and `count` NOPs.
    fn timer_after(count: usize) -> u8 {
        let (mut cpu, mut bus) = machine(&code(&[
            &[MOV_A_N, 0, MOV_T_A, STRT_T],
            &nops(count),
            &[MOV_A_T],
        ]));
        run(&mut cpu, &mut bus, 3 + count + 1);
        cpu.a()
    }

    #[test]
    fn the_timer_counts_every_32_machine_cycles() {
        // STRT T's own cycle does not count, MOV A,T's does.
        assert_eq!(timer_after(30), 0);
        assert_eq!(timer_after(31), 1);
        assert_eq!(timer_after(62), 1);
        assert_eq!(timer_after(63), 2);
        // MOV R2,#100, 100 DJNZ, MOV A,T: 203 cycles.
        let (mut cpu, mut bus) = machine(&[STRT_T, 0xba, 100, 0xea, 0x03, MOV_A_T]);
        run_until(&mut cpu, &mut bus, 0x006);
        assert_eq!(cpu.a(), 6);
    }

    #[test]
    fn the_timer_matches_mames_notes() {
        // mcs48.cpp: A = 0xff after 30 NOPs, 0 after 31.
        let read = |count: usize| {
            let (mut cpu, mut bus) = machine(&code(&[
                &[STOP_TCNT, MOV_A_N, 0xff, MOV_T_A, STRT_T],
                &nops(count),
                &[MOV_A_T],
            ]));
            run(&mut cpu, &mut bus, 4 + count + 1);
            cpu.a()
        };
        assert_eq!(read(30), 0xff);
        assert_eq!(read(31), 0x00);
        // A = 0x20 when the timer interrupt comes.
        let main = code(&[
            &[STOP_TCNT, MOV_A_N, 0xff, MOV_T_A, INC_A, EN_TCNTI, STRT_T],
            &[INC_A; 40],
        ]);
        let (mut cpu, mut bus) = with_interrupts(&main);
        run_until(&mut cpu, &mut bus, 0x060);
        assert_eq!(cpu.a(), 0x20);
    }

    #[test]
    fn strt_t_restarts_the_prescaler_stop_tcnt_freezes_the_timer() {
        let (mut cpu, mut bus) = machine(&code(&[
            &[STRT_T],
            &nops(20),
            &[STRT_T],
            &nops(30),
            &[MOV_A_T],
        ]));
        run(&mut cpu, &mut bus, 53);
        assert_eq!(cpu.a(), 0);
        let (mut cpu, mut bus) = machine(&code(&[
            &[STRT_T],
            &nops(40),
            &[STOP_TCNT],
            &nops(100),
            &[MOV_A_T],
        ]));
        run(&mut cpu, &mut bus, 143);
        assert_eq!(cpu.a(), 1);
    }

    #[test]
    fn an_overflow_sets_the_flag_jtf_tests_and_clears() {
        let (mut cpu, mut bus) = machine(&code(&[
            &[MOV_A_N, 0xff, MOV_T_A, STRT_T],
            &nops(31),
            &[JTF, 0x80],
        ]));
        bus.load(0x080, &[JTF, 0x90, EN_TCNTI, NOP, NOP]);
        // JTF's two cycles overflow the timer, then it tests the flag.
        run(&mut cpu, &mut bus, 3 + 31 + 1);
        assert_eq!((cpu.pc(), cpu.timer()), (0x080, 0));
        cpu.step(&mut bus);
        assert_eq!(cpu.pc(), 0x082);
        // Its interrupt was disabled: the overflow is not kept for later.
        run(&mut cpu, &mut bus, 3);
        assert_eq!((cpu.pc(), cpu.in_interrupt()), (0x085, false));
    }

    #[test]
    fn the_timer_interrupts_at_vector_7() {
        // JMP 0x015 to itself: 32 of them overflow the timer.
        let (mut cpu, mut bus) =
            with_interrupts(&[MOV_A_N, 0xfe, MOV_T_A, EN_TCNTI, STRT_T, 0x04, 0x15]);
        run(&mut cpu, &mut bus, 5 + 32);
        assert_eq!(
            (cpu.pc(), cpu.timer(), cpu.in_interrupt()),
            (0x015, 0, false)
        );
        // The interrupt's two cycles, then the JMP at the vector.
        assert_eq!(cpu.step(&mut bus), 60);
        assert_eq!((cpu.pc(), cpu.in_interrupt()), (0x060, true));
        assert_eq!((cpu.ram()[8], cpu.ram()[9], cpu.psw() & 7), (0x15, 0x00, 1));
        run(&mut cpu, &mut bus, 2);
        assert_eq!(
            (cpu.pc(), cpu.in_interrupt(), cpu.register(7)),
            (0x015, false, 1)
        );
        assert!(cpu.timer_flag, "JTF would jump too");
        run(&mut cpu, &mut bus, 20);
        assert_eq!((cpu.in_interrupt(), cpu.register(7)), (false, 1));
    }

    #[test]
    fn the_counter_counts_falling_edges_on_t1() {
        let (mut cpu, mut bus) = machine(&code(&[
            &[MOV_A_N, 0, MOV_T_A, STRT_CNT],
            &nops(20),
            &[MOV_A_T],
        ]));
        bus.t[1] = true;
        run(&mut cpu, &mut bus, 3);
        for i in 1..=20 {
            bus.t[1] = i % 2 == 0;
            cpu.step(&mut bus);
        }
        bus.t[1] = true;
        cpu.step(&mut bus);
        assert_eq!(cpu.a(), 10);

        // Once a machine cycle: MOV R2,#0 sees T1 low twice, one edge.
        let (mut cpu, mut bus) =
            machine(&[MOV_A_N, 0, MOV_T_A, STRT_CNT, 0xba, 0x00, NOP, NOP, MOV_A_T]);
        bus.t[1] = true;
        run(&mut cpu, &mut bus, 3);
        for t1 in [false, true, false, false] {
            bus.t[1] = t1;
            cpu.step(&mut bus);
        }
        assert_eq!(cpu.a(), 2);

        // Its overflow sets the flag.
        let (mut cpu, mut bus) = machine(&[MOV_A_N, 0xff, MOV_T_A, STRT_CNT, JTF, 0x40]);
        bus.t[1] = true;
        run(&mut cpu, &mut bus, 3);
        bus.t[1] = false;
        cpu.step(&mut bus);
        assert_eq!((cpu.pc(), cpu.timer()), (0x040, 0));
    }

    #[test]
    fn the_external_interrupt_is_level_sensitive() {
        let (mut cpu, mut bus) = with_interrupts(&[EN_I, NOP, NOP, 0x04, 0x13]);
        run(&mut cpu, &mut bus, 3);
        assert_eq!(cpu.pc(), 0x012);
        cpu.set_interrupt(true);
        assert_eq!(cpu.step(&mut bus), 60);
        assert_eq!((cpu.pc(), cpu.in_interrupt()), (0x040, true));
        assert_eq!((cpu.ram()[8], cpu.ram()[9], cpu.psw() & 7), (0x12, 0x00, 1));
        // None within the interrupt.
        assert_eq!(cpu.step(&mut bus), 15);
        assert_eq!(cpu.step(&mut bus), 30);
        assert_eq!(
            (cpu.pc(), cpu.in_interrupt(), cpu.psw() & 7),
            (0x012, false, 0)
        );
        // Still asserted: again at once.
        assert_eq!(cpu.step(&mut bus), 60);
        assert_eq!(cpu.pc(), 0x040);
        cpu.set_interrupt(false);
        run(&mut cpu, &mut bus, 2);
        assert_eq!((cpu.pc(), cpu.in_interrupt()), (0x012, false));
        assert_eq!(cpu.step(&mut bus), 15);
        assert_eq!((cpu.pc(), cpu.register(6)), (0x013, 2));
    }

    #[test]
    fn en_i_and_dis_i() {
        let (mut cpu, mut bus) = with_interrupts(&[NOP, EN_I, DIS_I, NOP, NOP]);
        cpu.set_interrupt(true);
        run(&mut cpu, &mut bus, 2);
        assert!(!cpu.in_interrupt(), "disabled since reset");
        assert_eq!(cpu.step(&mut bus), 15);
        assert_eq!(cpu.step(&mut bus), 60, "before the instruction after EN I");
        assert_eq!(cpu.ram()[8], 0x12);
        cpu.set_interrupt(false);
        run(&mut cpu, &mut bus, 2);
        assert_eq!(cpu.pc(), 0x012);
        cpu.step(&mut bus);
        cpu.set_interrupt(true);
        run(&mut cpu, &mut bus, 2);
        assert_eq!(
            (cpu.pc(), cpu.in_interrupt(), cpu.register(6)),
            (0x015, false, 1)
        );
    }

    /// A timer overflow waiting for its interrupt, the main program at 0x036, INT not asserted.
    fn timer_pending() -> (Cpu, TestBus) {
        let main = code(&[&[EN_I, EN_TCNTI, MOV_A_N, 0xff, MOV_T_A, STRT_T], &nops(40)]);
        let (mut cpu, mut bus) = with_interrupts(&main);
        run(&mut cpu, &mut bus, 6 + 32);
        assert_eq!(
            (cpu.timer(), cpu.pc(), cpu.in_interrupt()),
            (0, 0x036, false)
        );
        (cpu, bus)
    }

    #[test]
    fn the_external_interrupt_comes_before_the_timers() {
        let (mut cpu, mut bus) = timer_pending();
        cpu.set_interrupt(true);
        cpu.step(&mut bus);
        assert_eq!(cpu.pc(), 0x040);
        cpu.set_interrupt(false);
        run(&mut cpu, &mut bus, 2);
        assert_eq!(cpu.pc(), 0x036);
        cpu.step(&mut bus);
        assert_eq!((cpu.pc(), cpu.ram()[8]), (0x060, 0x36), "then the timer's");
        run(&mut cpu, &mut bus, 3);
        assert_eq!((cpu.pc(), cpu.register(6), cpu.register(7)), (0x037, 1, 1));
    }

    #[test]
    fn dis_tcnti_drops_a_waiting_timer_interrupt() {
        let (mut cpu, mut bus) = timer_pending();
        bus.load(0x040, &[DIS_TCNTI, EN_TCNTI, RETR]);
        cpu.set_interrupt(true);
        cpu.step(&mut bus);
        cpu.set_interrupt(false);
        run(&mut cpu, &mut bus, 3);
        assert_eq!(cpu.pc(), 0x036);
        cpu.step(&mut bus);
        assert_eq!(
            (cpu.pc(), cpu.in_interrupt(), cpu.register(7)),
            (0x037, false, 0)
        );
    }

    #[test]
    fn interrupts_run_in_memory_bank_0() {
        let mut bus = TestBus::new();
        bus.load(0x000, &[0x04, 0x10]);
        bus.load(0x003, &[0x04, 0x40]);
        bus.load(0x010, &[EN_I, SEL_MB1, 0x04, 0x20]); // JMP 0x820
        bus.load(0x820, &[NOP, 0x04, 0x20]); // JMP 0x820
        bus.load(0x040, &[0x04, 0x50]); // JMP 0x050, whatever SEL MB1
        bus.load(0x050, &[0x14, 0x58, RETR]); // CALL 0x058
        bus.load(0x058, &[RET]);
        let mut cpu = Cpu::new(Part::I8050);
        run(&mut cpu, &mut bus, 5);
        assert_eq!(cpu.pc(), 0x821);
        cpu.set_interrupt(true);
        cpu.step(&mut bus);
        cpu.set_interrupt(false);
        assert_eq!((cpu.pc(), cpu.ram()[8], cpu.ram()[9]), (0x040, 0x21, 0x08));
        for pc in [0x050, 0x058, 0x052, 0x821, 0x820] {
            cpu.step(&mut bus);
            assert_eq!(cpu.pc(), pc);
        }
    }

    #[test]
    fn jni_jumps_while_the_line_is_asserted() {
        let (mut cpu, mut bus) = machine(&[JNI, 0x40]);
        cpu.step(&mut bus);
        assert_eq!(cpu.pc(), 0x002);
        let (mut cpu, mut bus) = machine(&[JNI, 0x40]);
        cpu.set_interrupt(true);
        cpu.step(&mut bus);
        assert_eq!((cpu.pc(), cpu.in_interrupt()), (0x040, false));
        // An interrupt right after a JNI that missed the line returns to its target, as in MAME.
        let (mut cpu, mut bus) = with_interrupts(&[EN_I, JNI, 0x30, NOP]);
        run(&mut cpu, &mut bus, 3);
        assert_eq!(cpu.pc(), 0x013);
        cpu.set_interrupt(true);
        assert_eq!(cpu.step(&mut bus), 60);
        assert_eq!((cpu.pc(), cpu.ram()[8]), (0x040, 0x30));
    }

    #[test]
    fn a_clone_is_a_snapshot() {
        let (mut cpu, mut bus) = machine(&code(&[
            &[STRT_T, EN_TCNTI, 0xba, 50, 0xea, 0x04],
            &nops(60),
        ]));
        run(&mut cpu, &mut bus, 30);
        let mut snapshot = cpu.clone();
        run(&mut cpu, &mut bus, 40);
        run(&mut snapshot, &mut bus, 40);
        assert_eq!(format!("{snapshot:?}"), format!("{cpu:?}"));
    }
}
