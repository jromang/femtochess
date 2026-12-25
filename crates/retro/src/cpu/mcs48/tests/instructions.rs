//! The instructions, alone and in small routines.

use super::*;

/// The flags ADD, ADDC and DA change.
fn carries(cpu: &Cpu) -> u8 {
    cpu.psw() & (CARRY | AUX_CARRY)
}

/// Machine cycles by opcode, from Intel's instruction set summary.
fn machine_cycles(op: u8) -> u32 {
    let jmp_call_jb = matches!(op & 0x1f, 0x04 | 0x14 | 0x12);
    let two = matches!(
        op,
        0x02 | 0x03
            | 0x08..=0x0a
            | 0x0c..=0x0f
            | 0x13
            | 0x16
            | 0x23
            | 0x26
            | 0x36
            | 0x39
            | 0x3a
            | 0x3c..=0x3f
            | 0x43
            | 0x46
            | 0x53
            | 0x56
            | 0x76
            | 0x80
            | 0x81
            | 0x83
            | 0x86
            | 0x88..=0x8a
            | 0x8c..=0x8f
            | 0x90
            | 0x91
            | 0x93
            | 0x96
            | 0x98..=0x9a
            | 0x9c..=0x9f
            | 0xa3
            | 0xb0
            | 0xb1
            | 0xb3
            | 0xb6
            | 0xb8..=0xbf
            | 0xc6
            | 0xd3
            | 0xe3
            | 0xe6
            | 0xe8..=0xef
            | 0xf6
    );
    if two || jmp_call_jb { 2 } else { 1 }
}

#[test]
fn instructions_take_one_or_two_machine_cycles() {
    let mut total = 0;
    for op in 0..=255u8 {
        let (mut cpu, mut bus) = machine(&[op, 0x00]);
        let clocks = cpu.step(&mut bus);
        assert_eq!(
            clocks,
            CLOCKS_PER_CYCLE * machine_cycles(op),
            "opcode {op:#04x}"
        );
        assert_eq!(cpu.cycles(), u64::from(clocks));
        total += u64::from(clocks);
    }
    assert_eq!(total, 15 * (256 + 97), "97 two-cycle opcodes");
}

#[test]
fn undefined_opcodes_do_nothing() {
    for op in UNDEFINED {
        let (mut cpu, mut bus) = machine(&[op]);
        assert_eq!(cpu.step(&mut bus), 15);
        assert_eq!(
            (cpu.pc(), cpu.a(), cpu.psw(), cpu.f1()),
            (1, 0, 0x08, false)
        );
        assert!(cpu.ram().iter().all(|&b| b == 0), "{op:#04x}");
        assert!(bus.events.is_empty());
    }
}

#[test]
fn add_and_addc_set_the_carries() {
    let (mut cpu, mut bus) = machine(&[
        MOV_A_N, 0x3a, ADD_N, 0xc6, ADD_N, 0x01, MOV_A_N, 0xff, ADD_N, 0x01, ADDC_N, 0x0f, ADDC_N,
        0xf0, ADDC_N, 0x00, MOV_A_N, 0x08, ADD_N, 0x08,
    ]);
    cpu.step(&mut bus);
    for (a, flags) in [
        // 0x100, an aux carry from 0xa + 0x6.
        (0x00, CARRY | AUX_CARRY),
        (0x01, 0),
        (0xff, 0),
        (0x00, CARRY | AUX_CARRY),
        (0x10, AUX_CARRY), // 0 + 0xf + the carry
        (0x00, CARRY),
        (0x01, 0),
        (0x08, 0),
        (0x10, AUX_CARRY),
    ] {
        cpu.step(&mut bus);
        assert_eq!((cpu.a(), carries(&cpu)), (a, flags));
    }
}

/// A and the carries after MOV A,#x, ADD A,#y and DA A.
fn add_then_adjust(x: u8, y: u8) -> (u8, u8) {
    let (mut cpu, mut bus) = machine(&[MOV_A_N, x, ADD_N, y, DA]);
    run(&mut cpu, &mut bus, 3);
    (cpu.a(), carries(&cpu))
}

