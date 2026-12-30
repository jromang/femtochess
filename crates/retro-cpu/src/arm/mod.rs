//! ARM2 and ARM60 in 26-bit mode. R15 combines a pipelined PC with
//! NZCV, interrupt masks and the current register bank. Keep them separate
//! between instructions, including at the RV32 entry boundary. Written from ARM's documentation.

#[cfg(not(feature = "arm-jit"))]
use super::interpreted::Interpreted as Native;
use super::{Accelerator, Halt};
#[cfg(not(feature = "arm-jit"))]
use interpreted::Cache;
#[cfg(feature = "arm-jit-check")]
pub use jit::check_blocks;
#[cfg(all(test, feature = "jit-check"))]
pub(crate) use jit::check_bounds;
pub use module::{LoadedModule, Message};
#[cfg(feature = "arm-jit")]
use native::{Cache, Native};
pub use pages::Pages;
pub(crate) use pages::Spare;
use registers::Registers;
use std::sync::Arc;

mod exec;
mod module;
mod pages;
mod registers;

#[cfg(not(feature = "arm-jit"))]
mod interpreted;
#[cfg(feature = "arm-jit")]
mod jit;
#[cfg(feature = "arm-jit")]
mod native;

const PC: u32 = 0x03ff_fffc;
const N: u32 = 1 << 31;
const Z: u32 = 1 << 30;
const C: u32 = 1 << 29;
const V: u32 = 1 << 28;
const F: u32 = 1 << 26;
pub const ROM: u32 = 0x0200_0000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Board {
    Saitek,
    Tasc30,
    Tasc40,
    Module,
}

impl Board {
    pub fn is_tasc(self) -> bool {
        matches!(self, Self::Tasc30 | Self::Tasc40)
    }
}

pub trait Port: Clone {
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
pub struct Core<P> {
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
    native: Cache<P>,
}

debug_of! { [impl<P> std::fmt::Debug for Core<P>] "Core", board, fiq }

fn word(bytes: &[u8], address: u32) -> u32 {
    let a = (address & !3) as usize;
    bytes.get(a..a + 4).map_or(0, |v| {
        u32::from_le_bytes(v.try_into().expect("the slice is four bytes long"))
    })
}

impl<P: Port> Core<P> {
    pub fn reset(&mut self) {
        self.regs = Registers::default();
        self.regs.r[15] = 0x0c00_0003;
        self.overlay = true;
        self.prefetched = None;
        self.native = Cache::default();
    }
    #[cfg(any(test, feature = "test-platform"))]
    pub fn ram(&self) -> &[u8] {
        &self.ram
    }
    pub fn pc(&self) -> u32 {
        self.regs.pc
    }
    pub fn new(board: Board, rom: Arc<[u8]>, io: P) -> Self {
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
            native: Cache::default(),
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
        self.native.storing(&self.ram, a & !3);
        if a < self.ram.len() as u32 {
            if self.mapped(a) {
                return;
            }
            self.native.stored(a);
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
    pub fn compact(&mut self) {
        self.history.save(&mut self.ram);
        self.native.park();
    }
    fn restore(&mut self) {
        if self.ram.is_empty() {
            self.history.restore(&mut self.ram);
            self.native.resume();
        }
    }
    pub fn run(&mut self, clocks: u32) -> Result<u32, Halt> {
        self.restore();
        let mut native = Native::start(self, &mut ());
        let mut used = 0;
        while used < clocks {
            if self.fiq && self.regs.r[15] & F == 0 {
                self.regs.exception(0x1c, 0x0c00_0001);
                #[cfg(feature = "arm-jit-check")]
                native.interrupted();
                used += 3;
                continue;
            }
            used += native.try_run(self, &mut (), clocks - used)?;
            if used < clocks {
                #[cfg(feature = "arm-jit-check")]
                native.stepped()?;
                used += self.step()?;
            }
        }
        #[cfg(feature = "arm-jit-check")]
        native.finish(self, clocks);
        Ok(used)
    }
}

impl<P: Port> super::Cpu<()> for Core<P> {
    #[inline(always)]
    fn step(&mut self, (): &mut ()) -> Result<u32, Halt> {
        Core::step(self)
    }
}

#[cfg(test)]
mod tests;
