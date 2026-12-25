//! Fujitsu MB86930 integer unit and the chip selects wired on the Saitek
//! SPARC board. Fujitsu SPARClite User's Manual (1993), chapters 2–5.
//! Board wiring follows MAME devices/bus/saitek_osa/sparc.cpp (BSD-3-Clause, hap).
use std::sync::{Arc, Mutex};

#[cfg(feature = "sparc-jit")]
mod jit;
use crate::follow::Halt;
#[cfg(feature = "sparc-jit-check")]
pub use jit::check_arithmetic;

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

// Revision 518 on the 1 MiB board uses the upper 768 KiB for
// transposition tables. As on the 68k tournament machines, takeback
// keeps recent table entries. Only changed pages of program and game
// state need a new copy. The running CPU always sees contiguous RAM.
const STATE: usize = 0x40000 / 4;
const PAGE: usize = 128;
#[derive(Clone, Default)]
struct History {
    pages: Vec<Arc<[u32]>>,
    pool: Arc<Mutex<Box<[u32]>>>,
}
impl History {
    fn save(&mut self, ram: &mut Box<[u32]>) {
        if ram.is_empty() {
            return;
        }
        for (i, page) in ram[..STATE]
            .as_chunks::<PAGE>()
            .0
            .iter()
            .map(<[u32; 128]>::as_slice)
            .enumerate()
        {
            if i >= self.pages.len() {
                self.pages.push(Arc::from(page));
            } else if &*self.pages[i] != page {
                self.pages[i] = Arc::from(page);
            }
        }
        *self.pool.lock().expect("SPARC table") = std::mem::take(ram);
    }
    fn resume(&self) -> Box<[u32]> {
        let mut ram = std::mem::take(&mut *self.pool.lock().expect("SPARC table"));
        if ram.is_empty() {
            ram = vec![0; SIZE / 4].into_boxed_slice();
        }
        for (dest, page) in ram.as_chunks_mut::<PAGE>().0.iter_mut().zip(&self.pages) {
            dest.copy_from_slice(page);
        }
        ram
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
    fn memory(&mut self, w: u32, op: u32, addr: u32, d: usize) -> Result<u32, Halt> {
        let asi = if op & 16 != 0 { (w >> 5) & 255 } else { 11 };
        let width = if op & 15 == 15 {
            4
        } else {
            match op & 3 {
                0 => 4,
                1 => 1,
                2 => 2,
                _ => 8,
            }
        };
        if addr & (width - 1) != 0 {
            return self.cpu.trap(7);
        }
        let shift = (3 - (addr & 3)) * 8;
        let mut clocks = if asi == 4 {
            OSA_LOAD
        } else if addr < RAM {
            4
        } else {
            2
        };
        match op & !16 {
            0..=3 | 9 | 10 => {
                let x = self.word(addr, asi)?;
                let v = match op & 15 {
                    1 => x >> shift & 255,
                    2 => x >> (shift - 8) & 65535,
                    9 => (x >> shift) as i8 as u32,
                    10 => (x >> (shift - 8)) as i16 as u32,
                    3 => {
                        self.cpu.regs[d | 1] = self.word(addr + 4, asi)?;
                        clocks += 1;
                        x
                    }
                    _ => x,
                };
                if d != 0 {
                    self.cpu.regs[d] = v;
                }
            }
            15 => {
                let old = self.word(addr, asi)?;
                self.store(addr, asi, self.cpu.regs[d])?;
                if d != 0 {
                    self.cpu.regs[d] = old;
                }
                clocks += 2;
            }
            4..=7 => {
                let x = self.cpu.regs[d];
                let v = match op & 3 {
                    1 => (self.word(addr, asi)? & !(255 << shift)) | ((x & 255) << shift),
                    2 => {
                        (self.word(addr, asi)? & !(65535 << (shift - 8)))
                            | ((x & 65535) << (shift - 8))
                    }
                    3 => {
                        self.store(addr + 4, asi, self.cpu.regs[d | 1])?;
                        clocks += 1;
                        x
                    }
                    _ => x,
                };
                self.store(addr, asi, v)?;
                clocks += 1;
            }
            _ => return Err(Halt::Crashed),
        }
        self.cpu.pc = self.cpu.npc;
        self.cpu.npc = self.cpu.npc.wrapping_add(4);
        Ok(clocks)
    }
    #[expect(clippy::too_many_lines, reason = "one arm for each group of opcodes")]
    fn step(&mut self) -> Result<u32, Halt> {
        let c = &mut self.cpu;
        let pc = c.pc;
        if pc & 3 != 0 {
            return c.trap(7);
        }
        let (w, extra) = if pc.wrapping_sub(RAM) < SIZE as u32 {
            (self.ram[((pc - RAM) / 4) as usize], 0)
        } else if pc < ROM as u32 {
            (self.rom[(pc / 4) as usize], 3)
        } else {
            return Err(Halt::Crashed);
        };
        let d = ((w >> 25) & 31) as usize;
        let mut next = c.npc.wrapping_add(4);
        let mut clocks = 1 + extra;
        match w >> 30 {
            0 => match w >> 22 & 7 {
                4 => {
                    if d != 0 {
                        c.regs[d] = w << 10;
                    }
                }
                2 => {
                    let take = c.condition(w >> 25);
                    if take {
                        next = pc.wrapping_add(((w << 10) as i32 >> 8) as u32);
                    }
                    if d & 16 != 0 && (!take || d & 15 == 8) {
                        c.pc = next;
                        c.npc = next.wrapping_add(4);
                        return Ok(clocks + 1);
                    }
                }
                _ => return Err(Halt::Crashed),
            },
            1 => {
                c.regs[15] = pc;
                next = pc.wrapping_add(w << 2);
            }
            _ => {
                let op = (w >> 19) & 63;
                let a = c.regs[(w as usize >> 14) & 31];
                let b = if w & 8192 != 0 {
                    ((w as i32) << 19 >> 19) as u32
                } else {
                    c.regs[w as usize & 31]
                };
                let sum = a.wrapping_add(b);
                if w >> 30 == 3 {
                    return self.memory(w, op, sum, d).map(|n| n + extra);
                }
                let mut carry = false;
                let mut overflow = false;
                let result = match op {
                    29 => {
                        let neg = c.condition(3);
                        let high = c.y >> 31 != 0;
                        let x = (c.y << 1) | (a >> 31);
                        let (r, out) = if neg {
                            x.overflowing_add(b)
                        } else {
                            let (v, borrow) = x.overflowing_sub(b);
                            (v, !borrow)
                        };
                        let minus = neg && !high || !out && (neg || !high);
                        c.flags(r, !minus, minus ^ (r >> 31 != 0));
                        if neg != high {
                            c.psr &= !Z;
                        }
                        c.y = r;
                        (a << 1) | u32::from(!minus)
                    }
                    0 | 8 | 16 | 24 => {
                        let x = u32::from(op & 8 != 0 && c.psr & C != 0);
                        let v = sum.wrapping_add(x);
                        carry = v < a || (v == a && x != 0);
                        overflow = (!(a ^ b) & (a ^ v)) >> 31 != 0;
                        v
                    }
                    4 | 12 | 20 | 28 => {
                        let x = u32::from(op & 8 != 0 && c.psr & C != 0);
                        let v = a.wrapping_sub(b).wrapping_sub(x);
                        carry = a < b || (a == b && x != 0);
                        overflow = ((a ^ b) & (a ^ v)) >> 31 != 0;
                        v
                    }
                    1 | 17 => a & b,
                    2 | 18 => a | b,
                    3 | 19 => a ^ b,
                    5 | 21 => a & !b,
                    6 | 22 => a | !b,
                    7 | 23 => !(a ^ b),
                    10 | 11 | 26 | 27 => {
                        let p = if op & 1 == 0 {
                            u64::from(a) * u64::from(b)
                        } else {
                            (i64::from(a as i32) * i64::from(b as i32)) as u64
                        };
                        c.y = (p >> 32) as u32;
                        clocks += if b <= 255 {
                            1
                        } else if b <= 65535 {
                            2
                        } else {
                            4
                        };
                        p as u32
                    }
                    36 => {
                        let x = (a >> 1) | u32::from(c.condition(3)) << 31;
                        let y = if c.y & 1 == 0 { 0 } else { b };
                        c.y = (a << 31) | (c.y >> 1);
                        let v = x.wrapping_add(y);
                        c.flags(v, v < x, (!(x ^ y) & (x ^ v)) >> 31 != 0);
                        v
                    }
                    44 => {
                        let v = a ^ ((b as i32 >> 1) as u32);
                        if v == 0 { 63 } else { v.leading_zeros() }
                    }
                    37 => a.wrapping_shl(b),
                    38 => a.wrapping_shr(b),
                    39 => (a as i32).wrapping_shr(b) as u32,
                    40 => c.y,
                    41 => c.psr,
                    42 => c.wim,
                    43 => c.tbr,
                    48 => {
                        c.y = a ^ b;
                        0
                    }
                    49 => {
                        let p = a ^ b;
                        c.rotate(p & 7);
                        c.psr = 0x02000000 | (p & 0x00f03fe7);
                        0
                    }
                    50 => {
                        c.wim = (a ^ b) & 255;
                        0
                    }
                    51 => {
                        c.tbr = (a ^ b) & !0xfff;
                        0
                    }
                    56 => {
                        next = sum;
                        clocks += 1;
                        pc
                    }
                    57 | 60 | 61 => {
                        let window = (if op == 60 {
                            c.psr.wrapping_sub(1)
                        } else {
                            c.psr + 1
                        }) & 7;
                        if c.wim & (1 << window) != 0 {
                            return c.trap(if op == 60 { 5 } else { 6 });
                        }
                        c.rotate(window);
                        if op == 57 {
                            next = sum;
                            c.psr = (c.psr & !S) | ((c.psr & PS) << 1) | ET;
                        }
                        sum
                    }
                    _ => return Err(Halt::Crashed),
                };
                if (16..32).contains(&op) && op != 29 {
                    c.flags(result, carry, overflow);
                }
                if d != 0 && !(48..=51).contains(&op) {
                    c.regs[d] = result;
                }
            }
        }
        c.pc = c.npc;
        c.npc = next;
        Ok(clocks)
    }
}

#[cfg(test)]
mod tests {
    mod conformance;

