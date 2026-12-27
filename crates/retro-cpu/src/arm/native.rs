//! What runs the ARM's program in the interpreter's place: its translated code, and two loops that
//! would leave that code at every turn.

use super::{Core, N, Port, ROM, jit, word};
use crate::{Accelerator, Halt};

/// The same machine, which the interpreter runs alone: compared after each run.
#[cfg(feature = "arm-jit-check")]
type Reference<P> = Option<Box<Core<P>>>;
#[cfg(not(feature = "arm-jit-check"))]
type Reference<P> = std::marker::PhantomData<P>;

/// What is kept between two runs.
#[derive(Clone)]
pub(super) struct Cache<P> {
    pub(super) code: jit::Cache,
    journal: Option<Journal>,
    pub(super) reference: Reference<P>,
}

impl<P> Default for Cache<P> {
    fn default() -> Self {
        Self {
            code: jit::Cache::default(),
            journal: None,
            reference: Reference::default(),
        }
    }
}

impl<P> Cache<P> {
    /// Before a store to the word at `address`, in the RAM or not.
    #[inline(always)]
    pub(super) fn storing(&mut self, ram: &[u8], address: u32) {
        if let Some(journal) = &mut self.journal {
            journal.record(ram, address);
        }
    }

    /// The store changes the RAM.
    #[inline(always)]
    pub(super) fn stored(&mut self, address: u32) {
        self.code.invalidate(address);
    }

    pub(super) fn park(&mut self) {
        self.code.park();
        self.reference = Reference::default();
    }

    pub(super) fn resume(&mut self) {
        self.code.resume();
    }
}

/// One run.
pub(super) struct Native<P> {
    /// How many more loops to look for.
    probes: u32,
    reference: Reference<P>,
}

impl<P: Port> Accelerator<Core<P>, ()> for Native<P> {
    fn start(cpu: &mut Core<P>, (): &mut ()) -> Self {
        let reference = std::mem::take(&mut cpu.native.reference);
        #[cfg(feature = "arm-jit-check")]
        let reference = {
            let mut same = reference.unwrap_or_else(|| Box::new(cpu.clone()));
            same.fiq = cpu.fiq;
            same.io = cpu.io.clone();
            Some(same)
        };
        Self {
            probes: 5,
            reference,
        }
    }

    #[inline(always)]
    fn try_run(&mut self, cpu: &mut Core<P>, (): &mut (), budget: u32) -> Result<u32, Halt> {
        if cpu.overlay || cpu.prefetched.is_some() || crate::rv32::INSTALL.get().is_none() {
            return Ok(0);
        }
        let mut n = cpu.native(budget);
        if cpu.board.is_tasc() && cpu.regs.pc >= ROM && n < budget {
            n += cpu.scan_loop(budget - n);
        }
        if self.probes > 0
            && n + 256 < budget
            && !cpu.fiq
            && word(&cpu.ram, cpu.regs.pc) >> 24 == 0xef
        {
            self.probes -= 1;
            n += cpu.poll(budget - n)?;
        }
        #[cfg(feature = "arm-jit-check")]
        if let Some(reference) = &mut self.reference {
            let start = reference.regs.pc;
            let mut spent = 0;
            while spent < n {
                spent += reference.step()?;
            }
            assert_eq!(spent, n, "ARM clocks at {start:#x}");
            assert_eq!(cpu.regs, reference.regs, "ARM registers at {start:#x}");
        }
        Ok(n)
    }
}

/// What the reference is told, to stay beside the machine.
#[cfg(feature = "arm-jit-check")]
impl<P: Port> Native<P> {
    pub(super) fn interrupted(&mut self) {
        if let Some(reference) = &mut self.reference {
            reference.regs.exception(0x1c, 0x0c00_0001);
        }
    }

    pub(super) fn stepped(&mut self) -> Result<(), Halt> {
        self.reference.as_mut().map_or(Ok(0), |same| same.step())?;
        Ok(())
    }

    pub(super) fn finish(self, cpu: &mut Core<P>, clocks: u32) {
        if let Some(reference) = &self.reference {
            assert_eq!(cpu.regs, reference.regs);
            if clocks >= 1024 {
                assert!(cpu.ram == reference.ram, "RAM mismatch after ARM slice");
            }
            assert_eq!(cpu.io.latch(), reference.io.latch());
            assert_eq!(cpu.fiq, reference.fiq);
        }
        cpu.native.reference = self.reference;
    }
}

impl<P: Port> Core<P> {
    // The SB30 shifts one bit per iteration. Three separate MMIO exits
    // per bit otherwise spill and reload the entire native register file.
    // Match the instructions in immutable ROM, independent of their PC.
    pub(super) fn scan_loop(&mut self, budget: u32) -> u32 {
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
    pub(super) fn poll(&mut self, budget: u32) -> Result<u32, Halt> {
        let before = self.regs.clone();
        let mut spent = 0;
        self.native.journal = Some(Journal::default());
        for _ in 0..160 {
            spent += match self.step() {
                Ok(cost) => cost,
                Err(err) => {
                    self.native.journal = None;
                    return Err(err);
                }
            };
            if spent >= budget
                || self.regs.pc == before.pc
                || self
                    .native
                    .journal
                    .as_ref()
                    .expect("the journal is kept until the poll ends")
                    .changed
            {
                break;
            }
        }
        let journal = self
            .native
            .journal
            .take()
            .expect("the journal is kept until the poll ends");
        if spent < budget && self.regs == before && journal.unchanged(&self.ram) {
            spent *= budget / spent;
        }
        Ok(spent)
    }
}

/// The words that a loop stores to, as they were.
#[derive(Clone, Default)]
struct Journal {
    words: [(u32, u32); 32],
    len: usize,
    changed: bool,
}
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
