//! What is translated: every opcode of each processor, streams of random instructions, and the
//! programs of the real machines. A processor needs only to arrive at a text for its JIT to
//! translate it: it waits there in a loop of one instruction.

use super::{check, install};
use crate::bus68k::{Bus68k, Io68k, Pins, run_slice};
use crate::cpu::{arm, avr8, h8, h8s, sparclite};
use crate::eag68k::EAG_040;
use crate::jit68k::{FAST_RAM, JitProfile, Target};
use crate::modular::{BERLIN_PRO, GENIUS, MODULE, TOURNAMENT};
use m68k::{Model, Processor, Size};
use std::sync::Arc;

/// SplitMix64: the same numbers in every build.
struct Random(u64);

impl Random {
    fn next(&mut self) -> u32 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mixed = (self.0 ^ self.0 >> 30).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        let mixed = (mixed ^ mixed >> 27).wrapping_mul(0x94d0_49bb_1331_11eb);
        (mixed ^ mixed >> 31) as u32
    }

    fn below(&mut self, end: usize) -> usize {
        self.next() as usize % end
    }

    fn one<'a, T>(&mut self, among: &'a [T]) -> &'a T {
        &among[self.below(among.len())]
    }
}

struct Unconnected;
impl h8::Board for Unconnected {}
impl h8s::Board for Unconnected {}
impl avr8::Bus for Unconnected {}

struct Unwired(Option<&'static JitProfile>);
impl Io68k for Unwired {
    fn jit_profile(&self) -> Option<&'static JitProfile> {
        self.0
    }
    fn read(&mut self, _: &mut Pins, _: u32, _: Size) -> u32 {
        0
    }
    fn write(&mut self, _: &mut Pins, _: u32, _: Size, _: u32) {}
}

/// Opcode words of the 68000 family with the bits that may be any, and how many words follow.
#[rustfmt::skip]
const M68K: [(u16, u16, usize); 66] = [
    (0x1000, 0x0fff, 1), (0x2000, 0x0fff, 1), (0x3000, 0x0fff, 1), // move
    (0x1018, 0x0e07, 0), (0x3028, 0x0e07, 1), (0x2028, 0x0e07, 1),
    (0x1030, 0x0e07, 1), (0x3140, 0x0e07, 1), (0x2140, 0x0e07, 1),
    (0x10d8, 0x0e07, 0), (0x20d8, 0x0e07, 0), (0x303c, 0x0e00, 1), (0x203c, 0x0e00, 2),
    (0x302d, 0x0e00, 1), (0x3b40, 0x0007, 1), (0x2b6d, 0x0000, 2), (0x102d, 0x0e00, 1),
    (0x202e, 0x0e00, 1), (0x3d40, 0x0007, 1), // through A5 and A6
    (0x7000, 0x0eff, 0), (0x7000, 0x0eff, 0), // moveq
    (0x5000, 0x0fff, 1), (0x5040, 0x0f07, 0), (0x5088, 0x0f07, 0), // addq, subq
    (0x6000, 0x0f1e, 0), (0x6600, 0x011e, 0), (0x66e0, 0x011e, 0), (0x6100, 0x003e, 0), // bcc, bsr
    (0x51c8, 0x0007, 1), (0x57c8, 0x0007, 1), // dbf, dbeq
    (0x4e75, 0x0000, 0), (0x4e90, 0x0007, 0), (0x4ed0, 0x0007, 0), (0x4efb, 0x0000, 1),
    (0x4a00, 0x00ff, 1), (0x4a28, 0x0007, 1), (0x4a30, 0x0007, 1), (0x4a40, 0x0047, 0), // tst
    (0x4200, 0x00ff, 1), (0x41c0, 0x0e3f, 1), (0x41e8, 0x0e07, 1), // clr, lea
    (0x48e7, 0x0000, 1), (0x4cdf, 0x0000, 1), // movem
    (0x4840, 0x0007, 0), (0x4880, 0x0047, 0), (0x4400, 0x0287, 0), // swap, ext, neg, not
    (0x8000, 0x0fff, 1), (0x8000, 0x0e87, 0), (0xc000, 0x0fff, 1), (0xc000, 0x0e87, 0), // or, and
    (0x9000, 0x0fff, 1), (0x9040, 0x0e07, 0), (0xd000, 0x0fff, 1), (0xd040, 0x0e07, 0), // sub, add
    (0xd06d, 0x0e00, 1), (0x906d, 0x0e00, 1), (0xd100, 0x0e47, 0),
    (0xb000, 0x0fff, 1), (0xb040, 0x0e87, 0), (0xb1a8, 0x0e07, 1), // cmp, eor
    (0xe000, 0x0fdf, 0), (0xe040, 0x0e07, 0), // shifts
    (0x0100, 0x0eff, 1), (0x0800, 0x00ff, 1), // bit operations
    (0x0000, 0x0eff, 2), (0x0c40, 0x003f, 2), // immediates
];

