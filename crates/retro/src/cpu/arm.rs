//! ARM2 and ARM60 in 26-bit mode. R15 combines a pipelined PC with
//! NZCV, interrupt masks and the current register bank. Keep them separate
//! between instructions, including at the RV32 entry boundary. Written from ARM's documentation.
use std::sync::{Arc, Mutex, Weak};
#[cfg(feature = "arm-jit")]
mod jit;
#[cfg(feature = "arm-jit-check")]
pub use jit::check_blocks;
#[cfg(all(test, feature = "jit-check"))]
pub(crate) use jit::check_bounds;

const PC: u32 = 0x03ff_fffc;
const N: u32 = 1 << 31;
const Z: u32 = 1 << 30;
const C: u32 = 1 << 29;
const V: u32 = 1 << 28;
const F: u32 = 1 << 26;
pub(crate) const ROM: u32 = 0x0200_0000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Board {
    Saitek,
    Tasc30,
    Tasc40,
    Module,
}

impl Board {
    pub(crate) fn is_tasc(self) -> bool {
        matches!(self, Self::Tasc30 | Self::Tasc40)
    }
}

#[derive(Clone, Default, Debug)]
struct Registers {
    // Slots 0..15 and the PSR are shared with the RV32 frame. The
    // remaining slots are scratch, excluded from architectural equality.
    r: [u32; 23],
    pc: u32,
    banks: [[u32; 7]; 4],
}

impl PartialEq for Registers {
    fn eq(&self, other: &Self) -> bool {
        self.pc == other.pc && self.r[..16] == other.r[..16] && self.banks == other.banks
    }
}
impl Eq for Registers {}

impl Registers {
    fn status(&mut self, value: u32) {
        let old = self.r[15];
        // User code can change only NZCV via R15.
        self.set_psr(if old & 3 == 0 {
            value & 0xf000_0000 | old & 0x0fff_ffff
        } else {
            value & !PC
        });
    }
    fn set_psr(&mut self, new: u32) {
        let mode = self.r[15] as usize & 3;
        let next = new as usize & 3;
        if mode != next {
            for i in 8..15 {
                let bank = |m| if i < 13 && m != 1 { 0 } else { m };
                self.banks[bank(mode)][i - 8] = self.r[i];
                self.r[i] = self.banks[bank(next)][i - 8];
            }
        }
        self.r[15] = new;
    }
    fn exception(&mut self, vector: u32, mask: u32) {
        let link = self.r[15] | (self.pc + 4) & PC;
        self.set_psr((self.r[15] & !3) | mask);
        self.r[14] = link;
        self.pc = vector;
    }
    fn reg(&self, i: usize, pipeline: u32) -> u32 {
        if i == 15 {
            self.r[15] | (self.pc + pipeline) & PC
        } else {
            self.r[i]
        }
    }
    fn condition(&self, c: u32) -> bool {
        let psr = self.r[15];
        let (n, z, carry, v) = (psr & N != 0, psr & Z != 0, psr & C != 0, psr & V != 0);
        let yes = match c >> 1 {
            0 => z,
            1 => carry,
            2 => n,
            3 => v,
            4 => carry && !z,
            5 => n == v,
            6 => !z && n == v,
            _ => true,
        };
        yes == (c & 1 == 0)
    }
    fn operand(&self, w: u32) -> (u32, bool) {
        let carry = self.r[15] & C != 0;
        if w & (1 << 25) != 0 {
            let rotate = w >> 7 & 30;
            let x = (w & 255).rotate_right(rotate);
            return (x, if rotate == 0 { carry } else { x & N != 0 });
        }
        let register = w & 16 != 0;
        let x = self.reg((w & 15) as usize, if register { 12 } else { 8 });
        let shift = if register {
            self.reg((w >> 8 & 15) as usize, 8) & 255
        } else {
            w >> 7 & 31
        };
        if shift == 0 && register {
            return (x, carry);
        }
        match (w >> 5 & 3, shift) {
            (0, 0) => (x, carry),
            (0, n) => (
                x.checked_shl(n).unwrap_or(0),
                n <= 32 && x >> (32 - n) & 1 != 0,
            ),
            (1, 0 | 32) => (0, x & N != 0),
            (1, n) => (
                x.checked_shr(n).unwrap_or(0),
                n < 32 && x >> (n - 1) & 1 != 0,
            ),
            (2, 0 | 32..) => (((x as i32) >> 31) as u32, x & N != 0),
            (2, n) => (((x as i32) >> n) as u32, x >> (n - 1) & 1 != 0),
            (_, 0) => (x >> 1 | (u32::from(carry) << 31), x & 1 != 0),
            (_, n) => {
                let r = x.rotate_right(n);
                (r, r & N != 0)
            }
        }
    }
}

