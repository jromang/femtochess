//! RV32IM + Zba/Zbb/Zbs. Each even ROM address maps to a checked
//! instruction entry, including words used as immediates on another path.
//! x16..x23 hold R0..R7 (zero extended) or ER0..ER7 in advanced mode.
//! Both cores share dispatch, linking, guarded exits and lazy CCR values.
// A constant or a distance that does not fit must be an error, not another one.
#![cfg_attr(
    not(test),
    warn(
        clippy::cast_possible_truncation,
        clippy::cast_possible_wrap,
        clippy::cast_sign_loss
    )
)]

mod advanced;
mod original;
use crate::rv32::{self, Compiled, Seed, slots};
use femtochess_rv32::{
    Alu, AluImm, Bank, Code, Constant, Emitter, Error, Extent, Guard, Header, Hole, Imm, Layout,
    Load, Page, Reg, SideExits, Test, Word,
};

const ZERO: Reg = Reg::ZERO;
const SP: Reg = Reg::SP;
const X: Reg = Reg::new(5);
const Y: Reg = Reg::new(6);
const R: Reg = Reg::new(7);
const N: Reg = Reg::new(8);
const Z: Reg = Reg::new(9);
const FRAME: Reg = Reg::new(10);
const RAM: Reg = Reg::new(11);
const ROM: Reg = Reg::new(12);
const TABLE: Reg = Reg::new(13);
const PC: Reg = Reg::new(14);
const LEFT: Reg = Reg::new(15);
const REG: Bank = Bank::new(Reg::new(16), 8);
const V: Reg = Reg::new(24);
const C: Reg = Reg::new(25);
const H: Reg = Reg::new(26);
const T: Reg = Reg::new(27);
const A: Reg = Reg::new(28);
const U: Reg = Reg::new(29);
const W: Reg = Reg::new(30);
/// The guest's instructions, counted in the builds that check them.
#[cfg(feature = "h8-jit-check")]
const STEPS: Reg = Reg::new(31);
/// The external bank of the H8/300, or null.
#[cfg(not(feature = "h8-jit-check"))]
const WINDOW: Reg = Reg::new(31);
/// The registers to give back as they were.
const SAVED: [Reg; 12] = Reg::all([8, 9, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27]);
const FLAGS: [Reg; 5] = [N, Z, V, C, H];
const HEADER: Header = Header::Address(X);
/// The words of an image, its table included, before compression.
const MAX_WORDS: usize = 768 * 1024;

struct Builder<'a, const ADV: bool> {
    rom: &'a [u16],
    /// The size of the text in bytes.
    text: u32,
    bank: u32,
    window: u32,
    code: Code,
    /// The direct jumps to resolve, two instructions each, and the entries that they go to.
    links: Vec<(usize, usize)>,
    guards: Vec<Guard<u32>>,
    pc: u32,
    next: u32,
    exit: usize,
    dispatch: usize,
    accessors: [[usize; 2]; 2],
}
impl<const ADV: bool> SideExits for Builder<'_, ADV> {
    type Recovery = u32;
    const MAX_EXIT_WORDS: usize = 4;
    const FLUSH_AT: usize = 880;
    fn guards(&mut self) -> &mut Vec<Guard<u32>> {
        &mut self.guards
    }
    fn recover(&mut self, state: u32) {
        self.bail(state);
    }
}

impl<const ADV: bool> Emitter for Builder<'_, ADV> {
    fn code(&mut self) -> &mut Code {
        &mut self.code
    }
}

/// The entry of a guest address in the table.
const fn index(pc: u32) -> usize {
    pc as usize / 2
}

