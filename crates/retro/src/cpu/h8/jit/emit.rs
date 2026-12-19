//! RV32IM + Zba/Zbb/Zbs. Each even ROM address maps to a checked
//! instruction entry, including words used as immediates on another path.
//! R0..R7 remain zero-extended halfwords in x16..x23 between instructions.
use super::super::{DECODE, Op};
use crate::rv32::{Emitter, jal};

const SP: u32 = 2;
const X: u32 = 5;
const Y: u32 = 6;
const R: u32 = 7;
const N: u32 = 8;
const Z: u32 = 9;
const FRAME: u32 = 10;
const RAM: u32 = 11;
const ROM: u32 = 12;
const TABLE: u32 = 13;
const PC: u32 = 14;
const LEFT: u32 = 15;
const REG: u32 = 16;
const V: u32 = 24;
const C: u32 = 25;
const H: u32 = 26;
const T: u32 = 27;
const A: u32 = 28;
const U: u32 = 29;
const W: u32 = 30;
#[cfg(feature = "h8-jit-check")]
const STEPS: u32 = 31;
const SAVED: [u32; 12] = [8, 9, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27];
const FLAGS: [u32; 5] = [N, Z, V, C, H];
const MAX_WORDS: usize = 768 * 1024;

struct Builder<'a> {
    rom: &'a [u16],
    bank: u32,
    code: Vec<u32>,
    // Unresolved direct jumps and local branches to cold exits.
    links: Vec<(usize, usize)>,
    guards: Vec<(usize, u32)>,
    pc: u32,
    next: u32,
    exit: usize,
    dispatch: usize,
}

impl Emitter for Builder<'_> {
    fn emit(&mut self, w: u32) {
        self.code.push(w)
    }
}

// The largest ROM can span more than one JAL. AUIPC + JALR keeps
// distant labels reachable without a guest-controlled host address.
fn jump(site: usize, to: usize) -> [u32; 2] {
    let delta = (to as i32 - site as i32) * 4;
    if (-0x100000..0x100000).contains(&delta) {
        return [jal(delta), 0x13];
    }
    let v = delta as u32;
    [
        0x17 | T << 7 | (v.wrapping_add(2048) & !4095),
        0x67 | T << 15 | v << 20,
    ]
}

