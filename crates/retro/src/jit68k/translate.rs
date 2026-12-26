//! Translate one closed loop. Specialize byte tests on guarded, loop-invariant
//! RAM. Other flag results may be elided only when overwritten before use.
//! BSR/RTS are paired at translation time. Their stack writes remain visible.

use super::{Map, Trace, rv32::Loop};
use m68k::Cpu;
use std::ops::Range;
use std::sync::Arc;

#[derive(Default)]
struct Builder {
    code: Loop,
    guards: Vec<(u32, Vec<u8>)>,
    writes: Vec<Range<u32>>,
    stack: Vec<(u32, u32)>,
    clocks: u32,
}

impl Builder {
    // Native stores and mutable word accesses are confined to the primary
    // RAM bank. The instruction stream and guarded reads may also use ROM.
    fn access(&mut self, map: &Map<'_>, address: u32, len: u32, write: bool) -> Option<u32> {
        let off = address.checked_sub(map.base)?;
        if off.checked_add(len)? as usize > map.ram.len() || address & 1 != 0 {
            return None;
        }
        self.clocks += 4 + map.ram_wait;
        if len == 4 && address & 2 != 0 {
            self.clocks += map.ram_wait;
        }
        if write {
            self.writes.push(address..address.checked_add(len)?);
        }
        Some(off)
    }

    fn guard(&mut self, map: &Map<'_>, addr: u32, len: usize) -> Option<u16> {
        if len == 2 && addr & 1 != 0 {
            return None;
        }
        let (data, wait) = map.read(addr)?;
        let bytes = data.get(..len)?;
        self.clocks += 4 + wait;
        if let Some((base, data)) = self.guards.last_mut()
            && base.checked_add(data.len() as u32) == Some(addr)
        {
            data.extend_from_slice(bytes);
        } else {
            self.guards.push((addr, bytes.to_vec()));
        }
        Some(if len == 1 {
            u16::from(bytes[0])
        } else {
            u16::from_be_bytes([bytes[0], bytes[1]])
        })
    }

    fn fetch(&mut self, map: &Map<'_>, pc: &mut u32) -> Option<u16> {
        let op = self.guard(map, *pc, 2)?;
        *pc = pc.checked_add(2)?;
        Some(op)
    }

    fn invariant(&self) -> bool {
        self.guards.iter().all(|(start, data)| {
            self.writes
                .iter()
                .all(|w| w.end <= *start || start.saturating_add(data.len() as u32) <= w.start)
        })
    }
}

fn nz(value: u8) -> u16 {
    if value == 0 {
        4
    } else if value >= 128 {
        8
    } else {
        0
    }
}

fn nz_word(value: u16) -> u16 {
    if value == 0 {
        4
    } else if value & 0x8000 != 0 {
        8
    } else {
        0
    }
}

/// Once round the loop, instruction by instruction.
struct Walk<'a> {
    from: &'a Cpu,
    map: &'a Map<'a>,
    b: Builder,
    pc: u32,
    sp: u32,
    /// N, Z, V and C, if they are known.
    flags: Option<u16>,
    writes_x: bool,
}

pub(super) fn compile(c: &Cpu, map: &Map<'_>) -> Option<Trace> {
    if map.base & 1 != 0 || map.base.checked_add(map.ram.len() as u32).is_none() {
        return None;
    }
    let mut walk = Walk {
        from: c,
        map,
        b: Builder::default(),
        pc: c.pc,
        sp: c.a[7],
        flags: None,
        writes_x: false,
    };
    for steps in 1..=48 {
        walk.step()?;
        if walk.pc == c.pc {
            return walk.finish(steps);
        }
    }
    None
}

