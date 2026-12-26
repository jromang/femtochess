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

mod address;
mod arithmetic;
mod budget;
mod bytes;
mod control;
mod copies;
mod entry;
mod handoff;
mod live;
mod locality;
mod lower;
mod moves;
mod returns;
mod scan;
mod schedule;
mod trace;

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

use crate::jit68k::{JitProfile, Recorded, Target};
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

/// What to translate, and where it is.
#[derive(Clone, Copy)]
pub(super) struct Source<'a> {
    pub(super) text: &'a [u8],
    /// The guest's address of the text.
    pub(super) base: u32,
    pub(super) ram_base: u32,
    pub(super) ram_size: u32,
    /// Whether there is a ROM at zero to read.
    pub(super) rom: bool,
    /// The value of A5, if it is to stay the same.
    pub(super) anchor: Option<u32>,
    /// The size of the hash table's bank, or 0.
    pub(super) hash_bytes: usize,
    pub(super) profile: &'static JitProfile,
    pub(super) classic: Option<super::classic::Map>,
}

#[cfg(test)]
impl Source<'static> {
    /// The 68040's search as it is in the machine, without its text.
    fn fidelity() -> Self {
        const RAM: u32 = 0x101_8000;
        Self {
            text: &[],
            base: RAM,
            ram_base: RAM,
            ram_size: 0x8000,
            rom: true,
            anchor: Some(RAM + 0x4ce0),
            hash_bytes: 0x10_0000,
            profile: &crate::eag68k::EAG_040,
            classic: None,
        }
    }
}

struct Builder<'a> {
    target: Target,
    profile: &'static JitProfile,
    predicate: Option<(u32, Predicate)>,
    classic: Option<super::classic::Map>,
    classic_a5: Option<u32>,
    text: &'a [u8],
    /// Its size.
    end: u32,
    base: u32,
    ram_base: u32,
    ram_size: u32,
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
        if !(self.rom && self.end == 0x4000 || self.profile.mixed) {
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
            // Some programs have a word of data before routines reached
            // by indirect jump. After an RTS or BRA, allow re-entry past
            // that word even if the linear scan decoded it as an opcode.
            if self.profile.mixed && (op == 0x4e75 || op >> 8 == 0x60) {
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

    /// What was recorded of the text, if it is the one: the order and the
    /// return hints refer to offsets in it.
    fn recorded(&self) -> Option<&'static Recorded> {
        self.profile.recorded.filter(|recorded| {
            self.rom
                && self.end == 0x4000
                && self.base == self.ram_base
                && self.anchor == self.ram_base.checked_add(recorded.anchor)
        })
    }

    fn linear_pass(&mut self, targets: &[bool]) -> Result<(), Error> {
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
        // Leave space for the pending exits and one unrolled instruction.
        // A bank full of repeated copies must not grow the buffer again.
        self.room(1024)?;
        self.flush_exits();
        let start = self.code.len();
        let guards = self.guards.len();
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
            if matches!(op & 0xf1f8, 0x9040 | 0xd040) {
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
        while self.prior < limit && self.straight && targets.get(index(self.next)) == Some(&false) {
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
            if self.profile.mixed && self.code.entry(index(at)).is_none() {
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
            self.prune(start + 2, guards + 1);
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
                Flags::Logical(..) => return result,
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

/// The value of A5 that a program loads with LEA absolute.l,A5.
/// Use this only as a prediction. Never trust an instruction pattern
/// for a guest memory address without checking the register at runtime.
fn data_segment(text: &[u8], ram_base: u32) -> Option<u32> {
    text.windows(6).step_by(2).find_map(|op| {
        let (&[0x4b, 0xf9], &addr) = (op.first_chunk()?, op.last_chunk()?) else {
            return None;
        };
        let addr = u32::from_be_bytes(addr);
        (addr.wrapping_sub(ram_base) < 0x2000).then_some(addr)
    })
}

impl<'a> Builder<'a> {
    fn new(source: Source<'a>) -> Result<Self, Error> {
        let Source {
            text,
            base,
            ram_base,
            ram_size,
            rom,
            anchor,
            hash_bytes,
            profile,
            classic,
        } = source;
        let end = u32::try_from(text.len()).map_err(|_| Error::TooLong(text.len()))?;
        let entries = index(end);
        let words = match end {
            4096 => 48 * 1024,
            0x4000 => 192 * 1024,
            _ => MAX_WORDS,
        };
        let classic_a5 = if classic.is_some() && base == 0 {
            data_segment(text, ram_base)
        } else {
            None
        };
        Ok(Self {
            target: Target::current(),
            profile,
            classic,
            classic_a5,
            text,
            end,
            base,
            ram_base,
            ram_size,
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
            outline: false,
            deferred: Vec::new(),
            replay_words: Vec::new(),
        })
    }

    // Data intermixed with instructions can cause the linear pass to
    // miss a target. Where the program is known to have some, compiling
    // every extension word as well as all the resumable instructions
    // would overflow the code buffer.
    fn missed_places(&mut self) -> Result<(), Error> {
        for pc in (0..self.end).step_by(2) {
            let entry = index(pc);
            if self.code.entry(entry).is_none() && (!self.profile.mixed || self.wanted[entry]) {
                let next = self.translate(pc, &[])?;
                self.continue_at(next);
            }
        }
        Ok(())
    }

    // Compile missed branch destinations. Indirect jumps to extension
    // words leave via dispatch with their original P still live.
    fn missed_destinations(&mut self) -> Result<(), Error> {
        let mut i = 0;
        while let Some(&(_, target, _)) = self.links.get(i) {
            i += 1;
            let mut pc = target;
            while pc < self.end && self.code.entry(index(pc)).is_none() {
                pc = self.translate(pc, &[])?;
            }
            if pc != target || pc >= self.end {
                self.continue_at(pc);
            }
        }
        for entry in 0..self.code.entries() {
            if self.code.entry(entry).is_none() {
                self.code.set_entry(entry, Some(self.exit));
            }
        }
        Ok(())
    }

    fn resolve_links(&mut self) -> Result<(), Error> {
        for (site, pc, conditional) in std::mem::take(&mut self.links) {
            let entry = index(pc);
            let to = self.code.entry(entry).ok_or(Error::Entry(entry))?;
            if conditional {
                self.code.set_skipped_jump(site, to);
            } else {
                self.code.set_jump(site, to);
            }
        }
        Ok(())
    }
}

pub(super) fn compile(source: Source<'_>) -> Result<Compiled, Error> {
    let mut b = Builder::new(source)?;
    let frame = b.entry();
    let body_start = b.code.len();
    let targets = b.targets();
    let recorded = b.recorded();
    let ordered_end = if let Some(recorded) = recorded {
        b.ordered_pass(recorded, &targets)?
    } else {
        b.linear_pass(&targets)?;
        body_start
    };
    if b.classic.is_none() {
        b.missed_places()?;
    }
    if b.classic.is_some() || b.profile.mixed {
        b.missed_destinations()?;
    }
    b.exits(true);
    b.room(0)?;
    b.resolve_links()?;
    if recorded.is_some() {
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
    let seed = if b.profile.second {
        Seed::new(&b.code, layout)
    } else {
        None
    };
    let is_scheduled = recorded.is_some() && b.target == Target::P4;
    let binary = if crate::rv32::COMPRESSED {
        b.code.finish_compact(HEADER, |words, labels| {
            if is_scheduled {
                let range = body_start..ordered_end;
                schedule::run(&mut words[range.clone()], &labels[range]);
            }
        })?
    } else {
        b.code.finish(HEADER)?
    };
    Ok(Compiled { binary, seed })
}
