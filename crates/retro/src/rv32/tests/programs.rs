//! The same small program for each processor, run through its machine code's whole life: found busy,
//! translated, profiled during a search, and its hot part compiled a second time.
//!
//! The program fills a table with a sequence of bytes, sorts it, sums it up in a subroutine, and
//! starts again with the next bytes. Every native entry is replayed by the interpreter. The words
//! are written out so that no assembler is needed; those of the AVR, the ARM and the SPARC come
//! from LLVM's.

use super::host;
use crate::bus68k::{Bus68k, Io68k, Pins, run_slice};
use crate::cpu::{arm, avr8, h8, h8s, sparclite};
use crate::eag68k::EAG_040;
use crate::jit68k::{FAST_RAM, JitProfile, Target};
use crate::modular::{MODULE, TOURNAMENT};
use m68k::{Model, Processor, Size};
use std::sync::Arc;

/// Runs `slice` in the search until the second translation has been entered often enough to have
/// gone through all of the program.
fn until_hot(mut slice: impl FnMut()) {
    host::install();
    crate::rv32::with_search(|| {
        for _ in 0..200_000 {
            slice();
            if host::entries().second >= 500 {
                return;
            }
        }
        panic!("no second translation: {:?}", host::entries());
    });
}

#[rustfmt::skip]
const H8: [u16; 55] = [
    0x0002, // the reset vector
    0x7907, 0xff80, // mov.w #0xff80,r7
    0x7906, 0x0001, // mov.w #1,r6
    0x7900, 0xfc00, // mov.w #0xfc00,r0
    0xf920, // mov.b #32,r1l
    0x100e, // shll.b r6l
    0x1206, // rotxl.b r6h
    0x4404, // bcc even
    0xfa2d, // mov.b #0x2d,r2l
    0x15ae, // xor.b r2l,r6l
    0x0cea, // mov.b r6l,r2l
    0x086a, // add.b r6h,r2l
    0x688a, // mov.b r2l,@r0
    0x0b00, // adds #1,r0
    0x1a09, // dec.b r1l
    0x46ea, // bne fill
    0xf91f, // mov.b #31,r1l
    0x7900, 0xfc00, // mov.w #0xfc00,r0
    0x0c91, // mov.b r1l,r1h
    0x6c0a, // mov.b @r0+,r2l
    0x6802, // mov.b @r0,r2h
    0x1c2a, // cmp.b r2h,r2l
    0x4306, // bls sorted
    0x6e82, 0xffff, // mov.b r2h,@(-1,r0)
    0x688a, // mov.b r2l,@r0
    0x1a01, // dec.b r1h
    0x46ee, // bne inner
    0x1a09, // dec.b r1l
    0x46e4, // bne pass
    0x5e00, 0x004a, // jsr @sum
    0x40c0, // bra outer
    0x6df1, // push.w r1
    0x7900, 0xfc00, // mov.w #0xfc00,r0
    0x7903, 0x0000, // mov.w #0,r3
    0xf910, // mov.b #16,r1l
    0x6d02, // mov.w @r0+,r2
    0x0923, // add.w r2,r3
    0x0ea3, // addx.b r2l,r3h
    0x50a3, // mulxu.b r2l,r3
    0x1283, // rotl.b r3h
    0x703b, // bset #3,r3l
    0x1a09, // dec.b r1l
    0x46f0, // bne add
    0x6b83, 0xfc40, // mov.w r3,@0xfc40
    0x6d71, // pop.w r1
    0x5470, // rts
];

struct Unconnected;
impl h8::Board for Unconnected {}
impl h8s::Board for Unconnected {}
impl avr8::Bus for Unconnected {}

#[test]
fn h8() {
    let rom: Vec<u8> = H8.iter().flat_map(|word| word.to_be_bytes()).collect();
    let mut machine = h8::Core::new(h8::Part::H8325, &rom, 1_000_000, Unconnected);
    until_hot(|| machine.run(0.0005, &|| false).expect("the program runs on"));
}

