//! H8S/2000 advanced-mode lowering. Bus guards always precede the first
//! change to guest state, including predecrement and postincrement.
use super::{
    A, Alu, Builder, C, Constant, Emitter, Extent, H, Hole, Imm, LEFT, Load, N, PC, Page, R, RAM,
    REG, ROM, Reg, SideExits, T, Test, U, V, W, X, Y, Z, ZERO, index,
};
use crate::cpu::h8s::Width::{self, Byte, Long, Word};
use crate::rv32::{signed_byte, signed_half};

impl<const ADV: bool> Builder<'_, ADV> {
    fn get_er(&mut self, out: Reg, w: Width, n: u32) {
        let s = REG.at(n);
        match w {
            Byte => self.byte(out, n),
            Word if n & 8 != 0 => self.srli(out, s, 16),
            Word => self.zx(out, s, true),
            Long => self.mov(out, s),
        }
    }
    fn put_er(&mut self, w: Width, n: u32) {
        let d = REG.at(n);
        match w {
            Byte => self.put(n),
            Word => {
                if n & 8 != 0 {
                    self.zx(d, d, true);
                    self.slli(T, R, 16);
                    self.or(d, d, T);
                } else {
                    self.zx(T, d, true);
                    self.sub(d, d, T);
                    self.or(d, d, R);
                }
            }
            Long => self.mov(d, R),
        }
    }
    fn set_nz(&mut self, w: Width) {
        if w == Long {
            self.mov(N, R);
            self.mov(Z, R);
            self.mov(V, ZERO);
        } else {
            self.nz(R, w == Word);
        }
    }
    fn mask_pc(&mut self, src: Reg) {
        self.slli(PC, src, 8);
        self.srli(PC, PC, 8);
    }
    fn offset(&mut self, d: Reg, s: Reg, k: impl Constant) {
        if Imm::fits(k) {
            self.addi(d, s, k);
        } else {
            self.li(T, k);
            self.add(d, s, T);
        }
    }
    // A longword is only two-byte aligned on this bus.
    fn ram_er(&mut self, base: Reg, off: u32, w: Width, store: bool) {
        if w != Long {
            return self.ram(base, off, store, w == Word);
        }
        if store {
            self.rev8(T, R);
            self.sh(T, base, off);
            self.srli(T, T, 16);
            self.sh(T, base, off + 2);
        } else {
            self.lhu(R, base, off);
            self.lhu(T, base, off + 2);
            self.slli(T, T, 16);
            self.or(R, R, T);
            self.rev8(R, R);
        }
    }
    // Mask after address arithmetic. The unsigned check includes the
    // last word of a long transfer, so a crossing returns to the bus.
    fn bus(&mut self, base: Reg, disp: impl Constant, w: Width, store: bool) {
        self.offset(A, base, disp);
        if w != Byte {
            self.andi(A, A, !1);
        }
        self.slli(A, A, 8);
        self.srli(A, A, 8);
        let done = (!store).then(|| self.rom_er(w));
        self.sub(U, A, W);
        let inside = if w == Long {
            Extent::Under { limit: T }
        } else {
            Extent::Page {
                shift: 13,
                align: 0,
                page: Page::Number(0),
                scratch: T,
            }
        };
        if w == Long {
            self.li(T, 8190);
        }
        self.mem_guard(U, inside, self.pc);
        self.add(U, RAM, U);
        self.ram_er(U, 0, w, store);
        if let Some(done) = done {
            self.code.jump_here(done);
        }
    }
    // Reads the ROM if the address A is there. The jump over the access to
    // the RAM, which follows, is left out.
    fn rom_er(&mut self, w: Width) -> Hole {
        if w == Long {
            self.li(T, 0x80000 - 2);
            self.sltu(T, A, T);
        } else {
            self.srli(T, A, 19);
        }
        let to_ram = self.code.hole();
        if w == Byte {
            self.xori(A, A, 1);
        }
        self.add(U, ROM, A);
        self.op_load(if w == Byte { Load::Lbu } else { Load::Lhu }, R, U, 0);
        if w == Long {
            self.slli(R, R, 16);
            self.lhu(T, U, 2);
            self.or(R, R, T);
        }
        let done = self.code.hole();
        let in_ram = if w == Long { Test::Eq } else { Test::Ne };
        self.code.branch_here(to_ram, in_ram, T, ZERO);
        done
    }
    fn absolute_er(&mut self, addr: u32, w: Width, store: bool) -> Option<()> {
        let a = addr & if w == Byte { 0xffffff } else { 0xfffffe };
        let off = a.wrapping_sub(0xffdc00);
        if off > 8192 - w.bits() / 8 {
            return None;
        }
        // Retain the interpreter's polling shortcut.
        if !store
            && w == Byte
            && self
                .rom
                .get(index(self.next))
                .is_some_and(|x| x & 0xf0ff == 0x40fa)
        {
            return None;
        }
        if off <= 2045 {
            self.ram_er(RAM, off, w, store);
        } else {
            self.offset(U, RAM, off);
            self.ram_er(U, 0, w, store);
        }
        Some(())
    }
    fn memory_er(&mut self, mut op: u32, mut n: u32, long: bool) -> Option<u32> {
        let mut clocks = if long { 4 } else { 2 };
        let base = REG.at(n >> 4);
        let indexed = op == 0x78;
        if indexed {
            if n & 15 != 0 || (!long && n >= 128) {
                return None;
            }
            let second = self.fetch()?;
            op = second >> 8;
            n = second & 255;
            if !matches!(op, 0x6a | 0x6b) || n & 0x70 != 0x20 {
                return None;
            }
            clocks += 1;
        }
        let w = if long {
            if op & 1 == 0 || n & 8 != 0 {
                return None;
            }
            Long
        } else if op & 1 == 0 {
            Byte
        } else {
            Word
        };
        let store = n >= 128;
        if store {
            self.get_er(R, w, n);
        }
        match op {
            0x68 | 0x69 => self.bus(base, 0, w, store),
            0x6a | 0x6b => {
                if n & 64 != 0 {
                    return None;
                }
                let wide = n & 32 != 0;
                let addr = if wide {
                    self.fetch()? << 16 | self.fetch()?
                } else {
                    signed_half(self.fetch()?).cast_unsigned()
                };
                let len = 1 + u32::from(wide);
                if n & 16 != 0 {
                    if op != 0x6a || n & 0x87 != 0 {
                        return None;
                    }
                    let ins = self.fetch()?;
                    let op = ins >> 8;
                    let modify = matches!(op, 0x60..=0x62 | 0x67 | 0x70..=0x72);
                    if ins & 15 != 0 || modify != (n & 8 != 0) {
                        return None;
                    }
                    self.absolute_er(addr, Byte, false)?;
                    self.bits_er(op, ins >> 4 & 15)?;
                    if modify {
                        self.absolute_er(addr, Byte, true)?;
                    }
                    return Some(len + 3 + u32::from(modify));
                }
                if indexed {
                    self.bus(base, addr, w, store);
                } else {
                    self.absolute_er(addr, w, store)?;
                }
                clocks += len;
            }
            0x6c | 0x6d => {
                let size = w.bits() / 8;
                let delta = if store { size.wrapping_neg() } else { size };
                self.bus(base, if store { delta } else { 0 }, w, store);
                self.addi(base, base, delta);
                clocks += 1;
            }
            0x6e | 0x6f => {
                let disp = signed_half(self.fetch()?);
                self.bus(base, disp, w, store);
                clocks += 1;
            }
            _ => return None,
        }
        self.set_nz(w);
        if !store {
            self.put_er(w, n);
        }
        Some(clocks)
    }
    fn control_er(&mut self, op: u32, n: u32) -> Option<()> {
        let mut clocks = 2;
        let dest = match op {
            0x54 if n == 0x70 => {
                self.bus(REG.at(7), 0, Long, false);
                self.addi(REG.at(7), REG.at(7), 4);
                self.mask_pc(R);
                clocks = 5;
                None
            }
            0x55 => Some(self.next.wrapping_add_signed(signed_byte(n))),
            0x58 | 0x5c if n == 0 || op == 0x58 && n & 15 == 0 => {
                let disp = signed_half(self.fetch()?);
                let target = self.next.wrapping_add_signed(disp) & 0xffffff;
                if op == 0x58 {
                    self.charge(3);
                    self.branch(n >> 4, target);
                    return Some(());
                }
                clocks = 3;
                Some(target)
            }
            0x59 | 0x5d if n & 0x8f == 0 => {
                self.mask_pc(REG.at(n >> 4));
                None
            }
            0x5a | 0x5e => {
                clocks = 3;
                Some(n << 16 | self.fetch()?)
            }
            _ => return None,
        };
        if op == 0x55 || op >= 0x5c {
            self.li(R, self.next);
            self.bus(REG.at(7), -4, Long, true);
            self.addi(REG.at(7), REG.at(7), -4);
            clocks += 2;
        }
        self.charge(clocks);
        if let Some(target) = dest {
            self.link(target & 0xffffff);
        } else {
            self.jump(self.dispatch);
        }
        Some(())
    }
    fn bits_er(&mut self, op: u32, h: u32) -> Option<()> {
        if !matches!(op, 0x60..=0x63 | 0x67 | 0x70..=0x77) || matches!(op, 0x70..=0x73) && h >= 8 {
            return None;
        }
        self.bit_op(op, h);
        Some(())
    }
    // X and Y are zero extended. Preserve the upper register aliases
    // even for carry propagation and destructive byte operations.
    fn math_er(&mut self, w: Width, sub: bool, extend: bool) {
        if w != Long {
            return self.math(w == Word, sub, extend);
        }
        if sub {
            self.sub(R, X, Y);
            self.sltu(C, X, Y);
        } else {
            self.add(R, X, Y);
            self.sltu(C, R, X);
        }
        self.mov(N, R);
        self.mov(Z, R);
        self.xor(T, X, Y);
        self.xor(U, T, R);
        self.bexti(H, U, 28);
        self.xor(U, X, R);
        self.op(if sub { Alu::And } else { Alu::Andn }, U, U, T);
        self.bexti(V, U, 31);
    }
    fn inc_er(&mut self, w: Width, n: u32, step: u32, sub: bool) {
        self.get_er(X, w, n);
        self.addi(R, X, if sub { step.wrapping_neg() } else { step });
        if w != Long {
            self.zx(R, R, w == Word);
        }
        self.set_nz(w);
        self.andn(T, if sub { X } else { R }, if sub { R } else { X });
        self.bexti(V, T, w.bits() - 1);
        self.put_er(w, n);
    }
    fn logical_er(&mut self, w: Width, n: u32, op: u32) {
        if op == 0 {
            self.mov(R, Y);
        } else {
            self.get_er(X, w, n);
            let logic = match op {
                4 => Alu::Or,
                5 => Alu::Xor,
                _ => Alu::And,
            };
            self.op(logic, R, X, Y);
        }
        self.set_nz(w);
        self.put_er(w, n);
    }
    fn shift_er(&mut self, op: u32, n: u32) -> Option<()> {
        let h = n >> 4;
        let w = match h & 3 {
            0 => Byte,
            1 => Word,
            3 if n & 8 == 0 => Long,
            _ => return None,
        };
        if op == 0x17 {
            self.get_er(X, w, n);
            match h >> 2 {
                0 => {
                    self.not(R, X);
                    if w != Long {
                        self.zx(R, R, w == Word);
                    }
                }
                1 if w != Byte => self.zx(R, X, w == Long),
                2 => {
                    self.mov(Y, X);
                    self.mov(X, ZERO);
                    self.math_er(w, true, false);
                    self.put_er(w, n);
                    return Some(());
                }
                3 if w != Byte => {
                    self.sx(R, X, w == Long);
                    if w == Word {
                        self.zx(R, R, true);
                    }
                }
                _ => return None,
            }
            self.set_nz(w);
            self.put_er(w, n);
            return Some(());
        }
        if w == Byte && h & 4 == 0 {
            self.shift(op, h, n);
            return Some(());
        }
        if op >= 0x12 || h >= 8 {
            return None;
        }
        let shift = if h & 4 == 0 { 1 } else { 2 };
        self.get_er(X, w, n);
        if op == 0x10 {
            self.slli(R, X, shift);
            if w != Long {
                self.zx(R, R, w == Word);
            }
            self.bexti(C, X, w.bits() - shift);
        } else {
            self.srli(R, X, shift);
            self.bexti(C, X, shift - 1);
        }
        self.set_nz(w);
        self.put_er(w, n);
        Some(())
    }
    pub(super) fn advanced(&mut self) -> Option<()> {
        let ins = self.fetch()?;
        let op = ins >> 8;
        let n = ins & 255;
        let clocks = match op {
            0 if n == 0 => 1,
            1 if n == 0 => {
                let code = self.fetch()?;
                self.memory_er(code >> 8, code & 255, true)?
            }
            1 if n == 0xc0 => self.product_er()?,
            4..=6 if matches!(ins, 0x06fe | 0x0401 | 0x0501) => {
                self.li(T, 1);
                self.guard(Test::Ge, T, LEFT);
                if op == 5 {
                    self.xori(C, C, 1);
                } else {
                    self.li(C, n & 1);
                }
                1
            }
            8..=0x0f | 0x18..=0x1f => {
                self.sum_er(op, n)?;
                1
            }
            0x10..=0x13 | 0x17 => {
                self.shift_er(op, n)?;
                1
            }
            0x14..=0x16 | 0x64..=0x66 => {
                let w = if op < 0x20 { Byte } else { Word };
                self.get_er(Y, w, n >> 4);
                self.logical_er(w, n, op & 7);
                1
            }
            0x40..=0x4f => {
                self.charge(2);
                let to = self.next.wrapping_add_signed(signed_byte(n)) & 0xffffff;
                self.branch(op & 15, to);
                return Some(());
            }
            0x54..=0x5f => return self.control_er(op, n),
            0x60..=0x63 | 0x67 | 0x70..=0x77 => {
                self.byte(R, n);
                self.bits_er(op, n >> 4)?;
                if matches!(op, 0x60..=0x62 | 0x67 | 0x70..=0x72) {
                    self.put(n);
                }
                1
            }
            0x68..=0x6f | 0x78 => self.memory_er(op, n, false)?,
            0x79 | 0x7a => self.immediate_er(op, n)?,
            0x80..=0xbf => {
                self.byte(X, op);
                self.li(Y, n);
                self.math(false, op & 32 != 0, op & 16 != 0);
                if op >> 4 != 10 {
                    self.put(op);
                }
                1
            }
            0xc0..=0xff => {
                self.li(Y, n);
                self.logical_er(Byte, op, if op >= 0xf0 { 0 } else { op >> 4 & 7 });
                1
            }
            _ => return None,
        };
        self.charge(clocks);
        Some(())
    }

    /// MULXS.
    fn product_er(&mut self) -> Option<u32> {
        let code = self.fetch()?;
        let w = match code >> 8 {
            0x50 => Word,
            0x52 if code & 8 == 0 => Long,
            _ => return None,
        };
        self.get_er(X, if w == Word { Byte } else { Word }, code >> 4);
        self.get_er(Y, w, code);
        self.sx(X, X, w == Long);
        self.sx(Y, Y, w == Long);
        self.mul(R, X, Y);
        self.mov(N, R);
        self.mov(Z, R);
        if w == Word {
            self.zx(R, R, true);
        }
        self.put_er(w, code);
        Some(if w == Word { 13 } else { 21 })
    }

    /// The additions, subtractions and moves between registers.
    fn sum_er(&mut self, op: u32, n: u32) -> Option<()> {
        let h = n >> 4;
        let w = if op & 1 == 0 { Byte } else { Word };
        let sub = op & 16 != 0;
        match op {
            8 | 9 | 0x18 | 0x19 | 0x1c | 0x1d | 0x0e | 0x1e => {
                self.get_er(X, w, n);
                self.get_er(Y, w, h);
                self.math_er(w, sub, op & 15 == 14);
                if !matches!(op, 0x1c | 0x1d) {
                    self.put_er(w, n);
                }
            }
            0x0a | 0x1a if h == 0 => self.inc_er(Byte, n, 1, sub),
            0x0a | 0x1a | 0x1f if h >= 8 && n & 8 == 0 => {
                self.get_er(X, Long, n);
                self.get_er(Y, Long, h);
                self.math_er(Long, sub, false);
                if op != 0x1f {
                    self.put_er(Long, n);
                }
            }
            0x0b | 0x1b => match h {
                0 | 8 | 9 if n & 8 == 0 => {
                    let step: u32 = match h {
                        0 => 1,
                        8 => 2,
                        _ => 4,
                    };
                    let step = if sub { step.wrapping_neg() } else { step };
                    self.addi(REG.at(n), REG.at(n), step);
                }
                5 | 7 | 13 | 15 if h & 2 == 0 || n & 8 == 0 => {
                    self.inc_er(if h & 2 == 0 { Word } else { Long }, n, 1 + (h >> 3), sub);
                }
                _ => return None,
            },
            0x0c | 0x0d => {
                self.get_er(R, w, h);
                self.set_nz(w);
                self.put_er(w, n);
            }
            0x0f if h >= 8 && n & 8 == 0 => {
                self.get_er(R, Long, h);
                self.set_nz(Long);
                self.put_er(Long, n);
            }
            _ => return None,
        }
        Some(())
    }

    /// The operations on a word or a long of the instruction.
    fn immediate_er(&mut self, op: u32, n: u32) -> Option<u32> {
        let h = n >> 4;
        if h > 6 || op != 0x79 && n & 8 != 0 {
            return None;
        }
        let (w, value, clocks) = if op == 0x79 {
            (Word, self.fetch()?, 2)
        } else {
            (Long, self.fetch()? << 16 | self.fetch()?, 3)
        };
        self.li(Y, value);
        if (1..=3).contains(&h) {
            self.get_er(X, w, n);
            self.math_er(w, h != 1, false);
            if h != 2 {
                self.put_er(w, n);
            }
        } else {
            self.logical_er(w, n, h);
        }
        Some(clocks)
    }
}
