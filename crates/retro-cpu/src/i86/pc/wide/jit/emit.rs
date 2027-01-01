//! One RV32 region per page. Only observed x86 instruction boundaries
//! are eligible entry points. No indirect jump ever uses a guest address.
use super::super::{AX, Byte, CX, DS, Halt, Long, SP, SS, Size, Wide, Word};
use super::{Links, PAGE, Registers, Starts, StopCheck, frame};
use crate::rv32::{Bounds, Compiled, Image};
use femtochess_rv32::{Code, Emitter, Error, Header, Reg, Test};

mod address;
mod bits;
mod ops;
mod segments;

const Z: Reg = Reg::ZERO;
const FRAME: Reg = Reg::new(10);
const CHECKED: Reg = Reg::new(8);
const STACK_BASE: Reg = CHECKED;
const RAM: Reg = Reg::new(11);
const GPR: [Reg; 8] = Reg::all([12, 13, 14, 15, 16, 17, 28, 29]);
// A region makes no native calls. Save the return address on entry
// and use its register as the base of guest instruction offsets.
const IP_BASE: Reg = Reg::RA;
const SAVE: [Reg; 13] = Reg::all([8, 9, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 1]);
const SAVED_BASE: u32 = SAVE.len() as u32 * 4;
const SAVED_LINKS: u32 = SAVED_BASE + 4;
const SAVED_TAGS: u32 = SAVED_LINKS + 4;
const STACK_BYTES: i32 = (SAVED_TAGS as i32 + 4 + 15) & !15;
// AUIPC runs before the prologue saves the caller's registers.
const BASE: Reg = A;
const LEFT: Reg = Reg::new(9);
const NZ: Reg = Reg::new(18);
const CF: Reg = Reg::new(19);
const OF: Reg = Reg::new(20);
const AF: Reg = Reg::new(21);
const SIGN_PARITY: Reg = Reg::new(22);
// Word regions derive SF, ZF and PF from one result. Keep the data
// segment here across near branches instead of reloading it per operand.
const DATA_BASE: Reg = SIGN_PARITY;
const LIMIT: Reg = Reg::new(23);
// Word-only regions keep the end of all translated text here. Other
// regions only need to exclude stores into the current page.
const TEXT: Reg = Reg::new(24);
const PACKED_LIMIT: Reg = Reg::new(25);
const U: Reg = Reg::new(26);
const E: Reg = Reg::new(27);
const A: Reg = Reg::new(5);
const B: Reg = Reg::new(6);
const D: Reg = Reg::new(7);
const T: Reg = Reg::new(30);
const NEXT: Reg = Reg::new(31);
const FLAGS: [Reg; 5] = [NZ, CF, OF, AF, SIGN_PARITY];

pub(super) struct Translation {
    pub image: Image,
    pub entries: Starts,
    pub source: Vec<std::ops::Range<usize>>,
}

struct Edge {
    at: usize,
    target: u32,
    conditional: bool,
}

struct Guard {
    at: usize,
    ip: u32,
}

struct Builder {
    registers: Registers,
    seen: Starts,
    code: Code,
    stop: StopCheck,
    edges: Vec<Edge>,
    page: u32,
    start: u32,
    exit: usize,
    indirect: usize,
    chain: usize,
    guards: Vec<Guard>,
    packed: Vec<address::Unaligned>,
}