#[rustfmt::skip]
const H8S: [u16; 60] = [
    0x0000, 0x0004, // the reset vector
    0x7a07, 0x00ff, 0xfc00, // mov.l #0xfffc00,er7
    0x7906, 0x0001, // mov.w #1,r6
    0x7a00, 0x00ff, 0xdd00, // mov.l #0xffdd00,er0
    0xf920, // mov.b #32,r1l
    0x100e, // shll.b r6l
    0x1206, // rotxl.b r6h
    0x4404, // bcc even
    0xfa2d, // mov.b #0x2d,r2l
    0x15ae, // xor.b r2l,r6l
    0x0cea, // mov.b r6l,r2l
    0x086a, // add.b r6h,r2l
    0x688a, // mov.b r2l,@er0
    0x0b00, // adds #1,er0
    0x1a09, // dec.b r1l
    0x46ea, // bne fill
    0xf91f, // mov.b #31,r1l
    0x7a00, 0x00ff, 0xdd00, // mov.l #0xffdd00,er0
    0x0c91, // mov.b r1l,r1h
    0x6c0a, // mov.b @er0+,r2l
    0x6802, // mov.b @er0,r2h
    0x1c2a, // cmp.b r2h,r2l
    0x4306, // bls sorted
    0x6e82, 0xffff, // mov.b r2h,@(-1,er0)
    0x688a, // mov.b r2l,@er0
    0x1a01, // dec.b r1h
    0x46ee, // bne inner
    0x1a09, // dec.b r1l
    0x46e2, // bne pass
    0x5e00, 0x0052, // jsr @sum
    0x40bc, // bra outer
    0x6df1, // push.w r1
    0x7a00, 0x00ff, 0xdd00, // mov.l #0xffdd00,er0
    0x7903, 0x0000, // mov.w #0,r3
    0xf910, // mov.b #16,r1l
    0x6d02, // mov.w @er0+,r2
    0x0923, // add.w r2,r3
    0x0ea3, // addx.b r2l,r3h
    0x50a3, // mulxu.b r2l,r3
    0x1283, // rotl.b r3h
    0x703b, // bset #3,r3l
    0x1a09, // dec.b r1l
    0x46f0, // bne add
    0x6b83, 0xdd40, // mov.w r3,@0xdd40
    0x6d71, // pop.w r1
    0x5470, // rts
];

#[test]
fn h8s() {
    let mut rom: Vec<u8> = H8S.iter().flat_map(|word| word.to_be_bytes()).collect();
    rom.resize(0x80000, 0xff);
    let mut cpu = h8s::Cpu::new(&rom);
    until_hot(|| {
        cpu.run(&mut Unconnected, 500, &|| false)
            .expect("the program runs on");
    });
}

#[rustfmt::skip]
const AVR: [u16; 57] = [
    0xef0f, // ldi r16, 0xff
    0xbf0d, // out SPL, r16
    0xe004, // ldi r16, 0x04
    0xbf0e, // out SPH, r16
    0xe041, // ldi r20, 1
    0xe050, // ldi r21, 0
    0x2411, // clr r1
    0xe0a0, // ldi r26, 0x00
    0xe0b1, // ldi r27, 0x01
    0xe220, // ldi r18, 32
    0x0f44, // lsl r20
    0x1f55, // rol r21
    0xf410, // brcc .+4
    0xe23d, // ldi r19, 0x2d
    0x2743, // eor r20, r19
    0x2e04, // mov r0, r20
    0x0e05, // add r0, r21
    0x920d, // st X+, r0
    0x952a, // dec r18
    0xf7b1, // brne .-20
    0xe12f, // ldi r18, 31
    0xe0c0, // ldi r28, 0x00
    0xe0d1, // ldi r29, 0x01
    0x2f32, // mov r19, r18
    0x8168, // ld r22, Y
    0x8179, // ldd r23, Y+1
    0x1776, // cp r23, r22
    0xf410, // brcc .+4
    0x8369, // std Y+1, r22
    0x8378, // st Y, r23
    0x9621, // adiw r28, 1
    0x953a, // dec r19
    0xf7b9, // brne .-18
    0x952a, // dec r18
    0xf791, // brne .-28
    0xd001, // rcall .+2
    0xcfe2, // rjmp .-60
    0x932f, // push r18
    0xe0e0, // ldi r30, 0x00
    0xe0f1, // ldi r31, 0x01
    0x2788, // clr r24
    0x2799, // clr r25
    0xe220, // ldi r18, 32
    0x9001, // ld r0, Z+
    0x0d80, // add r24, r0
    0x1d91, // adc r25, r1
    0x9582, // swap r24
    0x9596, // lsr r25
    0x9587, // ror r24
    0x952a, // dec r18
    0xf7c1, // brne .-16
    0x9380, 0x0140, // sts 0x0140, r24
    0x9390, 0x0141, // sts 0x0141, r25
    0x912f, // pop r18
    0x9508, // ret
];

