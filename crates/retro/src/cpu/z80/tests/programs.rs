//! Small programs, a snapshot, and the measure of the speed.

use super::*;
use crate::cpu::tests::measure;

#[test]
fn program_bcd_counter() {
    // Counts 0 to 99 in BCD in A, storing each count from 0x4000: LD HL,0x4000; XOR A;
    // loop: LD (HL),A; INC HL; ADD A,1; DAA; JR NC,loop; HALT
    let (mut cpu, mut bus) = machine(&[
        0x21, 0x00, 0x40, 0xaf, 0x77, 0x23, 0xc6, 0x01, 0x27, 0x30, 0xf9, 0x76,
    ]);
    run_until(&mut cpu, &mut bus, 0x0b);
    cpu.step(&mut bus);
    for n in 0..100usize {
        assert_eq!(bus.memory[0x4000 + n], (n / 10 * 16 + n % 10) as u8);
    }
    assert_eq!((cpu.a(), cpu.hl()), (0x00, 0x4064));
    assert!(cpu.halted());
}

#[test]
fn program_multiply() {
    // HL = DE × A (8 × 16 → 16 bits), shift and add:
    // LD HL,0; LD B,8; loop: ADD HL,HL; RLA; JR NC,skip; ADD HL,DE; skip: DJNZ loop; HALT
    let code = [
        0x21, 0x00, 0x00, 0x06, 0x08, 0x29, 0x17, 0x30, 0x01, 0x19, 0x10, 0xf9, 0x76,
    ];
    for (a, de) in [
        (0u8, 0u16),
        (1, 1),
        (13, 17),
        (255, 255),
        (200, 300),
        (7, 9000),
    ] {
        let (mut cpu, mut bus) = machine(&code);
        cpu.set_af(u16::from(a) << 8);
        cpu.set_de(de);
        run_until(&mut cpu, &mut bus, 0x0c);
        assert_eq!(cpu.hl(), u16::from(a).wrapping_mul(de), "{a} × {de}");
    }
}

#[test]
fn program_block_copy_and_compare() {
    // LDIR 256 bytes, then count the differences in IXL:
    // LD HL,0x4000; LD DE,0x5000; LD BC,0x100; LDIR;
    // LD HL,0x5000; LD DE,0x4000; LD B,0; LD IXL,0;
    // loop: LD A,(DE); CP (HL); JR Z,same; INC IXL; same: INC HL; INC DE; DJNZ loop; HALT
    let code = [
        0x21, 0x00, 0x40, 0x11, 0x00, 0x50, 0x01, 0x00, 0x01, 0xed, 0xb0, // copy
        0x21, 0x00, 0x50, 0x11, 0x00, 0x40, 0x06, 0x00, 0xdd, 0x2e, 0x00, // set up
        0x1a, 0xbe, 0x28, 0x02, 0xdd, 0x2c, 0x23, 0x13, 0x10, 0xf6, 0x76, // compare
    ];
    let (mut cpu, mut bus) = machine(&code);
    for i in 0..256 {
        bus.memory[0x4000 + i] = (i * 7) as u8;
    }
    run_until(&mut cpu, &mut bus, 0x20);
    assert_eq!(bus.memory[0x4000..0x4100], bus.memory[0x5000..0x5100]);
    assert_eq!(cpu.ix() & 0xff, 0);

    // Three bytes changed after the copy.
    let (mut cpu, mut bus) = machine(&code);
    run_until(&mut cpu, &mut bus, 0x0b);
    bus.memory[0x5010] ^= 1;
    bus.memory[0x5080] ^= 0x80;
    bus.memory[0x50ff] = !bus.memory[0x50ff];
    run_until(&mut cpu, &mut bus, 0x20);
    assert_eq!(cpu.ix() & 0xff, 3);
}

#[test]
fn snapshots_by_clone() {
    let code = [
        0x21, 0x00, 0x40, 0xaf, 0x77, 0x23, 0xc6, 0x01, 0x27, 0x30, 0xf9, 0x76,
    ];
    let (mut cpu, mut bus) = machine(&code);
    cpu.set_im(1);
    cpu.set_interrupts_enabled(true);
    run(&mut cpu, &mut bus, 100);
    let snapshot = cpu.clone();
    let memory = bus.memory.clone();
    assert_eq!(snapshot, cpu);
    run(&mut cpu, &mut bus, 500);
    let end = cpu.clone();
    let mut again = snapshot.clone();
    let mut bus2 = TestBus::new();
    bus2.memory = memory;
    run(&mut again, &mut bus2, 500);
    assert_eq!(again, end);
    assert_eq!(bus2.memory, bus.memory);
    assert_ne!(snapshot, end);
}

/// Instructions per second on this machine (`--ignored --nocapture`, in release).
#[test]
#[ignore = "a measure, read by hand"]
fn measure_speed() {
    // The multiply loop, over and over: LD HL,0; LD B,8; loop: ADD HL,HL; RLA;
    // JR NC,skip; ADD HL,DE; skip: DJNZ loop; INC A; JR start
    let (mut cpu, mut bus) = machine(&[
        0x21, 0x00, 0x00, 0x06, 0x08, 0x29, 0x17, 0x30, 0x01, 0x19, 0x10, 0xf9, 0x3c, 0x18, 0xf1,
    ]);
    cpu.set_de(0x1234);
    measure("Z80", &mut cpu, &mut bus);
}
