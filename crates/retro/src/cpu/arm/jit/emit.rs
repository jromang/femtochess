//! The code of a region: its blocks, each paid for as a whole, and its instructions.
// A constant or a distance that does not fit must be an error, not another one.
#![cfg_attr(
    not(test),
    warn(
        clippy::cast_possible_truncation,
        clippy::cast_possible_wrap,
        clippy::cast_sign_loss
    )
)]

use super::{MIXED, PAGE};
use crate::cpu::arm::{PC, ROM, word};
use crate::rv32::{self, Bounds, Compiled, Linked, Seed, slots};
use femtochess_rv32::{
    Alu, AluImm, Bank, Code, Emitter, Error, Extent, Guard, Header, Imm, Layout, Load, Page, Reg,
    SideExits, Store, Test, Word,
};

// x5 is the image base, x6..9 scratch, x10..12 the checked frame,
// RAM and code-page bitmap, x13 the remaining clocks. Keep R0..R14
// resident even across branch targets. NZ is the last result, C/V bits.
const ZERO: Reg = Reg::ZERO;
const SP: Reg = Reg::SP;
const BASE: Reg = Reg::new(5);
const A: Reg = Reg::new(6);
const B: Reg = Reg::new(7);
const D: Reg = Reg::new(8);
const T: Reg = Reg::new(9);
const FRAME: Reg = Reg::new(10);
const RAM: Reg = Reg::new(11);
const MAP: Reg = Reg::new(12);
const LEFT: Reg = Reg::new(13);
/// R0 to R14, by the lowest bits of what holds their number. R15 is never one of them.
const GUEST: Bank = Bank::new(Reg::new(14), 16);
const NZ: Reg = Reg::new(29);
const CY: Reg = Reg::new(30);
const OV: Reg = Reg::new(31);
const SAVE: [Reg; 12] = Reg::all([8, 9, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27]);
/// Where the other registers are in the frame.
const STATE: [(Reg, u32); 5] = [(A, 64), (LEFT, 68), (NZ, 76), (CY, 80), (OV, 84)];

const HEADER: Header = Header::Address(BASE);

/// The entry of a place of the text in the table.
const fn index(offset: u32) -> usize {
    offset as usize / 4
}

const fn page_of(offset: u32) -> usize {
    (offset >> PAGE) as usize
}

// Only straight-line instructions with the same cycle count on every
// path can precede the terminal instruction. A failed guard retries the
// current instruction with the remaining clocks restored.
fn prefix_cost(w: u32) -> Option<u32> {
    let cond = w >> 28;
    if cond == 15 || w >> 12 & 15 == 15 {
        return None;
    }
    match w >> 25 & 7 {
        0 | 1 if w & 0x0200_0010 != 16 && !matches!(w >> 21 & 15, 5..=7) => Some(1),
        2 | 3 if cond == 14 => Some(if w & 0x100000 != 0 { 3 } else { 2 }),
        4 if cond == 14 && w & 0x8000 == 0 => Some((w & 0xffff).count_ones() + 1 + (w >> 20 & 1)),
        _ => None,
    }
}