#[test]
fn da_adjusts_a_bcd_sum() {
    assert_eq!(
        add_then_adjust(0x19, 0x28),
        (0x47, AUX_CARRY),
        "DA leaves AC"
    );
    assert_eq!(add_then_adjust(0x09, 0x09), (0x18, AUX_CARRY));
    assert_eq!(add_then_adjust(0x45, 0x45), (0x90, 0));
    assert_eq!(add_then_adjust(0x99, 0x01), (0x00, CARRY));
    assert_eq!(add_then_adjust(0x50, 0x50), (0x00, CARRY));
    assert_eq!(
        add_then_adjust(0x90, 0x90),
        (0x80, CARRY),
        "the add's carry"
    );
    assert_eq!(add_then_adjust(0x99, 0x99), (0x98, CARRY | AUX_CARRY));
    assert_eq!(add_then_adjust(0x12, 0x34), (0x46, 0));
    // Above 0xf9, the low digit's adjustment sets the carry, and the high digit's follows.
    let (mut cpu, mut bus) = machine(&[MOV_A_N, 0xfa, DA, MOV_A_N, 0x9a, CLR_C, DA]);
    run(&mut cpu, &mut bus, 2);
    assert_eq!((cpu.a(), carries(&cpu)), (0x60, CARRY));
    run(&mut cpu, &mut bus, 3);
    assert_eq!((cpu.a(), carries(&cpu)), (0x00, CARRY));
}

fn to_bcd(mut n: u32) -> [u8; 4] {
    let mut bytes = [0; 4];
    for byte in &mut bytes {
        *byte = (n % 10) as u8 | ((((n / 10) % 10) as u8) << 4);
        n /= 100;
    }
    bytes
}

#[test]
fn a_bcd_addition_routine() {
    // Adds the 8-digit number at RAM 0x30 to the one at 0x20, low byte first.
    let program = [
        0xb8, 0x20, // MOV R0,#20
        0xb9, 0x30, // MOV R1,#30
        0xba, 0x04,  // MOV R2,#4
        CLR_C, // CLR C
        0xf0,  // 0x007: MOV A,@R0
        0x71,  // ADDC A,@R1
        DA,    // DA A
        0xa0,  // MOV @R0,A
        0x18,  // INC R0
        0x19,  // INC R1
        0xea, 0x07, // DJNZ R2,0x007
        0x04, 0x0f, // JMP 0x00F
    ];
    let mut seed = 0x1234_5678u32;
    let mut random = move || {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        seed % 100_000_000
    };
    let mut cases = vec![(0, 0), (99_999_999, 1), (12_345_678, 87_654_322), (19, 28)];
    for _ in 0..200 {
        cases.push((random(), random()));
    }
    for (x, y) in cases {
        let (mut cpu, mut bus) = machine(&program);
        cpu.ram_mut()[0x20..0x24].copy_from_slice(&to_bcd(x));
        cpu.ram_mut()[0x30..0x34].copy_from_slice(&to_bcd(y));
        assert_eq!(run_until(&mut cpu, &mut bus, 0x00f), 32);
        let sum = x + y;
        assert_eq!(
            cpu.ram()[0x20..0x24],
            to_bcd(sum % 100_000_000),
            "{x} + {y}"
        );
        assert_eq!(carries(&cpu) & CARRY != 0, sum >= 100_000_000, "{x} + {y}");
    }
}

