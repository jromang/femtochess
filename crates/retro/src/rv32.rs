//! Linked code backend shared by the AVR8, H8 and 68k translators. The first
//! argument is a 23-word register frame (PC at 16, remaining clocks at 17),
//! followed by writable RAM, read-only ROM and a nullable pointer to a
//! borrowed secondary bank. Only the compilers create images. The platform
//! publishes them and validates each call.
use std::sync::{Arc, OnceLock};

/// Immutable executable mapping owned by the platform. Snapshots share it.
pub trait Native: Send + Sync + std::fmt::Debug {
    /// Execute against the checked register frame and primary bank.
    fn enter(&self, frame: &mut [u32; 23], ram: &mut [u8], rom: &[u8], window: Option<&mut [u8]>);
}

/// Only the region compiler can construct an executable image.
#[derive(Debug)]
pub struct Image(pub(crate) Vec<u32>, pub(crate) Bounds);

/// Memory extents baked into this image. The call gate must check both
/// before dispatching to a label and before using direct RAM accesses.
#[derive(Clone, Copy, Debug)]
pub struct Bounds {
    pub(crate) text: u32,
    pub(crate) bank: usize,
    pub(crate) window_bytes: usize,
    pub(crate) rom_bytes: usize,
    pub(crate) cpu: &'static str,
}

impl Bounds {
    pub fn check(self, pc: u32, ram: &[u8], rom: &[u8], window: Option<&[u8]>) {
        if let Some(window) = window {
            assert_ne!(self.window_bytes, 0);
            assert_eq!(window.len(), self.window_bytes);
            assert_eq!(window.as_ptr().addr() & 1, 0);
        }
        assert!(pc & 1 == 0 && pc < self.text);
        assert_eq!(ram.len(), self.bank);
        if self.rom_bytes != 0 {
            assert!(rom.len() >= self.rom_bytes && rom.as_ptr().addr() & 3 == 0);
        }
        assert_eq!(ram.as_ptr().addr() & 3, 0);
    }
}

impl Image {
    pub fn cpu(&self) -> &'static str {
        self.1.cpu
    }
    pub fn bounds(&self) -> Bounds {
        self.1
    }
    pub fn words(&self) -> &[u32] {
        &self.0
    }
}

type Install = fn(&Image) -> Option<Arc<dyn Native>>;
pub(crate) static INSTALL: OnceLock<Install> = OnceLock::new();

/// Register a platform capable of publishing a whole linked region.
pub fn install_regions(install: Install) {
    let _ = INSTALL.set(install);
}

pub(crate) fn jal(delta: i32) -> u32 {
    let v = delta as u32;
    0x6f | (v & 0x100000) << 11 | (v & 0x7fe) << 20 | (v & 0x800) << 9 | (v & 0xff000)
}

/// RV32 instruction encodings shared by the guest register allocators.
pub(crate) trait Emitter {
    fn emit(&mut self, w: u32);
    fn i(&mut self, op: u32, d: u32, s: u32, k: u32) {
        self.emit(op | d << 7 | s << 15 | k << 20)
    }
    fn add(&mut self, d: u32, s: u32, t: u32) {
        self.i(0x33, d, s, t)
    }
    fn sub(&mut self, d: u32, s: u32, t: u32) {
        self.i(0x40000033, d, s, t)
    }
    fn imm(&mut self, d: u32, s: u32, k: u32) {
        self.i(0x13, d, s, k)
    }
    fn mov(&mut self, d: u32, s: u32) {
        if d != s {
            self.imm(d, s, 0)
        }
    }
    fn li(&mut self, d: u32, k: u32) {
        let hi = k.wrapping_add(2048) & !4095;
        if hi != 0 {
            self.emit(hi | d << 7 | 0x37)
        }
        if hi == 0 || k & 4095 != 0 {
            self.imm(d, if hi == 0 { 0 } else { d }, k)
        }
    }
    fn store(&mut self, s: u32, at: u32, off: u32, size: u32) {
        self.emit(0x23 | size << 12 | s << 20 | at << 15 | (off & 31) << 7 | (off & 0xfe0) << 20)
    }
    fn skip(&mut self, cc: u32, a: u32, b: u32, words: u32) {
        self.emit(0x63 | cc << 12 | a << 15 | b << 20 | ((words + 1) * 4) << 7)
    }
}
