//! The Fairchild F8: the 3850 CPU, and the timer and interrupt logic of the support chips around
//! it (3851 and 3856 PSU, 3853 SMI, the 38T56 inside the 3870 microcontroller), for the chess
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
//! - [`Timer`]: the timer, interrupt control and vector of a 3851, 3853, 3856 or 38T56.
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

/// The status register's sign flag: set when the result's bit 7 is clear (a positive result).
pub const SIGN: u8 = 0x01;
/// The status register's carry flag.
pub const CARRY: u8 = 0x02;
/// The status register's zero flag.
pub const ZERO: u8 = 0x04;
/// The status register's overflow flag.
pub const OVERFLOW: u8 = 0x08;
/// The status register's interrupt control bit: interrupts are taken while it is set.
pub const ICB: u8 = 0x10;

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
    /// Reads program memory: ROM (a 3851's or 3856's mask ROM among it), RAM, devices.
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
    pub isar: u8,
    /// The scratchpad: r0 to r8, J (r9), H (r10, r11), K (r12, r13), Q (r14, r15), the rest
    /// reached through the ISAR only.
    pub scratchpad: [u8; 64],
    /// The program counter.
    pub pc0: u16,
    /// The stack register: the return address of a call or an interrupt.
    pub pc1: u16,
    /// The data counter.
    pub dc0: u16,
    /// The auxiliary data counter.
    pub dc1: u16,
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

    /// The scratchpad pair H (r10, r11).
    pub fn h(&self) -> u16 {
        self.pair(H)
    }

    /// The scratchpad pair K (r12, r13).
    pub fn k(&self) -> u16 {
        self.pair(K)
    }

    /// The scratchpad pair Q (r14, r15).
    pub fn q(&self) -> u16 {
        self.pair(Q)
    }

    /// Runs one instruction, then takes an interrupt if one is requested and the ICB allows it,
    /// unless the instruction is a privileged one (`PK`, `PI`, `POP`, `JMP`, `EI`, `LR W,J`,
    /// `OUT`, `OUTS 4` to `15`), after which the next instruction always runs first. Returns the
    /// clock cycles it took: the instruction's machine cycles, the fetch of the next opcode among
    /// them, and 24 more for an interrupt.
    ///
    /// The opcodes are matched by exact values, not ranges: values compile to one jump table,
    /// ranges to chains of comparisons. Always inlined: in the machine's loop, the step saves and
    /// restores no host registers; each call site is a copy of the core, so a machine calls it
    /// from its loop only.
    #[inline(always)]
    #[expect(clippy::manual_range_patterns, reason = "each opcode by its name")]
    #[expect(clippy::too_many_lines, reason = "one arm for each group of opcodes")]
    pub fn step<B: Bus>(&mut self, bus: &mut B) -> u32 {
        let op = self.immediate(bus);
        let cycles = match op {
            // LR A,KU / KL / QU / QL
            0x00 | 0x01 | 0x02 | 0x03 => {
                self.a = self.scratchpad[usize::from(op) + K];
                SHORT
            }
            // LR KU / KL / QU / QL,A
            0x04 | 0x05 | 0x06 | 0x07 => {
                self.scratchpad[usize::from(op & 3) + K] = self.a;
                SHORT
            }
            // LR K,P
            0x08 => {
                self.set_pair(K, self.pc1);
                2 * LONG + SHORT
            }
            // LR P,K
            0x09 => {
                self.pc1 = self.pair(K);
                2 * LONG + SHORT
            }
            // LR A,IS
            0x0a => {
                self.a = self.isar;
                SHORT
            }
            // LR IS,A
            0x0b => {
                self.isar = self.a & 0x3f;
                SHORT
            }
            // PK
            0x0c => {
                self.pc1 = self.pc0;
                self.pc0 = self.pair(K);
                return self.privileged(2 * LONG + SHORT);
            }
            // LR P0,Q
            0x0d => {
                self.pc0 = self.pair(Q);
                2 * LONG + SHORT
            }
            // LR Q,DC
            0x0e => {
                self.set_pair(Q, self.dc0);
                2 * LONG + SHORT
            }
            // LR DC,Q
            0x0f => {
                self.dc0 = self.pair(Q);
                2 * LONG + SHORT
            }
            // LR DC,H
            0x10 => {
                self.dc0 = self.pair(H);
                2 * LONG + SHORT
            }
            // LR H,DC
            0x11 => {
                self.set_pair(H, self.dc0);
                2 * LONG + SHORT
            }
            // SR 1, SL 1, SR 4, SL 4: the bits shifted out are lost, carry and overflow clear.
            0x12 => {
                self.a = self.logic(self.a >> 1);
                SHORT
            }
            0x13 => {
                self.a = self.logic(self.a << 1);
                SHORT
            }
            0x14 => {
                self.a = self.logic(self.a >> 4);
                SHORT
            }
            0x15 => {
                self.a = self.logic(self.a << 4);
                SHORT
            }
            // LM
            0x16 => {
                self.a = self.load(bus);
                LONG + SHORT
            }
            // ST
            0x17 => {
                bus.write(self.dc0, self.a);
                self.dc0 = self.dc0.wrapping_add(1);
                LONG + SHORT
            }
            // COM
            0x18 => {
                self.a = self.logic(!self.a);
                SHORT
            }
            // LNK: adds the carry.
            0x19 => {
                self.a = if self.w & CARRY != 0 {
                    self.add(self.a, 1, 0)
                } else {
                    self.logic(self.a)
                };
                SHORT
            }
            // DI
            0x1a => {
                self.w &= !ICB;
                2 * SHORT
            }
            // EI
            0x1b => {
                self.w |= ICB;
                return self.privileged(2 * SHORT);
            }
            // POP
            0x1c => {
                self.pc0 = self.pc1;
                return self.privileged(2 * SHORT);
            }
            // LR W,J
            0x1d => {
                self.w = self.scratchpad[J] & 0x1f;
                return self.privileged(2 * SHORT);
            }
            // LR J,W
            0x1e => {
                self.scratchpad[J] = self.w;
                SHORT
            }
            // INC
            0x1f => {
                self.a = self.add(self.a, 1, 0);
                SHORT
            }
            // LI
            0x20 => {
                self.a = self.immediate(bus);
                LONG + SHORT
            }
            // NI
            0x21 => {
                let value = self.immediate(bus);
                self.a = self.logic(self.a & value);
                LONG + SHORT
            }
            // OI
            0x22 => {
                let value = self.immediate(bus);
                self.a = self.logic(self.a | value);
                LONG + SHORT
            }
            // XI
            0x23 => {
                let value = self.immediate(bus);
                self.a = self.logic(self.a ^ value);
                LONG + SHORT
            }
            // AI
            0x24 => {
                let value = self.immediate(bus);
                self.a = self.add(self.a, value, 0);
                LONG + SHORT
            }
            // CI: the flags of the operand minus A, A unchanged.
            0x25 => {
                let value = self.immediate(bus);
                self.add(!self.a, value, 1);
                LONG + SHORT
            }
            // IN
            0x26 => {
                let port = self.immediate(bus);
                let value = bus.port_read(port);
                self.a = self.logic(value);
                2 * LONG + SHORT
            }
            // OUT
            0x27 => {
                let port = self.immediate(bus);
                bus.port_write(port, self.a);
                return self.privileged(2 * LONG + SHORT);
            }
            // PI: a call; A keeps the address's high byte.
            0x28 => {
                let high = self.immediate(bus);
                let low = bus.read(self.pc0);
                self.a = high;
                self.pc1 = self.pc0.wrapping_add(1);
                self.pc0 = u16::from_be_bytes([high, low]);
                return self.privileged(3 * LONG + 2 * SHORT);
            }
            // JMP: A keeps the address's high byte.
            0x29 => {
                let high = self.immediate(bus);
                let low = bus.read(self.pc0);
                self.a = high;
                self.pc0 = u16::from_be_bytes([high, low]);
                return self.privileged(3 * LONG + SHORT);
            }
            // DCI
            0x2a => {
                let high = self.immediate(bus);
                let low = self.immediate(bus);
                self.dc0 = u16::from_be_bytes([high, low]);
                2 * LONG + 3 * SHORT
            }
            // NOP
            0x2b => SHORT,
            // XDC
            0x2c => {
                std::mem::swap(&mut self.dc0, &mut self.dc1);
                2 * SHORT
            }
            // DS r: the carry is set unless the register was 0.
            0x30 | 0x31 | 0x32 | 0x33 | 0x34 | 0x35 | 0x36 | 0x37 | 0x38 | 0x39 | 0x3a | 0x3b
            | 0x3c | 0x3d | 0x3e => {
                let r = self.register(op);
                self.scratchpad[r] = self.add(self.scratchpad[r], 0xff, 0);
                LONG
            }
            // LR A,r
            0x40 | 0x41 | 0x42 | 0x43 | 0x44 | 0x45 | 0x46 | 0x47 | 0x48 | 0x49 | 0x4a | 0x4b
            | 0x4c | 0x4d | 0x4e => {
                let r = self.register(op);
                self.a = self.scratchpad[r];
                SHORT
            }
            // LR r,A
            0x50 | 0x51 | 0x52 | 0x53 | 0x54 | 0x55 | 0x56 | 0x57 | 0x58 | 0x59 | 0x5a | 0x5b
            | 0x5c | 0x5d | 0x5e => {
                let r = self.register(op);
                self.scratchpad[r] = self.a;
                SHORT
            }
            // LISU
            0x60 | 0x61 | 0x62 | 0x63 | 0x64 | 0x65 | 0x66 | 0x67 => {
                self.isar = (self.isar & 0x07) | (op & 0x07) << 3;
                SHORT
            }
            // LISL
            0x68 | 0x69 | 0x6a | 0x6b | 0x6c | 0x6d | 0x6e | 0x6f => {
                self.isar = (self.isar & 0x38) | (op & 0x07);
                SHORT
            }
            // LIS
            0x70 | 0x71 | 0x72 | 0x73 | 0x74 | 0x75 | 0x76 | 0x77 | 0x78 | 0x79 | 0x7a | 0x7b
            | 0x7c | 0x7d | 0x7e | 0x7f => {
                self.a = op & 0x0f;
                SHORT
            }
            // BT: branches if any of the tested flags (sign, carry, zero) is set.
            0x80 | 0x81 | 0x82 | 0x83 | 0x84 | 0x85 | 0x86 | 0x87 => {
                SHORT + self.branch(bus, (self.w & op & 0x07) != 0) + SHORT
            }
            // AM
            0x88 => {
                let value = self.load(bus);
                self.a = self.add(self.a, value, 0);
                LONG + SHORT
            }
            // AMD
            0x89 => {
                let value = self.load(bus);
                self.a = self.add_decimal(self.a, value);
                LONG + SHORT
            }
            // NM
            0x8a => {
                let value = self.load(bus);
                self.a = self.logic(self.a & value);
                LONG + SHORT
            }
            // OM
            0x8b => {
                let value = self.load(bus);
                self.a = self.logic(self.a | value);
                LONG + SHORT
            }
            // XM
            0x8c => {
                let value = self.load(bus);
                self.a = self.logic(self.a ^ value);
                LONG + SHORT
            }
            // CM: the flags of the memory byte minus A, A unchanged.
            0x8d => {
                let value = self.load(bus);
                self.add(!self.a, value, 1);
                LONG + SHORT
            }
            // ADC: DC0 adds A, signed.
            0x8e => {
                self.dc0 = self.dc0.wrapping_add_signed(i16::from(self.a as i8));
                LONG + SHORT
            }
            // BR7: branches unless the ISAR's lower 3 bits are all set.
            0x8f => self.branch(bus, self.isar & 0x07 != 0x07) + SHORT,
            // BF: branches if all the tested flags (sign, carry, zero, overflow) are clear.
            0x90 | 0x91 | 0x92 | 0x93 | 0x94 | 0x95 | 0x96 | 0x97 | 0x98 | 0x99 | 0x9a | 0x9b
            | 0x9c | 0x9d | 0x9e | 0x9f => {
                SHORT + self.branch(bus, (self.w & op & 0x0f) == 0) + SHORT
            }
            // INS 0, 1
            0xa0 | 0xa1 => {
                let value = bus.port_read(op & 0x0f);
                self.a = self.logic(value);
                2 * SHORT
            }
            // INS 4 to 15
            0xa4 | 0xa5 | 0xa6 | 0xa7 | 0xa8 | 0xa9 | 0xaa | 0xab | 0xac | 0xad | 0xae | 0xaf => {
                let value = bus.port_read(op & 0x0f);
                self.a = self.logic(value);
                2 * LONG + SHORT
            }
            // OUTS 0, 1
            0xb0 | 0xb1 => {
                bus.port_write(op & 0x0f, self.a);
                2 * SHORT
            }
            // OUTS 4 to 15
            0xb4 | 0xb5 | 0xb6 | 0xb7 | 0xb8 | 0xb9 | 0xba | 0xbb | 0xbc | 0xbd | 0xbe | 0xbf => {
                bus.port_write(op & 0x0f, self.a);
                return self.privileged(2 * LONG + SHORT);
            }
            // AS r
            0xc0 | 0xc1 | 0xc2 | 0xc3 | 0xc4 | 0xc5 | 0xc6 | 0xc7 | 0xc8 | 0xc9 | 0xca | 0xcb
            | 0xcc | 0xcd | 0xce => {
                let r = self.register(op);
                self.a = self.add(self.a, self.scratchpad[r], 0);
                SHORT
            }
            // ASD r
            0xd0 | 0xd1 | 0xd2 | 0xd3 | 0xd4 | 0xd5 | 0xd6 | 0xd7 | 0xd8 | 0xd9 | 0xda | 0xdb
            | 0xdc | 0xdd | 0xde => {
                let r = self.register(op);
                self.a = self.add_decimal(self.a, self.scratchpad[r]);
                2 * SHORT
            }
            // XS r
            0xe0 | 0xe1 | 0xe2 | 0xe3 | 0xe4 | 0xe5 | 0xe6 | 0xe7 | 0xe8 | 0xe9 | 0xea | 0xeb
            | 0xec | 0xed | 0xee => {
                let r = self.register(op);
                self.a = self.logic(self.a ^ self.scratchpad[r]);
                SHORT
            }
            // NS r
            0xf0 | 0xf1 | 0xf2 | 0xf3 | 0xf4 | 0xf5 | 0xf6 | 0xf7 | 0xf8 | 0xf9 | 0xfa | 0xfb
            | 0xfc | 0xfd | 0xfe => {
                let r = self.register(op);
                self.a = self.logic(self.a & self.scratchpad[r]);
                SHORT
            }
            // Undefined: a no-operation (the 0x3F of the DS row takes DS's long cycle).
            0x2d | 0x2e | 0x2f | 0x3f | 0x4f | 0x5f | 0xa2 | 0xa3 | 0xb2 | 0xb3 | 0xcf | 0xdf
            | 0xef | 0xff => {
                self.illegal = Some(self.pc0.wrapping_sub(1));
                if op == 0x3f { LONG } else { SHORT }
            }
        };
        if self.w & ICB != 0
            && let Some(vector) = bus.interrupt()
        {
            // ROMC 10, 1C, 0F, 13: four long cycles; the device's vector replaces PC0, which
            // goes to PC1 (the next instruction is not fetched yet).
            self.pc1 = self.pc0;
            self.pc0 = vector;
            self.w &= !ICB;
            return self.privileged(cycles + 4 * LONG);
        }
        self.cycles += u64::from(cycles);
        cycles
    }

    /// Ends an instruction without looking at the interrupt request.
    fn privileged(&mut self, cycles: u32) -> u32 {
        self.cycles += u64::from(cycles);
        cycles
    }

    /// The byte at PC0, PC0 then past it.
    fn immediate<B: Bus>(&mut self, bus: &mut B) -> u8 {
        let value = bus.read(self.pc0);
        self.pc0 = self.pc0.wrapping_add(1);
        value
    }

    /// The byte at DC0, DC0 then past it.
    fn load<B: Bus>(&mut self, bus: &mut B) -> u8 {
        let value = bus.read(self.dc0);
        self.dc0 = self.dc0.wrapping_add(1);
        value
    }

    /// A relative branch's operand: if taken, PC0 adds it, signed (it counts from its own
    /// address), otherwise PC0 skips it. Returns the cycle it took.
    fn branch<B: Bus>(&mut self, bus: &mut B, taken: bool) -> u32 {
        if taken {
            let displacement = bus.read(self.pc0) as i8;
            self.pc0 = self.pc0.wrapping_add_signed(i16::from(displacement));
            LONG
        } else {
            self.pc0 = self.pc0.wrapping_add(1);
            SHORT
        }
    }

    /// The scratchpad register an opcode's lower 4 bits name: 0 to 11 directly; 12 the one the
    /// ISAR names; 13 and 14 the same, the ISAR then incremented or decremented within its bank.
    fn register(&mut self, op: u8) -> usize {
        let r = op & 0x0f;
        if r < 12 {
            return usize::from(r);
        }
        let isar = self.isar & 0x3f;
        match r {
            13 => self.isar = (isar & 0x38) | (isar.wrapping_add(1) & 0x07),
            14 => self.isar = (isar & 0x38) | (isar.wrapping_sub(1) & 0x07),
            _ => {}
        }
        usize::from(isar)
    }

    fn pair(&self, high: usize) -> u16 {
        u16::from_be_bytes([self.scratchpad[high], self.scratchpad[high + 1]])
    }

    fn set_pair(&mut self, high: usize, value: u16) {
        [self.scratchpad[high], self.scratchpad[high + 1]] = value.to_be_bytes();
    }

    /// The sign and zero flags of `value`.
    fn sign_zero(value: u8) -> u8 {
        (u8::from(value < 0x80) * SIGN) | (u8::from(value == 0) * ZERO)
    }

    /// Sets the sign and zero flags of a logical result and clears carry and overflow.
    fn logic(&mut self, value: u8) -> u8 {
        self.w = (self.w & !(OVERFLOW | ZERO | CARRY | SIGN)) | Cpu::sign_zero(value);
        value
    }

    /// Adds, with a carry in, setting the four flags.
    fn add(&mut self, n: u8, m: u8, carry: u8) -> u8 {
        let sum = u16::from(n) + u16::from(m) + u16::from(carry);
        let result = sum as u8;
        let mut w = (self.w & !(OVERFLOW | ZERO | CARRY | SIGN)) | Cpu::sign_zero(result);
        if sum > 0xff {
            w |= CARRY;
        }
        if (n ^ result) & (m ^ result) & 0x80 != 0 {
            w |= OVERFLOW;
        }
        self.w = w;
        result
    }

    /// The decimal add of `AMD` and `ASD`: the augend has had 0x66 added beforehand (the
    /// program's job), the flags are those of the binary sum, and each digit that did not carry
    /// gives back its 6 (adds 0xA, its carry suppressed).
    fn add_decimal(&mut self, augend: u8, addend: u8) -> u8 {
        let sum = self.add(augend, addend, 0);
        let carry = u16::from(augend) + u16::from(addend) > 0xff;
        let half_carry = (augend & 0x0f) + (addend & 0x0f) > 0x0f;
        let high = if carry {
            sum & 0xf0
        } else {
            sum.wrapping_add(0xa0) & 0xf0
        };
        let low = if half_carry {
            sum & 0x0f
        } else {
            sum.wrapping_add(0x0a) & 0x0f
        };
        high | low
    }
}