#[test]
fn a_multiplication_routine() {
    // R2 × R3 by shifts and adds: the product's high byte in A, its low byte in R3.
    let program = [
        CLR_A, // CLR A
        0xbc, 0x08,  // MOV R4,#8
        CLR_C, // CLR C
        0x2b,  // XCH A,R3
        RRC,   // RRC A: the multiplier's low bit in C
        0x2b,  // XCH A,R3
        JNC, 0x0a, // 0x007: JNC 0x00A
        0x6a, // ADD A,R2
        RRC,  // 0x00A: RRC A
        0x2b, // XCH A,R3
        RRC,  // RRC A
        0x2b, // XCH A,R3
        0xec, 0x07, // DJNZ R4,0x007
        0x04, 0x10, // JMP 0x010
    ];
    let values = [
        0u8, 1, 2, 3, 5, 0x0f, 0x10, 0x55, 0x7f, 0x80, 0xaa, 0xfe, 0xff,
    ];
    for x in values {
        for y in values {
            let (mut cpu, mut bus) = machine(&program);
            cpu.ram_mut()[2] = x;
            cpu.ram_mut()[3] = y;
            run_until(&mut cpu, &mut bus, 0x010);
            let product = (u16::from(cpu.a()) << 8) | u16::from(cpu.register(3));
            assert_eq!(product, u16::from(x) * u16::from(y), "{x} × {y}");
        }
    }
}

#[test]
fn rotates_swap_and_complement() {
    let (mut cpu, mut bus) = machine(&[
        MOV_A_N, 0x81, RL, RR, RLC, RLC, RRC, RRC, SWAP, CPL_A, CPL_C, CLR_A, DEC_A, INC_A, CLR_C,
    ]);
    cpu.step(&mut bus);
    for (a, carry) in [
        (0x03, false),
        (0x81, false),
        (0x02, true),
        (0x05, false),
        (0x02, true),
        (0x81, false),
        (0x18, false),
        (0xe7, false),
        (0xe7, true),
        (0x00, true),
        (0xff, true),
        (0x00, true),
        (0x00, false),
    ] {
        cpu.step(&mut bus);
        assert_eq!((cpu.a(), cpu.psw() & CARRY != 0), (a, carry));
    }
    assert_eq!(cpu.psw() & AUX_CARRY, 0);
}

#[test]
fn logic_with_immediates() {
    let (mut cpu, mut bus) = machine(&[MOV_A_N, 0x0f, ORL_N, 0x30, ANL_N, 0xf5, XRL_N, 0xff]);
    cpu.step(&mut bus);
    for a in [0x3f, 0x35, 0xca] {
        cpu.step(&mut bus);
        assert_eq!(cpu.a(), a);
    }
}

#[test]
fn register_instructions_reach_each_register_of_each_bank() {
    for (select, base) in [(SEL_RB0, 0), (SEL_RB1, 24)] {
        for n in 0..8u8 {
            let (mut cpu, mut bus) = machine(&[
                select,
                0xb8 | n, // MOV Rn,#5
                5,
                0x18 | n, // INC Rn
                0xc8 | n, // DEC Rn
                0xc8 | n,
                MOV_A_N,
                9,
                0x28 | n, // XCH A,Rn
                0x68 | n, // ADD A,Rn
                0x78 | n, // ADDC A,Rn
                0x48 | n, // ORL A,Rn
                0x58 | n, // ANL A,Rn
                0xd8 | n, // XRL A,Rn
                MOV_A_N,
                0x5c,
                0xa8 | n, // MOV Rn,A
                CLR_A,
                0xf8 | n, // MOV A,Rn
                0xe8 | n, // DJNZ Rn,0x040
                0x40,
            ]);
            for (a, r) in [
                (0x00, 0x00),
                (0x00, 0x05),
                (0x00, 0x06),
                (0x00, 0x05),
                (0x00, 0x04),
                (0x09, 0x04),
                (0x04, 0x09),
                (0x0d, 0x09),
                (0x16, 0x09),
                (0x1f, 0x09),
                (0x09, 0x09),
                (0x00, 0x09),
                (0x5c, 0x09),
                (0x5c, 0x5c),
                (0x00, 0x5c),
                (0x5c, 0x5c),
                (0x5c, 0x5b),
            ] {
                cpu.step(&mut bus);
                assert_eq!((cpu.a(), cpu.register(n)), (a, r), "R{n} at {base}");
            }
            assert_eq!(cpu.pc(), 0x040);
            let ram = cpu.ram();
            assert_eq!(ram[base + usize::from(n)], 0x5b);
            assert_eq!(ram.iter().filter(|&&b| b != 0).count(), 1, "R{n} at {base}");
        }
    }
}