/// Sequences that the translator knows as a whole, each with places for random bits.
#[rustfmt::skip]
const M68K_SEQUENCES: [&[(u16, u16)]; 7] = [
    // A scan of a string of offsets, and two probes of a board.
    &[(0x1818, 0), (0x6700, 0x1e), (0xd604, 0), (0x7a88, 0), (0xca43, 0), (0x66f4, 0),
      (0x7a00, 0xff), (0xca35, 0), (0x3000, 0), (0x6602, 0x100), (0x524a, 0)],
    &[(0x1834, 0), (0x3001, 0x36), (0x6704, 0), (0x4e71, 0), (0x4e71, 0), (0x1834, 0),
      (0x3009, 0x36), (0x6700, 0x3e)],
    // moveq #3,d2, sixteen move.l (a0)+,(a1)+ and dbra.
    &[(0x7403, 0), (0x22d8, 0), (0x22d8, 0), (0x22d8, 0), (0x22d8, 0), (0x22d8, 0), (0x22d8, 0),
      (0x22d8, 0), (0x22d8, 0), (0x22d8, 0), (0x22d8, 0), (0x22d8, 0), (0x22d8, 0), (0x22d8, 0),
      (0x22d8, 0), (0x22d8, 0), (0x22d8, 0), (0x51ca, 0), (0xffde, 0)],
    &[(0x7400, 0x000f), (0x26d9, 0), (0x26d9, 0), (0x51ca, 0), (0xfffa, 0)],
    // add.w d1,d2 / dbra d3.
    &[(0xd441, 0), (0x51cb, 0), (0xfffc, 0)],
    // Two bytes of the same line of a table, and a sum of words.
    &[(0x7200, 0xff), (0x1031, 0x0e00), (0x2001, 0x1e), (0x1431, 0x0a00), (0x2020, 0x1f),
      (0x4a31, 0), (0x2041, 0x1e)],
    &[(0x322d, 0), (0x0000, 0x7e), (0xd26d, 0), (0x0080, 0x7e), (0x926d, 0), (0x0010, 0x7e)],
];

/// `len` bytes of 68k instructions, the first of which waits for ever. Every
/// other KiB of the longer texts has none: more would be too long to translate.
fn m68k_stream(random: &mut Random, len: usize) -> Vec<u8> {
    let mut words = vec![0x60fe];
    while words.len() < len / 2 {
        if matches!(len, 0x8000 | 0x2_0000) && words.len() % 0x400 >= 0x200 {
            words.push(0xffff);
            continue;
        }
        if random.below(24) == 0 {
            let sequence = *random.one(&M68K_SEQUENCES);
            words.extend(
                sequence
                    .iter()
                    .map(|&(op, any)| op | random.next() as u16 & any),
            );
            continue;
        }
        let &(op, any, more) = random.one(&M68K);
        words.push(op | random.next() as u16 & any);
        for _ in 0..more {
            // Displacements, indices and masks: small ones more often than not.
            let word = random.next();
            words.push(match word >> 30 {
                0 => word as u16 & 0x7f,
                1 => 0u16.wrapping_sub(word as u16 & 0x7f),
                2 => word as u16 & 0xf0ff,
                _ => word as u16,
            });
        }
    }
    words.truncate(len / 2);
    words.iter().flat_map(|word| word.to_be_bytes()).collect()
}

