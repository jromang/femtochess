//! Translate the immutable mask ROM once per machine, shared by its snapshots.
//! Side-effecting I/O, sleep and IRQ boundaries stay in the interpreter.
use super::{C, Cpu, H, I, N, V, Z};
use crate::rv32::{Bounds, INSTALL, Image, Native};
use std::sync::{Arc, OnceLock};

#[cfg(feature = "h8-jit-check")]
mod check;
mod emit;
#[cfg(feature = "h8-jit-check")]
pub use check::check_opcodes;

#[derive(Clone, Debug, Default)]
pub(super) struct Cache(Arc<OnceLock<Option<Arc<dyn Native>>>>);

impl Cache {
    pub(super) fn get(&self, cpu: &Cpu) -> Option<Arc<dyn Native>> {
        let install = INSTALL.get()?;
        self.0
            .get_or_init(|| {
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
                install(&Image(
                    emit::compile(&cpu.rom, bank)?,
                    Bounds {
                        text: size as u32,
                        bank,
                        window_bytes: 32768,
                        rom_bytes: size,
                        cpu: "H8",
                    },
                ))
            })
            .clone()
    }
}

// The ABI shares PC and clock slots with the 68k engine. N and Z
// may refer to different results after a bit test, V/C/H are booleans.
pub(super) fn enter(cpu: &mut Cpu, native: &dyn Native, window: Option<&mut [u8; 32768]>) {
    let window = window.filter(|w| w.as_ptr().addr() & 1 == 0);
    let mut frame = [0u32; 23];
    let flags = u32::from(cpu.ccr);
    let left = cpu.next - cpu.elapsed;
    frame[..8].copy_from_slice(&cpu.r.map(u32::from));
    frame[8..13].copy_from_slice(&[
        flags << 28,
        !flags & 4,
        (flags >> 1) & 1,
        flags & 1,
        (flags >> 5) & 1,
    ]);
    // Byte offsets 52..62 in the little-endian frame. Only the stopped
    // counter and plain serial registers can be written by native code.
    frame[13] = u32::from_le_bytes([cpu.io[0x48], cpu.io[0x50], cpu.io[0x54], cpu.io[0x4c]]);
    frame[14] = u32::from_le_bytes(
        cpu.io[0x58..0x5c]
            .try_into()
            .expect("four serial registers"),
    );
    frame[15] = u32::from_le_bytes([cpu.ccr & I, u8::from(cpu.pending != 0), cpu.io[0x61], 0]);
    frame[16] = u32::from(cpu.pc);
    frame[17] = left;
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
        window.as_deref_mut().map(|w| &mut w[..]),
        #[cfg(not(feature = "h8-jit-check"))]
        window.map(|w| &mut w[..]),
    );
    for (r, value) in cpu.r.iter_mut().zip(frame) {
        *r = value as u16;
    }
    cpu.ccr = cpu.ccr & !(I | H | N | Z | V | C)
        | (frame[15] as u8 & I)
        | ((frame[8] >> 28) as u8 & N)
        | if frame[9] == 0 { Z } else { 0 }
        | ((frame[10] as u8) << 1)
        | frame[11] as u8
        | ((frame[12] as u8) << 5);
    cpu.io[0x54] = (frame[13] >> 16) as u8;
    cpu.io[0x4c] = (frame[13] >> 24) as u8;
    cpu.io[0x58..0x5c].copy_from_slice(&frame[14].to_le_bytes());
    cpu.io[0x61] = (frame[15] >> 16) as u8;
    cpu.pc = frame[16] as u16;
    cpu.elapsed += left.wrapping_sub(frame[17]);
    #[cfg(feature = "h8-jit-check")]
    check::compare(before, cpu, frame[18], shadow, window);
}