#[test]
fn avr() {
    let flash: Vec<u8> = AVR.iter().flat_map(|word| word.to_le_bytes()).collect();
    let mut cpu = avr8::Cpu::new(avr8::flash_image(&flash));
    until_hot(|| {
        // As the machine's own loop does.
        let mut used = 0;
        while used < 500 {
            used += cpu.run_native(500 - used);
            if used < 500 {
                used += cpu.step(&mut Unconnected);
            }
        }
    });
}

/// The start, in ROM and seen at zero: maps the RAM, copies the program to 0x1000 and goes there.
#[rustfmt::skip]
const ARM: [u32; 45] = [
    0xe51ff004, // ldr pc, [pc, #-0x4]
    0x02000008, // .word 0x02000008
    0xe3a00506, // mov r0, #25165824
    0xe5901000, // ldr r1, [r0]
    0xe1a00000, // mov r0, r0
    0xe28f1024, // add r1, pc, #36: the program
    0xe3a02a01, // mov r2, #4096
    0xe3a0301d, // mov r3, #29
    0xe4910004, // ldr r0, [r1], #4
    0xe4820004, // str r0, [r2], #4
    0xe2533001, // subs r3, r3, #1
    0x1afffffb, // bne 0x20
    0xe3a0d902, // mov sp, #32768
    0xe3a0c901, // mov r12, #16384
    0xe3a0b001, // mov r11, #1
    0xe3a0fa01, // mov pc, #4096
    // The program.
    0xe1a0000c, // mov r0, r12
    0xe3a01020, // mov r1, #32
    0xe02bb68b, // eor r11, r11, r11, lsl #13
    0xe02bb8ab, // eor r11, r11, r11, lsr #17
    0xe02bb28b, // eor r11, r11, r11, lsl #5
    0xe4c0b001, // strb r11, [r0], #1
    0xe2511001, // subs r1, r1, #1
    0x1afffff9, // bne 0x48
    0xe3a0101f, // mov r1, #31
    0xe1a0000c, // mov r0, r12
    0xe1a02001, // mov r2, r1
    0xe4d03001, // ldrb r3, [r0], #1
    0xe5d04000, // ldrb r4, [r0]
    0xe1530004, // cmp r3, r4
    0x85404001, // strbhi r4, [r0, #-0x1]
    0x85c03000, // strbhi r3, [r0]
    0xe2522001, // subs r2, r2, #1
    0x1afffff8, // bne 0x6c
    0xe2511001, // subs r1, r1, #1
    0x1afffff4, // bne 0x64
    0xeb000000, // bl 0x98
    0xeaffffe9, // b 0x40
    0xe92d4030, // push {r4, r5, lr}
    0xe89c003c, // ldm r12, {r2, r3, r4, r5}
    0xe0922003, // adds r2, r2, r3
    0xe0a443e5, // adc r4, r4, r5, ror #7
    0xe0253492, // mla r5, r2, r4, r3
    0xe58c5020, // str r5, [r12, #0x20]
    0xe8bd8030, // pop {r4, r5, pc}
];

#[test]
fn arm() {
    #[derive(Clone)]
    struct NoIo;
    impl arm::Port for NoIo {
        fn read(&mut self, _: u32) -> u32 {
            0
        }
        fn write(&mut self, address: u32, _: u32, _: u32) {
            panic!("a write outside the RAM, at {address:#x}")
        }
    }
    let rom: Vec<u8> = ARM.iter().flat_map(|word| word.to_le_bytes()).collect();
    let mut cpu = arm::Core::new(arm::Board::Saitek, rom.into(), NoIo);
    until_hot(|| {
        cpu.run(500).expect("the program runs on");
    });
}

