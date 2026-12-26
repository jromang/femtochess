//! H8S-specific ABI adapter. Only immutable text and on-chip RAM are
//! visible to generated code. The normal bus handles all other accesses.
use super::{Accelerator, Cpu, Halt};
use crate::{
    cpu::h8_jit,
    rv32::{Bounds, Image, Linked},
};
use std::sync::Arc;

pub(super) fn get(cpu: &Cpu) -> Option<Arc<Linked>> {
    cpu.native
        .get(|| {
            let (words, seed) = h8_jit::compile_advanced(&cpu.rom)?;
            Some(Image(
                words,
                Bounds {
                    text: h8_jit::TEXT as u32,
                    bank: 8192,
                    window_bytes: 0,
                    rom_bytes: 0x80000,
                    cpu: "H8S",
                },
                seed,
            ))
        })
        .cloned()
}

pub(super) fn enter(cpu: &mut Cpu, native: &Linked) {
    let mut frame = [0; 23];
    frame[..8].copy_from_slice(&cpu.er);
    h8_jit::pack_flags(&mut frame, cpu.ccr);
    frame[16] = cpu.pc;
    frame[17] = cpu.next - cpu.elapsed;
    #[cfg(feature = "h8-jit-check")]
    let shadow = cpu.internal.clone();
    native.enter(
        &mut frame,
        &mut cpu.internal,
        bytemuck::cast_slice(&cpu.rom),
        None,
    );
    let elapsed = cpu.next.wrapping_sub(frame[17]);
    let ccr = h8_jit::unpack_flags(&frame, cpu.ccr);
    #[cfg(feature = "h8-jit-check")]
    compare(cpu, shadow, &frame, elapsed, ccr);
    cpu.er.copy_from_slice(&frame[..8]);
    cpu.ccr = ccr;
    cpu.pc = frame[16];
    cpu.elapsed = elapsed;
}

#[cfg(feature = "h8-jit-check")]
fn compare(cpu: &mut Cpu, shadow: Box<[u8]>, frame: &[u32; 23], elapsed: u32, ccr: u8) {
    struct NoIo;
    impl super::Board for NoIo {
        fn pins(&self, _: u64, _: u8) -> u8 {
            panic!("native GPIO read")
        }
        fn drive(&mut self, _: u64, _: u8, _: u8, _: u8) {
            panic!("native GPIO write")
        }
    }
    let start = cpu.pc;
    let native = std::mem::replace(&mut cpu.internal, shadow);
    let limit = cpu.next;
    for _ in 0..frame[18] {
        assert!(cpu.elapsed < limit, "past event at {start:x}");
        let at = cpu.pc;
        cpu.elapsed += cpu
            .step(&mut NoIo)
            .expect("the interpreter should run what the block ran");
        if cpu.defer {
            assert!(matches!(
                cpu.rom[(at / 2) as usize],
                0x06fe | 0x0401 | 0x0501
            ));
            assert!(cpu.elapsed < limit);
            cpu.next = limit;
            cpu.defer = false;
        }
    }
    assert_eq!(
        (cpu.pc, &cpu.er[..], cpu.ccr, cpu.elapsed, cpu.next),
        (frame[16], &frame[..8], ccr, elapsed, limit),
        "from {start:x}, {} steps",
        frame[18]
    );
    assert!(
        cpu.internal == native,
        "RAM from {start:x}, {} steps",
        frame[18]
    );
    cpu.internal = native;
}