#[test]
fn indirect_instructions_go_through_r0_and_r1() {
    for (select, base) in [(SEL_RB0, 0), (SEL_RB1, 24)] {
        for i in 0..2u8 {
            let (mut cpu, mut bus) = machine(&[
                select,
                0xb8 | i, // MOV Ri,#40
                0x40,
                0xb0 | i, // MOV @Ri,#12
                0x12,
                0x10 | i, // INC @Ri
                MOV_A_N,
                0x30,
                0x20 | i, // XCH A,@Ri
                0x60 | i, // ADD A,@Ri
                0x70 | i, // ADDC A,@Ri
                0x40 | i, // ORL A,@Ri
                0x50 | i, // ANL A,@Ri
                0xd0 | i, // XRL A,@Ri
                MOV_A_N,
                0xa5,
                0xa0 | i, // MOV @Ri,A
                CLR_A,
                0xf0 | i, // MOV A,@Ri
                0xb0 | i, // MOV @Ri,#34
                0x34,
                MOV_A_N,
                0x12,
                0x30 | i, // XCHD A,@Ri
            ]);
            for (a, byte) in [
                (0x00, 0x00),
                (0x00, 0x00),
                (0x00, 0x12),
                (0x00, 0x13),
                (0x30, 0x13),
                (0x13, 0x30),
                (0x43, 0x30),
                (0x73, 0x30),
                (0x73, 0x30),
                (0x30, 0x30),
                (0x00, 0x30),
                (0xa5, 0x30),
                (0xa5, 0xa5),
                (0x00, 0xa5),
                (0xa5, 0xa5),
                (0xa5, 0x34),
                (0x12, 0x34),
                (0x14, 0x32),
            ] {
                cpu.step(&mut bus);
                assert_eq!((cpu.a(), cpu.ram()[0x40]), (a, byte), "@R{i} at {base}");
            }
            let ram = cpu.ram();
            assert_eq!(ram[base + usize::from(i)], 0x40);
            assert_eq!(
                ram.iter().filter(|&&b| b != 0).count(),
                2,
                "@R{i} at {base}"
            );
        }
    }
}

#[test]
fn register_banks_follow_the_psw() {
    let (mut cpu, mut bus) = machine(&[
        MOV_A_N, 0xf8,      // carry, aux carry, F0, bank 1
        MOV_PSW_A, // MOV PSW,A
        0xb8, 0x11,    // MOV R0,#11
        SEL_RB0, // SEL RB0
        0xb8, 0x22,      // MOV R0,#22
        MOV_A_PSW, // MOV A,PSW
        SEL_RB1,   // SEL RB1
        0xf8,      // MOV A,R0
        MOV_A_N, 0x07,      // stack pointer 7, bank 0
        MOV_PSW_A, // MOV PSW,A
        0xf8,      // MOV A,R0
    ]);
    run(&mut cpu, &mut bus, 2);
    assert_eq!(cpu.psw(), 0xf8);
    run(&mut cpu, &mut bus, 3);
    assert_eq!((cpu.ram()[24], cpu.ram()[0]), (0x11, 0x22));
    cpu.step(&mut bus);
    assert_eq!(cpu.a(), 0xe8, "bit 3 reads 1");
    run(&mut cpu, &mut bus, 2);
    assert_eq!(cpu.a(), 0x11);
    run(&mut cpu, &mut bus, 2);
    assert_eq!(cpu.psw(), 0x0f);
    cpu.step(&mut bus);
    assert_eq!(cpu.a(), 0x22);
}

