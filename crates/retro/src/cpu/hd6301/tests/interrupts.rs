//! The interrupts, WAI and SLP.

use super::*;

// ---- Interrupts ----

#[test]
fn irq1_stacks_everything_and_rti_restores_it() {
    let (program, _) = ended(&[0x0e, 0x01, 0x01]);
    let (mut cpu, mut bus) = machine(Variant::Hd6301V1, &program);
    bus.set_vector(VECTOR_IRQ1, HANDLER);
    bus.load(HANDLER, &[0x3b]);
    (cpu.a, cpu.b, cpu.x) = (0x11, 0x22, 0x3344);
    cpu.set_irq1(true);
    cpu.step(&mut bus); // CLI: the interrupt waits for one instruction
    cpu.step(&mut bus); // NOP
    assert_eq!(cpu.pc, START + 2);
    assert_eq!(cpu.step(&mut bus), 12);
    assert_eq!((cpu.pc, cpu.sp, cpu.cc & I), (HANDLER, STACK - 7, I));
    let stacked: Vec<u8> = (STACK - 6..=STACK).map(|a| bus.byte(a)).collect();
    assert_eq!(
        stacked,
        [0xc0, 0x22, 0x11, 0x33, 0x44, 0x10, 0x02],
        "CC B A X PC"
    );
    cpu.set_irq1(false);
    (cpu.a, cpu.b, cpu.x) = (0, 0, 0);
    assert_eq!(cpu.step(&mut bus), 10);
    assert_eq!((cpu.pc, cpu.sp, cpu.cc), (START + 2, STACK, 0xc0));
    assert_eq!((cpu.a, cpu.b, cpu.x), (0x11, 0x22, 0x3344));
}

#[test]
fn a_level_irq_is_taken_again_until_released_and_waits_while_masked() {
    let (program, end) = ended(&[]);
    let (mut cpu, mut bus) = machine(Variant::Hd6301V1, &program);
    bus.set_vector(VECTOR_IRQ1, HANDLER);
    // INC $2000, RTI
    bus.load(HANDLER, &[0x7c, 0x20, 0x00, 0x3b]);
    cpu.set_irq1(true);
    for _ in 0..20 {
        cpu.step(&mut bus);
    }
    assert_eq!((cpu.pc, bus.byte(0x2000)), (end, 0), "masked");
    cpu.cc &= !I;
    run_until(&mut cpu, &mut bus, 200);
    assert!(bus.byte(0x2000) > 3, "taken again and again");
    cpu.set_irq1(false);
    let count = bus.byte(0x2000);
    run_until(&mut cpu, &mut bus, 400);
    assert!(bus.byte(0x2000) <= count + 1);
}

#[test]
fn nmi_is_edge_triggered_and_not_masked() {
    let (program, end) = ended(&[]);
    let (mut cpu, mut bus) = machine(Variant::Hd6301V1, &program);
    bus.set_vector(VECTOR_NMI, HANDLER);
    bus.load(HANDLER, &[0x7c, 0x20, 0x00, 0x3b]);
    cpu.set_nmi(true);
    assert_eq!(cpu.step(&mut bus), 12, "taken with I set");
    assert_eq!(cpu.pc, HANDLER);
    run_until(&mut cpu, &mut bus, 300);
    assert_eq!((bus.byte(0x2000), cpu.pc), (1, end), "once for a held line");
    cpu.set_nmi(false);
    cpu.set_nmi(true);
    run_until(&mut cpu, &mut bus, 600);
    assert_eq!(bus.byte(0x2000), 2);
}

#[test]
fn swi_stacks_and_masks() {
    let (mut cpu, mut bus) = machine(Variant::Hd6301V1, &[0x0e, 0x3f]);
    bus.set_vector(VECTOR_SWI, HANDLER);
    cpu.step(&mut bus);
    assert_eq!(cpu.step(&mut bus), 12);
    assert_eq!((cpu.pc, cpu.sp, cpu.cc & I), (HANDLER, STACK - 7, I));
    assert_eq!(bus.word(STACK - 1), START + 2);
}

#[test]
fn undefined_opcodes_trap_with_their_own_address_stacked() {
    let undefined = [
        0x00, 0x02, 0x03, 0x14, 0x15, 0x1c, 0x1d, 0x1e, 0x1f, 0x41, 0x42, 0x45, 0x4b, 0x4e, 0x51,
        0x52, 0x55, 0x5b, 0x5e, 0x87, 0x8f, 0xc7, 0xcd, 0xcf,
    ];
    let mut trapped = Vec::new();
    for op in 0..=255u8 {
        let (mut cpu, mut bus) = machine(Variant::Hd6301Y0, &[op, 0x01, 0x01]);
        bus.set_vector(VECTOR_TRAP, 0xee00);
        bus.set_vector(VECTOR_SWI, 0x1900);
        cpu.cc = 0xc0;
        let cycles = cpu.step(&mut bus);
        if cpu.pc == 0xee00 {
            trapped.push(op);
            assert_eq!(cycles, 16);
            assert_eq!((cpu.sp, cpu.cc & I), (STACK - 7, I));
            assert_eq!(bus.word(STACK - 1), START, "{op:02x}");
        }
    }
    assert_eq!(trapped, undefined);
}