pub(crate) trait Port: Clone {
    fn read(&mut self, address: u32) -> u32;
    #[cfg(feature = "arm-jit")]
    fn latch(&self) -> u8 {
        0
    }
    #[cfg(feature = "arm-jit")]
    fn set_latch(&mut self, _value: u8) {}
    fn write(&mut self, address: u32, data: u32, mask: u32);
}

#[derive(Clone)]
pub(crate) struct Core<P> {
    regs: Registers,
    ram: Vec<u8>,
    history: Pages,
    rom: Arc<[u8]>,
    board: Board,
    pub io: P,
    pub fiq: bool,
    overlay: bool,
    prefetched: Option<u32>,
    wait: u32,
    #[cfg(feature = "arm-jit-check")]
    reference: Option<Box<Self>>,
    #[cfg(feature = "arm-jit")]
    journal: Option<Journal>,
    #[cfg(feature = "arm-jit")]
    cache: jit::Cache,
}

fn word(bytes: &[u8], address: u32) -> u32 {
    let a = (address & !3) as usize;
    bytes.get(a..a + 4).map_or(0, |v| {
        u32::from_le_bytes(v.try_into().expect("four-byte word"))
    })
}

impl<P: Port> Core<P> {
    pub(crate) fn reset(&mut self) {
        self.regs = Registers::default();
        self.regs.r[15] = 0x0c00_0003;
        self.overlay = true;
        self.prefetched = None;
        #[cfg(feature = "arm-jit")]
        {
            self.cache = jit::Cache::default();
        }
        #[cfg(feature = "arm-jit-check")]
        {
            self.reference = None;
        }
    }
    #[cfg(test)]
    pub(crate) fn ram(&self) -> &[u8] {
        &self.ram
    }
    pub(crate) fn pc(&self) -> u32 {
        self.regs.pc
    }
    pub(crate) fn new(board: Board, rom: Arc<[u8]>, io: P) -> Self {
        let (size, wait) = match board {
            Board::Saitek => (128, 8),
            Board::Tasc30 => (512, 7),
            Board::Tasc40 => (1024, 7),
            Board::Module => (1024, 1),
        };
        let mut regs = Registers::default();
        regs.r[15] = 0x0c00_0003;
        Self {
            regs,
            history: Pages::default(),
            ram: vec![0; size * 1024],
            rom,
            board,
            io,
            fiq: false,
            overlay: true,
            prefetched: None,
            wait,
            #[cfg(feature = "arm-jit")]
            cache: jit::Cache::default(),
            #[cfg(feature = "arm-jit-check")]
            reference: None,
            #[cfg(feature = "arm-jit")]
            journal: None,
        }
    }
    fn mapped(&self, a: u32) -> bool {
        self.overlay
            && a < if self.board == Board::Module {
                128
            } else {
                0x40000
            }
    }
    fn read(&mut self, a: u32, extra: &mut u32) -> u32 {
        let a = a & PC;
        if self.mapped(a) || (ROM..ROM + 0x40000).contains(&a) {
            *extra += self.wait - 1;
            return word(&self.rom, a & 0x3ffff);
        }
        if a < self.ram.len() as u32 {
            return word(&self.ram, a);
        }
        if a == 0x1000000 {
            self.fiq = false;
        }
        if self.overlay
            && a == if self.board.is_tasc() {
                0x1000000
            } else {
                0x1800000
            }
        {
            self.prefetched = Some(word(&self.rom, self.regs.pc + 4));
            self.overlay = false;
        }
        self.io.read(a)
    }
    fn write(&mut self, a: u32, x: u32, byte: bool) {
        let a = a & 0x03ff_ffff;
        #[cfg(feature = "arm-jit")]
        if let Some(j) = &mut self.journal {
            j.record(&self.ram, a & !3);
        }
        if a < self.ram.len() as u32 {
            if self.mapped(a) {
                return;
            }
            #[cfg(feature = "arm-jit")]
            self.cache.invalidate(a);
            let i = a as usize;
            if byte {
                self.ram[i] = x as u8;
            } else {
                self.ram[i & !3..(i & !3) + 4].copy_from_slice(&x.to_le_bytes());
            }
        } else if byte {
            let s = (a & 3) * 8;
            self.io.write(a & !3, (x & 255) << s, 255 << s);
        } else {
            self.io.write(a & !3, x, !0);
        }
    }
    pub(crate) fn compact(&mut self) {
        self.history.save(&mut self.ram);
        #[cfg(feature = "arm-jit")]
        self.cache.park();
        #[cfg(feature = "arm-jit-check")]
        {
            self.reference = None;
        }
    }
    pub(crate) fn run(&mut self, clocks: u32) -> Result<u32, crate::follow::Halt> {
        if self.ram.is_empty() {
            self.history.restore(&mut self.ram);
            #[cfg(feature = "arm-jit")]
            self.cache.resume();
        }
        #[cfg(feature = "arm-jit-check")]
        let mut reference = {
            let mut r = self
                .reference
                .take()
                .unwrap_or_else(|| Box::new(self.clone()));
            r.fiq = self.fiq;
            r.io = self.io.clone();
            r
        };
        let mut used = 0;
        #[cfg(feature = "arm-jit")]
        let mut probes = 5;
        while used < clocks {
            if self.fiq && self.regs.r[15] & F == 0 {
                self.regs.exception(0x1c, 0x0c00_0001);
                #[cfg(feature = "arm-jit-check")]
                reference.regs.exception(0x1c, 0x0c00_0001);
                used += 3;
                continue;
            }
            #[cfg(feature = "arm-jit")]
            if !self.overlay && self.prefetched.is_none() && crate::rv32::INSTALL.get().is_some() {
                let mut n = self.native(clocks - used);
                if self.board.is_tasc() && self.regs.pc >= ROM && n < clocks - used {
                    n += self.scan_loop(clocks - used - n);
                }
                if probes > 0
                    && n + 256 < clocks - used
                    && !self.fiq
                    && word(&self.ram, self.regs.pc) >> 24 == 0xef
                {
                    probes -= 1;
                    n += self.poll(clocks - used - n)?;
                }
                #[cfg(feature = "arm-jit-check")]
                {
                    let start = reference.regs.pc;
                    let mut spent = 0;
                    while spent < n {
                        spent += reference.step()?;
                    }
                    assert_eq!(spent, n, "ARM clocks at {start:#x}");
                    assert_eq!(self.regs, reference.regs, "ARM registers at {start:#x}");
                }
                used += n;
                if used >= clocks {
                    break;
                }
            }
            #[cfg(feature = "arm-jit-check")]
            reference.step()?;
            used += self.step()?;
        }
        #[cfg(feature = "arm-jit-check")]
        {
            assert_eq!(self.regs, reference.regs);
            if clocks >= 1024 {
                assert!(self.ram == reference.ram, "RAM mismatch after ARM slice");
            }
            assert_eq!(self.io.latch(), reference.io.latch());
            assert_eq!(self.fiq, reference.fiq);
            self.reference = Some(reference);
        }
        Ok(used)
    }
    // The SB30 shifts one bit per iteration. Three separate MMIO exits
    // per bit otherwise spill and reload the entire native register file.
    // Match the instructions in immutable ROM, independent of their PC.
    #[cfg(feature = "arm-jit")]
    fn scan_loop(&mut self, budget: u32) -> u32 {
        const PORT: u32 = 0x0100_0000;
        let pc = self.regs.pc - ROM;
        let first = word(&self.rom, pc);
        if first & 0xfff0_0fff != 0xe580_0000 || budget < 14 * self.wait {
            return 0;
        }
        let rn = |w: u32| (w >> 16 & 15) as usize;
        let rd = |w: u32| (w >> 12 & 15) as usize;
        let port = rn(first);
        let high = rd(first);
        let load = word(&self.rom, pc + 4);
        let sample = rd(load);
        let store = word(&self.rom, pc + 12);
        let low = rd(store);
        let mark = word(&self.rom, pc + 16);
        let base = rn(mark);
        let piece = rd(mark);
        let sub = word(&self.rom, pc + 20);
        let count = rn(sub);
        if [port, high, sample, low, base, piece, count].contains(&15)
            || port == sample
            || port == count
            || self.regs.r[port] != PORT
            || load & 0xffff_0fff != 0xe590_0000 | (port as u32) << 16 // LDR sample,[port]
            || word(&self.rom, pc + 8) != 0xe310_0001 | (sample as u32) << 16 // TST sample,#1
            || store & 0xffff_0fff != first & 0xffff_0fff // STR low,[port]
            || mark & 0xfff0_0fff != 0x1740_0000 | count as u32 // STRBNE piece,[base,-count]
            || sub != 0xe250_0001 | ((count as u32) * 0x11000) // SUBS count,count,#1
            // BNE to first store
            || word(&self.rom, pc + 24) != 0x1aff_fff8
        {
            return 0;
        }
        // No interrupt edge can arrive inside the slice. The port read
        // acknowledges FIQ. Keep all bus accesses in order, including
        // conditional writes that could invalidate a translated RAM page.
        let mut spent = 0;
        while budget - spent >= 14 * self.wait {
            self.write(PORT, self.regs.r[high], false);
            let bit = self.read(PORT, &mut 0);
            self.regs.r[sample] = bit;
            self.write(PORT, self.regs.r[low], false);
            let n = self.regs.r[count];
            if bit & 1 != 0 {
                self.write(self.regs.r[base].wrapping_sub(n), self.regs.r[piece], true);
            }
            self.regs.r[count] = n.wrapping_sub(1);
            self.flags(n.wrapping_sub(1), n != 0, n == N);
            spent += (13 + (bit & 1)) * self.wait;
            if n == 1 {
                self.regs.pc += 28;
                spent -= 2 * self.wait; // Untaken BNE
                break;
            }
        }
        spent
    }

