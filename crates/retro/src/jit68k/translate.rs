//! Translate one closed loop. Specialize byte tests on guarded, loop-invariant
//! RAM. Other flag results may be elided only when overwritten before use.
//! BSR/RTS are paired at translation time. Their stack writes remain visible.

use super::{Map, Trace, rv32::Emitter};
use m68k::Cpu;
use std::ops::Range;
use std::sync::Arc;

#[derive(Default)]
struct Builder {
    code: Emitter,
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
            bytes[0] as u16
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

pub(super) fn compile(c: &Cpu, map: &Map<'_>) -> Option<Trace> {
    if map.base & 1 != 0 || map.base.checked_add(map.ram.len() as u32).is_none() {
        return None;
    }
    let mut b = Builder::default();
    let mut pc = c.pc;
    let mut sp = c.a[7];
    let mut flags = None;
    let mut writes_x = false;
    for steps in 1..=48 {
        let op = b.fetch(map, &mut pc)?;
        let reg = u32::from(op & 7);
        let dn = u32::from(op >> 9 & 7);
        let count = if dn == 0 { 8 } else { dn };
        match op {
            0x4e75 => {
                // RTS, only to the matching BSR
                let (saved, ret) = b.stack.pop()?;
                if sp != saved {
                    return None;
                }
                b.access(map, sp, 4, false)?;
                sp += 4;
                pc = ret;
            }
            0x6000..=0x6fff => {
                let base = pc;
                let displacement = match op as u8 {
                    0 => b.fetch(map, &mut pc)? as i16 as i32,
                    255 => return None,
                    byte => byte as i8 as i32,
                };
                let take = match op >> 8 & 15 {
                    0 => true,
                    1 => {
                        sp = sp.checked_sub(4)?;
                        let off = b.access(map, sp, 4, true)?;
                        b.stack.push((sp, pc));
                        b.code.push_pc(off, pc);
                        true
                    }
                    6 => flags? & 4 == 0,
                    7 => flags? & 4 != 0,
                    10 => flags? & 8 == 0,
                    11 => flags? & 8 != 0,
                    _ => return None,
                };
                if take {
                    pc = base.wrapping_add_signed(displacement);
                }
            }
            _ if op & 0xf100 == 0x7000 => {
                // MOVEQ
                b.code.constant(dn, op as i8 as i32 as u32, 2);
                flags = Some(nz(op as u8));
            }
            _ if op & 0xfff8 == 0x4a68 => {
                // TST.W d16(An)
                let disp = b.fetch(map, &mut pc)? as i16;
                let addr = if reg == 7 { sp } else { c.a[reg as usize] };
                let word = b.guard(map, addr.wrapping_add_signed(disp as i32), 2)?;
                flags = Some(if word == 0 {
                    4
                } else if word & 0x8000 != 0 {
                    8
                } else {
                    0
                });
            }
            _ if op & 0xfff8 == 0x4228 || matches!(op & 0xf1f8, 0x5068 | 0xd168) => {
                // CLR.B / ADDQ.W #n,d16(An). CLR only writes on the 020 and later.
                let disp = b.fetch(map, &mut pc)? as i16;
                let addr = if reg == 7 { sp } else { c.a[reg as usize] };
                let addr = addr.wrapping_add_signed(disp as i32);
                if b.stack
                    .iter()
                    .any(|&(slot, _)| (slot..slot + 4).contains(&addr))
                {
                    return None;
                }
                if op >> 12 == 4 {
                    let off = addr.checked_sub(map.base)?;
                    if off as usize >= map.ram.len() {
                        return None;
                    }
                    b.writes.push(addr..addr + 1);
                    b.clocks += 4 + map.ram_wait;
                    b.code.clear_byte(off);
                    flags = Some(4);
                } else {
                    let off = b.access(map, addr, 2, true)?;
                    b.clocks += 4 + map.ram_wait;
                    b.code.add_word(off, count, (op >> 12 == 13).then_some(dn));
                    writes_x = true;
                    flags = None;
                }
            }
            _ if op & 0xf1f8 == 0x1028 || op & 0xfff8 == 0x4a28 => {
                // MOVE.B / TST.B d16(An)
                let disp = b.fetch(map, &mut pc)? as i16;
                let addr = if reg == 7 { sp } else { c.a[reg as usize] };
                let byte = b.guard(map, addr.wrapping_add_signed(disp as i32), 1)? as u8;
                if op >> 12 == 1 {
                    b.code.constant(dn, byte as u32, 0);
                }
                flags = Some(nz(byte));
            }
            0x3f00..=0x3f07 => {
                // MOVE.W Dn,-(A7)
                sp = sp.checked_sub(2)?;
                let off = b.access(map, sp, 2, true)?;
                b.code.save_word(reg, off);
                flags = None;
            }
            _ if op & 0xf1ff == 0x301f => {
                // MOVE.W (A7)+,Dn
                let off = b.access(map, sp, 2, false)?;
                sp += 2;
                if sp > b.stack.last().map_or(c.a[7], |frame| frame.0) {
                    return None;
                }
                b.code.load_word(dn, off);
                flags = None;
            }
            _ if op & 0xf1f8 == 0x3028 || op & 0xf1f8 == 0x3140 => {
                // MOVE.W d16(An) <-> Dn
                let write = op & 0x100 != 0;
                let (an, data) = if write { (dn, reg) } else { (reg, dn) };
                let base = if an == 7 { sp } else { c.a[an as usize] };
                let disp = b.fetch(map, &mut pc)? as i16;
                let address = base.wrapping_add_signed(disp as i32);
                let off = b.access(map, address, 2, write)?;
                if write {
                    // A store to a live return address would invalidate the inlined RTS.
                    if b.stack
                        .iter()
                        .any(|&(slot, _)| (slot..slot + 4).contains(&address))
                    {
                        return None;
                    }
                    b.code.save_word(data, off);
                } else {
                    b.code.load_word(data, off);
                }
                flags = None;
            }
            _ => {
                match op & 0xf1f8 {
                    0x3000 => b.code.word_op(op, reg, dn),
                    0x9040 => {
                        b.code.word_op(op, reg, dn);
                        writes_x = true;
                    }
                    0xb140 => b.code.word_op(op, dn, reg),
                    0x5040 => {
                        b.code.word_op(op, reg, count);
                        writes_x = true;
                    }
                    0xe058 | 0xe158 => b.code.word_op(op, reg, count),
                    _ => return None,
                }
                flags = None;
            }
        }
        if pc == c.pc {
            if !b.stack.is_empty() || sp != c.a[7] || !b.invariant() {
                return None;
            }
            return Some(Trace {
                pc,
                layout: map.layout(),
                a: c.a,
                guards: b.guards,
                steps,
                clocks: b.clocks,
                flags: flags?,
                writes_x,
                code: Arc::new(b.code.finish(writes_x)?),
            });
        }
    }
    None
}
