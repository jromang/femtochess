//! The H8S/2000's instructions.

use super::{Board, Byte, Cpu, INTERNAL, Long, MASK, Word};
use crate::cpu::{Halt, h8_flags};

impl Cpu {
    fn bitop(&mut self, op: u8, h: u8, x: u8) -> Result<u8, Halt> {
        if matches!(op, 0x70..=0x73) && h >= 8 || !matches!(op, 0x60..=0x63 | 0x67 | 0x70..=0x77) {
            return Err(Halt::Crashed);
        }
        let index = if op <= 0x63 {
            self.reg(Byte, h) as u8
        } else {
            h
        };
        Ok(h8_flags::bit(&mut self.ccr, op, h, index, x))
    }

    fn memory_bit(&mut self, b: &mut impl Board, a: u32, store: bool) -> Result<u32, Halt> {
        let [op, n] = self.fetch(b).to_be_bytes();
        let modifying = matches!(op, 0x60..=0x62 | 0x67 | 0x70..=0x72);
        if n & 15 != 0 || store != modifying {
            return Err(Halt::Crashed);
        }
        let x = self.read(b, a, Byte) as u8;
        let y = self.bitop(op, n >> 4, x)?;
        if store {
            self.write(b, a, Byte, y.into());
        }
        Ok(3 + u32::from(store))
    }

    // The byte/word, longword and control-register forms share the same
    // addressing modes. Displacements are signed before the bus wraps.
    fn transfer(
        &mut self,
        b: &mut impl Board,
        mut op: u8,
        mut n: u8,
        prefix: Option<u8>,
    ) -> Result<u32, Halt> {
        let mut clocks = 2 + u32::from(prefix.is_some());
        let base = (n >> 4 & 7) as usize;
        let mut address = self.er[base];
        let mut displacement = false;
        if op == 0x78 {
            if n & 15 != 0 || (prefix.is_none() && n & 128 != 0) {
                return Err(Halt::Crashed);
            }
            [op, n] = self.fetch(b).to_be_bytes();
            if !matches!(op, 0x6a | 0x6b) || n & 0x70 != 0x20 {
                return Err(Halt::Crashed);
            }
            displacement = true;
            clocks += 1;
        }
        let w = if prefix == Some(0) {
            clocks += 1;
            Long
        } else if op & 1 != 0 {
            Word
        } else {
            Byte
        };
        let store = n & 128 != 0;
        let control = prefix.filter(|&p| p != 0);
        if prefix.is_some() && (op & 1 == 0 || n & 8 != 0 || (control.is_some() && n & 7 != 0)) {
            return Err(Halt::Crashed);
        }
        let source = match control {
            Some(0x40) => u32::from(self.ccr) * 257,
            Some(_) => u32::from(self.exr) * 257,
            None => self.reg(w, n),
        };
        match op {
            0x68 | 0x69 => (),
            0x6a | 0x6b => {
                // MOVFPE/MOVTPE use the same byte transfer on these boards.
                // Peripheral E-clock wait states are not emulated.
                if (n & 0x40 != 0 && (op != 0x6a || n & 0x30 != 0))
                    || (n & 0x10 != 0 && (op != 0x6a || n & 0x87 != 0))
                {
                    return Err(Halt::Crashed);
                }
                let wide = n & 32 != 0;
                let v = self.immediate(b, wide);
                let len = if wide { 2 } else { 1 };
                let offset = if wide { v } else { Word.signed(v) as u32 };
                address = if displacement {
                    address.wrapping_add(offset)
                } else {
                    offset
                };
                if op == 0x6a && n & 0x10 != 0 {
                    return Ok(len + self.memory_bit(b, address, n & 8 != 0)?);
                }
                clocks += len;
            }
            0x6c | 0x6d => {
                let size = w.bits() / 8;
                if store {
                    address = address.wrapping_sub(size);
                    self.er[base] = address;
                } else {
                    self.er[base] = address.wrapping_add(size);
                }
                clocks += 1;
            }
            0x6e | 0x6f => {
                address = address.wrapping_add_signed(i32::from(self.fetch(b) as i16));
                clocks += 1;
            }
            _ => return Err(Halt::Crashed),
        }
        let v = if store {
            self.write(b, address, w, source);
            source
        } else {
            self.read(b, address, w)
        };
        if let Some(p) = control {
            if !store {
                self.status(p == 0x41, 7, (v >> 8) as u8);
            }
        } else {
            if !store {
                self.put(w, n, v);
            }
            self.nz(w, v);
            // MOV.B @aa:16,Rn followed by a taken branch back polls RAM.
            // Retire only whole iterations before the next event. Checking
            // here ensures that the load really executed, including flags.
            if op == 0x6a
                && n < 16
                && (INTERNAL..INTERNAL + 8192).contains(&(address & MASK))
                && self.devices.ram_enabled()
                && self.pc >= 4
                && let Some(&branch) = self.rom.get((self.pc >> 1) as usize)
                && branch & 0xf0ff == 0x40fa
                && h8_flags::condition(self.ccr, (branch >> 8) as u8)
            {
                clocks += self.next.saturating_sub(self.elapsed + clocks) / 5 * 5;
            }
        }
        Ok(clocks)
    }