/// The support chip a [`Timer`] is part of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Chip {
    /// The 3853 static memory interface: its vector is programmed through its ports 0 and 1.
    F3853,
    /// The 3851 program storage unit: the 3853's timer and interrupts; its vector is a mask
    /// option, its ports 0 and 1 are its I/O ports A and B, the machine's.
    F3851 { vector: u16 },
    /// The 3856 program storage unit: a 3851 with a down-counting timer, its prescaler 2 to 128.
    F3856 { vector: u16 },
    /// The 38T56 of the 3870 microcontroller: a 3856 with a modulo and prescalers of 2 to 200;
    /// its port 2 reads the external interrupt pin.
    F38T56 { vector: u16 },
}

/// The 3853's timer counts from each value of its polynomial counter (an 8-bit shift register
/// fed back with the XNOR of bits 7, 5, 4 and 3) to its time-out: MAME's table, where 0xFE
/// takes 254 counts. 0xFF locks the register: the timer stops.
const COUNTS: [u8; 256] = {
    let mut table = [0xff; 256];
    let mut value: u8 = 0xfe;
    let mut counts: u8 = 0xfe;
    loop {
        table[value as usize] = counts;
        value = value << 1 | (!((value >> 7) ^ (value >> 5) ^ (value >> 4) ^ (value >> 3)) & 1);
        if counts == 0 {
            break;
        }
        counts -= 1;
    }
    table
};

