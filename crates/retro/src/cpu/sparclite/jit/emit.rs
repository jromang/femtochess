//! The code of the whole program: groups of instructions that are paid for at once, and careful
//! copies of them for the end of a budget.
// A constant or a distance that does not fit must be an error, not another one.
#![cfg_attr(
    not(test),
    warn(
        clippy::cast_possible_truncation,
        clippy::cast_possible_wrap,
        clippy::cast_sign_loss
    )
)]

mod counter;
mod operations;
mod transfers;

use super::{BASE, TEXT};
use crate::cpu::sparclite::{RAM, ROM, SIZE};
use crate::rv32::{self, Bounds, Compiled, Image, Seed, slots};
use femtochess_rv32::{
    Code, Emitter, Error, Guard, Header, Hole, Imm, Layout, Reg, SideExits, Test, Word,
};

// RV32 ABI. Resident SPARC registers stay live across direct links.
// NZ is the last result, OV has the overflow bit at bit 31, CY is 0/1.
const ZERO: Reg = Reg::ZERO;
const T: Reg = Reg::RA;
const SP: Reg = Reg::SP;
const X: Reg = Reg::new(5);
const Y: Reg = Reg::new(6);
const R: Reg = Reg::new(7);
const LEFT: Reg = Reg::new(8);
const NZ: Reg = Reg::new(9);
const FRAME: Reg = Reg::new(10);
const MEM: Reg = Reg::new(11);
const OV: Reg = Reg::new(12);
/// The start of the ROM, until it is in the frame.
const ROM_BYTES: Reg = OV;
const REGS: Reg = Reg::new(13);
const CY: Reg = Reg::new(14);
const GLOBAL: Reg = Reg::new(15);
const DATA: Reg = Reg::new(18);
const PC: Reg = Reg::new(31);
#[cfg(feature = "sparc-jit-check")]
const COUNT: Reg = Reg::new(30);
const SAVE: [Reg; 13] = Reg::all([1, 8, 9, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27]);
/// Where the other registers are in the frame.
const STATE: [(Reg, u32); 5] = [(NZ, 0), (OV, 4), (CY, 8), (PC, 64), (LEFT, 68)];
/// The registers that hold the guest's most used ones, but for three that have their own.
const RESIDENT: [Reg; 11] = Reg::all([20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30]);

const G3: Reg = Reg::new(16);
const G6: Reg = Reg::new(19);
/// %o7, which a call changes.
const CALLER: Reg = Reg::new(17);

const HEADER: Header = Header::Address(X);

/// The size of the RAM, as a constant of the code.
const RAM_BYTES: u32 = 0x10_0000;
const _: () = assert!(RAM_BYTES as usize == SIZE);

