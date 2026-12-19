//! RV32IM + Zba/Zbb/Zbs. Keep all sixteen 68k registers live across
//! branches. N is the sign of a value, Z its equality to zero. A bit
//! operation can replace Z alone. X and CV are normalized to 0/1 and 0..3.

// All JAL displacements must fit signed 21 bits, including backward exits.
const MAX_WORDS: usize = 255 * 1024;
const P: u32 = 1;
const SP: u32 = 2;
const BASE: u32 = 5;
const EA: u32 = 6;
const V: u32 = 7;
const T: u32 = 8;
const STEPS: u32 = 9;
const N: u32 = 10;
const RAM: u32 = 11;
const LEFT: u32 = 12;
const X: u32 = 13;
const CV: u32 = 14;
const Z: u32 = 15;
const D: u32 = 16;
const A: u32 = 24;
const SAVED: [u32; 13] = [1, 8, 9, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27];
const FIELDS: [u32; 7] = [P, LEFT, STEPS, X, CV, N, Z];

use crate::rv32::{Emitter, jal};

struct Builder<'a> {
    text: &'a [u8],
    base: u32,
    ram_base: u32,
    rom: bool,
    anchor: Option<u32>,
    frame_checked: bool,
    displacement: u32,
    aligned: bool,
    code: Vec<u32>,
    links: Vec<(usize, u32)>,
    guards: Vec<(usize, u32, u32, u32)>,
    pending: u32,
    prior: u32,
    straight: bool,
    pc: u32,
    next: u32,
    cost: u32,
    exit: usize,
    dispatch: usize,
}