/// The start: copies the program to where the board runs it.
#[rustfmt::skip]
const SPARC_START: [u32; 16] = [
    0x0300ac00, // sethi 0xac00, %g1
    0x821060c0, // or %g1, 0xc0, %g1
    0x81886000, // wr %g1, 0x0, %psr
    0x01000000, // nop
    0x01000000, // nop
    0x01000000, // nop
    0x81902002, // wr %g0, 0x2, %wim
    0x030000a0, // sethi 0xa0, %g1
    0x05004040, // sethi 0x4040, %g2
    0x88102100, // mov 0x100, %g4
    0x88a12004, // subcc %g4, 0x4, %g4
    0xca004004, // ld [%g1+%g4], %g5
    0x12bffffe, // bne 0x28
    0xca208004, // st %g5, [%g2+%g4]
    0x81c08000, // jmp %g2
    0x01000000, // nop
];
#[rustfmt::skip]
const SPARC: [u32; 50] = [
    0x07004010, // sethi 0x4010, %g3
    0x0d004020, // sethi 0x4020, %g6
    0x1d00401c, // sethi 0x401c, %sp
    0xa2102001, // mov 0x1, %l1
    0x90102000, // mov 0x0, %o0
    0x932c600d, // sll %l1, 0xd, %o1
    0xa21c4009, // xor %l1, %o1, %l1
    0x93346011, // srl %l1, 0x11, %o1
    0xa21c4009, // xor %l1, %o1, %l1
    0x932c6005, // sll %l1, 0x5, %o1
    0xa21c4009, // xor %l1, %o1, %l1
    0xe228c008, // stb %l1, [%g3+%o0]
    0x90022001, // add %o0, 0x1, %o0
    0x80a22020, // cmp %o0, 0x20
    0x12bffff7, // bne 0x14
    0x01000000, // nop
    0x9410201f, // mov 0x1f, %o2
    0x90100003, // mov %g3, %o0
    0x9610000a, // mov %o2, %o3
    0xd80a0000, // ldub [%o0], %o4
    0xda0a2001, // ldub [%o0+0x1], %o5
    0x80a3000d, // cmp %o4, %o5
    0x28800005, // bleu,a 0x6c
    0x96a2e001, // subcc %o3, 0x1, %o3
    0xda2a0000, // stb %o5, [%o0]
    0xd82a2001, // stb %o4, [%o0+0x1]
    0x96a2e001, // subcc %o3, 0x1, %o3
    0x12bffff8, // bne 0x4c
    0x90022001, // add %o0, 0x1, %o0
    0x94a2a001, // subcc %o2, 0x1, %o2
    0x12bffff3, // bne 0x44
    0x01000000, // nop
    0x40000005, // call 0x94
    0x90100003, // mov %g3, %o0
    0xd020e020, // st %o0, [%g3+0x20]
    0x10bfffe1, // ba 0x10
    0xd021bff8, // st %o0, [%g6+-0x8]
    0x9de3bfa0, // save %sp, -0x60, %sp
    0xe0060000, // ld [%i0], %l0
    0xe2062004, // ld [%i0+0x4], %l1
    0xe41e2008, // ldd [%i0+0x8], %l2
    0xa0840011, // addcc %l0, %l1, %l0
    0xa4448013, // addx %l2, %l3, %l2
    0xa8540012, // umul %l0, %l2, %l4
    0xea10e002, // lduh [%g3+0x2], %l5
    0xec48e005, // ldsb [%g3+0x5], %l6
    0xa81d0015, // xor %l4, %l5, %l4
    0xb0250016, // sub %l4, %l6, %i0
    0x81c7e008, // ret
    0x91ee2001, // restore %i0, 0x1, %o0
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
        fn finish(&mut self, output: u32, _: u32, _: u32) {
            panic!("an output, {output:#x}")
        }
    }
    let mut rom = vec![0; 0x10000];
    rom[..SPARC_START.len()].copy_from_slice(&SPARC_START);
    rom[0x28000 / 4..][..SPARC.len()].copy_from_slice(&SPARC);
    // Four chips, each with one byte of every word.
    let chips: Vec<u8> = (0..4)
        .flat_map(|lane| rom.iter().map(move |word| word.to_be_bytes()[lane]))
        .collect();
    let mut cpu = sparclite::Core::new(&chips, NoPins);
    let mut now = 0;
    until_hot(|| {
        now += 500;
        cpu.run_until(now).expect("the program runs on");
    });
}