impl Builder<'_> {
    fn goto(&mut self, to: usize) {
        let [a, b] = jump(self.code.len(), to);
        self.emit(a);
        if b != 0x13 {
            self.emit(b);
        }
    }
    fn bail(&mut self, pc: u32) {
        self.li(PC, pc);
        self.goto(self.exit);
    }
    fn link(&mut self, pc: u32) {
        if pc & 1 != 0 || pc as usize / 2 >= self.rom.len() {
            self.bail(pc);
        } else {
            self.links.push((self.code.len(), pc as usize / 2));
            self.emit(0);
            self.emit(0);
        }
    }
    fn guard(&mut self, cc: u32, a: u32, b: u32) {
        self.guards.push((self.code.len(), self.pc));
        self.emit(0x63 | cc << 12 | a << 15 | b << 20);
    }
    fn exits(&mut self, force: bool) -> Option<()> {
        let &(first, _) = match self.guards.first() {
            Some(g) => g,
            None => return Some(()),
        };
        if !force && self.code.len() - first + self.guards.len() * 4 < 880 {
            return Some(());
        }
        let skip = self.code.len();
        self.emit(0);
        let mut last = None;
        let mut to = 0;
        for i in 0..self.guards.len() {
            let (site, pc) = self.guards[i];
            if last != Some(pc) {
                last = Some(pc);
                to = self.code.len();
                self.bail(pc);
            }
            let delta = ((to - site) * 4) as u32;
            if delta >= 4096 {
                return None;
            }
            self.code[site] |= (delta & 0x800) >> 4 | (delta & 0x7e0) << 20 | (delta & 30) << 7;
        }
        self.code[skip] = jal((self.code.len() - skip) as i32 * 4);
        self.guards.clear();
        Some(())
    }
    fn entry(&mut self) {
        self.emit(0x17 | X << 7); // auipc x5,0
        self.emit(jal((self.rom.len() + 1) as i32 * 4));
        self.code.resize(2 + self.rom.len(), 0);
        // Preserve the optional borrowed external bank (fourth ABI argument)
        // in a private slot before reusing a3 as the dispatch table.
        self.store(TABLE, FRAME, 76, 2);
        self.mov(TABLE, X);
        self.imm(SP, SP, (-48i32) as u32);
        for (i, r) in SAVED.into_iter().enumerate() {
            self.store(r, SP, 4 * i as u32, 2);
        }
        for i in 0..8 {
            self.i(0x5003, REG + i, FRAME, i * 4);
        }
        for (i, r) in FLAGS.into_iter().enumerate() {
            self.i(0x2003, r, FRAME, 32 + i as u32 * 4);
        }
        self.i(0x5003, PC, FRAME, 64);
        self.i(0x2003, LEFT, FRAME, 68);
        #[cfg(feature = "h8-jit-check")]
        self.mov(STEPS, 0);
        // Indirect jumps and RTS re-enter here. Check both the lower
        // bit and the unsigned limit before indexing the label table.
        self.dispatch = self.code.len();
        self.li(U, self.rom.len() as u32 * 2);
        self.i(0x7013, T, PC, 1);
        self.skip(1, T, 0, 5);
        self.skip(7, PC, U, 4);
        self.i(0x20002033, T, PC, TABLE); // sh1add
        self.i(0x2003, T, T, 8);
        self.add(T, T, TABLE);
        self.i(0x67, 0, T, 0);
        self.exit = self.code.len();
        for i in 0..8 {
            self.store(REG + i, FRAME, i * 4, 2);
        }
        for (i, r) in FLAGS.into_iter().enumerate() {
            self.store(r, FRAME, 32 + i as u32 * 4, 2);
        }
        self.store(PC, FRAME, 64, 2);
        self.store(LEFT, FRAME, 68, 2);
        #[cfg(feature = "h8-jit-check")]
        self.store(STEPS, FRAME, 72, 2);
        for (i, r) in SAVED.into_iter().enumerate() {
            self.i(0x2003, r, SP, 4 * i as u32);
        }
        self.imm(SP, SP, 48);
        self.emit(0x8067);
    }

    fn fetch(&mut self) -> Option<u32> {
        let w = self.rom.get(self.next as usize / 2)?;
        self.next += 2;
        Some(u32::from(*w))
    }
    fn charge(&mut self, n: u32) {
        self.imm(LEFT, LEFT, 0u32.wrapping_sub(n));
        #[cfg(feature = "h8-jit-check")]
        self.imm(STEPS, STEPS, 1);
    }
    fn zx(&mut self, d: u32, s: u32, word: bool) {
        if word {
            self.i(0x08004033, d, s, 0)
        } else {
            self.i(0x7013, d, s, 255)
        }
    }
    fn bit(&mut self, d: u32, s: u32, k: u32) {
        self.i(0x5013, d, s, 0x480 | k)
    } // bexti
    fn byte(&mut self, d: u32, r: u32) {
        let s = REG + (r & 7);
        if r & 8 == 0 {
            self.i(0x5013, d, s, 8)
        } else {
            self.zx(d, s, false)
        }
    }
    // R contains a zero-extended byte.
    fn put(&mut self, r: u32) {
        let d = REG + (r & 7);
        if r & 8 == 0 {
            self.zx(d, d, false);
            self.i(0x1013, T, R, 8);
            self.i(0x6033, d, d, T);
        } else {
            self.i(0x7013, d, d, !255);
            self.i(0x6033, d, d, R);
        }
    }
    fn nz(&mut self, s: u32, word: bool) {
        self.i(0x1013, N, s, 0x604 + u32::from(word)); // sext.b/h
        self.mov(Z, s);
        self.mov(V, 0);
    }
    fn math(&mut self, word: bool, sub: bool, extend: bool) {
        let bits = if word { 16 } else { 8 };
        if sub {
            self.sub(R, X, Y)
        } else {
            self.add(R, X, Y)
        }
        if extend {
            if sub {
                self.sub(R, R, C)
            } else {
                self.add(R, R, C)
            }
        }
        self.bit(C, R, bits);
        self.zx(R, R, word);
        self.i(0x1013, N, R, 0x604 + u32::from(word));
        if extend {
            self.i(0x6033, Z, Z, R)
        } else {
            self.mov(Z, R)
        }
        self.i(0x4033, T, X, Y);
        self.i(0x4033, U, T, R);
        self.bit(H, U, bits - 4);
        self.i(0x4033, U, X, R);
        self.i(if sub { 0x7033 } else { 0x40007033 }, U, U, T);
        self.bit(V, U, bits - 1);
    }
    fn branch(&mut self, cond: u32, target: u32) {
        // Skip the direct link when the H8 condition is false.
        let (cc, a) = match cond >> 1 {
            0 => {
                if cond == 0 {
                    self.link(target);
                }
                return;
            }
            1 => {
                self.i(0x3013, T, Z, 1);
                self.i(0x6033, T, T, C);
                (1, T)
            }
            2 => (1, C),
            3 => (0, Z),
            4 => (1, V),
            5 => (4, N),
            _ => {
                self.i(0x5013, T, N, 31);
                self.i(0x4033, T, T, V);
                if cond >= 14 {
                    self.i(0x3013, U, Z, 1);
                    self.i(0x6033, T, T, U);
                }
                (1, T)
            }
        };
        let site = self.code.len();
        self.skip(cc ^ (cond & 1), a, 0, 0);
        self.link(target);
        // Out-of-ROM exits may take more than two instructions.
        self.code[site] = (self.code[site] & !0xf80) | (((self.code.len() - site) as u32 * 4) << 7);
    }
    // Guest RAM is big-endian. Mask ROM is a native u16 array and
    // needs a byte-lane swap for byte reads on the little-endian P4.
    fn ram(&mut self, base: u32, off: u32, store: bool, word: bool) {
        if store {
            if word {
                self.i(0x5013, T, R, 0x698); // rev8
                self.i(0x5013, T, T, 16);
                self.store(T, base, off, 1);
            } else {
                self.store(R, base, off, 0);
            }
        } else if word {
            self.i(0x5003, R, base, off);
            self.i(0x5013, R, R, 0x698);
            self.i(0x5013, R, R, 16);
        } else {
            self.i(0x4003, R, base, off);
        }
    }
    fn absolute(&mut self, a: u32, store: bool, word: bool) -> Option<()> {
        let a = if word { a & !1 } else { a };
        let off = a.wrapping_sub(0xff80 - self.bank);
        if !word && a >= 0xff80 {
            let slot = match a {
                0xffc8 if !store => 52,
                0xffd0 if !store => 53,
                0xffcc | 0xffd4 => {
                    // A running timer must synchronize with the board.
                    self.i(0x4003, T, FRAME, if a == 0xffcc { 52 } else { 53 });
                    self.i(0x7013, T, T, 7);
                    self.guard(1, T, 0);
                    if a == 0xffcc { 55 } else { 54 }
                }
                0xffd8..=0xffdb => 56 + a - 0xffd8,
                0xffe1 => 62,
                _ => return None,
            };
            self.ram(FRAME, slot, store, false);
        } else if off < self.bank {
            self.ram(RAM, off, store, word);
        } else if !store && (a as usize / 2) < self.rom.len() {
            let value = u32::from(self.rom[a as usize / 2]);
            self.li(
                R,
                if word {
                    value
                } else {
                    (value >> ((!a & 1) * 8)) & 255
                },
            );
        } else {
            return None;
        }
        Some(())
    }
    // A is a 16-bit guest address. A failed check must leave registers,
    // flags, memory and elapsed clocks at the previous instruction.
    fn access(&mut self, store: bool, word: bool) {
        if word {
            self.i(0x7013, A, A, !1);
        }
        self.li(T, 0xff80 - self.bank);
        self.sub(W, A, T);
        self.i(0x5013, T, W, self.bank.trailing_zeros());
        let internal = self.code.len();
        self.emit(0);
        self.add(W, W, RAM);
        self.ram(W, 0, store, word);
        let done = self.code.len();
        self.emit(0);
        self.code[internal] = 0x1063 | T << 15 | (((done + 1 - internal) * 4) as u32) << 7;
        let mut rom_done = None;
        if !store {
            self.li(T, self.rom.len() as u32 * 2);
            self.skip(7, A, T, if word { 3 } else { 4 });
            if !word {
                self.i(0x4013, A, A, 1);
            }
            self.add(W, A, ROM);
            self.i(if word { 0x5003 } else { 0x4003 }, R, W, 0);
            rom_done = Some(self.code.len());
            self.emit(0);
        }
        // External bank, bounded below by 0x8000 and above by the
        // internal RAM. A port write leaves the block before switching it.
        self.i(0x2003, W, FRAME, 76);
        self.guard(0, W, 0);
        self.li(T, 0x8000);
        self.sub(A, A, T);
        self.li(T, 0x7f80 - self.bank);
        self.guard(7, A, T);
        self.add(W, W, A);
        self.ram(W, 0, store, word);
        for site in [Some(done), rom_done].into_iter().flatten() {
            self.code[site] = jal((self.code.len() - site) as i32 * 4);
        }
    }
    fn adjust(&mut self, d: u32, s: u32, offset: u32) {
        let offset = offset as i16 as i32 as u32;
        if offset.wrapping_add(2048) < 4096 {
            self.imm(d, s, offset);
        } else {
            self.li(T, offset);
            self.add(d, s, T);
        }
        self.zx(d, d, true);
    }
    fn memory(&mut self, op: u32, n: u32) -> Option<u32> {
        let word = op & 1 != 0;
        let store = n & 128 != 0;
        let base = REG + ((n >> 4) & 7);
        let d = REG + (n & 7);
        let delta = 1 + u32::from(word);
        if store {
            if word {
                self.mov(R, d);
            } else {
                self.byte(R, n);
            }
        }
        let mode = op & 6;
        if mode == 2 {
            let addr = self.fetch()?;
            self.absolute(addr, store, word)?;
        } else {
            match mode {
                4 if store => self.adjust(A, base, 0u32.wrapping_sub(delta)),
                6 => {
                    let offset = self.fetch()?;
                    self.adjust(A, base, offset);
                }
                _ => self.mov(A, base),
            }
            self.access(store, word);
            if mode == 4 {
                // Commit only after the access. The destination of a
                // postincrementing load may alias the address register.
                self.adjust(
                    base,
                    base,
                    if store {
                        0u32.wrapping_sub(delta)
                    } else {
                        delta
                    },
                );
            }
        }
        if !store {
            if word { self.mov(d, R) } else { self.put(n) }
        }
        self.nz(R, word);
        Some(if mode == 0 { 4 } else { 6 })
    }
    fn control(&mut self, op: u32, n: u32) -> Option<()> {
        let sp = REG + 7;
        if op == 0x54 {
            if n != 0x70 {
                return None;
            }
            self.mov(A, sp);
            self.access(false, true);
            self.adjust(sp, sp, 2);
            self.mov(PC, R);
            self.charge(8);
            self.goto(self.dispatch);
            return Some(());
        }
        let (target, mut ticks) = match op {
            0x55 => (
                Some(self.next.wrapping_add_signed(n as i8 as i32) & 65535),
                4,
            ),
            0x59 | 0x5d => {
                self.mov(PC, REG + ((n >> 4) & 7));
                (None, 4)
            }
            0x5a | 0x5e => (Some(self.fetch()?), 6),
            0x5b | 0x5f => (Some(u32::from(*self.rom.get(n as usize / 2)?)), 8),
            _ => return None,
        };
        if op & 4 != 0 {
            self.adjust(A, sp, 65534);
            self.li(R, self.next);
            self.access(true, true);
            self.adjust(sp, sp, 65534);
            ticks += 2;
        }
        self.charge(ticks);
        if let Some(to) = target {
            self.link(to)
        } else {
            self.goto(self.dispatch)
        }
        Some(())
    }
    fn shift(&mut self, op: u32, h: u32, l: u32) {
        self.byte(X, l);
        if op & 1 == 0 {
            self.i(0x1013, R, X, 1);
            if op == 0x12 {
                if h == 0 {
                    self.mov(T, C)
                } else {
                    self.bit(T, X, 7)
                }
                self.i(0x6033, R, R, T);
            }
            self.zx(R, R, false);
            self.bit(C, X, 7);
        } else {
            self.i(0x5013, R, X, 1);
            if op == 0x13 {
                if h == 0 {
                    self.mov(T, C)
                } else {
                    self.bit(T, X, 0)
                }
                self.i(0x1013, T, T, 7);
                self.i(0x6033, R, R, T);
            } else if h != 0 {
                self.i(0x7013, T, X, 128);
                self.i(0x6033, R, R, T);
            }
            self.bit(C, X, 0);
        }
        self.nz(R, false);
        if op == 0x10 && h != 0 {
            self.i(0x4033, T, X, R);
            self.bit(V, T, 7);
        }
        self.put(l);
    }
    fn bit_op(&mut self, op: u32, h: u32) {
        // X is the bit number. The tested byte is already in R.
        if op <= 0x63 {
            self.byte(X, h);
            self.i(0x7013, X, X, 7);
        } else {
            self.li(X, h & 7);
        }
        match op {
            0x60 | 0x70 => self.i(0x28001033, R, R, X),
            0x61 | 0x71 => self.i(0x68001033, R, R, X),
            0x62 | 0x72 => self.i(0x48001033, R, R, X),
            0x63 | 0x73 => self.i(0x48005033, Z, R, X),
            0x67 => {
                self.i(0x48001033, R, R, X);
                self.i(0x4013, T, C, h >> 3);
                self.i(0x1033, T, T, X);
                self.i(0x6033, R, R, T);
            }
            0x74..=0x77 => {
                self.i(0x48005033, T, R, X);
                if h & 8 != 0 {
                    self.i(0x4013, T, T, 1)
                }
                match op {
                    0x74 => self.i(0x6033, C, C, T),
                    0x75 => self.i(0x4033, C, C, T),
                    0x76 => self.i(0x7033, C, C, T),
                    _ => self.mov(C, T),
                }
            }
            _ => (),
        }
    }
    fn instruction(&mut self) -> Option<()> {
        let ins = self.fetch()?;
        let op = ins >> 8;
        let n = ins & 255;
        let h = n >> 4;
        let l = n & 15;
        let d = REG + (l & 7);
        let s = REG + (h & 7);
        use Op::*;
        let mut ticks = 2;
        match DECODE[op as usize] {
            Ccr if matches!(ins, 0x06fe | 0x0401 | 0x0480 | 0x067f) => {
                // CCR defers IRQ recognition for one instruction. Only fold
                // the defer when that instruction starts before the deadline
                // and unmasking cannot expose an already pending interrupt.
                self.li(T, 2);
                self.guard(5, T, LEFT);
                if ins == 0x067f {
                    self.i(0x4003, T, FRAME, 61);
                    self.guard(1, T, 0);
                }
                if matches!(ins, 0x0480 | 0x067f) {
                    self.li(T, ins & 128);
                    self.store(T, FRAME, 60, 0);
                } else {
                    self.li(C, ins & 1);
                }
            }
            Direct => {
                let store = op >= 0x30;
                if store {
                    self.byte(R, op)
                }
                self.absolute(0xff00 | n, store, false)?;
                if !store {
                    self.put(op);
                }
                self.nz(R, false);
                ticks = 4;
            }
            Branch => {
                self.charge(4);
                self.branch(
                    op & 15,
                    self.next.wrapping_add_signed(n as i8 as i32) & 65535,
                );
                return Some(());
            }
            ByteMove | Memory => ticks = self.memory(op, n)?,
            ArithmeticImm | ArithmeticByte | ArithmeticWord => {
                let word = matches!(op, 9 | 0x19 | 0x1d);
                let dest = if op >= 128 { op } else { l };
                if word {
                    self.mov(X, d);
                    self.mov(Y, s);
                } else {
                    self.byte(X, dest);
                    if op >= 128 {
                        self.li(Y, n);
                    } else {
                        self.byte(Y, h);
                    }
                }
                let sub = if op >= 128 {
                    op & 32 != 0
                } else {
                    op & 16 != 0
                };
                let extend = if op >= 128 {
                    op & 16 != 0
                } else {
                    op & 15 == 14
                };
                self.math(word, sub, extend);
                if !matches!(op, 0x1c | 0x1d | 0xa0..=0xaf) {
                    if word {
                        self.mov(d, R);
                    } else {
                        self.put(dest);
                    }
                }
            }
            LogicImm => {
                if op >= 0xf0 {
                    self.li(R, n);
                } else {
                    self.byte(R, op);
                    self.i(
                        match op >> 4 {
                            12 => 0x6013,
                            13 => 0x4013,
                            _ => 0x7013,
                        },
                        R,
                        R,
                        n,
                    );
                }
                self.nz(R, false);
                self.put(op);
            }
            Logic => {
                self.byte(R, h);
                if op != 0xc {
                    self.byte(X, l);
                    self.i(
                        match op {
                            0x14 => 0x6033,
                            0x15 => 0x4033,
                            _ => 0x7033,
                        },
                        R,
                        R,
                        X,
                    );
                }
                self.nz(R, false);
                self.put(l);
            }
            MoveWord => {
                if op == 0xd {
                    self.mov(d, s);
                } else {
                    ticks = 4;
                    let v = self.fetch()?;
                    self.li(d, v);
                }
                self.nz(d, true);
            }
            IncDec => {
                let inc = op == 0xa;
                self.byte(X, l);
                self.imm(R, X, if inc { 1 } else { 255 });
                self.zx(R, R, false);
                self.nz(R, false);
                self.i(0x4013, T, R, if inc { 128 } else { 127 });
                self.i(0x3013, V, T, 1);
                self.put(l);
            }
            AddsSubs => {
                let inc = 1 + (n >> 7);
                self.adjust(
                    d,
                    d,
                    if op == 0xb {
                        inc
                    } else {
                        0u32.wrapping_sub(inc)
                    },
                );
            }
            Unary => {
                if h == 0 {
                    self.byte(R, l);
                    self.i(0x4013, R, R, 255);
                    self.nz(R, false);
                } else {
                    self.mov(X, 0);
                    self.byte(Y, l);
                    self.math(false, true, false);
                }
                self.put(l);
            }
            Shift => self.shift(op, h, l),
            Multiply => {
                self.byte(X, h);
                self.zx(Y, d, false);
                self.i(0x02000033, d, X, Y);
                ticks = 14;
            }
            Jump | Return => return self.control(op, n),
            TestBit | Bit => {
                self.byte(R, l);
                self.bit_op(op, h);
                if matches!(op,0x60..=0x62|0x67|0x70..=0x72) {
                    self.put(l);
                }
            }
            MemoryBit => {
                let ext = self.fetch()?;
                let write = op & 1 != 0;
                if op & 2 != 0 {
                    let a = 0xff00 | n;
                    if write && a >= 0xff80 {
                        return None;
                    }
                    self.absolute(a, false, false)?;
                    self.bit_op(ext >> 8, (ext >> 4) & 15);
                    if write {
                        self.absolute(a, true, false)?;
                    }
                } else if !write {
                    self.mov(A, s);
                    self.access(false, false);
                    self.bit_op(ext >> 8, (ext >> 4) & 15);
                } else {
                    return None;
                }
                ticks = if write { 8 } else { 6 };
            }
            Nop if n == 0 => (),
            _ => return None,
        }
        self.charge(ticks);
        Some(())
    }

    fn translate(&mut self, pc: u32) -> Option<u32> {
        if self.code.len() + 1024 > MAX_WORDS {
            return None;
        }
        self.exits(false)?;
        let start = self.code.len();
        self.code[2 + pc as usize / 2] = (start * 4) as u32;
        self.pc = pc;
        self.next = pc;
        let guards = self.guards.len();
        self.guard(5, 0, LEFT); // exit when the previous step reached the deadline
        if self.instruction().is_none() {
            self.code.truncate(start);
            self.guards.truncate(guards);
            self.bail(pc);
            return Some(pc + 2);
        }
        Some(self.next)
    }
}