/// The entry of a place of the text in the table.
const fn index(offset: u32) -> usize {
    offset as usize / 4
}
// Keep one assignment through every direct branch, indirect entry,
// deoptimization and window rotation. %g3 and %g6 anchor data windows.
// %o7 must always be available to roll back a faulting CALL delay slot.
// Rank the other guests by the operand references in this program.
fn allocation(text: &[u32]) -> [Option<Reg>; 32] {
    let mut uses = [0u32; 32];
    for &w in text {
        match w >> 30 {
            0 if w >> 22 & 7 == 4 => uses[(w >> 25 & 31) as usize] += 1,
            2 | 3 => {
                uses[(w >> 25 & 31) as usize] += 1;
                uses[(w >> 14 & 31) as usize] += 1;
                if w & 8192 == 0 {
                    uses[(w & 31) as usize] += 1;
                }
            }
            _ => {}
        }
    }
    let mut map = [None; 32];
    map[3] = Some(G3);
    map[15] = Some(CALLER);
    map[6] = Some(G6);
    let mut guests: [usize; 31] = std::array::from_fn(|i| i + 1);
    guests.sort_unstable_by_key(|&g| (std::cmp::Reverse(uses[g]), g));
    // The last one counts the instructions in the builds that check them.
    let count = RESIDENT.len() - usize::from(cfg!(feature = "sparc-jit-check"));
    let guests = guests.into_iter().filter(|&g| !matches!(g, 3 | 6 | 15));
    for (&host, g) in RESIDENT[..count].iter().zip(guests) {
        map[g] = Some(host);
    }
    map
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Recovery {
    Exit { pc: u32, call: bool },
    Short { pc: u32, clocks: u32 },
}

#[derive(Default)]
struct Builder {
    /// The registers that hold the guest's. The others are in memory.
    map: [Option<Reg>; 32],
    code: Code,
    /// The jumps to resolve, and the entries that they go to.
    links: Vec<(usize, usize)>,
    exit: usize,
    dispatch: usize,
    rotate: usize,
    pc: u32,
    in_call: bool,
    in_jump: bool,
    guards: Vec<Guard<Recovery>>,
    /// The entries whose group did not fit the budget, and the jumps to their careful copies.
    short: Vec<(usize, Hole)>,
}
impl SideExits for Builder {
    type Recovery = Recovery;
    const MAX_EXIT_WORDS: usize = 4;
    const FLUSH_AT: usize = 800;
    fn guards(&mut self) -> &mut Vec<Guard<Recovery>> {
        &mut self.guards
    }
    fn recover(&mut self, state: Self::Recovery) {
        let (pc, call) = match state {
            Recovery::Exit { pc, call } => (pc, call),
            Recovery::Short { pc, clocks } => {
                // Refund the speculative debit before entering the
                // individually guarded copy in the cold section.
                self.addi(LEFT, LEFT, clocks);
                let careful = self.code.hole();
                self.short.push((index(pc), careful));
                return;
            }
        };
        if call {
            self.lw(CALLER, FRAME, 44);
        }
        self.li(PC, pc);
        self.jump_to(self.exit);
    }
}

impl Emitter for Builder {
    fn code(&mut self) -> &mut Code {
        &mut self.code
    }
}

fn single_cycle(w: u32) -> bool {
    w >> 30 == 0 && w >> 22 & 7 == 4
        || w >> 30 == 2 && matches!(w >> 19 & 63, 0..=8 | 12 | 16..=23 | 37..=39)
}

// A non-annulled slot runs on both paths. It can precede the host
// branch only if it cannot exit or replace the condition codes.
fn movable_slot(slot: u32) -> bool {
    single_cycle(slot) && (slot >> 30 == 0 || slot & (16 << 19) == 0)
}

pub(super) fn compile(text: &[u32]) -> Option<Image> {
    // The interpreter goes on alone with what cannot be translated.
    let compiled = translate(text).ok()??;
    Some(compiled.image(Bounds {
        text: TEXT,
        bank: SIZE,
        window_bytes: 640,
        rom_bytes: ROM,
        cpu: "SPARClite",
    }))
}

/// `None` for a text with an instruction that has no translation where it must have one.
/// The instructions that something jumps to, or comes back to. A branch or
/// a call may enter a straight line in its middle. Keep its destinations hot
/// and independently dispatchable.
fn destinations(text: &[u32]) -> Vec<bool> {
    let mut targets = vec![false; text.len()];
    for (i, (at, &w)) in (0u32..).step_by(4).zip(text).enumerate() {
        let distance = if w >> 30 == 1 {
            w << 2
        } else if w >> 30 == 0 && w >> 22 & 7 == 2 {
            branch_distance(w)
        } else {
            continue;
        };
        if let Some(slot) = targets.get_mut(index(at.wrapping_add(distance))) {
            *slot = true;
        }
        if let Some(slot) = targets.get_mut(i + 2) {
            *slot = true;
        }
    }
    targets
}

/// A group of instructions that cost a clock each and have no side exit.
struct Group {
    len: usize,
    clocks: u32,
    /// The conditional branch after them, with where it goes and what
    /// comes after its slot.
    tail: Option<(u32, u32, u32)>,
}

impl Group {
    fn at(text: &[u32], targets: &[bool], i: usize, pc: u32) -> Self {
        let len = text[i..]
            .iter()
            .take(8)
            .enumerate()
            .take_while(|&(k, &op)| (k == 0 || !targets[i + k]) && single_cycle(op))
            .count();
        let after = (pc..).step_by(4).nth(len).unwrap_or(TEXT);
        // A conditional branch with a one-cycle slot costs the same
        // on both paths. Fold its deadline and debit into the producer.
        let tail = if len != 0 && i + len + 2 < text.len() && !targets[i + len] {
            let (op, slot) = (text[i + len], text[i + len + 1]);
            let dest = after.wrapping_add(branch_distance(op));
            (op >> 30 == 0
                && op >> 22 & 7 == 2
                && op >> 25 & 15 != 8
                && (slot == 0x01000000
                    || !targets[i + len + 1]
                        && if op & (1 << 29) != 0 {
                            single_cycle(slot)
                        } else {
                            movable_slot(slot)
                        })
                && dest < TEXT)
                .then_some((op, dest, after + 8))
        } else {
            None
        };
        let clocks = (after - pc) / 4 + if tail.is_some() { 2 } else { 0 };
        Self { len, clocks, tail }
    }
}

/// Calls, JMPL and annulled conditional transfers have no fallthrough into
/// an independent copy of their delay slot.
fn skips_slot(w: u32) -> bool {
    w >> 30 == 1
        || w >> 30 == 2 && w >> 19 & 63 == 56
        || w >> 30 == 0 && w >> 22 & 7 == 2 && w >> 25 & 15 != 8 && w & (1 << 29) != 0
}

impl Builder {
    /// A single subtract and signed branch cover the whole group.
    /// On a short budget the cold copy runs up to the exact deadline.
    /// Whether it is all translated.
    fn group(&mut self, text: &[u32], group: &Group) -> bool {
        let (pc, clocks) = (self.pc, group.clocks);
        self.addi(LEFT, LEFT, clocks.wrapping_neg());
        self.exit_if(Test::Lt, LEFT, ZERO, Recovery::Short { pc, clocks });
        #[cfg(feature = "sparc-jit-check")]
        self.addi(COUNT, COUNT, clocks);
        for &op in &text[..group.len] {
            if self.simple(op) != Some(1) {
                return false;
            }
        }
        if let Some((op, dest, after)) = group.tail {
            self.fixed_branch(op, dest, after, text[group.len + 1]);
        }
        true
    }

    /// Every instruction, or as many as follow one another. Whether they are
    /// all translated.
    fn hot_pass(&mut self, text: &[u32]) -> bool {
        let targets = destinations(text);
        let mut next = 0;
        for (i, (pc, &w)) in (0..).step_by(4).zip(text).enumerate() {
            if i < next {
                continue;
            }
            self.exits(false);
            self.pc = pc;
            let start = self.code.len();
            self.code.set_entry(i, Some(start));
            let links = self.links.len();
            let guards = self.guards.len();
            let group = Group::at(text, &targets, i, pc);
            if group.len >= 3 || group.tail.is_some() {
                if !self.group(&text[i..], &group) {
                    return false;
                }
                next = i + index(4 * group.clocks);
                continue;
            }
            if self.poll(&text[i..]) {
                continue;
            }
            // CALL and JMPL check the slot deadline before their first
            // architectural write. Their stronger check covers entry too.
            if !(w >> 30 == 1 || w >> 30 == 2 && w >> 19 & 63 == 56 && w >> 25 & 31 == 0) {
                self.guard(Test::Lt, ZERO, LEFT);
                self.counter(&text[i..]);
            }
            let slot = text.get(i + 1).copied();
            if !self.translate(w, slot) {
                self.code.truncate(start);
                self.links.truncate(links);
                self.guards.truncate(guards);
                self.bail();
            } else if let Some(slot) = slot.filter(|_| !targets[i + 1])
                && skips_slot(w)
                && (single_cycle(slot) || slot >> 30 == 3)
            {
                // Keep that copy dispatchable outside the hot instruction stream.
                next = i + 2;
            }
        }
        self.pc = TEXT;
        self.bail();
        true
    }

    /// An indirect jump, a trap return or a one-instruction deadline
    /// can still arrive at any word. Resume at the next hot label.
    /// Whether every word has its place.
    fn cold_pass(&mut self, text: &[u32]) -> bool {
        let mut short = std::mem::take(&mut self.short).into_iter().peekable();
        for (i, pc) in (0..TEXT).step_by(4).enumerate() {
            let start = short.next_if(|&(word, _)| word == i);
            if start.is_none() && self.code.entry(i).is_some() {
                continue;
            }
            self.exits(false);
            self.pc = pc;
            if let Some((_, careful)) = start {
                // Keep the table pointing at the fast group for normal entry.
                self.code.jump_here(careful);
            } else {
                self.code.set_entry(i, Some(self.code.len()));
            }
            self.guard(Test::Lt, ZERO, LEFT);
            if !self.translate(text[i], text.get(i + 1).copied()) {
                return false;
            }
            if !single_cycle(text[i]) && text[i] >> 30 != 3 {
                continue;
            }
            if i + 1 == text.len() {
                self.pc = TEXT;
                self.bail();
            } else if self.code.entry(i + 1).is_some() {
                self.link(pc + 4);
            }
        }
        short.next().is_none()
    }
}

fn translate(text: &[u32]) -> Result<Option<Compiled>, Error> {
    let mut b = Builder {
        map: allocation(text),
        code: Code::with_capacity(text.len(), 0)?,
        ..Builder::default()
    };
    b.entry();
    if !b.hot_pass(text) {
        return Ok(None);
    }
    b.exits(true);
    if !b.cold_pass(text) {
        return Ok(None);
    }
    b.exits(true);
    let size = b.code.image_words(HEADER);
    if size >= 0x40000 {
        return Err(Error::TooLong(size));
    }
    for (at, entry) in b.links {
        let to = b.code.entry(entry).ok_or(Error::Entry(entry))?;
        b.code.set_jump(at, to);
    }
    let layout = Layout {
        header: HEADER,
        stride: 4,
        // Direct targets inherit the page tag in x31. Only the
        // indirect dispatcher consumes a guest PC.
        pc: None,
        scratch: X,
        dispatch: b.dispatch,
        exit: b.exit,
    };
    let seed = Seed::new(&b.code, layout);
    let binary = rv32::compacted(b.code, HEADER)?;
    Ok(Some(Compiled { binary, seed }))
}

/// How far a branch goes, in bytes: its lowest 22 bits, in words, with their sign.
fn branch_distance(w: u32) -> u32 {
    ((w << 10).cast_signed() >> 8).cast_unsigned()
}

/// The immediate operand of an instruction: its lowest 13 bits, with their sign.
fn immediate(w: u32) -> i32 {
    (w << 19).cast_signed() >> 19
}

// Both architectures sign-extend immediates, SPARC from 13 bits and
// RV32 from 12. Fold the encodable subset into the operation.
fn small(w: u32) -> Option<i32> {
    let k = immediate(w);
    (w & 8192 != 0 && Imm::fits(k)).then_some(k)
}
/// As [`small`], if its opposite fits too.
fn small_negated(w: u32) -> Option<i32> {
    small(w).filter(|&k| Imm::fits(-k))
}
impl Builder {
    fn resident(&self, guest: u32) -> Option<Reg> {
        self.map[guest as usize & 31]
    }
    /// The guest's registers that a register holds, with their numbers.
    fn residents(&self) -> impl Iterator<Item = (u32, Reg)> + use<> {
        (0..).zip(self.map).filter_map(|(g, r)| Some((g, r?)))
    }
    fn link(&mut self, pc: u32) {
        self.links.push((self.code.len(), index(pc)));
        self.code.push(Word::UNRESOLVED);
    }
    fn bail(&mut self) {
        self.li(PC, self.pc);
        self.jump_to(self.exit);
    }
    /// Leaves for the interpreter unless `test` passes.
    fn guard(&mut self, test: Test, a: Reg, b: Reg) {
        self.exit_if(test.inverse(), a, b, self.retry());
    }
    // Out-of-line exits at the same PC share their recovery code,
    // including CALL rollback.
    fn retry(&self) -> Recovery {
        Recovery::Exit {
            pc: self.pc,
            call: self.in_call,
        }
    }
    fn entry(&mut self) {
        // No optional window may be dereferenced before this check.
        self.skip(Test::Ne, REGS, ZERO, 1);
        self.ret();
        self.andi(Y, REGS, 3);
        self.skip(Test::Eq, Y, ZERO, 1);
        self.ret();
        self.sw(X, FRAME, 12);
        self.sw(ROM_BYTES, FRAME, 48);
        self.addi(SP, SP, -64);
        for (slot, r) in slots(0).zip(SAVE) {
            self.sw(r, SP, slot);
        }
        self.li(X, RAM);
        self.sub(MEM, MEM, X);
        for (g, r) in self.residents() {
            self.lw(r, REGS, 4 * g);
        }
        self.global();
        self.data();
        for (r, slot) in STATE {
            self.lw(r, FRAME, slot);
        }
        #[cfg(feature = "sparc-jit-check")]
        self.mov(COUNT, ZERO);
        self.dispatch = self.code.len();
        self.li(X, TEXT);
        self.andi(Y, PC, 3);
        self.skip(Test::Ne, Y, ZERO, 7);
        self.skip(Test::Geu, PC, X, 6);
        self.lw(X, FRAME, 12);
        self.add(Y, X, PC);
        self.lw(Y, Y, 8);
        // Keep the RAM page tag live across direct links. Loading it
        // here also separates the table load from its first use.
        self.li(PC, RAM >> 20);
        self.add(X, X, Y);
        self.jump_register(X);
        self.exit = self.code.len();
        for (g, r) in self.residents() {
            self.sw(r, REGS, 4 * g);
        }
        for (r, slot) in STATE {
            self.sw(r, FRAME, slot);
        }
        #[cfg(feature = "sparc-jit-check")]
        self.sw(COUNT, FRAME, 72);
        for (slot, r) in slots(0).zip(SAVE) {
            self.lw(r, SP, slot);
        }
        self.addi(SP, SP, 64);
        self.ret();
        // Shared SAVE/RESTORE routine. X is the old CWP, Y the new
        // CWP. R retains the arithmetic result across the rotation.
        self.rotate = self.code.len();
        self.sw(T, FRAME, 40);
        self.sw(Y, FRAME, 32);
        for (window, save) in [(X, true), (Y, false)] {
            for (base, len) in [(8, 16), (24, 8)] {
                if base == 24 {
                    self.addi(window, window, 1);
                    self.andi(window, window, 7);
                }
                self.slli(T, window, 6);
                self.add(T, T, REGS);
                for i in 0..len {
                    let g = base + i;
                    if save {
                        let value = self.read(g, OV);
                        self.sw(value, T, 128 + i * 4);
                    } else {
                        let dst = self.destination(g, OV);
                        self.lw(dst, T, 128 + i * 4);
                        self.write(g, dst);
                    }
                }
            }
        }
        self.lw(OV, FRAME, 4);
        self.lw(T, FRAME, 40);
        self.ret();
    }
    // A resident destination can receive the RV32 result directly.
    // Other writes use the caller's scratch register until writeback.
    fn destination(&self, g: u32, scratch: Reg) -> Reg {
        self.resident(g).unwrap_or(scratch)
    }
    fn read(&mut self, g: u32, temp: Reg) -> Reg {
        if g == 0 {
            return ZERO;
        }
        self.resident(g).unwrap_or_else(|| {
            self.lw(temp, REGS, 4 * g);
            temp
        })
    }
    fn write(&mut self, g: u32, value: Reg) {
        if g == 0 {
            return;
        }
        match self.resident(g) {
            Some(r) => self.mov(r, value),
            None => self.sw(value, REGS, 4 * g),
        }
        if g == 3 {
            self.global();
        } else if g == 6 {
            self.data();
        }
    }
    // %g6 walks a stack of records addressed by negative simm13.
    // Bias its host pointer so every displacement in [-4096, -1]
    // fits in a single RV32 load/store. Revalidate on each change.
    fn data(&mut self) {
        self.li(DATA, RAM + 4096);
        self.sub(T, G6, DATA);
        self.li(DATA, RAM_BYTES - 4096);
        self.sltu(T, DATA, T);
        self.andi(DATA, G6, 3);
        self.or(T, T, DATA);
        self.mov(DATA, ZERO);
        let invalid = self.code.hole();
        // Reject any intersection of [g-4096, g) with the copied text.
        self.li(T, BASE + 1);
        self.sub(T, G6, T);
        self.li(DATA, TEXT + 4095);
        self.sltu(T, T, DATA);
        self.mov(DATA, ZERO);
        self.skip(Test::Ne, T, ZERO, 2);
        self.addi(DATA, G6, -2048);
        self.add(DATA, MEM, DATA);
        self.code.branch_here(invalid, Test::Ne, T, ZERO);
    }
    // %g3 is the program's most frequently used data base. Maintain
    // either a pointer covering the entire RV32 displacement range in
    // non-code RAM or zero. No assumptions about the register value.
    fn global(&mut self) {
        self.li(GLOBAL, RAM + 2048);
        self.sub(T, G3, GLOBAL);
        self.li(GLOBAL, BASE - RAM - 4096);
        self.sltu(T, GLOBAL, T);
        self.andi(GLOBAL, G3, 7);
        self.or(T, T, GLOBAL);
        self.mov(GLOBAL, ZERO);
        self.skip(Test::Ne, T, ZERO, 1);
        self.add(GLOBAL, MEM, G3);
    }
    fn operand(&mut self, w: u32) -> Reg {
        if w & 8192 == 0 {
            return self.read(w & 31, Y);
        }
        let k = immediate(w);
        if k == 0 {
            return ZERO;
        }
        self.li(Y, k);
        Y
    }
    fn charge(&mut self, clocks: u32, n: u32) {
        self.addi(LEFT, LEFT, clocks.wrapping_neg());
        #[cfg(feature = "sparc-jit-check")]
        self.addi(COUNT, COUNT, n);
        let _ = n;
    }
}

#[cfg(test)]
mod tests {
    use super::super::WORDS;
    use super::*;

    #[test]
    fn frequent_operands_stay_resident_without_displacing_the_abi() {
        // add %i7, %i6, %i5
        let map = allocation(&[0x80000000 | 29 << 25 | 31 << 14 | 30; 8]);
        let own = [None, Some(G3), Some(CALLER), Some(G6)];
        assert_eq!([map[0], map[3], map[15], map[6]], own);
        let is_resident = |host: &Option<Reg>| host.is_some_and(|r| RESIDENT.contains(&r));
        assert!(map[29..].iter().all(is_resident));
        for (i, r) in map.iter().enumerate() {
            if let Some(host) = r {
                assert!(!map[..i].contains(r));
                assert!(![PC, DATA, ZERO].contains(host));
                #[cfg(feature = "sparc-jit-check")]
                assert!(*host != COUNT);
            }
        }
    }

    #[test]
    fn linked_image_covers_the_last_delay_slot() {
        let mut text = vec![0x01000000; WORDS];
        text[WORDS - 2] = 0x10800001; // ba +4
        text[WORDS - 1] = 0x10800001; // cannot translate without its own slot
        assert!(compile(&text).is_some(), "a branch at the boundary");
    }

    /// No instruction of the guest starts there: the interpreter says what happens.
    #[cfg(feature = "jit-check")]
    #[test]
    fn an_address_between_two_instructions_leaves_the_code_at_once() {
        crate::rv32::tests::host::install();
        let image = compile(&vec![0x0100_0000; WORDS]).expect("a translation of nops");
        let code = image.publish().expect("a mapping");
        let mut frame = [0; 23];
        frame[16] = 2;
        frame[17] = 100;
        let (mut ram, rom) = (vec![0u32; SIZE / 4], vec![0u32; ROM / 4]);
        let mut registers = [0u32; 160];
        code.enter(
            &mut frame,
            bytemuck::cast_slice_mut(&mut ram),
            bytemuck::cast_slice(&rom),
            Some(bytemuck::cast_slice_mut(&mut registers)),
        );
        assert_eq!(frame[16..18], [2, 100]);
    }
}
