//! Fujitsu MB86930 integer unit and the chip selects wired on the Saitek
//! SPARC board. Fujitsu SPARClite User's Manual (1993), chapters 2–5.
//! Board wiring follows MAME devices/bus/saitek_osa/sparc.cpp (BSD-3-Clause, hap).

use super::Halt;
use history::History;
#[cfg(feature = "sparc-jit-check")]
pub use jit::check_arithmetic;
use std::sync::Arc;

mod exec;
mod history;

#[cfg(feature = "sparc-jit")]
mod jit;

pub(crate) trait Port: Clone + Eq + std::fmt::Debug {
    fn input(&self) -> u32;
    fn output(&mut self, data: u32);
    #[cfg(feature = "sparc-jit")]
    fn pins(&self) -> (u32, u32);
    #[cfg(feature = "sparc-jit")]
    fn finish(&mut self, output: u32, input: u32, events: u32);
}
const RAM: u32 = 0x01000000;
const SIZE: usize = 0x100000;
const ROM: usize = 0x40000;
// Effective cost of a non-cacheable ASI 4 transfer including bus turnaround.
// Calibrated against the three hosts: a shorter transaction can accept the
// same ACK twice on the 2.5 MHz Renaissance. Stores take one more clock.
const OSA_LOAD: u32 = 11;
const ET: u32 = 32;
const PS: u32 = 64;
const S: u32 = 128;
const C: u32 = 1 << 20;
const V: u32 = 2 << 20;
const Z: u32 = 4 << 20;
const N: u32 = 8 << 20;
const ICC: u32 = C | V | Z | N;

