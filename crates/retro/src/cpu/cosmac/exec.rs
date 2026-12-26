//! The instructions: the CDP1802's, and the CDP1806's behind the 0x68 prefix.

use super::{Bus, Counter, Cpu, MACHINE_CYCLE, Model, State};

impl Cpu {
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
    pub(super) fn instruction<B: Bus + ?Sized>(&mut self, bus: &mut B) -> u32 {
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
}
