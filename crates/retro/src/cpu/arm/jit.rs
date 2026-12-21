//! Linked ARM26 regions. A page becomes a candidate only after execution.
//! All native stores check the page map. A write to translated text exits
//! before modifying any register and the slow bus invalidates that image.
use super::*;
use crate::rv32::exits::{Guard, SideExits};
use crate::rv32::{Bounds, Emitter, Image, Linked, compact, jal};

// Mixed pages (interrupt vectors alongside changing clock data) would
// otherwise trigger publication on every tick. Interpret only that page.
const MIXED: u8 = 3;
const PAGE: u32 = 8;
const MAX_TEXT: usize = 0x40000;
#[derive(Clone, Default)]
pub(super) struct Cache {
    regions: [Region; 2],
    protected: Vec<u8>,
}
#[derive(Clone, Default)]
struct Region {
    pages: Vec<u8>,
    precise: Vec<bool>,
    native: Option<Arc<Linked>>,
    parked: std::sync::Weak<Linked>,
    latest: Arc<std::sync::Mutex<Option<Arc<Linked>>>>,
    countdown: u32,
    text: u32,
}
impl Cache {
    // A takeback can only reuse its own mapping. Keep one strong owner
    // per bank so old plies cannot fill the board's executable arena.
    pub(super) fn park(&mut self) {
        for r in &mut self.regions {
            if let Some(native) = r.native.take() {
                r.parked = Arc::downgrade(&native);
                *r.latest.lock().expect("ARM mapping") = Some(native);
            }
        }
    }
    pub(super) fn resume(&mut self) {
        for r in &mut self.regions {
            r.native = std::mem::take(&mut r.parked).upgrade();
        }
    }
    pub(super) fn invalidate(&mut self, a: u32) {
        let page = (a >> PAGE) as usize;
        if self.protected.get(page) == Some(&1) {
            self.regions[0].native = None;
            self.regions[0].pages[page] = MIXED;
            self.protected.fill(0);
        }
    }
}

impl<P: Port> Core<P> {
    pub(super) fn native(&mut self, budget: u32) -> u32 {
        let pc = self.regs.pc;
        let rom = pc >= ROM;
        let offset = pc & !ROM;
        let mem = if rom { &*self.rom } else { &self.ram };
        if offset as usize >= mem.len().min(MAX_TEXT) || pc & 3 != 0 {
            return 0;
        }
        let cache = &mut self.cache;
        let region = &mut cache.regions[usize::from(rom)];
        let page = (offset >> PAGE) as usize;
        if region.pages.is_empty() {
            region
                .pages
                .resize(mem.len().min(MAX_TEXT).div_ceil(1 << PAGE), 0);
            region.precise.resize(region.pages.len(), false);
            region.countdown = 8192;
            cache.protected.resize(self.ram.len() >> PAGE, 0);
        }
        if region.pages[page] == MIXED {
            return 0;
        }
        if region.pages[page] != 2 || region.native.is_none() {
            // Short slices during a serial transfer often end in the
            // middle of a basic block. Keep those pages interruptible.
            region.precise[page] |= budget < 256;
            region.pages[page] = 1;
            region.countdown -= 1;
            if region.countdown != 0 {
                return 0;
            }
            // The serial module downloads code to RAM. Batch discoveries
            // once the image outgrows the 64 KiB hot tier.
            region.countdown = if self.board == Board::Module && !rom && region.text > 65536 {
                65536
            } else {
                16384
            };
            let k = if rom { self.wait } else { 1 };
            // Release the previous allocation before requesting a replacement.
            *region.latest.lock().expect("ARM mapping") = None;
            let Some((text, native)) =
                Compiler::build(mem, &region.pages, &region.precise, self.ram.len(), rom, k)
            else {
                region.countdown = 1 << 27;
                return 0;
            };
            region.text = text;
            region.native = Some(Arc::new(native));
            for (i, p) in region.pages.iter_mut().enumerate() {
                if *p == 1 || *p == 2 {
                    *p = 2;
                    if !rom {
                        cache.protected[i] = 1
                    }
                }
            }
        }
        if offset >= region.text {
            return 0;
        }
        let f = &mut self.regs.r;
        let psr = f[15];
        if psr & (N | Z) == N | Z {
            return 0;
        }
        f[22] = u32::from(self.io.latch());
        f[16] = offset;
        f[17] = budget;
        f[18] = 0;
        f[19] = if psr & Z != 0 { 0 } else { (psr & N) | 1 };
        f[20] = psr >> 29 & 1;
        f[21] = psr >> 28 & 1;
        f[15] &= 0x0fff_ffff;
        region.native.as_ref().expect("published ARM region").enter(
            f,
            &mut self.ram,
            &cache.protected,
            None,
        );
        if f[17] == budget {
            f[15] = psr;
            return 0;
        }
        self.io.set_latch(f[22] as u8);
        f[15] = f[15] | (f[19] & N) | if f[19] == 0 { Z } else { 0 } | f[20] << 29 | f[21] << 28;
        self.regs.pc = f[16];
        budget.wrapping_sub(f[17])
    }
}