/// With A6 on the table, A7 on a stack and D7 as the start of the sequence.
#[rustfmt::skip]
const M68K: [u16; 44] = [
    0x204e, // movea.l a6,a0
    0x701f, // moveq #31,d0
    0x2207, // move.l d7,d1
    0xeb89, // lsl.l #5,d1
    0xb387, // eor.l d1,d7
    0x0687, 0x9e37, 0x79b9, // addi.l #0x9e3779b9,d7
    0x4847, // swap d7
    0x10c7, // move.b d7,(a0)+
    0x51c8, 0xffee, // dbra d0,fill
    0x701e, // moveq #30,d0
    0x204e, // movea.l a6,a0
    0x721e, // moveq #30,d1
    0x1418, // move.b (a0)+,d2
    0xb410, // cmp.b (a0),d2
    0x6306, // bls.s sorted
    0x1150, 0xffff, // move.b (a0),-1(a0)
    0x1082, // move.b d2,(a0)
    0x51c9, 0xfff2, // dbra d1,inner
    0x51c8, 0xffea, // dbra d0,pass
    0x6102, // bsr.s sum
    0x60ca, // bra.s outer
    0x204e, // movea.l a6,a0
    0x7600, // moveq #0,d3
    0x700f, // moveq #15,d0
    0x3818, // move.w (a0)+,d4
    0xd644, // add.w d4,d3
    0xe75b, // rol.w #3,d3
    0x0803, 0x0002, // btst #2,d3
    0x6702, // beq.s clear
    0x4643, // not.w d3
    0x51c8, 0xfff0, // dbra d0,add
    0x3d43, 0x0040, // move.w d3,64(a6)
    0x2d47, 0x0044, // move.l d7,68(a6)
    0x4e75, // rts
];

/// No device, and what the machine tells the translator.
struct NoIo(Option<&'static JitProfile>);
impl Io68k for NoIo {
    fn jit_profile(&self) -> Option<&'static JitProfile> {
        self.0
    }
    fn read(&mut self, _: &mut Pins, address: u32, _: Size) -> u32 {
        panic!("a read outside the memories, at {address:#x}")
    }
    fn write(&mut self, _: &mut Pins, address: u32, _: Size, _: u32) {
        panic!("a write outside the memories, at {address:#x}")
    }
}

fn m68k_bytes() -> Vec<u8> {
    M68K.iter().flat_map(|word| word.to_be_bytes()).collect()
}

/// A later processor with the program in its RAM, `at` that offset, and its data outside what
/// is translated.
fn in_ram(model: Model, profile: &'static JitProfile, base: u32, at: usize, a5: u32) {
    let table = base + if at < 0x4000 { 0x5000 } else { 0x1_0000 };
    let program = m68k_bytes();
    let mut ram = vec![0xff; profile.ram];
    ram[at..at + program.len()].copy_from_slice(&program);
    let rom = vec![0u32; 0x40000 / 4];
    let (mut pins, mut io) = (Pins::default(), NoIo(Some(profile)));
    let mut bus = Bus68k::new(u32::MAX, &mut pins, &mut io).ram(base, &mut ram, 0);
    // The machine at zero has its ROM elsewhere.
    if base != 0 {
        bus = bus.rom(0, bytemuck::cast_slice(&rom), 0);
    }
    let mut cpu = m68k::Cpu::new(model);
    cpu.pc = base + at as u32;
    cpu.a[5] = a5;
    cpu.a[6] = table;
    cpu.a[7] = table + 0x800;
    cpu.d[7] = 1;
    let mut cpu = Processor::M68k(Box::new(cpu));
    until_hot(|| {
        run_slice(&mut cpu, &mut bus, 500);
    });
}

#[test]
fn m68020() {
    in_ram(Model::M68020, &FAST_RAM, 0x0080_0000, 0x200, 0);
}

/// The Fidelity's layout, which goes by addresses and by A5, on a PC and on the board.
#[test]
fn m68040() {
    const BASE: u32 = 0x0101_8000;
    in_ram(Model::M68040, &EAG_040, BASE, 0x200, BASE + 0x4ce0);
}

#[test]
fn m68040_in_the_layout_of_the_board() {
    const BASE: u32 = 0x0101_8000;
    Target::P4.select();
    in_ram(Model::M68040, &EAG_040, BASE, 0x200, BASE + 0x4ce0);
}