    use super::*;
    #[derive(Debug, Default, Clone, PartialEq, Eq)]
    struct Pins(u32);
    impl Port for Pins {
        fn input(&self) -> u32 {
            self.0
        }
        fn output(&mut self, data: u32) {
            self.0 = data;
        }
        #[cfg(feature = "sparc-jit")]
        fn pins(&self) -> (u32, u32) {
            (0, 0)
        }
        #[cfg(feature = "sparc-jit")]
        fn finish(&mut self, data: u32, _: u32, _: u32) {
            self.0 = data;
        }
    }
    fn program(words: &[u32]) -> Core<Pins> {
        let mut chips = vec![0; ROM];
        for (i, w) in words.iter().enumerate() {
            for (lane, b) in w.to_be_bytes().into_iter().enumerate() {
                chips[lane * ROM / 4 + i] = b;
            }
        }
        Core::new(&chips, Pins::default())
    }
    #[test]
    fn branches_execute_or_annul_the_slot_and_never_change_g0() {
        // BA, then BA,a. The second delay slot must not overwrite g1.
        let mut core = program(&[0x10800002, 0x82102001, 0x30800002, 0x82102002, 0x80102003]);
        assert_eq!(core.rom[0], 0x10800002);
        core.step().expect("BA");
        assert_eq!((core.cpu.pc, core.cpu.npc), (4, 8));
        core.step().expect("delay");
        core.step().expect("BA,a");
        assert_eq!(core.cpu.pc, 16);
        core.step().expect("write g0");
        assert_eq!(&core.cpu.regs[..2], &[0, 1]);
        let mut c = program(&[0x22800003, 0x82102001, 0x01000000, 0x01000000]);
        c.step().expect("untaken BE,a");
        assert_eq!(c.cpu.pc, 8);
    }

