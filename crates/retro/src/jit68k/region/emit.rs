//! RV32IM + Zba/Zbb/Zbs. Keep all sixteen 68k registers live across
//! branches. Z tests NZ for zero. N is the sign of NZ xor CV. Arithmetic
//! sets NZ once and places carry and overflow in the low two bits of CV.
//! Bit operations can preserve N independently using bit 31 of CV.

mod budget;
mod bytes;
mod handoff;
mod live;
mod locality;
mod order;
#[cfg(any(feature = "board-bench", feature = "rv32-bench"))]
mod profile;
#[cfg(any(test, feature = "board-bench", feature = "rv32-bench"))]
mod relative;
mod returns;
mod scan;
mod schedule;
mod trace;

// Secondary bank used by 68040 chess engines.
pub(super) const HASH_BASE: u32 = 0x28_0000;
pub(super) const HASH_BYTES: usize = 0x10_0000;
pub(super) const TM_HASH_BASE: u32 = 0x8000_0000;
// All JAL displacements must fit signed 21 bits, including backward exits.
const MAX_WORDS: usize = 255 * 1024;
// A grouped instruction needs its own entry when resuming after a bus
// access or interrupt. Extension words can share the dispatch exit.
const RESUME_ENTRY: u32 = u32::MAX;
const P: u32 = 1;
const SP: u32 = 2;
const BASE: u32 = 5;
// ESP32-P4 Xespv post-incrementing 16-byte transfers in dense registers.
// esp.vld.128.ip q0,a5,16 and esp.vst.128.ip q0,a3,16.
const LOAD_Q0: u32 = 0x0313_809f;
const STORE_Q0: u32 = 0x8312_809f;
const EA: u32 = 6;
const V: u32 = 7;
const T: u32 = 8;
const STEPS: u32 = 9;
// Cycle-only callers free x9 for the checked host pointer to the A6 frame.
const FRAME: u32 = STEPS;
// After the entry check A5 is constant. Use its host register for
// the most frequently addressed data page until the next side exit.
const PAGE: u32 = A + 5;
const PAGE_OFFSET: u32 = 0x5000;
const NZ: u32 = 10;
const RAM: u32 = 11;
const LEFT: u32 = 12;
const X: u32 = 13;
const CV: u32 = 14;
const LIMIT: u32 = 15;
const D: u32 = 16;
const A: u32 = 24;
const SAVED: [u32; 13] = [1, 8, 9, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27];
const FIELDS: [u32; 6] = [P, LEFT, STEPS, X, CV, NZ];

use crate::jit68k::TraceMode;
use crate::rv32::exits::{Guard, SideExits};
use crate::rv32::{Emitter, jal};

// Side exits reconstruct logical flags from the destination or NZ.
// Narrow arithmetic also retains the untruncated sum or difference in V.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Flags {
    Logical(u32, u32),
    Narrow,
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Resume {
    Interpret(u32),
    Linked(u32),
    #[cfg(any(feature = "board-bench", feature = "rv32-bench"))]
    Original(usize),
    Cold(u32),
}
#[derive(Clone, Copy, PartialEq, Eq)]
struct Recovery {
    resume: Resume,
    pending: u32,
    prior: u32,
    flags: Option<Flags>,
    // Index into the current guard batch. The guard site can move during
    // block pruning, and two probes must never share a return address.
    rom_probe: Option<usize>,
    merge_byte: Option<u8>,
    replay: live::Replay,
}

// An immediately following Bcc can test the original operands. NZ and
// CV still describe the full guest state on either edge and on side exits.
#[derive(Clone, Copy)]
enum Predicate {
    Compare,
    Immediate(i32),
    Logical,
    MoveQuick(u32, i32),
}

struct Builder<'a> {
    predicate: Option<(u32, Predicate)>,
    classic: Option<super::classic::Map>,
    classic_a5: Option<u32>,
    text: &'a [u8],
    base: u32,
    ram_base: u32,
    rom: bool,
    anchor: Option<u32>,
    hash_bytes: usize,
    frame_checked: bool,
    memory: u32,
    prepay: bool,
    displacement: u32,
    aligned: bool,
    code: Vec<u32>,
    links: Vec<(usize, u32, bool)>,
    cold: Vec<(usize, u32)>,
    guards: Vec<Guard<Recovery>>,
    flags: Option<(usize, Flags)>,
    overwrites: bool,
    pending: u32,
    prior: u32,
    straight: bool,
    pc: u32,
    next: u32,
    cost: u32,
    exit: usize,
    dispatch: usize,
    predictions: &'static [u16],
    split_misses: bool,
    outline: bool,
    deferred: Vec<(usize, Recovery)>,
    replay_words: Vec<u32>,
}
impl SideExits for Builder<'_> {
    type Recovery = Recovery;
    // ROM retry (6), clocks (1), checked steps (3), flags (3), bail (3).
    const MAX_EXIT_WORDS: usize = 16;
    const FLUSH_AT: usize = 630;
    fn buffers(&mut self) -> (&mut Vec<u32>, &mut Vec<Guard<Self::Recovery>>) {
        (&mut self.code, &mut self.guards)
    }
    fn recover(&mut self, state: Self::Recovery) {
        let Recovery {
            resume,
            pending,
            prior,
            flags,
            rom_probe,
            merge_byte,
            replay,
        } = state;
        if let Some(index) = rom_probe {
            // A RAM miss leaves EA relative to BASE. Only the low 128 KiB
            // can use the biased ROM pointer. Otherwise refund as usual.
            let resume = self.guards[index].site + 2;
            self.add(EA, EA, BASE);
            self.i(0x5013, T, EA, 17);
            self.skip(1, T, 0, 3);
            self.i(0x2003, T, SP, 60);
            self.add(EA, EA, T);
            self.jump(resume);
        }
        if self.outline && matches!(resume, Resume::Interpret(_)) {
            // Leave a single JAL within branch range. Any ROM retry
            // above must stay local because it refers to a guard index.
            self.deferred.push((
                self.code.len(),
                Recovery {
                    rom_probe: None,
                    ..state
                },
            ));
            self.emit(0);
            return;
        }
        replay.emit(&self.replay_words, &mut self.code);
        if let Some(reg) = merge_byte {
            self.merge_clean(u32::from(reg), V, 0);
        }
        if pending != 0 {
            self.imm(LEFT, LEFT, 0u32.wrapping_sub(pending));
        }
        if prior != 0 {
            self.steps(prior);
        }
        match flags {
            Some(Flags::Logical(r, size)) => {
                if r != NZ {
                    self.sx(NZ, r, size);
                }
                self.mov(CV, 0);
            }
            Some(Flags::Narrow) => self.narrow_flags(),
            None => {}
        }
        match resume {
            Resume::Interpret(pc) => self.bail(pc),
            Resume::Linked(pc) => self.link(pc),
            #[cfg(any(feature = "board-bench", feature = "rv32-bench"))]
            Resume::Original(at) => self.jump(at),
            Resume::Cold(pc) => {
                self.cold.push((self.code.len(), pc));
                self.emit(0);
            }
        }
    }
}

impl Emitter for Builder<'_> {
    fn emit(&mut self, w: u32) {
        self.code.push(w)
    }
}
impl TraceMode {
    fn ordered(self) -> bool {
        !matches!(
            self,
            Self::Baseline
                | Self::Layout
                | Self::Inline
                | Self::Grouped
                | Self::InPlace
                | Self::Linear
                | Self::Strict
                | Self::Dense
        )
    }
}