/// Runs `setup`, then the conditional jump `op` at 0x080 aimed at 0x0c0: true if it jumps.
fn jumps(setup: &[u8], op: u8, t: [bool; 2]) -> bool {
    let (mut cpu, mut bus) = machine(&code(&[setup, &[0x04, 0x80]]));
    bus.load(0x080, &[op, 0xc0]);
    bus.t = t;
    run_until(&mut cpu, &mut bus, 0x080);
    assert_eq!(cpu.step(&mut bus), 30);
    match cpu.pc() {
        0x0c0 => true,
        0x082 => false,
        pc => panic!("{op:#04x} went to {pc:#05x}"),
    }
}

#[test]
fn conditional_jumps_test_their_condition() {
    let low = [false; 2];
    assert!(!jumps(&[], JC, low));
    assert!(jumps(&[CPL_C], JC, low));
    assert!(jumps(&[], JNC, low));
    assert!(!jumps(&[CPL_C], JNC, low));
    assert!(jumps(&[], JZ, low));
    assert!(!jumps(&[INC_A], JZ, low));
    assert!(!jumps(&[], JNZ, low));
    assert!(jumps(&[INC_A], JNZ, low));
    assert!(!jumps(&[], JF0, low));
    assert!(jumps(&[CPL_F0], JF0, low));
    assert!(!jumps(&[CPL_F0, CLR_F0], JF0, low));
    assert!(!jumps(&[], JF1, low));
    assert!(jumps(&[CPL_F1], JF1, low));
    assert!(!jumps(&[CPL_F1, CLR_F1], JF1, low));
    let jb = |bit: u8| 0x12 | (bit << 5);
    for bit in 0..8u8 {
        assert!(jumps(&[MOV_A_N, 1 << bit], jb(bit), low), "JB{bit}");
        assert!(
            !jumps(&[MOV_A_N, 1 << bit], jb((bit + 1) % 8), low),
            "JB{bit}"
        );
        assert!(!jumps(&[MOV_A_N, !(1 << bit)], jb(bit), low), "JB{bit}");
    }
    for t in [[false, false], [true, false], [false, true], [true, true]] {
        assert_eq!(jumps(&[], JT0, t), t[0]);
        assert_eq!(jumps(&[], JNT0, t), !t[0]);
        assert_eq!(jumps(&[], JT1, t), t[1]);
        assert_eq!(jumps(&[], JNT1, t), !t[1]);
    }
}

#[test]
fn call_ret_and_retr_keep_the_pc_and_psw_on_the_stack() {
    let mut bus = TestBus::new();
    bus.load(0x000, &[MOV_A_N, 0xe0, MOV_PSW_A, 0x44, 0x10]); // JMP 0x210
    bus.load(0x210, &[0x34, 0x40]); // CALL 0x140
    bus.load(0x212, &[MOV_A_N, 0xe0, MOV_PSW_A, 0x14, 0x50]); // CALL 0x050
    bus.load(0x140, &[CLR_C, CLR_F0, SEL_RB1, RET]);
    bus.load(0x050, &[CLR_C, CLR_F0, SEL_RB1, RETR]);
    let mut cpu = Cpu::new(Part::I8050);
    run(&mut cpu, &mut bus, 4);
    assert_eq!((cpu.pc(), cpu.psw()), (0x140, 0xe9));
    assert_eq!(
        (cpu.ram()[8], cpu.ram()[9]),
        (0x12, 0xe2),
        "PC and PSW's nibble"
    );
    run(&mut cpu, &mut bus, 3);
    assert_eq!(cpu.psw(), 0x59);
    assert_eq!(cpu.step(&mut bus), 30);
    assert_eq!((cpu.pc(), cpu.psw()), (0x212, 0x58), "RET leaves the PSW");

    run(&mut cpu, &mut bus, 3);
    assert_eq!((cpu.pc(), cpu.ram()[8], cpu.ram()[9]), (0x050, 0x17, 0xe2));
    run(&mut cpu, &mut bus, 3);
    assert_eq!(cpu.psw(), 0x59);
    cpu.ram_mut()[0] = 0xab;
    assert_eq!(cpu.step(&mut bus), 30);
    assert_eq!((cpu.pc(), cpu.psw()), (0x217, 0xe8), "RETR restores it");
    assert_eq!(cpu.register(0), 0xab, "and the register bank");
}