/// The 3853's clock cycles per timer count.
const PRESCALER: i32 = 31;

/// The timer and interrupt logic of an F8 support chip: an interrupt control port, a timer, the
/// interrupt vector and an external interrupt input. Its four ports are [`read`](Timer::read)
/// and [`write`](Timer::write) by their offset; it counts the CPU's clock cycles
/// ([`clock`](Timer::clock)). One request latch serves both sources; the vector's bit 7 tells
/// them apart: clear for the timer, set for the external input.
///
/// Not modelled, as in MAME: the priority daisy chain (one interrupting chip per machine here),
/// the 3856's and 38T56's pulse-width and event-counter modes, the 38T56's choice of the
/// external input's active level.
#[derive(Clone, Debug, PartialEq, Eq)]
#[expect(clippy::struct_field_names, reason = "the datasheet's names")]
pub struct Timer {
    chip: Chip,
    vector: u16,
    external_enabled: bool,
    timer_enabled: bool,
    /// The interrupt request latch.
    request: bool,
    /// The external interrupt input, active.
    external: bool,
    /// The timer counts.
    running: bool,
    /// Clock cycles to the next time-out (3851, 3853) or count (3856, 38T56): at most 255
    /// counts of the 3853's prescaler, a 32-bit count is cheaper than a 64-bit one on a 32-bit
    /// host.
    until: i32,
    /// Clock cycles per count of the 3856 and 38T56.
    prescaler: u32,
    /// The 3856's and 38T56's count.
    count: u8,
    /// The 38T56's reload value.
    modulo: u8,
}

impl Timer {
    /// The chip at power-on.
    pub fn new(chip: Chip) -> Timer {
        let vector = match chip {
            Chip::F3853 => 0,
            Chip::F3851 { vector } | Chip::F3856 { vector } | Chip::F38T56 { vector } => vector,
        };
        let mut timer = Timer {
            chip,
            vector,
            external_enabled: false,
            timer_enabled: false,
            request: false,
            external: false,
            running: false,
            until: 0,
            prescaler: 32,
            count: 0,
            modulo: 0,
        };
        timer.reset();
        timer
    }

    /// Clears its ports (MAME's reset): no vector programmed, interrupts disabled, the timer
    /// loaded with 0 (a 3853's counts, a 38T56's is stopped).
    pub fn reset(&mut self) {
        for offset in 0..4 {
            self.write(offset, 0);
        }
    }

    /// Reads its port `offset` (taken modulo 4): a 3853's vector (0 high byte, 1 low byte), a
    /// 38T56's external interrupt pin (2, bit 7 high while inactive), a 3856's or 38T56's count
    /// (3). The others read 0; a PSU's ports 0 and 1 are the machine's.
    pub fn read(&self, offset: u8) -> u8 {
        match (self.chip, offset & 3) {
            (Chip::F3853, 0) => (self.vector >> 8) as u8,
            (Chip::F3853, 1) => self.vector as u8,
            (Chip::F38T56 { .. }, 2) => {
                if self.external {
                    0
                } else {
                    0x80
                }
            }
            (Chip::F3856 { .. } | Chip::F38T56 { .. }, 3) => self.count,
            _ => 0,
        }
    }

    /// Writes its port `offset` (taken modulo 4): a 3853's vector (0 high byte, 1 low byte), the
    /// interrupt control (2), the timer (3, which also drops a pending request). A PSU's ports 0
    /// and 1 are the machine's: ignored.
    pub fn write(&mut self, offset: u8, value: u8) {
        match offset & 3 {
            0 => {
                if self.chip == Chip::F3853 {
                    self.vector = u16::from(value) << 8 | (self.vector & 0x00ff);
                }
            }
            1 => {
                if self.chip == Chip::F3853 {
                    self.vector = (self.vector & 0xff00) | u16::from(value);
                }
            }
            2 => self.control(value),
            _ => {
                self.request = false;
                match self.chip {
                    Chip::F3853 | Chip::F3851 { .. } => {
                        self.running = value != 0xff;
                        self.until = PRESCALER * i32::from(COUNTS[usize::from(value)]);
                    }
                    Chip::F3856 { .. } | Chip::F38T56 { .. } => {
                        if let Chip::F38T56 { .. } = self.chip {
                            self.modulo = value;
                        }
                        self.count = value;
                        self.until = self.prescaler as i32;
                    }
                }
            }
        }
    }

    /// The interrupt control port. A 3851 or 3853: bits 0 and 1 are 1 for external interrupts,
    /// 3 for timer interrupts. A 3856: bits 0 and 1 are 1 for external interrupts, 2 for both, 3
    /// for timer interrupts; bits 2 and 3 select a prescaler of 32, 128, 8 or 2; bit 4 stops the
    /// timer. A 38T56: bit 0 enables external interrupts, bit 1 timer interrupts, bit 3 starts the
    /// timer, bits 5, 6 and 7 multiply its prescaler by 2, 5 and 20.
    fn control(&mut self, value: u8) {
        let start = match self.chip {
            Chip::F3853 | Chip::F3851 { .. } => {
                self.external_enabled = value & 3 == 1;
                self.timer_enabled = value & 3 == 3;
                return;
            }
            Chip::F3856 { .. } => {
                self.prescaler = [32, 128, 8, 2][usize::from(value >> 2 & 3)];
                self.external_enabled = value & 3 == 1 || value & 3 == 2;
                self.timer_enabled = value & 2 != 0;
                value & 0x10 == 0
            }
            Chip::F38T56 { .. } => {
                self.prescaler = 1;
                if value & 0x20 != 0 {
                    self.prescaler *= 2;
                }
                if value & 0x40 != 0 {
                    self.prescaler *= 5;
                }
                if value & 0x80 != 0 {
                    self.prescaler *= 20;
                }
                self.external_enabled = value & 1 != 0;
                self.timer_enabled = value & 2 != 0;
                value & 0x08 != 0
            }
        };
        // Started or stopped: the count goes on from where it was, a whole count away.
        if start != self.running {
            self.running = start;
            self.until = self.prescaler as i32;
        }
    }

    /// Lets `cycles` CPU clock cycles go by.
    #[inline]
    pub fn clock(&mut self, cycles: u32) {
        if !self.running {
            return;
        }
        // Beyond the countdown's range, in slices.
        let mut cycles = cycles;
        while cycles > i32::MAX as u32 {
            self.count_down(i32::MAX);
            cycles -= i32::MAX as u32;
        }
        self.count_down(cycles as i32);
    }

    /// `cycles` (0 to `i32::MAX`) of a running timer; `until` is not negative between calls, so
    /// that the difference does not overflow.
    #[inline]
    fn count_down(&mut self, cycles: i32) {
        self.until -= cycles;
        if self.until <= 0 {
            self.time_out();
        }
    }

    /// The counts and time-outs the countdown has reached.
    fn time_out(&mut self) {
        while self.until <= 0 {
            match self.chip {
                // A time-out, then again every 255 counts.
                Chip::F3853 | Chip::F3851 { .. } => {
                    self.request |= self.timer_enabled;
                    self.until += PRESCALER * 255;
                }
                // A count; reaching 0 reloads the modulo (0 on a 3856) and times out.
                Chip::F3856 { .. } | Chip::F38T56 { .. } => {
                    self.count = self.count.wrapping_sub(1);
                    if self.count == 0 {
                        self.count = self.modulo;
                        self.request |= self.timer_enabled;
                    }
                    self.until += self.prescaler as i32;
                }
            }
        }
    }

    /// The external interrupt input: becoming active while external interrupts are enabled
    /// latches a request.
    pub fn set_external_interrupt(&mut self, active: bool) {
        if active && !self.external && self.external_enabled {
            self.request = true;
        }
        self.external = active;
    }

    /// The interrupt request line. A request latched while both sources are disabled waits for
    /// one to be enabled again (MAME would vector to 0 at once).
    pub fn requesting(&self) -> bool {
        self.request && (self.external_enabled || self.timer_enabled)
    }

    /// The CPU takes the interrupt: the vector (bit 7 set if external interrupts are enabled,
    /// clear if timer interrupts are), the request dropped. `None` without a request.
    pub fn acknowledge(&mut self) -> Option<u16> {
        if !self.request {
            return None;
        }
        let vector = if self.external_enabled {
            self.vector | 0x0080
        } else if self.timer_enabled {
            self.vector & !0x0080
        } else {
            return None;
        };
        self.request = false;
        Some(vector)
    }
}

#[cfg(test)]
mod tests {
    mod conformance;

    use super::*;

    /// 64 KB of RAM, input ports, a log of the outputs, a pending interrupt and a 3853 at ports
    /// 0x0C to 0x0F.
    struct TestBus {
        memory: Vec<u8>,
        inputs: [u8; 256],
        outputs: Vec<(u8, u8)>,
        pending: Option<u16>,
        timer: Timer,
        acknowledged: u32,
    }

    impl Bus for TestBus {
        fn read(&mut self, address: u16) -> u8 {
            self.memory[usize::from(address)]
        }

        fn write(&mut self, address: u16, value: u8) {
            self.memory[usize::from(address)] = value;
        }

        fn port_read(&mut self, port: u8) -> u8 {
            match port {
                0x0c..=0x0f => self.timer.read(port),
                _ => self.inputs[usize::from(port)],
            }
        }

        fn port_write(&mut self, port: u8, value: u8) {
            self.outputs.push((port, value));
            if let 0x0c..=0x0f = port {
                self.timer.write(port, value);
            }
        }

        fn interrupt(&mut self) -> Option<u16> {
            let vector = self.pending.take().or_else(|| self.timer.acknowledge());
            if vector.is_some() {
                self.acknowledged += 1;
            }
            vector
        }
    }

    /// A CPU at `at`, its program there.
    fn load_at(at: u16, program: &[u8]) -> (Cpu, TestBus) {
        let mut memory = vec![0x2b; 0x10000]; // NOP everywhere
        let start = usize::from(at);
        memory[start..start + program.len()].copy_from_slice(program);
        let mut cpu = Cpu::new();
        cpu.pc0 = at;
        let bus = TestBus {
            memory,
            inputs: [0; 256],
            outputs: Vec::new(),
            pending: None,
            timer: Timer::new(Chip::F3853),
            acknowledged: 0,
        };
        (cpu, bus)
    }

    fn load(program: &[u8]) -> (Cpu, TestBus) {
        load_at(0, program)
    }

    /// Runs `n` instructions; their cycles.
    fn run(cpu: &mut Cpu, bus: &mut TestBus, n: usize) -> u32 {
        (0..n).map(|_| cpu.step(bus)).sum()
    }