pub(super) fn compile(rom: &[u16], bank: usize) -> Option<Vec<u32>> {
    if rom.is_empty() || !matches!(bank, 512 | 1024 | 2048) || rom.len() * 2 > 0xff80 - bank {
        return None;
    }
    let mut code = Vec::new();
    code.try_reserve_exact(MAX_WORDS.min(rom.len() * 24 + 2048))
        .ok()?;
    let mut b = Builder {
        rom,
        bank: bank as u32,
        code,
        links: Vec::new(),
        guards: Vec::new(),
        pc: 0,
        next: 0,
        exit: 0,
        dispatch: 0,
    };
    b.entry();
    let mut pc = 0;
    while pc < rom.len() as u32 * 2 {
        pc = b.translate(pc)?;
    }
    b.bail(pc);
    // A jump may target a word also used as an immediate. Compile the
    // missing labels separately without changing linear fallthrough.
    for i in 0..rom.len() {
        if b.code[2 + i] == 0 {
            let next = b.translate(i as u32 * 2)?;
            b.link(next);
        }
    }
    b.exits(true)?;
    if b.code.len() > MAX_WORDS {
        return None;
    }
    for (site, i) in b.links {
        let target = b.code[2 + i] as usize / 4;
        b.code[site..site + 2].copy_from_slice(&jump(site, target));
    }
    Some(b.code)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_invalid_and_overlapping_memory_maps() {
        assert!(compile(&[], 512).is_none());
        assert!(compile(&[0], 768).is_none());
        assert!(compile(&vec![0; 0x8000], 2048).is_none());
    }

    #[test]
    fn every_word_has_a_label_even_inside_an_immediate() {
        let rom = [0x7900, 0x1234, 0x5a00, 2, 0x7901];
        for bank in [512, 1024, 2048] {
            let code = compile(&rom, bank).expect("short image");
            for &offset in &code[2..2 + rom.len()] {
                assert_eq!(offset & 3, 0);
                assert!((2 + rom.len()..code.len()).contains(&(offset as usize / 4)));
            }
        }
    }
}
