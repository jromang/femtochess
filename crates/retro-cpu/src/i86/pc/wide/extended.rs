use super::{Byte, CARRY, CX, FS, GS, Halt, Mem, SS, Wide, Word, ZERO};

impl Wide {
    pub(super) fn extended(&mut self) -> Result<(), Halt> {
        let op = self.byte()?;
        if op == 0xa2 {
            // CPUID leaf zero identifies the vendor. Leaf one reports a Pentium with x87 and TSC.
            let result = if self.r[0] == 0 {
                [1, 0x6c65746e, 0x49656e69, 0x756e6547]
            } else {
                [0x520, 0, 0x11, 0]
            };
            self.r[..4].copy_from_slice(&result);
            return Ok(());
        }
        if op == 0x31 {
            self.r[super::AX] = self.cycles() as u32;
            self.r[super::DX] = (self.cycles() >> 32) as u32;
            return Ok(());
        }
        let d = self.p.data;
        if (0x80..=0x8f).contains(&op) {
            let off = self.fetch(d)?;
            if self.condition(op) {
                self.branch(off);
            }
            return Ok(());
        }
        if matches!(op, 0xa0 | 0xa1 | 0xa8 | 0xa9) {
            let seg = if op & 8 == 0 { FS } else { GS };
            if op & 1 == 0 {
                self.push(u32::from(self.seg[seg]), d)?;
            } else {
                self.seg[seg] = self.pop(d)? as u16;
            }
            return Ok(());
        }
        self.extended_operand(op)
    }
    fn extended_operand(&mut self, op: u8) -> Result<(), Halt> {
        let d = self.p.data;
        let m = self.decode()?;
        let bits = d.bytes() * 8;
        match op {
            0 if m.reg == 4 => {
                let selector = self.get(m.rm, Word)?;
                self.mark(ZERO, matches!(selector, 0x1b | 0x23 | 0x24 | 0x2c | 0x31));
            }
            0x01 if m.reg == 4 => self.put(m.rm, Word, self.cr0)?,
            0x01 if m.reg == 2 => {}
            0x20 if m.reg == 0 => self.put(m.rm, super::Long, self.cr0)?,
            0x22 if m.reg == 0 => self.cr0 = self.get(m.rm, super::Long)?,
            0x90..=0x9f => self.put(m.rm, Byte, u32::from(self.condition(op)))?,
            0xb2 | 0xb4 | 0xb5 => self.far_load(
                m,
                match op {
                    0xb2 => SS,
                    0xb4 => FS,
                    _ => GS,
                },
            )?,
            0xb6 | 0xb7 | 0xbe | 0xbf => {
                let s = if op & 1 == 0 { Byte } else { Word };
                let x = self.get(m.rm, s)?;
                self.set(m.reg, d, if op & 8 == 0 { x } else { s.signed(x) as u32 });
            }
            0xaf => {
                let v = self.product(d, self.reg(m.reg, d), self.get(m.rm, d)?, true);
                self.set(m.reg, d, v as u32);
            }
            0xbc | 0xbd => {
                let x = self.get(m.rm, d)?;
                self.mark(ZERO, x == 0);
                if x != 0 {
                    let index = if op == 0xbc {
                        x.trailing_zeros()
                    } else {
                        x.ilog2()
                    };
                    self.set(m.reg, d, index);
                }
            }
            0xa3 | 0xab | 0xb3 | 0xbb | 0xba => {
                let mut dst = m.rm;
                let (k, n) = if op == 0xba {
                    (m.reg & 3, u32::from(self.byte()?))
                } else {
                    let ix = d.signed(self.r[m.reg]);
                    if let Mem(a) = dst {
                        dst = Mem(
                            a.wrapping_add_signed(ix.div_euclid(bits as i32) * d.bytes() as i32)
                        );
                    }
                    (usize::from(op >> 3 & 3), ix as u32)
                };
                let v = self.get(dst, d)?;
                let bit = 1 << (n % bits);
                self.mark(CARRY, v & bit != 0);
                if k != 0 {
                    self.put(
                        dst,
                        d,
                        match k {
                            1 => v | bit,
                            2 => v & !bit,
                            _ => v ^ bit,
                        },
                    )?;
                }
            }
            0xa4 | 0xa5 | 0xac | 0xad => {
                let n = if op & 1 == 0 {
                    u32::from(self.byte()?)
                } else {
                    self.r[CX]
                } & 31;
                if n > 0 {
                    if n > bits {
                        return Err(Halt::Refused);
                    }
                    let dst = self.get(m.rm, d)?;
                    let src = self.reg(m.reg, d);
                    let x = if op & 8 == 0 {
                        self.mark(CARRY, (dst >> (bits - n)) & 1 != 0);
                        dst.wrapping_shl(n) | (src >> (bits - n))
                    } else {
                        self.mark(CARRY, (dst >> (n - 1)) & 1 != 0);
                        (dst >> n) | (src << (bits - n))
                    };
                    self.szp(d, x);
                    self.put(m.rm, d, x)?;
                }
            }
            _ => return Err(Halt::Refused),
        }
        Ok(())
    }
}