impl<const ADV: bool> Builder<'_, ADV> {
    /// The guest's registers are halves of the frame's words, or whole ones in advanced mode.
    const LOAD: Load = if ADV { Load::Lw } else { Load::Lhu };

    // The largest ROM can span more than one JAL. AUIPC + JALR keeps
    // distant labels reachable without a guest-controlled host address.
    fn jump(&mut self, to: usize) {
        self.goto(ZERO, T, to);
    }
    fn bail(&mut self, pc: u32) {
        self.li(PC, pc);
        self.jump(self.exit);
    }
    fn link(&mut self, pc: u32) {
        if pc & 1 != 0 || pc >= self.text {
            self.bail(pc);
        } else {
            self.links.push((self.code.len(), index(pc)));
            self.code.extend([Word::UNRESOLVED; 2]);
        }
    }
    fn guard(&mut self, test: Test, a: Reg, b: Reg) {
        // The guard names the condition to leave.
        self.exit_if(test, a, b, self.pc);
    }
    fn entry(&mut self) {
        // Preserve the optional borrowed external bank (fourth ABI argument)
        // in a private slot before reusing a3 as the dispatch table.
        #[cfg(feature = "h8-jit-check")]
        self.sw(TABLE, FRAME, 76);
        #[cfg(not(feature = "h8-jit-check"))]
        if !ADV {
            self.mov(WINDOW, TABLE);
        }
        self.mov(TABLE, X);
        // H8S keeps the base of its on-chip RAM resident between blocks.
        if ADV {
            self.li(W, super::h8s::INTERNAL);
        }
        self.addi(SP, SP, -48);
        for (slot, r) in slots(0).zip(SAVED) {
            self.sw(r, SP, slot);
        }
        for (i, r) in REG.iter() {
            self.op_load(Self::LOAD, r, FRAME, i * 4);
        }
        for (slot, r) in slots(32).zip(FLAGS) {
            self.lw(r, FRAME, slot);
        }
        self.op_load(Self::LOAD, PC, FRAME, 64);
        self.lw(LEFT, FRAME, 68);
        #[cfg(feature = "h8-jit-check")]
        self.mov(STEPS, ZERO);
        // Indirect jumps and RTS re-enter here. Check both the lower
        // bit and the unsigned limit before indexing the label table.
        self.dispatch = self.code.len();
        self.li(U, self.text);
        self.andi(T, PC, 1);
        self.skip(Test::Ne, T, ZERO, 5);
        self.skip(Test::Geu, PC, U, 4);
        self.sh1add(T, PC, TABLE);
        self.lw(T, T, 8);
        self.add(T, T, TABLE);
        self.jump_register(T);
        self.exit = self.code.len();
        for (i, r) in REG.iter() {
            self.sw(r, FRAME, i * 4);
        }
        for (slot, r) in slots(32).zip(FLAGS) {
            self.sw(r, FRAME, slot);
        }
        self.sw(PC, FRAME, 64);
        self.sw(LEFT, FRAME, 68);
        #[cfg(feature = "h8-jit-check")]
        self.sw(STEPS, FRAME, 72);
        for (slot, r) in slots(0).zip(SAVED) {
            self.lw(r, SP, slot);
        }
        self.addi(SP, SP, 48);
        self.ret();
    }

    fn fetch(&mut self) -> Option<u32> {
        let w = self.rom.get(index(self.next))?;
        self.next += 2;
        Some(u32::from(*w))
    }
    fn charge(&mut self, n: u32) {
        self.addi(LEFT, LEFT, n.wrapping_neg());
        #[cfg(feature = "h8-jit-check")]
        self.addi(STEPS, STEPS, 1);
    }
    fn zx(&mut self, d: Reg, s: Reg, word: bool) {
        if word {
            self.zext_h(d, s);
        } else {
            self.andi(d, s, 255);
        }
    }
    /// Extends a byte or a word with its sign.
    fn sx(&mut self, d: Reg, s: Reg, word: bool) {
        if word {
            self.sext_h(d, s);
        } else {
            self.sext_b(d, s);
        }
    }
    /// Byte register `r`: the guest's high halves first.
    fn byte(&mut self, d: Reg, r: u32) {
        let s = REG.at(r);
        if r & 8 == 0 {
            self.srli(d, s, 8);
            if ADV {
                self.zx(d, d, false);
            }
        } else {
            self.zx(d, s, false);
        }
    }
    // R contains a zero-extended byte.
    fn put(&mut self, r: u32) {
        let d = REG.at(r);
        if r & 8 == 0 {
            if ADV {
                self.li(T, !0xff00);
                self.and(d, d, T);
            } else {
                self.zx(d, d, false);
            }
            self.slli(T, R, 8);
            self.or(d, d, T);
        } else {
            self.andi(d, d, !255);
            self.or(d, d, R);
        }
    }
    fn nz(&mut self, s: Reg, word: bool) {
        self.sx(N, s, word);
        self.mov(Z, s);
        self.mov(V, ZERO);
    }
    fn math(&mut self, word: bool, sub: bool, extend: bool) {
        let bits = if word { 16 } else { 8 };
        if sub {
            self.sub(R, X, Y);
        } else {
            self.add(R, X, Y);
        }
        if extend {
            if sub {
                self.sub(R, R, C);
            } else {
                self.add(R, R, C);
            }
        }
        self.bexti(C, R, bits);
        self.zx(R, R, word);
        self.sx(N, R, word);
        if extend {
            self.or(Z, Z, R);
        } else {
            self.mov(Z, R);
        }
        self.xor(T, X, Y);
        self.xor(U, T, R);
        self.bexti(H, U, bits - 4);
        self.xor(U, X, R);
        self.op(if sub { Alu::And } else { Alu::Andn }, U, U, T);
        self.bexti(V, U, bits - 1);
    }
    fn branch(&mut self, cond: u32, target: u32) {
        // Skip the direct link when the H8 condition is false.
        let (skip, a) = match cond >> 1 {
            0 => {
                if cond == 0 {
                    self.link(target);
                }
                return;
            }
            1 => {
                self.seqz(T, Z);
                self.or(T, T, C);
                (Test::Ne, T)
            }
            2 => (Test::Ne, C),
            3 => (Test::Eq, Z),
            4 => (Test::Ne, V),
            5 => (Test::Lt, N),
            _ => {
                self.srli(T, N, 31);
                self.xor(T, T, V);
                if cond >= 14 {
                    self.seqz(U, Z);
                    self.or(T, T, U);
                }
                (Test::Ne, T)
            }
        };
        let over = self.code.hole();
        self.link(target);
        self.code
            .branch_here(over, skip.when(cond & 1 == 0), a, ZERO);
    }
    // Guest RAM is big-endian. Mask ROM is a native u16 array and
    // needs a byte-lane swap for byte reads on the little-endian P4.
    fn ram(&mut self, base: Reg, off: u32, store: bool, word: bool) {
        if store {
            if word {
                self.rev8(T, R); // rev8
                self.srli(T, T, 16);
                self.sh(T, base, off);
            } else {
                self.sb(R, base, off);
            }
        } else if word {
            self.lhu(R, base, off);
            self.rev8(R, R);
            self.srli(R, R, 16);
        } else {
            self.lbu(R, base, off);
        }
    }
    fn shift(&mut self, op: u32, h: u32, l: u32) {
        self.byte(X, l);
        if op & 1 == 0 {
            self.slli(R, X, 1);
            if op == 0x12 {
                if h == 0 {
                    self.mov(T, C);
                } else {
                    self.bexti(T, X, 7);
                }
                self.or(R, R, T);
            }
            self.zx(R, R, false);
            self.bexti(C, X, 7);
        } else {
            self.srli(R, X, 1);
            if op == 0x13 {
                if h == 0 {
                    self.mov(T, C);
                } else {
                    self.bexti(T, X, 0);
                }
                self.slli(T, T, 7);
                self.or(R, R, T);
            } else if h != 0 {
                self.andi(T, X, 128);
                self.or(R, R, T);
            }
            self.bexti(C, X, 0);
        }
        self.nz(R, false);
        if op == 0x10 && h != 0 {
            self.xor(T, X, R);
            self.bexti(V, T, 7);
        }
        self.put(l);
    }
    fn bit_op(&mut self, op: u32, h: u32) {
        // X is the bit number. The tested byte is already in R.
        if op <= 0x63 {
            self.byte(X, h);
            self.andi(X, X, 7);
        } else {
            self.li(X, h & 7);
        }
        match op {
            0x60 | 0x70 => self.bset(R, R, X),
            0x61 | 0x71 => self.binv(R, R, X),
            0x62 | 0x72 => self.bclr(R, R, X),
            0x63 | 0x73 => self.bext(Z, R, X),
            0x67 => {
                self.bclr(R, R, X);
                self.xori(T, C, h >> 3);
                self.sll(T, T, X);
                self.or(R, R, T);
            }
            0x74..=0x77 => {
                self.bext(T, R, X);
                if h & 8 != 0 {
                    self.xori(T, T, 1);
                }
                match op {
                    0x74 => self.or(C, C, T),
                    0x75 => self.xor(C, C, T),
                    0x76 => self.and(C, C, T),
                    _ => self.mov(C, T),
                }
            }
            _ => (),
        }
    }
    /// Translates the instruction at `pc`. Returns where the next one is.
    fn translate(&mut self, pc: u32) -> Result<u32, Error> {
        let size = self.code.image_words(HEADER);
        if size + 1024 > MAX_WORDS {
            return Err(Error::TooLong(size));
        }
        self.exits(false);
        let start = self.code.len();
        self.code.set_entry(index(pc), Some(start));
        self.pc = pc;
        self.next = pc;
        let guards = self.guards.len();
        self.guard(Test::Ge, ZERO, LEFT); // exit when the previous step reached the deadline
        let result = if ADV {
            self.advanced()
        } else {
            self.original()
        };
        if result.is_none() {
            self.code.truncate(start);
            self.guards.truncate(guards);
            self.bail(pc);
            return Ok(pc + 2);
        }
        Ok(self.next)
    }

    fn build(mut self) -> Result<Compiled, Error> {
        self.entry();
        if !ADV {
            self.emit_accessors();
        }
        let mut pc = 0;
        while pc < self.text {
            pc = self.translate(pc)?;
        }
        self.bail(pc);
        // A jump may target a word also used as an immediate. Compile the
        // missing labels separately without changing linear fallthrough.
        for pc in (0..self.text).step_by(2) {
            if self.code.entry(index(pc)).is_none() {
                let next = self.translate(pc)?;
                self.link(next);
            }
        }
        self.exits(true);
        let size = self.code.image_words(HEADER);
        if size > MAX_WORDS || ADV && size > 512 * 1024 {
            return Err(Error::TooLong(size));
        }
        for (site, entry) in std::mem::take(&mut self.links) {
            let to = self.code.entry(entry).ok_or(Error::Entry(entry))?;
            self.code.set_goto(site, to, T);
        }
        let layout = Layout {
            header: HEADER,
            stride: 2,
            pc: Some(PC),
            scratch: T,
            dispatch: self.dispatch,
            exit: self.exit,
        };
        let seed = Seed::new(&self.code, layout);
        let binary = rv32::compacted(self.code, HEADER)?;
        Ok(Compiled { binary, seed })
    }
}

