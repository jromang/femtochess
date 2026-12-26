//! Translate the immutable mask ROM once per machine, shared by its snapshots.
//! Side-effecting I/O, sleep and IRQ boundaries stay in the interpreter.
use super::{Accelerator, Board, Cpu, Halt, I};
use crate::rv32::{Bounds, Image, Linked, RomCache};
use std::sync::Arc;

#[cfg(feature = "h8-jit-check")]
mod check;
use crate::cpu::h8_jit as emit;
#[cfg(feature = "h8-jit-check")]
pub use check::check_opcodes;

#[derive(Clone, Debug, Default)]
pub(super) struct Cache(RomCache);

impl Cache {
    pub(super) fn get(&self, cpu: &Cpu, window: impl FnOnce() -> usize) -> Option<Arc<Linked>> {
        self.0
            .get(|| {
                let size = cpu.rom.len() * 2;
                let bank = cpu.ram.len();
                // The interpreter gives ROM reads priority. Decline overlapping
                // maps and unaligned buffers before compiling direct accesses.
                if size == 0
                    || size > 0xff80 - bank
                    || cpu.rom.as_ptr().addr() & 3 != 0
                    || cpu.ram.as_ptr().addr() & 3 != 0
                {
                    return None;
                }
                let window_bytes = window();
                let (words, seed) = emit::compile(&cpu.rom, bank, window_bytes)?;
                Some(Image(
                    words,
                    Bounds {
                        text: size as u32,
                        bank,
                        window_bytes,
                        rom_bytes: size,
                        cpu: "H8",
                    },
                    seed,
                ))
            })
            .cloned()
    }
}

// The ABI shares PC and clock slots with the 68k engine. N and Z
// may refer to different results after a bit test, V/C/H are booleans.
pub(super) fn enter(
    cpu: &mut Cpu,
    native: &Linked,
    window: Option<&mut [u8]>,
    pins: Option<[u8; 3]>,
) {
    let window = window.filter(|w| w.as_ptr().addr() & 1 == 0);
    let mut frame = [0u32; 23];
    let left = cpu.next - cpu.elapsed;
    frame[..8].copy_from_slice(&cpu.r.map(u32::from));
    emit::pack_flags(&mut frame, cpu.ccr);
    // Byte offsets 52..62 in the little-endian frame. Only the stopped
    // counter and plain serial registers can be written by native code.
    frame[13] = u32::from_le_bytes([cpu.io[0x48], cpu.io[0x50], cpu.io[0x54], cpu.io[0x4c]]);
    frame[14] = u32::from_le_bytes(
        cpu.io[0x58..0x5c]
            .try_into()
            .expect("the slice is four bytes long"),
    );
    frame[15] = u32::from_le_bytes([cpu.ccr & I, u8::from(cpu.pending != 0), cpu.io[0x61], 0]);
    frame[16] = u32::from(cpu.pc);
    frame[17] = left;
    if let Some([p5, p6, p7]) = pins {
        frame[20] = u32::from_le_bytes([
            cpu.pin_data(0x3a, p5),
            cpu.pin_data(0x3b, p6),
            cpu.pin_data(0x3e, p7),
            1,
        ]);
    }
    #[cfg(feature = "h8-jit-check")]
    let before = cpu.clone();
    #[cfg(feature = "h8-jit-check")]
    let shadow = window.as_deref().map(|w| w.to_vec());
    #[cfg(feature = "h8-jit-check")]
    let mut window = window;
    native.enter(
        &mut frame,
        &mut cpu.ram,
        bytemuck::cast_slice(&cpu.rom),
        #[cfg(feature = "h8-jit-check")]
        window.as_deref_mut(),
        #[cfg(not(feature = "h8-jit-check"))]
        window,
    );
    for (r, value) in cpu.r.iter_mut().zip(frame) {
        *r = value as u16;
    }
    cpu.ccr = emit::unpack_flags(&frame, (cpu.ccr & !I) | (frame[15] as u8 & I));
    cpu.io[0x54] = (frame[13] >> 16) as u8;
    cpu.io[0x4c] = (frame[13] >> 24) as u8;
    cpu.io[0x58..0x5c].copy_from_slice(&frame[14].to_le_bytes());
    cpu.io[0x61] = (frame[15] >> 16) as u8;
    cpu.pc = frame[16] as u16;
    cpu.elapsed += left.wrapping_sub(frame[17]);
    #[cfg(feature = "h8-jit-check")]
    check::compare(before, cpu, frame[18], shadow, window, pins);
}

/// The translated ROM, for one run.
pub(super) struct Native(Option<Arc<Linked>>);

impl Accelerator<Cpu, dyn Board + '_> for Native {
    fn start(cpu: &mut Cpu, b: &mut (dyn Board + '_)) -> Self {
        Self(
            cpu.native
                .get(cpu, || b.mapped_ram().map_or(32768, |w| w.len())),
        )
    }

    /// Up to the CPU's next event. It stops before an unsupported instruction, I/O, external
    /// memory, or an unlinked target.
    #[inline(always)]
    fn try_run(&mut self, cpu: &mut Cpu, b: &mut (dyn Board + '_), _: u32) -> Result<u32, Halt> {
        let before = cpu.elapsed;
        if let Some(code) = self.0.as_deref()
            && cpu.pc & 1 == 0
            && usize::from(cpu.pc >> 1) < cpu.rom.len()
            && cpu.io[0x44] & 1 != 0
        {
            let pins = b.input_pins();
            enter(cpu, code, b.mapped_ram(), pins);
        }
        Ok(cpu.elapsed - before)
    }
}
