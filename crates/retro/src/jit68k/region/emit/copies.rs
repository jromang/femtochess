//! Runs of the same move, and several registers at once: one check for all.
use super::{
    A, BASE, BIASED, Builder, CV, D, EA, Emitter, Extent, GUEST, Hole, LEFT, NZ, PAGE, RAM, Reg, T,
    Test, V, Vector, ZERO, signed_half,
};
use crate::jit68k::Target;

impl Builder<'_> {
    // MOVEQ #n,Dc / repeated MOVE.L (As)+,(Ad)+ / DBRA Dc,back.
    // Only the entry through MOVEQ has a known trip count. The normal
    // second pass still supplies independent labels inside the loop.
    pub(super) fn copy_loop(&mut self, op: u32) -> bool {
        let count = (op & 255) + 1;
        if !(2..=16).contains(&count) {
            return false;
        }
        let Some(mov) = self.peek(self.pc + 2) else {
            return false;
        };
        let src = A.at(mov);
        let dst = A.at(mov >> 9);
        if mov & 0xf1f8 != 0x20d8
            || src == dst
            || [src, dst].iter().any(|&r| r == PAGE || r == A.at(6))
        {
            return false;
        }
        let moves = (1..=16).take_while(|k| self.peek(self.pc + 2 * k) == Some(mov));
        let n = moves.last().unwrap_or(0);
        let branch = self.pc + 2 + 2 * n;
        let back = (2 * (n + 1)).wrapping_neg() & 0xffff;
        let clocks = 4 + count * (12 * n + 8);
        if self.peek(branch) != Some(0x51c8 | op >> 9 & 7)
            || self.peek(branch + 2) != Some(back)
            || clocks > 2048
        {
            return false;
        }
        let counter = D.at(op >> 9);
        // Check the whole transfer before touching RAM. Keep the original
        // load/store order, including for overlapping copies. The last DBRA
        // may cross the deadline, but must start strictly before it.
        self.copy_bounds(src, dst, 4 * n * count, clocks - 8);
        // Only the copy of 256 bytes is worth the vector unit.
        let vector =
            self.has_recorded_order() && self.target == Target::P4 && (n, count) == (16, 4);
        let done = vector.then(|| self.vector_copy(counter));
        // Without it, or for spans that it cannot copy, a word at a time. The
        // guest registers and clocks below use the original trip count.
        let (chunk, rounds) = if vector { (4, 16) } else { (n, count) };
        self.li(counter, rounds);
        let top = self.code.len();
        self.copy_words(chunk, if vector { 0 } else { 2048 });
        self.addi(EA, EA, 4 * chunk);
        self.addi(V, V, 4 * chunk);
        self.copy_back_edge(counter, top);
        if let Some(done) = done {
            self.code.jump_here(done);
        }
        self.li(counter, 65535);
        self.copy_result(src, dst, 4 * n * count);
        self.steps(1 + count * (n + 1));
        self.addi(LEFT, LEFT, clocks.wrapping_neg());
        self.next = self.pc + 6 + n * 2;
        true
    }

    fn unbias_copy(&mut self) {
        // Make the word offsets encodable by C.LW and C.SW.
        self.addi(EA, EA, -2048);
        self.addi(V, V, -2048);
    }

    fn copy_back_edge(&mut self, counter: Reg, top: usize) {
        self.addi(counter, counter, -1);
        self.branch_to(Test::Ne, counter, ZERO, top);
    }

    // 256 bytes through the vector unit, if both ends are aligned for it and
    // the spans are apart: never depend on forwarding between vector stores
    // and subsequent vector or scalar loads. Otherwise falls through to the
    // copy that follows, over which the jump that is left out goes.
    fn vector_copy(&mut self, counter: Reg) -> Hole {
        const SPAN: u32 = 256;
        const CHUNK: u32 = 128;
        self.or(T, EA, V);
        self.andi(T, T, 15);
        // Unsigned (dst - src + span - 1) < 2*span - 1 covers
        // overlap in either direction, including identical pointers.
        self.sub(NZ, V, EA);
        self.addi(NZ, NZ, SPAN - 1);
        self.sltiu(NZ, NZ, 2 * SPAN - 1);
        self.or(T, T, NZ);
        let scalar = self.code.hole();
        // The common bias is a multiple of 16 and cancels in the distance
        // check.
        self.unbias_copy();
        self.li(counter, SPAN / CHUNK);
        // The final source word is unchanged across this transfer.
        self.lw(T, EA, SPAN - 4);
        let top = self.code.len();
        for _ in 0..CHUNK / 16 {
            self.vector_load(Vector::Q0);
            self.vector_store(Vector::Q0);
        }
        self.copy_back_edge(counter, top);
        let done = self.code.hole();
        self.code.branch_here(scalar, Test::Ne, T, ZERO);
        self.unbias_copy();
        done
    }

    fn copy_bounds(&mut self, src: Reg, dst: Reg, span: u32, before_last: u32) {
        self.li(T, before_last);
        self.require(Test::Lt, T, LEFT);
        self.sub(EA, src, BASE);
        self.sub(V, dst, BASE);
        self.or(T, EA, V);
        self.require_aligned(T, 2, T);
        let inside = Extent::AtMost {
            last: 0x8000 - span,
            scratch: T,
        };
        self.require_in(EA, inside);
        // The same bound for the destination, which is not in the text.
        self.require(Test::Geu, T, V);
        let data = Extent::Outside {
            shift: 14,
            first: 0,
            count: 1,
            scratch: T,
        };
        self.require_in(V, data);
        self.add(EA, EA, RAM);
        self.add(V, V, RAM);
    }

    // Interleaving preserves the guest's order even for overlapping ranges.
    fn copy_words(&mut self, n: u32, bias: u32) {
        for at in 0..n {
            let off = (at * 4).wrapping_sub(bias);
            self.lw(T, EA, off);
            self.sw(T, V, off);
        }
    }

    fn copy_result(&mut self, src: Reg, dst: Reg, span: u32) {
        self.addi(src, src, span);
        self.addi(dst, dst, span);
        self.rev8(NZ, T);
        self.mov(CV, ZERO);
    }

    pub(super) fn copies(&mut self, src: Reg, dst: Reg, n: u32) {
        self.copy_bounds(src, dst, 4 * n, 12 * (n - 1));
        self.copy_words(n, if self.anchor.is_some() { 2048 } else { 0 });
        self.copy_result(src, dst, 4 * n);
        self.steps(n);
        self.addi(LEFT, LEFT, (n * 12).wrapping_neg());
        self.next = self.pc + n * 2;
    }

    // Save and restore a set of registers with a single range check.
    // Exclude A7 in stack masks because the two engine generations
    // differ when predecrement aliases the base register.
    pub(super) fn movem(&mut self, op: u32) -> Option<()> {
        let pop = op & 0x400 != 0;
        let displaced = op & 56 == 40;
        let mask = self.fetch()?;
        let n = mask.count_ones();
        if n == 0
            || !displaced && mask & (if pop { 0x8000 } else { 1 }) != 0
            || self.classic.is_none() && self.text.len() != 0x4000
        {
            return None;
        }
        let span = n * 4;
        let sp = A.at(7);
        let (lo, len) = if let Some(map) = self.classic {
            (0, map.ram)
        } else {
            (0x4000, 0x4000)
        };
        if displaced {
            let disp = signed_half(self.fetch()?);
            self.li(T, self.ram_base.wrapping_add_signed(-disp));
            self.sub(EA, A.at(op), T);
        } else {
            self.li(T, self.ram_base + lo + if pop { 0 } else { span });
            self.sub(EA, sp, T);
        }
        // A 68000 interrupt stacks six bytes before saving registers.
        // Its stack may be word-aligned even when the data are longs.
        let halves = displaced || self.classic.is_some();
        self.require_aligned(EA, if halves { 1 } else { 2 }, T);
        // The extra 68000 read after a restore must also stay in RAM.
        let extra = if pop && self.classic.is_some() { 2 } else { 0 };
        let inside = Extent::AtMost {
            last: len - span - extra,
            scratch: T,
        };
        self.require_in(EA, inside);
        self.add(EA, EA, RAM);
        if lo != 0 {
            self.li(T, lo);
            self.add(EA, EA, T);
        }
        let mut off = if self.anchor.is_some() { BIASED } else { 0 };
        for (r, reg) in GUEST.iter() {
            if mask & (1 << if pop || displaced { r } else { 15 - r }) == 0 {
                continue;
            }
            if pop {
                if halves {
                    self.lhu(T, EA, off);
                    self.lhu(V, EA, off + 2);
                    self.slli(V, V, 16);
                    self.or(T, T, V);
                } else {
                    self.lw(T, EA, off);
                }
                self.rev8(reg, T);
            } else {
                self.rev8(T, reg);
                if halves {
                    self.sh(T, EA, off);
                    self.srli(T, T, 16);
                    self.sh(T, EA, off + 2);
                } else {
                    self.sw(T, EA, off);
                }
            }
            off = off.wrapping_add(4);
        }
        if !displaced {
            self.addi(sp, sp, if pop { span } else { span.wrapping_neg() });
        }
        self.cost += if self.classic.is_some() {
            8 * n + 4 * u32::from(pop)
        } else {
            4 * n
        };
        Some(())
    }
}