    /// The flags of a binary sum, computed independently of the core.
    fn sum_flags(n: u8, m: u8, carry: bool) -> u8 {
        let wide = u16::from(n) + u16::from(m) + u16::from(carry);
        let result = wide as u8;
        let signed = i16::from(n as i8) + i16::from(m as i8) + i16::from(carry);
        let mut w = 0;
        if result < 0x80 {
            w |= SIGN;
        }
        if result == 0 {
            w |= ZERO;
        }
        if wide > 0xff {
            w |= CARRY;
        }
        if !(-128..=127).contains(&signed) {
            w |= OVERFLOW;
        }
        w
    }

    fn bcd(n: u32) -> u8 {
        (n / 10 * 16 + n % 10) as u8
    }

    // ---- The CPU ----

    #[test]
    fn power_on_and_reset() {
        let mut cpu = Cpu::new();
        assert_eq!(cpu, Cpu::default());
        assert_eq!((cpu.pc0, cpu.pc1, cpu.dc0, cpu.a, cpu.w), (0, 0, 0, 0, 0));
        cpu.pc0 = 0x1234;
        cpu.dc0 = 0x5678;
        cpu.a = 0x42;
        cpu.w = 0x1f;
        cpu.reset();
        assert_eq!(cpu.pc0, 0);
        assert_eq!(cpu.pc1, 0x1234);
        assert_eq!(cpu.w, 0x0f);
        assert_eq!((cpu.a, cpu.dc0), (0x42, 0x5678));
    }

    #[test]
    fn accumulator_and_named_registers() {
        // LIS 9; LR KU,A; LIS 8; LR KL,A; LIS 7; LR QU,A; LIS 6; LR QL,A
        let (mut cpu, mut bus) = load(&[0x79, 0x04, 0x78, 0x05, 0x77, 0x06, 0x76, 0x07]);
        run(&mut cpu, &mut bus, 8);
        assert_eq!(cpu.k(), 0x0908);
        assert_eq!(cpu.q(), 0x0706);
        assert_eq!(&cpu.scratchpad[12..16], &[9, 8, 7, 6]);
        for (op, expected) in [(0x00, 9), (0x01, 8), (0x02, 7), (0x03, 6)] {
            cpu.pc0 = 0x100;
            bus.memory[0x100] = op;
            cpu.step(&mut bus);
            assert_eq!(cpu.a, expected, "opcode {op:02x}");
        }
        // LIS leaves the flags alone.
        cpu.w = 0x0f;
        cpu.pc0 = 0x100;
        bus.memory[0x100] = 0x7f;
        cpu.step(&mut bus);
        assert_eq!((cpu.a, cpu.w), (0x0f, 0x0f));
    }

    #[test]
    fn scratchpad_direct() {
        for r in 0..12u8 {
            // LI 0x80+r; LR r,A; LIS 0; LR A,r
            let (mut cpu, mut bus) = load(&[0x20, 0x80 + r, 0x50 + r, 0x70, 0x40 + r]);
            cpu.w = OVERFLOW | CARRY;
            run(&mut cpu, &mut bus, 2);
            assert_eq!(cpu.scratchpad[usize::from(r)], 0x80 + r);
            assert_eq!(cpu.scratchpad.iter().filter(|&&b| b != 0).count(), 1);
            run(&mut cpu, &mut bus, 2);
            assert_eq!(cpu.a, 0x80 + r);
            // Moves leave the flags alone.
            assert_eq!(cpu.w, OVERFLOW | CARRY);
        }
        // J and H are r9 to r11.
        let (mut cpu, _) = load(&[]);
        cpu.scratchpad[10] = 0xab;
        cpu.scratchpad[11] = 0xcd;
        assert_eq!(cpu.h(), 0xabcd);
    }

    #[test]
    fn isar_addressing() {
        // LISU 2; LISL 7: ISAR = octal 27.
        let (mut cpu, mut bus) = load(&[0x62, 0x6f]);
        run(&mut cpu, &mut bus, 2);
        assert_eq!(cpu.isar, 0o27);
        // LR I,A (5D) increments within the bank: 27 -> 20.
        cpu.a = 0x55;
        cpu.pc0 = 0x100;
        bus.memory[0x100..0x103].copy_from_slice(&[0x5d, 0x5e, 0x5c]);
        cpu.step(&mut bus);
        assert_eq!((cpu.scratchpad[0o27], cpu.isar), (0x55, 0o20));
        // LR D,A (5E) decrements within the bank: 20 -> 27.
        cpu.a = 0x66;
        cpu.step(&mut bus);
        assert_eq!((cpu.scratchpad[0o20], cpu.isar), (0x66, 0o27));
        // LR S,A (5C) leaves it.
        cpu.a = 0x77;
        cpu.step(&mut bus);
        assert_eq!((cpu.scratchpad[0o27], cpu.isar), (0x77, 0o27));
        // LR A,I / LR A,D / LR A,S read the same ways.
        bus.memory[0x103..0x106].copy_from_slice(&[0x4d, 0x4e, 0x4c]);
        cpu.step(&mut bus);
        assert_eq!((cpu.a, cpu.isar), (0x77, 0o20));
        cpu.step(&mut bus);
        assert_eq!((cpu.a, cpu.isar), (0x66, 0o27));
        cpu.step(&mut bus);
        assert_eq!((cpu.a, cpu.isar), (0x77, 0o27));
        // LISU keeps the lower bits, LISL the upper ones.
        bus.memory[0x106..0x108].copy_from_slice(&[0x65, 0x6a]);
        cpu.step(&mut bus);
        assert_eq!(cpu.isar, 0o57);
        cpu.step(&mut bus);
        assert_eq!(cpu.isar, 0o52);
        // LR A,IS; LR IS,A keeps 6 bits.
        bus.memory[0x108..0x10c].copy_from_slice(&[0x0a, 0x20, 0xff, 0x0b]);
        cpu.step(&mut bus);
        assert_eq!(cpu.a, 0o52);
        run(&mut cpu, &mut bus, 2);
        assert_eq!(cpu.isar, 0x3f);
        // The ISAR reaches the registers above r15: bank 7.
        cpu.scratchpad[0x3f] = 0x12;
        bus.memory[0x10c] = 0x4c;
        cpu.step(&mut bus);
        assert_eq!(cpu.a, 0x12);
    }

    #[test]
    fn isar_operations() {
        // AS I, XS D, NS S, DS I, ASD S at octal 30/31.
        let (mut cpu, mut bus) = load(&[0x63, 0x68, 0xcd, 0xee, 0xfc, 0x3d, 0xdc]);
        cpu.scratchpad[0o30] = 0x0f;
        cpu.scratchpad[0o31] = 0x3c;
        cpu.a = 0x01;
        run(&mut cpu, &mut bus, 3);
        assert_eq!((cpu.a, cpu.isar), (0x10, 0o31));
        cpu.step(&mut bus); // XS D: 0x10 ^ 0x3c
        assert_eq!((cpu.a, cpu.isar), (0x2c, 0o30));
        cpu.step(&mut bus); // NS S: 0x2c & 0x0f
        assert_eq!((cpu.a, cpu.isar), (0x0c, 0o30));
        cpu.step(&mut bus); // DS I
        assert_eq!((cpu.scratchpad[0o30], cpu.isar), (0x0e, 0o31));
        cpu.a = 0x66 + 0x15;
        cpu.step(&mut bus); // ASD S: 15 + 3C is not BCD, but the arithmetic is defined
        assert_eq!(cpu.isar, 0o31);
    }

    #[test]
    fn br7_loop_sums_a_bank() {
        // LISU 2; LISL 0; LIS 0; loop: AS I; BR7 loop. Ends when the ISAR reaches octal 27.
        let (mut cpu, mut bus) = load(&[0x62, 0x68, 0x70, 0xcd, 0x8f, 0xfe]);
        for (i, r) in (0o20..0o30).enumerate() {
            cpu.scratchpad[r] = 1 << i;
        }
        let mut steps = 0;
        while cpu.pc0 != 6 {
            cpu.step(&mut bus);
            steps += 1;
            assert!(steps < 100);
        }
        assert_eq!(cpu.a, 0x7f); // r16 to r22, not r23
        assert_eq!(cpu.isar, 0o27);
    }

    #[test]
    fn add_flags_every_pair() {
        // AS 0
        let (mut cpu, mut bus) = load(&[0xc0]);
        for n in 0..=255u8 {
            for m in 0..=255u8 {
                cpu.pc0 = 0;
                cpu.a = n;
                cpu.scratchpad[0] = m;
                cpu.w = ICB ^ CARRY; // the carry in is not used
                bus.memory[0] = 0xc0;
                cpu.step(&mut bus);
                assert_eq!(cpu.a, n.wrapping_add(m));
                assert_eq!(cpu.w, ICB | sum_flags(n, m, false), "{n:02x} + {m:02x}");
            }
        }
    }

    #[test]
    fn add_flags_examples() {
        for (n, m, sum, w) in [
            (0x01, 0x01, 0x02, SIGN),
            (0x7f, 0x01, 0x80, OVERFLOW),
            (0xff, 0x01, 0x00, CARRY | ZERO | SIGN),
            (0x80, 0x80, 0x00, CARRY | OVERFLOW | ZERO | SIGN),
            (0xff, 0xff, 0xfe, CARRY),
            (0x40, 0x40, 0x80, OVERFLOW),
            (0x00, 0x00, 0x00, ZERO | SIGN),
        ] {
            // AI m
            let (mut cpu, mut bus) = load(&[0x24, m]);
            cpu.a = n;
            assert_eq!(cpu.step(&mut bus), 10);
            assert_eq!((cpu.a, cpu.w), (sum, w), "{n:02x} + {m:02x}");
        }
        // AM
        let (mut cpu, mut bus) = load(&[0x88]);
        bus.memory[0x400] = 0x90;
        cpu.dc0 = 0x400;
        cpu.a = 0x90;
        assert_eq!(cpu.step(&mut bus), 10);
        assert_eq!(
            (cpu.a, cpu.w, cpu.dc0),
            (0x20, CARRY | OVERFLOW | SIGN, 0x401)
        );
    }