#[test]
fn the_stack_wraps_after_eight_levels() {
    // A routine that calls itself until R2 runs out.
    let program = |depth: u8| {
        let mut bus = TestBus::new();
        bus.load(0x000, &[0xba, depth, 0x14, 0x10, 0x04, 0x04]); // MOV R2; CALL; JMP 0x004
        bus.load(0x010, &[0xea, 0x14, RET]); // DJNZ R2,0x014
        bus.load(0x014, &[0x14, 0x10, RET]); // CALL 0x010
        (Cpu::new(Part::I8050), bus)
    };
    let (mut cpu, mut bus) = program(8);
    assert_eq!(run_until(&mut cpu, &mut bus, 0x004), 25);
    assert_eq!(cpu.psw() & 7, 0);
    // The ninth call overwrites the first one's return address.
    let (mut cpu, mut bus) = program(9);
    run(&mut cpu, &mut bus, 18);
    assert_eq!((cpu.psw() & 7, cpu.ram()[8]), (1, 0x16));
    run(&mut cpu, &mut bus, 10);
    assert_eq!((cpu.pc(), cpu.psw() & 7), (0x016, 0));
    for _ in 0..100 {
        cpu.step(&mut bus);
        assert_ne!(cpu.pc(), 0x004);
    }
}

#[test]
fn jmp_and_call_take_their_bank_from_sel_mb() {
    let mut bus = TestBus::new();
    bus.load(0x000, &[SEL_MB1, NOP, 0x04, 0x20]); // JMP 0x820
    bus.load(0x820, &[SEL_MB0, 0x14, 0x30, 0x04, 0x40]); // CALL 0x030; JMP 0x040
    bus.load(0x030, &[RET]);
    let mut cpu = Cpu::new(Part::I8050);
    for pc in [0x001, 0x002, 0x820, 0x821, 0x030] {
        cpu.step(&mut bus);
        assert_eq!(cpu.pc(), pc);
    }
    assert_eq!(
        (cpu.ram()[8], cpu.ram()[9]),
        (0x23, 0x08),
        "the return address keeps A11"
    );
    for pc in [0x823, 0x040] {
        cpu.step(&mut bus);
        assert_eq!(cpu.pc(), pc);
    }
}

#[test]
fn the_pc_counts_within_its_2k_bank() {
    let mut bus = TestBus::new();
    bus.load(0x000, &[0x24, 0x00]); // JMP 0x100
    bus.load(0x100, &[0xe4, 0xff]); // JMP 0x7FF
    let mut cpu = Cpu::new(Part::I8050);
    run(&mut cpu, &mut bus, 3);
    assert_eq!(cpu.pc(), 0x000);

    let mut bus = TestBus::new();
    bus.load(0x000, &[SEL_MB1, 0xe4, 0xff]); // JMP 0xFFF
    bus.load(0xfff, &[MOV_A_N]);
    bus.load(0x800, &[0x42]);
    let mut cpu = Cpu::new(Part::I8050);
    run(&mut cpu, &mut bus, 3);
    assert_eq!((cpu.a(), cpu.pc()), (0x42, 0x801));
}