impl Builder<'_> {
    fn jump(&mut self, to: usize) {
        self.emit(jal((to as i32 - self.code.len() as i32) * 4))
    }
    fn link(&mut self, pc: u32) {
        self.links.push((self.code.len(), pc, false));
        self.emit(0)
    }
    fn conditional(&mut self, skip: u32, a: u32, b: u32, pc: u32) {
        self.skip(skip, a, b, 1);
        self.links.push((self.code.len(), pc, true));
        self.emit(0)
    }
    fn bail(&mut self, pc: u32) {
        self.li(P, pc);
        self.jump(self.exit);
    }
    // Keep the common case straight-line. Failed checks on the same
    // instruction share a cold exit, before any guest state has changed.
    fn require(&mut self, cc: u32, a: u32, b: u32) {
        self.require_or_resume(cc, a, b, Resume::Interpret(self.pc));
    }
    fn require_or_resume(&mut self, cc: u32, a: u32, b: u32, resume: Resume) {
        self.exit_if(
            cc ^ 1,
            a,
            b,
            Recovery {
                resume,
                pending: self.pending,
                prior: self.prior,
                flags: None,
                rom_probe: None,
                merge_byte: None,
                replay: live::Replay::default(),
            },
        );
    }
    // Prefer placing cold exits after an unconditional transfer. Most
    // 68040 guards just refund clocks and return a PC. Charging every
    // guard for ROM retry, flags and replay would split hot code early.
    fn flush_exits(&mut self) -> Option<()> {
        if self.anchor.is_none() {
            return self.exits(false);
        }
        let Some(first) = self.guards.first() else {
            return Some(());
        };
        let span = self.code.len() - first.site;
        if span >= Self::FLUSH_AT / 3
            && (self.code.last().is_some_and(|w| w & 0xfff == 0x6f)
                || self.links.last().is_some_and(|&(site, _, conditional)| {
                    !conditional && site + 1 == self.code.len()
                }))
        {
            return self.exits(true);
        }
        if span + self.guards.len() * Self::MAX_EXIT_WORDS >= Self::FLUSH_AT {
            let mut words = span;
            for guard in &self.guards {
                let state = guard.recovery;
                words += 4 // PC, jump and possible clock refund
                    + 6 * usize::from(state.rom_probe.is_some())
                    + state.replay.len()
                    + 3 * usize::from(state.flags.is_some())
                    + 3 * usize::from(cfg!(feature = "m68k-jit-check") && state.prior != 0);
                if words >= Self::FLUSH_AT {
                    return self.exits(true);
                }
            }
        }
        Some(())
    }
    // The order and return hints refer to offsets in this 16 KiB
    // executable bank. Other maps retain their original linear layout.
    fn layout(&self) -> TraceMode {
        if self.rom
            && self.base == 0x101_8000
            && self.anchor == Some(0x101_cce0)
            && self.text.len() == 0x4000
        {
            TraceMode::current()
        } else {
            TraceMode::Baseline
        }
    }

    fn linear_pass(&mut self, targets: &[bool], _mode: TraceMode) -> Option<()> {
        #[cfg(any(feature = "board-bench", feature = "rv32-bench"))]
        {
            if !matches!(_mode, TraceMode::Baseline | TraceMode::Dense) {
                return self.profiled_pass(targets, _mode);
            }
        }
        let mut pc = 0;
        while pc < self.text.len() as u32 {
            pc = self.translate(pc, targets)?;
        }
        self.bail(self.text.len() as u32);
        Some(())
    }

    fn translate(&mut self, pc: u32, targets: &[bool]) -> Option<u32> {
        self.translate_path(
            pc,
            targets,
            #[cfg(any(feature = "board-bench", feature = "rv32-bench"))]
            &[],
            #[cfg(any(feature = "board-bench", feature = "rv32-bench"))]
            TraceMode::Baseline,
        )
    }

    fn translate_path(
        &mut self,
        pc: u32,
        targets: &[bool],
        #[cfg(any(feature = "board-bench", feature = "rv32-bench"))] mut path: &[u16],
        #[cfg(any(feature = "board-bench", feature = "rv32-bench"))] mode: TraceMode,
    ) -> Option<u32> {
        #[cfg(any(feature = "board-bench", feature = "rv32-bench"))]
        let tracing = !path.is_empty();
        #[cfg(not(any(feature = "board-bench", feature = "rv32-bench")))]
        let tracing = false;
        // Leave space for the pending exits and one unrolled instruction.
        // A bank full of repeated copies must not grow the buffer again.
        if self.code.len() + 1024 > MAX_WORDS {
            return None;
        }
        self.flush_exits()?;
        let start = self.code.len();
        let guards = self.guards.len();
        let label = &mut self.code[1 + pc as usize / 2];
        #[cfg(any(feature = "board-bench", feature = "rv32-bench"))]
        let original = *label;
        *label = ((start - 1) * 4) as u32;
        self.pc = pc;
        self.next = pc;
        self.cost = 0;
        self.frame_checked = false;
        self.flags = None;
        self.predicate = None;
        self.pending = 0;
        self.prior = 0;
        self.straight = false;
        let op = u16::from_be_bytes([self.text[pc as usize], self.text[pc as usize + 1]]);
        if self.anchor.is_some() && op & 0xf100 == 0x7000 && self.copy_loop(op) {
            return Some(self.next);
        }
        self.prepay = self.anchor.is_some() && op & 0xfff8 != 0x51c8 && op & 0xf1f8 != 0x20d8;
        if self.prepay {
            self.emit(0);
            self.require(5, LEFT, 0);
            self.steps(0);
            if !tracing && matches!(op & 0xf1f8, 0x9040 | 0xd040) {
                self.accumulate(u32::from(op));
            }
        } else if targets.is_empty() || self.anchor.is_some() {
            self.require(4, 0, LEFT);
        } else {
            self.li(T, 0);
            self.require(4, T, LEFT);
        }
        if self.instruction().is_none() {
            self.code.truncate(start);
            self.guards.truncate(guards);
            self.bail(pc);
            return Some(pc + 2);
        }
        // A straight-line block pays for clock and step accounting once.
        // Leave direct targets as entry points. Other intermediate PCs
        // receive standalone labels in the second pass. A side exit pays
        // only for the instructions preceding the failed check.
        let limit = if self.prepay {
            14
        } else if self.anchor.is_none() {
            6
        } else {
            0
        };
        #[cfg(any(feature = "board-bench", feature = "rv32-bench"))]
        let mut resume_scan = None;
        while self.prior < limit {
            #[cfg(any(feature = "board-bench", feature = "rv32-bench"))]
            let followed = if let Some((&dest, rest)) = path.split_first()
                && self.follow(u32::from(dest), targets, mode, &mut resume_scan)
            {
                self.guards[guards].recovery.resume = if original == 0 {
                    Resume::Cold(pc)
                } else {
                    Resume::Original(1 + original as usize / 4)
                };
                path = rest;
                true
            } else {
                false
            };
            #[cfg(not(any(feature = "board-bench", feature = "rv32-bench")))]
            let followed = false;
            if !followed && (!self.straight || targets.get(self.next as usize / 2) != Some(&false))
            {
                break;
            }
            let at = self.next as usize;
            let op = u16::from_be_bytes([self.text[at], self.text[at + 1]]);
            if op & 0xfff8 == 0x51c8
                || op & 0xf1f8 == 0x20d8
                || self.anchor.is_some()
                    && op & 0xf100 == 0x7000
                    && self.text[at + 2..]
                        .first_chunk::<2>()
                        .is_some_and(|&w| u16::from_be_bytes(w) & 0xf1f8 == 0x20d8)
            {
                break;
            }
            let last = self.code.len() - if self.prepay { 0 } else { 2 };
            let guards = self.guards.len();
            self.code.truncate(last);
            self.pc = self.next;
            self.pending = self.cost;
            self.prior += 1;
            self.straight = false;
            if self.instruction().is_none() {
                self.code.truncate(last);
                self.guards.truncate(guards);
                self.next = self.pc;
                self.cost = self.pending;
                self.prior -= 1;
                self.charge();
                break;
            }
            if self.genius() && self.code[1 + at / 2] == 0 {
                self.code[1 + at / 2] = RESUME_ENTRY;
            }
            // The final instruction may be the one crossing the deadline.
            self.code[start] = 0x13 | T << 7 | self.pending << 20;
        }
        if self.prepay {
            // Reserve the entire block. Cold exits refund any instructions
            // that failed a guard, including the initial deadline test.
            self.code[start] = 0x13 | LEFT << 7 | LEFT << 15 | self.cost.wrapping_neg() << 20;
            for g in &mut self.guards[guards..] {
                g.recovery.pending = g.recovery.pending.wrapping_sub(self.cost);
            }
            if cfg!(feature = "m68k-jit-check") {
                self.code[start + 3] |= (self.prior + 1) << 20;
                for g in &mut self.guards[guards + 1..] {
                    g.recovery.prior = g.recovery.prior.wrapping_sub(self.prior + 1);
                }
            }
        }
        if self.prior != 0 {
            #[cfg(any(feature = "board-bench", feature = "rv32-bench"))]
            if tracing {
                self.defer_clear(start + 2, guards + 1);
            }
            self.prune(start + 2, guards + 1);
        }
        #[cfg(any(feature = "board-bench", feature = "rv32-bench"))]
        if let Some(scan) = resume_scan {
            self.continue_at(self.next);
            return Some(scan);
        }
        Some(self.next)
    }

    // Drop overwritten registers (especially N/Z/C/V) within a block.
    // Guards observe every register. Leave relative jumps and two-path
    // ROM/RAM reads intact. Only unresolved links may move with the code.
    fn prune(&mut self, start: usize, guards: usize) {
        let mut live = u32::MAX;
        let end = (start..self.code.len())
            .find(|&i| {
                let w = self.code[i];
                w == 0 || w & 127 == 0x6f || w & 127 == 0x63 && w & 0xfe000f80 != 0
            })
            .unwrap_or(self.code.len());
        if self.code[end..]
            .iter()
            .any(|w| w & 127 == 0x6f && w >> 31 != 0)
        {
            return;
        }
        let mut first = end;
        for i in (start..end).rev() {
            let w = self.code[i];
            let op = w & 127;
            let d = 1 << ((w >> 7) & 31);
            match op {
                0x13 | 0x33 | 0x37 | 0x03 => {
                    if live & d == 0 {
                        self.code[i] = u32::MAX;
                        first = i;
                        continue;
                    }
                    live &= !d;
                }
                0x23 => (),
                0x63 if w & 0xfe000f80 == 0 => {
                    live = u32::MAX;
                    continue;
                }
                _ => {
                    live = u32::MAX;
                    continue;
                }
            }
            if op != 0x37 {
                live |= 1 << ((w >> 15) & 31);
            }
            if op == 0x33 || op == 0x23 {
                live |= 1 << ((w >> 20) & 31);
            }
        }
        if first == end {
            return;
        }
        let mut dst = first;
        let mut sites = self.guards[guards..]
            .iter_mut()
            .filter(|g| g.site >= first)
            .peekable();
        for src in first..self.code.len() {
            let w = self.code[src];
            if src < end && w == u32::MAX {
                continue;
            }
            if sites.peek().is_some_and(|g| g.site == src) {
                sites.next().expect("pending guard").site = dst;
            }
            self.code[dst] = w;
            dst += 1;
        }
        let removed = self.code.len() - dst;
        for (site, ..) in self
            .links
            .iter_mut()
            .rev()
            .take_while(|(site, ..)| *site >= first)
        {
            *site -= removed;
        }
        self.code.truncate(dst);
    }
    fn entry(&mut self) -> std::ops::Range<usize> {
        // The first jump skips the table. Offsets are relative to the table
        // itself. Only checked even offsets can reach the indirect jump.
        let table = self.text.len() / 2;
        self.emit(jal(((table + 1) * 4) as i32));
        self.code.resize(table + 1, 0);
        // AUIPC can only encode multiples of 4 KiB. For an odd number
        // of KiB of guest code (Berlin), finish the table address with
        // the signed low 12 bits instead of overwriting the register field.
        let offset = 0u32.wrapping_sub((table * 4) as u32);
        let hi = offset.wrapping_add(2048) & !4095;
        self.emit(hi | EA << 7 | 0x17);
        if offset != hi {
            self.imm(EA, EA, offset);
        }
        let role = self.v5_role();
        let stack = if self.hash_bytes != 0 || role.is_some() {
            80u32
        } else {
            64
        };
        self.imm(SP, SP, stack.wrapping_neg());
        if self.anchor.is_some() {
            self.li(V, 2048);
            self.skip(0, 13, 0, 1);
            self.add(13, 13, V);
            self.store(13, SP, 64, 2);
            self.store(0, SP, 68, 2);
        } else if self.hash_bytes != 0 || role.is_some() {
            self.store(13, SP, 64, 2);
        }
        for (i, r) in SAVED.into_iter().enumerate() {
            self.store(r, SP, 4 * i as u32, 2)
        }
        self.store(10, SP, 52, 2);
        self.store(EA, SP, 56, 2);
        if self.rom {
            if self.anchor.is_some() {
                self.li(T, 2048);
                self.add(12, 12, T);
            }
            self.store(12, SP, 60, 2);
        }
        let start = self.code.len();
        if let Some(expected) = self.classic_a5 {
            // ROM starts at zero. Use the spare base register to address
            // the middle of the data window with signed RV32 displacements.
            self.li(BASE, 0x2000);
            self.add(BASE, RAM, BASE);
            self.li(LIMIT, expected);
        } else {
            self.li(BASE, self.base);
            let limit = if self.genius() {
                // First word that cannot start a 32-bit read.
                0x1ffff
            } else {
                self.classic.map_or(0x8000, |m| m.ram) as u32
            };
            self.li(LIMIT, limit);
        }
        for i in 0..16 {
            self.i(0x2003, D + i, 10, 4 * i)
        }
        self.mov(T, 10);
        for (i, r) in FIELDS.into_iter().enumerate() {
            let slot = if r == STEPS && self.cache_status() {
                22
            } else {
                16 + i
            };
            self.i(0x2003, r, T, 4 * slot as u32)
        }
        // A5 is often a stable pointer into the data segment. Check the
        // assumption once on entry, before jumping to any guest label.
        let mut mismatch = None;
        if let Some(anchor) = self.anchor {
            // Bias RAM by half an immediate range. A whole 4 KiB
            // page now fits in the signed load/store displacement.
            self.li(T, 2048);
            self.add(RAM, RAM, T);
            self.frame();
            self.i(0x2003, T, SP, 52);
            self.i(0x2003, P, T, 64);
            self.li(T, anchor);
            self.skip(0, T, A + 5, 1);
            mismatch = Some(self.code.len());
            self.emit(0);
            self.li(T, PAGE_OFFSET);
            self.add(PAGE, RAM, T);
        }
        self.dispatch = self.code.len();
        self.i(0x2003, EA, SP, 56);
        self.i(0x20002033, T, P, EA); // sh1add
        self.i(0x2003, T, T, 0);
        self.add(T, EA, T);
        self.i(0x67, 0, T, 0);
        self.exit = self.code.len();
        if let Some(role) = role {
            self.handoff(role);
        }
        if let Some(site) = mismatch {
            self.code[site] = jal((self.exit - site) as i32 * 4);
        }
        if self.anchor.is_some() {
            self.i(0x2003, STEPS, SP, 68);
        }
        self.i(0x2003, T, SP, 52);
        for i in 0..16 {
            if D + i != PAGE || self.anchor.is_none() {
                self.store(D + i, T, 4 * i, 2)
            }
        }
        for (i, r) in FIELDS.into_iter().enumerate() {
            if r == STEPS && self.cache_status() {
                continue;
            }
            self.store(r, T, 64 + 4 * i as u32, 2)
        }
        let end = self.code.len();
        for (i, r) in SAVED.into_iter().enumerate() {
            self.i(0x2003, r, SP, 4 * i as u32)
        }
        self.imm(SP, SP, stack);
        self.emit(0x8067);
        start..end
    }

    // A6 may address any aligned frame in the first 8 KiB of data.
    // Recompute the pointer at entry and on every definition of A6.
    fn frame(&mut self) {
        self.predicate = None; // Clobbers both comparison operands.
        self.sub(FRAME, A + 6, BASE);
        self.li(T, !0x1ffc);
        self.i(0x7033, T, T, FRAME);
        self.li(P, 0x4000);
        self.add(FRAME, FRAME, RAM);
        self.skip(0, T, P, 1);
        self.mov(FRAME, 0);
    }
    fn fetch(&mut self) -> Option<u32> {
        let at = self.next as usize;
        let w = self.text.get(at..at + 2)?;
        self.next += 2;
        self.cost += 4;
        Some(u16::from_be_bytes([w[0], w[1]]) as u32)
    }
    fn constant(&mut self, size: u32) -> Option<u32> {
        let hi = self.fetch()?;
        Some(match size {
            0 => hi & 255,
            1 => hi,
            _ => hi << 16 | self.fetch()?,
        })
    }
    fn offset(&mut self, d: u32, s: u32, off: u32) {
        if off.wrapping_add(2048) < 4096 {
            self.imm(d, s, off)
        } else {
            self.li(T, off);
            self.add(d, s, T)
        }
    }
    fn sx(&mut self, d: u32, s: u32, size: u32) {
        if size == 2 {
            self.mov(d, s)
        } else {
            self.i(0x1013, d, s, 0x604 + size)
        }
    }
    fn zx(&mut self, d: u32, s: u32, size: u32) {
        match size {
            0 => self.i(0x7013, d, s, 255),
            1 => self.i(0x08004033, d, s, 0),
            _ => self.mov(d, s),
        }
    }
    fn nz(&mut self, s: u32, size: u32) {
        self.nz_from(s, size, s);
    }
    fn nz_from(&mut self, s: u32, size: u32, result: u32) {
        self.predicate = Some((self.next, Predicate::Logical));
        self.sx(NZ, s, size);
        self.mov(CV, 0);
        self.overwrites = true;
        self.flags = Some((
            self.code.len(),
            Flags::Logical(
                if (D..A).contains(&result) || result == 0 {
                    result
                } else {
                    NZ
                },
                size,
            ),
        ));
    }
    fn merge(&mut self, d: u32, s: u32, size: u32) {
        if size == 2 {
            self.mov(d, s);
            return;
        }
        if size == 1 {
            // Toggle only the low bits that differ. ZEXT.H keeps the
            // original high half intact without two shifts and an OR.
            self.i(0x4033, T, d, s);
            self.zx(T, T, 1);
            self.i(0x4033, d, d, T);
            return;
        }
        self.zx(T, s, size);
        self.merge_clean(d, T, size)
    }
    fn merge_clean(&mut self, d: u32, s: u32, size: u32) {
        if size == 2 {
            self.mov(d, s);
            return;
        }
        if size == 0 {
            self.i(0x7013, d, d, !255)
        } else {
            self.i(0x5013, d, d, 16);
            self.i(0x1013, d, d, 16)
        }
        self.i(0x6033, d, d, s);
    }

    // Fold the scale into Zba SH1ADD/SH2ADD/SH3ADD. A long index
    // can be read directly out of the resident guest register.
    fn indexed(&mut self, ext: u32, base: u32) -> Option<()> {
        if ext & 0x100 != 0 {
            return None;
        }
        let mut ix = D + (ext >> 12);
        if ext & 0x800 == 0 {
            self.sx(T, ix, 1);
            ix = T;
        }
        let shift = if self.classic.is_some() {
            0
        } else {
            (ext >> 9) & 3
        };
        if shift == 0 {
            self.add(EA, ix, base)
        } else {
            self.i(0x20000033 | shift << 13, EA, ix, base)
        }
        Some(())
    }

    // EA is a guest address. Delay postincrement and predecrement until
    // after the last check, including the A7 byte increment exception.
    fn addr(&mut self, ea: u32, size: u32) -> Option<()> {
        let reg = A + (ea & 7);
        if self.classic.is_some() && matches!(ea, 48..=55 | 59) {
            self.cost += 2;
        }
        match ea & 63 {
            16..=31 => self.mov(EA, reg),
            32..=39 => self.imm(EA, reg, 0u32.wrapping_sub(delta(reg, size))),
            40..=47 => {
                let off = self.fetch()? as i16 as i32 as u32;
                if reg == PAGE
                    && let Some(anchor) = self.anchor
                {
                    self.li(EA, anchor.wrapping_add(off))
                } else {
                    self.offset(EA, reg, off)
                }
            }
            48..=55 | 59 => {
                let pc = self.base + self.next;
                let ext = self.fetch()?;
                if ea == 53
                    && let Some(anchor) = self.anchor
                {
                    self.li(EA, anchor.wrapping_add_signed(ext as i8 as i32));
                    self.indexed(ext, EA)?;
                    return Some(());
                }
                if ea & 63 == 59 {
                    self.li(EA, pc);
                    self.indexed(ext, EA)?
                } else {
                    self.indexed(ext, reg)?
                }
                if ext & 255 != 0 {
                    self.imm(EA, EA, ext as i8 as i32 as u32)
                }
            }
            56 => {
                let v = self.fetch()? as i16 as i32 as u32;
                self.li(EA, v)
            }
            57 => {
                let v = self.constant(2)?;
                self.li(EA, v)
            }
            58 => {
                let pc = self.base + self.next;
                let v = self.fetch()?;
                self.li(EA, pc.wrapping_add_signed(v as i16 as i32))
            }
            _ => return None,
        }
        Some(())
    }
    fn advance(&mut self, ea: u32, size: u32) {
        let reg = A + (ea & 7);
        let step = delta(reg, size);
        match ea & 63 {
            24..=31 => self.imm(reg, reg, step),
            32..=39 => self.imm(reg, reg, 0u32.wrapping_sub(step)),
            _ => {}
        }
    }
    // A displacement from a guarded data base can be resolved at
    // translation time. Only naturally aligned, in-bank operands qualify.
    fn fixed(&mut self, ea: u32, size: u32) -> bool {
        let genius_frame = self.genius() && ea == 43;
        if !genius_frame && self.anchor.is_none() && (self.classic_a5.is_none() || ea != 45) {
            return false;
        }
        let Some(pair) = self
            .text
            .get(self.next as usize..)
            .and_then(|b| b.first_chunk())
        else {
            return false;
        };
        let disp = i16::from_be_bytes(*pair) as i32;
        if genius_frame {
            // Genius uses A3 as a frame pointer. Fold the displacement
            // only after checking the live register and the entire field.
            let frame = 0x7f00u32;
            let off = frame.wrapping_add_signed(disp);
            if off >= 0x20000 || off & ((1 << size) - 1) != 0 {
                return false;
            }
            self.li(T, super::GENIUS_RAM + frame);
            self.require(0, A + 3, T);
            let page = (off + 2048) & !4095;
            self.memory = if page == 0 {
                RAM
            } else {
                self.li(EA, page);
                self.add(EA, EA, RAM);
                EA
            };
            self.displacement = off.wrapping_sub(page);
            self.aligned = true;
            self.cost += 4;
            self.next += 2;
            return true;
        }
        if let Some(expected) = self.classic_a5 {
            let off = expected
                .wrapping_add_signed(disp)
                .wrapping_sub(self.ram_base);
            if !(0x1800..0x2800).contains(&off) || off & ((1 << size) - 1) != 0 {
                return false;
            }
            // Test the live register even when a previous instruction set A5.
            self.require(0, PAGE, LIMIT);
            self.cost += 4;
            self.next += 2;
            self.memory = BASE;
            self.displacement = off.wrapping_sub(0x2000);
            self.aligned = true;
            return true;
        }
        let Some(anchor) = self.anchor else {
            return false;
        };
        let off = match ea {
            45 => {
                let off = anchor.wrapping_add_signed(disp).wrapping_sub(self.ram_base);
                if !(0x4000..0x8000).contains(&off) || off & ((1 << size) - 1) != 0 {
                    return false;
                }
                if off & !4095 != PAGE_OFFSET {
                    self.li(EA, off & !4095);
                }
                off
            }
            46 if (0..4096).contains(&disp) && disp & ((1 << size) - 1) == 0 => {
                // A frame anywhere in the first 8 KiB of data can
                // address a further 4 KiB without touching guest code.
                if !self.frame_checked {
                    self.require(1, FRAME, 0);
                    self.frame_checked = true;
                }
                disp as u32
            }
            _ => return false,
        };
        self.next += 2;
        self.cost += 4;
        self.memory = if ea == 46 {
            FRAME
        } else if off & !4095 == PAGE_OFFSET {
            PAGE
        } else {
            self.add(EA, EA, RAM);
            EA
        };
        self.displacement = (off & 4095).wrapping_sub(2048);
        self.aligned = true;
        true
    }
    fn operand(&mut self, ea: u32, size: u32, write: bool) -> Option<()> {
        if !self.fixed(ea, size) {
            self.address_for_memory(ea, size, write)?;
        }
        Some(())
    }
    fn address_for_memory(&mut self, ea: u32, size: u32, write: bool) -> Option<()> {
        if self.genius() && (16..32).contains(&ea) && ea & 7 != 2 && (write || size < 2 || ea == 29)
        {
            // Fold (An) and (An)+ into the bank check. A2 also
            // addresses the hash bank. Only (A5)+ routinely reads
            // aligned long pointers, so keep split loads elsewhere.
            self.genius_aligned(A + (ea & 7), size, write);
            return Some(());
        }
        // d8(A5,Xn) has a constant base. Fold the bank subtraction
        // into that constant. A word index (even scaled by 8) cannot
        // reach the low ROM or wrap across zero in this address range.
        if ea == 53
            && let Some(anchor) = self.anchor
        {
            let at = self.next as usize;
            let ext = u16::from_be_bytes(*self.text.get(at..)?.first_chunk()?);
            if write || !self.rom || ext & 0x800 == 0 && (0x70000..0xfffb0000).contains(&anchor) {
                let ext = self.fetch()?;
                self.li(
                    EA,
                    anchor
                        .wrapping_sub(self.ram_base)
                        .wrapping_add_signed(ext as i8 as i32),
                );
                self.indexed(ext, EA)?;
                self.checked_offset(size, write, false, false);
                return Some(());
            }
        }
        let rom = !write
            && self.rom
            && !self.genius()
            && (self.classic.is_some() || self.text.len() == 4096 || matches!(ea, 48..=55));
        if self.anchor.is_some() && (16..32).contains(&ea) && (ea != 16 || size == 2) {
            self.sub(EA, A + (ea & 7), BASE);
            self.checked_offset(size, write, false, false);
            return Some(());
        }
        self.addr(ea, size)?;
        if rom && self.anchor.is_some() && self.base >= 0x20000 && size == 0 {
            // Keep the RAM hit straight-line. The cold ROM path rejoins
            // immediately after the ADD, at the same checked byte load.
            self.sub(EA, EA, BASE);
            let index = self.guards.len();
            self.require(6, EA, LIMIT);
            self.guards[index].recovery.rom_probe = Some(index);
            self.add(EA, EA, RAM);
            self.displacement = (-2048i32) as u32;
            self.memory = EA;
            self.aligned = false;
        } else if rom {
            self.i(
                0x5013,
                T,
                EA,
                self.classic.map_or(17, |m| m.rom.trailing_zeros()),
            );
            self.skip(1, T, 0, if size == 0 { 3 } else { 5 });
            if size != 0 {
                self.i(0x7013, T, EA, (1 << size) - 1);
                self.require(0, T, 0);
            }
            self.i(0x2003, T, SP, 60);
            self.add(EA, EA, T);
            let link = self.code.len();
            self.emit(0);
            self.pointer(size, false);
            self.code[link] = jal((self.code.len() - link) as i32 * 4);
        } else {
            self.data_pointer(ea, size, write);
        }
        Some(())
    }
    fn data_pointer(&mut self, ea: u32, size: u32, write: bool) {
        // Genius walks word fields in main RAM via d16(A2). Avoid
        // probing the hash bank on every iteration. An unexpected
        // address still falls back through the normal bus guard.
        if self.genius() && ea == 42 && size == 1 && !write {
            return self.pointer(size, false);
        }
        // The 040 probes the table via A0, the 030 engines via A2.
        // Select it only when the bus supplies the entire linear mapping.
        let base = match self.anchor {
            Some(_) if matches!(ea, 16 | 40) && size <= 1 => HASH_BASE,
            None if self.hash_bytes != 0 && matches!(ea, 18 | 26 | 34 | 42 | 50) => {
                if self.ram_base == super::GENIUS_RAM {
                    super::GENIUS_HASH
                } else {
                    TM_HASH_BASE
                }
            }
            _ => return self.primary_pointer(size, write),
        };
        self.li(T, base);
        self.sub(T, EA, T);
        self.i(0x5013, P, T, self.hash_bytes.trailing_zeros());
        let branch = self.code.len();
        self.skip(1, P, 0, 0);
        if size != 0 {
            self.i(0x7013, P, T, (1 << size) - 1);
            self.require(0, P, 0);
        }
        self.i(0x2003, EA, SP, 64);
        self.require(1, EA, 0);
        self.add(EA, EA, T);
        let link = self.code.len();
        self.emit(0);
        let delta = (self.code.len() - branch) as u32 * 4;
        self.code[branch] =
            (self.code[branch] & !0xf80) | (delta & 0x7e0) << 20 | (delta & 30) << 7;
        self.pointer(size, write);
        self.code[link] = jal((self.code.len() - link) as i32 * 4);
    }
    fn genius(&self) -> bool {
        self.classic.is_none() && self.text.len() == 0x8000 && self.ram_base == super::GENIUS_RAM
    }

    fn genius_aligned(&mut self, addr: u32, size: u32, write: bool) {
        self.i(0x1013, EA, addr, 0x680 | 31);
        self.aligned_page(T, EA, if write { 17 } else { 18 }, size);
        self.require(0, T, 0);
        self.add(EA, EA, RAM);
        self.displacement = 0;
        self.aligned = true;
        self.memory = EA;
    }

    fn primary_pointer(&mut self, size: u32, write: bool) {
        if self.genius() && write {
            // Stack and data stores in the lower half need just one
            // range/alignment check. All translated code is above it.
            self.genius_aligned(EA, size, true);
        } else {
            self.pointer(size, write);
        }
    }

    fn pointer(&mut self, size: u32, write: bool) {
        if self.genius() {
            // Subtracting 0x80000000 modulo 2^32 just flips the top bit.
            self.i(0x1013, EA, EA, 0x680 | 31); // binvi
            if !write && size == 2 {
                // Odd offsets rotate above LIMIT. An even offset must
                // leave at least two words before the end of RAM.
                self.i(0x5013, T, EA, 0x601);
                self.require(6, T, LIMIT);
            } else {
                self.aligned_page(T, EA, 18, size);
                self.require(0, T, 0);
                if write {
                    // The translated pages are contiguous and 4 KiB aligned.
                    self.i(0x5013, T, EA, 12);
                    self.imm(T, T, ((self.base - self.ram_base) >> 12).wrapping_neg());
                    self.i(0x3013, T, T, 8);
                    self.require(0, T, 0);
                }
            }
            self.add(EA, EA, RAM);
            self.displacement = 0;
            self.aligned = false;
            self.memory = EA;
            return;
        }
        let large = self.classic.is_none() && self.text.len() == 0x8000;
        let relocated = large && self.ram_base != 0;
        if relocated || (self.ram_base != self.base && !large) {
            self.li(T, self.ram_base);
            self.sub(EA, EA, T);
        } else if !large {
            self.sub(EA, EA, BASE);
        }
        self.checked_offset(size, write, large, relocated);
    }
    fn checked_offset(&mut self, size: u32, write: bool, large: bool, megabyte: bool) {
        self.displacement = if self.anchor.is_some() {
            (-2048i32) as u32
        } else {
            0
        };
        self.aligned = false;
        self.memory = EA;
        if write && size != 0 && self.anchor.is_some() {
            // Rotate the low alignment bits into the page number. Only
            // an aligned access to page one (0x4000..0x8000) may write.
            self.aligned_page(T, EA, 14, size);
            self.imm(T, T, u32::MAX);
            self.require(0, T, 0);
            self.add(EA, EA, RAM);
            return;
        }
        if size != 0 {
            self.i(0x7013, T, EA, if write { (1 << size) - 1 } else { 1 });
            self.require(0, T, 0)
        }
        if !write && size == 2 {
            self.li(
                T,
                if megabyte {
                    0x100000 - 4
                } else if large {
                    0x40000 - 4
                } else {
                    self.classic.map_or(0x8000, |m| m.ram) as u32 - 4
                },
            );
            self.require(7, T, EA);
            self.add(EA, EA, RAM);
            return;
        }
        if let Some(map) = self.classic {
            if self.classic_a5.is_some() {
                self.i(0x5013, T, EA, map.ram.trailing_zeros());
                self.require(0, T, 0);
            } else {
                self.require(6, EA, LIMIT);
            }
            self.add(EA, EA, RAM);
            return;
        }
        if large {
            if write {
                // Exclude the two 16 KiB pages occupied by translated code.
                self.i(0x5013, T, EA, 14);
                self.imm(T, T, ((self.base - self.ram_base) >> 14).wrapping_neg());
                self.i(0x3013, T, T, 2);
                self.require(0, T, 0);
            }
            self.i(0x5013, T, EA, if megabyte { 20 } else { 18 });
        } else if write {
            self.i(0x5013, T, EA, 14);
            self.imm(T, T, u32::MAX);
        } else {
            self.require(6, EA, LIMIT);
            self.add(EA, EA, RAM);
            return;
        }
        self.require(0, T, 0);
        self.add(EA, EA, RAM);
    }
    fn load(&mut self, size: u32) {
        self.load_raw(size);
        if size != 0 {
            self.i(0x5013, V, V, 0x698)
        }
        if size == 1 {
            self.i(0x5013, V, V, 16)
        }
    }
    fn load_raw(&mut self, size: u32) {
        let off = self.displacement;
        if size == 2 && self.aligned {
            self.i(0x2003, V, self.memory, off);
        } else if size == 2 {
            self.i(0x5003, V, self.memory, off);
            self.i(0x5003, T, self.memory, off.wrapping_add(2));
            self.i(0x1013, T, T, 16);
            self.i(0x6033, V, V, T);
        } else {
            self.i([0x4003, 0x5003][size as usize], V, self.memory, off);
        }
        self.cost += if self.classic.is_some() && size == 2 {
            8
        } else {
            4
        };
    }
    fn write(&mut self, size: u32) {
        self.write_from(size, V)
    }
    fn write_from(&mut self, size: u32, mut src: u32) {
        if size != 0 {
            self.i(0x5013, T, src, 0x698);
            if size == 1 {
                self.i(0x5013, T, T, 16)
            }
            src = T;
        }
        self.store_raw(size, src);
    }
    fn store_raw(&mut self, size: u32, src: u32) {
        self.store(src, self.memory, self.displacement, size);
        self.cost += if self.classic.is_some() && size == 2 {
            8
        } else {
            4
        };
    }
    fn read_memory(&mut self, ea: u32, size: u32) -> Option<()> {
        if self.classic.is_some() && (32..40).contains(&ea) {
            self.cost += 2;
        }
        self.operand(ea, size, false)
    }
    fn read(&mut self, ea: u32, size: u32) -> Option<()> {
        match ea & 63 {
            0..=7 => self.mov(V, D + (ea & 7)),
            13 if size != 0 && self.anchor.is_some() => self.li(V, self.anchor?),
            8..=15 if size != 0 => self.mov(V, A + (ea & 7)),
            60 => {
                let v = self.constant(size)?;
                self.li(V, v)
            }
            _ => {
                self.read_memory(ea, size)?;
                self.load(size)
            }
        }
        Some(())
    }
    // Sign extension preserves the unsigned ordering of the low field.
    // V is set exactly when truncation changes the signed mathematical sum.
    fn math(&mut self, dst: u32, src: u32, size: u32, sub: bool, cmp: bool) {
        self.overwrites = true;
        self.sx(T, dst, size);
        self.sx(P, src, size);
        let carry = if cmp { CV } else { X };
        if sub {
            self.i(0x3033, carry, T, P);
            self.sub(V, T, P);
        } else {
            self.add(V, T, P)
        }
        self.sx(NZ, V, size);
        if !sub {
            self.i(0x3033, carry, NZ, T)
        }
        if !cmp && size < 2 {
            self.narrow_flags();
            if self.prepay && (D..A).contains(&dst) {
                self.flags = Some((self.code.len(), Flags::Narrow));
            }
            return;
        }
        // A compare has no destination, leaving V and EA free for overflow.
        let (overflow, tmp) = if cmp {
            self.predicate = Some((self.next, Predicate::Compare));
            (V, EA)
        } else {
            (T, P)
        };
        if size == 2 {
            self.i(0x4033, overflow, T, NZ);
            self.i(if sub { 0x40004033 } else { 0x4033 }, tmp, P, NZ);
            self.i(0x7033, overflow, overflow, tmp);
            self.i(0x5013, overflow, overflow, 31);
        } else {
            self.i(0x4033, overflow, V, NZ);
            self.i(0x3033, overflow, 0, overflow);
        }
        self.i(0x20002033, CV, overflow, carry);
    }
    fn narrow_flags(&mut self) {
        // A byte or word overflows exactly when sign extension changes
        // the full precision result. Carry is already available in X.
        self.i(0x4033, T, V, NZ);
        self.i(0x3033, T, 0, T);
        self.i(0x20002033, CV, T, X);
    }
    fn math_imm(&mut self, dst: u32, value: u32, size: u32, sub: bool, cmp: bool) {
        let k = match size {
            0 => value as i8 as i32,
            1 => value as i16 as i32,
            _ => value as i32,
        };
        // SLTIU sign-extends its 12-bit literal before unsigned comparison.
        // Subtraction must encode both the comparison and the negation.
        if !(-2048..=2047).contains(&k) || (sub && k == -2048) {
            self.li(P, k as u32);
            return self.math(dst, P, size, sub, cmp);
        }
        self.overwrites = true;
        self.sx(T, dst, size);
        let carry = if cmp { CV } else { X };
        if sub {
            self.i(0x3013, carry, T, k as u32);
        }
        let delta = if sub { -k } else { k };
        self.imm(V, T, delta as u32);
        self.sx(NZ, V, size);
        if !sub {
            self.i(0x3033, carry, NZ, T);
        }
        // Adding a positive constant overflows iff the signed result
        // decreased. A negative constant reverses the comparison.
        let overflow = if cmp {
            self.predicate = Some((self.next, Predicate::Immediate(k)));
            V
        } else {
            T
        };
        if delta < 0 {
            self.i(0x2033, overflow, T, NZ); // slt
        } else {
            self.i(0x2033, overflow, NZ, T);
        }
        self.i(0x20002033, CV, overflow, carry);
    }
    // Classic ROMs run to a clock deadline. Use x9 for the read-only
    // V5 latch snapshot until the next handoff. On other boards the
    // sentinel never matches. Checked runs count steps for replay.
    fn cache_status(&self) -> bool {
        !cfg!(feature = "m68k-jit-check") && self.classic.is_some_and(|map| !map.count_steps)
    }
    fn steps(&mut self, n: u32) {
        if self.cache_status() {
            return;
        }
        if self.anchor.is_none() {
            self.imm(STEPS, STEPS, n);
        } else if cfg!(feature = "m68k-jit-check") {
            self.i(0x2003, T, SP, 68);
            self.imm(T, T, n);
            self.store(T, SP, 68, 2);
        }
    }
    fn charge(&mut self) {
        if !self.prepay {
            self.imm(LEFT, LEFT, 0u32.wrapping_sub(self.cost));
            self.steps(self.prior + 1);
        }
    }
    fn push_address(&mut self, address: u32) -> Option<()> {
        self.addr(39, 2)?;
        self.primary_pointer(2, true);
        self.li(T, address.swap_bytes());
        self.store(T, self.memory, self.displacement, 2);
        self.cost += if self.classic.is_some() { 8 } else { 4 };
        self.advance(39, 2);
        Some(())
    }
    // Return the inverted condition for the even member of each Bcc pair.
    fn direct_condition(&mut self, cc: u32) -> Option<(u32, u32, u32)> {
        let (next, predicate) = self.predicate?;
        if next != self.pc {
            return None;
        }
        if matches!(predicate, Predicate::Logical | Predicate::MoveQuick(..)) {
            // Logical operations clear both carry and overflow.
            return match cc {
                2 | 3 => Some((0, NZ, 0)),
                10..=13 => Some((4, NZ, 0)),
                14 | 15 => Some((5, 0, NZ)),
                _ => None,
            };
        }
        if matches!(cc, 10 | 11) {
            return Some((4, NZ, 0));
        }
        let rhs = match predicate {
            Predicate::Compare => P,
            Predicate::Immediate(0) => 0,
            Predicate::Immediate(k) if matches!(cc, 2 | 3 | 12..=15) => {
                self.li(P, k as u32);
                P
            }
            _ => return None,
        };
        match cc {
            2 | 3 => Some((7, rhs, T)),   // unsigned <=
            4 | 5 => Some((6, T, rhs)),   // unsigned <
            12 | 13 => Some((4, T, rhs)), // signed <
            14 | 15 => Some((5, rhs, T)), // signed <=
            _ => None,
        }
    }
    fn branch(&mut self, cc: u32, target: u32) -> Option<()> {
        if target & 1 != 0 || target >= self.text.len() as u32 {
            return None;
        }
        if self.classic.is_some() {
            self.cost = 10
        }
        if cc == 1 {
            self.push_address(self.base + self.next)?;
        }
        self.charge();
        let cond = match cc {
            _ if let Some(cond) = self.direct_condition(cc) => cond,
            0 | 1 => {
                self.link(target);
                return Some(());
            }
            2 | 3 => {
                self.i(0x7013, T, CV, 1);
                self.i(0x3013, V, NZ, 1);
                self.i(0x6033, T, T, V);
                (1, T, 0)
            }
            4 | 5 => {
                self.i(0x7013, T, CV, 1);
                (1, T, 0)
            }
            6 | 7 => (0, NZ, 0),
            8 | 9 => {
                self.i(0x7013, T, CV, 2);
                (1, T, 0)
            }
            10 | 11 => {
                self.i(0x4033, T, NZ, CV);
                (4, T, 0)
            }
            12..=15 => {
                // Signed comparison: N xor V, optionally combined with Z.
                self.i(0x1013, T, CV, 30);
                self.i(0x4033, T, T, NZ);
                self.i(0x4033, T, T, CV);
                if cc >= 14 {
                    self.i(0x3013, V, NZ, 1);
                    self.sub(V, 0, V);
                    self.i(0x6033, T, T, V);
                }
                (4, T, 0)
            }
            _ => return None,
        };
        self.conditional(cond.0 ^ (cc & 1), cond.1, cond.2, target);
        if self.classic.is_some() {
            // The untaken path takes 8 clocks with a byte displacement, 12 with a word.
            self.imm(
                LEFT,
                LEFT,
                if self.next - self.pc == 2 {
                    2
                } else {
                    (-2i32) as u32
                },
            );
        }
        Some(())
    }
    // MOVE.W d16(A5),Dn followed by ADD.W/SUB.W from the checked
    // data page to the same register. The block has prepaid its clocks.
    // No intermediate result can escape through an I/O or alignment
    // guard. Only the final arithmetic sets the visible flags, including X.
    fn word_sum(&mut self, dn: u32) {
        let anchor = self.anchor.expect("prepaid A5 block");
        let page = self.ram_base.wrapping_add(PAGE_OFFSET);
        let mut terms = self.text[self.next as usize..]
            .as_chunks::<4>()
            .0
            .iter()
            .take((14 - self.prior) as usize)
            .map_while(|&[a, b, h, l]| {
                let op = u16::from_be_bytes([a, b]);
                let off = anchor
                    .wrapping_add_signed(i16::from_be_bytes([h, l]) as i32)
                    .wrapping_sub(page);
                (matches!(op & 0xf1ff, 0xd06d | 0x906d)
                    && D + u32::from(op >> 9 & 7) == dn
                    && off < 4096
                    && off & 1 == 0)
                    .then_some((a >> 4 == 9, off.wrapping_sub(2048)))
            })
            .fuse()
            .peekable();
        if terms.peek().is_none() {
            self.merge_clean(dn, V, 1);
            self.nz(dn, 1);
            return;
        }
        self.mov(EA, V);
        while let Some((sub, disp)) = terms.next() {
            self.memory = PAGE;
            self.displacement = disp;
            self.load(1);
            self.next += 4;
            self.cost += 8;
            self.prior += 1;
            if terms.peek().is_none() {
                self.math(EA, V, 1, sub, false);
                self.merge(dn, V, 1);
            } else if sub {
                self.sub(EA, EA, V);
            } else {
                self.add(EA, EA, V);
            }
        }
    }

    // ADD.W/SUB.W Ds,Dd followed by DBRA Dc back to the arithmetic.
    // The entry guard already reserved four clocks. Keep one ordinary
    // arithmetic operation to establish all flags, including X, and leave
    // the terminal DBRA to the normal path. Only distinct registers qualify.
    fn accumulate(&mut self, op: u32) {
        let Some(&[0x51, branch @ 0xc8..=0xcf, 0xff, 0xfc]) =
            self.text.get(self.pc as usize + 2..self.pc as usize + 6)
        else {
            return;
        };
        let src = D + (op & 7);
        let dst = D + (op >> 9 & 7);
        let count = D + u32::from(branch & 7);
        if src == dst || count == src || count == dst {
            return;
        }
        self.li(V, 12);
        self.i(0x02005033, P, LEFT, V);
        self.zx(T, count, 1);
        self.i(0x0a005033, P, P, T);
        self.sub(count, count, P);
        self.i(0x02000033, V, P, V);
        self.sub(LEFT, LEFT, V);
        if cfg!(feature = "m68k-jit-check") {
            self.i(0x2003, T, SP, 68);
            self.i(0x20002033, T, P, T);
            self.store(T, SP, 68, 2);
        }
        self.i(0x02000033, V, P, src);
        if op >> 12 == 9 {
            self.sub(V, dst, V)
        } else {
            self.add(V, dst, V)
        }
        self.merge(dst, V, 1);
    }

    // MOVEQ #n,Dc / repeated MOVE.L (As)+,(Ad)+ / DBRA Dc,back.
    // Only the entry through MOVEQ has a known trip count. The normal
    // second pass still supplies independent labels inside the loop.
    fn copy_loop(&mut self, op: u16) -> bool {
        let count = u32::from(op & 255) + 1;
        if !(2..=16).contains(&count) {
            return false;
        }
        let body = &self.text[self.pc as usize + 2..];
        let Some(&first) = body.first_chunk::<2>() else {
            return false;
        };
        let mov = u16::from_be_bytes(first);
        let src = A + u32::from(mov & 7);
        let dst = A + u32::from(mov >> 9 & 7);
        if mov & 0xf1f8 != 0x20d8
            || src == dst
            || [src, dst].iter().any(|&r| r == PAGE || r == A + 6)
        {
            return false;
        }
        let n = body
            .as_chunks::<2>()
            .0
            .iter()
            .take(16)
            .take_while(|&&w| w == first)
            .count();
        let Some(&[0x51, db, hi, lo]) = body[n * 2..].first_chunk::<4>() else {
            return false;
        };
        let reg = u32::from(op >> 9 & 7);
        let n = n as u32;
        let clocks = 4 + count * (12 * n + 8);
        if db != (0xc8 | reg as u8)
            || i16::from_be_bytes([hi, lo]) != -2 * (n as i16 + 1)
            || clocks > 2048
        {
            return false;
        }
        // Check the whole transfer before touching RAM. Keep the original
        // load/store order, including for overlapping copies. The last DBRA
        // may cross the deadline, but must start strictly before it.
        self.copy_bounds(src, dst, 4 * n * count, clocks - 8);
        let mode = match self.layout() {
            mode if mode.vector_loop() && (n != 16 || count != 4) => TraceMode::LongCounted,
            mode => mode,
        };
        let looped = mode.vector_loop();
        let packed = looped
            || matches!(
                mode,
                TraceMode::Packed | TraceMode::Paired | TraceMode::Vector
            );
        let split = looped && mode != TraceMode::CompactBurst;
        if packed && !split {
            self.unbias_copy();
        }
        let end = self.wide_copy(n * count, mode, D + reg);
        if split {
            self.unbias_copy();
        }
        // Keep a short scalar fallback in the looped variants. The
        // guest registers and clocks below use the original trip count.
        let chunk = if looped { 4 } else { n };
        self.li(D + reg, if looped { 16 } else { count });
        let top = self.code.len();
        self.copy_words(chunk, if packed { 0 } else { 2048 });
        self.imm(EA, EA, 4 * chunk);
        self.imm(V, V, 4 * chunk);
        self.copy_back_edge(D + reg, top);
        if let Some(site) = end {
            self.code[site] = jal((self.code.len() - site) as i32 * 4);
        }
        self.li(D + reg, 65535);
        self.copy_result(src, dst, 4 * n * count);
        self.steps(1 + count * (n + 1));
        self.imm(LEFT, LEFT, clocks.wrapping_neg());
        self.next = self.pc + 6 + n * 2;
        true
    }

    fn unbias_copy(&mut self) {
        // Make the word offsets encodable by C.LW and C.SW.
        self.imm(EA, EA, (-2048i32) as u32);
        self.imm(V, V, (-2048i32) as u32);
    }

    fn copy_back_edge(&mut self, counter: u32, top: usize) {
        self.imm(counter, counter, u32::MAX);
        self.emit(super::compact::branch(
            0x1063 | counter << 15,
            ((top as i32 - self.code.len() as i32) * 4) as u32,
        ));
    }

    // Two aligned words can only alias at group boundaries. For PIE
    // require disjoint spans too. Never depend on forwarding between
    // vector stores and subsequent vector or scalar loads.
    fn wide_copy(&mut self, words: u32, mode: TraceMode, counter: u32) -> Option<usize> {
        let group = match mode {
            TraceMode::Paired => 2,
            m if m == TraceMode::Vector || m.vector_loop() => 4,
            _ => return None,
        };
        if !(16..=64).contains(&words) || !words.is_multiple_of(group) {
            return None;
        }
        self.i(0x6033, T, EA, V);
        self.i(0x7013, T, T, group * 4 - 1);
        if group == 4 {
            // Unsigned (dst - src + span - 1) < 2*span - 1 covers
            // overlap in either direction, including identical pointers.
            let span = words * 4;
            self.sub(NZ, V, EA);
            self.imm(NZ, NZ, span - 1);
            self.i(0x3013, NZ, NZ, 2 * span - 1);
            self.i(0x6033, T, T, NZ);
        }
        let branch = self.code.len();
        self.emit(0);
        // The common bias is a multiple of 16 and cancels in
        // the distance check. Stream and Burst defer its removal
        // to keep the size of the original 256-byte copy body.
        let looped = mode.vector_loop();
        if looped && mode != TraceMode::CompactBurst {
            self.unbias_copy();
        }
        let chunk = if looped { 32 } else { words };
        if looped {
            self.li(counter, 2);
        }
        // Host unit tests inspect the encoded P4 image without executing it.
        let pie = group == 4
            && (crate::jit68k::P4_XESPV || cfg!(all(test, not(target_arch = "riscv32"))));
        if pie {
            // The final source word is unchanged across this transfer.
            self.i(0x2003, T, EA, words * 4 - 4);
        }
        let top = self.code.len();
        if pie {
            let width = if matches!(mode, TraceMode::Burst | TraceMode::CompactBurst) {
                4
            } else {
                1
            };
            for _ in 0..chunk / (4 * width) {
                for q in 0..width {
                    self.emit(LOAD_Q0 | q << 10);
                }
                for q in 0..width {
                    self.emit(STORE_Q0 | q << 10);
                }
            }
        } else {
            // Two independent loads on RV32. Model four-word transfers
            // on machines without Xespv for differential testing.
            let regs = &[CV, P, NZ, T][4 - group as usize..];
            for i in 0..chunk / group {
                let offset = i * group * 4;
                for (j, &reg) in regs.iter().enumerate() {
                    self.i(0x2003, reg, EA, offset + 4 * j as u32);
                }
                for (j, &reg) in regs.iter().enumerate() {
                    self.store(reg, V, offset + 4 * j as u32, 2);
                }
            }
            if looped {
                self.imm(EA, EA, chunk * 4);
                self.imm(V, V, chunk * 4);
            }
        }
        if looped {
            self.copy_back_edge(counter, top);
        }
        let end = self.code.len();
        self.emit(0);
        self.code[branch] =
            super::compact::branch(0x1063 | T << 15, ((self.code.len() - branch) * 4) as u32);
        Some(end)
    }

    fn copy_bounds(&mut self, src: u32, dst: u32, span: u32, before_last: u32) {
        self.li(T, before_last);
        self.require(4, T, LEFT);
        self.sub(EA, src, BASE);
        self.sub(V, dst, BASE);
        self.i(0x6033, T, EA, V);
        self.i(0x7013, T, T, 3);
        self.require(0, T, 0);
        self.li(T, 0x8000 - span);
        self.require(7, T, EA);
        self.require(7, T, V);
        self.i(0x5013, T, V, 14);
        self.require(1, T, 0);
        self.add(EA, EA, RAM);
        self.add(V, V, RAM);
    }
    // Interleaving preserves the guest's order even for overlapping ranges.
    fn copy_words(&mut self, n: u32, bias: u32) {
        for at in 0..n {
            let off = (at * 4).wrapping_sub(bias);
            self.i(0x2003, T, EA, off);
            self.store(T, V, off, 2);
        }
    }
    fn copy_result(&mut self, src: u32, dst: u32, span: u32) {
        self.imm(src, src, span);
        self.imm(dst, dst, span);
        self.i(0x5013, NZ, T, 0x698);
        self.mov(CV, 0);
    }
    fn copies(&mut self, src: u32, dst: u32, n: u32) {
        self.copy_bounds(src, dst, 4 * n, 12 * (n - 1));
        self.copy_words(n, if self.anchor.is_some() { 2048 } else { 0 });
        self.copy_result(src, dst, 4 * n);
        self.steps(n);
        self.imm(LEFT, LEFT, 0u32.wrapping_sub(n * 12));
        self.next = self.pc + n * 2;
    }

    // Save and restore a set of registers with a single range check.
    // Exclude A7 in stack masks because the two engine generations
    // differ when predecrement aliases the base register.
    fn movem(&mut self, op: u32) -> Option<()> {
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
        let sp = A + 7;
        let (lo, len) = if let Some(map) = self.classic {
            (0, map.ram as u32)
        } else {
            (0x4000, 0x4000)
        };
        if displaced {
            let disp = self.fetch()? as i16 as i32;
            self.li(T, self.ram_base.wrapping_add_signed(-disp));
            self.sub(EA, A + (op & 7), T);
        } else {
            self.li(T, self.ram_base + lo + if pop { 0 } else { span });
            self.sub(EA, sp, T);
        }
        // A 68000 interrupt stacks six bytes before saving registers.
        // Its stack may be word-aligned even when the data are longs.
        let halves = displaced || self.classic.is_some();
        self.i(0x7013, T, EA, if halves { 1 } else { 3 });
        self.require(0, T, 0);
        // The extra 68000 read after a restore must also stay in RAM.
        self.li(
            T,
            len - span - if pop && self.classic.is_some() { 2 } else { 0 },
        );
        self.require(7, T, EA);
        self.add(EA, EA, RAM);
        if lo != 0 {
            self.li(T, lo);
            self.add(EA, EA, T);
        }
        let mut off = if self.anchor.is_some() {
            (-2048i32) as u32
        } else {
            0
        };
        for r in 0..16 {
            if mask & (1 << if pop || displaced { r } else { 15 - r }) == 0 {
                continue;
            }
            if pop {
                if halves {
                    self.i(0x5003, T, EA, off);
                    self.i(0x5003, V, EA, off + 2);
                    self.i(0x1013, V, V, 16);
                    self.i(0x6033, T, T, V);
                } else {
                    self.i(0x2003, T, EA, off);
                }
                self.i(0x5013, D + r, T, 0x698);
            } else {
                self.i(0x5013, T, D + r, 0x698);
                if halves {
                    self.store(T, EA, off, 1);
                    self.i(0x5013, T, T, 16);
                    self.store(T, EA, off + 2, 1);
                } else {
                    self.store(T, EA, off, 2);
                }
            }
            off = off.wrapping_add(4);
        }
        if !displaced {
            self.imm(sp, sp, if pop { span } else { span.wrapping_neg() });
        }
        self.cost += if self.classic.is_some() {
            8 * n + 4 * u32::from(pop)
        } else {
            4 * n
        };
        Some(())
    }
    // ADDX/SUBX on byte and word registers. The signed result fits RV32.
    // Sticky Z may only be cleared. OR its previous nonzero test into
    // the low bit of NZ, leaving the new sign intact.
    fn extended(&mut self, dst: u32, src: u32, size: u32, sub: bool) {
        let op = if sub { 0x40000033 } else { 0x33 };
        self.sx(T, dst, size);
        self.sx(P, src, size);
        self.i(op, V, T, P);
        self.i(op, V, V, X);
        self.zx(T, dst, size);
        self.zx(P, src, size);
        self.i(op, T, T, P);
        self.i(op, T, T, X);
        self.i(0x5013, X, T, 0x480 | (8 << size));
        self.sx(T, V, size);
        self.i(0x4033, CV, T, V);
        self.i(0x3033, CV, 0, CV);
        self.i(0x20002033, CV, CV, X);
        self.i(0x3033, NZ, 0, NZ);
        self.i(0x6033, NZ, NZ, T);
        self.merge(dst, V, size);
    }
    fn instruction(&mut self) -> Option<()> {
        let start = self.code.len();
        let links = self.links.len();
        let guards = self.guards.len();
        let flags = self.flags.take();
        self.overwrites = false;
        let result = self.lower();
        // Keep the entry invariant through direct and indirect branches.
        // An instruction defining A5 must execute in the interpreter.
        if self.anchor.is_some() {
            let mut changed = false;
            for w in &self.code[start..] {
                // Only a memory base may use the host pointer. Reject
                // unhandled guest reads (including indexed addressing).
                let op = w & 127;
                if matches!(op, 0x13 | 0x33 | 0x63) && (w >> 15) & 31 == PAGE
                    || matches!(op, 0x23 | 0x33 | 0x63) && (w >> 20) & 31 == PAGE
                {
                    self.links.truncate(links);
                    return None;
                }
                if matches!(op, 0x03 | 0x13 | 0x33 | 0x37) {
                    let rd = (w >> 7) & 31;
                    if rd == A + 5 {
                        self.links.truncate(links);
                        return None;
                    }
                    if rd == A + 6 {
                        changed = true;
                    }
                }
            }
            if changed {
                self.frame_checked = false;
                self.frame();
            }
        }
        if self.prepay
            && self.straight
            && result.is_some()
            && self.overwrites
            && let Some((at, f)) = flags
        {
            let remove = match f {
                Flags::Logical(r, _) if at == start => {
                    if r == NZ {
                        1
                    } else {
                        2
                    }
                }
                Flags::Narrow => {
                    // The register merge uses T but keeps V, NZ and X.
                    // An intervening load (e.g. memory-to-memory MOVE)
                    // can reuse V before a second guard. Keep CV then.
                    let Some(last) = self.guards[guards..].last() else {
                        return result;
                    };
                    if self.code[at..last.site].iter().any(|w| {
                        matches!(w & 127, 0x03 | 0x13 | 0x33 | 0x37)
                            && matches!(w >> 7 & 31, V | NZ | X)
                    }) {
                        return result;
                    }
                    3
                }
                _ => return result,
            };
            // Materialize the old flags only on failed guards.
            self.code.copy_within(at.., at - remove);
            self.code.truncate(self.code.len() - remove);
            for g in &mut self.guards[guards..] {
                g.site -= remove;
                g.recovery.flags = Some(f);
            }
            if let Some((end, _)) = &mut self.flags {
                *end -= remove;
            }
            debug_assert_eq!(links, self.links.len());
        }
        result
    }
    // MOVE.B (An),Dx followed by MOVE.W (An)+,Dy. Recognise both
    // halves independently so each pays its own ROM wait and can
    // stop at an interrupt boundary.
    fn book_read(&self, op: u32) -> bool {
        let at = self.pc as usize;
        let (other, expected) = match op & 0xf1f8 {
            0x1010 => (at + 2, 0x3018),
            0x3018 if at >= 2 => (at - 2, 0x1010),
            _ => return false,
        };
        self.text[other..].first_chunk().is_some_and(|&pair| {
            u32::from(u16::from_be_bytes(pair)) & 0xf1ff == expected | (op & 7)
        })
    }

    fn lower(&mut self) -> Option<()> {
        let op = self.fetch()?;
        let ea = op & 63;
        let r = D + (op & 7);
        let dn = D + ((op >> 9) & 7);
        let an = dn + 8;
        let size = (op >> 6) & 3;
        let group = op >> 12;
        if self.classic.is_some() {
            self.cost += super::classic::internal(op)?;
            if (32..40).contains(&ea)
                && (matches!(group, 0 | 5)
                    || op >> 8 == 0x42
                    || matches!(group, 8 | 9 | 11 | 12 | 13) && size != 3 && op & 256 != 0)
            {
                self.cost += 2;
            }
        }
        let count = ((op >> 9).wrapping_sub(1) & 7) + 1;
        match op {
            0x4e71 => {}
            0x44fc if self.classic.is_some() => {
                // MOVE #imm,CCR updates all five flags without touching
                // the interrupt mask. Match the packed frame on entry.
                let ccr = self.fetch()? & 31;
                self.li(X, ccr >> 4);
                self.li(CV, (ccr & 3) | ((ccr & 8) << 28));
                self.li(NZ, !ccr & 4);
            }
            0x48e7 | 0x4cdf => self.movem(op)?,
            0x48e8..=0x48ef | 0x4ce8..=0x4cef if self.classic.is_some() => self.movem(op)?,
            _ if matches!(op & 0xf138, 0xd100 | 0x9100) && size < 2 => {
                self.extended(dn, r, size, group == 9)
            }
            0x48c0..=0x48c7 => {
                self.sx(r, r, 1);
                self.nz(r, 2);
            }
            _ if op & 0xf1f8 == 0xc188 => {
                self.mov(V, r + 8);
                self.mov(r + 8, dn);
                self.mov(dn, V);
            }
            // The status byte of a latch is immutable during native
            // execution. Its data byte still needs a side-effecting read.
            0x0839
                if self.classic.is_some()
                    && matches!(
                        self.text
                            .get(self.next as usize + 2..)?
                            .first_chunk()
                            .copied()
                            .map(u32::from_be_bytes),
                        Some(0x14_0000 | 0x50_0002)
                    ) =>
            {
                let bit = self.fetch()? & 7;
                let port = self.constant(2)?;
                let status = if self.cache_status() {
                    STEPS
                } else {
                    self.i(0x2003, T, SP, 52);
                    self.i(0x2003, V, T, 88);
                    V
                };
                self.i(0x5013, T, status, 8);
                self.li(EA, port);
                self.require(0, T, EA);
                self.i(0x7013, T, NZ, !3);
                self.i(0x4033, CV, CV, T);
                self.i(0x5013, NZ, status, 0x480 | bit);
                self.cost += 4;
            }
            0x5ac0..=0x5ac7 => {
                self.i(0x4033, V, NZ, CV);
                self.i(0x5013, V, V, 31);
                self.imm(V, V, u32::MAX);
                self.merge(r, V, 0);
            }
            0x50c0..=0x50ff if ea < 8 || (16..=57).contains(&ea) => {
                self.li(V, u32::MAX);
                if ea < 8 {
                    self.merge(r, V, 0)
                } else {
                    self.operand(ea, 0, true)?;
                    self.write(0);
                    self.advance(ea, 0)
                }
            }
            _ if group == 11 && size == 3 => {
                let s = if op & 256 == 0 { 1 } else { 2 };
                self.read(ea, s)?;
                self.advance(ea, s);
                self.sx(V, V, s);
                self.math(an, V, 2, true, true);
            }
            0x4ac0..=0x4ac7 => {
                self.nz(r, 0);
                self.i(0x6013, r, r, 0x80);
            }
            0x4ad0..=0x4ad7 => {
                // TAS on private RAM tests the old byte and preserves X.
                self.operand(ea, 0, true)?;
                self.load(0);
                self.nz(V, 0);
                self.i(0x6013, V, V, 0x80);
                self.write(0);
            }
            0x4e75 | 0x4e90..=0x4e97 | 0x4ed0..=0x4ed7 | 0x4efb => {
                if op == 0x4e75 {
                    if self.anchor.is_some() {
                        self.addr(31, 2)?;
                        // The normal stack is long-aligned in data RAM.
                        // Use the stricter store guard for a single LW.
                        self.pointer(2, true);
                        self.aligned = true;
                        self.load_raw(2);
                        if self.predict_return() {
                            return Some(());
                        }
                        self.i(0x5013, V, V, 0x698);
                    } else {
                        self.read(31, 2)?
                    }
                } else if op == 0x4efb {
                    self.addr(59, 2)?;
                    self.mov(V, EA)
                } else {
                    self.mov(V, r + 8)
                }
                if self.base == 0 {
                    self.mov(P, V)
                } else {
                    self.sub(P, V, BASE)
                }
                if matches!(op, 0x4ed0..=0x4ed7 | 0x4efb) && self.predict_jump() {
                    return Some(());
                }
                // Rotate bit zero into the high bits checked for range.
                self.i(0x5013, T, P, 0x601);
                if self.text.len().is_power_of_two() {
                    self.i(0x5013, T, T, self.text.len().trailing_zeros() - 1);
                    self.require(0, T, 0);
                } else {
                    // ROR 1 places an odd PC above any valid halfword index.
                    self.li(EA, self.text.len() as u32 / 2);
                    self.require(6, T, EA);
                }
                if op == 0x4e75 {
                    self.advance(31, 2)
                } else if op & 0xfff8 == 0x4e90 {
                    // JSR (An) uses the old An even for JSR (A7).
                    // Validate target and stack before committing either.
                    self.push_address(self.base + self.next)?;
                }
                self.charge();
                self.jump(self.dispatch);
                return Some(());
            }
            0x6000..=0x6fff => {
                let disp = match op & 255 {
                    0 => self.fetch()? as i16 as i32,
                    255 => return None,
                    _ => op as i8 as i32,
                };
                return self.branch((op >> 8) & 15, (self.pc + 2).wrapping_add_signed(disp));
            }
            0x51c8..=0x51cf | 0x57c8..=0x57cf => {
                let disp = self.fetch()? as i16 as i32;
                let target = (self.pc + 2).wrapping_add_signed(disp);
                if target >= self.text.len() as u32 || target & 1 != 0 {
                    return None;
                }
                if target == self.pc && op & 0x0f00 == 0x100 {
                    // DBRA to itself. Include the step crossing the deadline.
                    self.imm(T, LEFT, u32::MAX);
                    if self.classic.is_some() {
                        self.li(V, 10);
                        self.i(0x02005033, T, T, V); // divu
                    } else {
                        self.i(0x5013, T, T, 3);
                    }
                    self.zx(P, r, 1);
                    self.i(0x0a005033, T, T, P); // minu
                    self.imm(T, T, 1);
                    if self.anchor.is_none() && !self.cache_status() {
                        self.add(STEPS, STEPS, T);
                    } else if cfg!(feature = "m68k-jit-check") {
                        self.i(0x2003, V, SP, 68);
                        self.add(V, V, T);
                        self.store(V, SP, 68, 2);
                    }
                    self.sub(V, r, T);
                    if self.classic.is_some() {
                        self.li(P, 10);
                        self.i(0x02000033, T, T, P);
                    } else {
                        self.i(0x1013, T, T, 3);
                    }
                    self.sub(LEFT, LEFT, T);
                    self.merge(r, V, 1);
                    self.sx(V, r, 1);
                    self.imm(V, V, 1);
                    self.conditional(0, V, 0, target);
                    if self.classic.is_some() {
                        self.imm(LEFT, LEFT, (-4i32) as u32);
                    }
                    return Some(());
                }
                self.charge();
                // DBEQ skips decrement and branch when Z is set.
                if op & 0x0f00 == 0x700 {
                    if self.next >= self.text.len() as u32 {
                        return None;
                    }
                    self.conditional(1, NZ, 0, self.next);
                }
                self.zx(P, r, 1);
                // Only the terminal decrement can borrow from bit 16.
                self.skip(0, P, 0, 2);
                self.imm(r, r, u32::MAX);
                self.link(target);
                self.li(T, 65535);
                self.i(0x6033, r, r, T);
                if self.classic.is_some() {
                    self.imm(LEFT, LEFT, (-4i32) as u32);
                }
                return Some(());
            }
            _ if op & 0xf100 == 0x7000 => {
                let value = op as i8 as i32;
                self.li(dn, value as u32);
                self.nz(dn, 2);
                self.predicate = Some((self.next, Predicate::MoveQuick(dn, value)));
            }
            _ if self.text.len() == 0x4000
                && op & 0xf1f8 == 0x20d8
                && r + 8 != an
                && self.text[self.next as usize..].starts_with(&(op as u16).to_be_bytes()) =>
            {
                let mut n = 2;
                while n < 16
                    && self.text[(self.pc + 2 * n) as usize..]
                        .starts_with(&(op as u16).to_be_bytes())
                {
                    n += 1;
                }
                self.copies(r + 8, an, n);
                return Some(());
            }
            0x1000..=0x3fff => {
                let size = [0, 0, 2, 1][group as usize];
                let dest = ((op >> 3) & 56) | ((op >> 9) & 7);
                // A memory-to-memory MOVE copies bytes unchanged. Convert
                // only the flags, after both address checks have succeeded.
                let raw = size != 0 && (16..60).contains(&ea) && (16..=57).contains(&dest);
                let source = if self.genius() && self.rom && self.book_read(op) {
                    // The opening book is in low ROM. Check the live
                    // address for each load, including direct entry at
                    // the second MOVE. RAM and odd words use the bus.
                    self.aligned_page(T, r + 8, 18, size);
                    self.require(0, T, 0);
                    self.i(0x2003, EA, SP, 60);
                    self.add(EA, EA, r + 8);
                    self.memory = EA;
                    self.displacement = 0;
                    self.load(size);
                    self.cost += super::GENIUS_ROM_WAIT;
                    V
                } else if raw {
                    self.read_memory(ea, size)?;
                    self.load_raw(size);
                    V
                } else if ea < 8 {
                    D + ea
                } else {
                    self.read(ea, size)?;
                    V
                };
                match dest {
                    0..=7 if self.prepay && size == 1 && ea == 45 => self.word_sum(dn),
                    0..=7 => {
                        self.advance(ea, size);
                        if ea >= 16 {
                            self.merge_clean(dn, V, size);
                            // N and Z depend only on the loaded field. Avoid
                            // waiting for the merge. A later guard can recover
                            // the flags from Dn after V has been reused.
                            self.nz_from(V, size, dn);
                        } else {
                            self.merge(dn, source, size);
                            self.nz(dn, size);
                        }
                    }
                    8..=15 if size != 0 => {
                        self.advance(ea, size);
                        self.sx(an, source, size)
                    }
                    16..=57 => {
                        if (24..40).contains(&ea) && (ea & 7 == dest & 7 || dest >= 48) {
                            return None;
                        }
                        self.operand(dest, size, true)?;
                        if raw {
                            self.store_raw(size, V);
                            self.i(0x5013, NZ, V, 0x698); // rev8
                            if size == 1 {
                                self.i(0x5013, NZ, NZ, 0x410); // srai
                            }
                            self.nz(NZ, 2);
                        } else {
                            self.write_from(size, source);
                            self.nz(source, size);
                        }
                        self.advance(ea, size);
                        self.advance(dest, size);
                    }
                    _ => return None,
                }
            }
            _ if op & 0xf1c0 == 0x41c0 && matches!(ea,16..=23|40..=59) => {
                self.addr(ea, 2)?;
                self.mov(an, EA);
            }
            _ if op & 0xff00 == 0x4a00 && size != 3 => {
                if ea < 8 {
                    self.nz(D + ea, size);
                } else if size == 0 && (16..60).contains(&ea) {
                    // TST.B needs only a sign-extended value. Load it into
                    // the flags register directly, even across a guard.
                    self.read_memory(ea, 0)?;
                    self.i(0x03, NZ, self.memory, self.displacement);
                    self.cost += 4;
                    self.advance(ea, 0);
                    self.nz(NZ, 2);
                } else {
                    self.read(ea, size)?;
                    self.advance(ea, size);
                    self.nz(V, size);
                }
            }
            _ if op & 0xff00 == 0x4200 && size != 3 => {
                if ea < 8 {
                    self.merge(r, 0, size)
                } else if ea <= 57 {
                    self.operand(ea, size, true)?;
                    self.mov(V, 0);
                    self.write(size);
                    self.advance(ea, size);
                } else {
                    return None;
                }
                self.nz(0, 2);
            }
            0x487a => {
                let pc = self.base + self.next;
                let displacement = self.fetch()? as i16 as i32;
                self.push_address(pc.wrapping_add_signed(displacement))?;
            }
            0x4840..=0x4847 => {
                self.i(0x5013, r, r, 0x610);
                self.nz(r, 2)
            }
            0x4880..=0x4887 => {
                self.sx(V, r, 0);
                self.merge(r, V, 1);
                self.nz(V, 1)
            }
            _ if matches!(op & 0xff38, 0x4400 | 0x4600)
                && (size < 2 || size == 2 && self.classic.is_none()) =>
            {
                if op & 0x200 == 0 {
                    self.math(0, r, size, true, false)
                } else {
                    self.i(0x4013, V, r, u32::MAX);
                    self.nz(V, size)
                }
                self.merge(r, V, size);
            }
            _ if op & 0xf1f8 == 0xc140 => {
                self.mov(V, r);
                self.mov(r, dn);
                self.mov(dn, V);
            }
            _ if op & 0xf1f8 == 0xc148 => {
                self.mov(V, r + 8);
                self.mov(r + 8, an);
                self.mov(an, V);
            }
            _ if (op & 0xf100 == 0x0100 || op & 0xff00 == 0x0800)
                && (ea < 8 || (16..=57).contains(&ea) || size == 0 && (58..=59).contains(&ea)) =>
            {
                let imm = if op & 0x100 == 0 {
                    Some(self.fetch()?)
                } else {
                    None
                };
                let value = if ea < 8 {
                    r
                } else {
                    self.operand(ea, 0, size != 0)?;
                    self.load(0);
                    V
                };
                // Bit operations update Z alone. Retain the old sign
                // in CV and extract a non-negative result for the Z test.
                self.i(0x7013, T, NZ, !3);
                self.i(0x4033, CV, CV, T);
                if self.classic.is_some() && ea < 8 && size != 0 {
                    if let Some(bit) = imm {
                        self.cost += (bit & 16) >> 3;
                    } else {
                        // BCHG/BCLR/BSET use the original bit number even
                        // when source and destination are the same register.
                        self.i(0x7013, T, dn, 16);
                        self.i(0x5013, T, T, 3);
                        self.sub(LEFT, LEFT, T);
                    }
                }
                // Zbs uses the low five index bits, as the 68k does for
                // register operands. Byte operands wrap at eight instead.
                // Extract before modifying even when Dn is both operands.
                let (form, bit) = if let Some(bit) = imm {
                    (0x13, bit & if ea < 8 { 31 } else { 7 })
                } else if ea < 8 {
                    (0x33, dn)
                } else {
                    self.i(0x7013, T, dn, 7);
                    (0x33, T)
                };
                self.i(0x48005000 | form, NZ, value, bit);
                if size != 0 {
                    let update = [0, 0x68001000, 0x48001000, 0x28001000][size as usize];
                    self.i(update | form, value, value, bit);
                    if ea >= 8 {
                        self.write(0)
                    }
                }
                self.advance(ea, 0);
            }
            // EOR.L Dn,d16(An) on word-aligned 68030 data. The long
            // read guard checks both halfwords. Keep both stores below
            // translated code on Genius, above it on tournament boards.
            _ if op & 0xf1f8 == 0xb1a8
                && self.text.len() == 0x8000
                && matches!(self.ram_base, 0 | super::GENIUS_RAM) =>
            {
                self.addr(ea, 2)?;
                if self.ram_base == super::GENIUS_RAM {
                    self.li(T, self.base - 4);
                    self.require(7, T, EA);
                } else {
                    self.li(T, self.base + self.text.len() as u32);
                    self.require(7, EA, T);
                }
                self.pointer(2, false);
                self.load(2);
                self.i(0x4033, V, V, dn);
                self.nz(V, 2);
                self.i(0x5013, T, V, 0x698);
                self.store(T, EA, 0, 1);
                self.i(0x5013, T, T, 16);
                self.store(T, EA, 2, 1);
                self.cost += 4;
            }
            // Read/modify/write with a single effective-address calculation.
            _ if (16..=57).contains(&ea)
                && size < 3
                && (group == 5
                    || matches!(group, 8 | 9 | 11 | 12 | 13) && op & 256 != 0
                    || matches!(op >> 8, 0 | 2 | 4 | 6 | 10 | 12)) =>
            {
                let cmp = op >> 8 == 12;
                let imm = if group == 0 {
                    Some(self.constant(size)?)
                } else if group == 5 {
                    Some(count)
                } else {
                    None
                };
                self.operand(ea, size, !cmp)?;
                self.load(size);
                let kind = match group {
                    5 if op & 256 != 0 => 4,
                    5 => 6,
                    8 => 0,
                    9 => 4,
                    11 => 10,
                    12 => 2,
                    13 => 6,
                    _ => op >> 8,
                };
                if matches!(kind, 4 | 6 | 12) {
                    if let Some(value) = imm {
                        self.math_imm(V, value, size, kind != 6, cmp);
                    } else {
                        self.math(V, dn, size, kind != 6, cmp);
                    }
                } else {
                    let src = if let Some(value) = imm {
                        self.li(P, value);
                        P
                    } else {
                        dn
                    };
                    self.i(
                        match kind {
                            0 => 0x6033,
                            2 => 0x7033,
                            _ => 0x4033,
                        },
                        V,
                        V,
                        src,
                    );
                    self.nz(V, size);
                }
                if !cmp {
                    self.write(size)
                }
                self.advance(ea, size);
            }
            _ if group == 5 && size < 3 && ea < 16 => {
                let sub = op & 256 != 0;
                if ea < 8 {
                    self.math_imm(r, count, size, sub, false);
                    self.merge(r, V, size);
                } else if size != 0 {
                    self.imm(
                        r + 8,
                        r + 8,
                        if sub { 0u32.wrapping_sub(count) } else { count },
                    );
                } else {
                    return None;
                }
            }
            _ if matches!(group, 9 | 13) && size == 3 && ea == 60 => {
                let value = if op & 256 == 0 {
                    self.fetch()? as i16 as i32 as u32
                } else {
                    self.constant(2)?
                };
                self.offset(
                    an,
                    an,
                    if group == 9 {
                        value.wrapping_neg()
                    } else {
                        value
                    },
                );
            }
            _ if matches!(group, 9 | 13) && size == 3 => {
                let s = if op & 256 == 0 { 1 } else { 2 };
                self.read(ea, s)?;
                self.advance(ea, s);
                self.sx(V, V, s);
                if group == 9 {
                    self.sub(an, an, V)
                } else {
                    self.add(an, an, V)
                }
            }
            _ if group == 11 && ea == 60 && size != 3 && op & 256 == 0 => {
                let value = self.constant(size)?;
                self.math_imm(dn, value, size, true, true);
            }
            _ if matches!(group, 8 | 9 | 11 | 12 | 13) && size != 3 && op & 256 == 0 => {
                if (8..16).contains(&ea) && (size == 0 || !matches!(group, 9 | 11 | 13)) {
                    return None;
                }
                let src = if ea < 16 {
                    D + ea
                } else {
                    self.read(ea, size)?;
                    self.advance(ea, size);
                    V
                };
                if group == 12
                    && self.prepay
                    && let Some((pc, Predicate::MoveQuick(reg, mask))) = self.predicate
                    && pc == self.pc
                    && reg == dn
                {
                    // MOVEQ left a sign-extended byte in the destination.
                    // Preserve that value through all source guards. A
                    // nonnegative mask clears both the sign and upper bits.
                    if mask >= 0 || size == 2 {
                        self.i(0x7013, dn, src, mask as u32);
                        self.nz(dn, 2);
                    } else {
                        // AND.B/W leaves the high ones from MOVEQ intact.
                        self.i(0x7013, V, src, mask as u32);
                        self.li(T, if size == 0 { !255 } else { !65535 });
                        self.i(0x6033, dn, V, T);
                        self.nz_from(V, size, dn);
                    }
                    self.straight = true;
                    return Some(());
                }
                if group == 8 && ea >= 16 {
                    // The loaded source is zero-extended.
                    self.i(0x6033, dn, dn, src);
                    self.nz(dn, size);
                } else if matches!(group, 8 | 12) {
                    self.i(if group == 8 { 0x6033 } else { 0x7033 }, V, dn, src);
                    self.nz(V, size)
                } else {
                    self.math(dn, src, size, group != 13, group == 11)
                }
                if group == 12 && ea >= 16 {
                    // A zero-extended memory source keeps AND's high bits clear.
                    self.merge_clean(dn, V, size)
                } else if group != 11 && !(group == 8 && ea >= 16) {
                    self.merge(dn, V, size)
                }
            }
            _ if group == 11 && op & 256 != 0 && size < 3 && ea < 8 => {
                self.i(0x4033, V, r, dn);
                self.nz(V, size);
                self.merge(r, V, size)
            }
            _ if matches!(
                op & 0xff38,
                0x0000 | 0x0200 | 0x0400 | 0x0600 | 0x0a00 | 0x0c00
            ) && size < 3 =>
            {
                let v = self.constant(size)?;
                if v == 0 && op >> 8 == 12 {
                    self.nz(r, size);
                } else if size == 0 && matches!(op >> 8, 0 | 2 | 10) {
                    let (kind, imm) = match op >> 8 {
                        0 => (0x6013, v),
                        2 => (0x7013, v | !255),
                        _ => (0x4013, v),
                    };
                    self.i(kind, r, r, imm);
                    self.nz(r, size);
                } else {
                    match op >> 8 {
                        4 | 6 | 12 => self.math_imm(r, v, size, op >> 8 != 6, op >> 8 == 12),
                        kind => {
                            self.li(V, v);
                            self.i(
                                match kind {
                                    0 => 0x6033,
                                    2 => 0x7033,
                                    _ => 0x4033,
                                },
                                V,
                                V,
                                r,
                            );
                            self.nz(V, size);
                        }
                    }
                    if op >> 8 != 12 {
                        self.merge(r, V, size);
                    }
                }
            }
            _ if op & 0xf1f8 == 0xe040 => {
                self.sx(V, r, 1);
                self.i(0x5013, X, V, count - 1);
                self.i(0x7013, X, X, 1);
                self.i(0x40005013, V, V, count);
                self.mov(NZ, V);
                self.mov(CV, X);
                self.merge(r, V, 1)
            }
            _ if op & 0xfff8 == 0xe210 => {
                self.zx(V, r, 0);
                self.i(0x1013, T, X, 7);
                self.i(0x7013, X, V, 1);
                self.i(0x5013, V, V, 1);
                self.i(0x6033, V, V, T);
                self.sx(NZ, V, 0);
                self.mov(CV, X);
                self.merge(r, V, 0)
            }
            _ if op & 0xfff8 == 0xe340 => {
                self.math(r, r, 1, false, false);
                self.merge(r, V, 1)
            }
            _ if op & 0xf1f8 == 0xe198 => {
                // ROL.L #n,Dn. The last bit rotated out is now bit zero.
                self.i(0x5013, r, r, 0x620 - count);
                self.mov(NZ, r);
                self.i(0x7013, CV, r, 1);
            }
            _ if op & 0xf1f8 == 0xe158 => {
                self.zx(V, r, 1);
                self.i(0x1013, T, V, count);
                self.i(0x5013, V, V, 16 - count);
                self.i(0x6033, V, V, T);
                self.merge(r, V, 1);
                self.sx(NZ, V, 1);
                self.i(0x7013, CV, r, 1);
            }
            _ if op & 0xf1f8 == 0xe058 => {
                self.zx(V, r, 1);
                self.i(0x5013, T, V, count);
                self.i(0x1013, V, V, 16 - count);
                self.i(0x6033, V, V, T);
                self.merge(r, V, 1);
                self.sx(NZ, V, 1);
                self.i(0x5013, CV, r, 15);
                self.i(0x7013, CV, CV, 1);
            }
            // LSR.B/W Dn,Dm. A zero count clears C but leaves X alone.
            // Clamp beyond the operand width before RV32 masks to five bits.
            _ if self.classic.is_none() && op & 0xf138 == 0xe028 && size < 2 => {
                self.zx(V, r, size);
                self.i(0x7013, P, dn, 63);
                self.li(T, (8 << size) + 1);
                self.i(0x0a005033, P, P, T);
                self.imm(T, P, u32::MAX);
                self.i(0x48005033, CV, V, T); // bext, bit 31 is zero for count 0
                self.skip(0, P, 0, 1);
                self.mov(X, CV);
                self.i(0x5033, V, V, P);
                self.sx(NZ, V, size);
                self.merge_clean(r, V, size);
            }
            _ if op & 0xf038 == 0xe008 && size < 3 => {
                self.zx(V, r, size);
                if op & 256 == 0 {
                    self.i(0x5013, X, V, count - 1);
                    self.i(0x5013, V, V, count);
                } else {
                    self.i(0x5013, X, V, (8 << size) - count);
                    self.i(0x1013, V, V, count);
                }
                self.i(0x7013, X, X, 1);
                self.sx(NZ, V, size);
                self.mov(CV, X);
                self.merge(r, V, size)
            }
            _ => return None,
        }
        self.charge();
        self.straight = true;
        Some(())
    }
}