/// Mephisto's 68020 modules and tournament machines, whose search runs in the middle of the RAM.
#[test]
fn m68020_with_a_megabyte() {
    in_ram(Model::M68020, &MODULE, 0x4000_0000, 0xe6000, 0);
}

#[test]
fn m68030_at_zero() {
    in_ram(Model::M68030, &TOURNAMENT, 0, 0x6000, 0);
}

/// An MC68000 with the program in a ROM of `N` bytes.
fn in_rom<const N: usize>(
    ram_base: u32,
    ram_size: usize,
    attach: impl Fn(&mut Bus68k<'_>, &Arc<[u8; N]>),
) {
    const AT: u32 = 0x200;
    let mut rom = Box::new([0xff; N]);
    let program = m68k_bytes();
    rom[AT as usize..][..program.len()].copy_from_slice(&program);
    let rom: Arc<[u8; N]> = rom.into();
    let mut ram = vec![0; ram_size];
    let (mut pins, mut io) = (Pins::default(), NoIo(None));
    let mut bus = Bus68k::new(0xff_ffff, &mut pins, &mut io)
        .rom(0, &rom[..], 0)
        .ram(ram_base, &mut ram, 0);
    let mut cpu = m68k::m68000::Cpu::new();
    cpu.pc = AT;
    cpu.set_prefetch([M68K[0], M68K[1]]);
    cpu.a[6] = ram_base + 0x1000;
    cpu.ssp = ram_base + 0x2000;
    cpu.d[7] = 1;
    let mut cpu = Processor::M68000(cpu);
    host::install();
    until_hot(|| {
        attach(&mut bus, &rom);
        run_slice(&mut cpu, &mut bus, 500);
    });
}

#[test]
fn m68000() {
    in_rom::<0x10000>(0x8_0000, 0x4000, |bus, rom| {
        crate::jit68k::Classic::attach(bus, rom, 0);
    });
}

/// The Berlin, whose clock counts instructions.
#[test]
fn m68000_with_half_a_megabyte() {
    in_rom::<0x20000>(0x80_0000, 0x8_0000, |bus, rom| {
        let rom: Arc<[u8]> = rom.clone();
        crate::jit68k::Classic::attach_berlin(bus, &rom);
    });
}

/// A loop that waits for a byte to change, and works on words meanwhile: it has a translation of its
/// own, which runs whole rounds. Its subroutine comes first, as one after the loop would hide the
/// loop from its discovery.
#[test]
fn m68030_polling_loop() {
    #[rustfmt::skip]
    const LOOP: [u16; 18] = [
        0x7607, // moveq #7,d3
        0x4e75, // rts
        0x3028, 0x0010, // the start: move.w 16(a0),d0
        0x5a40, // addq.w #5,d0
        0xe558, // rol.w #2,d0
        0x9240, // sub.w d0,d1
        0xb340, // eor.w d1,d0
        0x3140, 0x0010, // move.w d0,16(a0)
        0x5268, 0x0012, // addq.w #1,18(a0)
        0x3f01, // move.w d1,-(a7)
        0x61e4, // bsr.s, to the subroutine
        0x341f, // move.w (a7)+,d2
        0x4a28, 0x0020, // tst.b 32(a0)
        0x67e0, // beq.s, to the start
    ];
    const RAM: u32 = 0x8000_0000;
    host::install();
    let rom: Vec<u8> = LOOP.iter().flat_map(|word| word.to_be_bytes()).collect();
    let mut ram = vec![0; 0x1000];
    let (mut pins, mut io) = (Pins::default(), NoIo(None));
    let mut bus = Bus68k::new(u32::MAX, &mut pins, &mut io)
        .rom(0, &rom, 0)
        .ram(RAM, &mut ram, 0);
    let mut cpu = m68k::Cpu::new(Model::M68030);
    cpu.pc = 4;
    cpu.a[0] = RAM + 0x800;
    cpu.a[7] = RAM + 0xc00;
    let mut cpu = Processor::M68k(Box::new(cpu));
    for _ in 0..200 {
        run_slice(&mut cpu, &mut bus, 2000);
    }
    assert!(host::entries().loops >= 100, "{:?}", host::entries());
}