    #[test]
    fn compare_every_pair() {
        // CI m: the flags of m - A; A unchanged.
        let (mut cpu, mut bus) = load(&[0x25, 0]);
        for a in 0..=255u8 {
            for m in 0..=255u8 {
                cpu.pc0 = 0;
                cpu.a = a;
                cpu.w = 0;
                bus.memory[1] = m;
                cpu.step(&mut bus);
                assert_eq!(cpu.a, a);
                let difference = m.wrapping_sub(a);
                let mut w = 0;
                if difference < 0x80 {
                    w |= SIGN;
                }
                if difference == 0 {
                    w |= ZERO;
                }
                if m >= a {
                    w |= CARRY; // no borrow
                }
                if (m as i8).checked_sub(a as i8).is_none() {
                    w |= OVERFLOW;
                }
                assert_eq!(cpu.w, w, "CI {m:02x} with A {a:02x}");
            }
        }
        // CM, and its pointer.
        let (mut cpu, mut bus) = load(&[0x8d, 0x8d]);
        bus.memory[0x300] = 5;
        bus.memory[0x301] = 3;
        cpu.dc0 = 0x300;
        cpu.a = 5;
        assert_eq!(cpu.step(&mut bus), 10);
        assert_eq!(cpu.w, CARRY | ZERO | SIGN);
        cpu.step(&mut bus);
        assert_eq!((cpu.w, cpu.a, cpu.dc0), (0, 5, 0x302)); // 3 - 5: negative, borrow
    }

    #[test]
    fn increment_decrement_link() {
        // INC
        for (a, result, w) in [
            (0x00, 0x01, SIGN),
            (0x7f, 0x80, OVERFLOW),
            (0xff, 0x00, CARRY | ZERO | SIGN),
        ] {
            let (mut cpu, mut bus) = load(&[0x1f]);
            cpu.a = a;
            assert_eq!(cpu.step(&mut bus), 4);
            assert_eq!((cpu.a, cpu.w), (result, w));
        }
        // DS r: the carry is set unless the register was 0.
        for (r, result, w) in [
            (0x01, 0x00, CARRY | ZERO | SIGN),
            (0x00, 0xff, 0),
            (0x80, 0x7f, CARRY | OVERFLOW | SIGN),
            (0x02, 0x01, CARRY | SIGN),
        ] {
            let (mut cpu, mut bus) = load(&[0x35]);
            cpu.scratchpad[5] = r;
            assert_eq!(cpu.step(&mut bus), 6);
            assert_eq!((cpu.scratchpad[5], cpu.w), (result, w), "DS of {r:02x}");
        }
        // LNK adds the carry and sets every flag; without a carry it only tests A.
        let (mut cpu, mut bus) = load(&[0x19, 0x19]);
        cpu.a = 0xff;
        cpu.w = CARRY | OVERFLOW;
        cpu.step(&mut bus);
        assert_eq!((cpu.a, cpu.w), (0x00, CARRY | ZERO | SIGN));
        cpu.a = 0x7f;
        cpu.w = OVERFLOW;
        cpu.step(&mut bus);
        assert_eq!((cpu.a, cpu.w), (0x7f, SIGN));
        // A 16-bit add with LNK: 0x01ff + 0x0001.
        // LR A,1; AS 3; LR 1,A; LR A,0; LNK; AS 2; LR 0,A
        let (mut cpu, mut bus) = load(&[0x41, 0xc3, 0x51, 0x40, 0x19, 0xc2, 0x50]);
        cpu.scratchpad[..4].copy_from_slice(&[0x01, 0xff, 0x00, 0x01]);
        run(&mut cpu, &mut bus, 7);
        assert_eq!(&cpu.scratchpad[..2], &[0x02, 0x00]);
    }

    #[test]
    fn logic_and_shifts() {
        let cases: &[(&[u8], u8, u8, u8)] = &[
            (&[0x21, 0x0f], 0x3c, 0x0c, SIGN),        // NI
            (&[0x21, 0x00], 0xff, 0x00, ZERO | SIGN), // NI
            (&[0x22, 0x80], 0x01, 0x81, 0),           // OI
            (&[0x23, 0xff], 0xff, 0x00, ZERO | SIGN), // XI
            (&[0x18], 0x0f, 0xf0, 0),                 // COM
            (&[0x18], 0xff, 0x00, ZERO | SIGN),       // COM
            (&[0x12], 0x81, 0x40, SIGN),              // SR 1: no carry out
            (&[0x12], 0x01, 0x00, ZERO | SIGN),       // SR 1
            (&[0x13], 0x81, 0x02, SIGN),              // SL 1: no carry out
            (&[0x13], 0x40, 0x80, 0),                 // SL 1: no overflow
            (&[0x13], 0x80, 0x00, ZERO | SIGN),       // SL 1
            (&[0x14], 0xf5, 0x0f, SIGN),              // SR 4
            (&[0x15], 0x1f, 0xf0, 0),                 // SL 4
            (&[0x15], 0xf0, 0x00, ZERO | SIGN),       // SL 4
        ];
        for &(program, a, result, w) in cases {
            let (mut cpu, mut bus) = load(program);
            cpu.a = a;
            cpu.w = ICB | OVERFLOW | CARRY;
            cpu.step(&mut bus);
            assert_eq!(
                (cpu.a, cpu.w),
                (result, ICB | w),
                "{program:02x?} on {a:02x}"
            );
        }
        // NS, XS
        let (mut cpu, mut bus) = load(&[0xf3, 0xe4]);
        cpu.scratchpad[3] = 0xf0;
        cpu.scratchpad[4] = 0xa0;
        cpu.a = 0xaa;
        cpu.w = CARRY;
        cpu.step(&mut bus);
        assert_eq!((cpu.a, cpu.w), (0xa0, 0));
        cpu.step(&mut bus);
        assert_eq!((cpu.a, cpu.w), (0x00, ZERO | SIGN));
        // NM, OM, XM through DC0.
        let (mut cpu, mut bus) = load(&[0x8a, 0x8b, 0x8c]);
        bus.memory[0x500..0x503].copy_from_slice(&[0x3c, 0x81, 0xff]);
        cpu.dc0 = 0x500;
        cpu.a = 0x0f;
        cpu.step(&mut bus);
        assert_eq!((cpu.a, cpu.w), (0x0c, SIGN));
        cpu.step(&mut bus);
        assert_eq!((cpu.a, cpu.w), (0x8d, 0));
        cpu.step(&mut bus);
        assert_eq!((cpu.a, cpu.w, cpu.dc0), (0x72, SIGN, 0x503));
    }

    #[test]
    fn decimal_add_every_pair() {
        // ASD 0 and AMD, with the augend's 0x66 added beforehand.
        let (mut cpu, mut bus) = load(&[0xd0, 0x89]);
        for a in 0..100 {
            for b in 0..100 {
                let expected = (bcd((a + b) % 100), a + b >= 100);
                cpu.pc0 = 0;
                cpu.a = bcd(a).wrapping_add(0x66);
                cpu.scratchpad[0] = bcd(b);
                assert_eq!(cpu.step(&mut bus), 8);
                assert_eq!((cpu.a, cpu.w & CARRY != 0), expected, "ASD {a} + {b}");
                cpu.pc0 = 1;
                cpu.a = bcd(a).wrapping_add(0x66);
                cpu.dc0 = 0x200;
                bus.memory[0x200] = bcd(b);
                assert_eq!(cpu.step(&mut bus), 10);
                assert_eq!((cpu.a, cpu.w & CARRY != 0), expected, "AMD {a} + {b}");
                assert_eq!(cpu.dc0, 0x201);
            }
        }
    }

    #[test]
    fn decimal_add_flags_are_the_binary_sums() {
        // 00 + 00: 0x66 + 0x00 = 0x66, adjusted to 0x00; the flags are those of 0x66.
        let (mut cpu, mut bus) = load(&[0xd1]);
        cpu.a = 0x66;
        cpu.step(&mut bus);
        assert_eq!((cpu.a, cpu.w), (0x00, SIGN));
        // 34 + 66: 0x9A + 0x66 = 0x100: carry, zero.
        let (mut cpu, mut bus) = load(&[0xd1]);
        cpu.a = 0x9a;
        cpu.scratchpad[1] = 0x66;
        cpu.step(&mut bus);
        assert_eq!((cpu.a, cpu.w), (0x00, CARRY | ZERO | SIGN));
        // 19 + 28: 0x7F + 0x28 = 0xA7, overflow, negative; adjusted to 0x47.
        let (mut cpu, mut bus) = load(&[0xd1]);
        cpu.a = 0x7f;
        cpu.scratchpad[1] = 0x28;
        cpu.step(&mut bus);
        assert_eq!((cpu.a, cpu.w), (0x47, OVERFLOW));
        // A 4-digit BCD counter in r0:r1, incremented 1234 times.
        // LIS 1; AI 0x66; ASD 1; LR 1,A; LI 0x66; LNK; ASD 0; LR 0,A
        let program = [0x71, 0x24, 0x66, 0xd1, 0x51, 0x20, 0x66, 0x19, 0xd0, 0x50];
        let (mut cpu, mut bus) = load(&program);
        for _ in 0..1234 {
            cpu.pc0 = 0;
            run(&mut cpu, &mut bus, 8);
        }
        assert_eq!(&cpu.scratchpad[..2], &[0x12, 0x34]);
    }

    #[test]
    fn data_counters() {
        // DCI 0x1234; LM; ST; XDC; DCI 0x2000; LR Q,DC; XDC; LR H,DC
        let program = [
            0x2a, 0x12, 0x34, 0x16, 0x17, 0x2c, 0x2a, 0x20, 0x00, 0x0e, 0x2c, 0x11,
        ];
        let (mut cpu, mut bus) = load(&program);
        bus.memory[0x1234] = 0x99;
        cpu.w = 0x0a;
        assert_eq!(cpu.step(&mut bus), 24);
        assert_eq!(cpu.dc0, 0x1234);
        assert_eq!(cpu.step(&mut bus), 10);
        assert_eq!((cpu.a, cpu.dc0), (0x99, 0x1235));
        assert_eq!(cpu.step(&mut bus), 10);
        assert_eq!((bus.memory[0x1235], cpu.dc0), (0x99, 0x1236));
        assert_eq!(cpu.step(&mut bus), 8);
        assert_eq!((cpu.dc0, cpu.dc1), (0, 0x1236));
        run(&mut cpu, &mut bus, 2);
        assert_eq!(cpu.q(), 0x2000);
        cpu.step(&mut bus);
        assert_eq!((cpu.dc0, cpu.dc1), (0x1236, 0x2000));
        cpu.step(&mut bus);
        assert_eq!(cpu.h(), 0x1236);
        assert_eq!(cpu.w, 0x0a); // none of these touch the flags
        // LR DC,Q and LR DC,H.
        let (mut cpu, mut bus) = load(&[0x0f, 0x10]);
        cpu.scratchpad[10..16].copy_from_slice(&[0xab, 0xcd, 0, 0, 0x12, 0x34]);
        assert_eq!(cpu.step(&mut bus), 16);
        assert_eq!(cpu.dc0, 0x1234);
        assert_eq!(cpu.step(&mut bus), 16);
        assert_eq!(cpu.dc0, 0xabcd);
        // ADC adds A, signed; the pointer wraps.
        let (mut cpu, mut bus) = load(&[0x8e, 0x8e, 0x8e]);
        cpu.dc0 = 0x1000;
        cpu.a = 0x7f;
        cpu.step(&mut bus);
        assert_eq!(cpu.dc0, 0x107f);
        cpu.a = 0x80;
        cpu.step(&mut bus);
        assert_eq!(cpu.dc0, 0x0fff);
        cpu.dc0 = 0xffff;
        cpu.a = 0x01;
        cpu.step(&mut bus);
        assert_eq!(cpu.dc0, 0x0000);
        // LM wraps at the top of memory.
        let (mut cpu, mut bus) = load(&[0x16]);
        cpu.dc0 = 0xffff;
        bus.memory[0xffff] = 0x5a;
        cpu.step(&mut bus);
        assert_eq!((cpu.a, cpu.dc0), (0x5a, 0));
    }