    fn prefix(&mut self, b: &mut impl Board, p: u8) -> Result<u32, Halt> {
        if p == 0x80 {
            self.sleeping = true;
            self.next = self.elapsed;
            return Ok(2);
        }
        let [op, n] = self.fetch(b).to_be_bytes();
        match (p, op) {
            (0x41, 4..=7) => self.status(true, op, n),
            (0 | 0x40 | 0x41, 0x69 | 0x6b | 0x6d | 0x6f | 0x78) => {
                return self.transfer(b, op, n, Some(p));
            }
            (0x10 | 0x20 | 0x30, 0x6d) => {
                let count = 1 + (p >> 4);
                let r = n & 7;
                if n & 0xf8 == 0xf0 && r % count.next_power_of_two() == 0 {
                    for i in r..r + count {
                        self.er[7] = self.er[7].wrapping_sub(4);
                        self.write(b, self.er[7], Long, self.reg(Long, i));
                    }
                } else if n & 0xf8 == 0x70 && r % count.next_power_of_two() == count - 1 {
                    for i in 0..count {
                        let v = self.pop(b);
                        self.put(Long, r - i, v);
                        if r - i == 7 {
                            self.er[7] = v.wrapping_add(4);
                        }
                    }
                } else {
                    return Err(Halt::Crashed);
                }
                return Ok(3 + u32::from(count) * 2);
            }
            (0xc0, 0x50 | 0x52) | (0xd0, 0x51 | 0x53) if op < 0x52 || n & 8 == 0 => {
                return Ok(1 + self.multiply(op, n, true));
            }
            (0xf0, 0x64..=0x66) if n & 0x88 == 0 => {
                self.logical(Long, n, self.reg(Long, n >> 4), op & 7);
            }
            (0xe0, 0x7b) if n & 0xaf == 12 => {
                let a = self.reg(Long, n >> 4);
                let v = self.read(b, a, Byte);
                self.nz(Byte, v);
                self.write(b, a, Byte, v | 128);
                return Ok(4);
            }
            _ => return Err(Halt::Crashed),
        }
        Ok(2)
    }

    fn jump(&mut self, b: &mut impl Board, op: u8, n: u8) -> Result<u32, Halt> {
        let mut clocks = 2;
        let dest = match op {
            0x54 | 0x56 if n == 0x70 => {
                let rte = op == 0x56;
                clocks = 5;
                if rte && self.devices.extended() {
                    self.exr = (self.read(b, self.er[7], Word) >> 8) as u8 | 0x78;
                    self.er[7] = self.er[7].wrapping_add(2);
                    clocks += 1;
                }
                let v = self.pop(b);
                if rte {
                    self.ccr = (v >> 24) as u8;
                    self.next = self.elapsed;
                }
                v
            }
            0x55 => self.pc.wrapping_add_signed(i32::from(n as i8)),
            0x57 if n & 0xcf == 0 => {
                self.exception(b, 8 + (n >> 4));
                return Ok(8);
            }
            0x58 | 0x5c if n & 15 == 0 && (op == 0x58 || n == 0) => {
                let disp = self.fetch(b) as i16;
                if op == 0x58 && !h8_flags::condition(self.ccr, n >> 4) {
                    return Ok(3);
                }
                clocks = 3;
                self.pc.wrapping_add_signed(disp.into())
            }
            0x59 | 0x5d if n & 0x8f == 0 => self.reg(Long, n >> 4),
            0x5a | 0x5e => {
                clocks = 3;
                u32::from(n) << 16 | u32::from(self.fetch(b))
            }
            0x5b | 0x5f => {
                clocks = 5;
                self.read(b, n.into(), Long)
            }
            _ => return Err(Halt::Crashed),
        };
        if op == 0x55 || op >= 0x5c {
            self.push(b, self.pc);
            clocks += 2;
        }
        self.pc = dest & MASK;
        Ok(clocks)
    }