// x5 is the image base, x6..9 scratch, x10..12 the checked frame,
// RAM and code-page bitmap, x13 the remaining clocks. Keep R0..R14
// resident even across branch targets. NZ is the last result, C/V bits.
const BASE: u32 = 5;
const A: u32 = 6;
const B: u32 = 7;
const D: u32 = 8;
const T: u32 = 9;
const FRAME: u32 = 10;
const RAM: u32 = 11;
const MAP: u32 = 12;
const LEFT: u32 = 13;
const NZ: u32 = 29;
const CY: u32 = 30;
const OV: u32 = 31;
fn reg(n: u32) -> u32 {
    14 + (n & 15)
}
const SAVE: [u32; 12] = [8, 9, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27];

// Only straight-line instructions with the same cycle count on every
// path can precede the terminal instruction. A failed guard retries the
// current instruction with the remaining clocks restored.
fn prefix_cost(w: u32) -> Option<u32> {
    let cond = w >> 28;
    if cond == 15 || w >> 12 & 15 == 15 {
        return None;
    }
    match w >> 25 & 7 {
        0 | 1 if w & 0x0200_0010 != 16 && !matches!(w >> 21 & 15, 5..=7) => Some(1),
        2 | 3 if cond == 14 => Some(if w & 0x100000 != 0 { 3 } else { 2 }),
        4 if cond == 14 && w & 0x8000 == 0 => Some((w & 0xffff).count_ones() + 1 + (w >> 20 & 1)),
        _ => None,
    }
}