    // Supervisor calls often poll for a new latch value or clock tick.
    // Prove one full iteration is a fixed point before skipping repeats.
    // No host writes or interrupt edges are possible inside this slice.
    #[cfg(feature = "arm-jit")]
    fn poll(&mut self, budget: u32) -> Result<u32, crate::follow::Halt> {
        let before = self.regs.clone();
        let mut spent = 0;
        self.journal = Some(Journal::default());
        for _ in 0..160 {
            spent += match self.step() {
                Ok(cost) => cost,
                Err(err) => {
                    self.journal = None;
                    return Err(err);
                }
            };
            if spent >= budget
                || self.regs.pc == before.pc
                || self.journal.as_ref().expect("active poll").changed
            {
                break;
            }
        }
        let journal = self.journal.take().expect("active poll");
        if spent < budget && self.regs == before && journal.unchanged(&self.ram) {
            spent *= budget / spent;
        }
        Ok(spent)
    }
    #[expect(clippy::too_many_lines, reason = "one arm for each group of opcodes")]
    fn step(&mut self) -> Result<u32, crate::follow::Halt> {
        let pc = self.regs.pc;
        let rom = pc >= ROM || self.mapped(pc) || self.prefetched.is_some();
        let k = if rom { self.wait } else { 1 };
        let w = if let Some(w) = self.prefetched.take() {
            w
        } else if rom && (pc & !ROM) < 0x40000 {
            word(&self.rom, pc & !ROM)
        } else if pc < self.ram.len() as u32 {
            word(&self.ram, pc)
        } else {
            return Err(crate::follow::Halt::Crashed);
        };
        let mut next = (pc + 4) & PC;
        if !self.regs.condition(w >> 28) {
            self.regs.pc = next;
            return Ok(k);
        }
        let rn = (w >> 16 & 15) as usize;
        let rd = (w >> 12 & 15) as usize;
        let base = if rn == 15 {
            (pc + 8) & PC
        } else {
            self.regs.r[rn]
        };
        let l = w & 0x100000 != 0;
        let mut cycles = 1;
        let mut extra = 0;
        match w >> 25 & 7 {
            0 if w & 0x0fc0_00f0 == 0x90 => {
                let x = self.regs.reg((w & 15) as usize, 8);
                let y = self.regs.reg((w >> 8 & 15) as usize, 8);
                let acc = if w & 0x200000 != 0 {
                    self.regs.r[rd]
                } else {
                    0
                };
                let v = x.wrapping_mul(y).wrapping_add(acc);
                self.regs.r[rn] = v;
                if l {
                    self.flags(v, self.regs.r[15] & C != 0, self.regs.r[15] & V != 0);
                }
                cycles = 1 + (32 - y.leading_zeros()).div_ceil(2).max(1);
            }
            0 | 1 => {
                let op = w >> 21 & 15;
                let (b, shift) = self.regs.operand(w);
                let mut carry = shift;
                let mut overflow = self.regs.r[15] & V != 0;
                let cin = (self.regs.r[15] >> 29) & 1;
                if w & 0x02000010 == 16 {
                    cycles += 1;
                }
                let a = if rn == 15 && cycles == 2 {
                    (pc + 12) & PC
                } else {
                    base
                };
                let v = match op {
                    0 | 8 => a & b,
                    1 | 9 => a ^ b,
                    12 => a | b,
                    13 => b,
                    14 => a & !b,
                    15 => !b,
                    _ => {
                        let (x, y) = match op {
                            2 | 6 | 10 => (a, !b),
                            3 | 7 => (b, !a),
                            _ => (a, b),
                        };
                        let c = match op {
                            5..=7 => cin,
                            2 | 3 | 10 => 1,
                            _ => 0,
                        };
                        let sum = u64::from(x) + u64::from(y) + u64::from(c);
                        carry = sum >> 32 != 0;
                        overflow = (!(x ^ y) & (x ^ sum as u32) & N) != 0;
                        sum as u32
                    }
                };
                if l {
                    if rd == 15 {
                        self.regs.status(v);
                    } else {
                        self.flags(v, carry, overflow);
                    }
                }
                if !(8..=11).contains(&op) {
                    if rd == 15 {
                        next = v & PC;
                        cycles += 2;
                    } else {
                        self.regs.r[rd] = v;
                    }
                }
            }
            2 | 3 => {
                let off = if w & 0x02000000 == 0 {
                    w & 4095
                } else {
                    self.regs.operand(w & !0x02000000).0
                };
                let update = if w & 0x800000 != 0 {
                    base.wrapping_add(off)
                } else {
                    base.wrapping_sub(off)
                };
                let a = if w & 0x1000000 != 0 { update } else { base };
                let byte = w & 0x400000 != 0;
                let value = self.regs.reg(rd, 12);
                if w & 0x1000000 == 0 || w & 0x200000 != 0 {
                    self.regs.r[rn] = update;
                }
                if l {
                    let x = self.read(a, &mut extra).rotate_right((a & 3) * 8);
                    let x = if byte { x & 255 } else { x };
                    if rd == 15 {
                        next = x & PC;
                        cycles = 5;
                    } else {
                        self.regs.r[rd] = x;
                        cycles = 3;
                    }
                } else {
                    self.write(a, value, byte);
                    cycles = 2;
                }
            }
            4 => {
                let mut list = w & 65535;
                let count = list.count_ones();
                let up = w & 0x800000 != 0;
                let end = if up {
                    base.wrapping_add(count * 4)
                } else {
                    base.wrapping_sub(count * 4)
                };
                let mut a = if up { base } else { end };
                if up == (w & 0x1000000 != 0) {
                    a = a.wrapping_add(4);
                }
                let s = w & 0x400000 != 0;
                let user = s && !(l && list & 0x8000 != 0);
                cycles = count + 1 + u32::from(l);
                // LDM with PC and S can restore another bank. Write the
                // base back to the original bank before the switch.
                let writeback = w & 0x200000 != 0;
                if l && writeback && list >> rn & 1 == 0 {
                    self.regs.r[rn] = end;
                }
                while list != 0 {
                    let i = list.trailing_zeros() as usize;
                    list &= list - 1;
                    let bank = user
                        && (8..15).contains(&i)
                        && (self.regs.r[15] & 3 == 1 || i >= 13 && self.regs.r[15] & 3 != 0);
                    if l {
                        let x = self.read(a, &mut extra);
                        if i == 15 {
                            next = x & PC;
                            cycles += 2;
                            if s {
                                self.regs.status(x);
                            }
                        } else if bank {
                            self.regs.banks[0][i - 8] = x;
                        } else {
                            self.regs.r[i] = x;
                        }
                    } else {
                        let x = if bank {
                            self.regs.banks[0][i - 8]
                        } else {
                            self.regs.reg(i, 12)
                        };
                        self.write(a, x, false);
                    }
                    a = a.wrapping_add(4);
                }
                if writeback && !l {
                    self.regs.r[rn] = end;
                }
            }
            5 => {
                if w & 0x1000000 != 0 {
                    self.regs.r[14] = next | self.regs.r[15];
                }
                next = (pc + 8).wrapping_add(w << 2) & PC;
                cycles = 3;
            }
            7 if w & 0x1000000 != 0 => {
                self.regs.exception(8, 0x0800_0003);
                return Ok(3 * k);
            }
            _ => return Err(crate::follow::Halt::Crashed),
        }
        self.regs.pc = next;
        Ok(cycles * k + if rom { 0 } else { extra })
    }
    fn flags(&mut self, v: u32, c: bool, overflow: bool) {
        self.regs.r[15] = self.regs.r[15] & 0x0fff_ffff
            | v & N
            | if v == 0 { Z } else { 0 }
            | if c { C } else { 0 }
            | if overflow { V } else { 0 }
    }
}