/// Every opcode word, 32 texts of `len` bytes in turn, an instruction to every eight bytes.
fn m68k_opcodes(len: usize) -> impl Iterator<Item = Vec<u8>> {
    let each = len / 8 - 1;
    (0..65536).step_by(each).map(move |root| {
        let mut text = vec![0x60, 0xfe, 0x4e, 0x71, 0x4e, 0x71, 0x4e, 0x71];
        for op in root..root + each {
            text.extend((op as u16).to_be_bytes());
            text.extend([0x00, 0x04, 0x00, 0x08, 0x4e, 0x71]);
        }
        text
    })
}

/// A later 68k board: its processor, what the translator is told of it, its RAM, its other bank
/// of RAM and the wait states of its ROM.
#[derive(Clone, Copy)]
struct Later {
    model: Model,
    profile: &'static JitProfile,
    base: u32,
    a5: u32,
    bank: Option<(u32, usize)>,
    rom: Option<(usize, u32)>,
}

const FIDELITY: Later = Later {
    model: Model::M68040,
    profile: &EAG_040,
    base: 0x0101_8000,
    a5: 0x0101_8000 + 0x4ce0,
    bank: Some((0x28_0000, 0x10_0000)),
    rom: Some((0x2_0000, 0)),
};

impl Later {
    fn translate(self, text: &[u8]) {
        let window = self.profile.window.clone();
        let start = window.start;
        let mut ram = vec![0; self.profile.ram];
        ram[window.clone()].copy_from_slice(&text[..window.len()]);
        // The loops that wait for a key are at the start of the larger texts, and are not
        // translated with the search: the processor waits further on.
        let wait = if window.len() == 0x4000 { 0 } else { 0x2400 };
        ram[start + wait..][..2].copy_from_slice(&[0x60, 0xfe]);
        let mut bank = self.bank.map(|(_, size)| vec![0u32; size / 4]);
        let mut rom = vec![0u32; self.rom.map_or(0, |(size, _)| size) / 4];
        // A second page to translate, in the ROM.
        if start == 0 && !rom.is_empty() {
            bytemuck::cast_slice_mut(&mut rom)[0x1000..0x2000].copy_from_slice(&text[..0x1000]);
        }
        let (mut pins, mut io) = (Pins::default(), Unwired(Some(self.profile)));
        let mut bus = Bus68k::new(u32::MAX, &mut pins, &mut io).ram(self.base, &mut ram, 0);
        if let (Some((base, _)), Some(bank)) = (self.bank, &mut bank) {
            bus = bus.ram(base, bytemuck::cast_slice_mut(bank), 0);
        }
        if let Some((_, wait)) = self.rom {
            bus = bus.rom(0, bytemuck::cast_slice(&rom), wait);
        }
        let mut cpu = m68k::Cpu::new(self.model);
        cpu.pc = self.base + (start + wait) as u32;
        cpu.a[5] = self.a5;
        let mut cpu = Processor::M68k(Box::new(cpu));
        run_slice(&mut cpu, &mut bus, 500);
        if start == 0
            && self.rom.is_some()
            && let Processor::M68k(cpu) = &mut cpu
        {
            cpu.pc = 0x1000;
        }
        run_slice(&mut cpu, &mut bus, 20_000);
    }

    /// The group `name`: every opcode, then random programs.
    fn check(self, name: &str, streams: usize) {
        install();
        let len = self.profile.window.len();
        for text in m68k_opcodes(len) {
            self.translate(&text);
        }
        check(&format!("{name} opcodes"));
        let mut random = Random(1);
        for _ in 0..streams {
            self.translate(&m68k_stream(&mut random, len));
        }
        check(&format!("{name} streams"));
    }
}

