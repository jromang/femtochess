//! What the CDP1806 adds: its instructions, its counter and its timer.

use super::*;

#[test]
fn the_timer_sees_every_machine_cycle() {
    let timer = |cpu: &mut Cpu| {
        cpu.counter = Counter::Timer;
        cpu.count = 200;
        cpu.load = 200;
        cpu.prescaler = 0;
    };
    let program = |op: u8| [op, 0x00, 0x00, 0x00];
    for op in (0..=255u8).filter(|&op| op != 0x68) {
        let (mut cpu, mut bus) = machine(Model::Cdp1806, 0x0100, &program(op));
        timer(&mut cpu);
        let clocks = cpu.step(&mut bus);
        assert_eq!(u32::from(cpu.prescaler) * 8, clocks, "{op:02x}");
    }
    // STPC and the other modes excepted.
    for op in (0..=255u8).filter(|op| !matches!(op, 0x00 | 0x02..=0x05)) {
        let (mut cpu, mut bus) = machine(Model::Cdp1806, 0x0100, &[0x68, op, 0x00, 0x00]);
        timer(&mut cpu);
        let clocks = cpu.step(&mut bus);
        assert_eq!(u32::from(cpu.prescaler) * 8, clocks, "68 {op:02x}");
    }
    // The interrupt and initialisation cycles.
    let (mut cpu, mut bus) = machine(Model::Cdp1806, 0x0100, &[0xf8, 0x00]);
    cpu.step(&mut bus);
    timer(&mut cpu);
    cpu.set_interrupt(true);
    assert_eq!(cpu.step(&mut bus), 8);
    assert_eq!(cpu.prescaler, 1);
    cpu.reset();
    timer(&mut cpu);
    assert_eq!(cpu.step(&mut bus), 9);
    assert_eq!(cpu.prescaler, 1);
}

#[test]
fn register_loads_and_stores() {
    let program = [
        0x68, 0xc5, 0x12, 0x34, // RLDI R5, 1234
        0x68, 0xa5, // RSXD R5
        0x60, // IRX
        0x68, 0x66, // RLXA R6
        0x68, 0xb5, // RNX R5
    ];
    let (mut cpu, mut bus) = machine(Model::Cdp1806, 0x0100, &program);
    cpu.x = 2;
    cpu.r[2] = 0x2000;
    assert_eq!(cpu.step(&mut bus), 40);
    assert_eq!((cpu.r[5], cpu.t, cpu.pc()), (0x1234, 0x12, 0x0104));
    assert_eq!(cpu.step(&mut bus), 40);
    assert_eq!((bus.memory[0x2000], bus.memory[0x1fff]), (0x34, 0x12));
    assert_eq!((cpu.r[2], cpu.t), (0x1ffe, 0x34));
    cpu.step(&mut bus);
    assert_eq!(cpu.step(&mut bus), 40);
    assert_eq!((cpu.r[6], cpu.r[2], cpu.t), (0x1234, 0x2001, 0x12));
    assert_eq!(cpu.step(&mut bus), 32);
    assert_eq!((cpu.r[2], cpu.r[5], cpu.t), (0x1234, 0x1234, 0x34));
}

#[test]
fn dbnz() {
    let (mut cpu, mut bus) = machine(Model::Cdp1806, 0x0100, &[0x68, 0x25, 0x01, 0x00]);
    cpu.r[5] = 3;
    for (r5, pc) in [(2, 0x0100), (1, 0x0100), (0, 0x0104)] {
        assert_eq!(cpu.step(&mut bus), 40);
        assert_eq!((cpu.r[5], cpu.pc()), (r5, pc));
    }
    let (mut cpu, mut bus) = machine(Model::Cdp1806, 0x0100, &[0x68, 0x25, 0x12, 0x34]);
    cpu.step(&mut bus);
    assert_eq!((cpu.r[5], cpu.pc()), (0xffff, 0x1234));
}