fn delta(reg: u32, size: u32) -> u32 {
    if reg == A + 7 && size == 0 {
        2
    } else {
        1 << size
    }
}

pub(super) fn compile(
    text: &[u8],
    base: u32,
    ram_base: u32,
    rom: bool,
    anchor: Option<u32>,
    hash_bytes: usize,
    classic: Option<super::classic::Map>,
) -> Option<crate::rv32::Compiled> {
    let mut code = Vec::new();
    code.try_reserve_exact(if text.len() == 4096 {
        48 * 1024
    } else if text.len() == 0x4000 {
        192 * 1024
    } else {
        MAX_WORDS
    })
    .ok()?;
    // A program may load a data segment base using LEA absolute.l,A5.
    // Use this only as a prediction. Never trust an instruction pattern
    // for a guest memory address without checking the register at runtime.
    let classic_a5 = if classic.is_some() && base == 0 {
        text.windows(6).step_by(2).find_map(|op| {
            if op[..2] != [0x4b, 0xf9] {
                return None;
            }
            let addr = u32::from_be_bytes(op[2..].try_into().ok()?);
            (addr.wrapping_sub(ram_base) < 0x2000).then_some(addr)
        })
    } else {
        None
    };
    let mut b = Builder {
        classic,
        classic_a5,
        text,
        base,
        ram_base,
        rom,
        anchor,
        hash_bytes,
        frame_checked: false,
        memory: EA,
        prepay: false,
        predicate: None,
        displacement: 0,
        aligned: false,
        code,
        links: Vec::new(),
        cold: Vec::new(),
        guards: Vec::new(),
        flags: None,
        overwrites: false,
        pending: 0,
        prior: 0,
        straight: false,
        pc: 0,
        next: 0,
        cost: 0,
        exit: 0,
        dispatch: 0,
        predictions: &[],
        split_misses: false,
        outline: false,
        deferred: Vec::new(),
        replay_words: Vec::new(),
    };
    let frame = b.entry();
    let body_start = b.code.len();
    let mut targets = Vec::new();
    if rom && text.len() == 0x4000 || b.genius() {
        targets.resize(text.len() / 2, false);
        for (i, pair) in text.as_chunks::<2>().0.iter().enumerate() {
            let op = u16::from_be_bytes(*pair);
            // Genius interleaves a word of data before routines reached
            // by indirect jump. After an RTS or BRA, allow re-entry past
            // that word even if the linear scan decoded it as an opcode.
            if b.genius() && (op == 0x4e75 || op >> 8 == 0x60) {
                let entry = i + 2 + usize::from(op == 0x6000);
                if entry < targets.len() {
                    b.code[1 + entry] = RESUME_ENTRY;
                }
            }
            if op & 0xfff8 == 0x4e90
                && let Some(slot) = targets.get_mut(i + 1)
            {
                *slot = true;
            }
            if op >> 12 != 6 && op & 0xfff8 != 0x51c8 {
                continue;
            }
            let long = op >> 12 != 6 || op & 255 == 0;
            let delta = if long {
                let Some(ext) = text.as_chunks::<2>().0.get(i + 1) else {
                    continue;
                };
                i16::from_be_bytes(*ext) as i32
            } else {
                op as i8 as i32
            };
            let dest = (i * 2 + 2) as i32 + delta;
            if let Some(slot) = targets.get_mut(dest as usize / 2) {
                *slot = true;
            }
            if op >> 8 == 0x61
                && let Some(slot) = targets.get_mut(i + 1 + usize::from(long))
            {
                *slot = true;
            }
        }
    }
    let variant = b.layout();
    let dense = variant == TraceMode::Dense || variant.ordered() && variant != TraceMode::Chains;
    let ordered_end = if variant.ordered() {
        b.ordered_pass(&targets, variant)?
    } else {
        b.linear_pass(&targets, variant)?;
        body_start
    };

    // Data intermixed with instructions can cause the linear pass to
    // miss a target. On Genius, compiling every extension word as well
    // as all the resumable instructions would overflow the code buffer.
    if classic.is_none() {
        let missing = if b.genius() { RESUME_ENTRY } else { 0 };
        for i in 0..text.len() / 2 {
            if b.code[1 + i] == missing {
                let next = b.translate(i as u32 * 2, &[])?;
                if next < text.len() as u32 {
                    b.link(next)
                } else {
                    b.bail(next)
                }
            }
        }
    }
    if classic.is_some() || b.genius() {
        // Compile missed branch destinations. Indirect jumps to extension
        // words leave via dispatch with their original P still live.
        let mut i = 0;
        while i < b.links.len() {
            let mut pc = b.links[i].1;
            i += 1;
            while pc < text.len() as u32 && b.code[1 + pc as usize / 2] == 0 {
                pc = b.translate(pc, &[])?;
            }
            if pc < text.len() as u32 && pc != b.links[i - 1].1 {
                b.link(pc)
            } else if pc >= text.len() as u32 {
                b.bail(pc)
            }
        }
        for slot in &mut b.code[1..=text.len() / 2] {
            if *slot == 0 {
                *slot = ((b.exit - 1) * 4) as u32
            }
        }
    }
    b.exits(true)?;
    if b.code.len() > MAX_WORDS {
        return None;
    }
    let genius = b.genius();
    for (site, pc, conditional) in b.links {
        let to = b.code[1 + pc as usize / 2] as i32 + 4;
        let delta = to - site as i32 * 4;
        if conditional && (-4096..4096).contains(&(delta + 4)) {
            // Invert the skip and branch straight to the nearby target.
            // Relaxation can then erase the unused jump slot.
            b.code[site - 1] =
                super::compact::branch(b.code[site - 1] ^ 0x1000, (delta + 4) as u32);
            b.code[site] = 0x13;
        } else {
            b.code[site] = jal(delta);
        }
    }
    #[cfg(any(test, feature = "board-bench", feature = "rv32-bench"))]
    let (frame, body_start, ordered_end) = if let Some(mask) = relative::registers(variant)
        && let Some(map) = relative::rewrite(
            &mut b.code,
            text.len() / 2,
            frame.start,
            frame.end..body_start,
            mask,
        ) {
        b.dispatch = map[b.dispatch] as usize;
        b.exit = map[b.exit] as usize;
        (
            frame.start..map[frame.end] as usize,
            map[body_start] as usize,
            map[ordered_end] as usize,
        )
    } else {
        (frame, body_start, ordered_end)
    };
    if dense {
        locality::dense(&mut b.code[frame])?;
        locality::dense(&mut b.code[body_start..])?;
    }
    let layout = crate::rv32::hot::Layout {
        table: 1..1 + text.len() / 2,
        table_base: 4,
        stride: 2,
        pc: P,
        scratch: T,
        dispatch: b.dispatch,
        exit: b.exit,
    };
    // Genius warms up in the book reader. Promoting those routines
    // during the first move costs more than they save in the search.
    let seed = if genius {
        None
    } else {
        layout.capture(&b.code)
    };
    if crate::rv32::compact::COMPRESSED {
        let table = text.len() / 2;
        if variant.scheduled() {
            let first = table + 1;
            let range = body_start - first..ordered_end - first;
            super::compact::pack_with(&mut b.code, table, 1, table as u32 * 4, |words, labels| {
                schedule::run(&mut words[range.clone()], &labels[range], variant);
            })?;
        } else {
            super::compact::relax(&mut b.code, table)?;
        }
    }
    Some((b.code, seed))
}