    #[test]
    fn block_copy_with_both_counters() {
        // DCI 0x0200; XDC; DCI 0x0300; XDC; LI 16; LR 1,A;
        // loop: LM; XDC; ST; XDC; DS 1; BNZ loop
        let program = [
            0x2a, 0x02, 0x00, 0x2c, 0x2a, 0x03, 0x00, 0x2c, 0x20, 0x10, 0x51, 0x16, 0x2c, 0x17,
            0x2c, 0x31, 0x94, 0xfa,
        ];
        let (mut cpu, mut bus) = load(&program);
        for i in 0..32 {
            bus.memory[0x200 + i] = i as u8 + 1;
        }
        while cpu.pc0 != program.len() as u16 {
            cpu.step(&mut bus);
        }
        assert_eq!(bus.memory[0x300..0x310], bus.memory[0x200..0x210]);
        assert_eq!(bus.memory[0x310], 0x2b);
        assert_eq!((cpu.dc0, cpu.dc1), (0x210, 0x310));
    }

    #[test]
    fn calls_and_returns() {
        // 0000: PI 0x0123
        let (mut cpu, mut bus) = load(&[0x28, 0x01, 0x23]);
        cpu.w = 0x0f;
        assert_eq!(cpu.step(&mut bus), 26);
        assert_eq!(
            (cpu.pc0, cpu.pc1, cpu.a, cpu.w),
            (0x0123, 0x0003, 0x01, 0x0f)
        );
        // 0123: POP
        bus.memory[0x123] = 0x1c;
        assert_eq!(cpu.step(&mut bus), 8);
        assert_eq!(cpu.pc0, 3);
        // JMP keeps the high byte in A, and leaves PC1.
        let (mut cpu, mut bus) = load(&[0x29, 0xbe, 0xef]);
        cpu.pc1 = 0x4444;
        assert_eq!(cpu.step(&mut bus), 22);
        assert_eq!((cpu.pc0, cpu.pc1, cpu.a), (0xbeef, 0x4444, 0xbe));
        // LR K,P; LR P,K; PK; LR P0,Q.
        let (mut cpu, mut bus) = load(&[0x08, 0x09, 0x0c]);
        cpu.pc1 = 0x5678;
        assert_eq!(cpu.step(&mut bus), 16);
        assert_eq!(cpu.k(), 0x5678);
        cpu.scratchpad[12] = 0x0a;
        cpu.scratchpad[13] = 0xbc;
        assert_eq!(cpu.step(&mut bus), 16);
        assert_eq!(cpu.pc1, 0x0abc);
        assert_eq!(cpu.step(&mut bus), 16);
        assert_eq!((cpu.pc0, cpu.pc1), (0x0abc, 0x0003));
        let (mut cpu, mut bus) = load(&[0x0d]);
        cpu.scratchpad[14] = 0x76;
        cpu.scratchpad[15] = 0x54;
        assert_eq!(cpu.step(&mut bus), 16);
        assert_eq!(cpu.pc0, 0x7654);
    }

    #[test]
    fn nested_calls() {
        // 0000: PI 0x0100; 0003: LIS 1 (back home)
        // 0100: LR K,P; PI 0x0200; LR P,K; POP
        // 0200: LI 0x42; POP
        let (mut cpu, mut bus) = load(&[0x28, 0x01, 0x00, 0x71]);
        bus.memory[0x100..0x106].copy_from_slice(&[0x08, 0x28, 0x02, 0x00, 0x09, 0x1c]);
        bus.memory[0x200..0x203].copy_from_slice(&[0x20, 0x42, 0x1c]);
        let mut trace = Vec::new();
        for _ in 0..8 {
            trace.push(cpu.pc0);
            cpu.step(&mut bus);
        }
        assert_eq!(
            trace,
            [
                0x0000, 0x0100, 0x0101, 0x0200, 0x0202, 0x0104, 0x0105, 0x0003
            ]
        );
        assert_eq!((cpu.a, cpu.pc0), (1, 4));
    }

    #[test]
    fn status_through_j() {
        // LR J,W; LR W,J
        let (mut cpu, mut bus) = load(&[0x1e, 0x1d]);
        cpu.w = ICB | CARRY | SIGN;
        cpu.step(&mut bus);
        assert_eq!(cpu.scratchpad[9], ICB | CARRY | SIGN);
        cpu.w = 0;
        cpu.scratchpad[9] = 0xff;
        assert_eq!(cpu.step(&mut bus), 8);
        assert_eq!(cpu.w, 0x1f);
    }

    #[test]
    fn every_branch_condition() {
        for w in 0..16u8 {
            for op in (0x80..=0x87).chain(0x90..=0x9f) {
                for (displacement, target) in [(0x10u8, 0x0211u16), (0xf0, 0x01f1), (0x00, 0x201)] {
                    let (mut cpu, mut bus) = load_at(0x200, &[op, displacement]);
                    cpu.w = w;
                    let taken = if op < 0x90 {
                        w & op & 7 != 0
                    } else {
                        w & op & 15 == 0
                    };
                    let cycles = cpu.step(&mut bus);
                    if taken {
                        assert_eq!((cpu.pc0, cycles), (target, 14), "{op:02x} with W {w:x}");
                    } else {
                        assert_eq!((cpu.pc0, cycles), (0x202, 12), "{op:02x} with W {w:x}");
                    }
                    assert_eq!(cpu.w, w);
                }
            }
        }
        // BT 0 never branches, BR (BF 0) always does.
        let (mut cpu, mut bus) = load(&[0x80, 0x10, 0x90, 0x10]);
        cpu.w = 0x0f;
        cpu.step(&mut bus);
        assert_eq!(cpu.pc0, 2);
        cpu.step(&mut bus);
        assert_eq!(cpu.pc0, 0x13);
        // BR7 on each ISAR.
        for isar in 0..64 {
            let (mut cpu, mut bus) = load_at(0x200, &[0x8f, 0x20]);
            cpu.isar = isar;
            let cycles = cpu.step(&mut bus);
            if isar & 7 == 7 {
                assert_eq!((cpu.pc0, cycles), (0x202, 8));
            } else {
                assert_eq!((cpu.pc0, cycles), (0x221, 10));
            }
        }
        // A backward branch wraps around address 0.
        let (mut cpu, mut bus) = load(&[0x90, 0xfe]);
        cpu.step(&mut bus);
        assert_eq!(cpu.pc0, 0xffff);
    }

    #[test]
    fn counted_loop() {
        // LIS 5; LR 0,A; loop: DS 0; BNZ loop
        let (mut cpu, mut bus) = load(&[0x75, 0x50, 0x30, 0x94, 0xfe]);
        let mut cycles = 0;
        while cpu.pc0 != 5 {
            cycles += cpu.step(&mut bus);
        }
        assert_eq!(cpu.scratchpad[0], 0);
        assert_eq!(cycles, 4 + 4 + 5 * 6 + 4 * 14 + 12);
        assert_eq!(cpu.cycles, u64::from(cycles));
    }

    #[test]
    fn io_ports() {
        // IN 0x40; OUT 0x41; INS 0; INS 1; INS 5; OUTS 0; OUTS 1; OUTS 7
        let program = [0x26, 0x40, 0x27, 0x41, 0xa0, 0xa1, 0xa5, 0xb0, 0xb1, 0xb7];
        let (mut cpu, mut bus) = load(&program);
        bus.inputs[0x40] = 0x80;
        bus.inputs[0] = 0x00;
        bus.inputs[1] = 0x11;
        bus.inputs[5] = 0x55;
        cpu.w = OVERFLOW | CARRY;
        assert_eq!(cpu.step(&mut bus), 16);
        assert_eq!((cpu.a, cpu.w), (0x80, 0));
        cpu.w = CARRY;
        assert_eq!(cpu.step(&mut bus), 16);
        assert_eq!(bus.outputs, [(0x41, 0x80)]);
        assert_eq!(cpu.w, CARRY); // OUT leaves the flags
        assert_eq!(cpu.step(&mut bus), 8);
        assert_eq!((cpu.a, cpu.w), (0x00, ZERO | SIGN));
        assert_eq!(cpu.step(&mut bus), 8);
        assert_eq!((cpu.a, cpu.w), (0x11, SIGN));
        assert_eq!(cpu.step(&mut bus), 16);
        assert_eq!(cpu.a, 0x55);
        assert_eq!(cpu.step(&mut bus), 8);
        assert_eq!(cpu.step(&mut bus), 8);
        assert_eq!(cpu.step(&mut bus), 16);
        assert_eq!(bus.outputs, [(0x41, 0x80), (0, 0x55), (1, 0x55), (7, 0x55)]);
        // Every short-form port reaches the bus (0x0C to 0x0F are the test bus's timer).
        for port in (0..2).chain(4..12) {
            let (mut cpu, mut bus) = load(&[0xa0 + port, 0xb0 + port]);
            bus.inputs[usize::from(port)] = 0x30 + port;
            run(&mut cpu, &mut bus, 2);
            assert_eq!(bus.outputs, [(port, 0x30 + port)]);
        }
    }