#[test]
fn scal_and_sret() {
    let program = [0x68, 0x86, 0x02, 0x00, 0x00];
    let (mut cpu, mut bus) = machine(Model::Cdp1806, 0x0100, &program);
    bus.load(0x0200, &[0xf8, 0x99, 0x68, 0x96]);
    cpu.x = 2;
    cpu.r[2] = 0x0fff;
    cpu.r[6] = 0xabcd;
    assert_eq!(cpu.step(&mut bus), 80);
    assert_eq!(
        (cpu.pc(), cpu.r[6], cpu.r[2], cpu.t),
        (0x0200, 0x0104, 0x0ffd, 0x02)
    );
    assert_eq!((bus.memory[0x0fff], bus.memory[0x0ffe]), (0xcd, 0xab));
    cpu.step(&mut bus);
    assert_eq!(cpu.step(&mut bus), 64);
    assert_eq!(
        (cpu.pc(), cpu.r[6], cpu.r[2], cpu.t),
        (0x0104, 0xabcd, 0x0fff, 0xab)
    );
    assert_eq!(cpu.d, 0x99);
}

#[test]
fn dsav() {
    let (mut cpu, mut bus) = machine(Model::Cdp1806, 0x0100, &[0x68, 0x76]);
    cpu.x = 2;
    cpu.r[2] = 0x1000;
    cpu.t = 0x5a;
    cpu.d = 0x81;
    cpu.df = true;
    assert_eq!(cpu.step(&mut bus), 48);
    assert_eq!(&bus.memory[0x0ffd..0x1000], &[0xc0, 0x81, 0x5a]);
    assert_eq!((cpu.r[2], cpu.d, cpu.df), (0x0ffd, 0xc0, true));
}

#[test]
fn decimal_arithmetic() {
    let (mut cpu, mut bus) = machine(Model::Cdp1806, 0x0100, &[]);
    cpu.x = 4;
    cpu.r[4] = 0x2000;
    for op in [0xf4, 0xfc, 0x74, 0x7c, 0xf7, 0xff, 0x77, 0x7f] {
        for a in 0..100 {
            for b in 0..100 {
                for c in [false, true] {
                    bus.load(0x0100, &[0x68, op, bcd(b)]);
                    bus.memory[0x2000] = bcd(b);
                    bus.reads.clear();
                    cpu.r[3] = 0x0100;
                    cpu.d = bcd(a);
                    cpu.df = c;
                    assert_eq!(cpu.step(&mut bus), 32);
                    let borrow = u32::from(!c);
                    let (value, df) = match op & 0xf7 {
                        // DADD, DADI; DADC, DACI
                        0xf4 => ((a + b) % 100, a + b > 99),
                        0x74 => ((a + b + 1 - borrow) % 100, a + b + 1 - borrow > 99),
                        // DSM, DSMI; DSMB, DSBI
                        0xf7 => ((a + 100 - b) % 100, a >= b),
                        _ => ((a + 200 - b - borrow) % 100, a >= b + borrow),
                    };
                    let got = (cpu.d, cpu.df);
                    assert_eq!(got, (bcd(value), df), "68 {op:02x}: {a} {b} {c}");
                    let immediate = op & 0x08 != 0;
                    assert_eq!(cpu.pc(), if immediate { 0x0103 } else { 0x0102 });
                }
            }
        }
    }
}

#[test]
fn timer_interrupt() {
    // LDI 2, LDC, STM, then a loop of BR.
    let program = [0xf8, 0x02, 0x68, 0x06, 0x68, 0x07, 0x30, 0x06];
    let (mut cpu, mut bus) = machine(Model::Cdp1806, 0x0100, &program);
    cpu.r[1] = 0x0300;
    assert_eq!(cpu.step(&mut bus), 16);
    assert_eq!(cpu.step(&mut bus), 24);
    assert_eq!((cpu.count, cpu.load), (2, 2));
    assert_eq!(cpu.step(&mut bus), 24);
    // A count every 32 machine cycles; the interrupt at the end of the instruction in which
    // the count of 1 goes back to the load value.
    assert_eq!(until_interrupt(&mut cpu, &mut bus), 64 * 8);
    assert_eq!((cpu.count, cpu.cil, cpu.t), (2, true, 0x03));
    assert_eq!(bus.q, [false]);
}