    #[test]
    fn windows_overlap_across_wrap_and_traps_save_both_pcs() {
        let mut c = Cpu::new();
        c.regs[8] = 42;
        c.regs[17] = 10;
        c.rotate(7);
        assert_eq!(c.regs[24], 42);
        c.regs[24] = 77;
        c.rotate(0);
        assert_eq!((c.regs[8], c.regs[17]), (77, 10));
        c.psr |= ET;
        c.npc = 0x44;
        c.tbr = RAM;
        c.trap(0x11).expect("IRQ1");
        assert_eq!((c.pc, c.npc), (RAM + 0x110, RAM + 0x114));
        assert_eq!((c.regs[17], c.regs[18]), (0, 0x44));
        assert_eq!(c.psr & ET, 0);
        assert_eq!(c.trap(0x11), Err(Halt::Crashed));
    }
    #[test]
    fn arithmetic_sets_borrow_and_signed_overflow() {
        let mut core = program(&[0x80a06001, 0x80806001]);
        core.step().expect("cmp g1,1");
        assert_eq!(core.cpu.psr & ICC, N | C);
        core.cpu.regs[1] = 0x7fffffff;
        core.step().expect("addcc g1,1,g0");
        assert_eq!(core.cpu.psr & ICC, N | V);
        assert!(!core.cpu.condition(3));
    }

    #[test]
    fn big_endian_memory_and_atomic_swap() {
        let mut c = program(&[]);
        c.store(RAM, 11, 0x80ab5678).expect("word");
        c.memory(0, 9, RAM, 1).expect("signed byte");
        c.memory(0, 2, RAM + 2, 2).expect("halfword");
        assert_eq!(&c.cpu.regs[1..3], &[0xffffff80, 0x5678]);
        c.memory(0, 5, RAM + 1, 2).expect("byte store");
        c.memory(0, 15, RAM, 1).expect("swap");
        assert_eq!(c.cpu.regs[1], 0x80785678);
        assert_eq!(c.ram[0], 0xffffff80);
        assert_eq!(c.memory(0, 0, RAM + 1, 3), Err(Halt::Crashed));
        assert_eq!(c.store(RAM + SIZE as u32, 11, 0), Err(Halt::Crashed));
    }

    #[test]
    fn takeback_restores_changed_pages_and_keeps_recent_hash_entries() {
        let mut c = program(&[]);
        c.ram[0] = 1;
        c.compact();
        let initial = c.clone();
        c.run_until(0).expect("restore");
        c.ram[0] = 2;
        c.ram[STATE] = 3;
        c.compact();
        assert!(c.ram.is_empty());
        assert!(!Arc::ptr_eq(&c.history.pages[0], &initial.history.pages[0]));
        assert!(Arc::ptr_eq(&c.history.pages[1], &initial.history.pages[1]));
        let ram = initial.history.resume();
        assert_eq!((ram[0], ram[STATE]), (1, 3));
    }
}
