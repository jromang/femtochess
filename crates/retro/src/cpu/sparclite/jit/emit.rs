//! The code of the whole program: groups of instructions that are paid for at once, and careful
//! copies of them for the end of a budget.
mod counter;
mod operations;
mod transfers;

use super::{BASE, TEXT, WORDS};
use crate::cpu::sparclite::{RAM, ROM, SIZE};
use crate::rv32::exits::{Guard, SideExits};
use crate::rv32::{Bounds, Emitter, Image, jal};

// RV32 ABI. Resident SPARC registers stay live across direct links.
// NZ is the last result, OV has the overflow bit at bit 31, CY is 0/1.
const T: u32 = 1;
const SP: u32 = 2;
const X: u32 = 5;
const Y: u32 = 6;
const R: u32 = 7;
const LEFT: u32 = 8;
const NZ: u32 = 9;
const FRAME: u32 = 10;
const MEM: u32 = 11;
const OV: u32 = 12;
const REGS: u32 = 13;
const CY: u32 = 14;
const GLOBAL: u32 = 15;
const DATA: u32 = 18;
const PC: u32 = 31;
#[cfg(feature = "sparc-jit-check")]
const COUNT: u32 = 30;
const SAVE: [u32; 13] = [1, 8, 9, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27];
// Keep one assignment through every direct branch, indirect entry,
// deoptimization and window rotation. %g3 and %g6 anchor data windows.
// %o7 must always be available to roll back a faulting CALL delay slot.
// Rank the other guests by the operand references in this program.
fn allocation(text: &[u32]) -> [u32; 32] {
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
    let mut map = [0; 32];
    map[3] = 16;
    map[15] = 17;
    map[6] = 19;
    let mut guests: [usize; 31] = std::array::from_fn(|i| i + 1);
    guests.sort_unstable_by_key(|&g| (std::cmp::Reverse(uses[g]), g));
    let end = if cfg!(feature = "sparc-jit-check") {
        30
    } else {
        PC
    };
    for (host, g) in (20..end).zip(guests.into_iter().filter(|&g| !matches!(g, 3 | 6 | 15))) {
        map[g] = host;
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
    map: [u32; 32],
    code: Vec<u32>,
    links: Vec<(usize, usize)>,
    exit: usize,
    dispatch: usize,
    rotate: usize,
    pc: u32,
    in_call: bool,
    in_jump: bool,
    guards: Vec<Guard<Recovery>>,
    short: Vec<(usize, usize)>,
}
impl SideExits for Builder {
    type Recovery = Recovery;
    const MAX_EXIT_WORDS: usize = 4;
    const FLUSH_AT: usize = 800;
    fn buffers(&mut self) -> (&mut Vec<u32>, &mut Vec<Guard<Self::Recovery>>) {
        (&mut self.code, &mut self.guards)
    }
    fn recover(&mut self, state: Self::Recovery) {
        let (pc, call) = match state {
            Recovery::Exit { pc, call } => (pc, call),
            Recovery::Short { pc, clocks } => {
                // Refund the speculative debit before entering the
                // individually guarded copy in the cold section.
                self.imm(LEFT, LEFT, clocks);
                self.short.push(((pc / 4) as usize, self.code.len()));
                self.emit(0);
                return;
            }
        };
        if call {
            self.i(0x2003, self.resident(15), FRAME, 44);
        }
        self.li(PC, pc);
        self.goto(self.exit);
    }
}

impl Emitter for Builder {
    fn emit(&mut self, w: u32) {
        self.code.push(w)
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
    let mut b = Builder {
        map: allocation(text),
        ..Builder::default()
    };
    b.entry();
    // A branch or a call may enter a straight line in its middle.
    // Keep its destinations hot and independently dispatchable.
    let mut targets = vec![false; text.len()];
    for (i, &w) in text.iter().enumerate() {
        let d = if w >> 30 == 1 {
            (w as i32) << 2 >> 2
        } else if w >> 30 == 0 && w >> 22 & 7 == 2 {
            (w as i32) << 10 >> 10
        } else {
            continue;
        };
        if let Some(slot) = targets.get_mut((i as i32 + d) as usize) {
            *slot = true;
        }
        if let Some(slot) = targets.get_mut(i + 2) {
            *slot = true;
        }
    }
    let mut next = 0;
    for (i, &w) in text.iter().enumerate() {
        if i < next {
            continue;
        }
        b.exits(false)?;
        b.pc = i as u32 * 4;
        let start = b.code.len();
        b.code[i + 2] = start as u32 * 4;
        let links = b.links.len();
        let guards = b.guards.len();
        // Pure integer instructions have a fixed cost and no side exit.
        // A single subtract and signed branch cover the whole group.
        // On a short budget the cold copy runs up to the exact deadline.
        let n = text[i..]
            .iter()
            .take(8)
            .enumerate()
            .take_while(|&(k, &op)| (k == 0 || !targets[i + k]) && single_cycle(op))
            .count();
        // A conditional branch with a one-cycle slot costs the same
        // on both paths. Fold its deadline and debit into the producer.
        let tail = if n != 0 && i + n + 2 < text.len() && !targets[i + n] {
            let at = (i + n) as u32 * 4;
            let op = text[i + n];
            let dest = at.wrapping_add(((op << 10) as i32 >> 8) as u32);
            (op >> 30 == 0
                && op >> 22 & 7 == 2
                && op >> 25 & 15 != 8
                && (text[i + n + 1] == 0x01000000
                    || !targets[i + n + 1]
                        && if op & (1 << 29) != 0 {
                            single_cycle(text[i + n + 1])
                        } else {
                            movable_slot(text[i + n + 1])
                        })
                && dest < TEXT)
                .then_some((op, dest, at + 8))
        } else {
            None
        };
        if n >= 3 || tail.is_some() {
            let clocks = n as u32 + if tail.is_some() { 2 } else { 0 };
            b.imm(LEFT, LEFT, clocks.wrapping_neg());
            b.exit_if(4, LEFT, 0, Recovery::Short { pc: b.pc, clocks });
            #[cfg(feature = "sparc-jit-check")]
            b.imm(COUNT, COUNT, clocks);
            for &op in &text[i..i + n] {
                if b.simple(op) != Some(1) {
                    return None;
                }
            }
            if let Some((op, dest, after)) = tail {
                b.fixed_branch(op, dest, after, text[i + n + 1]);
            }
            next = i + clocks as usize;
            continue;
        }
        if b.poll(&text[i..]) {
            continue;
        }
        // CALL and JMPL check the slot deadline before their first
        // architectural write. Their stronger check covers entry too.
        if !(w >> 30 == 1 || w >> 30 == 2 && w >> 19 & 63 == 56 && w >> 25 & 31 == 0) {
            b.guard(4, 0, LEFT);
            b.counter(&text[i..]);
        }
        if !b.translate(w, text.get(i + 1).copied()) {
            b.code.truncate(start);
            b.links.truncate(links);
            b.guards.truncate(guards);
            b.bail();
        } else if i + 1 < text.len() && !targets[i + 1] {
            // Calls, JMPL and annulled conditional transfers have no
            // fallthrough into an independent copy of their delay slot.
            // Keep that copy dispatchable outside the hot instruction stream.
            let transfer = w >> 30 == 1
                || w >> 30 == 2 && w >> 19 & 63 == 56
                || w >> 30 == 0 && w >> 22 & 7 == 2 && w >> 25 & 15 != 8 && w & (1 << 29) != 0;
            if transfer && (single_cycle(text[i + 1]) || text[i + 1] >> 30 == 3) {
                next = i + 2;
            }
        }
    }
    b.pc = TEXT;
    b.bail();
    // An indirect jump, a trap return or a one-instruction deadline
    // can still arrive at any word. Resume at the next hot label.
    b.exits(true)?;
    let mut short = std::mem::take(&mut b.short).into_iter().peekable();
    for i in 0..text.len() {
        let start = short.next_if(|&(word, _)| word == i);
        if start.is_none() && b.code[i + 2] != 0 {
            continue;
        }
        b.exits(false)?;
        b.pc = i as u32 * 4;
        if let Some((_, at)) = start {
            // Keep the table pointing at the fast group for normal entry.
            b.code[at] = jal((b.code.len() - at) as i32 * 4);
        } else {
            b.code[i + 2] = b.code.len() as u32 * 4;
        }
        b.guard(4, 0, LEFT);
        if !b.translate(text[i], text.get(i + 1).copied()) {
            return None;
        }
        if !single_cycle(text[i]) && text[i] >> 30 != 3 {
            continue;
        }
        if i + 1 == text.len() {
            b.pc = TEXT;
            b.bail();
        } else if b.code[i + 3] != 0 {
            b.link((i + 1) as u32 * 4);
        }
    }
    b.exits(true)?;
    if short.next().is_some() || b.code.len() >= 0x40000 {
        return None;
    }
    for (at, target) in b.links {
        b.code[at] = jal(b.code[target + 2] as i32 - at as i32 * 4);
    }
    let seed = crate::rv32::hot::Layout {
        table: 2..2 + WORDS,
        table_base: 0,
        stride: 4,
        // Direct targets inherit the page tag in x31. Only the
        // indirect dispatcher consumes a guest PC.
        pc: 0,
        scratch: X,
        dispatch: b.dispatch,
        exit: b.exit,
    }
    .capture(&b.code);
    crate::rv32::compact::linked(&mut b.code, WORDS)?;
    Some(Image(
        b.code,
        Bounds {
            text: TEXT,
            bank: SIZE,
            window_bytes: 640,
            rom_bytes: ROM,
            cpu: "SPARClite",
        },
        seed,
    ))
}

// Both architectures sign-extend immediates, SPARC from 13 bits and
// RV32 from 12. Fold the encodable subset into the operation.
fn small(w: u32) -> Option<u32> {
    let k = (w as i32) << 19 >> 19;
    (w & 8192 != 0 && (-2048..2048).contains(&k)).then_some(k as u32)
}
impl Builder {
    fn resident(&self, guest: u32) -> u32 {
        self.map[guest as usize]
    }
    fn goto(&mut self, at: usize) {
        self.emit(jal((at as i32 - self.code.len() as i32) * 4))
    }
    fn link(&mut self, pc: u32) {
        self.links.push((self.code.len(), (pc / 4) as usize));
        self.emit(0)
    }
    fn bail(&mut self) {
        self.li(PC, self.pc);
        self.goto(self.exit)
    }
    fn guard(&mut self, cc: u32, a: u32, b: u32) {
        // A successful guard falls through. Out-of-line exits at the
        // same PC share their recovery code, including CALL rollback.
        self.exit_if(
            cc ^ 1,
            a,
            b,
            Recovery::Exit {
                pc: self.pc,
                call: self.in_call,
            },
        );
    }
    fn entry(&mut self) {
        self.emit(0x17 | X << 7);
        self.emit(jal((WORDS + 1) as i32 * 4));
        self.code.resize(WORDS + 2, 0);
        // No optional window may be dereferenced before this check.
        self.skip(1, REGS, 0, 1);
        self.emit(0x8067);
        self.i(0x7013, Y, REGS, 3);
        self.skip(0, Y, 0, 1);
        self.emit(0x8067);
        self.store(X, FRAME, 12, 2);
        self.store(12, FRAME, 48, 2);
        self.imm(SP, SP, (-64i32) as u32);
        for (i, r) in SAVE.into_iter().enumerate() {
            self.store(r, SP, i as u32 * 4, 2)
        }
        self.li(X, RAM);
        self.sub(MEM, MEM, X);
        for g in 1..32 {
            let r = self.resident(g);
            if r != 0 {
                self.i(0x2003, r, REGS, 4 * g)
            }
        }
        self.global();
        self.data();
        for (r, off) in [(NZ, 0), (OV, 4), (CY, 8), (PC, 64), (LEFT, 68)] {
            self.i(0x2003, r, FRAME, off)
        }
        #[cfg(feature = "sparc-jit-check")]
        self.mov(COUNT, 0);
        self.dispatch = self.code.len();
        self.li(X, TEXT);
        self.i(0x7013, Y, PC, 3);
        self.skip(1, Y, 0, 7);
        self.skip(7, PC, X, 6);
        self.i(0x2003, X, FRAME, 12);
        self.add(Y, X, PC);
        self.i(0x2003, Y, Y, 8);
        // Keep the RAM page tag live across direct links. Loading it
        // here also separates the table load from its first use.
        self.li(PC, RAM >> 20);
        self.add(X, X, Y);
        self.i(0x67, 0, X, 0);
        self.exit = self.code.len();
        for g in 1..32 {
            let r = self.resident(g);
            if r != 0 {
                self.store(r, REGS, 4 * g, 2)
            }
        }
        for (r, off) in [(NZ, 0), (OV, 4), (CY, 8), (PC, 64), (LEFT, 68)] {
            self.store(r, FRAME, off, 2)
        }
        #[cfg(feature = "sparc-jit-check")]
        self.store(COUNT, FRAME, 72, 2);
        for (i, r) in SAVE.into_iter().enumerate() {
            self.i(0x2003, r, SP, i as u32 * 4)
        }
        self.imm(SP, SP, 64);
        self.emit(0x8067);
        // Shared SAVE/RESTORE routine. X is the old CWP, Y the new
        // CWP. R retains the arithmetic result across the rotation.
        self.rotate = self.code.len();
        self.store(T, FRAME, 40, 2);
        self.store(Y, FRAME, 32, 2);
        for (window, save) in [(X, true), (Y, false)] {
            for (base, len) in [(8, 16), (24, 8)] {
                if base == 24 {
                    self.imm(window, window, 1);
                    self.i(0x7013, window, window, 7);
                }
                self.i(0x1013, T, window, 6);
                self.add(T, T, REGS);
                for i in 0..len {
                    let g = base + i;
                    if save {
                        let value = self.read(g, OV);
                        self.store(value, T, 128 + i * 4, 2);
                    } else {
                        let dst = self.destination(g, OV);
                        self.i(0x2003, dst, T, 128 + i * 4);
                        self.write(g, dst);
                    }
                }
            }
        }
        self.i(0x2003, OV, FRAME, 4);
        self.i(0x2003, T, FRAME, 40);
        self.emit(0x8067);
    }
    // A resident destination can receive the RV32 result directly.
    // Other writes use the caller's scratch register until writeback.
    fn destination(&self, g: u32, scratch: u32) -> u32 {
        match self.resident(g) {
            0 => scratch,
            r => r,
        }
    }
    fn read(&mut self, g: u32, temp: u32) -> u32 {
        let r = self.resident(g);
        if g == 0 || r != 0 {
            return r;
        }
        self.i(0x2003, temp, REGS, 4 * g);
        temp
    }
    fn write(&mut self, g: u32, value: u32) {
        if g == 0 {
            return;
        }
        let r = self.resident(g);
        if r == 0 {
            self.store(value, REGS, 4 * g, 2)
        } else {
            self.mov(r, value)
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
        let g = self.resident(6);
        self.li(DATA, RAM + 4096);
        self.sub(T, g, DATA);
        self.li(DATA, SIZE as u32 - 4096);
        self.i(0x3033, T, DATA, T);
        self.i(0x7013, DATA, g, 3);
        self.i(0x6033, T, T, DATA);
        self.mov(DATA, 0);
        let invalid = self.code.len();
        self.emit(0);
        // Reject any intersection of [g-4096, g) with the copied text.
        self.li(T, BASE + 1);
        self.sub(T, g, T);
        self.li(DATA, TEXT + 4095);
        self.i(0x3033, T, T, DATA);
        self.mov(DATA, 0);
        self.skip(1, T, 0, 2);
        self.imm(DATA, g, (-2048i32) as u32);
        self.add(DATA, MEM, DATA);
        self.patch(invalid, 1, T, 0);
    }
    // %g3 is the program's most frequently used data base. Maintain
    // either a pointer covering the entire RV32 displacement range in
    // non-code RAM or zero. No assumptions about the register value.
    fn global(&mut self) {
        let g = self.resident(3);
        self.li(GLOBAL, RAM + 2048);
        self.sub(T, g, GLOBAL);
        self.li(GLOBAL, BASE - RAM - 4096);
        self.i(0x3033, T, GLOBAL, T);
        self.i(0x7013, GLOBAL, g, 7);
        self.i(0x6033, T, T, GLOBAL);
        self.mov(GLOBAL, 0);
        self.skip(1, T, 0, 1);
        self.add(GLOBAL, MEM, g);
    }
    fn operand(&mut self, w: u32) -> u32 {
        if w & 8192 == 0 {
            return self.read(w & 31, Y);
        }
        let k = ((w as i32) << 19 >> 19) as u32;
        if k == 0 {
            return 0;
        }
        self.li(Y, k);
        Y
    }
    fn charge(&mut self, clocks: u32, n: u32) {
        self.imm(LEFT, LEFT, clocks.wrapping_neg());
        #[cfg(feature = "sparc-jit-check")]
        self.imm(COUNT, COUNT, n);
        let _ = n;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frequent_operands_stay_resident_without_displacing_the_abi() {
        // add %i7, %i6, %i5
        let map = allocation(&[0x80000000 | 29 << 25 | 31 << 14 | 30; 8]);
        assert_eq!((map[0], map[3], map[15], map[6]), (0, 16, 17, 19));
        assert!(map[29..].iter().all(|&r| r >= 20));
        for (i, &r) in map.iter().enumerate() {
            if r != 0 {
                assert!(!map[..i].contains(&r));
                assert!(r < PC && r != DATA);
                #[cfg(feature = "sparc-jit-check")]
                assert_ne!(r, COUNT);
            }
        }
    }

    #[test]
    fn linked_image_covers_the_last_delay_slot() {
        let mut text = vec![0x01000000; WORDS];
        text[WORDS - 2] = 0x10800001; // ba +4
        text[WORDS - 1] = 0x10800001; // cannot translate without its own slot
        let image = compile(&text).expect("fallback for a branch at the boundary");
        assert_eq!(image.1.text, TEXT);
        assert_eq!(image.1.bank, SIZE);
    }
}