#[test]
fn gec_reads_the_count() {
    // LDI 5, LDC, GEC, STM, a loop of BR.
    let program = [0xf8, 0x05, 0x68, 0x06, 0x68, 0x08, 0x68, 0x07, 0x30, 0x08];
    let (mut cpu, mut bus) = machine(Model::Cdp1806, 0x0100, &program);
    for _ in 0..3 {
        cpu.step(&mut bus);
    }
    assert_eq!(cpu.d, 5);
    cpu.step(&mut bus);
    // 2 × 32 machine cycles later.
    for _ in 0..32 {
        assert_eq!(cpu.step(&mut bus), 16);
    }
    assert_eq!((cpu.count, cpu.prescaler), (3, 0));
    bus.load(cpu.pc(), &[0x68, 0x08]);
    cpu.step(&mut bus);
    assert_eq!(cpu.d, 3);
}

#[test]
fn etq_toggles_q_at_each_underflow() {
    // LDI 1, LDC, ETQ, CID, STM, a loop of BR.
    let program = [
        0xf8, 0x01, 0x68, 0x06, 0x68, 0x09, 0x68, 0x0d, 0x68, 0x07, 0x30, 0x0a,
    ];
    let (mut cpu, mut bus) = machine(Model::Cdp1806, 0x0100, &program);
    for _ in 0..5 {
        cpu.step(&mut bus);
    }
    for _ in 0..16 * 8 {
        assert_eq!(cpu.step(&mut bus), 16);
    }
    assert_eq!(
        bus.q,
        [false, true, false, true, false, true, false, true, false]
    );
    assert!(!cpu.q() && cpu.cil && cpu.p == 3);
}

#[test]
fn bci_branches_on_cil_and_clears_it() {
    let program = [
        0xf8, 0x01, // LDI 1
        0x68, 0x06, // LDC
        0x68, 0x09, // ETQ
        0x68, 0x0d, // CID
        0x68, 0x07, // STM
        0x68, 0x3e, 0x0f, // BCI 0F
        0x30, 0x0a, // BR 0A
        0x00, // IDL
    ];
    let (mut cpu, mut bus) = machine(Model::Cdp1806, 0x0100, &program);
    run(&mut cpu, &mut bus);
    assert_eq!(cpu.pc(), 0x0110);
    assert!(!cpu.cil && !cpu.etq && cpu.q());
    assert_eq!(cpu.p, 3);
}

#[test]
fn cie_lets_a_latched_counter_interrupt_in() {
    let program = [
        0xf8, 0x01, // LDI 1
        0x68, 0x06, // LDC
        0x68, 0x0d, // CID
        0x68, 0x01, // DTC: from 1 back to 1, CIL set
        0xf8, 0x11, // LDI 11
        0x68, 0x0c, // CIE
    ];
    let (mut cpu, mut bus) = machine(Model::Cdp1806, 0x0100, &program);
    for _ in 0..4 {
        cpu.step(&mut bus);
    }
    assert!(cpu.cil);
    assert_eq!(cpu.step(&mut bus), 16);
    assert_eq!(cpu.step(&mut bus), 24);
    assert_eq!(cpu.step(&mut bus), 8);
    assert_eq!((cpu.p, cpu.t), (1, 0x03));
}

#[test]
fn dtc_counts_down() {
    // LDI 3, LDC, DTC × 3.
    let program = [0xf8, 0x03, 0x68, 0x06, 0x68, 0x01, 0x68, 0x01, 0x68, 0x01];
    let (mut cpu, mut bus) = machine(Model::Cdp1806, 0x0100, &program);
    cpu.ie = false;
    cpu.step(&mut bus);
    cpu.step(&mut bus);
    for (count, cil) in [(2, false), (1, false), (3, true)] {
        assert_eq!(cpu.step(&mut bus), 24);
        assert_eq!((cpu.count, cpu.cil), (count, cil));
    }
}