#[test]
fn wai_stacks_first_and_enters_in_four_cycles() {
    let (program, _) = ended(&[0x0e, 0x3e, 0x4c]);
    let (mut cpu, mut bus) = machine(Variant::Hd6301V1, &program);
    bus.set_vector(VECTOR_IRQ1, HANDLER);
    bus.load(HANDLER, &[0x3b]);
    cpu.step(&mut bus);
    assert_eq!(cpu.step(&mut bus), 9);
    assert!(cpu.waiting());
    assert_eq!(cpu.sp, STACK - 7);
    for _ in 0..10 {
        assert_eq!(cpu.step(&mut bus), IDLE_SLICE);
    }
    assert_eq!(cpu.pc, START + 2);
    cpu.set_irq1(true);
    assert_eq!(cpu.step(&mut bus), 4);
    assert_eq!((cpu.pc, cpu.sp), (HANDLER, STACK - 7));
    cpu.set_irq1(false);
    cpu.step(&mut bus);
    assert_eq!((cpu.pc, cpu.sp), (START + 2, STACK));
    cpu.step(&mut bus);
    assert_eq!(cpu.a, 1);
}

#[test]
fn a_masked_wai_waits_for_nmi() {
    let (mut cpu, mut bus) = machine(Variant::Hd6301V1, &[0x3e]);
    bus.set_vector(VECTOR_NMI, HANDLER);
    cpu.step(&mut bus);
    cpu.set_irq1(true);
    for _ in 0..10 {
        cpu.step(&mut bus);
    }
    assert!(cpu.waiting());
    cpu.set_nmi(true);
    assert_eq!(cpu.step(&mut bus), 4);
    assert_eq!((cpu.pc, cpu.sp), (HANDLER, STACK - 7));
}

#[test]
fn slp_sleeps_until_an_interrupt() {
    // CLI, SLP, INCA: the interrupt is taken, stacked as usual.
    let (mut cpu, mut bus) = machine(Variant::Hd6301V1, &[0x0e, 0x1a, 0x4c]);
    bus.set_vector(VECTOR_IRQ1, HANDLER);
    bus.load(HANDLER, &[0x3b]);
    cpu.step(&mut bus);
    assert_eq!(cpu.step(&mut bus), 4);
    assert!(cpu.waiting());
    assert_eq!(cpu.step(&mut bus), IDLE_SLICE);
    assert_eq!(cpu.sp, STACK, "SLP stacks nothing");
    cpu.set_irq1(true);
    assert_eq!(cpu.step(&mut bus), 12);
    assert_eq!((cpu.pc, cpu.sp), (HANDLER, STACK - 7));
    assert_eq!(bus.word(STACK - 1), START + 2);
    // Masked, a request ends the sleep without being taken.
    let (mut cpu, mut bus) = machine(Variant::Hd6301V1, &[0x1a, 0x4c]);
    cpu.step(&mut bus);
    cpu.step(&mut bus);
    assert!(cpu.waiting());
    cpu.set_irq1(true);
    assert_eq!(cpu.step(&mut bus), 1);
    assert_eq!((cpu.a, cpu.pc, cpu.sp), (1, START + 2, STACK));
}

#[test]
fn cli_and_tap_let_one_instruction_run_before_an_interrupt() {
    for clear in [vec![0x0e], vec![0x4f, 0x06]] {
        let mut code = clear.clone();
        code.extend([0x4c, 0x4c]);
        let (mut cpu, mut bus) = machine(Variant::Hd6301V1, &code);
        bus.set_vector(VECTOR_IRQ1, HANDLER);
        cpu.set_irq1(true);
        for _ in 0..=clear.len() {
            cpu.step(&mut bus);
        }
        assert_eq!(cpu.a, 1, "the instruction after {clear:x?} ran");
        cpu.step(&mut bus);
        assert_eq!(cpu.pc, HANDLER);
    }
}

#[test]
fn interrupt_priorities_and_the_x_and_y_enables() {
    // V1: IRQ1 before the timer.
    let (mut cpu, mut bus) = machine(Variant::Hd6301V1, &[0x01]);
    bus.set_vector(VECTOR_IRQ1, 0x1801);
    bus.set_vector(VECTOR_OCI, 0x1802);
    cpu.tcsr = OCF | 0x08;
    cpu.set_irq1(true);
    cpu.cc = 0xc0;
    cpu.step(&mut bus);
    assert_eq!(cpu.pc, 0x1801);
    // Y0: IRQ1 and IRQ2 wait for the RAM control register's enables.
    let code = [0x0e, 0x01, 0x01, 0x86, 0x7a, 0x97, 0x14, 0x01, 0x01];
    let (mut cpu, mut bus) = machine(Variant::Hd6301Y0, &code);
    bus.set_vector(VECTOR_IRQ1, 0x1801);
    bus.set_vector(VECTOR_IRQ2, 0x1802);
    cpu.set_irq2(true);
    for _ in 0..5 {
        cpu.step(&mut bus);
    }
    assert_eq!(cpu.pc, START + 7, "IRQ2 enabled at last");
    cpu.step(&mut bus);
    assert_eq!(cpu.pc, 0x1802);
    cpu.cc &= !I;
    cpu.set_irq1(true);
    cpu.ram_ctrl |= 1;
    cpu.step(&mut bus);
    assert_eq!(cpu.pc, 0x1801, "IRQ1 before IRQ2");
}
