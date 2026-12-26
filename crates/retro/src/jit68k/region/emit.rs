//! RV32IM + Zba/Zbb/Zbs. Keep all sixteen 68k registers live across
//! branches. Z tests NZ for zero. N is the sign of NZ xor CV. Arithmetic
//! sets NZ once and places carry and overflow in the low two bits of CV.
//! Bit operations can preserve N independently using bit 31 of CV.
// A constant or a distance that does not fit must be an error, not another one.
#![cfg_attr(
    not(test),
    warn(
        clippy::cast_possible_truncation,
        clippy::cast_possible_wrap,
        clippy::cast_sign_loss
    )
)]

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
const HEADER: Header = Header::Jump;
/// What a register holds is half the reach of an immediate further than its page.
const BIASED: u32 = 0u32.wrapping_sub(2048);
const ZERO: Reg = Reg::ZERO;
const P: Reg = Reg::RA;
const SP: Reg = Reg::SP;
const BASE: Reg = Reg::new(5);
const EA: Reg = Reg::new(6);
const V: Reg = Reg::new(7);
const T: Reg = Reg::new(8);
const STEPS: Reg = Reg::new(9);
// Cycle-only callers free x9 for the checked host pointer to the A6 frame.
const FRAME: Reg = STEPS;
// After the entry check A5 is constant. Use its host register for
// the most frequently addressed data page until the next side exit.
const PAGE: Reg = A.at(5);
const PAGE_OFFSET: u32 = 0x5000;
const NZ: Reg = Reg::new(10);
const RAM: Reg = Reg::new(11);
const LEFT: Reg = Reg::new(12);
const X: Reg = Reg::new(13);
const CV: Reg = Reg::new(14);
const LIMIT: Reg = Reg::new(15);
/// D0 to D7, then A0 to A7.
const GUEST: Bank = Bank::new(Reg::new(16), 16);
const D: Bank = Bank::new(Reg::new(16), 8);
const A: Bank = Bank::new(Reg::new(24), 8);
/// The arguments of a call, before their registers get their own use.
const FRAME_BYTES: Reg = Reg::new(10);
const ROM_BYTES: Reg = Reg::new(12);
const BANK_BYTES: Reg = Reg::new(13);
const SAVED: [Reg; 13] = Reg::all([1, 8, 9, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27]);
const FIELDS: [Reg; 6] = [P, LEFT, STEPS, X, CV, NZ];

use crate::jit68k::TraceMode;
use crate::rv32::{Compiled, Seed, signed_byte, signed_half, slots};
use femtochess_rv32::{
    Alu, AluImm, Bank, Code, Emitter, Error, Extent, Guard, Header, Hole, Imm, Inst, Layout, Load,
    Page, Reg, Shift, SideExits, Store, Test, Vector, Word,
};

// Side exits reconstruct logical flags from the destination or NZ.
// Narrow arithmetic also retains the untruncated sum or difference in V.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Flags {
    Logical(Reg, u32),
    Narrow,
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Resume {
    Interpret(u32),
    Linked(u32),
    /// The first translation of the same instruction.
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
    merge_byte: Option<Reg>,
    replay: live::Replay,
}

// An immediately following Bcc can test the original operands. NZ and
// CV still describe the full guest state on either edge and on side exits.
#[derive(Clone, Copy)]
enum Predicate {
    Compare,
    Immediate(i32),
    Logical,
    MoveQuick(Reg, i32),
}

struct Builder<'a> {
    predicate: Option<(u32, Predicate)>,
    classic: Option<super::classic::Map>,
    classic_a5: Option<u32>,
    text: &'a [u8],
    /// Its size.
    end: u32,
    base: u32,
    ram_base: u32,
    rom: bool,
    anchor: Option<u32>,
    hash_bytes: usize,
    frame_checked: bool,
    /// Where the operand is, once its address is checked.
    memory: Reg,
    prepay: bool,
    displacement: u32,
    aligned: bool,
    code: Code,
    /// The instructions that need an entry of their own, to go on after a
    /// bus access or an interrupt in a group. Extension words can share the
    /// dispatch exit.
    wanted: Vec<bool>,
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
    replay_words: Vec<Word>,
}
impl SideExits for Builder<'_> {
    type Recovery = Recovery;
    // ROM retry (6), clocks (1), checked steps (3), flags (3), bail (3).
    const MAX_EXIT_WORDS: usize = 16;
    const FLUSH_AT: usize = 630;
    fn guards(&mut self) -> &mut Vec<Guard<Recovery>> {
        &mut self.guards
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
            self.srli(T, EA, 17);
            self.skip(Test::Ne, T, ZERO, 3);
            self.lw(T, SP, 60);
            self.add(EA, EA, T);
            self.jump_to(resume);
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
            self.code.push(Word::UNRESOLVED);
            return;
        }
        replay.emit(&self.replay_words, &mut self.code);
        if let Some(reg) = merge_byte {
            self.merge_clean(reg, V, 0);
        }
        if pending != 0 {
            self.addi(LEFT, LEFT, pending.wrapping_neg());
        }
        if prior != 0 {
            self.steps(prior);
        }
        match flags {
            Some(Flags::Logical(r, size)) => {
                if r != NZ {
                    self.sx(NZ, r, size);
                }
                self.mov(CV, ZERO);
            }
            Some(Flags::Narrow) => self.narrow_flags(),
            None => {}
        }
        match resume {
            Resume::Interpret(pc) => self.bail(pc),
            Resume::Linked(pc) => self.link(pc),
            #[cfg(any(feature = "board-bench", feature = "rv32-bench"))]
            Resume::Original(at) => self.jump_to(at),
            Resume::Cold(pc) => {
                self.cold.push((self.code.len(), pc));
                self.code.push(Word::UNRESOLVED);
            }
        }
    }
}