#[test]
fn xid_masks_the_external_interrupt_and_bxi_sees_it() {
    let program = [
        0x68, 0x0b, // XID
        0x68, 0x3f, 0x06, // BXI 06
        0x00, // IDL
        0x68, 0x0a, // XIE
    ];
    let (mut cpu, mut bus) = machine(Model::Cdp1806, 0x0100, &program);
    cpu.r[1] = 0x0300;
    assert_eq!(cpu.step(&mut bus), 24);
    cpu.set_interrupt(true);
    assert_eq!(cpu.step(&mut bus), 24);
    assert_eq!(cpu.pc(), 0x0106);
    assert_eq!(cpu.step(&mut bus), 24);
    assert_eq!(cpu.step(&mut bus), 8);
    assert_eq!(cpu.p, 1);

    // BXI without the line.
    let (mut cpu, mut bus) = machine(Model::Cdp1806, 0x0100, &program);
    cpu.step(&mut bus);
    cpu.step(&mut bus);
    assert_eq!(cpu.pc(), 0x0105);
}

#[test]
fn event_counter() {
    // LDI 3, LDC, SCM1, a loop of BR.
    let program = [0xf8, 0x03, 0x68, 0x06, 0x68, 0x05, 0x30, 0x06];
    let (mut cpu, mut bus) = machine(Model::Cdp1806, 0x0100, &program);
    cpu.r[1] = 0x0300;
    // EF1 asserted already when the counter starts: no event.
    bus.ef[0] = true;
    for _ in 0..13 {
        cpu.step(&mut bus);
    }
    assert_eq!(cpu.count, 3);
    for count in [2, 1] {
        bus.ef[0] = false;
        cpu.step(&mut bus);
        // EF2 does not count.
        bus.ef[1] = !bus.ef[1];
        cpu.step(&mut bus);
        bus.ef[0] = true;
        cpu.step(&mut bus);
        assert_eq!(cpu.count, count);
        assert_eq!(cpu.p, 3);
    }
    bus.ef[0] = false;
    cpu.step(&mut bus);
    bus.ef[0] = true;
    assert_eq!(cpu.step(&mut bus), 16);
    assert_eq!((cpu.count, cpu.cil), (3, true));
    assert_eq!(cpu.step(&mut bus), 8);
    assert_eq!(cpu.p, 1);

    // SCM2 counts on EF2.
    let program = [0xf8, 0x02, 0x68, 0x06, 0x68, 0x03, 0x30, 0x06];
    let (mut cpu, mut bus) = machine(Model::Cdp1806, 0x0100, &program);
    for _ in 0..3 {
        cpu.step(&mut bus);
    }
    bus.ef[0] = true;
    cpu.step(&mut bus);
    assert_eq!(cpu.count, 2);
    bus.ef[1] = true;
    cpu.step(&mut bus);
    assert_eq!(cpu.count, 1);
}

#[test]
fn pulse_counter() {
    // LDI 0 (256), LDC, SPM2, a loop of BR.
    let program = [0xf8, 0x00, 0x68, 0x06, 0x68, 0x02, 0x30, 0x06];
    let (mut cpu, mut bus) = machine(Model::Cdp1806, 0x0100, &program);
    cpu.r[1] = 0x0300;
    bus.ef[1] = true;
    for _ in 0..3 {
        cpu.step(&mut bus);
    }
    // A count each machine cycle while EF2 is asserted.
    for _ in 0..10 {
        assert_eq!(cpu.step(&mut bus), 16);
    }
    assert_eq!(cpu.count, 236);
    // EF1 does not stop it.
    bus.ef[0] = true;
    cpu.step(&mut bus);
    bus.ef[0] = false;
    cpu.step(&mut bus);
    assert_eq!(cpu.count, 232);
    // The pulse ends: the counter stops and sets CIL.
    bus.ef[1] = false;
    assert_eq!(cpu.step(&mut bus), 16);
    assert_eq!(
        (cpu.count, cpu.cil, cpu.counter),
        (232, true, Counter::Stopped)
    );
    assert_eq!(cpu.step(&mut bus), 8);
    assert_eq!(cpu.p, 1);
}

#[test]
fn ldc_on_a_running_counter_sets_its_load_value() {
    // LDI 4, LDC, STM, LDI 9, LDC, a loop of BR.
    let program = [
        0xf8, 0x04, 0x68, 0x06, 0x68, 0x07, 0xf8, 0x09, 0x68, 0x06, 0x30, 0x0a,
    ];
    let (mut cpu, mut bus) = machine(Model::Cdp1806, 0x0100, &program);
    cpu.r[1] = 0x0300;
    for _ in 0..5 {
        cpu.step(&mut bus);
    }
    assert_eq!((cpu.count, cpu.load, cpu.prescaler), (4, 9, 5));
    // The count runs out 4 × 32 machine cycles after STM, in the fetch of a BR: the interrupt
    // after its execute cycle.
    assert_eq!(until_interrupt(&mut cpu, &mut bus), (4 * 32 - 5 + 1) * 8);
    assert_eq!(cpu.count, 9);
}