/// Exercise all entry words with an instruction boundary one clock away.
/// The differential path also checks guard exits before predecrement,
/// postincrement, stores and transfers across a bank boundary.
#[cfg(feature = "h8-jit-check")]
pub fn check_opcodes() -> usize {
    let mut supported = 0;
    for start in (0..65536).step_by(4096) {
        let mut rom = vec![0u8; 0x80000];
        for i in 0..4096 {
            let ins = (start + i) as u16;
            let suffix = match ins {
                0x0100 => 0x6df0,
                0x01c0 => 0x5011,
                0x78a0..=0x78ff => 0x6b20,
                0x7800..=0x787f => 0x6a28,
                _ => 0xdd00,
            };
            for (j, word) in [ins, suffix, 0, 0x0100].into_iter().enumerate() {
                rom[8 * i + 2 * j..8 * i + 2 * j + 2].copy_from_slice(&word.to_be_bytes());
            }
        }
        let mut cpu = Cpu::new(&rom);
        let native = get(&cpu).expect("the image should compile within its room");
        for i in 0..4096 {
            let mut ran = false;
            for (regs, flags) in [
                (
                    [
                        0x80000000, 0x7fffffff, 0xdead80ff, 0xffffffff, 0x0101, 0x0080, 0, 0xfffc00,
                    ],
                    0,
                ),
                (
                    [
                        0xffdc00, 0x12ffdc31, 0xfffffbfe, 0xfffbff, 0xfffbfd, 0xfffd00, 0x7fffe,
                        0xffdd02,
                    ],
                    0xff,
                ),
                (
                    [
                        0x100, 0x101, 0x202, 0x400000, 0x3fffff, 0x00ffffff, 0xffff62, 0xffdc02,
                    ],
                    0xaa,
                ),
            ] {
                cpu.pc = i * 8;
                cpu.elapsed = 0;
                cpu.next = 1;
                cpu.ccr = flags;
                cpu.er = regs;
                enter(&mut cpu, &native);
                ran |= cpu.elapsed != 0;
            }
            supported += usize::from(ran);
        }
    }
    check_boundaries();
    supported
}

#[cfg(feature = "h8-jit-check")]
fn check_boundaries() {
    let mut rom = vec![0u8; 0x80000];
    let probes: &[(&[u16], u32, u32)] = &[
        (&[0x0100, 0x6901], 0xfffffbfc, 4),
        (&[0x0100, 0x6901], 0xfffbfe, 0),
        (&[0x0100, 0x6901], 0x7fffc, 4),
        (&[0x0100, 0x6901], 0x7fffe, 0),
        (&[0x0100, 0x6d81], 0xffdc02, 0),
        (&[0x0100, 0x6d81], 0xffdc04, 5),
        (&[0x6c08], 0xffff62, 0),
        (&[0x6c88], 0xffdc00, 0),
        (&[0x6c08], 0xabffdc00, 3),
        (&[0x6e08, 0xfffe], 1, 0),
        (&[0x6e08, 0xfffe], 2, 3),
        (&[0x7800, 0x6a28, 0xffff, 0x0000], 0x1dc00, 5),
        (&[0x6a18, 0xdc00, 0x7070], 0, 5),
        (&[0x6a10, 0xdc00, 0x7370], 0, 4),
        (&[0x6a18, 0xffff, 0x7070], 0, 0),
        (&[0x6a08, 0xdc00, 0x4afa], 0, 0),
        (&[0x5d00], 0x1000001, 4),
        (&[0x5e07, 0xfffe], 0, 5),
    ];
    for (i, (words, _, _)) in probes.iter().enumerate() {
        for (j, word) in words.iter().enumerate() {
            rom[16 * i + 2 * j..16 * i + 2 * j + 2].copy_from_slice(&word.to_be_bytes());
        }
    }
    let mut cpu = Cpu::new(&rom);
    let native = get(&cpu).expect("the probes should compile within their room");
    for (i, &(words, address, clocks)) in probes.iter().enumerate() {
        cpu.er = [address, 0x12345678, 0, 0, 0, 0, 0, 0xfffc00];
        cpu.pc = i as u32 * 16;
        cpu.elapsed = 0;
        cpu.next = 1;
        enter(&mut cpu, &native);
        assert_eq!(cpu.elapsed, clocks, "{words:04x?} at {address:x}");
    }
}

pub(super) use crate::rv32::RomCache as Cache;

/// The translated ROM, for one run.
pub(super) struct Native(Option<Arc<Linked>>);

impl Accelerator<Cpu, ()> for Native {
    fn start(cpu: &mut Cpu, (): &mut ()) -> Self {
        Self(get(cpu))
    }

    /// Up to the CPU's next event.
    #[inline(always)]
    fn try_run(&mut self, cpu: &mut Cpu, (): &mut (), _: u32) -> Result<u32, Halt> {
        let before = cpu.elapsed;
        if let Some(code) = self.0.as_deref()
            && cpu.pc < h8_jit::TEXT as u32
            && cpu.devices.ram_enabled()
            // Adjacent port accesses (LCD clock/data) and RTE
            // never need an empty trip through the native frame.
            && !matches!(cpu.rom[cpu.pc as usize / 2] >> 8, 0x20..=0x3f | 0x56 | 0x7e | 0x7f)
        {
            enter(cpu, code);
        }
        Ok(cpu.elapsed - before)
    }
}