    #[test]
    fn interrupt_taken_after_the_instruction() {
        // EI; NOP; NOP
        let (mut cpu, mut bus) = load(&[0x1b, 0x2b, 0x2b]);
        bus.pending = Some(0x0abc);
        // EI is privileged: the NOP after it runs first.
        assert_eq!(cpu.step(&mut bus), 8);
        assert_eq!((cpu.pc0, cpu.w), (1, ICB));
        assert_eq!(bus.pending, Some(0x0abc));
        // After the NOP: PC1 = the next instruction, PC0 = the vector, ICB clear.
        assert_eq!(cpu.step(&mut bus), 4 + 24);
        assert_eq!((cpu.pc0, cpu.pc1, cpu.w), (0x0abc, 2, 0));
        assert_eq!(bus.pending, None);
        assert_eq!(cpu.cycles, 8 + 28);
    }

    #[test]
    fn interrupt_needs_the_icb() {
        // DI; NOP
        let (mut cpu, mut bus) = load(&[0x1a, 0x2b, 0x2b]);
        cpu.w = ICB;
        bus.pending = Some(0x0abc);
        assert_eq!(cpu.step(&mut bus), 8);
        run(&mut cpu, &mut bus, 2);
        assert_eq!((cpu.pc0, bus.pending), (3, Some(0x0abc)));
        // Other flags do not matter.
        cpu.w = ICB | CARRY;
        cpu.step(&mut bus);
        assert_eq!((cpu.pc0, cpu.pc1, cpu.w), (0x0abc, 4, CARRY));
    }

    #[test]
    fn privileged_instructions_defer_interrupts() {
        let privileged: &[&[u8]] = &[
            &[0x0c],             // PK
            &[0x1b],             // EI
            &[0x1c],             // POP
            &[0x1d],             // LR W,J (with J = ICB)
            &[0x27, 0x41],       // OUT
            &[0x28, 0x02, 0x00], // PI
            &[0x29, 0x02, 0x00], // JMP
            &[0xb4],             // OUTS 4
            &[0xb7],             // OUTS 7
            &[0xb8],             // OUTS 8
            &[0xbb],             // OUTS 11
            &[0xbf],             // OUTS 15
        ];
        for &program in privileged {
            let (mut cpu, mut bus) = load_at(0x100, program);
            cpu.w = ICB;
            cpu.scratchpad[J] = ICB;
            cpu.scratchpad[K..K + 2].copy_from_slice(&[0x02, 0x00]);
            cpu.pc1 = 0x200;
            bus.pending = Some(0x0abc);
            cpu.step(&mut bus);
            assert_eq!(bus.pending, Some(0x0abc), "{program:02x?}");
            assert_ne!(cpu.pc0, 0x0abc);
            // The next instruction runs, then the interrupt comes.
            let next = cpu.pc0;
            cpu.step(&mut bus);
            assert_eq!((cpu.pc0, cpu.pc1), (0x0abc, next + 1), "{program:02x?}");
        }
        let ordinary: &[&[u8]] = &[
            &[0x2b],             // NOP
            &[0xb0],             // OUTS 0
            &[0xb1],             // OUTS 1
            &[0x26, 0x40],       // IN
            &[0xa4],             // INS 4
            &[0x2c],             // XDC
            &[0x09],             // LR P,K
            &[0x2a, 0x12, 0x34], // DCI
            &[0x1e],             // LR J,W
            &[0x90, 0x10],       // BR
            &[0x16],             // LM
            &[0x30],             // DS 0
        ];
        for &program in ordinary {
            let (mut cpu, mut bus) = load_at(0x100, program);
            cpu.w = ICB;
            bus.pending = Some(0x0abc);
            cpu.step(&mut bus);
            assert_eq!(cpu.pc0, 0x0abc, "{program:02x?}");
        }
    }

    #[test]
    fn interrupt_cycles_follow_the_instruction() {
        // DS takes a long cycle; with an interrupt, 24 more.
        let (mut cpu, mut bus) = load(&[0x30]);
        cpu.w = ICB;
        bus.pending = Some(0x0800);
        assert_eq!(cpu.step(&mut bus), 6 + 24);
        // A taken branch.
        let (mut cpu, mut bus) = load(&[0x90, 0x10]);
        cpu.w = ICB;
        bus.pending = Some(0x0800);
        assert_eq!(cpu.step(&mut bus), 14 + 24);
        assert_eq!(cpu.pc1, 0x11);
    }

    #[test]
    fn interrupt_routine_returns() {
        // 0000: EI; 0001: LIS 1; 0002: LIS 2; 0003: LIS 3
        // 0800: LR J,W; LR 0,A (saves); LIS 0xf; LR W,J; EI; POP
        let (mut cpu, mut bus) = load(&[0x1b, 0x71, 0x72, 0x73]);
        bus.memory[0x800..0x806].copy_from_slice(&[0x1e, 0x50, 0x7f, 0x1d, 0x1b, 0x1c]);
        cpu.step(&mut bus);
        bus.pending = Some(0x0800);
        cpu.step(&mut bus); // LIS 1, then the interrupt
        assert_eq!((cpu.pc0, cpu.pc1, cpu.a), (0x800, 2, 1));
        run(&mut cpu, &mut bus, 5); // through EI
        assert_eq!((cpu.scratchpad[0], cpu.w & ICB), (1, ICB));
        // A request now waits for POP and for the instruction after it.
        bus.pending = Some(0x0800);
        cpu.step(&mut bus);
        assert_eq!((cpu.pc0, bus.pending), (2, Some(0x0800)));
        cpu.step(&mut bus);
        assert_eq!((cpu.a, cpu.pc0, cpu.pc1), (2, 0x800, 3));
        assert_eq!(bus.acknowledged, 2);
    }

    #[test]
    fn cycle_counts() {
        let cases: &[(&[u8], u32)] = &[
            (&[0x00], 4),        // LR A,KU
            (&[0x08], 16),       // LR K,P
            (&[0x0a], 4),        // LR A,IS
            (&[0x0c], 16),       // PK
            (&[0x0e], 16),       // LR Q,DC
            (&[0x11], 16),       // LR H,DC
            (&[0x12], 4),        // SR 1
            (&[0x16], 10),       // LM
            (&[0x17], 10),       // ST
            (&[0x18], 4),        // COM
            (&[0x19], 4),        // LNK
            (&[0x1a], 8),        // DI
            (&[0x1b], 8),        // EI
            (&[0x1c], 8),        // POP
            (&[0x1d], 8),        // LR W,J
            (&[0x1e], 4),        // LR J,W
            (&[0x1f], 4),        // INC
            (&[0x20, 0], 10),    // LI
            (&[0x25, 0], 10),    // CI
            (&[0x26, 0], 16),    // IN
            (&[0x27, 0], 16),    // OUT
            (&[0x28, 0, 0], 26), // PI
            (&[0x29, 0, 0], 22), // JMP
            (&[0x2a, 0, 0], 24), // DCI
            (&[0x2b], 4),        // NOP
            (&[0x2c], 8),        // XDC
            (&[0x3c], 6),        // DS S
            (&[0x4d], 4),        // LR A,I
            (&[0x5e], 4),        // LR D,A
            (&[0x63], 4),        // LISU
            (&[0x6b], 4),        // LISL
            (&[0x7a], 4),        // LIS
            (&[0x88], 10),       // AM
            (&[0x89], 10),       // AMD
            (&[0x8e], 10),       // ADC
            (&[0xa1], 8),        // INS 1
            (&[0xac], 16),       // INS 12
            (&[0xb1], 8),        // OUTS 1
            (&[0xbc], 16),       // OUTS 12
            (&[0xc5], 4),        // AS
            (&[0xd5], 8),        // ASD
            (&[0xe5], 4),        // XS
            (&[0xf5], 4),        // NS
            (&[0x81, 0], 12),    // BP, not taken (W clear)
        ];
        for &(program, cycles) in cases {
            let (mut cpu, mut bus) = load(program);
            assert_eq!(cpu.step(&mut bus), cycles, "{program:02x?}");
            assert_eq!(cpu.cycles, u64::from(cycles));
        }
    }

    #[test]
    fn undefined_opcodes() {
        for op in [
            0x2d, 0x2e, 0x2f, 0x3f, 0x4f, 0x5f, 0xa2, 0xa3, 0xb2, 0xb3, 0xcf, 0xdf, 0xef, 0xff,
        ] {
            let (mut cpu, mut bus) = load_at(0x40, &[op]);
            let before = cpu.clone();
            let cycles = cpu.step(&mut bus);
            assert_eq!(cycles, if op == 0x3f { 6 } else { 4 });
            assert_eq!(cpu.illegal, Some(0x40));
            assert_eq!(cpu.pc0, 0x41);
            assert_eq!(
                (cpu.a, cpu.w, cpu.scratchpad),
                (before.a, before.w, before.scratchpad)
            );
            assert!(bus.outputs.is_empty());
        }
    }

    // ---- The support chips' timer ----

    /// The 3853's shift register, one count.
    fn shift(value: u8) -> u8 {
        let bit = |n: u8| (value >> n) & 1;
        value << 1 | (bit(7) ^ bit(5) ^ bit(4) ^ bit(3) ^ 1)
    }

    #[test]
    fn polynomial_counter_table() {
        // Every value but 0xFF takes a different number of counts, from 0 to 254.
        let mut seen = [false; 255];
        for value in 0..0xffu8 {
            let counts = COUNTS[usize::from(value)];
            assert!(counts < 255);
            assert!(!seen[usize::from(counts)]);
            seen[usize::from(counts)] = true;
        }
        assert_eq!(COUNTS[0xfe], 254);
        assert_eq!(shift(0xff), 0xff);
        // Each count brings the register one count nearer.
        for value in 0..0xffu8 {
            let counts = COUNTS[usize::from(value)];
            if counts > 0 {
                assert_eq!(COUNTS[usize::from(shift(value))], counts - 1);
            } else {
                assert_eq!(shift(value), 0xfe);
            }
        }
    }

    #[test]
    fn smi_vector_registers() {
        let mut timer = Timer::new(Chip::F3853);
        assert_eq!((timer.read(0), timer.read(1)), (0, 0));
        timer.write(0x0c, 0x12);
        timer.write(0x0d, 0xb4);
        assert_eq!((timer.read(0x0c), timer.read(0x0d)), (0x12, 0xb4));
        // The control and timer ports are write-only.
        timer.write(2, 3);
        timer.write(3, 0x55);
        assert_eq!((timer.read(2), timer.read(3)), (0, 0));
        // A reset clears the vector.
        timer.reset();
        assert_eq!((timer.read(0), timer.read(1)), (0, 0));
    }