#[derive(Clone, Debug, PartialEq, Eq)]
struct Cpu {
    pc: u32,
    npc: u32,
    psr: u32,
    wim: u32,
    tbr: u32,
    y: u32,
    regs: [u32; 160],
}
impl Cpu {
    fn new() -> Self {
        Self {
            pc: 0,
            npc: 4,
            psr: 0x020000c0,
            wim: 0,
            tbr: 0,
            y: 0,
            regs: [0; 160],
        }
    }
    fn rotate(&mut self, window: u32) {
        let old = (self.psr & 7) as usize * 16;
        let new = window as usize * 16;
        // The ins of each window are the outs of its caller.
        let (regs, windows) = self.regs.split_at_mut(32);
        windows[old..old + 16].copy_from_slice(&regs[8..24]);
        let caller = (old + 16) % 128;
        windows[caller..caller + 8].copy_from_slice(&regs[24..]);
        regs[8..24].copy_from_slice(&windows[new..new + 16]);
        let caller = (new + 16) % 128;
        regs[24..].copy_from_slice(&windows[caller..caller + 8]);
        self.psr = (self.psr & !7) | window;
    }
    fn trap(&mut self, tt: u32) -> Result<u32, Halt> {
        if self.psr & ET == 0 {
            return Err(Halt::Crashed);
        }
        self.rotate(self.psr.wrapping_sub(1) & 7);
        self.regs[17] = self.pc;
        self.regs[18] = self.npc;
        self.psr = (self.psr & !(ET | PS)) | ((self.psr & S) >> 1) | S;
        self.tbr = (self.tbr & !0xfff) | (tt << 4);
        self.pc = self.tbr;
        self.npc = self.pc.wrapping_add(4);
        Ok(4)
    }
    fn condition(&self, cond: u32) -> bool {
        let p = self.psr;
        let lt = (p ^ (p << 2)) & N != 0;
        let yes = match cond & 7 {
            0 => false,
            1 => p & Z != 0,
            2 => lt || p & Z != 0,
            3 => lt,
            4 => p & (C | Z) != 0,
            5 => p & C != 0,
            6 => p & N != 0,
            _ => p & V != 0,
        };
        yes ^ (cond & 8 != 0)
    }
    fn flags(&mut self, value: u32, carry: bool, overflow: bool) {
        self.psr = (self.psr & !ICC)
            | ((value >> 8) & N)
            | (u32::from(value == 0) * Z)
            | (u32::from(carry) * C)
            | (u32::from(overflow) * V);
    }
}
#[derive(Clone)]
pub(crate) struct Core<P> {
    pub(crate) port: P,
    cpu: Cpu,
    cycles: u64,
    pub(crate) irq: bool,
    rom: Arc<[u32]>,
    ram: Box<[u32]>,
    history: History,
    control: [u32; 96],
    #[cfg(feature = "sparc-jit")]
    jit: jit::Cache,
    #[cfg(feature = "sparc-jit-check")]
    check: jit::Check,
}
impl<P: Port> Core<P> {
    pub(crate) fn new(chips: &[u8], mut port: P) -> Self {
        let lanes = ROM / 4;
        let rom = (0..lanes)
            .map(|i| {
                u32::from_be_bytes([
                    chips[i],
                    chips[i + lanes],
                    chips[i + 2 * lanes],
                    chips[i + 3 * lanes],
                ])
            })
            .collect();
        port.output(0x1c00);
        let mut control = [0; 96];
        control[0x80 / 4] = 8;
        Self {
            port,
            cpu: Cpu::new(),
            cycles: 0,
            irq: false,
            rom,
            ram: vec![0; SIZE / 4].into_boxed_slice(),
            history: History::default(),
            control,
            #[cfg(feature = "sparc-jit")]
            jit: Default::default(),
            #[cfg(feature = "sparc-jit-check")]
            check: Default::default(),
        }
    }
    pub(crate) fn compact(&mut self) {
        self.history.save(&mut self.ram);
        #[cfg(feature = "sparc-jit-check")]
        {
            self.check = Default::default();
        }
    }
    pub(crate) fn run_until(&mut self, end: u64) -> Result<(), Halt> {
        if self.ram.is_empty() {
            self.ram = self.history.resume();
        }
        let mut budget = end.saturating_sub(self.cycles) as i32;
        if budget == 0 {
            return Ok(());
        }
        while budget > 0 {
            if self.irq && self.cpu.psr & (ET | 0xf00) == ET {
                budget -= self.cpu.trap(0x11)? as i32;
                continue;
            }
            #[cfg(feature = "sparc-jit")]
            if self.cpu.pc.wrapping_sub(jit::BASE) < jit::TEXT && self.cpu.npc == self.cpu.pc + 4 {
                self.native(&mut budget)?;
                if budget <= 0 {
                    break;
                }
            }
            budget -= self.step()? as i32;
            #[cfg(feature = "bench-waits")]
            crate::follow::linked_step();
        }
        self.cycles = end + (-budget) as u64;
        Ok(())
    }
    // During the RAM probe CS2 also covers the low addresses of the
    // supervisor data space. Instruction fetches still come from CS0.
    fn word(&self, addr: u32, asi: u32) -> Result<u32, Halt> {
        let i = (addr >> 2) as usize;
        match asi {
            1 => self.control.get(i).copied().ok_or(Halt::Crashed),
            4 => Ok(self.port.input()),
            9 => Ok(self.rom[i & (ROM / 4 - 1)]),
            11 if addr < RAM && self.control[0x128 / 4] == 0x05800000 => {
                Ok(self.ram[i & (SIZE / 4 - 1)])
            }
            11 if addr < ROM as u32 => Ok(self.rom[i]),
            11 if addr.wrapping_sub(RAM) < SIZE as u32 => Ok(self.ram[i & (SIZE / 4 - 1)]),
            _ => Err(Halt::Crashed),
        }
    }
    fn store(&mut self, addr: u32, asi: u32, v: u32) -> Result<(), Halt> {
        let i = (addr >> 2) as usize;
        match asi {
            1 => *self.control.get_mut(i).ok_or(Halt::Crashed)? = v,
            4 => self.port.output(v),
            12 | 14 => (), // cache tag invalidation
            11 if addr.wrapping_sub(RAM) < SIZE as u32
                || (addr < RAM && self.control[0x128 / 4] == 0x05800000) =>
            {
                let offset = i & (SIZE / 4 - 1);
                #[cfg(feature = "sparc-jit")]
                self.jit.written(offset);
                #[cfg(feature = "sparc-jit-check")]
                self.check.write(offset, v);
                self.ram[offset] = v;
            }
            _ => return Err(Halt::Crashed),
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
