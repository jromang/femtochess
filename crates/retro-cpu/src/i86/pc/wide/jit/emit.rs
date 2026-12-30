//! One RV32 region per page. Only observed x86 instruction boundaries
//! are eligible entry points. No indirect jump ever uses a guest address.
use super::super::{AX, Byte, CX, DS, Halt, Long, SP, SS, Size, Wide, Word};
use super::{Links, PAGE, Starts, StopCheck, frame};
use crate::rv32::{Bounds, Compiled, Image};
use femtochess_rv32::{Code, Emitter, Error, Header, Reg, Test};

mod address;
mod bits;
mod ops;
mod segments;

const Z: Reg = Reg::ZERO;
const FRAME: Reg = Reg::new(10);
const CHECKED: Reg = Reg::new(8);
const RAM: Reg = Reg::new(11);
const GPR: [Reg; 8] = Reg::all([12, 13, 14, 15, 16, 17, 28, 29]);
// A region makes no native calls. Save the return address on entry
// and use its register as the base of guest instruction offsets.
const IP_BASE: Reg = Reg::RA;
const SAVE: [Reg; 13] = Reg::all([8, 9, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 1]);
const SAVED_BASE: u32 = SAVE.len() as u32 * 4;
const SAVED_LINKS: u32 = SAVED_BASE + 4;
const STACK_BYTES: i32 = (SAVED_LINKS as i32 + 4 + 15) & !15;
// AUIPC runs before the prologue saves the caller's registers.
const BASE: Reg = A;
const LEFT: Reg = Reg::new(9);
const NZ: Reg = Reg::new(18);
const CF: Reg = Reg::new(19);
const OF: Reg = Reg::new(20);
const AF: Reg = Reg::new(21);
const SIGN_PARITY: Reg = Reg::new(22);
const LIMIT: Reg = Reg::new(23);
const TEXT: Reg = Reg::new(24);
const GOAL: Reg = Reg::new(25);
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

