//! Translate the program copied into DRAM by the boot ROM. Only enter a
//! verified copy. Writes to its instruction words side-exit and invalidate
//! that snapshot before the interpreter commits the store.
mod counter;

use super::{C, Core, Halt, N, Port, RAM, ROM, SIZE, V, Z};
use crate::rv32::exits::{Guard, SideExits};
use crate::rv32::{Bounds, Emitter, Image, RomCache, jal};

pub(super) const BASE: u32 = RAM + 0x10000;
// Include the complete final search routine, through RETL and its
// delay slot. Validation and write invalidation use this same extent.
pub(super) const TEXT: u32 = 0xd128;
const START: usize = ((BASE - RAM) / 4) as usize;
const WORDS: usize = (TEXT / 4) as usize;
#[derive(Default, Clone)]
pub(super) struct Cache {
    image: RomCache,
    verified: Option<bool>,
}
impl Cache {
    pub(super) fn written(&mut self, offset: usize) {
        if (START..START + WORDS).contains(&offset) {
            self.verified = None;
        }
    }
}

#[cfg(feature = "sparc-jit-check")]
#[derive(Clone, Default)]
pub(super) struct Check {
    shadow: Box<[u32]>,
    replay: bool,
    touched: Vec<usize>,
}
#[cfg(feature = "sparc-jit-check")]
impl Check {
    pub(super) fn write(&mut self, i: usize, v: u32) {
        if self.replay {
            self.touched.push(i);
        } else if !self.shadow.is_empty() {
            self.shadow[i] = v;
        }
    }
}

impl<P: Port> Core<P> {
    pub(super) fn native(&mut self, budget: &mut i32) -> Result<(), Halt> {
        let text = &self.rom[0x28000 / 4..0x28000 / 4 + WORDS];
        if !*self
            .jit
            .verified
            .get_or_insert_with(|| self.ram[START..START + WORDS] == *text)
        {
            return Ok(());
        }
        let Some(link) = self.jit.image.get(|| compile(text)) else {
            return Ok(());
        };
        let c = &mut self.cpu;
        if c.pc & 3 != 0 || c.psr & (N | Z) == N | Z {
            return Ok(());
        }
        let mut f = [0u32; 23];
        f[0] = if c.psr & Z != 0 {
            0
        } else {
            ((c.psr & N) << 8) | 1
        };
        f[1] = (c.psr & V) << 10;
        f[2] = u32::from(c.psr & C != 0);
        f[4] = self.port.input();
        (f[5], f[6]) = self.port.pins();
        f[8] = c.psr & 7;
        f[9] = c.wim;
        f[13] = c.y;
        f[16] = c.pc - BASE;
        f[17] = *budget as u32;
        #[cfg(feature = "sparc-jit-check")]
        let before = (c.clone(), self.port.clone());
        #[cfg(feature = "sparc-jit-check")]
        if self.check.shadow.is_empty() {
            self.check.shadow = self.ram.clone();
        }
        link.enter(
            &mut f,
            bytemuck::cast_slice_mut(&mut self.ram),
            bytemuck::cast_slice(&self.rom),
            Some(bytemuck::cast_slice_mut(&mut c.regs)),
        );
        c.y = f[13];
        c.psr = (c.psr & !7) | f[8];
        if f[5] & 0x80000000 != 0 {
            self.port.finish(f[5], f[4], f[7]);
        }
        c.pc = BASE.wrapping_add(f[16]);
        c.npc = c.pc.wrapping_add(4);
        c.flags(f[0], f[2] != 0, f[1] >> 31 != 0);
        #[cfg(feature = "sparc-jit-check")]
        {
            let native = std::mem::replace(&mut self.cpu, before.0);
            let pins = std::mem::replace(&mut self.port, before.1);
            let start = self.cpu.pc;
            std::mem::swap(&mut self.check.shadow, &mut self.ram);
            self.check.replay = true;
            let mut left = *budget;
            for _ in 0..f[18] {
                assert!(left > 0, "crossed deadline at {start:x}");
                left -= self.step()? as i32;
            }
            self.check.replay = false;
            std::mem::swap(&mut self.check.shadow, &mut self.ram);
            assert_eq!(self.port, pins, "port from {start:x}");
            assert_eq!(self.cpu, native, "from {start:x}, {} steps", f[18]);
            assert_eq!(left, f[17] as i32, "cycles from {start:x}");
            for i in self.check.touched.drain(..) {
                assert_eq!(
                    self.ram[i], self.check.shadow[i],
                    "store {i:x} from {start:x}"
                );
            }
        }
        *budget = f[17] as i32;
        #[cfg(feature = "bench-waits")]
        crate::follow::linked_entry(*budget > 0);
        Ok(())
    }
}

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

