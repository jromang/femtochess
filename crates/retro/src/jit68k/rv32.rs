//! Leaf functions in the RV32 ABI. a0 points at D0..D7, a1 at the primary
//! work RAM and a2 counts whole iterations. Return the final X bit in a0.
//! All offsets are constants checked by the translator. No guest value is
//! used as a host address, branch displacement or instruction word.

use super::Program;

const D: u32 = 10;
const RAM: u32 = 11;
const COUNT: u32 = 12;
const X: u32 = 13;
const PTR: u32 = 14;
const A: u32 = 5;
const B: u32 = 6;
// Spare caller-saved registers, one for each virtual Dn.w. The translator
// never consumes the upper half of a Dn. Only MOVEQ can replace it.
const HOST: [u32; 8] = [15, 16, 17, 28, 29, 30, 31, 7];

fn i(op: u32, rd: u32, rs: u32, imm: u32) -> u32 {
    imm << 20 | rs << 15 | rd << 7 | op
}

fn r(op: u32, rd: u32, a: u32, b: u32) -> u32 {
    i(op, rd, a, b)
}

fn store(size: u32, src: u32, base: u32, off: u32) -> u32 {
    ((off & 0xfe0) << 20) | src << 20 | base << 15 | size << 12 | (off & 31) << 7 | 0x23
}

#[derive(Default)]
pub(super) struct Emitter {
    body: Vec<u32>,
    // Live-in words need one load before the backedge. Each defined word
    // needs just one store on exit, even with multiple definitions.
    inputs: u8,
    dirty: u8,
    high: [Option<u16>; 8],
    page: Option<u32>,
    repeat: bool,
}

impl Emitter {
    fn emit(&mut self, word: u32) {
        self.body.push(word);
    }

    fn read(&mut self, d: u32) -> u32 {
        self.inputs |= (1 << d) & !self.dirty;
        HOST[d as usize]
    }

    fn define(&mut self, d: u32) -> u32 {
        self.dirty |= 1 << d;
        HOST[d as usize]
    }

    // Reuse a materialized address across accesses on the same page.
    fn base(&mut self, offset: u32) {
        let page = offset.wrapping_add(2048) & !4095;
        if self.page != Some(page) {
            self.emit(page | PTR << 7 | 0x37);
            self.emit(r(0x33, PTR, PTR, RAM));
            self.page = Some(page);
        }
    }

    fn li(&mut self, rd: u32, value: u32) {
        let upper = value.wrapping_add(2048) & !4095;
        if upper != 0 {
            self.emit(upper | rd << 7 | 0x37);
        }
        if upper == 0 || value & 4095 != 0 {
            self.emit(i(0x13, rd, if upper == 0 { 0 } else { rd }, value));
        }
    }

    pub(super) fn constant(&mut self, dn: u32, value: u32, size: u32) {
        if size == 0 {
            let reg = self.read(dn);
            self.define(dn);
            self.emit(i(0x7013, reg, reg, 0xffffff00)); // andi
            if value != 0 {
                self.emit(i(0x6013, reg, reg, value));
            }
        } else {
            let reg = self.define(dn);
            self.high[dn as usize] = Some((value >> 16) as u16);
            self.li(reg, value & 65535);
        }
    }

    pub(super) fn push_pc(&mut self, off: u32, pc: u32) {
        for (index, word) in [pc >> 16, pc & 65535].into_iter().enumerate() {
            let at = off + 2 * index as u32;
            self.base(at);
            self.li(A, (word as u16).swap_bytes() as u32);
            self.emit(store(1, A, PTR, at));
        }
    }

    pub(super) fn load_word(&mut self, dn: u32, off: u32) {
        self.repeat = true;
        self.base(off);
        self.emit(i(0x5003, A, PTR, off));
        let reg = self.define(dn);
        self.swap(reg, A);
    }

    fn swap(&mut self, dst: u32, src: u32) {
        self.emit(i(0x5013, dst, src, 0x698)); // rev8
        self.emit(i(0x5013, dst, dst, 16));
    }

    pub(super) fn clear_byte(&mut self, off: u32) {
        self.base(off);
        self.emit(store(0, 0, PTR, off));
    }

    pub(super) fn add_word(&mut self, off: u32, count: u32, reg: Option<u32>) {
        self.repeat = true;
        self.base(off);
        self.emit(i(0x5003, A, PTR, off));
        self.swap(A, A);
        if let Some(d) = reg {
            let value = self.read(d);
            self.emit(r(0x33, A, A, value));
        } else {
            self.emit(i(0x13, A, A, count));
        }
        self.emit(i(0x5013, X, A, 16));
        self.swap(A, A);
        self.emit(store(1, A, PTR, off));
    }

    pub(super) fn save_word(&mut self, dn: u32, off: u32) {
        self.base(off);
        let reg = self.read(dn);
        self.swap(A, reg);
        self.emit(store(1, A, PTR, off));
    }

    pub(super) fn word_op(&mut self, op: u16, src: u32, dst: u32) {
        let s = self.read(src);
        let out = if matches!(op >> 12, 5 | 14) { src } else { dst };
        let d = if matches!(op >> 12, 9 | 11) {
            self.read(dst)
        } else {
            HOST[out as usize]
        };
        self.define(out);
        match op >> 12 {
            3 => self.emit(i(0x13, d, s, 0)),
            5 => {
                self.emit(i(0x13, d, s, dst));
                self.emit(i(0x5013, X, d, 16));
                self.emit(r(0x08004033, d, d, 0)); // zext.h
            }
            9 => {
                self.emit(r(0x3033, X, d, s));
                self.emit(r(0x40000033, d, d, s));
                self.emit(r(0x08004033, d, d, 0));
            }
            11 => self.emit(r(0x4033, d, s, d)),
            14 => {
                let left = if op & 256 != 0 { dst } else { 16 - dst };
                self.emit(i(0x1013, B, s, left));
                self.emit(i(0x5013, d, s, 16 - left));
                self.emit(r(0x6033, d, d, B));
                self.emit(r(0x08004033, d, d, 0));
            }
            _ => unreachable!(),
        }
    }

    pub(super) fn finish(mut self, writes_x: bool) -> Option<Program> {
        let mut words = Vec::new();
        for (index, reg) in HOST.into_iter().enumerate() {
            if self.inputs & (1 << index) != 0 {
                words.push(i(0x5003, reg, D, index as u32 * 4));
            }
        }
        // If no loop-carried value exists, every iteration has the same
        // visible effect. Guarded reads and the clock budget still apply.
        if self.repeat || self.inputs & self.dirty != 0 {
            self.emit(i(0x13, COUNT, COUNT, u32::MAX));
            let back = 0u32.wrapping_sub(self.body.len() as u32 * 4);
            self.emit(
                0x1063
                    | COUNT << 15
                    | (back & 0x1000) << 19
                    | (back & 0x7e0) << 20
                    | (back & 30) << 7
                    | (back & 0x800) >> 4,
            );
        }
        for (index, reg) in HOST.into_iter().enumerate() {
            let off = index as u32 * 4;
            if self.dirty & (1 << index) != 0 {
                self.emit(store(1, reg, D, off));
            }
            if let Some(hi) = self.high[index] {
                self.li(A, hi as u32);
                self.emit(store(1, A, D, off + 2));
            }
        }
        self.emit(i(0x1013, D, if writes_x { X } else { 0 }, 4));
        self.emit(0x8067);
        words.append(&mut self.body);
        (words.len() <= super::MAX_WORDS).then_some(Program(words))
    }
}