#[test]
fn m68020() {
    Later {
        model: Model::M68020,
        profile: &FAST_RAM,
        base: 0x0080_0000,
        a5: 0,
        bank: None,
        ..FIDELITY
    }
    .check("68020", 8);
}

#[test]
fn m68020_without_a_rom() {
    Later {
        model: Model::M68020,
        profile: &FAST_RAM,
        base: 0x8000_0000,
        a5: 0,
        bank: None,
        rom: None,
    }
    .check("68020 without a ROM", 8);
}

#[test]
fn m68040() {
    FIDELITY.check("68040", 12);
}

/// As the board's firmware translates it.
#[test]
fn m68040_on_the_board() {
    Target::P4.select();
    FIDELITY.check("68040 on the board", 24);
}

/// Its text and its data are not where the Fidelity's are.
#[test]
fn m68040_elsewhere() {
    Target::P4.select();
    Later {
        base: 0x8000_0000,
        a5: 0x8000_5100,
        ..FIDELITY
    }
    .check("68040 elsewhere", 8);
}

#[test]
fn m68020_with_a_megabyte() {
    for (name, base, profile) in [
        ("low", 0x0040_0000, &BERLIN_PRO),
        ("high", 0x4000_0000, &MODULE),
    ] {
        Later {
            model: Model::M68020,
            profile,
            base,
            a5: 0,
            bank: None,
            rom: None,
        }
        .check(&format!("68020 with a megabyte, {name}"), 8);
    }
}

#[test]
fn m68030_at_zero() {
    for bank in [0x20_0000, 0x80_0000] {
        Later {
            model: Model::M68030,
            profile: &TOURNAMENT,
            base: 0,
            a5: 0,
            bank: Some((0x8000_0000, bank)),
            rom: None,
        }
        .check(&format!("68030 at zero, bank of {bank:#x}"), 8);
    }
}

#[test]
fn m68030_genius() {
    Later {
        model: Model::M68030,
        profile: &GENIUS,
        base: 0x8000_0000,
        a5: 0,
        bank: Some((0x4000_0000, 0x8_0000)),
        rom: Some((0x4_0000, 20)),
    }
    .check("68030 of the Genius", 8);
}

