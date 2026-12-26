//! Translate the program copied into DRAM by the boot ROM. Only enter a
//! verified copy. Writes to its instruction words side-exit and invalidate
//! that snapshot before the interpreter commits the store.
#[cfg(feature = "sparc-jit-check")]
mod check;
mod emit;
#[cfg(feature = "sparc-jit-check")]
pub use check::check_arithmetic;

use super::{C, Core, Halt, N, Port, RAM, V, Z};
use crate::rv32::RomCache;
use emit::compile;

pub(super) const BASE: u32 = RAM + 0x10000;
// Include the complete final search routine, through RETL and its
// delay slot. Validation and write invalidation use this same extent.
pub(super) const TEXT: u32 = 0xd128;
const START: usize = ((BASE - RAM) / 4) as usize;
const WORDS: usize = (TEXT / 4) as usize;
#[derive(Default, Clone)]
pub(super) struct Cache {
    image: RomCache,
    verified: Option<bool>,
    #[cfg(feature = "sparc-jit-check")]
    check: Check,
}
impl Cache {
    /// Before a store of `value` in the RAM's word `at`.
    pub(super) fn stored(&mut self, at: usize, value: u32) {
        if (START..START + WORDS).contains(&at) {
            self.verified = None;
        }
        #[cfg(feature = "sparc-jit-check")]
        self.check.write(at, value);
        #[cfg(not(feature = "sparc-jit-check"))]
        let _: u32 = value;
    }
    /// The machine is put aside.
    pub(super) fn park(&mut self) {
        #[cfg(feature = "sparc-jit-check")]
        {
            self.check = Check::default();
        }
    }
}

#[cfg(feature = "sparc-jit-check")]
#[derive(Clone, Default)]
struct Check {
    shadow: Box<[u32]>,
    replay: bool,
    touched: Vec<usize>,
}
#[cfg(feature = "sparc-jit-check")]
impl Check {
    fn write(&mut self, i: usize, v: u32) {
        if self.replay {
            self.touched.push(i);
        } else if !self.shadow.is_empty() {
            self.shadow[i] = v;
        }
    }
}

impl<P: Port> Core<P> {
    pub(super) fn native(&mut self, budget: &mut i32) -> Result<(), Halt> {
        let text = &self.rom[0x28000 / 4..0x28000 / 4 + WORDS];
        if !*self
            .native
            .verified
            .get_or_insert_with(|| self.ram[START..START + WORDS] == *text)
        {
            return Ok(());
        }
        let Some(link) = self.native.image.get(|| compile(text)) else {
            return Ok(());
        };
        let c = &mut self.cpu;
        if c.pc & 3 != 0 || c.psr & (N | Z) == N | Z {
            return Ok(());
        }
        let mut f = [0u32; 23];
        f[0] = if c.psr & Z != 0 {
            0
        } else {
            ((c.psr & N) << 8) | 1
        };
        f[1] = (c.psr & V) << 10;
        f[2] = u32::from(c.psr & C != 0);
        f[4] = self.port.input();
        (f[5], f[6]) = self.port.pins();
        f[8] = c.psr & 7;
        f[9] = c.wim;
        f[13] = c.y;
        f[16] = c.pc - BASE;
        f[17] = *budget as u32;
        #[cfg(feature = "sparc-jit-check")]
        let before = (c.clone(), self.port.clone());
        #[cfg(feature = "sparc-jit-check")]
        if self.native.check.shadow.is_empty() {
            self.native.check.shadow = self.ram.clone();
        }
        link.enter(
            &mut f,
            bytemuck::cast_slice_mut(&mut self.ram),
            bytemuck::cast_slice(&self.rom),
            Some(bytemuck::cast_slice_mut(&mut c.regs)),
        );
        c.y = f[13];
        c.psr = (c.psr & !7) | f[8];
        if f[5] & 0x80000000 != 0 {
            self.port.finish(f[5], f[4], f[7]);
        }
        c.pc = BASE.wrapping_add(f[16]);
        c.npc = c.pc.wrapping_add(4);
        c.flags(f[0], f[2] != 0, f[1] >> 31 != 0);
        #[cfg(feature = "sparc-jit-check")]
        {
            let native = std::mem::replace(&mut self.cpu, before.0);
            let pins = std::mem::replace(&mut self.port, before.1);
            let start = self.cpu.pc;
            std::mem::swap(&mut self.native.check.shadow, &mut self.ram);
            self.native.check.replay = true;
            let mut left = *budget;
            for _ in 0..f[18] {
                assert!(left > 0, "crossed deadline at {start:x}");
                left -= self.step()? as i32;
            }
            self.native.check.replay = false;
            std::mem::swap(&mut self.native.check.shadow, &mut self.ram);
            assert_eq!(self.port, pins, "port from {start:x}");
            assert_eq!(self.cpu, native, "from {start:x}, {} steps", f[18]);
            assert_eq!(left, f[17] as i32, "cycles from {start:x}");
            for i in self.native.check.touched.drain(..) {
                assert_eq!(
                    self.ram[i], self.native.check.shadow[i],
                    "store {i:x} from {start:x}"
                );
            }
        }
        *budget = f[17] as i32;
        #[cfg(feature = "bench-waits")]
        crate::cpu::linked::entry(*budget > 0);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_writes_inside_the_copied_program_require_reverification() {
        let mut cache = Cache {
            verified: Some(true),
            ..Cache::default()
        };
        cache.stored(START - 1, 0);
        cache.stored(START + WORDS, 0);
        assert_eq!(cache.verified, Some(true));
        let snapshot = cache.clone();
        cache.stored(START, 0);
        assert_eq!(cache.verified, None);
        cache.verified = Some(false);
        cache.stored(START + WORDS - 1, 0);
        assert_eq!(cache.verified, None);
        assert_eq!(snapshot.verified, Some(true));
    }
}