impl Emitter for Builder<'_> {
    fn emit(&mut self, w: u32) {
        self.code.push(w)
    }
}
impl Builder<'_> {
    fn jump(&mut self, to: usize) {
        self.emit(jal((to as i32 - self.code.len() as i32) * 4))
    }
    fn link(&mut self, pc: u32) {
        self.links.push((self.code.len(), pc));
        self.emit(0)
    }
    fn bail(&mut self, pc: u32) {
        self.li(P, pc);
        self.jump(self.exit);
    }
    // Keep the common case straight-line. Failed checks on the same
    // instruction share a cold exit, before any guest state has changed.
    fn require(&mut self, cc: u32, a: u32, b: u32) {
        self.guards
            .push((self.code.len(), self.pc, self.pending, self.prior));
        self.emit(0x63 | (cc ^ 1) << 12 | a << 15 | b << 20);
    }

    // Branches reach 4 KiB. Flush a group while there is still room
    // for the exits themselves. Never publish an out-of-range fixup.
    fn exits(&mut self, force: bool) -> Option<()> {
        let Some(&(first, ..)) = self.guards.first() else {
            return Some(());
        };
        if !force && self.code.len() - first + self.guards.len() * 5 < 630 {
            return Some(());
        }
        let skip = self.code.len();
        self.emit(0);
        let mut last = None;
        let mut dest = 0;
        for i in 0..self.guards.len() {
            let (site, pc, pending, prior) = self.guards[i];
            if last != Some((pc, pending, prior)) {
                last = Some((pc, pending, prior));
                dest = self.code.len();
                if prior != 0 {
                    self.imm(LEFT, LEFT, 0u32.wrapping_sub(pending));
                    self.imm(STEPS, STEPS, prior);
                }
                self.bail(pc);
            }
            let delta = (dest - site) as u32 * 4;
            if delta >= 4096 {
                return None;
            }
            self.code[site] |= (delta & 0x800) >> 4 | (delta & 0x7e0) << 20 | (delta & 30) << 7;
        }
        self.code[skip] = jal((self.code.len() - skip) as i32 * 4);
        self.guards.clear();
        Some(())
    }
    fn translate(&mut self, pc: u32, targets: &[bool]) -> Option<u32> {
        // Leave space for the pending exits and one unrolled instruction.
        // A bank full of repeated copies must not grow the buffer again.
        if self.code.len() + 1024 > MAX_WORDS {
            return None;
        }
        self.exits(false)?;
        let start = self.code.len();
        let guards = self.guards.len();
        self.code[1 + pc as usize / 2] = ((start - 1) * 4) as u32;
        self.pc = pc;
        self.next = pc;
        self.cost = 0;
        self.frame_checked = false;
        self.pending = 0;
        self.prior = 0;
        self.straight = false;
        if targets.is_empty() {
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
        while self.straight && self.prior < 6 && targets.get(self.next as usize / 2) == Some(&false)
        {
            let at = self.next as usize;
            let op = u16::from_be_bytes([self.text[at], self.text[at + 1]]);
            if op & 0xfff8 == 0x51c8 || op & 0xf1f8 == 0x20d8 {
                break;
            }
            let last = self.code.len() - 2;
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
            // The final instruction may be the one crossing the deadline.
            self.code[start] = 0x13 | T << 7 | self.pending << 20;
        }
        if self.prior != 0 {
            self.prune(start + 2, guards + 1);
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
            .filter(|g| g.0 >= first)
            .peekable();
        for src in first..self.code.len() {
            let w = self.code[src];
            if src < end && w == u32::MAX {
                continue;
            }
            if sites.peek().is_some_and(|g| g.0 == src) {
                sites.next().expect("pending guard").0 = dst;
            }
            self.code[dst] = w;
            dst += 1;
        }
        let removed = self.code.len() - dst;
        for (site, _) in self
            .links
            .iter_mut()
            .rev()
            .take_while(|(site, _)| *site >= first)
        {
            *site -= removed;
        }
        self.code.truncate(dst);
    }
    fn entry(&mut self) {
        // The first jump skips the table. Offsets are relative to the table
        // itself. Only checked even offsets can reach the indirect jump.
        let table = self.text.len() / 2;
        self.emit(jal(((table + 1) * 4) as i32));
        self.code.resize(table + 1, 0);
        self.emit((0u32.wrapping_sub(self.text.len() as u32 * 2)) | EA << 7 | 0x17);
        self.imm(SP, SP, (-64i32) as u32);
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
        self.li(BASE, self.base);
        for i in 0..16 {
            self.i(0x2003, D + i, 10, 4 * i)
        }
        self.mov(T, 10);
        for (i, r) in FIELDS.into_iter().enumerate() {
            self.i(0x2003, r, T, 64 + 4 * i as u32)
        }
        // A5 is often a stable pointer into the data segment. Check the
        // assumption once on entry, before jumping to any guest label.
        if let Some(anchor) = self.anchor {
            // Bias RAM by half an immediate range. A whole 4 KiB
            // page now fits in the signed load/store displacement.
            self.li(T, 2048);
            self.add(RAM, RAM, T);
            self.li(T, anchor);
            self.skip(0, T, A + 5, 1);
            self.emit(0);
        }
        self.dispatch = self.code.len();
        self.i(0x2003, EA, SP, 56);
        self.i(0x20002033, T, P, EA); // sh1add
        self.i(0x2003, T, T, 0);
        self.add(T, EA, T);
        self.i(0x67, 0, T, 0);
        self.exit = self.code.len();
        if self.anchor.is_some() {
            self.code[self.dispatch - 1] = jal((self.exit - self.dispatch + 1) as i32 * 4);
        }
        self.i(0x2003, T, SP, 52);
        for i in 0..16 {
            self.store(D + i, T, 4 * i, 2)
        }
        for (i, r) in FIELDS.into_iter().enumerate() {
            self.store(r, T, 64 + 4 * i as u32, 2)
        }
        for (i, r) in SAVED.into_iter().enumerate() {
            self.i(0x2003, r, SP, 4 * i as u32)
        }
        self.imm(SP, SP, 64);
        self.emit(0x8067);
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
        self.sx(N, s, size);
        self.mov(Z, N);
        self.mov(CV, 0);
    }
    fn merge(&mut self, d: u32, s: u32, size: u32) {
        if size == 2 {
            self.mov(d, s);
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

    // EA is a guest address. Delay postincrement and predecrement until
    // after the last check, including the A7 byte increment exception.
    fn addr(&mut self, ea: u32, size: u32) -> Option<()> {
        let reg = A + (ea & 7);
        match ea & 63 {
            16..=31 => self.mov(EA, reg),
            32..=39 => self.imm(EA, reg, 0u32.wrapping_sub(delta(reg, size))),
            40..=47 => {
                let off = self.fetch()? as i16 as i32 as u32;
                self.offset(EA, reg, off)
            }
            48..=55 | 59 => {
                let pc = self.base + self.next;
                let ext = self.fetch()?;
                if ext & 0x100 != 0 {
                    return None;
                }
                let ix = D + (ext >> 12);
                if ext & 0x800 == 0 {
                    self.sx(T, ix, 1)
                } else {
                    self.mov(T, ix)
                }
                let shift = (ext >> 9) & 3;
                if shift != 0 {
                    self.i(0x1013, T, T, shift)
                }
                if ea & 63 == 59 {
                    self.li(EA, pc);
                    self.add(EA, EA, T)
                } else {
                    self.add(EA, reg, T)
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
        let Some(anchor) = self.anchor else {
            return false;
        };
        let Some(pair) = self
            .text
            .get(self.next as usize..)
            .and_then(|b| b.first_chunk())
        else {
            return false;
        };
        let disp = i16::from_be_bytes(*pair) as i32;
        let off = match ea {
            45 => {
                let off = anchor.wrapping_add_signed(disp).wrapping_sub(self.ram_base);
                if !(0x4000..0x8000).contains(&off) || off & ((1 << size) - 1) != 0 {
                    return false;
                }
                self.li(EA, off & !4095);
                off
            }
            46 if (0..4096).contains(&disp) && disp & ((1 << size) - 1) == 0 => {
                // A frame anywhere in the first 8 KiB of data can
                // address a further 4 KiB without touching guest code.
                self.sub(EA, A + 6, BASE);
                if !self.frame_checked {
                    self.li(T, !0x1ffc);
                    self.i(0x7033, T, T, EA);
                    self.li(P, 0x4000);
                    self.require(0, T, P);
                    self.frame_checked = true;
                }
                disp as u32
            }
            _ => return false,
        };
        self.next += 2;
        self.cost += 4;
        self.add(EA, EA, RAM);
        self.displacement = (off & 4095).wrapping_sub(2048);
        self.aligned = true;
        true
    }
    fn operand(&mut self, ea: u32, size: u32, write: bool) -> Option<()> {
        if !self.fixed(ea, size) {
            self.addr(ea, size)?;
            self.pointer(size, write);
        }
        Some(())
    }
    fn pointer(&mut self, size: u32, write: bool) {
        self.displacement = if self.anchor.is_some() {
            (-2048i32) as u32
        } else {
            0
        };
        self.aligned = false;
        let large = self.text.len() == 0x8000;
        let relocated = large && self.ram_base != 0;
        if relocated || (self.ram_base != self.base && !large) {
            self.li(T, self.ram_base);
            self.sub(EA, EA, T);
        } else if !large {
            self.sub(EA, EA, BASE);
        }
        if size != 0 {
            self.i(0x7013, T, EA, if write { (1 << size) - 1 } else { 1 });
            self.require(0, T, 0)
        }
        if !write && size == 2 {
            self.li(
                T,
                if relocated {
                    0x100000 - 4
                } else if large {
                    0x40000 - 4
                } else {
                    0x8000 - 4
                },
            );
            self.require(7, T, EA);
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
            self.i(0x5013, T, EA, if relocated { 20 } else { 18 });
        } else if write {
            self.i(0x5013, T, EA, 14);
            self.imm(T, T, u32::MAX);
        } else {
            self.i(0x5013, T, EA, 15)
        }
        self.require(0, T, 0);
        self.add(EA, EA, RAM);
    }
    fn load(&mut self, size: u32) {
        let off = self.displacement;
        if size == 2 && self.aligned {
            self.i(0x2003, V, EA, off);
        } else if size == 2 {
            self.i(0x5003, V, EA, off);
            self.i(0x5003, T, EA, off.wrapping_add(2));
            self.i(0x1013, T, T, 16);
            self.i(0x6033, V, V, T);
        } else {
            self.i([0x4003, 0x5003][size as usize], V, EA, off);
        }
        if size != 0 {
            self.i(0x5013, V, V, 0x698)
        }
        if size == 1 {
            self.i(0x5013, V, V, 16)
        }
        self.cost += 4;
    }
    fn write(&mut self, size: u32) {
        let mut src = V;
        if size != 0 {
            self.i(0x5013, T, V, 0x698);
            if size == 1 {
                self.i(0x5013, T, T, 16)
            }
            src = T;
        }
        self.store(src, EA, self.displacement, size);
        self.cost += 4;
    }
    fn read(&mut self, ea: u32, size: u32) -> Option<()> {
        match ea & 63 {
            0..=7 => self.mov(V, D + (ea & 7)),
            8..=15 if size != 0 => self.mov(V, A + (ea & 7)),
            60 => {
                let v = self.constant(size)?;
                self.li(V, v)
            }
            45 | 46 if self.fixed(ea, size) => self.load(size),
            _ => {
                self.addr(ea, size)?;
                if self.rom && (self.text.len() == 4096 || matches!(ea, 48..=55)) {
                    // A table lookup can select ROM or RAM. Only a read
                    // can take this path, and the ROM has no wait states.
                    self.i(0x5013, T, EA, 17);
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
                    self.pointer(size, false);
                }
                self.load(size)
            }
        }
        Some(())
    }
    // Sign extension preserves the unsigned ordering of the low field.
    // V is set exactly when truncation changes the signed mathematical sum.
    fn math(&mut self, dst: u32, src: u32, size: u32, sub: bool, cmp: bool) -> Option<()> {
        self.sx(T, dst, size);
        self.sx(P, src, size);
        if sub {
            self.i(0x3033, CV, T, P);
            self.sub(V, T, P);
        } else {
            self.add(V, T, P)
        }
        self.sx(N, V, size);
        if !sub {
            self.i(0x3033, CV, N, T)
        }
        if !cmp {
            self.mov(X, CV)
        }
        self.mov(Z, N);
        if size == 2 {
            self.i(0x4033, T, T, N);
            self.i(if sub { 0x40004033 } else { 0x4033 }, P, P, N);
            self.i(0x7033, T, T, P);
            self.i(0x5013, T, T, 31);
        } else {
            self.i(0x4033, T, V, N);
            self.i(0x3033, T, 0, T);
        }
        self.i(0x20002033, CV, T, CV);
        Some(())
    }
    fn charge(&mut self) {
        self.imm(LEFT, LEFT, 0u32.wrapping_sub(self.cost));
        self.imm(STEPS, STEPS, self.prior + 1);
    }
    fn branch(&mut self, cc: u32, target: u32) -> Option<()> {
        if target & 1 != 0 || target >= self.text.len() as u32 {
            return None;
        }
        if cc == 1 {
            self.addr(39, 2)?;
            self.pointer(2, true);
            self.li(V, self.base + self.next);
            self.write(2);
            self.advance(39, 2);
        }
        self.charge();
        let cond = match cc {
            0 | 1 => {
                self.link(target);
                return Some(());
            }
            2 | 3 => {
                self.i(0x7013, T, CV, 1);
                self.i(0x3013, V, Z, 1);
                self.i(0x6033, T, T, V);
                (1, T, 0)
            }
            4 | 5 => {
                self.i(0x7013, T, CV, 1);
                (1, T, 0)
            }
            6 | 7 => (0, Z, 0),
            8 | 9 => {
                self.i(0x7013, T, CV, 2);
                (1, T, 0)
            }
            10 | 11 => (4, N, 0),
            12..=15 => {
                // Signed comparison: N xor V, optionally combined with Z.
                self.i(0x1013, T, CV, 30);
                self.i(0x4033, T, T, N);
                if cc >= 14 {
                    self.i(0x3013, V, Z, 1);
                    self.sub(V, 0, V);
                    self.i(0x6033, T, T, V);
                }
                (4, T, 0)
            }
            _ => return None,
        };
        self.skip(cond.0 ^ (cc & 1), cond.1, cond.2, 1);
        self.link(target);
        Some(())
    }
    // Unrolled MOVE.L (As)+,(Ad)+. One bounds check per range.
    // Keep loads and stores interleaved even if the ranges overlap.
    fn copies(&mut self, src: u32, dst: u32, n: u32) {
        let span = n * 4;
        self.li(T, 12 * (n - 1));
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
        for at in 0..n {
            let off = (at * 4).wrapping_sub(if self.anchor.is_some() { 2048 } else { 0 });
            self.i(0x2003, T, EA, off);
            self.store(T, V, off, 2);
        }
        self.imm(src, src, span);
        self.imm(dst, dst, span);
        self.i(0x5013, N, T, 0x698);
        self.mov(Z, N);
        self.mov(CV, 0);
        self.imm(STEPS, STEPS, n);
        self.imm(LEFT, LEFT, 0u32.wrapping_sub(n * 12));
        self.next = self.pc + n * 2;
    }

    fn instruction(&mut self) -> Option<()> {
        let start = self.code.len();
        let links = self.links.len();
        let result = self.lower();
        // Keep the entry invariant through direct and indirect branches.
        // An instruction defining A5 must execute in the interpreter.
        if self.anchor.is_some() {
            for w in &self.code[start..] {
                if matches!(w & 127, 0x03 | 0x13 | 0x33 | 0x37) {
                    let rd = (w >> 7) & 31;
                    if rd == A + 5 {
                        self.links.truncate(links);
                        return None;
                    }
                    if rd == A + 6 {
                        self.frame_checked = false;
                    }
                }
            }
        }
        result
    }
    fn lower(&mut self) -> Option<()> {
        let op = self.fetch()?;
        let ea = op & 63;
        let r = D + (op & 7);
        let dn = D + ((op >> 9) & 7);
        let an = dn + 8;
        let size = (op >> 6) & 3;
        let group = op >> 12;
        let count = ((op >> 9).wrapping_sub(1) & 7) + 1;
        match op {
            0x4e71 => {}
            0x5ac0..=0x5ac7 => {
                self.i(0x5013, V, N, 31);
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
                self.math(an, V, 2, true, true)?;
            }
            0x4e75 | 0x4ed0..=0x4ed7 | 0x4efb => {
                if op == 0x4e75 {
                    self.read(31, 2)?
                } else if op == 0x4efb {
                    self.addr(59, 2)?;
                    self.mov(V, EA)
                } else {
                    self.mov(V, r + 8)
                }
                self.sub(P, V, BASE);
                self.i(0x5013, T, P, self.text.len().trailing_zeros());
                self.i(0x7013, V, P, 1);
                self.i(0x6033, T, T, V);
                self.require(0, T, 0);
                if op == 0x4e75 {
                    self.advance(31, 2)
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
                    self.i(0x5013, T, T, 3);
                    self.zx(P, r, 1);
                    self.i(0x0a005033, T, T, P); // minu
                    self.imm(T, T, 1);
                    self.add(STEPS, STEPS, T);
                    self.sub(V, r, T);
                    self.i(0x1013, T, T, 3);
                    self.sub(LEFT, LEFT, T);
                    self.merge(r, V, 1);
                    self.sx(V, r, 1);
                    self.imm(V, V, 1);
                    self.skip(0, V, 0, 1);
                    self.link(target);
                    return Some(());
                }
                self.charge();
                // DBEQ skips decrement and branch when Z is set.
                if op & 0x0f00 == 0x700 {
                    if self.next >= self.text.len() as u32 {
                        return None;
                    }
                    self.skip(1, Z, 0, 1);
                    self.link(self.next);
                }
                self.zx(P, r, 1);
                self.imm(V, r, u32::MAX);
                self.merge(r, V, 1);
                self.skip(0, P, 0, 1);
                self.link(target);
                return Some(());
            }
            _ if op & 0xf100 == 0x7000 => {
                self.li(dn, op as i8 as i32 as u32);
                self.nz(dn, 2);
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
                self.read(ea, size)?;
                match dest {
                    0..=7 => {
                        self.advance(ea, size);
                        if ea >= 16 {
                            self.merge_clean(dn, V, size);
                        } else {
                            self.merge(dn, V, size);
                        }
                        self.nz(V, size)
                    }
                    8..=15 if size != 0 => {
                        self.advance(ea, size);
                        self.sx(an, V, size)
                    }
                    16..=57 => {
                        if (24..40).contains(&ea) && (ea & 7 == dest & 7 || dest >= 48) {
                            return None;
                        }
                        self.operand(dest, size, true)?;
                        self.write(size);
                        self.advance(ea, size);
                        self.advance(dest, size);
                        self.nz(V, size);
                    }
                    _ => return None,
                }
            }
            _ if op & 0xf1c0 == 0x41c0 && matches!(ea,16..=23|40..=59) => {
                self.addr(ea, 2)?;
                self.mov(an, EA);
            }
            _ if op & 0xff00 == 0x4a00 && size != 3 => {
                self.read(ea, size)?;
                self.advance(ea, size);
                self.nz(V, size);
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
            0x4840..=0x4847 => {
                self.i(0x5013, r, r, 0x610);
                self.nz(r, 2)
            }
            0x4880..=0x4887 => {
                self.sx(V, r, 0);
                self.merge(r, V, 1);
                self.nz(V, 1)
            }
            _ if matches!(op & 0xff38, 0x4400 | 0x4600) && size < 2 => {
                if op & 0x200 == 0 {
                    self.math(0, r, size, true, false)?
                } else {
                    self.i(0x4013, V, r, u32::MAX);
                    self.nz(V, size)
                }
                self.merge(r, V, size);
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
                if ea < 8 {
                    self.mov(V, r)
                } else {
                    self.operand(ea, 0, size != 0)?;
                    self.load(0)
                }
                let mask = if ea < 8 { 31 } else { 7 };
                if let Some(bit) = imm {
                    self.li(T, 1 << (bit & mask))
                } else {
                    self.i(0x7013, T, dn, mask);
                    self.i(0x28001033, T, 0, T); // bset
                }
                self.i(0x7033, Z, V, T);
                if size != 0 {
                    self.i([0, 0x4033, 0x40007033, 0x6033][size as usize], V, V, T);
                    if ea < 8 {
                        self.mov(r, V)
                    } else {
                        self.write(0)
                    }
                }
                self.advance(ea, 0);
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
                let src = if let Some(value) = imm {
                    self.li(P, value);
                    P
                } else {
                    dn
                };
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
                    self.math(V, src, size, kind != 6, cmp)?;
                } else {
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
                    self.li(V, count);
                    self.math(r, V, size, sub, false)?;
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
                if matches!(group, 8 | 12) {
                    self.i(if group == 8 { 0x6033 } else { 0x7033 }, V, dn, src);
                    self.nz(V, size)
                } else {
                    self.math(dn, src, size, group != 13, group == 11)?
                }
                if group != 11 {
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
                self.li(V, v);
                match op >> 8 {
                    4 | 6 | 12 => self.math(r, V, size, op >> 8 != 6, op >> 8 == 12)?,
                    kind => {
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
            _ if op & 0xf1f8 == 0xe040 => {
                self.sx(V, r, 1);
                self.i(0x5013, X, V, count - 1);
                self.i(0x7013, X, X, 1);
                self.i(0x40005013, V, V, count);
                self.mov(N, V);
                self.mov(Z, V);
                self.mov(CV, X);
                self.merge(r, V, 1)
            }
            _ if op & 0xfff8 == 0xe210 => {
                self.zx(V, r, 0);
                self.i(0x1013, T, X, 7);
                self.i(0x7013, X, V, 1);
                self.i(0x5013, V, V, 1);
                self.i(0x6033, V, V, T);
                self.sx(N, V, 0);
                self.mov(Z, N);
                self.mov(CV, X);
                self.merge(r, V, 0)
            }
            _ if op & 0xfff8 == 0xe340 => {
                self.math(r, r, 1, false, false)?;
                self.merge(r, V, 1)
            }
            _ if op & 0xf1f8 == 0xe158 => {
                self.zx(V, r, 1);
                self.i(0x1013, T, V, count);
                self.i(0x5013, V, V, 16 - count);
                self.i(0x6033, V, V, T);
                self.merge(r, V, 1);
                self.sx(N, V, 1);
                self.mov(Z, N);
                self.i(0x7013, CV, r, 1);
            }
            _ if op & 0xf1f8 == 0xe058 => {
                self.zx(V, r, 1);
                self.i(0x5013, T, V, count);
                self.i(0x1013, V, V, 16 - count);
                self.i(0x6033, V, V, T);
                self.merge(r, V, 1);
                self.sx(N, V, 1);
                self.mov(Z, N);
                self.i(0x5013, CV, r, 15);
                self.i(0x7013, CV, CV, 1);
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
                self.sx(N, V, size);
                self.mov(Z, N);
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
) -> Option<Vec<u32>> {
    let mut code = Vec::new();
    code.try_reserve_exact(if text.len() == 4096 {
        48 * 1024
    } else if text.len() == 0x4000 {
        192 * 1024
    } else {
        MAX_WORDS
    })
    .ok()?;
    let mut b = Builder {
        text,
        base,
        ram_base,
        rom,
        anchor,
        frame_checked: false,
        displacement: 0,
        aligned: false,
        code,
        links: Vec::new(),
        guards: Vec::new(),
        pending: 0,
        prior: 0,
        straight: false,
        pc: 0,
        next: 0,
        cost: 0,
        exit: 0,
        dispatch: 0,
    };
    b.entry();
    let mut targets = Vec::new();
    if rom && text.len() == 0x4000 {
        targets.resize(text.len() / 2, false);
        for (i, pair) in text.as_chunks::<2>().0.iter().enumerate() {
            let op = u16::from_be_bytes(*pair);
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
    let mut pc = 0;
    while pc < text.len() as u32 {
        pc = b.translate(pc, &targets)?;
    }
    b.bail(text.len() as u32);
    // Data intermixed with instructions can cause the linear pass to
    // miss a target. Every even address still gets its own entry.
    for i in 0..text.len() / 2 {
        if b.code[1 + i] == 0 {
            let next = b.translate(i as u32 * 2, &[])?;
            if next < text.len() as u32 {
                b.link(next)
            } else {
                b.bail(next)
            }
        }
    }
    b.exits(true)?;
    if b.code.len() > MAX_WORDS {
        return None;
    }
    for (site, pc) in b.links {
        let to = b.code[1 + pc as usize / 2] as i32 + 4;
        b.code[site] = jal(to - site as i32 * 4);
    }
    Some(b.code)
}
