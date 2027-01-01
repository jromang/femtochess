//! X-32VM entry state of Virtua Chess 1.04. Only the application's pages
//! are imported. DOS, BIOS and the interrupt chain belong to this machine.
use super::{File, Halt, Mode, Wide, le, x32};
use std::sync::Arc;

const IMAGE: usize = 0x20a000;
const STACK: usize = 0x4000;
const HEAP: usize = 0x1000;
const HEAP_BASE: usize = 0x400000;
pub(super) const STACK_BASE: usize = 0x420000;
pub(super) const STACK_START: u32 = 0xdffe0000;
pub(super) const STACK_BITS: u32 = 17;
const STACK_BYTES: usize = 1 << STACK_BITS;

impl le::Extender {
    pub(super) fn linear(&self, selector: u16, n: u32) -> u32 {
        if self.is_virtua() {
            // The allocator's tail and stack are separated by gigabytes
            // of unused virtual space. Pack them above the hash table.
            match n {
                0x03e60000..0x03e80000 => return HEAP_BASE as u32 + (n - 0x03e60000),
                _ if n.wrapping_sub(STACK_START) < STACK_BYTES as u32 => {
                    return STACK_BASE as u32 + (n - STACK_START);
                }
                _ => {}
            }
            match selector {
                0xb0 => return n.wrapping_add(x32::CODE + 0x1570d8),
                0xb8 => return n.wrapping_add(0xa0000),
                _ => {}
            }
        }
        x32::linear(selector, n)
    }
}

impl Wide {
    pub fn load_virtua(files: Arc<[File]>) -> Result<Self, Halt> {
        Self::start(files, Mode::Flat(Box::new(le::Extender::virtua())))
    }

    pub(super) fn resume_virtua(&mut self, files: &[File]) -> Result<(), Halt> {
        let state = files.get(1).ok_or(Halt::Refused)?;
        if state.name != "VCHESS.RAM" || state.data.len() != IMAGE + HEAP + STACK {
            return Err(Halt::Refused);
        }
        let (image, rest) = state.data.split_at(IMAGE);
        let (heap, stack) = rest.split_at(HEAP);
        self.pc.mem.grow(STACK_BASE + STACK_BYTES)?;
        let ram = &mut self.pc.mem.ram;
        ram[x32::CODE as usize..][..IMAGE].copy_from_slice(image);
        ram[HEAP_BASE + 0x6000..][..HEAP].copy_from_slice(heap);
        ram[STACK_BASE + STACK_BYTES - STACK..].copy_from_slice(stack);
        // Registers at the catalogue's DOSBox-X save point.
        self.r = [0, 25, 1, 0xf0b7c, 0xdfffea80, 0xdfffea94, 13, 0];
        self.ip = 0xb1d;
        self.flags = 0x3246;
        self.seg = [0x33, 0x2b, 0x3b, 0x33, 0xb0, 0xb0];
        Ok(())
    }

    // Both handlers chain to X-32 stubs. The BIOS tick and the translated
    // key are supplied by the host, leaving only the protected-mode IRET.
    pub(super) fn virtua_irq_chain(&self) -> bool {
        matches!(self.ip, 0xdfffee10 | 0xdfffee12)
            && matches!(&self.mode, Mode::Flat(ext) if ext.is_virtua())
    }

    pub fn virtua_alt(&mut self, scan: u8, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.restore()?;
        if !matches!(&self.mode, Mode::Flat(ext) if ext.is_virtua()) {
            return Err(Halt::Refused);
        }
        self.pc.mem.keyboard = 0x38;
        self.protected_irq(0x2be26)?;
        self.key(scan, 0, stop)?;
        // The timer reads Alt combinations independently of the text loop.
        if !self.run(super::super::HZ, Some(0x341cf), stop)? {
            return Err(Halt::Refused);
        }
        self.pc.mem.keyboard = 0xb8;
        self.protected_irq(0x2be26)
    }
}