#[test]
fn conditional_jumps_stay_in_the_page_of_their_operand() {
    for (at, taken, not_taken) in [(0xfe, 0x020, 0x100), (0xff, 0x120, 0x101)] {
        for zero in [true, false] {
            let (mut cpu, mut bus) = machine(&[if zero { CLR_A } else { INC_A }, 0x04, at]);
            bus.load(u16::from(at), &[JZ, 0x20]);
            run(&mut cpu, &mut bus, 3);
            assert_eq!(cpu.pc(), if zero { taken } else { not_taken });
        }
    }
    // In bank 1, the page includes A11.
    let (mut cpu, mut bus) = machine(&[SEL_MB1, 0x04, 0xfe]); // JMP 0x8FE
    bus.load(0x8fe, &[JZ, 0x20]);
    run(&mut cpu, &mut bus, 3);
    assert_eq!(cpu.pc(), 0x820);
}

#[test]
fn jmpp_movp_and_movp3_read_program_memory() {
    let mut bus = TestBus::new();
    bus.load(0x000, &[MOV_A_N, 0x02, 0x24, 0xf0]); // JMP 0x1F0
    bus.load(0x1f0, &[JMPP]);
    bus.load(0x102, &[0x50]);
    bus.load(
        0x150,
        &[MOV_A_N, 0x05, MOVP, MOV_A_N, 0x06, MOVP3, 0x24, 0xff],
    ); // JMP 0x1FF
    bus.load(0x105, &[0x77]);
    bus.load(0x306, &[0x99]);
    bus.load(0x1ff, &[MOVP]);
    bus.load(0x299, &[0x3c]);
    bus.load(0x200, &[MOV_A_N, 0x01, 0x44, 0xff]); // JMP 0x2FF
    bus.load(0x2ff, &[JMPP]);
    bus.load(0x301, &[0x80]);
    bus.load(0x380, &[SEL_MB1, 0x04, 0xf0]); // JMP 0x8F0
    bus.load(0x8f0, &[MOV_A_N, 0x06, MOVP3, MOV_A_N, 0x07, MOVP]);
    bus.load(0xb06, &[0x11]); // MOVP3 reads bank 0's page 3
    bus.load(0x807, &[0x44]);
    bus.load(0x007, &[0x55]); // MOVP reads its own page
    let mut cpu = Cpu::new(Part::I8050);
    for (pc, a) in [
        (0x002, 0x02),
        (0x1f0, 0x02),
        (0x150, 0x02),
        (0x152, 0x05),
        (0x153, 0x77),
        (0x155, 0x06),
        (0x156, 0x99),
        (0x1ff, 0x99),
        (0x200, 0x3c), // MOVP at a page's end reads the next page
        (0x202, 0x01),
        (0x2ff, 0x01),
        (0x380, 0x01), // JMPP too
        (0x381, 0x01),
        (0x8f0, 0x01),
        (0x8f2, 0x06),
        (0x8f3, 0x99),
        (0x8f5, 0x07),
        (0x8f6, 0x44),
    ] {
        cpu.step(&mut bus);
        assert_eq!((cpu.pc(), cpu.a()), (pc, a));
    }
}

#[test]
fn movx_reaches_external_data_memory() {
    let mut bus = TestBus::new();
    bus.load(
        0,
        &[
            0xb8, 0x12, // MOV R0,#12
            MOV_A_N, 0x34, // MOV A,#34
            0x90, // MOVX @R0,A
            0xb9, 0x12,  // MOV R1,#12
            CLR_A, // CLR A
            0x81,  // MOVX A,@R1
            0xb9, 0xff, // MOV R1,#FF
            0x91, // MOVX @R1,A
        ],
    );
    // An 8049: the address is not cut to its 128 bytes of RAM.
    let mut cpu = Cpu::new(Part::I8049);
    run(&mut cpu, &mut bus, 2);
    assert_eq!(cpu.step(&mut bus), 30);
    assert_eq!(bus.xdata[0x12], 0x34);
    run(&mut cpu, &mut bus, 2);
    assert_eq!(cpu.step(&mut bus), 30);
    assert_eq!(cpu.a(), 0x34);
    run(&mut cpu, &mut bus, 2);
    assert_eq!(bus.xdata[0xff], 0x34);
    assert!(bus.events.is_empty());
}
