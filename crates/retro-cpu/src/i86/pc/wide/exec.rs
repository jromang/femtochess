use super::{
    AX, BP, BX, Bus, Byte, CARRY, CS, CX, DI, DIRECTION, DS, DX, ES, Halt, INTERRUPT, Long, Mem,
    Operand, Reg, SI, SP, SS, Size, Wide, Word, ZERO,
};

impl Wide {
    fn timer_byte(&mut self) -> u8 {
        if let Some(high) = self.timer_high.take() {
            return high;
        }
        // Channel 0 counts down twice per clock in the BIOS square-wave mode.
        let phase = self.cycles() % super::TICK;
        let ticks = (phase * 65536 / super::TICK) as u16;
        let [low, high] = ticks.wrapping_mul(2).wrapping_neg().to_le_bytes();
        self.timer_high = Some(high);
        low
    }

    // Keep frequent unprefixed operations in the loop that records new
    // instruction boundaries. A wrapping or truncated pair needs the
    // normal decoder, including its precise fault position.
    #[cfg(feature = "i386-jit")]
    #[inline(always)]
    pub(super) fn warm_step(&mut self, code_base: u32) -> Result<(), Halt> {
        if self.width() != Word || self.ip >= u32::from(u16::MAX) {
            return self.step(code_base);
        }
        let Some(&[op, second]) = code_base
            .checked_add(self.ip)
            .and_then(|at| self.ram().get(at as usize..))
            .and_then(|bytes| bytes.first_chunk())
        else {
            return self.step(code_base);
        };
        if (op <= 0x3b && op & 4 == 0) || matches!(op, 0x80..=0x83 | 0x88..=0x8b | 0xc0 | 0xc1) {
            return self.warm_operand(code_base, op, second);
        }
        match op {
            0x50..=0x5f => {
                self.ip += 1;
                self.stack_register(op, Word)
            }
            0x70..=0x7f | 0xeb => {
                self.ip = (self.ip + 2) & Word.mask();
                if op == 0xeb || self.condition(op) {
                    self.branch(second as i8 as u32);
                }
                Ok(())
            }
            _ => self.step(code_base),
        }
    }

    #[cfg(feature = "i386-jit")]
    #[inline(always)]
    fn warm_operand(&mut self, code_base: u32, op: u8, fields: u8) -> Result<(), Halt> {
        self.start = self.ip;
        self.ip = (self.ip + 2) & Word.mask();
        self.p = super::Prefix::new(code_base, Word);
        let m = self.operands::<true>(fields)?;
        let size = if op & 1 == 0 { Byte } else { Word };
        match op {
            0x88..=0x8b => self.mov(op, size, m),
            0x80..=0x83 => self.group_immediate(op, size, m),
            0xc0 | 0xc1 => {
                let count = u32::from(self.byte()?);
                self.shift_operand(m, size, count)
            }
            _ => self.arithmetic_operand(op, size, m),
        }
    }

    #[inline(always)]
    fn stack_register(&mut self, op: u8, size: Size) -> Result<(), Halt> {
        let i = usize::from(op & 7);
        if op & 8 == 0 {
            self.push(self.reg(i, size), size)
        } else {
            let value = self.pop(size)?;
            self.set(i, size, value);
            Ok(())
        }
    }

    #[inline(always)]
    fn mov(&mut self, op: u8, size: Size, m: super::ModRm) -> Result<(), Halt> {
        if op & 2 == 0 {
            self.put(m.rm, size, self.reg(m.reg, size))
        } else {
            self.set(m.reg, size, self.get(m.rm, size)?);
            Ok(())
        }
    }

    pub(super) fn step(&mut self, code_base: u32) -> Result<(), Halt> {
        let op = self.prefixes(code_base)?;
        self.instruction(op)
    }

    // TF is sampled before the instruction. A POPF or IRET setting it
    // first traps after the following instruction, even across run calls.
    pub(super) fn single_step(&mut self) -> Result<(), Halt> {
        let op = self.prefixes(self.linear(CS, 0))?;
        // Stack segment loads defer the trap past the stack pointer update.
        // Software interrupts enter their handler with TF cleared.
        let inhibit = match op {
            0x17 | 0xcc | 0xcd => true,
            0x8e => self.read(self.code(), Byte)? >> 3 & 7 == SS as u32,
            0x0f => self.read(self.code(), Byte)? == 0xb2,
            _ => false,
        };
        self.instruction(op)?;
        if !inhibit {
            self.interrupt(1)?;
        }
        Ok(())
    }