pub(super) fn compile(rom: &[u16], bank: usize, window: usize) -> Option<Compiled> {
    if !matches!(window, 16384 | 32768)
        || rom.is_empty()
        || !matches!(bank, 512 | 1024 | 2048)
        || rom.len() * 2 > 0xff80 - bank
    {
        return None;
    }
    translated::<false>(rom, bank, window)
}

// Keep linked code and its offset table within the 2 MiB publication pool.
// The program can still read the entire ROM and execute cold code outside
// this region through the interpreter.
pub(super) const TEXT: usize = 48 * 1024;
pub(super) fn compile_advanced(rom: &[u16]) -> Option<Compiled> {
    if rom.len() != 262144 {
        return None;
    }
    translated::<true>(&rom[..TEXT / 2], 8192, 0)
}

/// The interpreter goes on alone with what cannot be translated.
fn translated<const ADV: bool>(rom: &[u16], bank: usize, window: usize) -> Option<Compiled> {
    let builder = Builder::<ADV> {
        rom,
        text: u32::try_from(rom.len() * 2).ok()?,
        bank: u32::try_from(bank).ok()?,
        window: u32::try_from(window).ok()?,
        code: Code::with_capacity(rom.len(), MAX_WORDS.min(rom.len() * 23 + 2048)).ok()?,
        links: Vec::new(),
        guards: Vec::new(),
        pc: 0,
        next: 0,
        exit: 0,
        dispatch: 0,
        accessors: [[0; 2]; 2],
    };
    builder.build().ok()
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
    let sign = frame[8] >> 28 & u32::from(f::N);
    let bits = sign | frame[10] << 1 | frame[11] | frame[12] << 5;
    ccr & !(f::H | f::N | f::Z | f::V | f::C)
        | bits.to_le_bytes()[0]
        | if frame[9] == 0 { f::Z } else { 0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each of the entries of the image is in its code.
    fn assert_labels(compiled: &Compiled, entries: usize) {
        let size = u32::try_from(size_of_val(compiled.binary.words())).expect("small");
        let first = u32::try_from(8 + 4 * entries).expect("small");
        let mut count = 0;
        for offset in compiled.binary.addresses(0) {
            assert_eq!(offset & 1, 0);
            assert!((first..size).contains(&offset));
            count += 1;
        }
        assert_eq!(count, entries);
    }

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
        let compiled = compile_advanced(&rom).expect("48 KiB of text");
        assert_labels(&compiled, TEXT / 2);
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
            let compiled = compile(&rom, bank, 32768).expect("short image");
            assert_labels(&compiled, rom.len());
        }
    }
}