struct Compiler<'a> {
    pages: &'a [u8],
    mem: &'a [u8],
    code: Vec<u32>,
    edges: Vec<(usize, u32)>,
    guards: Vec<Guard<(u32, u32)>>,
    exit: usize,
    dispatch: usize,
    base: u32,
    size: u32,
    shift: u32,
    scale: u32,
    pc: u32,
    prepaid: u32,
}
impl Emitter for Compiler<'_> {
    fn emit(&mut self, w: u32) {
        self.code.push(w)
    }
}
impl SideExits for Compiler<'_> {
    // Both the instruction to retry and its unspent clocks must match.
    type Recovery = (u32, u32);
    const MAX_EXIT_WORDS: usize = 4;
    const FLUSH_AT: usize = 896;
    fn buffers(&mut self) -> (&mut Vec<u32>, &mut Vec<Guard<Self::Recovery>>) {
        (&mut self.code, &mut self.guards)
    }
    fn recover(&mut self, (pc, refund): Self::Recovery) {
        if refund != 0 {
            self.imm(LEFT, LEFT, refund)
        }
        self.finish(pc);
    }
}
impl<'a> Compiler<'a> {
    fn jump(&mut self, target: usize) {
        self.emit(jal((target as i32 - self.code.len() as i32) * 4))
    }
    fn finish(&mut self, pc: u32) {
        self.li(A, pc);
        self.jump(self.exit);
    }
    fn guard(&mut self, cc: u32, a: u32, b: u32) {
        self.exit_if(cc ^ 1, a, b, (self.pc, self.prepaid * self.scale));
    }
    fn charge(&mut self, n: u32) {
        self.imm(LEFT, LEFT, 0u32.wrapping_sub(n * self.scale));
    }
    fn header(&mut self) {
        self.imm(2, 2, (-48i32) as u32);
        for (i, r) in SAVE.into_iter().enumerate() {
            self.store(r, 2, i as u32 * 4, 2)
        }
        for i in 0..15 {
            self.i(0x2003, reg(i), FRAME, i * 4)
        }
        for (r, slot) in [(A, 16), (LEFT, 17), (NZ, 19), (CY, 20), (OV, 21)] {
            self.i(0x2003, r, FRAME, slot * 4)
        }
        self.dispatch = self.code.len();
        self.add(B, BASE, A);
        self.i(0x2003, B, B, 8);
        self.add(B, BASE, B);
        self.i(0x67, 0, B, 0);
        // Missing table entries arrive with the offset still in A.
        let missing = self.code.len() as u32 * 4;
        self.code[2..2 + self.size as usize / 4].fill(missing);
        if self.base != 0 {
            self.li(B, self.base);
            self.add(A, A, B)
        }
        self.exit = self.code.len();
        for i in 0..15 {
            self.store(reg(i), FRAME, i * 4, 2)
        }
        for (r, slot) in [(A, 16), (LEFT, 17), (NZ, 19), (CY, 20), (OV, 21)] {
            self.store(r, FRAME, slot * 4, 2)
        }
        for (i, r) in SAVE.into_iter().enumerate() {
            self.i(0x2003, r, 2, i as u32 * 4)
        }
        self.imm(2, 2, 48);
        self.i(0x67, 0, 1, 0);
    }
    fn build(
        mem: &'a [u8],
        pages: &'a [u8],
        precise: &[bool],
        ram: usize,
        rom: bool,
        scale: u32,
    ) -> Option<(u32, Linked)> {
        let size = (((pages.iter().rposition(|p| matches!(*p, 1 | 2))? + 1) << PAGE).min(mem.len())
            & !3) as u32;
        let table = size as usize / 4;
        let mut c = Self {
            pages,
            mem,
            code: Vec::new(),
            edges: Vec::new(),
            guards: Vec::new(),
            exit: 0,
            dispatch: 0,
            base: if rom { ROM } else { 0 },
            size,
            shift: ram.trailing_zeros(),
            scale,
            pc: 0,
            prepaid: 0,
        };
        c.code.try_reserve_exact(table + 512).ok()?;
        c.code.resize(table + 2, 0);
        c.code[0] = 0x17 | BASE << 7;
        c.code[1] = jal(size as i32 + 4);
        c.header();
        // Direct branch targets start blocks, even when discovered later.
        // Each page also has cold entry points for indirect jumps.
        let mut targets = Vec::new();
        targets.try_reserve_exact(table).ok()?;
        targets.resize(table, false);
        if !rom {
            for (i, p) in pages.iter().enumerate() {
                if !matches!(*p, 1 | 2) {
                    continue;
                }
                for offset in ((i as u32) << PAGE..size.min(((i + 1) as u32) << PAGE)).step_by(4) {
                    let w = word(mem, offset);
                    if w >> 25 & 7 == 5 {
                        let dest = (offset + 8).wrapping_add(w << 2) & PC;
                        if dest < size {
                            targets[dest as usize / 4] = true
                        }
                    }
                }
            }
        }
        let mut last = None;
        for (i, p) in pages.iter().enumerate() {
            if *p == 0 || *p == MIXED {
                continue;
            }
            c.code.try_reserve(4096).ok()?;
            c.edges.try_reserve(64).ok()?;
            c.guards.try_reserve(256).ok()?;
            let mut offset = (i as u32) << PAGE;
            let limit = size.min(((i + 1) as u32) << PAGE);
            if let Some(prev) = last
                && prev != c.base + offset
            {
                c.finish(prev)
            }
            let mut interior = [(0usize, 0u32, 0usize); 64];
            let mut n = 0;
            while offset < limit {
                c.pc = c.base + offset;
                c.code[2 + offset as usize / 4] = c.code.len() as u32 * 4;
                // One signed budget test for a fixed-cost prefix and
                // its last instruction. The latter can branch or take
                // a variable number of cycles as long as it can start.
                let mut end = offset;
                if !rom && !precise[i] {
                    while end + 4 < limit && end - offset < 28 && !targets[end as usize / 4 + 1] {
                        let Some(cost) = prefix_cost(word(mem, end)) else {
                            break;
                        };
                        c.prepaid += cost;
                        end += 4;
                    }
                }
                if c.prepaid != 0 {
                    c.charge(c.prepaid)
                }
                c.guard(4, 0, LEFT);
                let first = offset;
                while offset <= end {
                    if offset != first {
                        interior[n] = (2 + offset as usize / 4, c.prepaid, c.code.len());
                        n += 1;
                    }
                    c.pc = c.base + offset;
                    c.instruction(word(mem, offset));
                    c.exits(false)?;
                    offset += 4;
                }
                debug_assert_eq!(c.prepaid, 0);
                if c.code.len() >= 258_000 {
                    return None;
                }
            }
            c.exits(true)?;
            // Indirect branches and interpreter retries may land in
            // the middle of a block. Enter with only the suffix prepaid.
            if n > 0 {
                let over = c.code.len();
                c.emit(0);
                let short = c.code.len();
                c.jump(c.exit);
                for &(slot, clocks, body) in &interior[..n] {
                    c.code[slot] = c.code.len() as u32 * 4;
                    if clocks == 0 {
                        let delta = (short as i32 - c.code.len() as i32) * 4;
                        c.emit(compact::branch(0x5063 | LEFT << 20, delta as u32));
                    } else {
                        c.imm(T, LEFT, clocks.wrapping_neg());
                        let delta = (short as i32 - c.code.len() as i32) * 4;
                        c.emit(compact::branch(0x5063 | T << 20, delta as u32));
                        c.mov(LEFT, T);
                    }
                    c.jump(body);
                }
                c.code[over] = jal((c.code.len() - over) as i32 * 4);
            }
            last = Some(c.base + limit);
        }
        c.finish(last?);
        for &(at, target) in &c.edges {
            let slot = target.wrapping_sub(c.base) as usize / 4;
            let dst = c.code[2 + slot] as i32;
            c.code[at] = jal(dst - at as i32 * 4);
        }
        let tier = if !rom && size <= 65536 {
            crate::rv32::hot::Layout {
                table: 2..2 + table,
                table_base: 0,
                stride: 4,
                pc: A,
                scratch: B,
                dispatch: c.dispatch,
                exit: c.exit,
            }
            .capture(&c.code)
        } else {
            None
        };
        compact::linked(&mut c.code, table)?;
        let image = Image(
            c.code,
            Bounds {
                text: size,
                bank: ram,
                window_bytes: 0,
                rom_bytes: ram >> PAGE,
                cpu: "ARM26",
            },
            tier,
        );
        Some((size, image.publish()?))
    }
    // Return the RV branch that skips the instruction when its condition fails.
    fn condition(&mut self, cond: u32) -> (u32, u32, u32) {
        let (cc, a, b) = match cond >> 1 {
            0 => (1, NZ, 0),
            1 => (0, CY, 0),
            2 => (5, NZ, 0),
            3 => (0, OV, 0),
            4 => {
                self.i(0x3033, A, 0, NZ);
                self.i(0x7033, A, A, CY);
                (0, A, 0)
            }
            5 => {
                self.i(0x5013, A, NZ, 31);
                (1, A, OV)
            }
            6 => {
                self.i(0x5013, A, NZ, 31);
                self.i(0x4033, A, A, OV);
                self.i(0x3013, B, NZ, 1);
                self.i(0x6033, A, A, B);
                (1, A, 0)
            }
            _ => (0, 0, 0),
        };
        (cc ^ (cond & 1), a, b)
    }
    fn instruction(&mut self, w: u32) {
        let cond = w >> 28;

        #[cfg(feature = "arm-jit-check")]
        {
            self.i(0x2003, T, FRAME, 72);
            self.imm(T, T, 1);
            self.store(T, FRAME, 72, 2);
        }
        if cond == 15 {
            self.charge(1);
            return;
        }
        let skip = if cond != 14 {
            let branch = self.condition(cond);
            let at = self.code.len();
            self.emit(0);
            Some((at, branch))
        } else {
            None
        };

        let start = self.code.len();
        let guards = self.guards.len();
        let cost = match w >> 25 & 7 {
            0 if w & 0x0fc0_00f0 == 0x90 => self.multiply(w),
            0 | 1 => self.alu(w),
            2 | 3 => self.transfer(w),
            4 => self.multiple(w),
            5 => {
                if w & 0x1000000 != 0 {
                    self.link()
                }
                self.charge(3);
                let dest = (self.pc + 8).wrapping_add(w << 2) & PC;
                let offset = dest.wrapping_sub(self.base);
                if offset < self.size {
                    if !matches!(self.pages[(offset >> PAGE) as usize], 1 | 2) {
                        self.li(A, offset)
                    }
                    self.edges.push((self.code.len(), dest));
                    self.emit(0)
                } else {
                    self.finish(dest)
                }
                Some(0)
            }
            _ => None,
        };
        let cost = cost.unwrap_or_else(|| {
            // Discard any guard sites in the abandoned instruction too.
            self.code.truncate(start);
            self.guards.truncate(guards);
            self.recover((self.pc, self.prepaid * self.scale));
            0
        });
        if self.prepaid != 0 {
            self.prepaid -= prefix_cost(w).expect("fixed-cost prefix");
            if let Some((at, (cc, a, b))) = skip {
                self.patch(at, cc, a, b)
            }
            return;
        }
        if cost != 0 {
            let n = cost - u32::from(skip.is_some());
            if n != 0 {
                self.charge(n)
            }
        }
        if let Some((at, (cc, a, b))) = skip {
            self.patch(at, cc, a, b);
            self.charge(1);
        }
    }
    fn link(&mut self) {
        self.status_word(reg(14), self.pc + 4);
    }
    fn status_word(&mut self, d: u32, pc: u32) {
        self.li(d, pc);
        self.i(0x2003, T, FRAME, 60);
        self.i(0x6033, d, d, T);
        self.i(0x5013, T, NZ, 31);
        self.i(0x3013, B, NZ, 1);
        for r in [B, CY, OV] {
            self.i(0x20002033, T, T, r)
        }
        self.i(0x1013, T, T, 28);
        self.i(0x6033, d, d, T);
    }
    fn indirect(&mut self, src: u32, cost: u32) {
        self.charge(cost);
        self.i(0x1013, A, src, 6);
        self.i(0x5013, A, A, 8);
        self.i(0x1013, A, A, 2);
        if self.base != 0 {
            self.li(B, self.base);
            self.sub(D, A, B)
        } else {
            self.mov(D, A)
        }
        self.li(B, self.size);
        self.skip(6, D, B, 1);
        self.jump(self.exit);
        self.mov(A, D);
        self.jump(self.dispatch)
    }
    fn shift(&mut self, w: u32, d: u32) -> Option<u32> {
        if w & 16 != 0 || w & 15 == 15 {
            return None;
        }
        let x = reg(w);
        let n = w >> 7 & 31;
        match (w >> 5 & 3, n) {
            (0, 0) => return Some(x),
            (0, _) => self.i(0x1013, d, x, n),
            (1, 0) => return Some(0),
            (1, _) => self.i(0x5013, d, x, n),
            (2, _) => self.i(0x5013, d, x, 0x400 | if n == 0 { 31 } else { n }),
            (_, 0) => {
                self.i(0x5013, d, x, 1);
                self.i(0x1013, T, CY, 31);
                self.i(0x6033, d, d, T)
            }
            _ => self.i(0x5013, d, x, 0x600 | n),
        }
        Some(d)
    }
    fn multiply(&mut self, w: u32) -> Option<u32> {
        let rd = w >> 16 & 15;
        if rd == 15 || w & 15 == 15 || w >> 8 & 15 == 15 || w >> 12 & 15 == 15 {
            return None;
        }
        let rs = reg(w >> 8);
        // ARM2 early termination consumes one iteration per two bits.
        self.i(0x1013, A, rs, 0x600); // clz
        self.i(0x5013, A, A, 1);
        self.li(B, 15);
        self.i(0x0a005033, A, A, B); // minu
        if self.scale > 1 {
            self.li(B, self.scale);
            self.i(0x02000033, A, A, B)
        }
        self.add(LEFT, LEFT, A);
        self.i(0x02000033, D, reg(w), rs);
        if w & 0x200000 != 0 {
            self.add(D, D, reg(w >> 12))
        }
        self.mov(reg(rd), D);
        if w & 0x100000 != 0 {
            self.mov(NZ, D)
        }
        Some(17)
    }
    fn valid_status(&mut self, r: u32) {
        self.i(0x5013, T, r, 30);
        self.imm(T, T, (-3i32) as u32);
        self.guard(1, T, 0);
    }
    fn user(&mut self) {
        self.i(0x2003, T, FRAME, 60);
        self.i(0x7013, T, T, 3);
        self.guard(0, T, 0);
    }
    fn restore(&mut self) {
        // A user-mode return only restores NZCV. Interrupt returns and
        // changes of register bank stay on the exception path.
        self.i(0x5013, NZ, D, 30);
        self.imm(NZ, NZ, !0);
        self.sub(NZ, 0, NZ);
        self.i(0x5013, CY, D, 0x480 | 29);
        self.i(0x5013, OV, D, 0x480 | 28);
    }
    fn alu(&mut self, w: u32) -> Option<u32> {
        if w & 0x0fff_fff0 == 0x01b0_f000 && w & 15 != 15 {
            self.user();
            self.valid_status(reg(w));
            self.mov(D, reg(w));
            self.restore();
            self.indirect(D, 3);
            return Some(0);
        }
        let rn = w >> 16 & 15;
        let rd = w >> 12 & 15;
        let op = w >> 21 & 15;
        let s = w & 0x100000 != 0;
        if s && rd == 15 || matches!(op, 5..=7) || !s && (8..=11).contains(&op) {
            return None;
        }
        let a = if rn == 15 {
            self.li(A, self.pc + 8);
            A
        } else {
            reg(rn)
        };
        let d = if s {
            NZ
        } else if rd == 15 {
            D
        } else {
            reg(rd)
        };
        if op == 10 && w & 0x0200_00ff == 0x0200_0000 {
            // CMP Rn,#0 cannot overflow or borrow.
            self.mov(NZ, a);
            self.li(CY, 1);
            self.li(OV, 0);
            return Some(1);
        }
        let logical = matches!(op, 0 | 1 | 8 | 9 | 12..=15);
        let variable = w & 0x2000010 == 16;
        // Rotated immediates often fit the signed RV32 I field.
        if w & 0x2000000 != 0 && !s && rd != 15 {
            let value = (w & 255).rotate_right(w >> 7 & 30);
            if op == 13 || op == 15 {
                self.li(d, if op == 13 { value } else { !value });
                return Some(1);
            }
            let imm = match op {
                2 => value.wrapping_neg(),
                14 => !value,
                _ => value,
            };
            if (-2048..2048).contains(&(imm as i32)) {
                let opcode = match op {
                    0 | 14 => Some(0x7013),
                    1 => Some(0x4013),
                    2 | 4 => Some(0x13),
                    12 => Some(0x6013),
                    _ => None,
                };
                if let Some(opcode) = opcode {
                    self.i(opcode, d, a, imm);
                    return Some(1);
                }
            }
        }
        let b = if variable {
            if w & 128 != 0 || w & 15 == 15 || w >> 8 & 15 == 15 || rn == 15 || logical && s {
                return None;
            }
            self.i(0x7013, T, reg(w >> 8), 255);
            let mode = w >> 5 & 3;
            if mode != 3 {
                self.i(0x3013, B, T, 32);
                self.guard(1, B, 0);
            }
            self.i(
                [0x1033, 0x5033, 0x40005033, 0x60005033][mode as usize],
                B,
                reg(w),
                T,
            );
            B
        } else if w & 0x2000000 != 0 {
            let rotate = w >> 7 & 30;
            let v = (w & 255).rotate_right(rotate);
            if logical && s && rotate != 0 {
                self.li(CY, v >> 31)
            }
            if v == 0 {
                0
            } else {
                self.li(B, v);
                B
            }
        } else {
            let value = self.shift(w, B)?;
            if logical && s && w & 0xff0 != 0 {
                let n = w >> 7 & 31;
                let bit = if w & 0x60 == 0 {
                    32 - n
                } else if w & 0x60 == 0x60 && n == 0 {
                    0
                } else {
                    n.wrapping_sub(1) & 31
                };
                self.i(0x5013, CY, reg(w), 0x480 | bit);
            }
            value
        };
        match op {
            0 | 8 => self.i(0x7033, d, a, b),
            1 | 9 => self.i(0x4033, d, a, b),
            2 | 3 | 4 | 10 | 11 => {
                let (x, y) = if op == 3 { (b, a) } else { (a, b) };
                let add = matches!(op, 4 | 11);
                if add {
                    self.add(d, x, y)
                } else {
                    self.sub(d, x, y)
                }
                if s {
                    if add {
                        self.i(0x3033, CY, d, x)
                    } else {
                        self.i(0x3033, CY, x, y);
                        self.i(0x4013, CY, CY, 1)
                    }
                    self.i(0x4033, T, x, y);
                    self.i(0x4033, OV, x, d);
                    self.i(if add { 0x40007033 } else { 0x7033 }, OV, OV, T);
                    self.i(0x5013, OV, OV, 31);
                }
            }
            12 => self.i(0x6033, d, a, b),
            13 => self.mov(d, b),
            14 => self.i(0x40007033, d, a, b),
            15 => self.i(0x4013, d, b, !0),
            _ => return None,
        }
        if s {
            self.mov(NZ, d);
            if !(8..=11).contains(&op) {
                self.mov(reg(rd), d)
            }
        }
        let cost = 1 + u32::from(variable);
        if rd == 15 {
            self.indirect(d, cost + 2);
            Some(0)
        } else {
            Some(cost)
        }
    }
    fn allowed_store(&mut self, address: u32) {
        self.i(0x5013, T, address, PAGE);
        self.add(T, T, MAP);
        self.i(0x4003, T, T, 0);
        self.guard(0, T, 0)
    }
    fn address(&mut self, byte: bool, load: bool, bytes: u32) {
        // Fold word alignment into the range test with RORI. Unaligned
        // ARM word loads rotate on the reference path.
        self.aligned_page(T, A, self.shift, if byte { 0 } else { 2 });
        self.guard(0, T, 0);
        if !load {
            self.allowed_store(A)
        }
        if bytes > 4 {
            self.imm(B, A, bytes - 4);
            self.i(0x5013, T, B, self.shift);
            self.guard(0, T, 0);
            if !load {
                self.allowed_store(B)
            }
        }
        self.add(A, A, RAM)
    }
    fn transfer(&mut self, w: u32) -> Option<u32> {
        let rn = w >> 16 & 15;
        let rd = w >> 12 & 15;
        let load = w & 0x100000 != 0;
        let pre = w & 0x1000000 != 0;
        let writeback = !pre || w & 0x200000 != 0;
        let byte = w & 0x400000 != 0;
        if writeback && rn == 15 || !load && rd == 15 {
            return None;
        }
        let up = w & 0x800000 != 0;
        // Only fold literals inside immutable ROM. RAM literals can be
        // patched between calls even when the load instruction is unchanged.
        if self.base == ROM && rn == 15 && !writeback && load && w & 0x2000000 == 0 {
            let off = w & 4095;
            let address = if up {
                self.pc + 8 + off
            } else {
                self.pc + 8 - off
            };
            if (ROM..ROM + self.mem.len() as u32).contains(&address) {
                let value = word(self.mem, address - ROM).rotate_right((address & 3) * 8);
                let value = if byte { value & 255 } else { value };
                if rd == 15 {
                    self.charge(5);
                    let dest = value & PC;
                    let offset = dest.wrapping_sub(self.base);
                    if offset < self.size && matches!(self.pages[(offset >> PAGE) as usize], 1 | 2)
                    {
                        self.edges.push((self.code.len(), dest));
                        self.emit(0)
                    } else {
                        self.finish(dest)
                    }
                    return Some(0);
                }
                self.li(reg(rd), value);
                return Some(3);
            }
        }
        let base = if rn == 15 {
            self.li(A, self.pc + 8);
            A
        } else {
            reg(rn)
        };
        let dest = if writeback { D } else { A };
        if w & 0x2000000 == 0 {
            let off = w & 4095;
            if off < 2048 {
                self.imm(dest, base, if up { off } else { 0u32.wrapping_sub(off) })
            } else {
                self.li(B, off);
                if up {
                    self.add(dest, base, B)
                } else {
                    self.sub(dest, base, B)
                }
            }
        } else {
            let off = self.shift(w, B)?;
            if up {
                self.add(dest, base, off)
            } else {
                self.sub(dest, base, off)
            }
        }
        if writeback {
            self.mov(A, if pre { D } else { base });
        }
        if self.shift == 20 && rn == 12 && byte && rd != 15 {
            // ChessMachine data is mirrored every four bytes. The ARM
            // increments IP between reads as it refreshes the DRAM.
            // No host access is possible inside this call. Keep the output
            // in bit 1 of the frame until the slice returns to the host.
            self.i(0x5013, T, A, 0x602);
            self.i(0x5013, T, T, 20);
            self.imm(T, T, !0);
            let at = self.code.len();
            self.emit(0);
            if load {
                if writeback {
                    self.mov(reg(rn), D)
                }
                self.i(0x2003, reg(rd), FRAME, 88);
                self.i(0x7013, reg(rd), reg(rd), 0x81);
            } else {
                self.i(0x7013, T, reg(rd), 1);
                self.i(0x2003, B, FRAME, 88);
                self.i(0x7013, B, B, 0x81);
                self.i(0x20002033, T, T, B); // sh1add
                self.store(T, FRAME, 88, 2);
                if writeback {
                    self.mov(reg(rn), D)
                }
            }
            let done = self.code.len();
            self.emit(0);
            self.patch(at, 1, T, 0);
            self.address(byte, load, 4);
            if !load {
                self.store(reg(rd), A, 0, 0)
            }
            if writeback {
                self.mov(reg(rn), D)
            }
            if load {
                self.i(0x4003, reg(rd), A, 0)
            }
            self.code[done] = jal((self.code.len() - done) as i32 * 4);
            return Some(if load { 3 } else { 2 });
        }
        self.address(byte, load, 4);
        if load {
            if writeback {
                self.mov(reg(rn), D)
            }
            self.i(
                if byte { 0x4003 } else { 0x2003 },
                if rd == 15 { D } else { reg(rd) },
                A,
                0,
            );
            if rd == 15 {
                self.indirect(D, 5);
                Some(0)
            } else {
                Some(3)
            }
        } else {
            self.store(reg(rd), A, 0, if byte { 0 } else { 2 });
            if writeback {
                self.mov(reg(rn), D)
            }
            Some(2)
        }
    }
    fn multiple(&mut self, w: u32) -> Option<u32> {
        let rn = w >> 16 & 15;
        let load = w & 0x100000 != 0;
        let mut list = w & 65535;
        let writeback = w & 0x200000 != 0;
        let status = w & 0x400000 != 0;
        if status && load && list & 0x8000 != 0 {
            self.user()
        } else if status {
            return None;
        }
        if list == 0 || rn == 15 || writeback && list >> rn & 1 != 0 {
            return None;
        }
        let count = list.count_ones();
        let up = w & 0x800000 != 0;
        let delta = if up {
            count * 4
        } else {
            0u32.wrapping_sub(count * 4)
        };
        let start = if up { 0 } else { delta };
        let off = start.wrapping_add(if up == (w & 0x1000000 != 0) { 4 } else { 0 });
        self.imm(A, reg(rn), off);
        self.address(false, load, count * 4);
        if status {
            self.i(0x2003, D, A, count * 4 - 4);
            self.valid_status(D);
        }
        if writeback {
            self.imm(reg(rn), reg(rn), delta)
        }
        let cost = count + 1 + u32::from(load);
        let mut pos = 0;
        while list != 0 {
            let i = list.trailing_zeros();
            list &= list - 1;
            if i == 15 && !load {
                self.status_word(D, self.pc + 12);
                self.store(D, A, pos, 2);
                break;
            }
            if i == 15 {
                self.i(0x2003, D, A, pos);
                if status {
                    self.restore()
                }
                self.indirect(D, cost + 2);
                return Some(0);
            }
            if load {
                self.i(0x2003, reg(i), A, pos)
            } else {
                self.store(reg(i), A, pos, 2)
            }
            pos += 4;
        }
        Some(cost)
    }
}