impl Emitter for Builder {
    fn code(&mut self) -> &mut Code {
        &mut self.code
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Location {
    Register(usize),
    Memory,
    Packed,
}

#[derive(Clone, Copy)]
enum Flow {
    Next,
    FallThrough,
    Transferred,
}

impl Builder {
    // Chained pages share the bank and the register layout. Keep the
    // exclusive upper bound for the common unaligned operand in a register.
    fn packed_bytes(&self) -> u32 {
        if self.registers == Registers::Words {
            2
        } else {
            4
        }
    }

    fn whole_register(&self, size: Size) -> bool {
        size == Long || (self.registers == Registers::Words && size == Word)
    }

    fn sign_parity(&self) -> Reg {
        if self.registers == Registers::Words {
            NZ
        } else {
            SIGN_PARITY
        }
    }

    fn header(&mut self, pc: &Wide, base: u32, length: u32) -> bool {
        let Some(data_slot) = address::segment_slot(DS) else {
            return false;
        };
        let Some(stack_slot) = address::segment_slot(SS) else {
            return false;
        };
        self.addi(Reg::SP, Reg::SP, -STACK_BYTES);
        self.sw(BASE, Reg::SP, SAVED_BASE);
        // A chain can leave from any page. All prologues and exits
        // therefore share one complete register and stack layout.
        let links = Reg::new(12);
        self.sw(links, Reg::SP, SAVED_LINKS);
        let saved = SAVE.into_iter().enumerate();
        for (i, r) in saved.clone() {
            self.sw(r, Reg::SP, i as u32 * 4);
        }
        if self.registers == Registers::Words {
            self.sw(Reg::new(13), Reg::SP, SAVED_TAGS);
            self.lw(STACK_BASE, FRAME, stack_slot);
            self.lw(TEXT, links, 0);
            self.add(STACK_BASE, RAM, STACK_BASE);
            self.add(TEXT, RAM, TEXT);
        } else {
            self.mov(CHECKED, Reg::new(13));
            self.li(TEXT, base);
        }
        for (i, r) in GPR.into_iter().chain(FLAGS).enumerate() {
            if self.registers == Registers::Words && r == DATA_BASE {
                self.lw(r, FRAME, data_slot);
            } else if self.registers == Registers::Words && i < GPR.len() {
                self.lhu(r, FRAME, frame::offset(i));
            } else {
                self.lw(r, FRAME, frame::offset(i));
            }
        }
        self.li(LIMIT, length);
        if self.registers == Registers::Words {
            self.add(DATA_BASE, RAM, DATA_BASE);
        }
        self.li(IP_BASE, self.page);
        self.lw(LEFT, FRAME, frame::offset(frame::LEFT));
        self.addi(PACKED_LIMIT, LIMIT, 1 - self.packed_bytes() as i32);
        self.mov(NEXT, Z);
        self.lw(T, FRAME, frame::offset(frame::ENTRY));
        if pc.width() == Word {
            self.li(D, u32::from(pc.seg[super::CS]));
            self.sw(D, FRAME, frame::offset(frame::ENTRY));
        }
        let dispatch = self.code.len();
        self.add(T, BASE, T);
        self.lhu(T, T, 8);
        self.add(T, BASE, T);
        self.jump_register(T);
        self.exit = self.code.len();
        for entry in 0..PAGE {
            self.code.set_entry(entry, Some(self.exit));
        }
        for (i, r) in GPR.into_iter().chain(FLAGS).enumerate() {
            if self.registers == Registers::Words && r == DATA_BASE {
                continue;
            }
            if self.registers == Registers::Words && i < GPR.len() {
                self.sh(r, FRAME, frame::offset(i));
            } else {
                self.sw(r, FRAME, frame::offset(i));
            }
        }
        self.sw(NEXT, FRAME, frame::offset(frame::IP));
        self.sw(LEFT, FRAME, frame::offset(frame::LEFT));
        for (i, r) in saved {
            self.lw(r, Reg::SP, i as u32 * 4);
        }
        self.addi(Reg::SP, Reg::SP, STACK_BYTES);
        self.ret();

        // A near return or indirect branch within this page can reuse
        // the immutable entry table. Untranslated offsets point at the
        // exit. An unsigned check rejects offsets below the page too.
        self.indirect = self.code.len();
        self.sub(T, NEXT, IP_BASE);
        self.sltiu(U, T, PAGE as u32);
        let outside = self.code.hole();
        self.slli(T, T, super::ENTRY_BYTES.trailing_zeros());
        self.lw(BASE, Reg::SP, SAVED_BASE);
        self.jump_to(dispatch);
        self.chain = self.code.len();
        self.code.branch_here(outside, Test::Eq, U, Z);
        self.chain_page(dispatch);
        true
    }

    // Only near transfers keep CS. A different stop can require the
    // destination to be recompiled with per-instruction checks.
    fn chain_page(&mut self, dispatch: usize) {
        self.branch_to(Test::Eq, LEFT, Z, self.exit);
        self.srli(T, NEXT, PAGE.trailing_zeros());
        self.andi(T, T, Links::COUNT as u32 - 1);
        self.slli(T, T, Links::STRIDE.trailing_zeros());
        self.lw(A, Reg::SP, SAVED_LINKS);
        self.add(A, A, T);
        const ROW: u32 = (Links::HEADER * Links::STRIDE) as u32;
        self.lw(U, A, ROW);
        self.andi(T, NEXT, -(PAGE as i32));
        self.branch_to(Test::Ne, U, T, self.exit);
        self.lw(T, FRAME, frame::offset(frame::GOAL));
        self.andi(T, T, -(PAGE as i32));
        self.branch_to(Test::Eq, U, T, self.exit);
        self.lw(D, A, ROW + 4);
        if self.registers == Registers::Words {
            // Near transfers keep the real-mode selector saved on entry.
            self.lhu(B, FRAME, frame::offset(frame::ENTRY));
            self.slli(B, B, 4);
        } else {
            self.sub(B, TEXT, IP_BASE);
        }
        self.add(B, B, U);
        self.branch_to(Test::Ne, D, B, self.exit);

        // The chain keeps the original LIMIT and validation window.
        // Even a page built after DOS grew RAM uses that LIMIT for all
        // data accesses. Reject empty rows before checking the tag.
        self.lw(E, A, ROW + 8);
        self.branch_to(Test::Eq, E, Z, self.exit);
        self.andi(T, E, -4);
        self.branch_to(Test::Ltu, LIMIT, T, self.exit);
        self.srli(T, D, PAGE.trailing_zeros());
        if self.registers == Registers::Words {
            self.lw(B, Reg::SP, SAVED_TAGS);
            self.add(T, B, T);
        } else {
            self.add(T, CHECKED, T);
        }
        self.lbu(T, T, 1);
        self.andi(E, E, 3);
        self.branch_to(Test::Ne, T, E, self.exit);

        // Only a published image supplies BASE. The guest selects a
        // bounded slot in its immutable table, including on a miss.
        self.lw(BASE, A, ROW + 12);
        self.mov(IP_BASE, U);
        if self.registers == Registers::Full {
            self.mov(TEXT, D);
        }
        self.sw(BASE, Reg::SP, SAVED_BASE);
        self.andi(T, NEXT, super::MASK);
        self.slli(T, T, super::ENTRY_BYTES.trailing_zeros());
        self.jump_to(dispatch);
    }

    fn leave(&mut self, ip: u32) {
        let delta = ip.wrapping_sub(self.page) as i32;
        if (-2048..2048).contains(&delta) {
            self.addi(NEXT, IP_BASE, delta);
        } else {
            self.li(NEXT, ip);
        }
        self.jump_to(if ip & !super::MASK == self.page {
            self.exit
        } else {
            self.chain
        });
    }

    // All the guards of an instruction precede its first architectural write.
    fn require(&mut self, test: Test, a: Reg, b: Reg) {
        let at = self.code.len();
        self.guards.push(Guard { at, ip: self.start });
        self.branch_to(test.inverse(), a, b, at);
    }

    // Keep resume addresses off the successful path. Guards for the
    // same instruction all return to the same guest IP. Where a driver
    // stop already requires NEXT, every guard can share one jump.
    fn exits(&mut self, fall: bool) -> Result<(), Error> {
        if self.guards.is_empty() {
            return Ok(());
        }
        self.code.reserve(1 + self.pending_words())?;
        let skip = fall.then(|| self.code.hole());
        let mut previous = None;
        let mut to = self.code.len();
        if self.stop == StopCheck::Instruction {
            self.jump_to(self.exit);
        }
        for i in 0..self.guards.len() {
            let Guard { at, ip } = self.guards[i];
            if self.stop == StopCheck::Dispatch && previous != Some(ip) {
                to = self.code.len();
                self.addi(NEXT, IP_BASE, ip - self.page);
                self.jump_to(self.exit);
                previous = Some(ip);
            }
            self.code.set_destination(at, to);
        }
        self.guards.clear();
        self.unaligned_accesses();
        if let Some(skip) = skip {
            self.code.jump_here(skip);
        }
        Ok(())
    }

    fn pending_words(&self) -> usize {
        2 * self.guards.len() + address::MAX_UNALIGNED * self.packed.len()
    }

    fn edge(&mut self, target: u32) {
        self.edges.push(Edge {
            at: self.code.len(),
            target,
            conditional: false,
        });
        self.code.push(femtochess_rv32::Word::UNRESOLVED);
    }

    fn conditional(&mut self, skip_if: Test, r: Reg, target: u32) {
        let skip = self.code.hole();
        self.edges.push(Edge {
            at: self.code.len(),
            target,
            conditional: true,
        });
        self.code.push(femtochess_rv32::Word::UNRESOLVED);
        self.code.branch_here(skip, skip_if, r, Z);
    }

    fn link(&mut self, entries: &Starts) {
        for edge in std::mem::take(&mut self.edges) {
            let at = edge.target.wrapping_sub(self.page) as usize;
            let to = if at < PAGE
                && entries.has(at)
                && let Some(destination) = self.code.entry(at)
            {
                destination
            } else {
                let thunk = self.code.len();
                self.leave(edge.target);
                thunk
            };
            if edge.conditional {
                self.code.set_skipped_jump(edge.at, to);
            } else {
                self.code.set_jump(edge.at, to);
            }
        }
    }

    fn emit(&mut self, pc: &mut Wide, offset: usize) -> Result<Flow, Halt> {
        self.start = self.page + offset as u32;
        pc.ip = self.start;
        let op = pc.prefixes(pc.linear(super::CS, 0))?;
        // The upper halves stay in the frame. The interpreter sees
        // the complete registers when an override needs those bits.
        if self.registers == Registers::Words && (pc.p.data != Word || pc.p.address != Word) {
            return Err(Halt::Refused);
        }
        if self.stop == StopCheck::Instruction {
            self.addi(NEXT, IP_BASE, offset as u32);
            self.lw(T, FRAME, frame::offset(frame::GOAL));
            self.require(Test::Ne, NEXT, T);
        }
        self.require(Test::Ne, LEFT, Z);
        let flow = self.translate(pc, op)?;
        if pc.ip <= self.start || pc.ip - self.start > super::super::MAX_INSTRUCTION as u32 {
            return Err(Halt::Refused);
        }
        if matches!(flow, Flow::Next) {
            self.addi(LEFT, LEFT, -1);
        }
        Ok(flow)
    }
}

pub(super) fn compile(
    pc: &mut Wide,
    base: u32,
    ip: u32,
    seen: &Starts,
    stop: StopCheck,
) -> Result<Option<Translation>, Error> {
    let bank = pc.native_limit();
    if !bank.is_multiple_of(4) || bank > u32::MAX as usize {
        return Ok(None);
    }
    let mut b = Builder {
        registers: pc.jit.registers,
        seen: *seen,
        code: Code::with_capacity(PAGE, 1024)?,
        stop,
        edges: Vec::new(),
        page: ip,
        start: ip,
        exit: 0,
        indirect: 0,
        chain: 0,
        guards: Vec::new(),
        packed: Vec::new(),
    };
    if !b.header(pc, base, bank as u32) {
        return Ok(None);
    }
    let mut entries = Starts::default();
    let mut source: Vec<std::ops::Range<usize>> = Vec::new();
    let mut fall = None;
    for offset in 0..PAGE {
        if !seen.has(offset) {
            continue;
        }
        // A forward branch reaches 1023 words. Reserve space for the
        // next instruction, including both operands of a string copy,
        // and a jump over the exits and unaligned accesses.
        const MAX_WORDS: usize = 128;
        if let Some(first) = b.guards.first()
            && b.code.len() - first.at
                + b.pending_words()
                + MAX_WORDS
                + 2 * address::MAX_UNALIGNED
                + 3
                >= 1024
        {
            b.exits(fall.is_some())?;
        }
        if let Some(target) = fall.take()
            && target != ip + offset as u32
        {
            b.edge(target);
        }
        b.code.reserve(MAX_WORDS + 2)?;
        let start = b.code.len();
        let edges = b.edges.len();
        let guards = b.guards.len();
        let packed = b.packed.len();
        match b.emit(pc, offset) {
            Ok(flow) => {
                b.code.set_entry(offset, Some(start));
                entries.add(offset);
                let end = (pc.ip - ip) as usize;
                if let Some(span) = source.last_mut()
                    && span.end >= offset
                {
                    span.end = span.end.max(end);
                } else {
                    source.push(offset..end);
                }
                if !matches!(flow, Flow::Transferred) {
                    fall = Some(pc.ip);
                }
            }
            Err(Halt::Refused | Halt::Crashed) => {
                // End of this translated path. The original decoder handles
                // the instruction, including any precise fault.
                b.code.truncate(start);
                b.edges.truncate(edges);
                b.guards.truncate(guards);
                b.packed.truncate(packed);
                b.leave(ip + offset as u32);
            }
            Err(Halt::Stopped) => return Ok(None),
        }
        if b.code.len() > 6400 {
            break;
        }
    }
    if let Some(ip) = fall {
        b.edge(ip);
    }
    if source.is_empty() {
        return Ok(None);
    }
    b.exits(false)?;
    b.link(&entries);
    let binary = crate::rv32::compacted(b.code, Header::Pairs(BASE))?;
    let image = Compiled { binary, seed: None }.image(Bounds {
        text: PAGE as u32 * super::ENTRY_BYTES,
        bank,
        rom_bytes: Links::BYTES,
        window_bytes: super::marks(bank),
        cpu: crate::rv32::I386,
    });
    Ok(Some(Translation {
        image,
        entries,
        source,
    }))
}