#[test]
fn stpc_stops_the_counter() {
    // LDI 1, LDC, STM, STPC, a loop of BR.
    let program = [0xf8, 0x01, 0x68, 0x06, 0x68, 0x07, 0x68, 0x00, 0x30, 0x08];
    let (mut cpu, mut bus) = machine(Model::Cdp1806, 0x0100, &program);
    cpu.r[1] = 0x0300;
    for _ in 0..1000 {
        cpu.step(&mut bus);
    }
    assert_eq!((cpu.p, cpu.count, cpu.prescaler, cpu.cil), (3, 1, 0, false));
}

#[test]
fn reset_on_the_1806() {
    let program = [
        0xf8, 0x01, // LDI 1
        0x68, 0x06, // LDC
        0x68, 0x09, // ETQ
        0x68, 0x0b, // XID
        0x68, 0x0d, // CID
        0x68, 0x01, // DTC
        0x68, 0x07, // STM
    ];
    let (mut cpu, mut bus) = machine(Model::Cdp1806, 0x0100, &program);
    for _ in 0..7 {
        cpu.step(&mut bus);
    }
    assert!(cpu.etq && !cpu.xie && !cpu.cie && cpu.cil && cpu.counter == Counter::Timer);
    assert!(cpu.q());
    cpu.reset();
    assert!(!cpu.etq && cpu.xie && cpu.cie && !cpu.cil && cpu.counter == Counter::Stopped);
    assert_eq!(cpu.step(&mut bus), 9);
    assert!(!cpu.q());
    assert_eq!(bus.q, [false, true, false]);
}

#[test]
fn idle_stops_the_1806_timer() {
    // LDI 1, LDC, STM, IDL.
    let program = [0xf8, 0x01, 0x68, 0x06, 0x68, 0x07, 0x00, 0xf8, 0x77, 0x00];
    let (mut cpu, mut bus) = machine(Model::Cdp1806, 0x0100, &program);
    bus.load(0x0300, &RETURN);
    cpu.r[1] = 0x0300;
    cpu.r[2] = 0x0fff;
    run(&mut cpu, &mut bus);
    // Counted in IDL's fetch and execute cycles, then no more.
    assert_eq!(cpu.prescaler, 2);
    for _ in 0..1000 {
        assert_eq!(cpu.step(&mut bus), 8);
    }
    assert_eq!((cpu.prescaler, cpu.count, cpu.cil, cpu.p), (2, 1, false, 3));
    // An external interrupt still ends it.
    cpu.hold_interrupt();
    assert_eq!(cpu.step(&mut bus), 8);
    assert_eq!(cpu.p, 1);
    run(&mut cpu, &mut bus);
    assert_eq!(cpu.d, 0x77);
}

#[test]
fn long_branch_looks_at_its_condition_in_each_cycle() {
    // LDI 1, LDC, ETQ, CID, SPM1 with EF1 asserted: Q toggles in every machine cycle.
    let program = [
        0xf8, 0x01, 0x68, 0x06, 0x68, 0x09, 0x68, 0x0d, 0x68, 0x04, // set-up
        0xc1, 0x12, 0x34, // LBQ 1234
    ];
    let (mut cpu, mut bus) = machine(Model::Cdp1806, 0x0100, &program);
    bus.ef[0] = true;
    for _ in 0..5 {
        cpu.step(&mut bus);
    }
    assert!(!cpu.q());
    cpu.b = 0x77;
    // Q on at the fetch, off in the first execute cycle (the address's first byte passed), on
    // in the second (a branch with the holding register as it was), as in MAME.
    assert_eq!(cpu.step(&mut bus), 24);
    assert!(cpu.q());
    assert_eq!(cpu.pc(), 0x7734);
}
