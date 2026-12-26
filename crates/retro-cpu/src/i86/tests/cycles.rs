//! The clock cycles, and the V20's own instructions.

use super::*;

#[test]
fn the_8086s_cycle_counts() {
    let cases: &[(&[u8], u32)] = &[
        (&[0x90], 2),
        (&[0xb8, 0x34, 0x12], 4),
        (&[0x8a, 0x07], 8 + 5),
        (&[0x88, 0x40, 0x12], 9 + 11),
        (&[0x01, 0xd8], 3),
        (&[0x01, 0x07], 16 + 5),
        (&[0x31, 0x07], 9 + 5),
        (&[0x39, 0x07], 9 + 5),
        (&[0x3c, 0x05], 4),
        (&[0x80, 0x3f, 0x05], 10 + 5),
        (&[0x80, 0x07, 0x05], 17 + 5),
        (&[0x40], 2),
        (&[0xfe, 0x07], 15 + 5),
        (&[0x50], 15),
        (&[0x58], 12),
        (&[0xff, 0x37], 24 + 5),
        (&[0xf6, 0xe3], 70),
        (&[0xf7, 0xe3], 118),
        (&[0xd0, 0xe0], 2),
        (&[0xd1, 0x27], 15 + 5),
        (&[0xd2, 0xe0], 8 + 4 * 3),
        (&[0xeb, 0x00], 15),
        (&[0xe9, 0x00, 0x00], 15),
        (&[0xe8, 0x00, 0x00], 19),
        (&[0xc3], 20),
        (&[0xa4], 18),
        (&[0xf3, 0xa4], 2 + 3 * 18),
        (&[0x8d, 0x40, 0x04], 2 + 11),
        (&[0xcd, 0x21], 0),
        (&[0x9c], 14),
        (&[0x9d], 12),
        (&[0xf8], 2),
        (&[0xd4, 0x0a], 83),
        (&[0xd5, 0x0a], 60),
        (&[0x26, 0x8a, 0x07], 2 + 8 + 5),
        (&[0xe4, 0x00], 10),
        (&[0xee], 8),
        (&[0xc4, 0x07], 24 + 5),
        (&[0x8e, 0xd8], 2),
        (&[0x06], 14),
        (&[0x98], 2),
        (&[0x99], 5),
        (&[0xd7], 11),
    ];
    for &(code, cycles) in cases {
        let (mut cpu, mut bus) = machine::<false>(code);
        cpu.set_reg(CX, 3);
        cpu.set_reg(AX, 100);
        cpu.set_reg(BX, 0x10);
        assert_eq!(cpu.step(&mut bus), cycles, "{code:02x?}");
    }
    // LOOP taken 17, not 5; IRET 32 and POPF's 12.
    let (mut cpu, mut bus) = machine::<false>(&[0xe2, 0xfe]);
    cpu.set_reg(CX, 2);
    assert_eq!(cpu.step(&mut bus), 17);
    assert_eq!(cpu.step(&mut bus), 5);
    let (mut cpu, mut bus) = machine::<false>(&[0xcf]);
    assert_eq!(cpu.step(&mut bus), 44);
}

#[test]
fn the_v20s_cycles_and_prefetch_queue() {
    // MUL BL (30; the queue empty after the jump to the code), MOV AX,imm (4, three bytes
    // fetched at 4 each: 16, then a byte queued), NOP (3), NOP (3 + 4), MUL BL (30, its
    // spare cycles fill the queue), NOP, NOP (3 each).
    let (mut cpu, mut bus) = machine::<true>(&[
        0xf6, 0xe3, 0xb8, 0x34, 0x12, 0x90, 0x90, 0xf6, 0xe3, 0x90, 0x90,
    ]);
    let cycles: Vec<u32> = (0..7).map(|_| cpu.step(&mut bus)).collect();
    assert_eq!(cycles, [30, 16, 3, 7, 30, 3, 3]);
    // A near jump empties the queue: MUL (30), JMP (15), MUL (30: its two bytes fetched
    // within its cycles).
    let (mut cpu, mut bus) = machine::<true>(&[0xf6, 0xe3, 0xe9, 0x00, 0x00, 0xf6, 0xe3]);
    let cycles: Vec<u32> = (0..3).map(|_| cpu.step(&mut bus)).collect();
    assert_eq!(cycles, [30, 15, 30]);
    // An interrupt: the PUSHF it makes (12), then the handler's NOP with an empty queue.
    let (mut cpu, mut bus) = machine::<true>(&[0x90]);
    bus.set_vector(0xff, 0x0040, 0x0000);
    bus.load(0x400, &[0x90]);
    cpu.set_flags(INTERRUPT);
    cpu.hold_irq();
    assert_eq!(cpu.step(&mut bus), 12 + 3 + 4);
}