impl Emitter for Builder<'_> {
    fn code(&mut self) -> &mut Code {
        &mut self.code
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
    fn link(&mut self, pc: u32) {
        self.links.push((self.code.len(), pc, false));
        self.code.push(Word::UNRESOLVED);
    }
    /// Goes to `pc` if `skip` fails.
    fn conditional(&mut self, skip: Test, a: Reg, b: Reg, pc: u32) {
        self.skip(skip, a, b, 1);
        self.links.push((self.code.len(), pc, true));
        self.code.push(Word::UNRESOLVED);
    }
    fn bail(&mut self, pc: u32) {
        self.li(P, pc);
        self.jump_to(self.exit);
    }
    // Keep the common case straight-line. Failed checks on the same
    // instruction share a cold exit, before any guest state has changed.
    fn require(&mut self, test: Test, a: Reg, b: Reg) {
        self.require_or_resume(test, a, b, Resume::Interpret(self.pc));
    }
    fn require_or_resume(&mut self, test: Test, a: Reg, b: Reg, resume: Resume) {
        let recovery = self.recovery(resume);
        self.exit_if(test.inverse(), a, b, recovery);
    }
    /// An address that has to be in a memory, or else the interpreter runs the instruction.
    fn require_in(&mut self, address: Reg, extent: Extent) {
        let recovery = self.recovery(Resume::Interpret(self.pc));
        self.mem_guard(address, extent, recovery);
    }
    fn recovery(&self, resume: Resume) -> Recovery {
        Recovery {
            resume,
            pending: self.pending,
            prior: self.prior,
            flags: None,
            rom_probe: None,
            merge_byte: None,
            replay: live::Replay::default(),
        }
    }
    // Prefer placing cold exits after an unconditional transfer. Most
    // 68040 guards just refund clocks and return a PC. Charging every
    // guard for ROM retry, flags and replay would split hot code early.
    fn flush_exits(&mut self) {
        if self.anchor.is_none() {
            return self.exits(false);
        }
        let Some(first) = self.guards.first() else {
            return;
        };
        let span = self.code.len() - first.site;
        if span >= Self::FLUSH_AT / 3
            && (self.code.last().is_some_and(|word| is_jump(*word))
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
    }
    /// The words that a branch or a call can go to, or a return: they start
    /// blocks. Empty where every word does.
    fn targets(&mut self) -> Vec<bool> {
        let mut targets = Vec::new();
        if !(self.rom && self.end == 0x4000 || self.genius()) {
            return targets;
        }
        targets.resize(self.text.len() / 2, false);
        let mut mark = |at: u32| {
            if let Some(slot) = targets.get_mut(index(at)) {
                *slot = true;
            }
        };
        for pc in (0..self.end).step_by(2) {
            let op = self.word(pc);
            // Genius interleaves a word of data before routines reached
            // by indirect jump. After an RTS or BRA, allow re-entry past
            // that word even if the linear scan decoded it as an opcode.
            if self.genius() && (op == 0x4e75 || op >> 8 == 0x60) {
                let entry = pc + 4 + if op == 0x6000 { 2 } else { 0 };
                if let Some(wanted) = self.wanted.get_mut(index(entry)) {
                    *wanted = true;
                }
            }
            if op & 0xfff8 == 0x4e90 {
                mark(pc + 2);
            }
            if op >> 12 != 6 && op & 0xfff8 != 0x51c8 {
                continue;
            }
            let long = op >> 12 != 6 || op & 255 == 0;
            let delta = if long {
                let Some(ext) = self.peek(pc + 2) else {
                    continue;
                };
                signed_half(ext)
            } else {
                signed_byte(op)
            };
            mark((pc + 2).wrapping_add_signed(delta));
            if op >> 8 == 0x61 {
                mark(pc + if long { 4 } else { 2 });
            }
        }
        targets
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

    fn linear_pass(&mut self, targets: &[bool], _mode: TraceMode) -> Result<(), Error> {
        #[cfg(any(feature = "board-bench", feature = "rv32-bench"))]
        {
            if !matches!(_mode, TraceMode::Baseline | TraceMode::Dense) {
                return self.profiled_pass(targets, _mode);
            }
        }
        let mut pc = 0;
        while pc < self.end {
            pc = self.translate(pc, targets)?;
        }
        self.bail(self.end);
        Ok(())
    }

    /// Whether there is room for `more` instructions. The table counts with the code.
    fn room(&self, more: usize) -> Result<(), Error> {
        let size = self.code.image_words(HEADER) + more;
        if size > MAX_WORDS {
            return Err(Error::TooLong(size));
        }
        Ok(())
    }

    /// Translates the instructions from `pc` on that run as one. Returns where the next one is.
    fn translate(&mut self, pc: u32, targets: &[bool]) -> Result<u32, Error> {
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
    ) -> Result<u32, Error> {
        #[cfg(any(feature = "board-bench", feature = "rv32-bench"))]
        let tracing = !path.is_empty();
        #[cfg(not(any(feature = "board-bench", feature = "rv32-bench")))]
        let tracing = false;
        // Leave space for the pending exits and one unrolled instruction.
        // A bank full of repeated copies must not grow the buffer again.
        self.room(1024)?;
        self.flush_exits();
        let start = self.code.len();
        let guards = self.guards.len();
        #[cfg(any(feature = "board-bench", feature = "rv32-bench"))]
        let original = self.code.entry(index(pc));
        self.code.set_entry(index(pc), Some(start));
        self.pc = pc;
        self.next = pc;
        self.cost = 0;
        self.frame_checked = false;
        self.flags = None;
        self.predicate = None;
        self.pending = 0;
        self.prior = 0;
        self.straight = false;
        let op = self.word(pc);
        if self.anchor.is_some() && op & 0xf100 == 0x7000 && self.copy_loop(op) {
            return Ok(self.next);
        }
        self.prepay = self.anchor.is_some() && op & 0xfff8 != 0x51c8 && op & 0xf1f8 != 0x20d8;
        if self.prepay {
            self.code.push(Word::UNRESOLVED);
            self.require(Test::Ge, LEFT, ZERO);
            self.steps(0);
            if !tracing && matches!(op & 0xf1f8, 0x9040 | 0xd040) {
                self.accumulate(op);
            }
        } else if targets.is_empty() || self.anchor.is_some() {
            self.require(Test::Lt, ZERO, LEFT);
        } else {
            self.li(T, 0);
            self.require(Test::Lt, T, LEFT);
        }
        if self.instruction().is_none() {
            self.code.truncate(start);
            self.guards.truncate(guards);
            self.bail(pc);
            return Ok(pc + 2);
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
                self.guards[guards].recovery.resume =
                    original.map_or(Resume::Cold(pc), Resume::Original);
                path = rest;
                true
            } else {
                false
            };
            #[cfg(not(any(feature = "board-bench", feature = "rv32-bench")))]
            let followed = false;
            if !followed && (!self.straight || targets.get(index(self.next)) != Some(&false)) {
                break;
            }
            let at = self.next;
            let op = self.word(at);
            if op & 0xfff8 == 0x51c8
                || op & 0xf1f8 == 0x20d8
                || self.anchor.is_some()
                    && op & 0xf100 == 0x7000
                    && at + 2 < self.end
                    && self.word(at + 2) & 0xf1f8 == 0x20d8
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
            if self.genius() && self.code.entry(index(at)).is_none() {
                self.wanted[index(at)] = true;
            }
            // The final instruction may be the one crossing the deadline.
            let elapsed = Inst::addi(T, ZERO, self.pending);
            self.code.replace(start, elapsed);
        }
        if self.prepay {
            // Reserve the entire block. Cold exits refund any instructions
            // that failed a guard, including the initial deadline test.
            self.code.replace(start, budget::debit(self.cost));
            for g in &mut self.guards[guards..] {
                g.recovery.pending = g.recovery.pending.wrapping_sub(self.cost);
            }
            if cfg!(feature = "m68k-jit-check") {
                let steps = Inst::addi(T, T, self.prior + 1);
                self.code.replace(start + 3, steps);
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
            return Ok(scan);
        }
        Ok(self.next)
    }

    /// The word of the guest's text at `pc`, which is in it.
    fn word(&self, pc: u32) -> u32 {
        let pc = pc as usize;
        u32::from(u16::from_be_bytes([self.text[pc], self.text[pc + 1]]))
    }

    /// The word of the guest's text at `pc`, if it is in it.
    fn peek(&self, pc: u32) -> Option<u32> {
        let pair = self.text.get(pc as usize..)?.first_chunk()?;
        Some(u32::from(u16::from_be_bytes(*pair)))
    }

    // Drop overwritten registers (especially N/Z/C/V) within a block.
    // Guards observe every register. Leave relative jumps and two-path
    // ROM/RAM reads intact. Only unresolved links may move with the code.
    fn prune(&mut self, start: usize, guards: usize) {
        let mut live = u32::MAX;
        let end = single_entry(&self.code, start);
        if self.code[end..]
            .iter()
            .any(|word| matches!(word.inst(), Inst::Jal { offset, .. } if offset.bytes() < 0))
        {
            return;
        }
        let mut first = end;
        for i in (start..end).rev() {
            let word = self.code[i];
            if word.is_plain() {
                let written = word.writes();
                if written != 0 && live & written == 0 {
                    // No other instruction before `end` is still to come.
                    self.code[i] = Word::UNRESOLVED;
                    first = i;
                    continue;
                }
                live = live & !written | word.reads();
            } else {
                live = u32::MAX;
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
            let word = self.code[src];
            if src < end && word == Word::UNRESOLVED {
                continue;
            }
            if let Some(guard) = sites.next_if(|g| g.site == src) {
                guard.site = dst;
            }
            self.code[dst] = word;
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
        // Only checked even offsets can reach the indirect jump.
        self.table_address(EA);
        let role = self.v5_role();
        let stack = if self.hash_bytes != 0 || role.is_some() {
            80
        } else {
            64
        };
        self.addi(SP, SP, -stack);
        if self.anchor.is_some() {
            self.li(V, 2048);
            self.skip(Test::Eq, BANK_BYTES, ZERO, 1);
            self.add(BANK_BYTES, BANK_BYTES, V);
            self.sw(BANK_BYTES, SP, 64);
            self.sw(ZERO, SP, 68);
        } else if self.hash_bytes != 0 || role.is_some() {
            self.sw(BANK_BYTES, SP, 64);
        }
        for (slot, r) in slots(0).zip(SAVED) {
            self.sw(r, SP, slot);
        }
        self.sw(FRAME_BYTES, SP, 52);
        self.sw(EA, SP, 56);
        if self.rom {
            if self.anchor.is_some() {
                self.li(T, 2048);
                self.add(ROM_BYTES, ROM_BYTES, T);
            }
            self.sw(ROM_BYTES, SP, 60);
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
                self.ram_bytes()
            };
            self.li(LIMIT, limit);
        }
        for (i, r) in GUEST.iter() {
            self.lw(r, FRAME_BYTES, 4 * i);
        }
        self.mov(T, FRAME_BYTES);
        for (slot, r) in slots(64).zip(FIELDS) {
            let latches = r == STEPS && self.cache_status();
            self.lw(r, T, if latches { 88 } else { slot });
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
            self.lw(T, SP, 52);
            self.lw(P, T, 64);
            self.li(T, anchor);
            self.skip(Test::Eq, T, PAGE, 1);
            mismatch = Some(self.code.hole());
            self.li(T, PAGE_OFFSET);
            self.add(PAGE, RAM, T);
        }
        self.dispatch = self.code.len();
        self.lw(EA, SP, 56);
        self.sh1add(T, P, EA);
        self.lw(T, T, 0);
        self.add(T, EA, T);
        self.jump_register(T);
        self.exit = self.code.len();
        if let Some(mismatch) = mismatch {
            self.code.jump_here(mismatch);
        }
        if let Some(role) = role {
            self.handoff(role);
        }
        if self.anchor.is_some() {
            self.lw(STEPS, SP, 68);
        }
        self.lw(T, SP, 52);
        for (i, r) in GUEST.iter() {
            if r != PAGE || self.anchor.is_none() {
                self.sw(r, T, 4 * i);
            }
        }
        for (slot, r) in slots(64).zip(FIELDS) {
            if r == STEPS && self.cache_status() {
                continue;
            }
            self.sw(r, T, slot);
        }
        let end = self.code.len();
        for (slot, r) in slots(0).zip(SAVED) {
            self.lw(r, SP, slot);
        }
        self.addi(SP, SP, stack);
        self.ret();
        start..end
    }

    // A6 may address any aligned frame in the first 8 KiB of data.
    // Recompute the pointer at entry and on every definition of A6.
    fn frame(&mut self) {
        self.predicate = None; // Clobbers both comparison operands.
        self.sub(FRAME, A.at(6), BASE);
        self.li(T, !0x1ffc);
        self.and(T, T, FRAME);
        self.li(P, 0x4000);
        self.add(FRAME, FRAME, RAM);
        self.skip(Test::Eq, T, P, 1);
        self.mov(FRAME, ZERO);
    }
    fn fetch(&mut self) -> Option<u32> {
        let word = self.peek(self.next)?;
        self.next += 2;
        self.cost += 4;
        Some(word)
    }
    fn constant(&mut self, size: u32) -> Option<u32> {
        let hi = self.fetch()?;
        Some(match size {
            0 => hi & 255,
            1 => hi,
            _ => hi << 16 | self.fetch()?,
        })
    }
    fn offset(&mut self, d: Reg, s: Reg, off: u32) {
        if Imm::fits(off) {
            self.addi(d, s, off)
        } else {
            self.li(T, off);
            self.add(d, s, T)
        }
    }
    fn sx(&mut self, d: Reg, s: Reg, size: u32) {
        match size {
            0 => self.sext_b(d, s),
            1 => self.sext_h(d, s),
            _ => self.mov(d, s),
        }
    }
    fn zx(&mut self, d: Reg, s: Reg, size: u32) {
        match size {
            0 => self.andi(d, s, 255),
            1 => self.zext_h(d, s),
            _ => self.mov(d, s),
        }
    }
    fn nz(&mut self, s: Reg, size: u32) {
        self.nz_from(s, size, s);
    }
    fn nz_from(&mut self, s: Reg, size: u32, result: Reg) {
        self.predicate = Some((self.next, Predicate::Logical));
        self.sx(NZ, s, size);
        self.mov(CV, ZERO);
        self.overwrites = true;
        self.flags = Some((
            self.code.len(),
            Flags::Logical(
                if D.contains(result) || result == ZERO {
                    result
                } else {
                    NZ
                },
                size,
            ),
        ));
    }
    fn merge(&mut self, d: Reg, s: Reg, size: u32) {
        if size == 2 {
            self.mov(d, s);
            return;
        }
        if size == 1 {
            // Toggle only the low bits that differ. ZEXT.H keeps the
            // original high half intact without two shifts and an OR.
            self.xor(T, d, s);
            self.zx(T, T, 1);
            self.xor(d, d, T);
            return;
        }
        self.zx(T, s, size);
        self.merge_clean(d, T, size)
    }
    fn merge_clean(&mut self, d: Reg, s: Reg, size: u32) {
        if size == 2 {
            self.mov(d, s);
            return;
        }
        if size == 0 {
            self.andi(d, d, !255)
        } else {
            self.srli(d, d, 16);
            self.slli(d, d, 16)
        }
        self.or(d, d, s);
    }

    // Fold the scale into Zba SH1ADD/SH2ADD/SH3ADD. A long index
    // can be read directly out of the resident guest register.
    fn indexed(&mut self, ext: u32, base: Reg) -> Option<()> {
        if ext & 0x100 != 0 {
            return None;
        }
        let mut ix = GUEST.at(ext >> 12);
        if ext & 0x800 == 0 {
            self.sx(T, ix, 1);
            ix = T;
        }
        let shift = if self.classic.is_some() {
            0
        } else {
            (ext >> 9) & 3
        };
        let add = match shift {
            0 => Alu::Add,
            1 => Alu::Sh1add,
            2 => Alu::Sh2add,
            _ => Alu::Sh3add,
        };
        self.op(add, EA, ix, base);
        Some(())
    }

    // EA is a guest address. Delay postincrement and predecrement until
    // after the last check, including the A7 byte increment exception.
    fn addr(&mut self, ea: u32, size: u32) -> Option<()> {
        let reg = A.at(ea);
        if self.classic.is_some() && matches!(ea, 48..=55 | 59) {
            self.cost += 2;
        }
        match ea & 63 {
            16..=31 => self.mov(EA, reg),
            32..=39 => self.addi(EA, reg, delta(reg, size).wrapping_neg()),
            40..=47 => {
                let off = signed_half(self.fetch()?).cast_unsigned();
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
                    self.li(EA, anchor.wrapping_add_signed(signed_byte(ext)));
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
                    self.addi(EA, EA, signed_byte(ext));
                }
            }
            56 => {
                let v = signed_half(self.fetch()?);
                self.li(EA, v);
            }
            57 => {
                let v = self.constant(2)?;
                self.li(EA, v)
            }
            58 => {
                let pc = self.base + self.next;
                let v = self.fetch()?;
                self.li(EA, pc.wrapping_add_signed(signed_half(v)));
            }
            _ => return None,
        }
        Some(())
    }
    fn advance(&mut self, ea: u32, size: u32) {
        let reg = A.at(ea);
        let step = delta(reg, size);
        match ea & 63 {
            24..=31 => self.addi(reg, reg, step),
            32..=39 => self.addi(reg, reg, step.wrapping_neg()),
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
        let Some(disp) = self.peek(self.next).map(signed_half) else {
            return false;
        };
        if genius_frame {
            // Genius uses A3 as a frame pointer. Fold the displacement
            // only after checking the live register and the entire field.
            let frame = 0x7f00u32;
            let off = frame.wrapping_add_signed(disp);
            if off >= 0x20000 || off & ((1 << size) - 1) != 0 {
                return false;
            }
            self.li(T, super::GENIUS_RAM + frame);
            self.require(Test::Eq, A.at(3), T);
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
            self.require(Test::Eq, PAGE, LIMIT);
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
                    self.require(Test::Ne, FRAME, ZERO);
                    self.frame_checked = true;
                }
                disp.cast_unsigned()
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
            self.genius_aligned(A.at(ea), size, write);
            return Some(());
        }
        // d8(A5,Xn) has a constant base. Fold the bank subtraction
        // into that constant. A word index (even scaled by 8) cannot
        // reach the low ROM or wrap across zero in this address range.
        if ea == 53
            && let Some(anchor) = self.anchor
        {
            let ext = self.peek(self.next)?;
            if write || !self.rom || ext & 0x800 == 0 && (0x70000..0xfffb0000).contains(&anchor) {
                let ext = self.fetch()?;
                self.li(
                    EA,
                    anchor
                        .wrapping_sub(self.ram_base)
                        .wrapping_add_signed(signed_byte(ext)),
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
            self.sub(EA, A.at(ea), BASE);
            self.checked_offset(size, write, false, false);
            return Some(());
        }
        self.addr(ea, size)?;
        if rom && self.anchor.is_some() && self.base >= 0x20000 && size == 0 {
            // Keep the RAM hit straight-line. The cold ROM path rejoins
            // immediately after the ADD, at the same checked byte load.
            self.sub(EA, EA, BASE);
            let index = self.guards.len();
            self.require_in(EA, Extent::Under { limit: LIMIT });
            self.guards[index].recovery.rom_probe = Some(index);
            self.add(EA, EA, RAM);
            self.point(BIASED, false);
        } else if rom {
            self.srli(T, EA, self.classic.map_or(17, |m| m.rom.trailing_zeros()));
            self.skip(Test::Ne, T, ZERO, if size == 0 { 3 } else { 5 });
            if size != 0 {
                self.require_aligned(EA, size, T);
            }
            self.lw(T, SP, 60);
            self.add(EA, EA, T);
            let done = self.code.hole();
            self.pointer(size, false);
            self.code.jump_here(done);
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
        self.srli(P, T, self.hash_bytes.trailing_zeros());
        let primary = self.code.hole();
        if size != 0 {
            self.require_aligned(T, size, P);
        }
        self.lw(EA, SP, 64);
        self.require(Test::Ne, EA, ZERO);
        self.add(EA, EA, T);
        let done = self.code.hole();
        self.code.branch_here(primary, Test::Ne, P, ZERO);
        self.pointer(size, write);
        self.code.jump_here(done);
    }
    fn genius(&self) -> bool {
        self.classic.is_none() && self.text.len() == 0x8000 && self.ram_base == super::GENIUS_RAM
    }

    /// The checked operand is `displacement` after EA.
    fn point(&mut self, displacement: u32, aligned: bool) {
        self.memory = EA;
        self.displacement = displacement;
        self.aligned = aligned;
    }
    fn require_aligned(&mut self, address: Reg, size: u32, scratch: Reg) {
        let align = size;
        self.require_in(address, Extent::Aligned { align, scratch });
    }

    fn genius_aligned(&mut self, addr: Reg, size: u32, write: bool) {
        self.binvi(EA, addr, 31);
        self.require_in(EA, in_page(if write { 17 } else { 18 }, size, 0));
        self.add(EA, EA, RAM);
        self.point(0, true);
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
            self.binvi(EA, EA, 31);
            if !write && size == 2 {
                // Odd offsets rotate above LIMIT. An even offset must
                // leave at least two words before the end of RAM.
                self.rori(T, EA, 1);
                self.require_in(T, Extent::Under { limit: LIMIT });
            } else {
                self.require_in(EA, in_page(18, size, 0));
                if write {
                    // The translated pages are contiguous and 4 KiB aligned.
                    self.require_outside_text(12, 8);
                }
            }
            self.add(EA, EA, RAM);
            self.point(0, false);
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
    /// The address EA is not in the `count` pages of `1 << shift` bytes of
    /// translated code.
    fn require_outside_text(&mut self, shift: u32, count: u32) {
        let outside = Extent::Outside {
            shift,
            first: (self.base - self.ram_base) >> shift,
            count,
            scratch: T,
        };
        self.require_in(EA, outside);
    }
    fn checked_offset(&mut self, size: u32, write: bool, large: bool, megabyte: bool) {
        self.point(if self.anchor.is_some() { BIASED } else { 0 }, false);
        if write && size != 0 && self.anchor.is_some() {
            // Rotate the low alignment bits into the page number. Only
            // an aligned access to page one (0x4000..0x8000) may write.
            self.require_in(EA, in_page(14, size, 1));
            self.add(EA, EA, RAM);
            return;
        }
        if size != 0 {
            self.require_aligned(EA, if write { size } else { 1 }, T);
        }
        let ram = if megabyte {
            0x100000
        } else if large {
            0x40000
        } else {
            self.ram_bytes()
        };
        if !write && size == 2 {
            let last = Extent::AtMost {
                last: ram - 4,
                scratch: T,
            };
            self.require_in(EA, last);
        } else if self.classic_a5.is_some() || large {
            if large && write {
                // Exclude the two 16 KiB pages occupied by translated code.
                self.require_outside_text(14, 2);
            }
            self.require_in(EA, in_page(ram.trailing_zeros(), 0, 0));
        } else if write && self.classic.is_none() {
            self.require_in(EA, in_page(14, 0, 1));
        } else {
            self.require_in(EA, Extent::Under { limit: LIMIT });
        }
        self.add(EA, EA, RAM);
    }
    /// The size of the primary bank, but for the machines whose code runs
    /// from the middle of it.
    fn ram_bytes(&self) -> u32 {
        self.classic.map_or(0x8000, |map| map.ram)
    }
    fn load(&mut self, size: u32) {
        self.load_raw(size);
        if size != 0 {
            self.rev8(V, V)
        }
        if size == 1 {
            self.srli(V, V, 16)
        }
    }
    fn load_raw(&mut self, size: u32) {
        let off = self.displacement;
        if size == 2 && self.aligned {
            self.lw(V, self.memory, off);
        } else if size == 2 {
            self.lhu(V, self.memory, off);
            self.lhu(T, self.memory, off.wrapping_add(2));
            self.slli(T, T, 16);
            self.or(V, V, T);
        } else {
            let width = if size == 0 { Load::Lbu } else { Load::Lhu };
            self.op_load(width, V, self.memory, off);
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
    fn write_from(&mut self, size: u32, mut src: Reg) {
        if size != 0 {
            self.rev8(T, src);
            if size == 1 {
                self.srli(T, T, 16)
            }
            src = T;
        }
        self.store_raw(size, src);
    }
    fn store_raw(&mut self, size: u32, src: Reg) {
        let width = match size {
            0 => Store::Sb,
            1 => Store::Sh,
            _ => Store::Sw,
        };
        self.op_store(width, src, self.memory, self.displacement);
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
            0..=7 => self.mov(V, D.at(ea)),
            13 if size != 0 && self.anchor.is_some() => self.li(V, self.anchor?),
            8..=15 if size != 0 => self.mov(V, A.at(ea)),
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
    fn math(&mut self, dst: Reg, src: Reg, size: u32, sub: bool, cmp: bool) {
        self.overwrites = true;
        self.sx(T, dst, size);
        self.sx(P, src, size);
        let carry = if cmp { CV } else { X };
        if sub {
            self.sltu(carry, T, P);
            self.sub(V, T, P);
        } else {
            self.add(V, T, P)
        }
        self.sx(NZ, V, size);
        if !sub {
            self.sltu(carry, NZ, T)
        }
        if !cmp && size < 2 {
            self.narrow_flags();
            if self.prepay && D.contains(dst) {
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
            self.xor(overflow, T, NZ);
            self.op(if sub { Alu::Xnor } else { Alu::Xor }, tmp, P, NZ);
            self.and(overflow, overflow, tmp);
            self.srli(overflow, overflow, 31);
        } else {
            self.xor(overflow, V, NZ);
            self.snez(overflow, overflow);
        }
        self.sh1add(CV, overflow, carry);
    }
    fn narrow_flags(&mut self) {
        // A byte or word overflows exactly when sign extension changes
        // the full precision result. Carry is already available in X.
        self.xor(T, V, NZ);
        self.snez(T, T);
        self.sh1add(CV, T, X);
    }
    fn math_imm(&mut self, dst: Reg, value: u32, size: u32, sub: bool, cmp: bool) {
        let k = match size {
            0 => signed_byte(value),
            1 => signed_half(value),
            _ => value.cast_signed(),
        };
        // SLTIU sign-extends its 12-bit literal before unsigned comparison.
        // Subtraction must encode both the comparison and the negation.
        if !Imm::fits(k) || (sub && k == -2048) {
            self.li(P, k);
            return self.math(dst, P, size, sub, cmp);
        }
        self.overwrites = true;
        self.sx(T, dst, size);
        let carry = if cmp { CV } else { X };
        if sub {
            self.sltiu(carry, T, k);
        }
        let delta = if sub { -k } else { k };
        self.addi(V, T, delta);
        self.sx(NZ, V, size);
        if !sub {
            self.sltu(carry, NZ, T);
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
            self.slt(overflow, T, NZ);
        } else {
            self.slt(overflow, NZ, T);
        }
        self.sh1add(CV, overflow, carry);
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
            self.addi(STEPS, STEPS, n);
        } else if cfg!(feature = "m68k-jit-check") {
            self.lw(T, SP, 68);
            self.addi(T, T, n);
            self.sw(T, SP, 68);
        }
    }
    fn charge(&mut self) {
        if !self.prepay {
            self.addi(LEFT, LEFT, self.cost.wrapping_neg());
            self.steps(self.prior + 1);
        }
    }
    fn push_address(&mut self, address: u32) -> Option<()> {
        self.addr(39, 2)?;
        self.primary_pointer(2, true);
        self.li(T, address.swap_bytes());
        self.sw(T, self.memory, self.displacement);
        self.cost += if self.classic.is_some() { 8 } else { 4 };
        self.advance(39, 2);
        Some(())
    }
    // Return the inverted condition for the even member of each Bcc pair.
    fn direct_condition(&mut self, cc: u32) -> Option<(Test, Reg, Reg)> {
        let (next, predicate) = self.predicate?;
        if next != self.pc {
            return None;
        }
        if matches!(predicate, Predicate::Logical | Predicate::MoveQuick(..)) {
            // Logical operations clear both carry and overflow.
            return match cc {
                2 | 3 => Some((Test::Eq, NZ, ZERO)),
                10..=13 => Some((Test::Lt, NZ, ZERO)),
                14 | 15 => Some((Test::Ge, ZERO, NZ)),
                _ => None,
            };
        }
        if matches!(cc, 10 | 11) {
            return Some((Test::Lt, NZ, ZERO));
        }
        let rhs = match predicate {
            Predicate::Compare => P,
            Predicate::Immediate(0) => ZERO,
            Predicate::Immediate(k) if matches!(cc, 2 | 3 | 12..=15) => {
                self.li(P, k);
                P
            }
            _ => return None,
        };
        match cc {
            2 | 3 => Some((Test::Geu, rhs, T)),
            4 | 5 => Some((Test::Ltu, T, rhs)),
            12 | 13 => Some((Test::Lt, T, rhs)),
            14 | 15 => Some((Test::Ge, rhs, T)),
            _ => None,
        }
    }
    fn branch(&mut self, cc: u32, target: u32) -> Option<()> {
        if target & 1 != 0 || target >= self.end {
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
                self.andi(T, CV, 1);
                self.seqz(V, NZ);
                self.or(T, T, V);
                (Test::Ne, T, ZERO)
            }
            4 | 5 => {
                self.andi(T, CV, 1);
                (Test::Ne, T, ZERO)
            }
            6 | 7 => (Test::Eq, NZ, ZERO),
            8 | 9 => {
                self.andi(T, CV, 2);
                (Test::Ne, T, ZERO)
            }
            10 | 11 => {
                self.xor(T, NZ, CV);
                (Test::Lt, T, ZERO)
            }
            12..=15 => {
                // Signed comparison: N xor V, optionally combined with Z.
                self.slli(T, CV, 30);
                self.xor(T, T, NZ);
                self.xor(T, T, CV);
                if cc >= 14 {
                    self.seqz(V, NZ);
                    self.sub(V, ZERO, V);
                    self.or(T, T, V);
                }
                (Test::Lt, T, ZERO)
            }
            _ => return None,
        };
        let (skip, a, b) = cond;
        self.conditional(skip.when(cc & 1 == 0), a, b, target);
        if self.classic.is_some() {
            // The untaken path takes 8 clocks with a byte displacement, 12 with a word.
            self.addi(LEFT, LEFT, if self.next - self.pc == 2 { 2 } else { -2 });
        }
        Some(())
    }
    // MOVE.W d16(A5),Dn followed by ADD.W/SUB.W from the checked
    // data page to the same register. The block has prepaid its clocks.
    // No intermediate result can escape through an I/O or alignment
    // guard. Only the final arithmetic sets the visible flags, including X.
    fn word_sum(&mut self, anchor: u32, dn: Reg) {
        let page = self.ram_base.wrapping_add(PAGE_OFFSET);
        let mut terms = self.text[self.next as usize..]
            .as_chunks::<4>()
            .0
            .iter()
            .take((14 - self.prior) as usize)
            .map_while(|&[a, b, h, l]| {
                let op = u32::from(u16::from_be_bytes([a, b]));
                let off = anchor
                    .wrapping_add_signed(i32::from(i16::from_be_bytes([h, l])))
                    .wrapping_sub(page);
                (matches!(op & 0xf1ff, 0xd06d | 0x906d)
                    && D.at(op >> 9) == dn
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
        let (Some(branch), Some(0xfffc)) = (self.peek(self.pc + 2), self.peek(self.pc + 4)) else {
            return;
        };
        if branch & 0xfff8 != 0x51c8 {
            return;
        }
        let src = D.at(op);
        let dst = D.at(op >> 9);
        let count = D.at(branch);
        if src == dst || count == src || count == dst {
            return;
        }
        self.li(V, 12);
        self.divu(P, LEFT, V);
        self.zx(T, count, 1);
        self.minu(P, P, T);
        self.sub(count, count, P);
        self.mul(V, P, V);
        self.sub(LEFT, LEFT, V);
        if cfg!(feature = "m68k-jit-check") {
            self.lw(T, SP, 68);
            self.sh1add(T, P, T);
            self.sw(T, SP, 68);
        }
        self.mul(V, P, src);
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
    fn copy_loop(&mut self, op: u32) -> bool {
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
        let end = self.wide_copy(n * count, mode, counter);
        if split {
            self.unbias_copy();
        }
        // Keep a short scalar fallback in the looped variants. The
        // guest registers and clocks below use the original trip count.
        let chunk = if looped { 4 } else { n };
        self.li(counter, if looped { 16 } else { count });
        let top = self.code.len();
        self.copy_words(chunk, if packed { 0 } else { 2048 });
        self.addi(EA, EA, 4 * chunk);
        self.addi(V, V, 4 * chunk);
        self.copy_back_edge(counter, top);
        if let Some(end) = end {
            self.code.jump_here(end);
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

    // Two aligned words can only alias at group boundaries. For PIE
    // require disjoint spans too. Never depend on forwarding between
    // vector stores and subsequent vector or scalar loads.
    fn wide_copy(&mut self, words: u32, mode: TraceMode, counter: Reg) -> Option<Hole> {
        let group = match mode {
            TraceMode::Paired => 2,
            m if m == TraceMode::Vector || m.vector_loop() => 4,
            _ => return None,
        };
        if !(16..=64).contains(&words) || !words.is_multiple_of(group) {
            return None;
        }
        self.or(T, EA, V);
        self.andi(T, T, group * 4 - 1);
        if group == 4 {
            // Unsigned (dst - src + span - 1) < 2*span - 1 covers
            // overlap in either direction, including identical pointers.
            let span = words * 4;
            self.sub(NZ, V, EA);
            self.addi(NZ, NZ, span - 1);
            self.sltiu(NZ, NZ, 2 * span - 1);
            self.or(T, T, NZ);
        }
        let scalar = self.code.hole();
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
            self.lw(T, EA, words * 4 - 4);
        }
        let top = self.code.len();
        if pie {
            let burst = if matches!(mode, TraceMode::Burst | TraceMode::CompactBurst) {
                &Vector::ALL[..]
            } else {
                &Vector::ALL[..1]
            };
            let mut left = chunk;
            while left != 0 {
                for &q in burst {
                    self.vector_load(q);
                }
                for &q in burst {
                    self.vector_store(q);
                    left -= 4;
                }
            }
        } else {
            // Two independent loads on RV32. Model four-word transfers
            // on machines without Xespv for differential testing.
            let regs = if group == 2 {
                &[NZ, T][..]
            } else {
                &[CV, P, NZ, T][..]
            };
            for i in 0..chunk / group {
                let first = i * group * 4;
                for (offset, &reg) in slots(first).zip(regs) {
                    self.lw(reg, EA, offset);
                }
                for (offset, &reg) in slots(first).zip(regs) {
                    self.sw(reg, V, offset);
                }
            }
            if looped {
                self.addi(EA, EA, chunk * 4);
                self.addi(V, V, chunk * 4);
            }
        }
        if looped {
            self.copy_back_edge(counter, top);
        }
        let end = self.code.hole();
        self.code.branch_here(scalar, Test::Ne, T, ZERO);
        Some(end)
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
    fn copies(&mut self, src: Reg, dst: Reg, n: u32) {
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
    // ADDX/SUBX on byte and word registers. The signed result fits RV32.
    // Sticky Z may only be cleared. OR its previous nonzero test into
    // the low bit of NZ, leaving the new sign intact.
    fn extended(&mut self, dst: Reg, src: Reg, size: u32, sub: bool) {
        let op = if sub { Alu::Sub } else { Alu::Add };
        self.sx(T, dst, size);
        self.sx(P, src, size);
        self.op(op, V, T, P);
        self.op(op, V, V, X);
        self.zx(T, dst, size);
        self.zx(P, src, size);
        self.op(op, T, T, P);
        self.op(op, T, T, X);
        self.bexti(X, T, 8 << size);
        self.sx(T, V, size);
        self.xor(CV, T, V);
        self.snez(CV, CV);
        self.sh1add(CV, CV, X);
        self.snez(NZ, NZ);
        self.or(NZ, NZ, T);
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
            // Only a memory base may use the host pointer. Reject
            // unhandled guest reads (including indexed addressing).
            let written = self.code[start..]
                .iter()
                .fold(0, |set, word| set | word.writes());
            if written & PAGE.bit() != 0
                || self.code[start..]
                    .iter()
                    .any(|&word| reads_value(word, PAGE))
            {
                self.links.truncate(links);
                return None;
            }
            if written & A.at(6).bit() != 0 {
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
                    let kept = V.bit() | NZ.bit() | X.bit();
                    if self.code[at..last.site]
                        .iter()
                        .any(|word| word.is_plain() && word.writes() & kept != 0)
                    {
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
        let at = self.pc;
        let (other, expected) = match op & 0xf1f8 {
            0x1010 => (at + 2, 0x3018),
            0x3018 if at >= 2 => (at - 2, 0x1010),
            _ => return false,
        };
        self.peek(other)
            .is_some_and(|other| other & 0xf1ff == expected | (op & 7))
    }

    fn lower(&mut self) -> Option<()> {
        let op = self.fetch()?;
        let ea = op & 63;
        // The data register and the address register of either field.
        let (r, ar) = (D.at(op), A.at(op));
        let (dn, an) = (D.at(op >> 9), A.at(op >> 9));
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
                self.extended(dn, r, size, group == 9);
            }
            0x48c0..=0x48c7 => {
                self.sx(r, r, 1);
                self.nz(r, 2);
            }
            _ if op & 0xf1f8 == 0xc188 => {
                self.mov(V, ar);
                self.mov(ar, dn);
                self.mov(dn, V);
            }
            // The status byte of a latch is immutable during native
            // execution. Its data byte still needs a side-effecting read.
            0x0839
                if self.classic.is_some()
                    && matches!(
                        (self.peek(self.next + 2), self.peek(self.next + 4)),
                        (Some(0x14), Some(0)) | (Some(0x50), Some(2))
                    ) =>
            {
                let bit = self.fetch()? & 7;
                let port = self.constant(2)?;
                let status = if self.cache_status() {
                    STEPS
                } else {
                    self.lw(T, SP, 52);
                    self.lw(V, T, 88);
                    V
                };
                self.srli(T, status, 8);
                self.li(EA, port);
                self.require(Test::Eq, T, EA);
                self.andi(T, NZ, !3);
                self.xor(CV, CV, T);
                self.bexti(NZ, status, bit);
                self.cost += 4;
            }
            0x5ac0..=0x5ac7 => {
                self.xor(V, NZ, CV);
                self.srli(V, V, 31);
                self.addi(V, V, -1);
                self.merge(r, V, 0);
            }
            0x50c0..=0x50ff if ea < 8 || (16..=57).contains(&ea) => {
                self.li(V, -1);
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
                self.ori(r, r, 0x80);
            }
            0x4ad0..=0x4ad7 => {
                // TAS on private RAM tests the old byte and preserves X.
                self.operand(ea, 0, true)?;
                self.load(0);
                self.nz(V, 0);
                self.ori(V, V, 0x80);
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
                        self.rev8(V, V);
                    } else {
                        self.read(31, 2)?
                    }
                } else if op == 0x4efb {
                    self.addr(59, 2)?;
                    self.mov(V, EA)
                } else {
                    self.mov(V, ar)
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
                self.rori(T, P, 1);
                if self.end.is_power_of_two() {
                    self.srli(T, T, self.end.trailing_zeros() - 1);
                    self.require(Test::Eq, T, ZERO);
                } else {
                    // ROR 1 places an odd PC above any valid halfword index.
                    self.li(EA, self.end / 2);
                    self.require(Test::Ltu, T, EA);
                }
                if op == 0x4e75 {
                    self.advance(31, 2)
                } else if op & 0xfff8 == 0x4e90 {
                    // JSR (An) uses the old An even for JSR (A7).
                    // Validate target and stack before committing either.
                    self.push_address(self.base + self.next)?;
                }
                self.charge();
                self.jump_to(self.dispatch);
                return Some(());
            }
            0x6000..=0x6fff => {
                let disp = match op & 255 {
                    0 => signed_half(self.fetch()?),
                    255 => return None,
                    _ => signed_byte(op),
                };
                return self.branch((op >> 8) & 15, (self.pc + 2).wrapping_add_signed(disp));
            }
            0x51c8..=0x51cf | 0x57c8..=0x57cf => {
                let disp = signed_half(self.fetch()?);
                let target = (self.pc + 2).wrapping_add_signed(disp);
                if target >= self.end || target & 1 != 0 {
                    return None;
                }
                if target == self.pc && op & 0x0f00 == 0x100 {
                    // DBRA to itself. Include the step crossing the deadline.
                    self.addi(T, LEFT, -1);
                    if self.classic.is_some() {
                        self.li(V, 10);
                        self.divu(T, T, V);
                    } else {
                        self.srli(T, T, 3);
                    }
                    self.zx(P, r, 1);
                    self.minu(T, T, P);
                    self.addi(T, T, 1);
                    if self.anchor.is_none() && !self.cache_status() {
                        self.add(STEPS, STEPS, T);
                    } else if cfg!(feature = "m68k-jit-check") {
                        self.lw(V, SP, 68);
                        self.add(V, V, T);
                        self.sw(V, SP, 68);
                    }
                    self.sub(V, r, T);
                    if self.classic.is_some() {
                        self.li(P, 10);
                        self.mul(T, T, P);
                    } else {
                        self.slli(T, T, 3);
                    }
                    self.sub(LEFT, LEFT, T);
                    self.merge(r, V, 1);
                    self.sx(V, r, 1);
                    self.addi(V, V, 1);
                    self.conditional(Test::Eq, V, ZERO, target);
                    if self.classic.is_some() {
                        self.addi(LEFT, LEFT, -4);
                    }
                    return Some(());
                }
                self.charge();
                // DBEQ skips decrement and branch when Z is set.
                if op & 0x0f00 == 0x700 {
                    if self.next >= self.end {
                        return None;
                    }
                    self.conditional(Test::Ne, NZ, ZERO, self.next);
                }
                self.zx(P, r, 1);
                // Only the terminal decrement can borrow from bit 16.
                self.skip(Test::Eq, P, ZERO, 2);
                self.addi(r, r, -1);
                self.link(target);
                self.li(T, 65535);
                self.or(r, r, T);
                if self.classic.is_some() {
                    self.addi(LEFT, LEFT, -4);
                }
                return Some(());
            }
            _ if op & 0xf100 == 0x7000 => {
                let value = signed_byte(op);
                self.li(dn, value);
                self.nz(dn, 2);
                self.predicate = Some((self.next, Predicate::MoveQuick(dn, value)));
            }
            _ if self.text.len() == 0x4000
                && op & 0xf1f8 == 0x20d8
                && ar != an
                && self.peek(self.next) == Some(op) =>
            {
                let mut n = 2;
                while n < 16 && self.peek(self.pc + 2 * n) == Some(op) {
                    n += 1;
                }
                self.copies(ar, an, n);
                return Some(());
            }
            0x1000..=0x3fff => {
                let size = match group {
                    1 => 0,
                    2 => 2,
                    _ => 1,
                };
                let dest = ((op >> 3) & 56) | ((op >> 9) & 7);
                // A memory-to-memory MOVE copies bytes unchanged. Convert
                // only the flags, after both address checks have succeeded.
                let raw = size != 0 && (16..60).contains(&ea) && (16..=57).contains(&dest);
                let source = if self.genius() && self.rom && self.book_read(op) {
                    // The opening book is in low ROM. Check the live
                    // address for each load, including direct entry at
                    // the second MOVE. RAM and odd words use the bus.
                    self.require_in(ar, in_page(18, size, 0));
                    self.lw(EA, SP, 60);
                    self.add(EA, EA, ar);
                    self.point(0, false);
                    self.load(size);
                    self.cost += super::GENIUS_ROM_WAIT;
                    V
                } else if raw {
                    self.read_memory(ea, size)?;
                    self.load_raw(size);
                    V
                } else if ea < 8 {
                    D.at(ea)
                } else {
                    self.read(ea, size)?;
                    V
                };
                match dest {
                    0..=7
                        if self.prepay
                            && size == 1
                            && ea == 45
                            && let Some(anchor) = self.anchor =>
                    {
                        self.word_sum(anchor, dn);
                    }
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
                            self.rev8(NZ, V);
                            if size == 1 {
                                self.srai(NZ, NZ, 16);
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
                    self.nz(D.at(ea), size);
                } else if size == 0 && (16..60).contains(&ea) {
                    // TST.B needs only a sign-extended value. Load it into
                    // the flags register directly, even across a guard.
                    self.read_memory(ea, 0)?;
                    self.lb(NZ, self.memory, self.displacement);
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
                    self.merge(r, ZERO, size)
                } else if ea <= 57 {
                    self.operand(ea, size, true)?;
                    self.mov(V, ZERO);
                    self.write(size);
                    self.advance(ea, size);
                } else {
                    return None;
                }
                self.nz(ZERO, 2);
            }
            0x487a => {
                let pc = self.base + self.next;
                let displacement = signed_half(self.fetch()?);
                self.push_address(pc.wrapping_add_signed(displacement))?;
            }
            0x4840..=0x4847 => {
                self.rori(r, r, 16);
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
                    self.math(ZERO, r, size, true, false)
                } else {
                    self.not(V, r);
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
                self.mov(V, ar);
                self.mov(ar, an);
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
                self.andi(T, NZ, !3);
                self.xor(CV, CV, T);
                if self.classic.is_some() && ea < 8 && size != 0 {
                    if let Some(bit) = imm {
                        self.cost += (bit & 16) >> 3;
                    } else {
                        // BCHG/BCLR/BSET use the original bit number even
                        // when source and destination are the same register.
                        self.andi(T, dn, 16);
                        self.srli(T, T, 3);
                        self.sub(LEFT, LEFT, T);
                    }
                }
                // Zbs uses the low five index bits, as the 68k does for
                // register operands. Byte operands wrap at eight instead.
                // Extract before modifying even when Dn is both operands.
                let operation = match size {
                    0 => None,
                    1 => Some((Shift::Binvi, Alu::Binv)),
                    2 => Some((Shift::Bclri, Alu::Bclr)),
                    _ => Some((Shift::Bseti, Alu::Bset)),
                };
                if let Some(bit) = imm {
                    let bit = bit & if ea < 8 { 31 } else { 7 };
                    self.bexti(NZ, value, bit);
                    if let Some((update, _)) = operation {
                        self.op_shift(update, value, value, bit);
                    }
                } else {
                    let bit = if ea < 8 {
                        dn
                    } else {
                        self.andi(T, dn, 7);
                        T
                    };
                    self.bext(NZ, value, bit);
                    if let Some((_, update)) = operation {
                        self.op(update, value, value, bit);
                    }
                }
                if size != 0 && ea >= 8 {
                    self.write(0);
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
                    self.require(Test::Geu, T, EA);
                } else {
                    self.li(T, self.base + self.end);
                    self.require(Test::Geu, EA, T);
                }
                self.pointer(2, false);
                self.load(2);
                self.xor(V, V, dn);
                self.nz(V, 2);
                self.rev8(T, V);
                self.sh(T, EA, 0);
                self.srli(T, T, 16);
                self.sh(T, EA, 2);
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
                    self.op(logical(kind), V, V, src);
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
                    self.addi(ar, ar, if sub { count.wrapping_neg() } else { count });
                } else {
                    return None;
                }
            }
            _ if matches!(group, 9 | 13) && size == 3 && ea == 60 => {
                let value = if op & 256 == 0 {
                    signed_half(self.fetch()?).cast_unsigned()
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
                    GUEST.at(ea)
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
                        self.andi(dn, src, mask);
                        self.nz(dn, 2);
                    } else {
                        // AND.B/W leaves the high ones from MOVEQ intact.
                        self.andi(V, src, mask);
                        self.li(T, if size == 0 { !255 } else { !65535 });
                        self.or(dn, V, T);
                        self.nz_from(V, size, dn);
                    }
                    self.straight = true;
                    return Some(());
                }
                if group == 8 && ea >= 16 {
                    // The loaded source is zero-extended.
                    self.or(dn, dn, src);
                    self.nz(dn, size);
                } else if matches!(group, 8 | 12) {
                    self.op(if group == 8 { Alu::Or } else { Alu::And }, V, dn, src);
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
                self.xor(V, r, dn);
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
                        0 => (AluImm::Ori, v),
                        2 => (AluImm::Andi, v | !255),
                        _ => (AluImm::Xori, v),
                    };
                    self.op_imm(kind, r, r, imm);
                    self.nz(r, size);
                } else {
                    match op >> 8 {
                        4 | 6 | 12 => self.math_imm(r, v, size, op >> 8 != 6, op >> 8 == 12),
                        kind => {
                            self.li(V, v);
                            self.op(logical(kind), V, V, r);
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
                self.srli(X, V, count - 1);
                self.andi(X, X, 1);
                self.srai(V, V, count);
                self.mov(NZ, V);
                self.mov(CV, X);
                self.merge(r, V, 1)
            }
            _ if op & 0xfff8 == 0xe210 => {
                self.zx(V, r, 0);
                self.slli(T, X, 7);
                self.andi(X, V, 1);
                self.srli(V, V, 1);
                self.or(V, V, T);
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
                self.rori(r, r, 32 - count);
                self.mov(NZ, r);
                self.andi(CV, r, 1);
            }
            _ if op & 0xf1f8 == 0xe158 => {
                self.zx(V, r, 1);
                self.slli(T, V, count);
                self.srli(V, V, 16 - count);
                self.or(V, V, T);
                self.merge(r, V, 1);
                self.sx(NZ, V, 1);
                self.andi(CV, r, 1);
            }
            _ if op & 0xf1f8 == 0xe058 => {
                self.zx(V, r, 1);
                self.srli(T, V, count);
                self.slli(V, V, 16 - count);
                self.or(V, V, T);
                self.merge(r, V, 1);
                self.sx(NZ, V, 1);
                self.srli(CV, r, 15);
                self.andi(CV, CV, 1);
            }
            // LSR.B/W Dn,Dm. A zero count clears C but leaves X alone.
            // Clamp beyond the operand width before RV32 masks to five bits.
            _ if self.classic.is_none() && op & 0xf138 == 0xe028 && size < 2 => {
                self.zx(V, r, size);
                self.andi(P, dn, 63);
                self.li(T, (8 << size) + 1);
                self.minu(P, P, T);
                self.addi(T, P, -1);
                self.bext(CV, V, T); // bext, bit 31 is zero for count 0
                self.skip(Test::Eq, P, ZERO, 1);
                self.mov(X, CV);
                self.srl(V, V, P);
                self.sx(NZ, V, size);
                self.merge_clean(r, V, size);
            }
            _ if op & 0xf038 == 0xe008 && size < 3 => {
                self.zx(V, r, size);
                if op & 256 == 0 {
                    self.srli(X, V, count - 1);
                    self.srli(V, V, count);
                } else {
                    self.srli(X, V, (8 << size) - count);
                    self.slli(V, V, count);
                }
                self.andi(X, X, 1);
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

fn delta(reg: Reg, size: u32) -> u32 {
    if reg == A.at(7) && size == 0 {
        2
    } else {
        1 << size
    }
}

/// The operation of an immediate instruction, by its opcode's high byte.
fn logical(kind: u32) -> Alu {
    match kind {
        0 => Alu::Or,
        2 => Alu::And,
        _ => Alu::Xor,
    }
}

/// In the page of `1 << shift` bytes with this number, and aligned to the operand's size.
fn in_page(shift: u32, size: u32, number: u32) -> Extent {
    Extent::Page {
        shift,
        align: size,
        page: Page::Number(number),
        scratch: T,
    }
}

/// The entry of a place of the text in the table.
const fn index(pc: u32) -> usize {
    pc as usize / 2
}

/// A jump that leaves no return address.
fn is_jump(word: Word) -> bool {
    matches!(word.inst(), Inst::Jal { rd: ZERO, .. })
}

/// Where the code from `start` on stops being a straight line whose only branches are the guards
/// that still wait for their exits.
fn single_entry(code: &[Word], start: usize) -> usize {
    let ends = |word: &Word| match word.inst() {
        Inst::Unresolved | Inst::Jal { .. } => true,
        Inst::Branch { .. } => !word.is_open_branch(),
        _ => false,
    };
    code[start..]
        .iter()
        .position(ends)
        .map_or(code.len(), |at| start + at)
}

/// Whether an instruction computes with the register, or stores it. A load or a store may use it
/// as its base.
fn reads_value(word: Word, reg: Reg) -> bool {
    match word.inst() {
        Inst::Store { value, .. } => value == reg,
        Inst::Load { .. } | Inst::Jalr { .. } => false,
        _ => word.reads() & reg.bit() != 0,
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
) -> Result<Compiled, Error> {
    let end = u32::try_from(text.len()).map_err(|_| Error::TooLong(text.len()))?;
    let entries = index(end);
    let words = match end {
        4096 => 48 * 1024,
        0x4000 => 192 * 1024,
        _ => MAX_WORDS,
    };
    // A program may load a data segment base using LEA absolute.l,A5.
    // Use this only as a prediction. Never trust an instruction pattern
    // for a guest memory address without checking the register at runtime.
    let classic_a5 = if classic.is_some() && base == 0 {
        text.windows(6).step_by(2).find_map(|op| {
            let (&[0x4b, 0xf9], &addr) = (op.first_chunk()?, op.last_chunk()?) else {
                return None;
            };
            let addr = u32::from_be_bytes(addr);
            (addr.wrapping_sub(ram_base) < 0x2000).then_some(addr)
        })
    } else {
        None
    };
    let mut b = Builder {
        classic,
        classic_a5,
        text,
        end,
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
        code: Code::with_capacity(entries, words - entries)?,
        wanted: vec![false; entries],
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
    let targets = b.targets();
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
        for pc in (0..end).step_by(2) {
            if b.code.entry(index(pc)).is_none() && (!b.genius() || b.wanted[index(pc)]) {
                let next = b.translate(pc, &[])?;
                b.continue_at(next);
            }
        }
    }
    if classic.is_some() || b.genius() {
        // Compile missed branch destinations. Indirect jumps to extension
        // words leave via dispatch with their original P still live.
        let mut i = 0;
        while let Some(&(_, target, _)) = b.links.get(i) {
            i += 1;
            let mut pc = target;
            while pc < end && b.code.entry(index(pc)).is_none() {
                pc = b.translate(pc, &[])?;
            }
            if pc != target || pc >= end {
                b.continue_at(pc);
            }
        }
        for entry in 0..entries {
            if b.code.entry(entry).is_none() {
                b.code.set_entry(entry, Some(b.exit));
            }
        }
    }
    b.exits(true);
    b.room(0)?;
    for (site, pc, conditional) in std::mem::take(&mut b.links) {
        let entry = index(pc);
        let to = b.code.entry(entry).ok_or(Error::Entry(entry))?;
        if conditional {
            b.code.set_skipped_jump(site, to);
        } else {
            b.code.set_jump(site, to);
        }
    }
    #[cfg(any(test, feature = "board-bench", feature = "rv32-bench"))]
    let (frame, body_start, ordered_end) = if let Some(mask) = relative::registers(variant)
        && let Some(map) = relative::rewrite(&mut b.code, frame.start, frame.end..body_start, mask)
    {
        b.dispatch = map[b.dispatch];
        b.exit = map[b.exit];
        (
            frame.start..map[frame.end],
            map[body_start],
            map[ordered_end],
        )
    } else {
        (frame, body_start, ordered_end)
    };
    if dense {
        locality::dense(&mut b.code[frame])?;
        locality::dense(&mut b.code[body_start..])?;
    }
    let layout = Layout {
        header: HEADER,
        stride: 2,
        pc: Some(P),
        scratch: T,
        dispatch: b.dispatch,
        exit: b.exit,
    };
    // Genius warms up in the book reader. Promoting those routines
    // during the first move costs more than they save in the search.
    let seed = if b.genius() {
        None
    } else {
        Seed::new(&b.code, layout)
    };
    let binary = if crate::rv32::COMPRESSED {
        b.code.finish_compact(HEADER, |words, labels| {
            if variant.scheduled() {
                let range = body_start..ordered_end;
                schedule::run(&mut words[range.clone()], &labels[range], variant);
            }
        })?
    } else {
        b.code.finish(HEADER)?
    };
    Ok(Compiled { binary, seed })
}
