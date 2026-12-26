//! Leaf functions in the RV32 ABI. a0 points at D0..D7, a1 at the primary
//! work RAM and a2 counts whole iterations. Return the final X bit in a0.
//! All offsets are constants checked by the translator. No guest value is
//! used as a host address, branch displacement or instruction word.
// A constant or a distance that does not fit must be an error, not another one.
#![cfg_attr(
    not(test),
    warn(
        clippy::cast_possible_truncation,
        clippy::cast_possible_wrap,
        clippy::cast_sign_loss
    )
)]

use super::Program;
use femtochess_rv32::{Code, Emitter, Header, Reg, Test};

const ZERO: Reg = Reg::ZERO;
const D: Reg = Reg::new(10);
const RAM: Reg = Reg::new(11);
const COUNT: Reg = Reg::new(12);
const X: Reg = Reg::new(13);
const PTR: Reg = Reg::new(14);
const A: Reg = Reg::new(5);
const B: Reg = Reg::new(6);
// Spare caller-saved registers, one for each virtual Dn.w. The translator
// never consumes the upper half of a Dn. Only MOVEQ can replace it.
const HOST: [Reg; 8] = Reg::all([15, 16, 17, 28, 29, 30, 31, 7]);

#[derive(Default)]
pub(super) struct Loop {
    body: Code,
    // Live-in words need one load before the backedge. Each defined word
    // needs just one store on exit, even with multiple definitions.
    inputs: u8,
    dirty: u8,
    high: [Option<u16>; 8],
    page: Option<u32>,
    repeat: bool,
}

impl Emitter for Loop {
    fn code(&mut self) -> &mut Code {
        &mut self.body
    }
}

impl Loop {
    fn read(&mut self, d: usize) -> Reg {
        self.inputs |= (1 << d) & !self.dirty;
        HOST[d]
    }

    fn define(&mut self, d: usize) -> Reg {
        self.dirty |= 1 << d;
        HOST[d]
    }

    // Reuse a materialized address across accesses on the same page.
    // Returns how far the offset is from it.
    fn base(&mut self, offset: u32) -> u32 {
        let page = offset.wrapping_add(2048) & !4095;
        if self.page != Some(page) {
            self.lui(PTR, page);
            self.add(PTR, PTR, RAM);
            self.page = Some(page);
        }
        offset.wrapping_sub(page)
    }

    pub(super) fn constant(&mut self, dn: usize, value: u32, size: u32) {
        if size == 0 {
            let reg = self.read(dn);
            self.define(dn);
            self.andi(reg, reg, !255);
            if value != 0 {
                self.ori(reg, reg, value);
            }
        } else {
            let reg = self.define(dn);
            let [low, high] = halves(value);
            self.high[dn] = Some(high);
            self.li(reg, u32::from(low));
        }
    }

    pub(super) fn push_pc(&mut self, off: u32, pc: u32) {
        let [low, high] = halves(pc);
        for (at, word) in [(off, high), (off + 2, low)] {
            let at = self.base(at);
            self.li(A, u32::from(word.swap_bytes()));
            self.sh(A, PTR, at);
        }
    }

    pub(super) fn load_word(&mut self, dn: usize, off: u32) {
        self.repeat = true;
        let at = self.base(off);
        self.lhu(A, PTR, at);
        let reg = self.define(dn);
        self.swap(reg, A);
    }

    fn swap(&mut self, dst: Reg, src: Reg) {
        self.rev8(dst, src);
        self.srli(dst, dst, 16);
    }

    pub(super) fn clear_byte(&mut self, off: u32) {
        let at = self.base(off);
        self.sb(ZERO, PTR, at);
    }

    pub(super) fn add_word(&mut self, off: u32, count: u32, reg: Option<usize>) {
        self.repeat = true;
        let at = self.base(off);
        self.lhu(A, PTR, at);
        self.swap(A, A);
        if let Some(d) = reg {
            let value = self.read(d);
            self.add(A, A, value);
        } else {
            self.addi(A, A, count);
        }
        self.srli(X, A, 16);
        self.swap(A, A);
        self.sh(A, PTR, at);
    }

    pub(super) fn save_word(&mut self, dn: usize, off: u32) {
        let at = self.base(off);
        let reg = self.read(dn);
        self.swap(A, reg);
        self.sh(A, PTR, at);
    }

    /// MOVE.W, SUB.W or EOR.W, by the opcode's first four bits.
    pub(super) fn word_op(&mut self, op: u16, src: usize, dst: usize) {
        let s = self.read(src);
        let d = if matches!(op >> 12, 9 | 11) {
            self.read(dst)
        } else {
            HOST[dst]
        };
        self.define(dst);
        match op >> 12 {
            3 => self.addi(d, s, 0),
            9 => {
                self.sltu(X, d, s);
                self.sub(d, d, s);
                self.zext_h(d, d);
            }
            _ => self.xor(d, s, d),
        }
    }

    /// ADDQ.W.
    pub(super) fn add_quick(&mut self, dn: usize, count: u32) {
        let reg = self.read(dn);
        self.define(dn);
        self.addi(reg, reg, count);
        self.srli(X, reg, 16);
        self.zext_h(reg, reg);
    }

    /// ROL.W or ROR.W by `count`, 1 to 8.
    pub(super) fn rotate(&mut self, dn: usize, count: u32, left: bool) {
        let reg = self.read(dn);
        self.define(dn);
        let left = if left { count } else { 16 - count };
        self.slli(B, reg, left);
        self.srli(reg, reg, 16 - left);
        self.or(reg, reg, B);
        self.zext_h(reg, reg);
    }

    pub(super) fn finish(mut self, writes_x: bool) -> Option<Program> {
        let slots = || (0..).step_by(4).zip(HOST);
        let mut code = Code::default();
        for (index, (off, reg)) in slots().enumerate() {
            if self.inputs & (1 << index) != 0 {
                code.lhu(reg, D, off);
            }
        }
        // If no loop-carried value exists, every iteration has the same
        // visible effect. Guarded reads and the clock budget still apply.
        if self.repeat || self.inputs & self.dirty != 0 {
            self.addi(COUNT, COUNT, -1);
            self.branch_to(Test::Ne, COUNT, ZERO, 0);
        }
        for (index, (off, reg)) in slots().enumerate() {
            if self.dirty & (1 << index) != 0 {
                self.sh(reg, D, off);
            }
            if let Some(high) = self.high[index] {
                self.li(A, u32::from(high));
                self.sh(A, D, off + 2);
            }
        }
        self.slli(D, if writes_x { X } else { ZERO }, 4);
        self.ret();
        code.append(self.body);
        // The interpreter goes on alone with what cannot be translated.
        let binary = code.finish(Header::None).ok()?;
        (binary.words().len() <= super::MAX_WORDS).then_some(Program(binary))
    }
}

/// The low and the high half of a register.
fn halves(value: u32) -> [u16; 2] {
    let [a, b, c, d] = value.to_le_bytes();
    [u16::from_le_bytes([a, b]), u16::from_le_bytes([c, d])]
}
