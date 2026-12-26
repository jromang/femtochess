//! Linked ATmega88 flash. The data space doubles as the register file.
//! Return before I/O, sleep or interrupt-mask changes. Each entry checks
//! the earlier of the next timer event and the board slice deadline.
use super::{Accelerator, Cpu, DATA_SIZE, Decoded, FLASH_WORDS, Halt};
use crate::rv32::{Bounds, Linked, RomCache};
use std::sync::Arc;

mod emit;

#[derive(Clone)]
pub(super) struct Cache {
    flash: Arc<[u16; FLASH_WORDS]>,
    linked: RomCache,
}
impl Cache {
    pub(super) fn new(flash: Arc<[u16; FLASH_WORDS]>) -> Self {
        Self {
            flash,
            linked: RomCache::default(),
        }
    }
    fn get(&self, decoded: &[Decoded; FLASH_WORDS]) -> Option<&Linked> {
        self.linked
            .get(|| {
                if self.flash.as_ptr().addr() & 3 != 0 {
                    return None;
                }
                // The interpreter goes on alone with what cannot be translated.
                let compiled = emit::compile(decoded).ok()?;
                Some(compiled.image(Bounds {
                    text: FLASH_WORDS as u32 * 2,
                    bank: DATA_SIZE,
                    window_bytes: 0,
                    rom_bytes: FLASH_WORDS * 2,
                    cpu: "AVR8",
                }))
            })
            .map(Arc::as_ref)
    }
}
impl Cpu {
    pub(crate) fn run_native(&mut self, budget: u32) -> u32 {
        if self.attention != 0 || self.timer.event <= 0 {
            return 0;
        }
        let Some(code) = self.native.get(&self.flash) else {
            return 0;
        };
        let limit = budget.min(self.timer.event as u32);
        let mut frame = [0u32; 23];
        for (i, f) in frame[..8].iter_mut().enumerate() {
            *f = u32::from((self.sreg >> i) & 1);
        }
        frame[8] = self.sp;
        frame[16] = self.pc * 2;
        frame[17] = limit;
        #[cfg(feature = "avr-jit-check")]
        let mut before = self.clone();
        code.enter(
            &mut frame,
            &mut self.mem,
            bytemuck::cast_slice(&self.native.flash[..]),
            None,
        );
        self.pc = frame[16] / 2;
        self.sp = frame[8];
        self.sreg = 0;
        for (i, f) in frame[..8].iter().enumerate() {
            self.sreg |= (*f as u8) << i;
        }
        let cycles = limit.wrapping_sub(frame[17]);
        self.timer.event -= cycles as i32;
        #[cfg(feature = "avr-jit-check")]
        {
            struct NoIo;
            impl super::Bus for NoIo {
                fn pins(&mut self, _: super::Port) -> u8 {
                    panic!("native pin read")
                }
                fn output(&mut self, _: super::Port, _: u8) {
                    panic!("native pin write")
                }
            }
            let mut used = 0;
            for _ in 0..frame[18] {
                assert!(used < limit);
                used += before.execute(&mut NoIo);
            }
            assert_eq!(
                (self.pc, self.sp, self.sreg, cycles),
                (before.pc, before.sp, before.sreg, used)
            );
            let is_same = self.mem == before.mem;
            assert!(is_same, "another memory");
            assert_eq!(self.attention, before.attention);
        }
        if self.timer.event <= 0 {
            self.timer_due();
        }
        cycles
    }
}

/// The translated flash.
pub(super) struct Native;

impl Accelerator<Cpu, ()> for Native {
    fn start(_: &mut Cpu, (): &mut ()) -> Self {
        Self
    }

    #[inline(always)]
    fn try_run(&mut self, cpu: &mut Cpu, (): &mut (), budget: u32) -> Result<u32, Halt> {
        Ok(cpu.run_native(budget))
    }
}

#[cfg(feature = "avr-jit-check")]
pub fn check_opcodes() -> usize {
    let mut count = 0;
    for base in (0..65536).step_by(FLASH_WORDS / 2) {
        let mut cpu = Cpu::new(Arc::new(std::array::from_fn(|i| {
            if i % 2 == 0 {
                (base + i / 2) as u16
            } else {
                0x345
            }
        })));
        for i in (0..FLASH_WORDS).step_by(2) {
            let mut ran = false;
            for f in [0, 255, 0x55] {
                cpu.pc = i as u32;
                cpu.sreg = f;
                cpu.sp = 0x420;
                for (j, b) in cpu.mem[..32].iter_mut().enumerate() {
                    *b = (j as u8).wrapping_mul(37) ^ f;
                }
                for j in [26, 28, 30] {
                    cpu.set_pair(j, if f == 0 { 0xffff } else { 0x0311 });
                }
                ran |= cpu.run_native(1) != 0;
            }
            count += usize::from(ran);
        }
    }
    // A branch may cross the timer deadline, but the next instruction
    // must not run. Direct I/O and an invalid stack must exit untouched.
    let mut image = [0; FLASH_WORDS];
    image[..4].copy_from_slice(&[0xcfff, 0x920d, 0xd000, 0x9508]);
    let mut cpu = Cpu::new(Arc::new(image));
    cpu.timer.event = 3;
    assert_eq!(cpu.run_native(50), 4);
    assert_eq!(cpu.pc, 0);
    cpu.pc = 1;
    cpu.set_pair(26, 0x20);
    assert_eq!(cpu.run_native(10), 0);
    assert_eq!(cpu.pair(26), 0x20);
    cpu.pc = 2;
    cpu.sp = 0x100;
    assert_eq!(cpu.run_native(10), 0);
    assert_eq!(cpu.sp, 0x100);
    cpu.sp = 0x4ff;
    assert_eq!(cpu.run_native(3), 3);
    assert_eq!(cpu.run_native(4), 4);
    assert_eq!((cpu.pc, cpu.sp), (3, 0x4ff));
    // ST X+,R0 and LDD R0,Z+63 on both sides of both ends of the RAM.
    image[..2].copy_from_slice(&[0x920d, 0xac07]);
    let mut cpu = Cpu::new(Arc::new(image));
    for (pc, pointer, displacement) in [(0, 26, 0), (1, 30, 63)] {
        for address in [0xff, 0x100, 0x4ff, 0x500, 0x501, 0xfff] {
            cpu.pc = pc;
            cpu.set_pair(pointer, address - displacement);
            let inside = (0x100..0x500).contains(&address);
            assert_eq!(cpu.run_native(1) != 0, inside, "{pc} at {address:#x}");
        }
    }
    assert!(count > 0);
    count
}