    #[test]
    fn smi_timer_interrupt() {
        let mut timer = Timer::new(Chip::F3853);
        timer.write(0, 0x12);
        timer.write(1, 0xb4);
        timer.write(2, 3); // timer interrupts
        timer.write(3, 0xfe); // 254 counts of 31 cycles
        timer.clock(31 * 254 - 1);
        assert!(!timer.requesting());
        assert_eq!(timer.acknowledge(), None);
        timer.clock(1);
        assert!(timer.requesting());
        // The timer's vector has bit 7 clear.
        assert_eq!(timer.acknowledge(), Some(0x1234));
        assert!(!timer.requesting());
        assert_eq!(timer.acknowledge(), None);
        // Then every 255 counts, whatever was loaded.
        timer.clock(31 * 255 - 1);
        assert!(!timer.requesting());
        timer.clock(1);
        assert!(timer.requesting());
        // Big steps catch up.
        timer.acknowledge();
        timer.clock(31 * 255 * 3);
        assert!(timer.requesting());
        // Loading drops a pending request.
        timer.write(3, 0xfe);
        assert!(!timer.requesting());
        // Other values: their place in the sequence.
        for value in [0x00, 0x01, 0x80, 0xfd] {
            timer.write(3, value);
            let cycles = 31 * u32::from(COUNTS[usize::from(value)]);
            if cycles > 0 {
                timer.clock(cycles - 1);
                assert!(!timer.requesting(), "{value:02x}");
            }
            timer.clock(1);
            assert!(timer.requesting(), "{value:02x}");
        }
    }

    #[test]
    fn smi_timer_stops_and_masks() {
        let mut timer = Timer::new(Chip::F3853);
        // 0xFF stops it.
        timer.write(2, 3);
        timer.write(3, 0xff);
        timer.clock(1_000_000);
        assert!(!timer.requesting());
        // Without timer interrupts enabled, time-outs are not latched.
        timer.write(2, 0);
        timer.write(3, 0xfe);
        timer.clock(31 * 254);
        timer.write(2, 3);
        assert!(!timer.requesting());
        timer.clock(31 * 255);
        assert!(timer.requesting());
        // 2 enables nothing.
        timer.write(3, 0xfe);
        timer.write(2, 2);
        timer.clock(31 * 254);
        assert!(!timer.requesting());
        // A request latched, then both sources disabled: it waits.
        timer.write(2, 3);
        timer.clock(31 * 255);
        timer.write(2, 0);
        assert!(!timer.requesting());
        assert_eq!(timer.acknowledge(), None);
        timer.write(2, 3);
        assert!(timer.acknowledge().is_some());
    }

    #[test]
    fn smi_external_interrupt() {
        let mut timer = Timer::new(Chip::F3853);
        timer.write(0, 0x0a);
        timer.write(1, 0x00);
        // Disabled: ignored.
        timer.set_external_interrupt(true);
        timer.set_external_interrupt(false);
        assert!(!timer.requesting());
        timer.write(2, 1);
        timer.set_external_interrupt(true);
        assert!(timer.requesting());
        // Its vector has bit 7 set.
        assert_eq!(timer.acknowledge(), Some(0x0a80));
        // Held active: no new request; released and active again: one.
        timer.set_external_interrupt(true);
        assert!(!timer.requesting());
        timer.set_external_interrupt(false);
        timer.set_external_interrupt(true);
        assert!(timer.requesting());
        // Timer time-outs are not latched while external interrupts are chosen.
        timer.acknowledge();
        timer.write(3, 0xfe);
        timer.clock(31 * 255 * 2);
        assert!(!timer.requesting());
    }

    #[test]
    fn psu_mask_vector_and_ports() {
        let mut timer = Timer::new(Chip::F3851 { vector: 0x0300 });
        // Ports 0 and 1 are the machine's I/O ports.
        timer.write(0, 0x12);
        timer.write(1, 0x34);
        assert_eq!((timer.read(0), timer.read(1)), (0, 0));
        timer.write(2, 3);
        timer.write(3, 0x00);
        timer.clock(31 * u32::from(COUNTS[0]));
        assert_eq!(timer.acknowledge(), Some(0x0300));
        timer.write(2, 1);
        timer.set_external_interrupt(true);
        assert_eq!(timer.acknowledge(), Some(0x0380));
    }

    #[test]
    fn f38t56_timer() {
        let mut timer = Timer::new(Chip::F38T56 { vector: 0x5020 });
        // Stopped at power-on.
        timer.write(7, 3);
        timer.clock(100_000);
        assert_eq!(timer.read(7), 3);
        // Start, prescaler 2 (bit 5), timer interrupts; modulo 10.
        timer.write(6, 0x08 | 0x20 | 0x02);
        timer.write(7, 10);
        timer.clock(2 * 3);
        assert_eq!(timer.read(7), 7);
        timer.clock(2 * 7 - 1);
        assert!(!timer.requesting());
        timer.clock(1);
        assert!(timer.requesting());
        assert_eq!(timer.read(7), 10); // reloaded
        assert_eq!(timer.acknowledge(), Some(0x5020));
        // Every 10 counts after.
        timer.clock(2 * 10 * 5);
        assert!(timer.requesting());
        assert_eq!(timer.read(7), 10);
        // Prescalers: 2, 5, 20 and their products.
        for (bits, prescaler) in [
            (0x20, 2),
            (0x40, 5),
            (0x80, 20),
            (0x60, 10),
            (0xa0, 40),
            (0xc0, 100),
            (0xe0, 200),
        ] {
            let mut timer = Timer::new(Chip::F38T56 { vector: 0 });
            timer.write(2, 0x08 | bits);
            timer.write(3, 100);
            timer.clock(prescaler * 30 - 1);
            assert_eq!(timer.read(3), 71, "{bits:02x}");
            timer.clock(1);
            assert_eq!(timer.read(3), 70, "{bits:02x}");
        }
        // Stopping freezes the count.
        let mut timer = Timer::new(Chip::F38T56 { vector: 0 });
        timer.write(2, 0x08 | 0x20);
        timer.write(3, 50);
        timer.clock(20);
        timer.write(2, 0x20);
        timer.clock(1000);
        assert_eq!(timer.read(3), 40);
        // Modulo 0: 256 counts.
        let mut timer = Timer::new(Chip::F38T56 { vector: 0 });
        timer.write(2, 0x08 | 0x20 | 0x02);
        timer.write(3, 0);
        timer.clock(2 * 255);
        assert!(!timer.requesting());
        timer.clock(2);
        assert!(timer.requesting());
    }

    #[test]
    fn f38t56_external_interrupt() {
        let mut timer = Timer::new(Chip::F38T56 { vector: 0x0020 });
        assert_eq!(timer.read(2), 0x80);
        timer.set_external_interrupt(true);
        assert_eq!(timer.read(2), 0x00);
        assert!(!timer.requesting());
        timer.set_external_interrupt(false);
        timer.write(2, 0x01);
        timer.set_external_interrupt(true);
        assert_eq!(timer.acknowledge(), Some(0x00a0));
    }

    #[test]
    fn f3856_timer() {
        let mut timer = Timer::new(Chip::F3856 { vector: 0x0100 });
        // Running at power-on (bit 4 clear), prescaler 32.
        timer.write(3, 5);
        timer.clock(32 * 2);
        assert_eq!(timer.read(3), 3);
        // Prescaler 2, timer interrupts; stops with bit 4.
        timer.write(2, 0x0c | 0x03);
        timer.write(3, 4);
        timer.clock(2 * 4);
        assert_eq!(timer.acknowledge(), Some(0x0100));
        assert_eq!(timer.read(3), 0); // no modulo: reloaded with 0
        timer.write(2, 0x10 | 0x0c | 0x03);
        timer.clock(10_000);
        assert!(!timer.requesting());
        // 2 enables both; the external vector wins.
        timer.write(2, 0x02);
        timer.set_external_interrupt(true);
        assert_eq!(timer.acknowledge(), Some(0x0180));
    }

    #[test]
    fn cpu_with_smi_timer_interrupts() {
        // 0000: LI 0; OUT 0C; LI 0x40; OUT 0D      vector 0x0040
        // 0008: LIS 0; LR 0,A                       r0 counts the interrupts
        // 000a: LI 0xfe; OUT 0F; LIS 3; OUT 0E      254 counts, timer interrupts
        // 0011: EI
        // 0012: NOP; BR 0x12
        // 0040: LR A,0; INC; LR 0,A; EI; POP
        let program = [
            0x20, 0x00, 0x27, 0x0c, 0x20, 0x40, 0x27, 0x0d, 0x70, 0x50, 0x20, 0xfe, 0x27, 0x0f,
            0x73, 0x27, 0x0e, 0x1b, 0x2b, 0x90, 0xfe,
        ];
        let (mut cpu, mut bus) = load(&program);
        bus.memory[0x40..0x45].copy_from_slice(&[0x40, 0x1f, 0x50, 0x1b, 0x1c]);
        let mut first = None;
        while cpu.cycles < 70 + 31 * (254 + 255 * 10) + 2000 {
            let cycles = cpu.step(&mut bus);
            bus.timer.clock(cycles);
            if first.is_none() && cpu.pc0 == 0x40 {
                first = Some(cpu.cycles);
            }
        }
        assert_eq!(cpu.scratchpad[0], 11);
        assert_eq!(bus.acknowledged, 11);
        // The first comes 254 counts after the timer was loaded (by the OUT at cycle 70),
        // within an instruction or two.
        let first = first.unwrap_or(0);
        assert!(
            (70 + 31 * 254..70 + 31 * 254 + 60).contains(&first),
            "{first}"
        );
        // The main loop goes on.
        assert!((0x12..0x15).contains(&cpu.pc0) || (0x40..0x45).contains(&cpu.pc0));
    }

    #[test]
    fn a_clock_beyond_the_countdown_range_is_exact() {
        // The countdown is 32-bit: a longer clock is split, the counts are the same as in steps.
        for chip in [Chip::F3853, Chip::F3856 { vector: 0 }] {
            let mut once = Timer::new(chip);
            once.write(2, 0x03);
            once.write(3, 0x37);
            let mut steps = once.clone();
            once.clock(u32::MAX);
            let mut left = u32::MAX;
            while left > 0 {
                let slice = left.min(999_983);
                steps.clock(slice);
                left -= slice;
            }
            assert_eq!(once, steps, "{chip:?}");
            assert!(once.requesting());
        }
    }
}