#[cfg(feature = "arm-jit")]
#[derive(Clone, Default)]
struct Journal {
    words: [(u32, u32); 32],
    len: usize,
    changed: bool,
}
#[cfg(feature = "arm-jit")]
impl Journal {
    fn record(&mut self, ram: &[u8], address: u32) {
        if address as usize >= ram.len() || self.len == self.words.len() {
            self.changed = true;
        } else if !self.words[..self.len].iter().any(|&(a, _)| a == address) {
            self.words[self.len] = (address, word(ram, address));
            self.len += 1;
        }
    }
    fn unchanged(&self, ram: &[u8]) -> bool {
        !self.changed
            && self.words[..self.len]
                .iter()
                .all(|&(a, w)| word(ram, a) == w)
    }
}

// The live game and the compact copy at each ply can be siblings.
// A weak reference lets either reuse the last saved pages, while each
// snapshot owns the exact data it needs, including the hash table.
type PageList = Vec<Arc<[u8]>>;
#[derive(Clone, Default)]
pub(crate) struct Pages {
    saved: Arc<PageList>,
    last: Arc<Mutex<Weak<PageList>>>,
}
impl Pages {
    pub(crate) fn save(&mut self, ram: &mut Vec<u8>) {
        if ram.is_empty() {
            return;
        }
        let mut last = self.last.lock().expect("ARM page history");
        let previous = last.upgrade();
        let base = previous.as_ref().unwrap_or(&self.saved);
        let (pages, rest) = ram.as_chunks::<1024>();
        assert!(rest.is_empty());
        self.saved = Arc::new(
            pages
                .iter()
                .enumerate()
                .map(|(i, page)| match base.get(i) {
                    Some(shared) if **shared == page[..] => shared.clone(),
                    _ => Arc::from(&page[..]),
                })
                .collect(),
        );
        *last = Arc::downgrade(&self.saved);
        *ram = Vec::new();
    }
    pub(crate) fn restore(&self, ram: &mut Vec<u8>) {
        ram.reserve_exact(self.saved.len() * 1024);
        for p in self.saved.iter() {
            ram.extend_from_slice(p);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[derive(Clone)]
    struct Pins;
    impl Port for Pins {
        fn read(&mut self, _: u32) -> u32 {
            0
        }
        fn write(&mut self, _: u32, _: u32, _: u32) {}
    }
    fn cpu() -> Core<Pins> {
        let mut cpu = Core::new(Board::Saitek, Arc::from([]), Pins);
        cpu.overlay = false;
        cpu
    }

    #[cfg(feature = "arm-jit")]
    #[test]
    fn serial_scan_matches_bus_order_flags_and_slice_boundaries() {
        #[derive(Clone, Debug, Default, PartialEq, Eq)]
        struct Serial(Vec<(u32, u32)>);
        impl Port for Serial {
            fn read(&mut self, a: u32) -> u32 {
                self.0.push((a, 0));
                0x80 | (self.0.len() as u32 & 1)
            }
            fn write(&mut self, a: u32, x: u32, mask: u32) {
                assert_eq!(mask, !0);
                self.0.push((a, x));
            }
        }
        let code: [u32; 7] = [
            0xe582_3000, // STR r3,[r2]
            0xe592_4000, // LDR r4,[r2]
            0xe314_0001, // TST r4,#1
            0xe582_5000, // STR r5,[r2]
            0x1746_7008, // STRBNE r7,[r6,-r8]
            0xe258_8001, // SUBS r8,r8,#1
            0x1aff_fff8, // BNE loop
        ];
        let mut c = Core::new(
            Board::Tasc30,
            Arc::from(bytemuck::bytes_of(&code)),
            Serial::default(),
        );
        c.overlay = false;
        c.fiq = true;
        c.regs.pc = ROM;
        c.regs.r[2..8].copy_from_slice(&[0x0100_0000, N, 0, 0, 0x104, 0x1234]);
        for (count, budget, iterations) in [
            (2, 97, 0),
            (2, 98, 1),
            (2, 188, 1),
            (2, 189, 2),
            (3, 300, 3),
            (0, 98, 1),
            (N, 98, 1),
        ] {
            c.regs.r[8] = count;
            let mut reference = c.clone();
            let mut fast = c.clone();
            let clocks = (0..iterations * 7)
                .map(|_| reference.step().expect("serial scan"))
                .sum::<u32>();
            assert_eq!(fast.scan_loop(budget), clocks);
            assert_eq!(fast.regs, reference.regs);
            assert_eq!(fast.fiq, reference.fiq);
            assert_eq!(fast.io, reference.io);
            let is_same = fast.ram == reference.ram;
            assert!(is_same, "another RAM");
        }
        c.regs.r[2] += 4;
        assert_eq!(c.scan_loop(1000), 0);
        c.regs.r[2] -= 4;
        Arc::make_mut(&mut c.rom)[24] ^= 1;
        assert_eq!(c.scan_loop(1000), 0);
        assert!(c.io.0.is_empty());
    }

    #[test]
    fn tasc_ram_above_512k_is_only_present_on_the_r40() {
        for (board, upper) in [(Board::Tasc30, 0), (Board::Tasc40, 42)] {
            let mut c = Core::new(board, Arc::from([0; 8]), Pins);
            c.read(0x0100_0000, &mut 0);
            for (addr, value) in [
                (0, 1),
                (0x7fffc, 2),
                (0x80000, 42),
                (0xffffc, 42),
                (0x100000, 3),
            ] {
                c.write(addr, value, false);
            }
            assert_eq!(c.read(0, &mut 0), 1);
            assert_eq!(c.read(0x7fffc, &mut 0), 2);
            assert_eq!(c.read(0x80000, &mut 0), upper);
            assert_eq!(c.read(0xffffc, &mut 0), upper);
            assert_eq!(c.read(0x100000, &mut 0), 0);
        }
    }

    #[test]
    fn fiq_banks_and_subs_return_to_user() {
        let mut c = cpu();
        c.regs.set_psr(C);
        c.regs.pc = 0x40;
        c.regs.r[8] = 42;
        c.regs.r[13] = 0x900;
        c.regs.status(C | 3 | F);
        assert_eq!(c.regs.r[15], C);
        c.write(0x1c, 0xe25e_f004, false); // SUBS pc,lr,#4
        c.fiq = true;
        assert_eq!(c.run(3).unwrap(), 3);
        assert_eq!(
            (c.regs.pc, c.regs.r[8], c.regs.r[13], c.regs.r[14]),
            (0x1c, 0, 0, C | 0x44)
        );
        c.regs.r[8] = 99;
        c.step().unwrap();
        assert_eq!(
            (c.regs.pc, c.regs.r[8], c.regs.r[13], c.regs.r[15]),
            (0x40, 42, 0x900, C)
        );
        c.regs.exception(0x1c, 0x0c00_0001);
        assert_eq!(c.regs.r[8], 99);
    }

    #[test]
    fn supervisor_pop_updates_the_supervisor_stack_before_return() {
        let mut c = cpu();
        c.regs.r[13] = 0x100;
        c.regs.banks[0][5] = 0x400;
        c.write(0, 0xe8fd_8001, false); // LDMIA sp!,{r0,pc}^
        c.write(0x100, 42, false);
        c.write(0x104, C | 0x80, false);
        assert_eq!(c.step().expect("LDM"), 6);
        assert_eq!(c.regs.r[0], 42);
        assert_eq!((c.regs.pc, c.regs.r[15]), (0x80, C));
        assert_eq!(c.regs.r[13], 0x400);
        assert_eq!(c.regs.banks[3][5], 0x108);
    }

    #[test]
    fn barrel_shift_boundaries_and_extend() {
        let mut r = Registers::default();
        r.r[0] = N | 1;
        r.r[15] = C;
        assert_eq!(r.operand(0x60), (N | 0x4000_0000, true)); // RRX
        assert_eq!(r.operand(0x20), (0, true)); // LSR #32
        assert_eq!(r.operand(0x110), (N | 1, true)); // LSL r1
        r.r[1] = 32;
        assert_eq!(r.operand(0x110), (0, true));
        assert_eq!(r.operand(0x170), (N | 1, true));
        r.r[1] = 33;
        assert_eq!(r.operand(0x110), (0, false));
        assert_eq!(r.operand(0x150), (u32::MAX, true));
    }

    #[test]
    fn overlay_prefetch_and_rotated_load() {
        let rom = [0x03a0_0001u32, 0xe3a0_002au32]
            .into_iter()
            .flat_map(u32::to_le_bytes)
            .collect();
        let mut c = Core::new(Board::Saitek, rom, Pins);
        assert_eq!(c.step().unwrap(), 8); // MOVEQ skipped
        assert_eq!(c.regs.r[0], 0);
        c.regs.pc = 0;
        c.read(0x1800000, &mut 0);
        c.regs.pc = 4;
        assert_eq!(c.step().unwrap(), 8);
        assert_eq!(c.regs.r[0], 42);
        c.write(8, 0xe591_2001, false); // LDR r2,[r1,#1]
        c.regs.r[1] = 0x100;
        c.write(0x100, 0x1234_5678, false);
        assert_eq!(c.step().unwrap(), 3);
        assert_eq!(c.regs.r[2], 0x7812_3456);
    }

    #[test]
    fn takeback_pages_share_only_unchanged_data() {
        let mut c = cpu();
        let mut saved = c.clone();
        saved.compact();
        c.write(0, 12, true);
        c.compact();
        assert!(!Arc::ptr_eq(&c.history.saved[0], &saved.history.saved[0]));
        assert!(Arc::ptr_eq(&c.history.saved[1], &saved.history.saved[1]));
        assert_eq!(saved.history.saved[0][0], 0);
    }

    #[cfg(feature = "arm-jit")]
    #[test]
    fn poll_requires_same_registers_and_memory() {
        let mut c = cpu();
        c.write(0, 0xe581_0000, false); // STR r0,[r1]
        c.write(4, 0xeaff_fffd, false); // B 0
        c.regs.r[0] = 42;
        c.regs.r[1] = 0x200;
        assert_eq!(c.poll(102).unwrap(), 5);
        assert_eq!(word(&c.ram, 0x200), 42);
        assert_eq!(c.poll(102).unwrap(), 100);
        c.regs.r[1] = 0x01000000;
        assert_eq!(c.poll(102).unwrap(), 2);
    }
}
