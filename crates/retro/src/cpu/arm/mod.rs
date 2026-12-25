//! ARM2 and ARM60 in 26-bit mode. R15 combines a pipelined PC with
//! NZCV, interrupt masks and the current register bank. Keep them separate
//! between instructions, including at the RV32 entry boundary. Written from ARM's documentation.

use super::Halt;
#[cfg(feature = "arm-jit-check")]
pub use jit::check_blocks;
#[cfg(all(test, feature = "jit-check"))]
pub(crate) use jit::check_bounds;
pub(crate) use pages::Pages;
use registers::Registers;
use std::sync::Arc;

mod exec;
mod pages;
mod registers;

#[cfg(feature = "arm-jit")]
mod jit;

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
            self.cache = Default::default();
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
            cache: Default::default(),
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
            j.record(&self.ram, a & !3)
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
            self.reference = None
        }
    }
    pub(crate) fn run(&mut self, clocks: u32) -> Result<u32, Halt> {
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
                        spent += reference.step()?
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
    fn poll(&mut self, budget: u32) -> Result<u32, Halt> {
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
            self.changed = true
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

#[cfg(test)]
mod tests;
