//! Hitachi H8/300, original 16-bit address space. Instruction encodings, timings and
//! peripheral maps follow MAME's H8 core (Olivier Galibert and hap, BSD-3-Clause).
//! Time here is in system clocks, after the crystal divider on the 325 family.

use super::Halt;
use super::h8_flags::I;
#[cfg(feature = "h8-jit")]
pub(super) use exec::{DECODE, Op};
#[cfg(feature = "h8-jit-check")]
pub use jit::check_opcodes;
use std::sync::Arc;

mod exec;

#[cfg(feature = "h8-jit")]
mod jit;
mod peripherals;

#[derive(Clone, Copy, Debug)]
pub enum Part {
    H8323,
    H8325,
    H83256,
    H83212,
    H83214,
    H83216,
}

/// Pins and external memory. Input pins float high. Port numbers start at one.
pub trait Board {
    /// Plain external RAM visible at 0x8000 until the next board access.
    /// CPU internal RAM and peripherals still take priority.
    #[cfg(feature = "h8-jit")]
    fn ram_window(&mut self) -> Option<&mut [u8; 32768]> {
        None
    }
    /// Shorter contiguous banks can expose only the bytes actually mapped.
    #[cfg(feature = "h8-jit")]
    fn mapped_ram(&mut self) -> Option<&mut [u8]> {
        self.ram_window().map(|b| &mut b[..])
    }
    /// Stable external inputs for P5, P6 and P7 until the next port write.
    #[cfg(feature = "h8-jit")]
    fn input_pins(&self) -> Option<[u8; 3]> {
        None
    }
    fn read_port(&mut self, _now: u64, _port: u8) -> u8 {
        0xff
    }
    fn write_port(&mut self, _now: u64, _port: u8, _value: u8, _mask: u8) {}
    fn read(&mut self, _now: u64, _address: u16) -> u8 {
        0xff
    }
    fn write(&mut self, _now: u64, _address: u16, _value: u8) {}
}

#[derive(Clone, Debug)]
pub struct Core<B> {
    pub board: B,
    pub cpu: Cpu,
    clock: u32,
}

impl<B: Board> Core<B> {
    /// The board supplies an uncompressed program ROM, in big-endian byte order.
    pub fn new(part: Part, rom: &[u8], clock: u32, board: B) -> Self {
        Self {
            board,
            cpu: Cpu::new(part, rom),
            clock,
        }
    }
    pub fn cycles(&self) -> u64 {
        self.cpu.now()
    }
    pub fn seconds(&self) -> f64 {
        self.cycles() as f64 / f64::from(self.clock)
    }
    pub fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.cpu.run(
            &mut self.board,
            (seconds * f64::from(self.clock)) as u64,
            stop,
        )
    }
    /// Short slices scheduled by a host CPU which polls the stop flag.
    pub(crate) fn run_until(&mut self, end: u64) -> Result<(), Halt> {
        let now = self.cycles();
        if end <= now {
            return Ok(());
        }
        self.cpu.run(&mut self.board, end - now, &|| false)
    }
    /// Drive an external IRQ input (active low on the pins).
    pub fn irq(&mut self, line: u8, active: bool) {
        self.cpu.irq(line, active);
    }
    pub fn ram_mut(&mut self) -> &mut [u8] {
        &mut self.cpu.ram
    }
    pub fn ram(&self) -> &[u8] {
        &self.cpu.ram
    }
}

#[derive(Clone, Debug)]
pub struct Cpu {
    pub pc: u16,
    pub r: [u16; 8],
    pub ccr: u8,
    // Convert the mask ROM once so that each aligned instruction fetch
    // becomes a native halfword load. Byte data reads still use H8 byte order.
    rom: Arc<[u16]>,
    #[cfg(feature = "h8-jit")]
    native: jit::Cache,
    ram: Box<[u8]>,
    io: [u8; 128],
    newer: bool,
    base: u64,
    elapsed: u32,
    sleep: bool,
    pending: u64,
    lines: u8,
    last: u32,
    next: u32,
    defer: bool,
}