struct Builder {
    code: Code,
    stop: StopCheck,
    edges: Vec<Edge>,
    page: u32,
    start: u32,
    exit: usize,
    indirect: usize,
    chain: usize,
    nearby_exit: usize,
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
    fn header(&mut self, pc: &Wide, base: u32, length: u32) {
        self.addi(Reg::SP, Reg::SP, -STACK_BYTES);
        self.sw(BASE, Reg::SP, SAVED_BASE);
        // A chain can leave from any page. All prologues and exits
        // therefore share one complete register and stack layout.
        self.sw(Reg::new(12), Reg::SP, SAVED_LINKS);
        let saved = SAVE.into_iter().enumerate();
        for (i, r) in saved.clone() {
            self.sw(r, Reg::SP, i as u32 * 4);
        }
        self.mov(CHECKED, Reg::new(13));
        for (i, r) in GPR.into_iter().chain(FLAGS).enumerate() {
            self.lw(r, FRAME, frame::offset(i));
        }
        self.li(LIMIT, length);
        self.li(TEXT, base);
        self.li(IP_BASE, self.page);
        self.lw(LEFT, FRAME, frame::offset(frame::LEFT));
        self.lw(GOAL, FRAME, frame::offset(frame::GOAL));
        self.mov(NEXT, Z);
        self.lw(T, FRAME, frame::offset(frame::ENTRY));
        if pc.width() == Word {
            self.li(D, u32::from(pc.seg[super::CS]));
            self.sw(D, FRAME, frame::offset(frame::ENTRY));
        }
        let dispatch = self.code.len();
        self.add(T, BASE, T);
        self.lw(T, T, 8);
        self.add(T, BASE, T);
        self.jump_register(T);
        self.exit = self.code.len();
        self.nearby_exit = self.exit;
        for entry in 0..PAGE {
            self.code.set_entry(entry, Some(self.exit));
        }
        for (i, r) in GPR.into_iter().chain(FLAGS).enumerate() {
            self.sw(r, FRAME, frame::offset(i));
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
        self.slli(T, T, 2);
        self.lw(BASE, Reg::SP, SAVED_BASE);
        self.jump_to(dispatch);
        self.chain = self.code.len();
        self.code.branch_here(outside, Test::Eq, U, Z);
        self.chain_page(dispatch);
    }

    // Only near transfers keep CS. A different stop can require the
    // destination to be recompiled with per-instruction checks.
    fn chain_page(&mut self, dispatch: usize) {
        self.require(Test::Ne, LEFT, Z);
        self.srli(T, NEXT, PAGE.trailing_zeros());
        self.andi(T, T, Links::COUNT as u32 - 1);
        self.slli(T, T, Links::STRIDE.trailing_zeros());
        self.lw(A, Reg::SP, SAVED_LINKS);
        self.add(A, A, T);
        self.lw(U, A, 0);
        self.andi(T, NEXT, -(PAGE as i32));
        self.require(Test::Eq, U, T);
        self.andi(T, GOAL, -(PAGE as i32));
        self.require(Test::Ne, U, T);
        self.lw(D, A, 4);
        self.sub(B, TEXT, IP_BASE);
        self.add(B, B, U);
        self.require(Test::Eq, D, B);

        // A matching nonzero RAM extent also proves the destination
        // bucket lies in this call's validation window. Stores clear
        // the mark before modified text can be executed.
        self.lw(E, A, 8);
        self.andi(T, E, -4);
        self.require(Test::Eq, T, LIMIT);
        self.srli(T, D, PAGE.trailing_zeros());
        self.add(T, CHECKED, T);
        self.lbu(T, T, 1);
        self.andi(E, E, 3);
        self.require(Test::Eq, T, E);

        // Only a published image supplies BASE. The guest selects a
        // bounded slot in its immutable table, including on a miss.
        self.lw(BASE, A, 12);
        self.mov(IP_BASE, U);
        self.mov(TEXT, D);
        self.sw(BASE, Reg::SP, SAVED_BASE);
        self.andi(T, NEXT, super::MASK);
        self.slli(T, T, 2);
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
        self.branch_to(test.inverse(), a, b, self.nearby_exit);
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
        self.addi(NEXT, IP_BASE, offset as u32);
        if self.stop == StopCheck::Instruction {
            self.require(Test::Ne, NEXT, GOAL);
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
    let bank = pc.ram().len();
    if !bank.is_multiple_of(4) || bank > u32::MAX as usize {
        return Ok(None);
    }
    let mut b = Builder {
        code: Code::with_capacity(PAGE, 1024)?,
        stop,
        edges: Vec::new(),
        page: ip,
        start: ip,
        exit: 0,
        indirect: 0,
        chain: 0,
        nearby_exit: 0,
    };
    b.header(pc, base, bank as u32);
    let mut entries = Starts::default();
    let mut source: Vec<std::ops::Range<usize>> = Vec::new();
    let mut fall = None;
    for offset in 0..PAGE {
        if !seen.has(offset) {
            continue;
        }
        if let Some(target) = fall.take()
            && target != ip + offset as u32
        {
            b.edge(target);
        }
        // A conditional branch reaches 1024 words backwards. Keep the
        // common path straight through guards even in a large translation.
        const MAX_WORDS: usize = 128;
        b.code.reserve(MAX_WORDS + 2)?;
        if b.code.len() - b.nearby_exit > 1024 - MAX_WORDS {
            let skip = b.code.hole();
            b.nearby_exit = b.code.len();
            b.jump_to(b.exit);
            b.code.jump_here(skip);
        }
        let start = b.code.len();
        let edges = b.edges.len();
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
    b.link(&entries);
    let binary = crate::rv32::compacted(b.code, Header::Address(BASE))?;
    let image = Compiled { binary, seed: None }.image(Bounds {
        text: (PAGE * 4) as u32,
        bank,
        rom_bytes: Links::BYTES,
        window_bytes: super::marks(bank),
        cpu: "386",
    });
    Ok(Some(Translation {
        image,
        entries,
        source,
    }))
}
