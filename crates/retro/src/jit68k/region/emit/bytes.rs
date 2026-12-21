//! Reuse byte addresses and postpone overwritten register merges inside
//! single-entry, prepaid paths. Only unresolved guard branches may leave
//! the path. A ROM retry rejoins before its load, without changing V.
use super::{A, BASE, Builder, D, EA, LIMIT, RAM, Resume, T, V};

const NOP: u32 = 0x13;
const RANGE: u32 = 0x7063 | EA << 15 | LIMIT << 20;
const POINTER: u32 = 0x33 | EA << 7 | EA << 15 | RAM << 20;
const LOAD: u32 = 0x80004003 | V << 7 | EA << 15;

fn linear(w: u32) -> bool {
    matches!(w & 127, 3 | 0x13 | 0x23 | 0x33 | 0x37) || w & 127 == 0x63 && w & 0xfe00_0f80 == 0
}

fn dest(w: u32) -> u32 {
    if matches!(w & 127, 0x23 | 0x63) {
        0
    } else {
        w >> 7 & 31
    }
}

#[derive(Clone, Copy)]
struct Read {
    start: usize,
    index: u32,
    base: u32,
    displacement: i32,
}

impl Builder<'_> {
    // Match the exact SEXT.H / ADD / optional ADDI / SUB sequence for
    // d8(An,Dn.W). Accept only a byte test or a move to a data register.
    fn indexed_byte(&self, guard: usize) -> Option<Read> {
        let g = &self.guards[guard];
        let Resume::Interpret(pc) = g.recovery.resume else {
            return None;
        };
        let op = u16::from_be_bytes(*self.text.get(pc as usize..)?.first_chunk()?);
        if op & 0xfff8 != 0x4a30 && op & 0xf1f8 != 0x1030 {
            return None;
        }
        let at = g.site;
        if g.recovery.rom_probe != Some(guard)
            || self.code.get(at..at + 3)? != [RANGE, POINTER, LOAD]
            || self.code[at - 1] != 0x40000033 | EA << 7 | EA << 15 | BASE << 20
        {
            return None;
        }
        let imm = self.code[at - 2];
        let (start, displacement) = if imm & 0xfffff == 0x13 | EA << 7 | EA << 15 {
            (at - 4, imm as i32 >> 20)
        } else {
            (at - 3, 0)
        };
        let sx = self.code[start];
        let add = self.code[start + 1];
        let index = sx >> 15 & 31;
        let base = add >> 20 & 31;
        if !(D..A).contains(&index)
            || base < A
            || sx != 0x60501013 | T << 7 | index << 15
            || add != 0x33 | EA << 7 | T << 15 | base << 20
        {
            return None;
        }
        Some(Read {
            start,
            index,
            base,
            displacement,
        })
    }

    pub(super) fn pair_reads(&mut self, start: usize, guards: usize) {
        let mut previous = None;
        for i in guards..self.guards.len() {
            let Some(b) = self.indexed_byte(i) else {
                continue;
            };
            let Some((j, a)) = previous.replace((i, b)) else {
                continue;
            };
            let gap = b.displacement - a.displacement;
            let first = self.guards[j].site;
            let second = self.guards[i].site;
            if a.start < start
                || a.index != b.index
                || a.base != b.base
                || !(1..=255).contains(&gap)
                || first + 3 > b.start
                || !self.code[start..second].iter().copied().all(linear)
                || self.code[first + 3..b.start].iter().any(|&w| {
                    let rd = dest(w);
                    rd == a.index || rd == a.base || matches!(rd, EA | RAM | BASE | LIMIT)
                })
            {
                continue;
            }
            // Require both offsets in primary RAM. A miss, including a
            // possible ROM read, returns at the original first operation
            // before either read. Preserve the branch between the loads.
            // Use one freed word at the second address calculation for
            // ADDI T,LIMIT,-gap. No label crosses this single-entry span.
            self.erase_guard(i);
            self.code.copy_within(first..b.start, first + 1);
            self.code[first] = 0x13 | T << 7 | LIMIT << 15 | (-gap as u32) << 20;
            self.code[first + 1] = 0x7063 | EA << 15 | T << 20;
            self.guards[j].recovery.rom_probe = None;
            for g in &mut self.guards[j..i] {
                g.site += 1;
            }
            self.code[b.start + 1..second + 2].fill(NOP);
            self.code[second + 2] = LOAD | (gap as u32) << 20;
            return;
        }
    }

    // ANDI Dn,Dn,-256 / OR Dn,Dn,V only changes the low byte.
    // If a second mask kills that byte before any read, keep the old
    // value in V for intervening exits and merge it there instead.
    pub(super) fn defer_bytes(&mut self, start: usize, guards: usize) {
        let mut candidate = None;
        let mut saved = false;
        let mut next = guards;
        for at in start..self.code.len() {
            let w = self.code[at];
            if !linear(w) {
                break;
            }
            let rd = dest(w);
            let mask = (D..A).contains(&rd) && w == 0xf0007013 | rd << 7 | rd << 15;
            if let Some((site, reg, first)) = candidate {
                if at == site + 1 {
                    continue;
                }
                if mask && reg == rd {
                    self.code[site..site + 2].fill(NOP);
                    for g in &mut self.guards[first..next] {
                        g.recovery.merge_byte = Some(reg as u8);
                    }
                    candidate = None;
                } else if rd == reg
                    || w & 127 != 0x37 && w >> 15 & 31 == reg
                    || matches!(w & 127, 0x23 | 0x33 | 0x63) && w >> 20 & 31 == reg
                {
                    candidate = None;
                }
            }
            if w & 127 == 0x63 {
                if self.guards.get(next).is_none_or(|g| g.site != at) {
                    break;
                }
                if !saved || self.guards[next].recovery.merge_byte.is_some() {
                    candidate = None;
                }
                next += 1;
            }
            if rd == V {
                saved = false;
            }
            if mask && self.code.get(at + 1) == Some(&(0x6033 | rd << 7 | rd << 15 | V << 20)) {
                candidate = Some((at, rd, next));
                saved = true;
            }
        }
    }
}
