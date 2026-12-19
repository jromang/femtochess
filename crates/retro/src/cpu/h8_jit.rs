//! RV32IM + Zba/Zbb/Zbs. Each even ROM address maps to a checked
//! instruction entry, including words used as immediates on another path.
//! x16..x23 hold R0..R7 (zero extended) or ER0..ER7 in advanced mode.
//! Both cores share dispatch, linking, guarded exits and lazy CCR values.
mod advanced;
mod original;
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

struct Builder<'a, const ADV: bool> {
    rom: &'a [u16],
    bank: u32,
    window: u32,
    code: Vec<u32>,
    // Unresolved direct jumps and local branches to cold exits.
    links: Vec<(usize, usize)>,
    guards: Vec<(usize, u32)>,
    pc: u32,
    next: u32,
    exit: usize,
    dispatch: usize,
}

impl<const ADV: bool> Emitter for Builder<'_, ADV> {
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

impl<const ADV: bool> Builder<'_, ADV> {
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
        // H8S keeps the base of its on-chip RAM resident between blocks.
        if ADV {
            self.li(W, super::h8s::INTERNAL)
        }
        self.imm(SP, SP, (-48i32) as u32);
        for (i, r) in SAVED.into_iter().enumerate() {
            self.store(r, SP, 4 * i as u32, 2);
        }
        for i in 0..8 {
            self.i(if ADV { 0x2003 } else { 0x5003 }, REG + i, FRAME, i * 4);
        }
        for (i, r) in FLAGS.into_iter().enumerate() {
            self.i(0x2003, r, FRAME, 32 + i as u32 * 4);
        }
        self.i(if ADV { 0x2003 } else { 0x5003 }, PC, FRAME, 64);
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
            self.i(0x5013, d, s, 8);
            if ADV {
                self.zx(d, d, false)
            }
        } else {
            self.zx(d, s, false)
        }
    }
    // R contains a zero-extended byte.
    fn put(&mut self, r: u32) {
        let d = REG + (r & 7);
        if r & 8 == 0 {
            if ADV {
                self.li(T, !0xff00);
                self.i(0x7033, d, d, T);
            } else {
                self.zx(d, d, false);
            }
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
        self.patch_skip(site);
    }
    // Local control flow over a bounded sequence (at most seven RV words).
    fn patch_skip(&mut self, site: usize) {
        let size = self.code.len() - site;
        assert!(size <= 7);
        self.code[site] = (self.code[site] & !0xf80) | ((size as u32 * 4) << 7);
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
        let result = if ADV {
            self.advanced()
        } else {
            self.original()
        };
        if result.is_none() {
            self.code.truncate(start);
            self.guards.truncate(guards);
            self.bail(pc);
            return Some(pc + 2);
        }
        Some(self.next)
    }
}

pub(super) fn compile(rom: &[u16], bank: usize, window: usize) -> Option<Vec<u32>> {
    if !matches!(window, 16384 | 32768)
        || rom.is_empty()
        || !matches!(bank, 512 | 1024 | 2048)
        || rom.len() * 2 > 0xff80 - bank
    {
        return None;
    }
    build::<false>(rom, bank, window)
}

// Keep linked code and its offset table within the 2 MiB publication pool.
// The program can still read the entire ROM and execute cold code outside
// this region through the interpreter.
pub(super) const TEXT: usize = 48 * 1024;
pub(super) fn compile_advanced(rom: &[u16]) -> Option<Vec<u32>> {
    if rom.len() != 262144 {
        return None;
    }
    build::<true>(&rom[..TEXT / 2], 8192, 0)
}

fn build<const ADV: bool>(rom: &[u16], bank: usize, window: usize) -> Option<Vec<u32>> {
    let mut code = Vec::new();
    code.try_reserve_exact(MAX_WORDS.min(rom.len() * 24 + 2048))
        .ok()?;
    let mut b = Builder::<ADV> {
        rom,
        bank: bank as u32,
        window: window as u32,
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
    if b.code.len() > MAX_WORDS || ADV && b.code.len() > 512 * 1024 {
        return None;
    }
    for (site, i) in b.links {
        let target = b.code[2 + i] as usize / 4;
        b.code[site..site + 2].copy_from_slice(&jump(site, target));
    }
    crate::rv32::compact::linked(&mut b.code, rom.len())?;
    Some(b.code)
}

// N is a sign-extended result, Z a zero-test operand, V/C/H are bits.
pub(super) fn pack_flags(frame: &mut [u32; 23], ccr: u8) {
    let flags = u32::from(ccr);
    frame[8..13].copy_from_slice(&[
        flags << 28,
        !flags & 4,
        (flags >> 1) & 1,
        flags & 1,
        (flags >> 5) & 1,
    ]);
}
pub(super) fn unpack_flags(frame: &[u32; 23], ccr: u8) -> u8 {
    use super::h8_flags as f;
    ccr & !(f::H | f::N | f::Z | f::V | f::C)
        | ((frame[8] >> 28) as u8 & f::N)
        | if frame[9] == 0 { f::Z } else { 0 }
        | ((frame[10] as u8) << 1)
        | frame[11] as u8
        | ((frame[12] as u8) << 5)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_invalid_and_overlapping_memory_maps() {
        assert!(compile(&[], 512, 32768).is_none());
        assert!(compile(&[0], 768, 32768).is_none());
        assert!(compile(&vec![0; 0x8000], 2048, 32768).is_none());
    }

    #[test]
    fn advanced_region_has_checked_labels_and_a_finite_size() {
        assert!(compile_advanced(&vec![0; TEXT / 2]).is_none());
        let mut rom = vec![0; 0x40000];
        // Last word lacks an extension in the translated region. It must
        // still have a callable label that exits to the interpreter.
        rom[TEXT / 2 - 1] = 0x7a00;
        let code = compile_advanced(&rom).expect("48 KiB of text");
        for &offset in &code[2..2 + TEXT / 2] {
            assert_eq!(offset & 1, 0);
            assert!((2 + TEXT / 2..code.len()).contains(&(offset as usize / 4)));
        }
        // Filling the region with expensive indexed accesses cannot
        // publish an oversized image or a truncated jump table.
        rom.fill(0x6801);
        assert!(compile_advanced(&rom).is_none());
    }

    #[test]
    fn flag_frame_round_trips_every_ccr() {
        let mut frame = [0; 23];
        for ccr in 0..=255 {
            pack_flags(&mut frame, ccr);
            assert_eq!(unpack_flags(&frame, ccr), ccr);
        }
    }

    #[test]
    fn every_word_has_a_label_even_inside_an_immediate() {
        let rom = [0x7900, 0x1234, 0x5a00, 2, 0x7901];
        for bank in [512, 1024, 2048] {
            let code = compile(&rom, bank, 32768).expect("short image");
            for &offset in &code[2..2 + rom.len()] {
                assert_eq!(offset & 1, 0);
                assert!((2 + rom.len()..code.len()).contains(&(offset as usize / 4)));
            }
        }
    }
}