impl Cpu {
    fn new(part: Part, rom: &[u8]) -> Self {
        let size = match part {
            Part::H8323 | Part::H83212 => 512,
            Part::H8325 | Part::H83214 => 1024,
            _ => 2048,
        };
        let newer = matches!(part, Part::H83212 | Part::H83214 | Part::H83216);
        Self {
            pc: u16::from_be_bytes([rom[0], rom[1]]),
            r: [0; 8],
            #[cfg(feature = "h8-jit")]
            native: Default::default(),
            ccr: I,
            rom: rom
                .as_chunks::<2>()
                .0
                .iter()
                .map(|&bytes| u16::from_be_bytes(bytes))
                .collect(),
            ram: vec![0; size].into_boxed_slice(),
            io: peripherals::reset(newer),
            newer,
            base: 0,
            elapsed: 0,
            sleep: false,
            pending: 0,
            lines: 0,
            last: 0,
            next: 0,
            defer: false,
        }
    }
    fn now(&self) -> u64 {
        self.base + u64::from(self.elapsed)
    }
    fn run(&mut self, b: &mut dyn Board, cycles: u64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        // Keep the host's 64-bit clock outside the RV32 instruction loop.
        // Timers use the low 32 bits and wrap safely between updates.
        let end = self.now() + cycles;
        #[cfg(feature = "h8-jit")]
        let native = self
            .native
            .get(self, || b.mapped_ram().map_or(32768, |w| w.len()));
        while self.now() < end {
            if stop() {
                return Err(Halt::Stopped);
            }

            self.base = self.now();
            self.elapsed = 0;
            let limit = (end - self.base).min(16384) as u32;
            while self.elapsed < limit {
                self.sync();
                self.next = self.next.min(limit);
                if !self.defer
                    && self.pending != 0
                    && (self.ccr & I == 0 || self.pending & (1 << 3) != 0)
                {
                    let vector = self.pending.trailing_zeros();
                    self.pending &= !(1 << vector);
                    self.level_irq();
                    self.sleep = false;
                    self.push(b, self.pc);
                    self.push(b, u16::from(self.ccr) * 257);
                    self.ccr |= I;
                    self.pc = self.word(b, vector as u16 * 2);
                    self.elapsed += 12;
                } else if self.sleep {
                    self.elapsed = self.next;
                } else {
                    // A change to CCR takes effect for interrupts after one more
                    // instruction. An I/O write can shorten this slice.
                    if self.defer {
                        self.defer = false;
                        self.next = self.elapsed + 1;
                    }
                    // Keep the running count in a register across the decoder.
                    // Publish it after each step for timestamped peripheral accesses.
                    let mut elapsed = self.elapsed;
                    while elapsed < self.next {
                        #[cfg(feature = "h8-jit")]
                        if let Some(code) = native.as_deref()
                            && self.pc & 1 == 0
                            && usize::from(self.pc >> 1) < self.rom.len()
                            && self.io[0x44] & 1 != 0
                        {
                            let pins = b.input_pins();
                            jit::enter(self, code, b.mapped_ram(), pins);
                            elapsed = self.elapsed;
                            if elapsed >= self.next {
                                break;
                            }
                            // Stopped before an unsupported instruction, I/O,
                            // external memory, or an unlinked target.
                        }
                        elapsed += self.step(b)?;
                        self.elapsed = elapsed;
                    }
                }
            }
        }
        Ok(())
    }
    // RAM ends just below the register page. Lower addresses wrap to
    // large indices, so a single unsigned bounds check covers both ends.
    fn ram_index(&self, a: u16) -> usize {
        (usize::from(a) + self.ram.len()).wrapping_sub(0xff80)
    }
    #[inline(always)]
    fn read(&mut self, b: &mut dyn Board, a: u16) -> u8 {
        if let Some(&v) = self.rom.get(usize::from(a >> 1)) {
            return (v >> ((!a & 1) * 8)) as u8;
        }
        if a >= 0xff80 {
            return self.read_io(b, a as usize & 127);
        }
        let i = self.ram_index(a);
        if i < self.ram.len() && self.io[0x44] & 1 != 0 {
            return self.ram[i];
        }
        b.read(self.now(), a)
    }
    #[inline(always)]
    fn write(&mut self, b: &mut dyn Board, a: u16, v: u8) {
        if a >= 0xff80 {
            self.write_io(b, a as usize & 127, v);
            return;
        }
        let i = self.ram_index(a);
        if i < self.ram.len() && self.io[0x44] & 1 != 0 {
            self.ram[i] = v;
        } else {
            b.write(self.now(), a, v);
        }
    }
    fn word(&mut self, b: &mut dyn Board, a: u16) -> u16 {
        if let Some(&v) = self.rom.get(usize::from(a >> 1)) {
            return v;
        }
        let i = self.ram_index(a);
        if let Some(v) = self.ram.as_chunks::<2>().0.get(i >> 1)
            && self.io[0x44] & 1 != 0
        {
            return u16::from_be_bytes(*v);
        }
        u16::from_be_bytes([self.read(b, a & !1), self.read(b, a | 1)])
    }
    fn store(&mut self, b: &mut dyn Board, a: u16, v: u16) {
        let i = self.ram_index(a);
        if let Some(bytes) = self.ram.as_chunks_mut::<2>().0.get_mut(i >> 1)
            && self.io[0x44] & 1 != 0
        {
            *bytes = v.to_be_bytes();
            return;
        }
        if a & !1 == 0xffaa && self.newer {
            self.watchdog_write(v);
            return;
        }
        self.write(b, a & !1, (v >> 8) as u8);
        self.write(b, a | 1, v as u8);
    }
    #[inline(always)]
    fn fetch(&mut self, b: &mut dyn Board) -> u16 {
        let a = self.pc & !1;
        self.pc = self.pc.wrapping_add(2);
        if let Some(&w) = self.rom.get(usize::from(a >> 1)) {
            w
        } else {
            self.word(b, a)
        }
    }
    fn push(&mut self, b: &mut dyn Board, value: u16) {
        self.r[7] = self.r[7].wrapping_sub(2);
        self.store(b, self.r[7], value);
    }
    fn pop(&mut self, b: &mut dyn Board) -> u16 {
        let a = self.r[7];
        self.r[7] = a.wrapping_add(2);
        self.word(b, a)
    }
}

#[cfg(test)]
mod tests;