    fn instruction(&mut self, op: u8) -> Result<(), Halt> {
        let d = self.p.data;
        let s = if op & 1 == 0 { Byte } else { d };
        let i = usize::from(op & 7);
        match op {
            0x00..=0x3d if i < 6 => self.arithmetic(op, s)?,
            0x06 | 0x0e | 0x16 | 0x1e => self.push(u32::from(self.seg[usize::from(op >> 3)]), d)?,
            0x07 | 0x17 | 0x1f => self.seg[usize::from(op >> 3)] = self.pop(d)? as u16,
            0x0f => self.extended()?,
            0x27 | 0x2f => {
                let (x, af, cf) = super::super::super::alu::adjusted(
                    self.r[AX] as u8,
                    self.flag(super::AUX),
                    self.flag(CARRY),
                    op == 0x27,
                );
                self.set(AX, Byte, u32::from(x));
                self.mark(CARRY, cf);
                self.mark(super::AUX, af);
                self.szp(Byte, u32::from(x));
            }
            0x40..=0x4f => {
                let v = self.inc(d, self.reg(i, d), op & 8 != 0);
                self.set(i, d, v);
            }
            0x50..=0x5f => self.stack_register(op, d)?,
            0x60 => {
                let sp = self.reg(SP, d);
                for j in 0..8 {
                    self.push(if j == SP { sp } else { self.reg(j, d) }, d)?;
                }
            }
            0x61 => {
                for j in (0..8).rev() {
                    let v = self.pop(d)?;
                    if j != SP {
                        self.set(j, d, v);
                    }
                }
            }
            0x68 | 0x6a => {
                let x = self.immediate(op & 2 != 0)?;
                self.push(x, d)?;
            }
            0x69 | 0x6b => {
                let m = self.decode()?;
                let a = self.get(m.rm, d)?;
                let b = self.immediate(op & 2 != 0)?;
                let x = self.product(d, a, b, true);
                self.set(m.reg, d, x as u32);
            }
            0x70..=0x7f => {
                let disp = self.byte()?;
                if self.condition(op) {
                    self.branch(disp as i8 as u32);
                }
            }
            0x80..=0x83 => {
                let m = self.decode()?;
                self.group_immediate(op, s, m)?;
            }
            0x84..=0x8f | 0xc4..=0xc7 => self.transfer(op, s)?,
            0x90..=0x97 => {
                let a = self.reg(AX, d);
                self.set(AX, d, self.reg(i, d));
                self.set(i, d, a);
            }
            _ => return self.data_instruction(op, s, i),
        }
        Ok(())
    }
    fn data_instruction(&mut self, op: u8, s: Size, i: usize) -> Result<(), Halt> {
        let d = self.p.data;
        match op {
            0x98 => self.set(
                AX,
                d,
                if d == Long {
                    self.r[AX] as i16 as u32
                } else {
                    self.r[AX] as i8 as u32
                },
            ),
            0x99 => self.set(
                DX,
                d,
                if self.r[AX] & d.sign() != 0 {
                    d.mask()
                } else {
                    0
                },
            ),
            0x9b => {}
            0x9c => self.push(u32::from(self.flags), d)?,
            0x9d => self.flags = self.pop(d)? as u16 & 0x7fd5 | 2,
            0x9e => self.flags = (self.flags & 0xff00) | ((self.r[AX] >> 8) as u16 & 0xd5) | 2,
            0x9f => self.set(4, Byte, u32::from(self.flags)),
            0xa0..=0xa3 => {
                let off = self.fetch(self.p.address)?;
                let a = self.linear(self.p.segment.unwrap_or(DS), off);
                if op & 2 == 0 {
                    self.set(AX, s, self.read(a, s)?);
                } else {
                    self.write(a, s, self.reg(AX, s))?;
                }
            }
            0xa8 | 0xa9 => {
                let v = self.fetch(s)?;
                self.alu(4, s, self.reg(AX, s), v);
            }
            0x6e | 0xa4..=0xaf => self.string(op, s)?,
            0xb0..=0xbf => {
                let b = if op & 8 == 0 { Byte } else { d };
                let x = self.fetch(b)?;
                self.set(i, b, x);
            }
            0xc0 | 0xc1 | 0xd0..=0xd3 => {
                let m = self.decode()?;
                let count = if op < 0xd0 {
                    u32::from(self.byte()?)
                } else if op & 2 == 0 {
                    1
                } else {
                    self.r[CX]
                };
                self.shift_operand(m, s, count)?;
            }
            _ => return self.misc_instruction(op, s),
        }
        Ok(())
    }
    fn misc_instruction(&mut self, op: u8, s: Size) -> Result<(), Halt> {
        let d = self.p.data;
        match op {
            0xc8 => {
                let n = self.fetch(Word)?;
                let depth = self.byte()? & 31;
                if depth != 0 && d != self.width() {
                    return Err(Halt::Refused);
                }
                self.push(self.reg(BP, d), d)?;
                let frame = self.r[SP];
                if depth != 0 {
                    // Copy the enclosing frames in push order. The source
                    // can overlap the new frame when BP points at SP.
                    let mut parent = self.reg(BP, d);
                    for _ in 1..depth {
                        parent = parent.wrapping_sub(d.bytes()) & d.mask();
                        let pointer = self.read(self.linear(SS, parent), d)?;
                        self.push(pointer, d)?;
                    }
                    self.push(frame, d)?;
                }
                self.set(BP, d, frame);
                self.set(SP, self.width(), self.r[SP].wrapping_sub(n));
            }
            0xc9 => {
                self.set(SP, self.width(), self.r[BP]);
                let v = self.pop(d)?;
                self.set(BP, d, v);
            }
            0xd4 => {
                let radix = u32::from(self.byte()?);
                let a = self.reg(AX, Byte);
                let high = a.checked_div(radix).ok_or(Halt::Crashed)?;
                let low = a % radix;
                self.set(AX, Word, high << 8 | low);
                self.szp(Byte, low);
            }
            0xd8..=0xdf => self.float(op)?,
            0xd7 => {
                let off = self.r[BX].wrapping_add(self.reg(AX, Byte)) & self.p.address.mask();
                self.set(
                    AX,
                    Byte,
                    self.read(self.linear(self.p.segment.unwrap_or(DS), off), Byte)?,
                );
            }
            0xe4..=0xe7 | 0xec..=0xef => {
                let port = if op & 8 == 0 {
                    u16::from(self.byte()?)
                } else {
                    self.r[DX] as u16
                };
                if op & 2 == 0 {
                    let x = if port == 0x40 {
                        self.timer_byte()
                    } else {
                        self.pc.mem.input(port)
                    };
                    self.set(AX, s, u32::from(x));
                } else {
                    self.pc.mem.output(port, self.r[AX] as u8);
                }
            }
            0xf4 if self.flag(INTERRUPT) && !matches!(self.mode, super::Mode::Flat(_)) => {
                self.activity = super::Activity::WaitingForInterrupt;
            }
            0xf5 => self.flags ^= CARRY,
            0xf6 | 0xf7 => self.unary(s)?,
            0xf8..=0xfd => self.mark(
                match op & 6 {
                    0 => CARRY,
                    2 => INTERRUPT,
                    _ => DIRECTION,
                },
                op & 1 != 0,
            ),
            _ => self.control(op, s)?,
        }
        Ok(())
    }
    fn binary(&mut self, k: usize, s: Size, to: Operand, b: u32) -> Result<(), Halt> {
        let x = self.alu(k, s, self.get(to, s)?, b);
        if k != 7 {
            self.put(to, s, x)?;
        }
        Ok(())
    }
    pub(super) fn immediate(&mut self, short: bool) -> Result<u32, Halt> {
        if short {
            Ok(self.byte()? as i8 as u32 & self.p.data.mask())
        } else {
            self.fetch(self.p.data)
        }
    }
    fn shift_operand(&mut self, m: super::ModRm, s: Size, count: u32) -> Result<(), Halt> {
        let x = self.shift(m.reg, s, self.get(m.rm, s)?, count);
        self.put(m.rm, s, x)
    }
    fn group_immediate(&mut self, op: u8, s: Size, m: super::ModRm) -> Result<(), Halt> {
        let b = if op == 0x83 {
            self.immediate(true)?
        } else {
            self.fetch(s)?
        };
        self.binary(m.reg, s, m.rm, b)
    }
    fn arithmetic(&mut self, op: u8, s: Size) -> Result<(), Halt> {
        if op & 4 != 0 {
            let b = self.fetch(s)?;
            self.binary(usize::from(op >> 3), s, Reg(AX), b)
        } else {
            let m = self.decode()?;
            self.arithmetic_operand(op, s, m)
        }
    }
    fn arithmetic_operand(&mut self, op: u8, s: Size, m: super::ModRm) -> Result<(), Halt> {
        let (to, from) = if op & 2 == 0 {
            (m.rm, Reg(m.reg))
        } else {
            (Reg(m.reg), m.rm)
        };
        self.binary(usize::from(op >> 3), s, to, self.get(from, s)?)
    }
    fn transfer(&mut self, op: u8, s: Size) -> Result<(), Halt> {
        if op == 0x8d {
            let m = self.byte()?;
            if m >= 192 {
                return Err(Halt::Crashed);
            }
            let off = self.effective(m, true)?;
            self.set(usize::from(m >> 3 & 7), s, off);
            return Ok(());
        }
        let m = self.decode()?;
        match op {
            0x84 | 0x85 => {
                self.alu(4, s, self.get(m.rm, s)?, self.reg(m.reg, s));
            }
            0x86 | 0x87 => {
                let a = self.get(m.rm, s)?;
                self.put(m.rm, s, self.reg(m.reg, s))?;
                self.set(m.reg, s, a);
            }
            0x88..=0x8b => self.mov(op, s, m)?,
            0x8c if m.reg < 6 => self.put(m.rm, Word, u32::from(self.seg[m.reg]))?,
            0x8e if m.reg < 6 => self.seg[m.reg] = self.get(m.rm, Word)? as u16,
            0x8f => {
                let x = self.pop(s)?;
                self.put(m.rm, s, x)?;
            }
            0xc4 | 0xc5 => self.far_load(m, if op == 0xc4 { ES } else { DS })?,
            0xc6 | 0xc7 => {
                let x = self.fetch(s)?;
                self.put(m.rm, s, x)?;
            }
            _ => return Err(Halt::Crashed),
        }
        Ok(())
    }
    pub(super) fn far_load(&mut self, m: super::ModRm, seg: usize) -> Result<(), Halt> {
        let Mem(a) = m.rm else {
            return Err(Halt::Crashed);
        };
        let d = self.p.data;
        self.set(m.reg, d, self.read(a, d)?);
        self.seg[seg] = self.read(a.wrapping_add(d.bytes()), Word)? as u16;
        Ok(())
    }
    fn unary(&mut self, s: Size) -> Result<(), Halt> {
        let m = self.decode()?;
        let x = self.get(m.rm, s)?;
        match m.reg {
            0 | 1 => {
                let v = self.fetch(s)?;
                self.alu(4, s, x, v);
            }
            2 => self.put(m.rm, s, !x)?,
            3 => {
                let v = self.alu(5, s, 0, x);
                self.put(m.rm, s, v)?;
            }
            4 | 5 => self.multiply(s, x, m.reg == 5),
            _ => self.divide(s, x, m.reg == 7)?,
        }
        Ok(())
    }
    fn control(&mut self, op: u8, s: Size) -> Result<(), Halt> {
        let d = self.p.data;
        match op {
            0x9a | 0xea => {
                let target = self.fetch(d)?;
                let seg = self.fetch(Word)?;
                if op == 0x9a {
                    self.push(u32::from(self.seg[CS]), d)?;
                    self.push(self.ip, d)?;
                }
                self.ip = target;
                self.seg[CS] = seg as u16;
            }
            0xc2 | 0xc3 | 0xca | 0xcb | 0xcf => {
                let n = if op & 1 == 0 { self.fetch(Word)? } else { 0 };
                self.ip = self.pop(d)?;
                if op & 8 != 0 {
                    self.seg[CS] = self.pop(d)? as u16;
                }
                if op == 0xcf {
                    self.flags = self.pop(d)? as u16 | 2;
                    // The synthetic BIOS epilogue belongs to the guest IRET.
                    // Charging another instruction here shifts timed searches.
                    if self.seg[CS] == super::BIOS
                        && self.ip == super::real::TIMER_RETURN
                        && self.width() == Word
                    {
                        self.service()?;
                    }
                }
                self.set(SP, self.width(), self.r[SP].wrapping_add(n));
            }
            0xcc => self.interrupt(3)?,
            0xcd => {
                let v = self.byte()?;
                self.interrupt(v)?;
            }
            0xe0..=0xe3 => {
                let off = self.byte()? as i8 as u32;
                let a = self.p.address;
                if op != 0xe3 {
                    self.set(CX, a, self.r[CX].wrapping_sub(1));
                }
                if (self.reg(CX, a) == 0) == (op == 0xe3)
                    && (op >= 0xe2 || self.flag(ZERO) == (op == 0xe1))
                {
                    self.branch(off);
                }
            }
            0xe8 | 0xe9 | 0xeb => {
                let off = if op == 0xeb {
                    self.byte()? as i8 as u32
                } else {
                    self.fetch(d)?
                };
                if op == 0xe8 {
                    self.push(self.ip, d)?;
                }
                self.branch(off);
            }
            0xfe | 0xff => {
                let m = self.decode()?;
                let x = self.get(m.rm, s)?;
                match m.reg {
                    0 | 1 => {
                        let v = self.inc(s, x, m.reg == 1);
                        self.put(m.rm, s, v)?;
                    }
                    2..=5 => {
                        let far = m.reg & 1 != 0;
                        if far {
                            let Mem(a) = m.rm else {
                                return Err(Halt::Crashed);
                            };
                            if m.reg == 3 {
                                self.push(u32::from(self.seg[CS]), s)?;
                            }
                            self.seg[CS] = self.read(a.wrapping_add(s.bytes()), Word)? as u16;
                        }
                        if m.reg <= 3 {
                            self.push(self.ip, s)?;
                        }
                        self.ip = x;
                        if far && m.reg == 5 && self.virtua_irq_chain() {
                            return self.control(0xcf, s);
                        }
                    }
                    6 => self.push(x, s)?,
                    _ => return Err(Halt::Crashed),
                }
            }
            _ => return Err(Halt::Refused),
        }
        Ok(())
    }
    fn string(&mut self, op: u8, s: Size) -> Result<(), Halt> {
        let a = self.p.address;
        if self.p.repeat.is_some() && self.reg(CX, a) == 0 {
            return Ok(());
        }
        let src = self.linear(self.p.segment.unwrap_or(DS), self.reg(SI, a));
        let dst = self.linear(ES, self.reg(DI, a));
        let delta = if self.flag(DIRECTION) {
            s.bytes().wrapping_neg()
        } else {
            s.bytes()
        };
        match op & 0xfe {
            0x6e => {
                let byte = self.read(src, Byte)? as u8;
                self.pc.mem.output(self.r[DX] as u16, byte);
            }
            0xa4 => self.write(dst, s, self.read(src, s)?)?,
            0xa6 => {
                self.alu(7, s, self.read(src, s)?, self.read(dst, s)?);
            }
            0xaa => self.write(dst, s, self.reg(AX, s))?,
            0xac => self.set(AX, s, self.read(src, s)?),
            _ => {
                self.alu(7, s, self.reg(AX, s), self.read(dst, s)?);
            }
        }
        if matches!(op, 0x6e | 0xa4..=0xa7 | 0xac | 0xad) {
            self.set(SI, a, self.r[SI].wrapping_add(delta));
        }
        if !matches!(op, 0x6e | 0xac | 0xad) {
            self.set(DI, a, self.r[DI].wrapping_add(delta));
        }
        if let Some(rep) = self.p.repeat {
            self.set(CX, a, self.r[CX].wrapping_sub(1));
            if self.reg(CX, a) != 0
                && (!matches!(op, 0xa6 | 0xa7 | 0xae | 0xaf) || self.flag(ZERO) == (rep == 0xf3))
            {
                self.ip = self.start;
            }
        }
        Ok(())
    }
}