pub(super) struct Compiler<'a> {
    pages: &'a [u8],
    mem: &'a [u8],
    code: Code,
    /// The jumps to resolve, and the guest's addresses that they go to.
    edges: Vec<(usize, u32)>,
    guards: Vec<Guard<(u32, u32)>>,
    exit: usize,
    dispatch: usize,
    base: u32,
    size: u32,
    shift: u32,
    scale: u32,
    pc: u32,
    prepaid: u32,
}
impl Emitter for Compiler<'_> {
    fn code(&mut self) -> &mut Code {
        &mut self.code
    }
}
impl SideExits for Compiler<'_> {
    // Both the instruction to retry and its unspent clocks must match.
    type Recovery = (u32, u32);
    const MAX_EXIT_WORDS: usize = 4;
    const FLUSH_AT: usize = 896;
    fn guards(&mut self) -> &mut Vec<Guard<Self::Recovery>> {
        &mut self.guards
    }
    fn recover(&mut self, (pc, refund): Self::Recovery) {
        if refund != 0 {
            self.addi(LEFT, LEFT, refund);
        }
        self.finish(pc);
    }
}
impl<'a> Compiler<'a> {
    fn finish(&mut self, pc: u32) {
        self.li(A, pc);
        self.jump_to(self.exit);
    }
    /// What the interpreter needs to run the current instruction.
    fn retry(&self) -> (u32, u32) {
        (self.pc, self.prepaid * self.scale)
    }
    /// Leaves for the interpreter unless `test` passes.
    fn guard(&mut self, test: Test, a: Reg, b: Reg) {
        self.exit_if(test.inverse(), a, b, self.retry());
    }
    /// The access to `address` is aligned, and in the RAM.
    fn in_ram(&mut self, address: Reg, align: u32) {
        let ram = Extent::Page {
            shift: self.shift,
            align,
            page: Page::Number(0),
            scratch: T,
        };
        self.mem_guard(address, ram, self.retry());
    }
    /// A direct jump to a guest address, to be resolved.
    fn edge(&mut self, to: u32) {
        self.edges.push((self.code.len(), to));
        self.code.push(Word::UNRESOLVED);
    }
    fn charge(&mut self, n: u32) {
        self.addi(LEFT, LEFT, (n * self.scale).wrapping_neg());
    }
    fn header(&mut self) {
        self.addi(SP, SP, -48);
        for (slot, r) in slots(0).zip(SAVE) {
            self.sw(r, SP, slot);
        }
        for (i, r) in GUEST.iter().take(15) {
            self.lw(r, FRAME, i * 4);
        }
        for (r, slot) in STATE {
            self.lw(r, FRAME, slot);
        }
        self.dispatch = self.code.len();
        self.add(B, BASE, A);
        self.lw(B, B, 8);
        self.add(B, BASE, B);
        self.jump_register(B);
        // Missing table entries arrive with the offset still in A.
        let missing = self.code.len();
        for entry in 0..self.code.entries() {
            self.code.set_entry(entry, Some(missing));
        }
        if self.base != 0 {
            self.li(B, self.base);
            self.add(A, A, B);
        }
        self.exit = self.code.len();
        for (i, r) in GUEST.iter().take(15) {
            self.sw(r, FRAME, i * 4);
        }
        for (r, slot) in STATE {
            self.sw(r, FRAME, slot);
        }
        for (slot, r) in slots(0).zip(SAVE) {
            self.lw(r, SP, slot);
        }
        self.addi(SP, SP, 48);
        self.ret();
    }
    pub(super) fn build(
        mem: &'a [u8],
        pages: &'a [u8],
        precise: &[bool],
        ram: usize,
        rom: bool,
        scale: u32,
    ) -> Option<(u32, Linked)> {
        let last = pages.iter().rposition(|p| matches!(*p, 1 | 2))?;
        let size = ((last + 1) << PAGE).min(mem.len()) & !3;
        let size = u32::try_from(size).ok()?;
        // The interpreter goes on alone with what cannot be translated.
        let compiled = Self::translate(mem, pages, precise, ram, rom, scale, size).ok()?;
        let bounds = Bounds {
            text: size,
            bank: ram,
            window_bytes: 0,
            rom_bytes: ram >> PAGE,
            cpu: "ARM26",
        };
        Some((size, compiled.image(bounds).publish()?))
    }
    fn translate(
        mem: &'a [u8],
        pages: &'a [u8],
        precise: &[bool],
        ram: usize,
        rom: bool,
        scale: u32,
        size: u32,
    ) -> Result<Compiled, Error> {
        let mut c = Self {
            pages,
            mem,
            code: Code::with_capacity(index(size), 512)?,
            edges: Vec::new(),
            guards: Vec::new(),
            exit: 0,
            dispatch: 0,
            base: if rom { ROM } else { 0 },
            size,
            shift: ram.trailing_zeros(),
            scale,
            pc: 0,
            prepaid: 0,
        };
        c.header();
        let targets = c.targets()?;
        let mut last = None;
        for ((start, p), &precise) in (0..).step_by(1 << PAGE).zip(pages).zip(precise) {
            if *p == 0 || *p == MIXED {
                continue;
            }
            if let Some(prev) = last
                && prev != c.base + start
            {
                c.finish(prev);
            }
            let limit = size.min(start + (1 << PAGE));
            c.page(start, limit, rom || precise, &targets)?;
            last = Some(c.base + limit);
        }
        c.finish(last.ok_or(Error::NothingSelected)?);
        c.linked()
    }
    /// The places that a direct branch goes to. They start blocks, even when
    /// discovered later. Each page also has cold entry points for indirect
    /// jumps. The ROM has no blocks.
    fn targets(&self) -> Result<Vec<bool>, Error> {
        let mut targets = Vec::new();
        targets.try_reserve_exact(index(self.size))?;
        targets.resize(index(self.size), false);
        if self.base == ROM {
            return Ok(targets);
        }
        for (start, p) in (0..).step_by(1 << PAGE).zip(self.pages) {
            if !matches!(*p, 1 | 2) {
                continue;
            }
            for offset in (start..self.size.min(start + (1 << PAGE))).step_by(4) {
                let w = word(self.mem, offset);
                let dest = (offset + 8).wrapping_add(w << 2) & PC;
                if w >> 25 & 7 == 5 && dest < self.size {
                    targets[index(dest)] = true;
                }
            }
        }
        Ok(targets)
    }
    /// The code of a page, each instruction a block of its own if they are to
    /// be `precise`.
    fn page(
        &mut self,
        start: u32,
        limit: u32,
        precise: bool,
        targets: &[bool],
    ) -> Result<(), Error> {
        self.code.reserve(4096)?;
        self.edges.try_reserve(64)?;
        self.guards.try_reserve(256)?;
        // The entry, the clocks still to pay and the code of each.
        let mut interior = Vec::new();
        let mut offset = start;
        while offset < limit {
            self.pc = self.base + offset;
            self.code.set_entry(index(offset), Some(self.code.len()));
            // One signed budget test for a fixed-cost prefix and
            // its last instruction. The latter can branch or take
            // a variable number of cycles as long as it can start.
            let mut end = offset;
            if !precise {
                while end + 4 < limit && end - offset < 28 && !targets[index(end) + 1] {
                    let Some(cost) = prefix_cost(word(self.mem, end)) else {
                        break;
                    };
                    self.prepaid += cost;
                    end += 4;
                }
            }
            if self.prepaid != 0 {
                self.charge(self.prepaid);
            }
            self.guard(Test::Lt, ZERO, LEFT);
            let first = offset;
            while offset <= end {
                if offset != first {
                    interior.push((index(offset), self.prepaid, self.code.len()));
                }
                self.pc = self.base + offset;
                self.instruction(word(self.mem, offset));
                self.exits(false);
                offset += 4;
            }
            debug_assert_eq!(self.prepaid, 0);
            let size = self.code.image_words(HEADER);
            if size >= 258_000 {
                return Err(Error::TooLong(size));
            }
        }
        self.exits(true);
        self.suffixes(&interior);
        Ok(())
    }
    // Indirect branches and interpreter retries may land in
    // the middle of a block. Enter with only the suffix prepaid.
    fn suffixes(&mut self, interior: &[(usize, u32, usize)]) {
        if interior.is_empty() {
            return;
        }
        let over = self.code.hole();
        let short = self.code.len();
        self.jump_to(self.exit);
        for &(entry, clocks, body) in interior {
            self.code.set_entry(entry, Some(self.code.len()));
            if clocks == 0 {
                self.branch_to(Test::Ge, ZERO, LEFT, short);
            } else {
                self.addi(T, LEFT, clocks.wrapping_neg());
                self.branch_to(Test::Ge, ZERO, T, short);
                self.mov(LEFT, T);
            }
            self.jump_to(body);
        }
        self.code.jump_here(over);
    }
    fn linked(mut self) -> Result<Compiled, Error> {
        for (at, target) in std::mem::take(&mut self.edges) {
            let entry = index(target.wrapping_sub(self.base));
            let to = self.code.entry(entry).ok_or(Error::Entry(entry))?;
            self.code.set_jump(at, to);
        }
        let layout = Layout {
            header: HEADER,
            stride: 4,
            pc: Some(A),
            scratch: B,
            dispatch: self.dispatch,
            exit: self.exit,
        };
        let seed = if self.base != ROM && self.size <= 65536 {
            Seed::new(&self.code, layout)
        } else {
            None
        };
        let binary = rv32::compacted(self.code, HEADER)?;
        Ok(Compiled { binary, seed })
    }
    // Return the RV branch that skips the instruction when its condition fails.
    fn condition(&mut self, cond: u32) -> (Test, Reg, Reg) {
        let (skip, a, b) = match cond >> 1 {
            0 => (Test::Ne, NZ, ZERO),
            1 => (Test::Eq, CY, ZERO),
            2 => (Test::Ge, NZ, ZERO),
            3 => (Test::Eq, OV, ZERO),
            4 => {
                self.snez(A, NZ);
                self.and(A, A, CY);
                (Test::Eq, A, ZERO)
            }
            5 => {
                self.srli(A, NZ, 31);
                (Test::Ne, A, OV)
            }
            6 => {
                self.srli(A, NZ, 31);
                self.xor(A, A, OV);
                self.seqz(B, NZ);
                self.or(A, A, B);
                (Test::Ne, A, ZERO)
            }
            _ => (Test::Eq, ZERO, ZERO),
        };
        (skip.when(cond & 1 == 0), a, b)
    }
    fn instruction(&mut self, w: u32) {
        let cond = w >> 28;

        #[cfg(feature = "arm-jit-check")]
        {
            self.lw(T, FRAME, 72);
            self.addi(T, T, 1);
            self.sw(T, FRAME, 72);
        }
        if cond == 15 {
            self.charge(1);
            return;
        }
        let skip = if cond == 14 {
            None
        } else {
            let branch = self.condition(cond);
            Some((self.code.hole(), branch))
        };

        let start = self.code.len();
        let guards = self.guards.len();
        let cost = match w >> 25 & 7 {
            0 if w & 0x0fc0_00f0 == 0x90 => self.multiply(w),
            0 | 1 => self.alu(w),
            2 | 3 => self.transfer(w),
            4 => self.multiple(w),
            5 => {
                if w & 0x1000000 != 0 {
                    self.link();
                }
                self.charge(3);
                let dest = (self.pc + 8).wrapping_add(w << 2) & PC;
                let offset = dest.wrapping_sub(self.base);
                if offset < self.size {
                    if !matches!(self.pages[page_of(offset)], 1 | 2) {
                        self.li(A, offset);
                    }
                    self.edge(dest);
                } else {
                    self.finish(dest);
                }
                Some(0)
            }
            _ => None,
        };
        let cost = cost.unwrap_or_else(|| {
            // Discard any guard sites in the abandoned instruction too.
            self.code.truncate(start);
            self.guards.truncate(guards);
            self.recover(self.retry());
            0
        });
        if self.prepaid != 0 {
            self.prepaid -=
                prefix_cost(w).expect("a prefix should only hold instructions of a fixed cost");
            if let Some((hole, (test, a, b))) = skip {
                self.code.branch_here(hole, test, a, b);
            }
            return;
        }
        if cost != 0 {
            let n = cost - u32::from(skip.is_some());
            if n != 0 {
                self.charge(n);
            }
        }
        if let Some((hole, (test, a, b))) = skip {
            self.code.branch_here(hole, test, a, b);
            self.charge(1);
        }
    }
    fn link(&mut self) {
        self.status_word(GUEST.at(14), self.pc + 4);
    }
    fn status_word(&mut self, d: Reg, pc: u32) {
        self.li(d, pc);
        self.lw(T, FRAME, 60);
        self.or(d, d, T);
        self.srli(T, NZ, 31);
        self.seqz(B, NZ);
        for r in [B, CY, OV] {
            self.sh1add(T, T, r);
        }
        self.slli(T, T, 28);
        self.or(d, d, T);
    }
    fn indirect(&mut self, src: Reg, cost: u32) {
        self.charge(cost);
        self.slli(A, src, 6);
        self.srli(A, A, 8);
        self.slli(A, A, 2);
        if self.base != 0 {
            self.li(B, self.base);
            self.sub(D, A, B);
        } else {
            self.mov(D, A);
        }
        self.li(B, self.size);
        self.skip(Test::Ltu, D, B, 1);
        self.jump_to(self.exit);
        self.mov(A, D);
        self.jump_to(self.dispatch);
    }
    fn shift(&mut self, w: u32, d: Reg) -> Option<Reg> {
        if w & 16 != 0 || w & 15 == 15 {
            return None;
        }
        let x = GUEST.at(w);
        let n = w >> 7 & 31;
        match (w >> 5 & 3, n) {
            (0, 0) => return Some(x),
            (0, _) => self.slli(d, x, n),
            (1, 0) => return Some(ZERO),
            (1, _) => self.srli(d, x, n),
            (2, _) => self.srai(d, x, if n == 0 { 31 } else { n }),
            (_, 0) => {
                self.srli(d, x, 1);
                self.slli(T, CY, 31);
                self.or(d, d, T);
            }
            _ => self.rori(d, x, n),
        }
        Some(d)
    }
    fn multiply(&mut self, w: u32) -> Option<u32> {
        let rd = w >> 16 & 15;
        if rd == 15 || w & 15 == 15 || w >> 8 & 15 == 15 || w >> 12 & 15 == 15 {
            return None;
        }
        let rs = GUEST.at(w >> 8);
        // ARM2 early termination consumes one iteration per two bits.
        self.clz(A, rs);
        self.srli(A, A, 1);
        self.li(B, 15);
        self.minu(A, A, B);
        if self.scale > 1 {
            self.li(B, self.scale);
            self.mul(A, A, B);
        }
        self.add(LEFT, LEFT, A);
        self.mul(D, GUEST.at(w), rs);
        if w & 0x200000 != 0 {
            self.add(D, D, GUEST.at(w >> 12));
        }
        self.mov(GUEST.at(rd), D);
        if w & 0x100000 != 0 {
            self.mov(NZ, D);
        }
        Some(17)
    }
    fn valid_status(&mut self, r: Reg) {
        self.srli(T, r, 30);
        self.addi(T, T, -3);
        self.guard(Test::Ne, T, ZERO);
    }
    fn user(&mut self) {
        self.lw(T, FRAME, 60);
        self.andi(T, T, 3);
        self.guard(Test::Eq, T, ZERO);
    }
    fn restore(&mut self) {
        // A user-mode return only restores NZCV. Interrupt returns and
        // changes of register bank stay on the exception path.
        self.srli(NZ, D, 30);
        self.addi(NZ, NZ, -1);
        self.sub(NZ, ZERO, NZ);
        self.bexti(CY, D, 29);
        self.bexti(OV, D, 28);
    }
    fn alu(&mut self, w: u32) -> Option<u32> {
        if w & 0x0fff_fff0 == 0x01b0_f000 && w & 15 != 15 {
            self.user();
            self.valid_status(GUEST.at(w));
            self.mov(D, GUEST.at(w));
            self.restore();
            self.indirect(D, 3);
            return Some(0);
        }
        let rn = w >> 16 & 15;
        let rd = w >> 12 & 15;
        let op = w >> 21 & 15;
        let s = w & 0x100000 != 0;
        if s && rd == 15 || matches!(op, 5..=7) || !s && (8..=11).contains(&op) {
            return None;
        }
        let a = if rn == 15 {
            self.li(A, self.pc + 8);
            A
        } else {
            GUEST.at(rn)
        };
        let d = if s {
            NZ
        } else if rd == 15 {
            D
        } else {
            GUEST.at(rd)
        };
        if op == 10 && w & 0x0200_00ff == 0x0200_0000 {
            // CMP Rn,#0 cannot overflow or borrow.
            self.mov(NZ, a);
            self.li(CY, 1);
            self.li(OV, 0);
            return Some(1);
        }
        if w & 0x2000000 != 0 && !s && rd != 15 && self.short_immediate(w, d, a) {
            return Some(1);
        }
        let b = self.second_operand(w)?;
        match op {
            0 | 8 => self.and(d, a, b),
            1 | 9 => self.xor(d, a, b),
            3 => self.sum(d, b, a, false, s),
            2 | 4 | 10 | 11 => self.sum(d, a, b, matches!(op, 4 | 11), s),
            12 => self.or(d, a, b),
            13 => self.mov(d, b),
            14 => self.andn(d, a, b),
            15 => self.not(d, b),
            _ => return None,
        }
        if s {
            self.mov(NZ, d);
            if !(8..=11).contains(&op) {
                self.mov(GUEST.at(rd), d);
            }
        }
        let cost = 1 + u32::from(w & 0x2000010 == 16);
        if rd == 15 {
            self.indirect(d, cost + 2);
            Some(0)
        } else {
            Some(cost)
        }
    }
    /// Rotated immediates often fit the signed RV32 I field. Whether this one
    /// did, and the instruction is written.
    fn short_immediate(&mut self, w: u32, d: Reg, a: Reg) -> bool {
        let op = w >> 21 & 15;
        let value = (w & 255).rotate_right(w >> 7 & 30);
        if op == 13 || op == 15 {
            self.li(d, if op == 13 { value } else { !value });
            return true;
        }
        let (short, value) = match op {
            0 => (AluImm::Andi, value),
            14 => (AluImm::Andi, !value),
            1 => (AluImm::Xori, value),
            2 => (AluImm::Addi, value.wrapping_neg()),
            4 => (AluImm::Addi, value),
            12 => (AluImm::Ori, value),
            _ => return false,
        };
        if !Imm::fits(value) {
            return false;
        }
        self.op_imm(short, d, a, value);
        true
    }
    /// The second operand of an operation, in B if it is not a register's own
    /// value. Its carry goes to the flag if a logical operation sets them.
    fn second_operand(&mut self, w: u32) -> Option<Reg> {
        let sets_carry = w & 0x100000 != 0 && matches!(w >> 21 & 15, 0 | 1 | 8 | 9 | 12..=15);
        if w & 0x2000010 == 16 {
            let by_pc = w & 15 == 15 || w >> 8 & 15 == 15 || w >> 16 & 15 == 15;
            if w & 128 != 0 || by_pc || sets_carry {
                return None;
            }
            self.andi(T, GUEST.at(w >> 8), 255);
            let mode = w >> 5 & 3;
            if mode != 3 {
                self.sltiu(B, T, 32);
                self.guard(Test::Ne, B, ZERO);
            }
            let shift = match mode {
                0 => Alu::Sll,
                1 => Alu::Srl,
                2 => Alu::Sra,
                _ => Alu::Ror,
            };
            self.op(shift, B, GUEST.at(w), T);
            return Some(B);
        }
        if w & 0x2000000 != 0 {
            let rotate = w >> 7 & 30;
            let v = (w & 255).rotate_right(rotate);
            if sets_carry && rotate != 0 {
                self.li(CY, v >> 31);
            }
            if v == 0 {
                return Some(ZERO);
            }
            self.li(B, v);
            return Some(B);
        }
        let value = self.shift(w, B)?;
        if sets_carry && w & 0xff0 != 0 {
            let n = w >> 7 & 31;
            let bit = if w & 0x60 == 0 {
                32 - n
            } else if w & 0x60 == 0x60 && n == 0 {
                0
            } else {
                n.wrapping_sub(1) & 31
            };
            self.bexti(CY, GUEST.at(w), bit);
        }
        Some(value)
    }
    /// The sum or the difference of `x` and `y`, with its flags if `s` is set.
    fn sum(&mut self, d: Reg, x: Reg, y: Reg, add: bool, s: bool) {
        self.op(if add { Alu::Add } else { Alu::Sub }, d, x, y);
        if !s {
            return;
        }
        if add {
            self.sltu(CY, d, x);
        } else {
            self.sltu(CY, x, y);
            self.xori(CY, CY, 1);
        }
        self.xor(T, x, y);
        self.xor(OV, x, d);
        self.op(if add { Alu::Andn } else { Alu::And }, OV, OV, T);
        self.srli(OV, OV, 31);
    }
    fn allowed_store(&mut self, address: Reg) {
        self.srli(T, address, PAGE);
        self.add(T, T, MAP);
        self.lbu(T, T, 0);
        self.guard(Test::Eq, T, ZERO);
    }
    fn address(&mut self, byte: bool, load: bool, bytes: u32) {
        // Fold word alignment into the range test with RORI. Unaligned
        // ARM word loads rotate on the reference path.
        self.in_ram(A, if byte { 0 } else { 2 });
        if !load {
            self.allowed_store(A);
        }
        if bytes > 4 {
            self.addi(B, A, bytes - 4);
            self.in_ram(B, 0);
            if !load {
                self.allowed_store(B);
            }
        }
        self.add(A, A, RAM);
    }
    fn transfer(&mut self, w: u32) -> Option<u32> {
        let rn = w >> 16 & 15;
        let rd = w >> 12 & 15;
        let load = w & 0x100000 != 0;
        let pre = w & 0x1000000 != 0;
        let writeback = !pre || w & 0x200000 != 0;
        let byte = w & 0x400000 != 0;
        if writeback && rn == 15 || !load && rd == 15 {
            return None;
        }
        if rn == 15
            && !writeback
            && load
            && w & 0x2000000 == 0
            && let Some(cost) = self.literal(w)
        {
            return Some(cost);
        }
        let base = if rn == 15 {
            self.li(A, self.pc + 8);
            A
        } else {
            GUEST.at(rn)
        };
        self.offset_address(w, if writeback { D } else { A }, base)?;
        if writeback {
            self.mov(A, if pre { D } else { base });
        }
        if self.shift == 20 && rn == 12 && byte && rd != 15 {
            let back = writeback.then(|| GUEST.at(rn));
            return Some(self.latch_or_ram(GUEST.at(rd), load, back));
        }
        self.address(byte, load, 4);
        if load {
            if writeback {
                self.mov(GUEST.at(rn), D);
            }
            let width = if byte { Load::Lbu } else { Load::Lw };
            self.op_load(width, if rd == 15 { D } else { GUEST.at(rd) }, A, 0);
            if rd == 15 {
                self.indirect(D, 5);
                Some(0)
            } else {
                Some(3)
            }
        } else {
            let width = if byte { Store::Sb } else { Store::Sw };
            self.op_store(width, GUEST.at(rd), A, 0);
            if writeback {
                self.mov(GUEST.at(rn), D);
            }
            Some(2)
        }
    }
    /// A load from a place that the instruction knows. Only fold literals inside
    /// immutable ROM. RAM literals can be patched between calls even when the
    /// load instruction is unchanged.
    fn literal(&mut self, w: u32) -> Option<u32> {
        if self.base != ROM {
            return None;
        }
        let off = w & 4095;
        let address = if w & 0x800000 != 0 {
            self.pc + 8 + off
        } else {
            self.pc + 8 - off
        };
        let offset = address.checked_sub(ROM)?;
        if offset as usize >= self.mem.len() {
            return None;
        }
        let value = word(self.mem, offset).rotate_right((address & 3) * 8);
        let value = if w & 0x400000 != 0 {
            value & 255
        } else {
            value
        };
        let rd = w >> 12 & 15;
        if rd != 15 {
            self.li(GUEST.at(rd), value);
            return Some(3);
        }
        self.charge(5);
        let dest = value & PC;
        let offset = dest.wrapping_sub(self.base);
        if offset < self.size && matches!(self.pages[page_of(offset)], 1 | 2) {
            self.edge(dest);
        } else {
            self.finish(dest);
        }
        Some(0)
    }
    /// The base and the offset of an access.
    fn offset_address(&mut self, w: u32, dest: Reg, base: Reg) -> Option<()> {
        let up = w & 0x800000 != 0;
        let off = if w & 0x2000000 != 0 {
            self.shift(w, B)?
        } else {
            let off = w & 4095;
            if off < 2048 {
                self.addi(dest, base, if up { off } else { off.wrapping_neg() });
                return Some(());
            }
            self.li(B, off);
            B
        };
        self.op(if up { Alu::Add } else { Alu::Sub }, dest, base, off);
        Some(())
    }
    // ChessMachine data is mirrored every four bytes. The ARM
    // increments IP between reads as it refreshes the DRAM.
    // No host access is possible inside this call. Keep the output
    // in bit 1 of the frame until the slice returns to the host.
    fn latch_or_ram(&mut self, rd: Reg, load: bool, back: Option<Reg>) -> u32 {
        self.rori(T, A, 2);
        self.srli(T, T, 20);
        self.addi(T, T, -1);
        let to_ram = self.code.hole();
        if load {
            if let Some(rn) = back {
                self.mov(rn, D);
            }
            self.lw(rd, FRAME, 88);
            self.andi(rd, rd, 0x81);
        } else {
            self.andi(T, rd, 1);
            self.lw(B, FRAME, 88);
            self.andi(B, B, 0x81);
            self.sh1add(T, T, B);
            self.sw(T, FRAME, 88);
            if let Some(rn) = back {
                self.mov(rn, D);
            }
        }
        let done = self.code.hole();
        self.code.branch_here(to_ram, Test::Ne, T, ZERO);
        self.address(true, load, 4);
        if !load {
            self.sb(rd, A, 0);
        }
        if let Some(rn) = back {
            self.mov(rn, D);
        }
        if load {
            self.lbu(rd, A, 0);
        }
        self.code.jump_here(done);
        if load { 3 } else { 2 }
    }
    fn multiple(&mut self, w: u32) -> Option<u32> {
        let rn = w >> 16 & 15;
        let load = w & 0x100000 != 0;
        let mut list = w & 65535;
        let writeback = w & 0x200000 != 0;
        let status = w & 0x400000 != 0;
        if status && load && list & 0x8000 != 0 {
            self.user();
        } else if status {
            return None;
        }
        if list == 0 || rn == 15 || writeback && list >> rn & 1 != 0 {
            return None;
        }
        let count = list.count_ones();
        let up = w & 0x800000 != 0;
        let delta = if up {
            count * 4
        } else {
            (count * 4).wrapping_neg()
        };
        let start = if up { 0 } else { delta };
        let off = start.wrapping_add(if up == (w & 0x1000000 != 0) { 4 } else { 0 });
        self.addi(A, GUEST.at(rn), off);
        self.address(false, load, count * 4);
        if status {
            self.lw(D, A, count * 4 - 4);
            self.valid_status(D);
        }
        if writeback {
            self.addi(GUEST.at(rn), GUEST.at(rn), delta);
        }
        let cost = count + 1 + u32::from(load);
        let mut pos = 0;
        while list != 0 {
            let i = list.trailing_zeros();
            list &= list - 1;
            if i == 15 && !load {
                self.status_word(D, self.pc + 12);
                self.sw(D, A, pos);
                break;
            }
            if i == 15 {
                self.lw(D, A, pos);
                if status {
                    self.restore();
                }
                self.indirect(D, cost + 2);
                return Some(0);
            }
            if load {
                self.lw(GUEST.at(i), A, pos);
            } else {
                self.sw(GUEST.at(i), A, pos);
            }
            pos += 4;
        }
        Some(cost)
    }
}