/// An MC68000 board, whose translation is of its ROM.
fn classic<const N: usize>(
    name: &str,
    (ram_base, ram_size): (u32, usize),
    attach: impl Fn(&mut Bus68k<'_>, &Arc<[u8; N]>),
) {
    install();
    let translate = |text: &[u8]| {
        let mut rom = Box::new([0xff; N]);
        for part in rom.chunks_mut(text.len()) {
            part.copy_from_slice(&text[..part.len()]);
        }
        // Data through A5: lea $ram_base+$1000.l,a5.
        rom[0x100..0x102].copy_from_slice(&[0x4b, 0xf9]);
        rom[0x102..0x106].copy_from_slice(&(ram_base + 0x1000).to_be_bytes());
        let rom: Arc<[u8; N]> = rom.into();
        let mut ram = vec![0; ram_size];
        let (mut pins, mut io) = (Pins::default(), Unwired(None));
        let mut bus = Bus68k::new(0xff_ffff, &mut pins, &mut io)
            .rom(0, &rom[..], 0)
            .ram(ram_base, &mut ram, 0);
        attach(&mut bus, &rom);
    };
    for text in m68k_opcodes(0x8000) {
        translate(&text);
    }
    check(&format!("{name} opcodes"));
    let mut random = Random(2);
    for _ in 0..8 {
        translate(&m68k_stream(&mut random, N));
    }
    check(&format!("{name} streams"));
}

#[test]
fn m68000() {
    use crate::jit68k::Classic;
    classic::<0x1_0000>("68000", (0x8_0000, 0x4000), |bus, rom| {
        Classic::attach(bus, rom, 0);
    });
    classic::<0x1_0000>("68000 from 0x3000", (0x12_0000, 0x8000), |bus, rom| {
        Classic::attach(bus, rom, 0x3000);
    });
    classic::<0x1_0000>("68000, the V5's second", (0x4_4000, 0x4000), |bus, rom| {
        Classic::attach(bus, rom, 0);
    });
    classic::<0x2_0000>("68000, the V5's first", (0x10_4000, 0x4000), |bus, rom| {
        Classic::attach(bus, rom, 0);
    });
}

#[test]
fn m68000_berlin() {
    classic::<0x2_0000>("68000 of the Berlin", (0x80_0000, 0x8_0000), |bus, rom| {
        let rom: Arc<[u8]> = rom.clone();
        crate::jit68k::Classic::attach_berlin(bus, &rom);
    });
}

/// The programs of the loops that wait: forms of `jit68k/translate.rs` one after the other.
#[test]
fn m68k_loops() {
    const RAM: u32 = 0x8000_0000;
    install();
    // Each with at most one word that follows it. None branches or needs a register's value.
    #[rustfmt::skip]
    const BODIES: [&[u16]; 14] = [
        &[0x7605], &[0x70ff], &[0x3028, 0x0010], &[0x3228, 0x0012], &[0x5a40], &[0xe558], &[0xe659],
        &[0x9240], &[0xb340], &[0x3401], &[0x3140, 0x0010], &[0x5268, 0x0012], &[0x4228, 0x0015],
        &[0xd368, 0x0ffe],
    ];
    let mut random = Random(3);
    for _ in 0..200 {
        let mut words = Vec::new();
        for _ in 0..=random.below(9) {
            words.extend_from_slice(random.one(&BODIES));
        }
        words.extend([0x4a28, 0x0020]); // tst.b 32(a0)
        words.push(0x6700 | (0u16.wrapping_sub(words.len() as u16 * 2 + 2) & 0xff)); // beq.s
        let rom: Vec<u8> = words.iter().flat_map(|word| word.to_be_bytes()).collect();
        let mut ram = vec![0; 0x2000];
        let (mut pins, mut io) = (Pins::default(), Unwired(None));
        let mut bus = Bus68k::new(u32::MAX, &mut pins, &mut io)
            .rom(0, &rom, 0)
            .ram(RAM, &mut ram, 0);
        let mut cpu = m68k::Cpu::new(Model::M68030);
        cpu.a[0] = RAM + 0x7f0;
        cpu.a[7] = RAM + 0xc00;
        let mut cpu = Processor::M68k(Box::new(cpu));
        run_slice(&mut cpu, &mut bus, 2000);
    }
    check("68k loops");
}

#[test]
fn h8() {
    install();
    for (name, part, len) in [
        ("H8, 512 bytes", h8::Part::H8323, 0x4000),
        ("H8, a kilobyte", h8::Part::H8325, 0x8000),
        ("H8, two kilobytes", h8::Part::H83216, 0xc000),
    ] {
        let mut random = Random(4);
        for text in 0..24 {
            // The reset vector, and bra to itself.
            let mut rom = vec![0x00, 0x02, 0x40, 0xfe];
            while rom.len() < len {
                let op = match text {
                    0..16 => (text << 12 | rom.len() >> 2 & 0xfff) as u16,
                    _ => random.next() as u16,
                };
                rom.extend(op.to_be_bytes());
                if text < 16 {
                    rom.extend([0xfd, 0x04]);
                }
            }
            let mut machine = h8::Core::new(part, &rom, 1_000_000, Unconnected);
            machine.run(0.0001, &|| false).expect("a loop");
        }
        check(name);
    }
}

#[test]
fn h8s() {
    install();
    let mut random = Random(5);
    for text in 0..12 {
        // The reset vector, and bra to itself.
        let mut rom = vec![0x00, 0x00, 0x00, 0x04, 0x40, 0xfe];
        while rom.len() < 0x8_0000 {
            let op = match text {
                // Two images for every opcode word.
                0..8 => (text * 0x2000 + (rom.len() - 6) / 6) as u16,
                _ => random.next() as u16,
            };
            rom.extend(op.to_be_bytes());
            if text < 8 {
                rom.extend(match op {
                    0x0100 => [0x6d, 0xf0],
                    0x01c0 => [0x50, 0x11],
                    0x7800..0x7880 => [0x6a, 0x28],
                    0x7880..0x7900 => [0x6b, 0x20],
                    _ => [0xdd, 0x00],
                });
                rom.extend([0x00, 0x00]);
            }
        }
        rom.truncate(0x8_0000);
        let mut cpu = h8s::Cpu::new(&rom);
        cpu.run(&mut Unconnected, 500, &|| false).expect("a loop");
    }
    check("H8S");
}

#[test]
fn avr() {
    install();
    let mut random = Random(6);
    for text in 0..48 {
        let mut words = vec![0xcfff]; // rjmp to itself
        while words.len() < 4096 {
            words.push(match text {
                0..32 => (text << 11 | words.len() >> 1) as u16,
                _ => random.next() as u16,
            });
            if text < 32 {
                words.push(0x0345);
            }
        }
        let flash: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
        let mut cpu = avr8::Cpu::new(avr8::flash_image(&flash));
        cpu.run_native(500);
    }
    check("AVR");
}

/// The SPARClite's boot code: copies the whole program to where the board runs it.
#[rustfmt::skip]
const SPARC_START: [u32; 17] = [
    0x0300ac00, // sethi 0xac00, %g1
    0x821060c0, // or %g1, 0xc0, %g1
    0x81886000, // wr %g1, 0x0, %psr
    0x01000000, // nop
    0x01000000, // nop
    0x01000000, // nop
    0x81902002, // wr %g0, 0x2, %wim
    0x030000a0, // sethi 0xa0, %g1
    0x05004040, // sethi 0x4040, %g2
    0x09000034, // sethi 0x34, %g4
    0x88112128, // or %g4, 0x128, %g4
    0x88a12004, // subcc %g4, 0x4, %g4
    0xca004004, // ld [%g1+%g4], %g5
    0x12bffffe, // bne, to subcc
    0xca208004, // st %g5, [%g2+%g4]
    0x81c08000, // jmp %g2
    0x01000000, // nop
];

#[test]
fn sparclite() {
    #[derive(Clone, Debug, PartialEq, Eq)]
    struct NoPins;
    impl sparclite::Port for NoPins {
        fn input(&self) -> u32 {
            0
        }
        fn output(&mut self, _: u32) {}
        fn pins(&self) -> (u32, u32) {
            (0, 0)
        }
        fn finish(&mut self, _: u32, _: u32, _: u32) {}
    }
    const TEXT: usize = 0xd128 / 4;
    install();
    let mut random = Random(7);
    for text in 0..12 {
        // An instruction of formats 2 or 3, on few registers, as a program has them; its
        // immediates and displacements small.
        let mut instruction = || {
            let any = random.next();
            let registers = any & (7 << 25 | 7 << 14 | 1 << 17);
            let immediate = match any >> 29 {
                0..4 => 0x2000 | any & 0x7f,
                4 => 0x3f80 | any & 0x7f,
                5 => 0x2000 | any & 0x1fff,
                _ => any & 7 | any & 0x10,
            };
            let op = random.next();
            match op & 15 {
                0 => 0x0080_0000 | (op >> 4 & 31) << 25 | op >> 9 & 0x1f, // bicc
                1 => 0x00bf_ffe0 | (op >> 4 & 31) << 25 | op >> 9 & 0x1f, // bicc, backwards
                2 => 0x0100_0000 | registers & (7 << 25) | op >> 8 & 0xffff, // sethi
                3 => 0x4000_0000 | op >> 8 & 0xff,                        // call
                4 => 0x0100_0000,                                         // nop
                5 => 0x81c0_0000 | registers & (15 << 14) | immediate,    // jmp
                // The loads and stores that there are, of an even register if it is a pair.
                6..11 => {
                    let kind = [0, 1, 2, 3, 4, 5, 6, 7, 9, 10][(op as usize >> 4) % 10];
                    let odd = if kind & 3 == 3 { 1 << 25 } else { 0 };
                    let base = if op & 1 == 0 {
                        registers
                    } else {
                        3 << 14 | registers & (7 << 25)
                    };
                    0xc000_0000 | base & !odd | kind << 19 | immediate
                }
                11 => 0x8000_0000 | registers | (op >> 4 & 63) << 19 | immediate,
                _ => 0x8000_0000 | registers | (op >> 4 & 23) << 19 | immediate,
            }
        };
        let mut words = vec![0x1080_0000, 0x0100_0000]; // ba to itself
        // As dense a program as this one would be too long to translate if it went on to the end.
        while words.len() < TEXT / 2 {
            words.push(instruction());
        }
        words.resize(TEXT, 0);
        if text < 2 {
            // Polling loops that count in a byte: `cpu/sparclite/jit/emit/counter.rs`.
            for at in (64..TEXT / 2).step_by(64) {
                words[at..at + 7].copy_from_slice(&[
                    0xd408_e241,
                    0x9402_a001,
                    0xd428_e241,
                    0xd010_e232,
                    0x808a_2200,
                    0x22bf_fffb,
                    0x0100_0000,
                ]);
                // And one that does not: ld [%g3+8], %o0 / cmp %o0, 0 / be back.
                words[at + 16..at + 20].copy_from_slice(&[
                    0xd000_e008,
                    0x80a2_2000,
                    0x02bf_fffe,
                    0x0100_0000,
                ]);
            }
        }
        let mut rom = vec![0; 0x10000];
        rom[..SPARC_START.len()].copy_from_slice(&SPARC_START);
        rom[0x28000 / 4..][..TEXT].copy_from_slice(&words);
        // Four chips, each with one byte of every word.
        let chips: Vec<u8> = (0..4)
            .flat_map(|lane| rom.iter().map(move |word| word.to_be_bytes()[lane]))
            .collect();
        let mut cpu = sparclite::Core::new(&chips, NoPins);
        cpu.run_until(1_000_000).expect("a copy, then a loop");
    }
    check("SPARClite");
}

/// A program that visits each of its pages in turn, and has random instructions beside its path.
/// It is translated once it has gone round long enough.
#[test]
fn arm() {
    #[derive(Clone)]
    struct NoPort;
    impl arm::Port for NoPort {
        fn read(&mut self, _: u32) -> u32 {
            0
        }
        fn write(&mut self, _: u32, _: u32, _: u32) {}
    }
    const PAGES: usize = 48;
    const PAGE: usize = 64;
    install();
    let mut random = Random(8);
    for (text, board) in [
        arm::Board::Saitek,
        arm::Board::Saitek,
        arm::Board::Tasc30,
        arm::Board::Tasc40,
        arm::Board::Module,
        arm::Board::Module,
    ]
    .into_iter()
    .enumerate()
    {
        for in_rom in [false, true] {
            let mut words = Vec::new();
            for page in 0..PAGES {
                let to = if page + 1 == PAGES {
                    1 - PAGES as i32
                } else {
                    1
                };
                let distance = to * PAGE as i32 - 2;
                words.push(0xea00_0000 | distance as u32 & 0x00ff_ffff); // b, to the next page
                for _ in 1..PAGE {
                    let any = random.next();
                    let op = random.next();
                    // Always, in three of four, and data processing in half of them.
                    let condition = if op & 3 == 0 {
                        op & 0xf000_0000
                    } else {
                        0xe000_0000
                    };
                    let kind = match op >> 2 & 15 {
                        0..8 => any & 0x03ff_ffff,
                        8..12 => 0x0400_0000 | any & 0x03ff_ffff,
                        12 | 13 => 0x0800_0000 | any & 0x01ff_ffff,
                        14 => 0x0a00_0000 | any & 0x3f,
                        _ => 0x0000_0090 | any & 0x003f_ff0f,
                    };
                    words.push(condition | kind);
                }
            }
            #[rustfmt::skip]
            let mut rom = vec![
                0xe51f_f004, // ldr pc, [pc, #-4]
                0x0200_0008, // .word 0x02000008
                0xe3a0_0506, // mov r0, #25165824
                0xe590_1000, // ldr r1, [r0]
                0xe1a0_0000, // mov r0, r0
                0xe28f_1a01, // add r1, pc, #4096: the program, from 0x101c on
                0xe3a0_2a01, // mov r2, #4096
                0xe3a0_3b03, // mov r3, #3072: its words
                0xe491_0004, // ldr r0, [r1], #4
                0xe482_0004, // str r0, [r2], #4
                0xe253_3001, // subs r3, r3, #1
                0x1aff_fffb, // bne, to ldr r0
                0xe51f_f004, // ldr pc, [pc, #-4]
                if in_rom { 0x0200_8000 } else { 0x1000 },
            ];
            rom.resize(0x40000 / 4, 0);
            rom[0x101c / 4..][..words.len()].copy_from_slice(&words);
            rom[0x8000 / 4..][..words.len()].copy_from_slice(&words);
            let rom: Vec<u8> = rom
                .iter()
                .flat_map(|word| u32::to_le_bytes(*word))
                .collect();
            let mut cpu = arm::Core::new(board, rom.into(), NoPort);
            // Short slices keep each instruction an entry of its own.
            let slice = if text & 1 == 0 { 500 } else { 100 };
            for _ in 0..4_000_000 / slice {
                cpu.run(slice).expect("a loop");
            }
        }
    }
    check("ARM");
}

/// The machine's reply to 1.Na3, which its search finds.
fn machine(set: &str) {
    use crate::{machines, rom};
    use femtochess_engines::Limits;
    use shakmaty::{Chess, Position, uci::UciMove};
    install();
    let archive = femtochess_test_support::rom_archive(rom::archive_set(set));
    let bytes = rom::load_set(&archive, set).expect("a complete archive");
    let mut engine = machines::engine(set, &bytes).expect("a machine");
    let start = Chess::default();
    let mut position = start.clone();
    let played: UciMove = "b1a3".parse().expect("a move");
    position.play_unchecked(played.to_move(&position).expect("a legal move"));
    let reply = engine.go(&position, &[start, position.clone()], &Limits::default());
    assert!(position.is_legal(reply.expect("a reply").best), "{set}");
    check(set);
}

macro_rules! machines {
    ($($(#[$when:meta])* $family:ident: $set:literal;)*) => {
        mod machine {
            $(
                $(#[$when])*
                #[test]
                #[ignore = "needs the ROMs"]
                fn $family() {
                    super::machine($set);
                }
            )*

            /// As the board's firmware translates it.
            #[cfg(not(feature = "m68k-jit-check"))]
            #[test]
            #[ignore = "needs the ROMs"]
            fn m68040() {
                super::Target::P4.select();
                super::machine("feagv11");
            }
        }
    };
}

// The checked builds compare the whole memory after each entry: hours, with half a megabyte or
// with a fast processor.
machines! {
    h8: "gk2000";
    h8s: "ssapphire";
    avr: "avrmax";
    arm: "risc2500";
    sparclite: "osa_sparc";
    m68000: "fdes2265";
    #[cfg(not(feature = "m68k-jit-check"))]
    m68000_with_half_a_megabyte: "berl16";
    m68020: "feagv7";
    #[cfg(not(feature = "m68k-jit-check"))]
    m68020_with_a_megabyte: "lyon32";
    #[cfg(not(feature = "m68k-jit-check"))]
    m68030_at_zero: "lyon32t";
    #[cfg(not(feature = "m68k-jit-check"))]
    m68030_with_a_hash_bank: "gen32";
}