/// Enter every suffix of a linked block on RV32, including with a
/// one-clock budget and on both sides of the aligned RAM guard.
#[cfg(feature = "arm-jit-check")]
pub fn check_blocks() -> usize {
    #[derive(Clone)]
    struct Pins;
    impl Port for Pins {
        fn read(&mut self, _: u32) -> u32 {
            0
        }
        fn write(&mut self, _: u32, _: u32, _: u32) {}
    }
    let mut cpu = Core::new(Board::Saitek, Arc::from([]), Pins);
    cpu.overlay = false;
    let code = [
        0xe250_1001, // SUBS r1,r0,#1
        0x2281_2001, // ADDCS r2,r1,#1
        0xe313_0101, // TST r3,#0x40000000
        0xe584_1000, // STR r1,[r4]
        0xe594_5000, // LDR r5,[r4]
        0xe355_0000, // CMP r5,#0
        0x1285_5001, // ADDNE r5,r5,#1
        0xe290_6001, // ADDS r6,r0,#1
        0xef00_0000, // SWI exits to the interpreter
    ];
    for (i, w) in code.into_iter().enumerate() {
        cpu.write(i as u32 * 4, w, false)
    }
    // Force publication on the first entry without a ROM warmup.
    let region = &mut cpu.cache.regions[0];
    region.pages = vec![1];
    region.precise = vec![false];
    region.countdown = 1;
    cpu.cache.protected.resize(cpu.ram.len() >> PAGE, 0);
    cpu.native(256);
    assert!(cpu.cache.regions[0].native.is_some());
    let mut cases = 0;
    for r0 in [0, 1, N - 1, N, u32::MAX] {
        for addr in [0x100, 0x101, 0x80] {
            for i in 0..code.len() - 1 {
                for budget in 1..=16 {
                    cpu.regs = Registers::default();
                    cpu.regs.pc = i as u32 * 4;
                    cpu.regs.r[0] = r0;
                    cpu.regs.r[3] = r0;
                    cpu.regs.r[4] = addr;
                    cpu.regs.r[15] = C | V;
                    cpu.write(0x100, 0x1122_3344, false);
                    let mut reference = cpu.clone();
                    let spent = cpu.native(budget);
                    let mut clocks = 0;
                    while clocks < spent {
                        assert!(clocks < budget);
                        clocks += reference.step().expect("reference ARM step");
                    }
                    assert_eq!(spent, clocks);
                    assert_eq!(cpu.regs, reference.regs);
                    assert!(cpu.ram == reference.ram);
                    if addr == 0x100 && budget == 16 {
                        assert_eq!(cpu.regs.pc, 32);
                    }
                    cases += 1;
                }
            }
        }
    }
    cases
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn write_to_translated_ram_disables_that_page() {
        let mut cache = Cache {
            protected: vec![1, 0, 1],
            ..Default::default()
        };
        cache.regions[0].pages = vec![2, 0, 2];
        cache.invalidate(0x100);
        assert_eq!(cache.protected, [1, 0, 1]);
        cache.invalidate(0x2ff);
        assert_eq!(cache.regions[0].pages, [2, 0, MIXED]);
        assert_eq!(cache.protected, [0, 0, 0]);
    }
}