#[test]
fn the_v20s_80186_instructions() {
    // PUSHA; POPA; PUSH 0x1234; PUSH -2; IMUL AX,BX,0x10 (6B C3 10); IMUL CX,DX,0x300
    // (69 CA 00 03); ENTER 8,0 (C8 08 00 00); LEAVE (C9); BOUND AX,[BX] (62 07)
    let code = [
        0x60, 0x61, 0x68, 0x34, 0x12, 0x6a, 0xfe, 0x6b, 0xc3, 0x10, 0x69, 0xca, 0x00, 0x03, 0xc8,
        0x08, 0x00, 0x00, 0xc9, 0x62, 0x07,
    ];
    let (mut cpu, mut bus) = machine::<true>(&code);
    for (r, v) in [
        (AX, 1),
        (CX, 2),
        (DX, 3),
        (BX, 4),
        (BP, 6),
        (SI, 7),
        (DI, 8),
    ] {
        cpu.set_reg(r, v);
    }
    cpu.step(&mut bus);
    assert_eq!(cpu.reg(SP), 0xf000 - 16);
    assert_eq!(bus.word(0xf000 - 10), 0xf000);
    for r in [AX, CX, DX, BX, BP, SI, DI] {
        cpu.set_reg(r, 0);
    }
    cpu.step(&mut bus);
    assert_eq!(
        [AX, CX, DX, BX, SP, BP, SI, DI].map(|r| cpu.reg(r)),
        [1, 2, 3, 4, 0xf000, 6, 7, 8]
    );
    run(&mut cpu, &mut bus, 2);
    assert_eq!(bus.word(0xeffe), 0x1234);
    assert_eq!(bus.word(0xeffc), 0xfffe);
    cpu.step(&mut bus);
    assert_eq!(cpu.reg(AX), 0x40);
    cpu.step(&mut bus);
    assert_eq!(cpu.reg(CX), 0x900);
    let sp = cpu.reg(SP);
    cpu.step(&mut bus);
    assert_eq!(cpu.reg(BP), sp - 2);
    assert_eq!(cpu.reg(SP), sp - 2 - 8);
    cpu.step(&mut bus);
    assert_eq!((cpu.reg(SP), cpu.reg(BP)), (sp, 6));
    // BOUND: AX (0x40) outside [0x10, 0x20] traps to 5.
    bus.set_word(0x30004, 0x0010);
    bus.set_word(0x30006, 0x0020);
    bus.set_vector(5, 0x0070, 0x0000);
    cpu.step(&mut bus);
    assert_eq!(cpu.sreg(CS), 0x70);
}

#[test]
fn a_nested_frame_copies_the_outer_frames_pointers_above_its_memory() {
    // ENTER 8,2 with BP at an outer frame, whose own pointer to a further one is below it.
    let (mut cpu, mut bus) = machine::<true>(&[0xc8, 0x08, 0x00, 0x02]);
    let stack = u32::from(cpu.sreg(SS)) << 4;
    let sp = cpu.reg(SP);
    cpu.set_reg(BP, 0x2000);
    bus.set_word(stack + 0x1ffe, 0x3000);
    cpu.step(&mut bus);
    let at = |bus: &TestBus, below: u16| bus.word(stack + u32::from(sp - below));
    assert_eq!([2, 4, 6].map(|n| at(&bus, n)), [0x2000, 0x3000, sp - 2]);
    assert_eq!((cpu.reg(BP), cpu.reg(SP)), (sp - 2, sp - 6 - 8));
}