fn compile(text: &[u32]) -> Option<Image> {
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
    // Standard memory operations only. The RAM is stored as native u32
    // words. The low address bits select big-endian byte and halfword lanes.
    fn load(&mut self, d: u32, kind: u32, addr: u32, offset: u32) {
        let dst = self.destination(d, R);
        self.i(3 | kind << 12, dst, addr, offset);
        self.write(d, dst);
    }

    fn memory(&mut self, w: u32, op: u32, d: u32) -> Option<u32> {
        // OSA is synchronous: the host pins cannot change during a
        // slice. Preserve every RTS fall and any STB rise until poll.
        if (op == 16 || op == 20) && w & 0x7ffff == 0x80 {
            if op == 16 {
                self.i(0x2003, X, FRAME, 16);
                self.write(d, X);
                return Some(super::OSA_LOAD);
            }
            let value = self.read(d, X);
            self.i(0x2003, Y, FRAME, 20);
            self.i(0x2003, R, FRAME, 28);
            self.i(0x40007033, T, Y, value);
            self.i(0x7013, T, T, 512);
            self.i(0x5013, T, T, 8);
            self.add(R, R, T);
            self.i(0x40007033, T, value, Y);
            self.i(0x7013, T, T, 256);
            self.i(0x5013, T, T, 8);
            self.i(0x6033, R, R, T);
            self.store(R, FRAME, 28, 2);
            self.li(Y, 0x80000000);
            self.i(0x6033, Y, value, Y);
            self.store(Y, FRAME, 20, 2);
            self.i(0x5013, Y, value, 1);
            self.i(0x7013, Y, Y, 256);
            self.i(0x2003, T, FRAME, 24);
            self.skip(0, Y, T, 4);
            self.i(0x2003, R, FRAME, 16);
            self.i(0x7013, R, R, 255);
            self.i(0x6033, R, R, Y);
            self.store(R, FRAME, 16, 2);
            return Some(super::OSA_LOAD + 1);
        }
        if !matches!(op, 0..=7 | 9 | 10) {
            return None;
        }
        let pair = op & 3 == 3;
        if pair && d & 1 != 0 {
            return None;
        }
        let lane = match op & 3 {
            0 | 3 => 0,
            1 => 3,
            _ => 2,
        };
        let store = op & 4 != 0;
        let size = match op & 3 {
            0 | 3 => 2,
            1 => 0,
            _ => 1,
        };
        let kind = match op {
            0 | 3 => 2,
            1 => 4,
            2 => 5,
            9 => 0,
            _ => 1,
        };
        let cost = 2 + u32::from(store) + u32::from(pair);
        let window = match (w >> 14) & 31 {
            3 => small(w).map(|k| (GLOBAL, k)),
            6 if !pair && w & 0x3000 == 0x3000 => Some((DATA, (w & 4095).wrapping_sub(2048))),
            _ => None,
        };
        if let Some((base, k)) = window
            && k & (if pair { 7 } else { 3 - lane }) == 0
        {
            self.guard(1, base, 0);
            let off = k ^ lane;
            if store {
                let value = self.read(d, Y);
                self.store(value, base, off, size);
                if pair {
                    let v = self.read(d + 1, Y);
                    self.store(v, base, off.wrapping_add(4), 2);
                }
            } else {
                self.load(d, kind, base, off);
                if pair {
                    self.load(d + 1, 2, base, off.wrapping_add(4));
                }
            }
            return Some(cost);
        }
        let a = self.read((w >> 14) & 31, X);
        let addr = if w & 0x3fff == 0 || w & 0x3fff == 8192 {
            a
        } else {
            if let Some(k) = small(w) {
                self.imm(X, a, k);
            } else {
                let b = self.operand(w);
                self.add(X, a, b);
            }
            X
        };
        self.aligned_page(Y, addr, 20, if pair { 3 } else { size });
        // An indirect jump needs x31 for its target until its delay
        // slot has executed. Other memory guards use the resident tag.
        let tag = if self.in_jump {
            self.imm(Y, Y, (RAM >> 20).wrapping_neg());
            0
        } else {
            PC
        };
        let mut rom_path = None;
        if op == 3 {
            let ram_path = self.code.len();
            self.emit(0);
            self.aligned_page(Y, addr, 18, 3);
            self.guard(0, Y, 0);
            self.i(0x2003, Y, FRAME, 48);
            self.add(X, addr, Y);
            self.imm(LEFT, LEFT, (-2i32) as u32);
            rom_path = Some(self.code.len());
            self.emit(0);
            self.patch(ram_path, 0, Y, tag);
        } else {
            self.guard(0, Y, tag);
        }
        if store {
            // The copied program fits a single aligned 64 KiB page.
            // Writes to its unused tail also go through the checked bus.
            const {
                assert!(BASE & 0xffff == 0 && TEXT <= 0x10000);
            }
            self.i(0x5013, Y, addr, 16);
            self.imm(Y, Y, (BASE >> 16).wrapping_neg());
            self.guard(1, Y, 0);
        }
        if lane != 0 {
            self.i(0x4013, X, addr, lane);
            self.add(X, X, MEM);
        } else {
            self.add(X, addr, MEM);
        }
        if let Some(at) = rom_path {
            self.code[at] = jal((self.code.len() - at) as i32 * 4);
        }
        if store {
            let value = self.read(d, Y);
            self.store(value, X, 0, size);
            if pair {
                let v = self.read(d + 1, Y);
                self.store(v, X, 4, 2);
            }
            Some(if pair { 4 } else { 3 })
        } else {
            self.load(d, kind, X, 0);
            if pair {
                self.load(d + 1, 2, X, 4);
            }
            Some(if pair { 3 } else { 2 })
        }
    }

    fn simple(&mut self, w: u32) -> Option<u32> {
        let d = w >> 25 & 31;
        let op = w >> 19 & 63;
        match w >> 30 {
            0 if w >> 22 & 7 == 4 => {
                if d != 0 {
                    let dst = self.destination(d, R);
                    self.li(dst, w << 10);
                    self.write(d, dst);
                }
                return Some(1);
            }
            3 => return self.memory(w, op, d),
            2 if op == 60 || op == 61 => {
                let a = self.read(w >> 14 & 31, X);
                let b = self.operand(w);
                self.add(R, a, b);
                self.i(0x2003, X, FRAME, 32);
                self.imm(Y, X, if op == 60 { u32::MAX } else { 1 });
                self.i(0x7013, Y, Y, 7);
                self.i(0x2003, T, FRAME, 36);
                self.i(0x5033, T, T, Y);
                self.i(0x7013, T, T, 1);
                self.guard(0, T, 0);
                self.store(OV, FRAME, 4, 2);
                // JAL writes the actual return PC after RV32C relaxation.
                self.emit(jal((self.rotate as i32 - self.code.len() as i32) * 4) | T << 7);
                self.write(d, R);
                return Some(1);
            }
            2 if matches!(op, 10 | 11 | 26 | 27 | 40 | 44 | 48) => {
                let a = self.read(w >> 14 & 31, X);
                let b = self.operand(w);
                match op {
                    40 => self.i(0x2003, R, FRAME, 52), // RDY
                    48 => {
                        self.i(0x4033, R, a, b);
                        self.store(R, FRAME, 52, 2);
                        return Some(1);
                    }
                    44 => {
                        // SCAN returns 63 if no bit differs.
                        self.i(0x40005013, R, b, 1);
                        self.i(0x4033, R, R, a);
                        self.i(0x1013, R, R, 0x600);
                        self.i(0x3013, T, R, 32);
                        self.skip(1, T, 0, 1);
                        self.li(R, 63);
                    }
                    _ => {
                        // MUL[SU] writes the high half to Y. Account for
                        // the multiplier width before overwriting either input.
                        self.i(0x5013, T, b, 8);
                        self.i(0x3033, T, 0, T);
                        self.sub(LEFT, LEFT, T);
                        self.i(0x5013, T, b, 16);
                        self.i(0x3033, T, 0, T);
                        self.sub(LEFT, LEFT, T);
                        self.sub(LEFT, LEFT, T);
                        self.i(if op & 1 != 0 { 0x02001033 } else { 0x02003033 }, T, a, b);
                        self.store(T, FRAME, 52, 2);
                        self.i(0x02000033, R, a, b);
                        if op & 16 != 0 {
                            self.mov(NZ, R);
                            self.mov(OV, 0);
                            self.mov(CY, 0);
                        }
                        self.write(d, R);
                        return Some(2);
                    }
                }
                self.write(d, R);
                return Some(1);
            }
            2 if matches!(op,0..=8|12|16..=23|37..=39) => (),
            _ => return None,
        }
        let a = self.read(w >> 14 & 31, X);
        if matches!(op, 37..=39) && w & 8192 != 0 {
            let code = match op {
                37 => 0x1013,
                38 => 0x5013,
                _ => 0x40005013,
            };
            let dst = self.destination(d, R);
            self.i(code, dst, a, w & 31);
            self.write(d, dst);
            return Some(1);
        }
        if op == 4
            && let Some(k) = small(w)
            && k != (-2048i32) as u32
        {
            let dst = self.destination(d, R);
            self.imm(dst, a, k.wrapping_neg());
            self.write(d, dst);
            return Some(1);
        }
        if matches!(op, 2 | 18) && a == 0 && w & 8192 == 0 {
            let value = self.read(w & 31, Y);
            if op == 18 {
                self.mov(NZ, value);
                self.mov(CY, 0);
                self.mov(OV, 0);
            }
            self.write(d, value);
            return Some(1);
        }
        // SUBcc immediate. Only the sign bit of OV is live. For a
        // positive subtrahend overflow means negative input and positive
        // result, and vice versa for a negative subtrahend.
        if op == 20
            && let Some(k) = small(w)
            && k != (-2048i32) as u32
        {
            self.imm(NZ, a, k.wrapping_neg());
            self.i(0x3013, CY, a, k);
            if k as i32 >= 0 {
                self.i(0x40007033, OV, a, NZ);
            } else {
                self.i(0x40007033, OV, NZ, a);
            }
            self.write(d, NZ);
            return Some(1);
        }
        if op == 18 && w & 0x3fff == 0 {
            self.mov(NZ, a);
            self.mov(CY, 0);
            self.mov(OV, 0);
            self.write(d, a);
            return Some(1);
        }
        if let Some(k) = small(w)
            && matches!(op,0..=3|17..=19)
        {
            let r = self.destination(d, if op & 16 != 0 { NZ } else { R });
            let code = match op & 3 {
                0 => 0x13,
                1 => 0x7013,
                2 => 0x6013,
                _ => 0x4013,
            };
            self.i(code, r, a, k);
            if op & 16 != 0 {
                self.mov(NZ, r);
                self.mov(OV, 0);
                self.mov(CY, 0);
            }
            self.write(d, r);
            return Some(1);
        }
        let b = self.operand(w);
        // ADDcc/SUBcc still need both inputs for overflow and carry,
        // even when one of them aliases the output. NZ is independent.
        let dst = if matches!(op, 16 | 20) {
            NZ
        } else {
            self.destination(d, if op & 16 != 0 { NZ } else { R })
        };
        match op & 15 {
            0 | 8 => {
                self.add(dst, a, b);
                if op == 8 {
                    self.add(dst, dst, CY)
                }
            }
            1 => self.i(0x7033, dst, a, b),
            2 => self.i(0x6033, dst, a, b),
            3 => self.i(0x4033, dst, a, b),
            4 | 12 => {
                self.sub(dst, a, b);
                if op == 12 {
                    self.sub(dst, dst, CY)
                }
            }
            5 if op == 37 => self.i(0x1033, dst, a, b),
            6 if op == 38 => self.i(0x5033, dst, a, b),
            7 if op == 39 => self.i(0x40005033, dst, a, b),
            5 => self.i(0x40007033, dst, a, b),
            6 => self.i(0x40006033, dst, a, b),
            _ => self.i(0x40004033, dst, a, b),
        }
        if op & 16 != 0 {
            self.mov(NZ, dst);
            if op == 16 || op == 20 {
                self.i(0x4033, T, a, b);
                self.i(0x4033, OV, a, dst);
                if op == 16 {
                    self.i(0x40007033, OV, OV, T);
                    self.i(0x3033, CY, dst, a);
                } else {
                    self.i(0x7033, OV, OV, T);
                    self.i(0x3033, CY, a, b);
                }
            } else {
                self.mov(CY, 0);
                self.mov(OV, 0);
            }
        }
        self.write(d, dst);
        Some(1)
    }

    // RV32 condition for the untaken path. The original flags remain
    // live for the delay slot and subsequent branches.
    fn untaken(&mut self, cond: u32) -> (u32, u32, u32) {
        let (cc, r) = match cond & 7 {
            0 => (0, 0),
            1 => (1, NZ),
            2 | 3 => {
                self.i(0x4033, X, NZ, OV);
                if cond & 7 == 2 {
                    self.i(0x3013, Y, NZ, 1);
                    self.sub(Y, 0, Y);
                    self.i(0x6033, X, X, Y);
                }
                (5, X)
            }
            4 => {
                self.i(0x3013, X, NZ, 1);
                self.i(0x6033, X, X, CY);
                (0, X)
            }
            5 => (0, CY),
            6 => (5, NZ),
            _ => (5, OV),
        };
        (cc ^ ((cond >> 3) & 1), r, 0)
    }

    // A poll is one or two loads of ordinary RAM, each followed by a
    // comparison and a branch. The second load may be in the first
    // branch's delay slot. The sole destination is overwritten on every
    // iteration and cannot alias the base. IRQ and host activity cannot
    // change during this slice. Execute the first iteration, then charge
    // whole identical iterations. Leave partial iterations to step().
    fn poll(&mut self, code: &[u32]) -> bool {
        if code.len() < 8 {
            return false;
        }
        let reg = code[0] >> 25 & 31;
        if reg == 3 || reg == 0 {
            return false;
        }
        let test = |load: u32, cmp: u32, branch: u32| {
            let op = load >> 19 & 63;
            load >> 30 == 3
                && matches!(op, 0..=2)
                && load >> 14 & 31 == 3
                && load >> 25 & 31 == reg
                && small(load).is_some_and(|k| {
                    k & (match op {
                        0 => 3,
                        1 => 0,
                        _ => 1,
                    }) == 0
                })
                && cmp >> 25 == 64
                && matches!(cmp >> 19 & 63, 17 | 20)
                && cmp >> 14 & 31 == reg
                && cmp & 8192 != 0
                && branch >> 30 == 0
                && branch >> 22 & 7 == 2
                && matches!(branch >> 25 & 15, 1 | 9)
        };
        if !test(code[0], code[1], code[2]) {
            return false;
        }
        let dual = code[3] != 0x01000000;
        let i = if dual { 3 } else { 0 };
        let branch = code[i + 2];
        if code[i + 3] != 0x01000000 || branch & 0x3fffff != 0x400000 - (i as u32 + 2) {
            return false;
        }
        let alt = self
            .pc
            .wrapping_add(8)
            .wrapping_add(((code[2] << 10) as i32 >> 8) as u32);
        if dual && (!test(code[3], code[4], branch) || code[2] & (1 << 29) != 0 || alt >= TEXT) {
            return false;
        }
        let cycles = if dual { 9 } else { 5 };
        self.li(T, cycles);
        self.guard(5, LEFT, T);
        self.guard(1, GLOBAL, 0);
        self.simple(code[0]);
        self.simple(code[1]);
        if dual {
            self.simple(code[3]);
            let (cc, r, z) = self.untaken(code[2] >> 25);
            let at = self.code.len();
            self.emit(0);
            self.charge(6, 4);
            self.link(alt);
            self.patch(at, cc, r, z);
            self.simple(code[4]);
        }
        let (cc, r, z) = self.untaken(branch >> 25);
        let at = self.code.len();
        self.emit(0);
        self.li(X, cycles);
        #[cfg(feature = "sparc-jit-check")]
        {
            self.i(0x02005033, Y, LEFT, X); // DIVU
            self.li(T, i as u32 + 4);
            self.i(0x02000033, Y, Y, T);
            self.add(COUNT, COUNT, Y);
        }
        self.i(0x02007033, LEFT, LEFT, X); // REMU
        self.link(self.pc);
        self.patch(at, cc, r, z);
        self.charge(cycles, i as u32 + 4 - ((branch >> 29) & 1));
        self.link(self.pc + 4 * (i as u32 + 4));
        true
    }

    fn fixed_branch(&mut self, w: u32, dest: u32, after: u32, slot: u32) {
        let annul = w & (1 << 29) != 0;
        if !annul && slot != 0x01000000 {
            debug_assert!(movable_slot(slot));
            let cost = self.simple(slot);
            debug_assert_eq!(cost, Some(1));
        }
        let (cc, a, b) = self.untaken(w >> 25 & 15);
        let untaken = self.code.len();
        self.emit(0);
        // Only a taken branch executes an annulled delay slot. Its
        // operands may overwrite the flags consulted by the branch.
        if annul && slot != 0x01000000 {
            let cost = self.simple(slot);
            debug_assert_eq!(cost, Some(1));
        }
        self.link(dest);
        self.patch(untaken, cc, a, b);
        #[cfg(feature = "sparc-jit-check")]
        if w & (1 << 29) != 0 {
            self.imm(COUNT, COUNT, u32::MAX);
        }
        self.link(after);
    }

    fn translate(&mut self, w: u32, delay: Option<u32>) -> bool {
        let branch = w >> 30 == 0 && w >> 22 & 7 == 2;
        let call = w >> 30 == 1;
        let jump = w >> 30 == 2 && (w >> 19) & 63 == 56 && w >> 25 & 31 == 0;
        if !branch && !call && !jump {
            let Some(cost) = self.simple(w) else {
                return false;
            };
            self.charge(cost, 1);
            return true;
        }
        let cond = if branch { w >> 25 & 15 } else { 8 };
        let annul = branch && w & (1 << 29) != 0;
        let off = if branch {
            ((w << 10) as i32 >> 8) as u32
        } else {
            w << 2
        };
        let dest = self.pc.wrapping_add(off);
        if (!jump && dest >= TEXT) || self.pc + 8 >= TEXT {
            return false;
        }
        // An empty delay slot costs one cycle even when annulled.
        if branch && delay == Some(0x01000000) && cond != 8 {
            self.li(T, 1);
            self.guard(4, T, LEFT);
            self.charge(2, 2);
            self.fixed_branch(w, dest, self.pc + 8, 0x01000000);
            return true;
        }
        let (cc, a, b) = self.untaken(cond);
        let at = self.code.len();
        if cond != 8 {
            self.emit(0)
        }
        if jump {
            let a = self.read(w >> 14 & 31, X);
            let b = self.operand(w);
            self.add(PC, a, b);
            self.li(T, BASE);
            self.sub(PC, PC, T);
            self.i(0x7013, Y, PC, 3);
            self.guard(0, Y, 0);
        }
        if annul && cond == 8 {
            self.charge(2, 1);
        } else {
            // A linked transfer includes its delay instruction. When a
            // deadline falls between them the interpreter owns both PCs.
            let Some(slot) = delay else { return false };

            let cost = if jump { 2 } else { 1 };
            self.li(T, cost);
            self.guard(4, T, LEFT);
            if call {
                self.store(self.resident(15), FRAME, 44, 2);
                self.li(self.resident(15), BASE + self.pc);
            }
            self.in_call = call;
            self.in_jump = jump;
            let extra = self.simple(slot);
            self.in_jump = false;
            self.in_call = false;
            let Some(extra) = extra else { return false };
            self.charge(cost + extra, 2);
        }
        if jump {
            self.goto(self.dispatch)
        } else {
            self.link(dest)
        }
        if cond != 8 {
            self.patch(at, cc, a, b);
            if annul {
                self.charge(2, 1);
                self.link(self.pc + 8)
            } else {
                self.charge(1, 1)
            }
        }
        true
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
    fn only_writes_inside_the_copied_program_require_reverification() {
        let mut cache = Cache {
            verified: Some(true),
            ..Cache::default()
        };
        cache.written(START - 1);
        cache.written(START + WORDS);
        assert_eq!(cache.verified, Some(true));
        let snapshot = cache.clone();
        cache.written(START);
        assert_eq!(cache.verified, None);
        cache.verified = Some(false);
        cache.written(START + WORDS - 1);
        assert_eq!(cache.verified, None);
        assert_eq!(snapshot.verified, Some(true));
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

/// Check aliased and spilled operands and all three multiplier timings.
/// Check fused branches, annulled slots and record window boundaries.
#[cfg(feature = "sparc-jit-check")]
pub fn check_arithmetic() -> usize {
    #[derive(Debug, Clone, PartialEq, Eq)]
    struct Pins;
    impl Port for Pins {
        fn input(&self) -> u32 {
            0
        }
        fn output(&mut self, _: u32) {}
        fn pins(&self) -> (u32, u32) {
            (0, 0)
        }
        fn finish(&mut self, _: u32, _: u32, _: u32) {
            unreachable!()
        }
    }
    let mut core = Core::new(&vec![0; ROM], Pins);
    let mut words = Vec::new();
    for op in [10, 11, 26, 27, 40, 44, 48] {
        for d in [0, 3, 7, 8, 21, 22] {
            for (a, b) in [(7, 8), (21, 22), (8, 8), (0, 21), (21, 0x3fff)] {
                words.push(0x80000000 | d << 25 | op << 19 | a << 14 | b);
            }
        }
    }
    let singles = words.len();
    for k in [-2048i32, -2047, -1, 0, 1, 2047, 2048] {
        for cond in [1, 3, 5, 7, 9, 11, 13, 15] {
            for (annul, slot) in [
                (0, 0x01000000),
                (1, 0x01000000),
                (1, 0x90a2_2001),
                (0, 0x9002_2001),
            ] {
                // SUBcc %o0, k, %o0. The branch skips a cold exit.
                words.extend([
                    0x90a2_2000 | (k as u32 & 0x1fff),
                    annul << 29 | cond << 25 | 0x0080_0003,
                    slot,
                    0,
                    0,
                ]);
            }
        }
    }
    let records = words.len();
    // Update %g6 inside the chain, then touch both ends of the window.
    for op in [0, 1, 2, 4, 5, 6, 9, 10] {
        let size = match op & 3 {
            0 => 4,
            1 => 1,
            _ => 2,
        };
        for displacement in [-4096i32, -size] {
            words.extend([
                0x8c01_a004, // add %g6, 4, %g6
                0xc000_2000 | 8 << 25 | op << 19 | 6 << 14 | (displacement as u32 & 8191),
                0,
            ]);
        }
    }
    let jump = words.len();
    // The target stays live across the first LDUB. The second LDUB
    // executes at the indirect destination with the RAM tag restored.
    words.extend([0x81c2_0000, 0xd208_6000, 0, 0xd408_6001, 0]);
    let offset = 0x28000 / 4;
    std::sync::Arc::make_mut(&mut core.rom)[offset..offset + words.len()].copy_from_slice(&words);
    core.ram[START..START + words.len()].copy_from_slice(&words);
    let mut checked = 0;
    for (i, word) in words[..singles].iter().enumerate() {
        for value in [0u32, 1, 255, 256, 65535, 65536, 0x80000000, u32::MAX] {
            let c = &mut core.cpu;
            c.pc = BASE + i as u32 * 4;
            c.npc = c.pc + 4;
            c.psr = 0x02b000c0;
            c.y = !value;
            c.regs[7] = 0x80000001;
            c.regs[8] = value;
            c.regs[21] = value.rotate_left(13);
            c.regs[22] = value;
            let mut left = 1;
            core.native(&mut left).expect("SPARC arithmetic block");
            assert!(left <= 0, "unsupported {word:08x}");
            checked += 1;
        }
    }
    for i in (singles..records).step_by(5) {
        for value in [0, 1, 0x7fff_ffff, 0x8000_0000, u32::MAX] {
            // One clock retires the producer. With one more clock the
            // interpreter may need to take over at the branch, since
            // its delay slot would cross the deadline.
            for (start, budget, expected) in [(i, 1, 0), (i, 2, 1), (i, 3, 0), (i + 1, 2, 0)] {
                let c = &mut core.cpu;
                c.pc = BASE + start as u32 * 4;
                c.npc = c.pc + 4;
                c.psr = 0x02b000c0;
                c.regs[8] = value;
                let mut left = budget;
                core.native(&mut left).expect("SPARC branch block");
                if budget == 2 && start == i && left == 0 {
                    // Untaken, non-annulled Bicc can retire by itself.
                    assert_eq!(core.cpu.pc, BASE + (i as u32 + 2) * 4);
                } else if budget == 2 && start == i && left < 0 {
                    // An untaken annulled branch consumes two clocks in
                    // one step, without executing the delay instruction.
                    assert_eq!(left, -1);
                } else {
                    assert_eq!(left, expected);
                }
                checked += 1;
            }
        }
    }
    for i in (records..jump).step_by(3) {
        for (g, valid) in [
            (RAM + 4092, false),
            (RAM + 4096, true),
            (RAM + 4097, false),
            (BASE, true),
            (BASE + 4, false),
            (BASE + TEXT + 4092, false),
            (BASE + TEXT + 4096, true),
            (RAM + SIZE as u32, true),
            (RAM + SIZE as u32 + 4, false),
            (0, false),
        ] {
            let c = &mut core.cpu;
            c.pc = BASE + i as u32 * 4;
            c.npc = c.pc + 4;
            c.regs[6] = g.wrapping_sub(4);
            c.regs[8] = 0x1234_5678;
            let mut left = 2;
            core.native(&mut left).expect("data window");
            assert_eq!(left <= 0, valid, "window ending at {g:x}");
            checked += 1;
        }
    }
    for (addr, budget, expected) in [(RAM, 2, 2), (RAM, 3, -1), (RAM, 6, 0), (RAM - 1, 6, 6)] {
        let c = &mut core.cpu;
        c.pc = BASE + jump as u32 * 4;
        c.npc = c.pc + 4;
        c.regs[8] = c.pc + 12;
        c.regs[1] = addr;
        let mut left = budget;
        core.native(&mut left).expect("indirect memory slot");
        assert_eq!(left, expected);
        checked += 1;
    }
    checked
}