impl Walk<'_> {
    fn finish(self, steps: u32) -> Option<Trace> {
        let Self { b, from, .. } = self;
        if !b.stack.is_empty() || self.sp != from.a[7] || !b.invariant() {
            return None;
        }
        Some(Trace {
            pc: self.pc,
            layout: self.map.layout(),
            a: from.a,
            guards: b.guards,
            steps,
            clocks: b.clocks,
            flags: self.flags?,
            writes_x: self.writes_x,
            code: Arc::new(b.code.finish(self.writes_x)?),
        })
    }

    fn step(&mut self) -> Option<()> {
        let op = self.b.fetch(self.map, &mut self.pc)?;
        let reg = usize::from(op & 7);
        let dn = usize::from(op >> 9 & 7);
        match op {
            0x4e75 => self.return_from()?,
            0x6000..=0x6fff => self.branch(op)?,
            _ if op & 0xf100 == 0x7000 => {
                // MOVEQ
                self.b.code.constant(dn, i32::from(op as i8) as u32, 2);
                self.flags = Some(nz(op as u8));
            }
            _ if op & 0xfff8 == 0x4a68 => {
                // TST.W d16(An)
                let address = self.displaced(reg)?;
                self.flags = Some(nz_word(self.b.guard(self.map, address, 2)?));
            }
            _ if op & 0xfff8 == 0x4228 || matches!(op & 0xf1f8, 0x5068 | 0xd168) => {
                self.change_memory(op)?;
            }
            _ if op & 0xf1f8 == 0x1028 || op & 0xfff8 == 0x4a28 => {
                // MOVE.B / TST.B d16(An)
                let address = self.displaced(reg)?;
                let byte = self.b.guard(self.map, address, 1)? as u8;
                if op >> 12 == 1 {
                    self.b.code.constant(dn, u32::from(byte), 0);
                }
                self.flags = Some(nz(byte));
            }
            0x3f00..=0x3f07 => {
                // MOVE.W Dn,-(A7)
                self.sp = self.sp.checked_sub(2)?;
                let off = self.b.access(self.map, self.sp, 2, true)?;
                self.b.code.save_word(reg, off);
                self.flags = None;
            }
            _ if op & 0xf1ff == 0x301f => {
                // MOVE.W (A7)+,Dn
                let off = self.b.access(self.map, self.sp, 2, false)?;
                self.sp += 2;
                if self.sp > self.b.stack.last().map_or(self.from.a[7], |frame| frame.0) {
                    return None;
                }
                self.b.code.load_word(dn, off);
                self.flags = None;
            }
            _ if op & 0xf1f8 == 0x3028 => {
                // MOVE.W d16(An),Dn
                let address = self.displaced(reg)?;
                let off = self.b.access(self.map, address, 2, false)?;
                self.b.code.load_word(dn, off);
                self.flags = None;
            }
            _ if op & 0xf1f8 == 0x3140 => {
                // MOVE.W Dn,d16(An)
                let address = self.displaced(dn)?;
                let off = self.b.access(self.map, address, 2, true)?;
                if self.holds_return(address) {
                    return None;
                }
                self.b.code.save_word(reg, off);
                self.flags = None;
            }
            _ => self.registers(op)?,
        }
        Some(())
    }

    /// The address d16(An).
    fn displaced(&mut self, an: usize) -> Option<u32> {
        let disp = self.b.fetch(self.map, &mut self.pc)? as i16;
        let base = if an == 7 { self.sp } else { self.from.a[an] };
        Some(base.wrapping_add_signed(i32::from(disp)))
    }

    /// Whether a store there would invalidate an inlined RTS.
    fn holds_return(&self, address: u32) -> bool {
        self.b
            .stack
            .iter()
            .any(|&(slot, _)| (slot..slot + 4).contains(&address))
    }

    /// RTS, only to the matching BSR.
    fn return_from(&mut self) -> Option<()> {
        let (saved, ret) = self.b.stack.pop()?;
        if self.sp != saved {
            return None;
        }
        self.b.access(self.map, self.sp, 4, false)?;
        self.sp += 4;
        self.pc = ret;
        Some(())
    }

    /// Bcc, BRA and BSR, as they go this time.
    fn branch(&mut self, op: u16) -> Option<()> {
        let base = self.pc;
        let displacement = match op as u8 {
            0 => i32::from(self.b.fetch(self.map, &mut self.pc)? as i16),
            255 => return None,
            byte => i32::from(byte as i8),
        };
        let take = match op >> 8 & 15 {
            0 => true,
            1 => {
                self.sp = self.sp.checked_sub(4)?;
                let off = self.b.access(self.map, self.sp, 4, true)?;
                self.b.stack.push((self.sp, self.pc));
                self.b.code.push_pc(off, self.pc);
                true
            }
            6 => self.flags? & 4 == 0,
            7 => self.flags? & 4 != 0,
            10 => self.flags? & 8 == 0,
            11 => self.flags? & 8 != 0,
            _ => return None,
        };
        if take {
            self.pc = base.wrapping_add_signed(displacement);
        }
        Some(())
    }

    /// CLR.B / ADDQ.W #n / ADD.W Dn,d16(An). CLR only writes on the 020 and later.
    fn change_memory(&mut self, op: u16) -> Option<()> {
        let address = self.displaced(usize::from(op & 7))?;
        if self.holds_return(address) {
            return None;
        }
        let (b, map) = (&mut self.b, self.map);
        if op >> 12 == 4 {
            let off = address.checked_sub(map.base)?;
            if off as usize >= map.ram.len() {
                return None;
            }
            b.writes.push(address..address + 1);
            b.clocks += 4 + map.ram_wait;
            b.code.clear_byte(off);
            self.flags = Some(4);
        } else {
            let off = b.access(map, address, 2, true)?;
            b.clocks += 4 + map.ram_wait;
            let source = (op >> 12 == 13).then_some(usize::from(op >> 9 & 7));
            b.code.add_word(off, quick(op), source);
            self.writes_x = true;
            self.flags = None;
        }
        Some(())
    }

    /// The operations on words of the data registers.
    fn registers(&mut self, op: u16) -> Option<()> {
        let reg = usize::from(op & 7);
        let dn = usize::from(op >> 9 & 7);
        let code = &mut self.b.code;
        match op & 0xf1f8 {
            0x3000 => code.word_op(op, reg, dn),
            0x9040 => {
                code.word_op(op, reg, dn);
                self.writes_x = true;
            }
            0xb140 => code.word_op(op, dn, reg),
            0x5040 => {
                code.add_quick(reg, quick(op));
                self.writes_x = true;
            }
            0xe058 | 0xe158 => code.rotate(reg, quick(op), op & 256 != 0),
            _ => return None,
        }
        self.flags = None;
        Some(())
    }
}

/// The constant of ADDQ and of the shifts, 1 to 8.
fn quick(op: u16) -> u32 {
    u32::from((op >> 9).wrapping_sub(1) & 7) + 1
}