    #[inline(always)]
    #[expect(clippy::too_many_lines, reason = "one arm for each group of opcodes")]
    pub(super) fn step(&mut self, b: &mut impl Board) -> Result<u32, Halt> {
        let [op, n] = self.fetch(b).to_be_bytes();
        let h = n >> 4;
        let w = if op & 1 == 0 { Byte } else { Word };
        let sub = op & 16 != 0;
        match op {
            0 if n == 0 => (),
            1 => return self.prefix(b, n),
            2 if h <= 1 => self.put(Byte, n, if h == 1 { self.exr } else { self.ccr }.into()),
            3 if h <= 1 => self.status(h == 1, 7, self.reg(Byte, n) as u8),
            4..=7 => self.status(false, op, n),
            8 | 9 | 0x18 | 0x19 | 0x1c | 0x1d => {
                self.arithmetic(w, n, self.reg(w, h), sub, false, op < 0x1c);
            }
            0x0a | 0x1a if h == 0 => self.inc(Byte, n, 1, sub),
            0x0a | 0x1a | 0x1f if h >= 8 && n & 8 == 0 => {
                self.arithmetic(Long, n, self.reg(Long, h), sub, false, op != 0x1f);
            }
            0x0b | 0x1b => match h {
                0 | 8 | 9 if n & 8 == 0 => {
                    let step = match h {
                        0 => 1,
                        8 => 2,
                        _ => 4,
                    };
                    let r = &mut self.er[(n & 7) as usize];
                    *r = r.wrapping_add_signed(if sub { -step } else { step });
                }
                5 | 7 | 13 | 15 if h & 2 == 0 || n & 8 == 0 => self.inc(
                    if h & 2 == 0 { Word } else { Long },
                    n,
                    1 + u32::from(h >> 3),
                    sub,
                ),
                _ => return Err(Halt::Crashed),
            },
            0x0c | 0x0d => self.logical(w, n, self.reg(w, h), 0),
            0x0e | 0x1e => self.arithmetic(Byte, n, self.reg(Byte, h), sub, true, true),
            0x0f if h >= 8 && n & 8 == 0 => self.logical(Long, n, self.reg(Long, h), 0),
            0x0f | 0x1f if h == 0 => self.decimal(n, sub),
            0x10..=0x13 | 0x17 => self.unary(op, n)?,
            0x14..=0x16 | 0x64..=0x66 => {
                let w = if op < 0x20 { Byte } else { Word };
                self.logical(w, n, self.reg(w, h), op & 7);
            }
            0x20..=0x3f => {
                let a = 0xffff00 | u32::from(n);
                let v = if op < 0x30 {
                    let v = self.read(b, a, Byte);
                    self.put(Byte, op, v);
                    v
                } else {
                    let v = self.reg(Byte, op);
                    self.write(b, a, Byte, v);
                    v
                };
                self.nz(Byte, v);
                return Ok(2);
            }
            0x40..=0x4f => {
                if h8_flags::condition(self.ccr, op) {
                    self.pc = self.pc.wrapping_add_signed(i32::from(n as i8)) & MASK;
                }
                return Ok(2);
            }
            0x50..=0x53 if op < 0x52 || n & 8 == 0 => return Ok(self.multiply(op, n, false)),
            0x54..=0x5f => return self.jump(b, op, n),
            0x60..=0x63 | 0x67 | 0x70..=0x77 => {
                let v = self.bitop(op, h, self.reg(Byte, n) as u8)?;
                self.put(Byte, n, v.into());
            }
            // Register indirect byte loads dominate board scans and search.
            // Keep the common case out of the full displacement decoder.
            0x68 if n < 128 => {
                let v = self.read(b, self.er[usize::from(h)], Byte);
                self.put(Byte, n, v);
                self.nz(Byte, v);
                return Ok(2);
            }
            0x68..=0x6f | 0x78 => return self.transfer(b, op, n, None),
            0x79 | 0x7a if h <= 6 && (op == 0x79 || n & 8 == 0) => {
                let w = if op == 0x79 { Word } else { Long };
                let v = self.immediate(b, w == Long);
                if (1..=3).contains(&h) {
                    self.arithmetic(w, n, v, h != 1, false, h != 2);
                } else {
                    self.logical(w, n, v, h);
                }
                return Ok(if w == Long { 3 } else { 2 });
            }
            0x7b if matches!(n, 0x5c | 0xd4) && self.fetch(b) == 0x598f => {
                // EEPMOV.B takes R4L and EEPMOV.W takes R4.
                let (w, counter) = if n == 0x5c { (Byte, 12) } else { (Word, 4) };
                let count = self.reg(w, counter);
                for _ in 0..count {
                    let v = self.read(b, self.er[5], Byte);
                    self.write(b, self.er[6], Byte, v);
                    self.er[5] = self.er[5].wrapping_add(1);
                    self.er[6] = self.er[6].wrapping_add(1);
                }
                self.put(w, counter, 0);
                return Ok(count * 2 + 2);
            }
            0x7c..=0x7f if op >= 0x7e || n & 0x8f == 0 => {
                let a = if op < 0x7e {
                    self.reg(Long, h)
                } else {
                    0xffff00 | u32::from(n)
                };
                return self.memory_bit(b, a, op & 1 != 0);
            }
            0x80..=0xbf => self.arithmetic(
                Byte,
                op,
                n.into(),
                op & 32 != 0,
                op & 16 != 0,
                op >> 4 != 10,
            ),
            0xc0..=0xff => self.logical(
                Byte,
                op,
                n.into(),
                if op >= 0xf0 { 0 } else { (op >> 4) & 7 },
            ),
            _ => return Err(Halt::Crashed),
        }
        Ok(1)
    }
}