#[test]
fn the_v20s_bit_instructions() {
    // TEST1 AL,CL (0F 10 C0); SET1 BYTE [BX],3 (0F 1C 07 03); CLR1 AX,CL (0F 13 C0);
    // NOT1 WORD [BX],15 (0F 1F 07 0F)
    let code = [
        0x0f, 0x10, 0xc0, 0x0f, 0x1c, 0x07, 0x03, 0x0f, 0x13, 0xc0, 0x0f, 0x1f, 0x07, 0x0f,
    ];
    let (mut cpu, mut bus) = machine::<true>(&code);
    cpu.set_reg(AX, 0x8004);
    cpu.set_reg(CX, 2);
    cpu.step(&mut bus);
    assert_eq!(cpu.flags() & ZERO, 0, "bit 2 of AL is set");
    cpu.step(&mut bus);
    assert_eq!(bus.memory[0x30000], 0x08);
    cpu.set_reg(CX, 15);
    cpu.step(&mut bus);
    assert_eq!(cpu.reg(AX), 0x0004);
    cpu.step(&mut bus);
    assert_eq!(bus.word(0x30000), 0x8008);
}

#[test]
fn the_v20s_decimal_strings_and_nibbles() {
    // ADD4S (0F 20) of 4 digits: 1234 + 0987 = 2221 at ES:DI; SUB4S; CMP4S
    let (mut cpu, mut bus) = machine::<true>(&[0x0f, 0x20, 0x0f, 0x22, 0x0f, 0x26]);
    bus.load(0x30000, &[0x87, 0x09]);
    bus.load(0x50000, &[0x34, 0x12]);
    cpu.set_reg(CX, 4);
    cpu.step(&mut bus);
    assert_eq!(&bus.memory[0x50000..0x50002], &[0x21, 0x22]);
    assert_eq!(cpu.flags() & (CARRY | ZERO), 0);
    cpu.step(&mut bus);
    assert_eq!(&bus.memory[0x50000..0x50002], &[0x34, 0x12]);
    cpu.step(&mut bus);
    assert_eq!(&bus.memory[0x50000..0x50002], &[0x34, 0x12]);
    assert_eq!(cpu.flags() & CARRY, 0);
    // ROL4 [BX] (0F 28 07); ROR4 BL (0F 2A C3)
    let (mut cpu, mut bus) = machine::<true>(&[0x0f, 0x28, 0x07, 0x0f, 0x2a, 0xc3]);
    bus.memory[0x30000] = 0x12;
    cpu.set_reg(AX, 0x0034);
    cpu.step(&mut bus);
    assert_eq!(bus.memory[0x30000], 0x24);
    assert_eq!(cpu.reg(AX), 0x0041);
    cpu.set_reg(BX, 0x00ab);
    cpu.step(&mut bus);
    assert_eq!(cpu.reg(BX) & 0xff, 0x1a);
    assert_eq!(cpu.reg(AX), 0x00ab);
}

#[test]
fn the_v20s_bit_fields() {
    // INS CL,DL (0F 31 D1): AX's low 4 bits at bit 14 of ES:[DI] (across two words); EXT
    // CL,DL (0F 33 D1) reads them back from DS:[SI].
    let (mut cpu, mut bus) = machine::<true>(&[0x0f, 0x31, 0xd1, 0x0f, 0x33, 0xd1]);
    cpu.set_reg(AX, 0x000b);
    cpu.set_reg(CX, 14);
    cpu.set_reg(DX, 3);
    cpu.step(&mut bus);
    assert_eq!(bus.word(0x50000), 0xc000);
    assert_eq!(bus.word(0x50002), 0x0002);
    assert_eq!(cpu.reg(DI), 2);
    assert_eq!(cpu.reg(CX) & 0xff, 2);
    bus.load(0x30000, &[0x00, 0xc0, 0x02, 0x00]);
    cpu.set_reg(CX, 14);
    cpu.set_reg(AX, 0);
    cpu.step(&mut bus);
    assert_eq!(cpu.reg(AX), 0x000b);
    assert_eq!(cpu.reg(SI), 2);
}

#[test]
fn brkem_is_a_fault() {
    let (mut cpu, mut bus) = machine::<true>(&[0x0f, 0xff, 0x10]);
    cpu.step(&mut bus);
    assert!(cpu.fault());
    assert_eq!(cpu.ip(), 0x100);
}
