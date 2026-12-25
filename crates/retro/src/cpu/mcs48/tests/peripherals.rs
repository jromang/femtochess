//! The ports, the timer and counter, the interrupts.

use super::*;

#[test]
fn ports_are_quasi_bidirectional_and_bus_is_not() {
    let (mut cpu, mut bus) = machine(&[
        IN_P1, MOV_A_N, 0x3c, OUTL_P1, IN_P1, ANL_P1, 0x0f, ORL_P1, 0x80, IN_P2, OUTL_P2, ORL_P2,
        0xf0, ANL_P2, 0x3c, IN_P2, INS_BUS, OUTL_BUS, ANL_BUS, 0x0f, ORL_BUS, 0x81,
    ]);
    bus.pins = [0x5a, 0xf0, 0x0f];
    for a in [
        0xf0, // the pins, the latch all 1
        0x3c, 0x3c, 0x30, // the pins and the latch
        0x30, 0x30, // ANL and ORL work on the latch, whatever the pins
        0x0f, 0x0f, 0x0f, 0x0f, 0x0c, // P2 the same
        0x5a, 0x5a, 0x5a, 0x5a, // BUS: the pins as they are
    ] {
        cpu.step(&mut bus);
        assert_eq!(cpu.a(), a);
    }
    assert_eq!(
        bus.writes(),
        [
            (Port::P1, 0x3c),
            (Port::P1, 0x0c),
            (Port::P1, 0x8c),
            (Port::P2, 0x0f),
            (Port::P2, 0xff),
            (Port::P2, 0x3c),
            (Port::Bus, 0x5a),
            (Port::Bus, 0x0a),
            (Port::Bus, 0xdb),
        ]
    );
    assert_eq!((cpu.p1(), cpu.p2()), (0x8c, 0x3c));
    assert_eq!(cpu.cycles(), 15 * 2 * 15);
}

#[test]
fn the_8243_expander_goes_through_p2_and_prog() {
    let (mut cpu, mut bus) = machine(&[
        MOV_A_N, 0x50,    // MOV A,#50
        OUTL_P2, // OUTL P2,A
        0x0d,    // MOVD A,P5
        MOV_A_N, 0x3c, // MOV A,#3C
        0x3e, // MOVD P6,A
        0x8f, // ORLD P7,A
        0x9c, // ANLD P4,A
    ]);
    bus.pins[slot(Port::P2)] = 0xa7;
    run(&mut cpu, &mut bus, 2);
    bus.events.clear();
    assert_eq!(cpu.step(&mut bus), 30);
    assert_eq!((cpu.a(), cpu.p2()), (0x07, 0x5f));
    cpu.step(&mut bus);
    for _ in 0..3 {
        assert_eq!(cpu.step(&mut bus), 30);
    }
    use Event::{Prog, Read, Write};
    let p2 = |value| Write(Port::P2, value);
    assert_eq!(
        bus.events,
        [
            p2(0x51), // read, P5
            Prog(false),
            p2(0x5f),
            Read(Port::P2),
            Prog(true),
            p2(0x56), // write, P6
            Prog(false),
            p2(0x5c),
            Prog(true),
            p2(0x5b), // OR, P7
            Prog(false),
            p2(0x5c),
            Prog(true),
            p2(0x5c), // AND, P4
            Prog(false),
            p2(0x5c),
            Prog(true),
        ]
    );
}

/// The timer read by MOV A,T after STRT T from 0 and `count` NOPs.
fn timer_after(count: usize) -> u8 {
    let (mut cpu, mut bus) = machine(&code(&[
        &[MOV_A_N, 0, MOV_T_A, STRT_T],
        &nops(count),
        &[MOV_A_T],
    ]));
    run(&mut cpu, &mut bus, 3 + count + 1);
    cpu.a()
}

#[test]
fn the_timer_counts_every_32_machine_cycles() {
    // STRT T's own cycle does not count, MOV A,T's does.
    assert_eq!(timer_after(30), 0);
    assert_eq!(timer_after(31), 1);
    assert_eq!(timer_after(62), 1);
    assert_eq!(timer_after(63), 2);
    // MOV R2,#100, 100 DJNZ, MOV A,T: 203 cycles.
    let (mut cpu, mut bus) = machine(&[STRT_T, 0xba, 100, 0xea, 0x03, MOV_A_T]);
    run_until(&mut cpu, &mut bus, 0x006);
    assert_eq!(cpu.a(), 6);
}

#[test]
fn the_timer_matches_mames_notes() {
    // mcs48.cpp: A = 0xff after 30 NOPs, 0 after 31.
    let read = |count: usize| {
        let (mut cpu, mut bus) = machine(&code(&[
            &[STOP_TCNT, MOV_A_N, 0xff, MOV_T_A, STRT_T],
            &nops(count),
            &[MOV_A_T],
        ]));
        run(&mut cpu, &mut bus, 4 + count + 1);
        cpu.a()
    };
    assert_eq!(read(30), 0xff);
    assert_eq!(read(31), 0x00);
    // A = 0x20 when the timer interrupt comes.
    let main = code(&[
        &[STOP_TCNT, MOV_A_N, 0xff, MOV_T_A, INC_A, EN_TCNTI, STRT_T],
        &[INC_A; 40],
    ]);
    let (mut cpu, mut bus) = with_interrupts(&main);
    run_until(&mut cpu, &mut bus, 0x060);
    assert_eq!(cpu.a(), 0x20);
}

#[test]
fn strt_t_restarts_the_prescaler_stop_tcnt_freezes_the_timer() {
    let (mut cpu, mut bus) = machine(&code(&[
        &[STRT_T],
        &nops(20),
        &[STRT_T],
        &nops(30),
        &[MOV_A_T],
    ]));
    run(&mut cpu, &mut bus, 53);
    assert_eq!(cpu.a(), 0);
    let (mut cpu, mut bus) = machine(&code(&[
        &[STRT_T],
        &nops(40),
        &[STOP_TCNT],
        &nops(100),
        &[MOV_A_T],
    ]));
    run(&mut cpu, &mut bus, 143);
    assert_eq!(cpu.a(), 1);
}

#[test]
fn an_overflow_sets_the_flag_jtf_tests_and_clears() {
    let (mut cpu, mut bus) = machine(&code(&[
        &[MOV_A_N, 0xff, MOV_T_A, STRT_T],
        &nops(31),
        &[JTF, 0x80],
    ]));
    bus.load(0x080, &[JTF, 0x90, EN_TCNTI, NOP, NOP]);
    // JTF's two cycles overflow the timer, then it tests the flag.
    run(&mut cpu, &mut bus, 3 + 31 + 1);
    assert_eq!((cpu.pc(), cpu.timer()), (0x080, 0));
    cpu.step(&mut bus);
    assert_eq!(cpu.pc(), 0x082);
    // Its interrupt was disabled: the overflow is not kept for later.
    run(&mut cpu, &mut bus, 3);
    assert_eq!((cpu.pc(), cpu.in_interrupt()), (0x085, false));
}

#[test]
fn the_timer_interrupts_at_vector_7() {
    // JMP 0x015 to itself: 32 of them overflow the timer.
    let (mut cpu, mut bus) =
        with_interrupts(&[MOV_A_N, 0xfe, MOV_T_A, EN_TCNTI, STRT_T, 0x04, 0x15]);
    run(&mut cpu, &mut bus, 5 + 32);
    assert_eq!(
        (cpu.pc(), cpu.timer(), cpu.in_interrupt()),
        (0x015, 0, false)
    );
    // The interrupt's two cycles, then the JMP at the vector.
    assert_eq!(cpu.step(&mut bus), 60);
    assert_eq!((cpu.pc(), cpu.in_interrupt()), (0x060, true));
    assert_eq!((cpu.ram()[8], cpu.ram()[9], cpu.psw() & 7), (0x15, 0x00, 1));
    run(&mut cpu, &mut bus, 2);
    assert_eq!(
        (cpu.pc(), cpu.in_interrupt(), cpu.register(7)),
        (0x015, false, 1)
    );
    assert!(cpu.timer_flag, "JTF would jump too");
    run(&mut cpu, &mut bus, 20);
    assert_eq!((cpu.in_interrupt(), cpu.register(7)), (false, 1));
}

#[test]
fn the_counter_counts_falling_edges_on_t1() {
    let (mut cpu, mut bus) = machine(&code(&[
        &[MOV_A_N, 0, MOV_T_A, STRT_CNT],
        &nops(20),
        &[MOV_A_T],
    ]));
    bus.t[1] = true;
    run(&mut cpu, &mut bus, 3);
    for i in 1..=20 {
        bus.t[1] = i % 2 == 0;
        cpu.step(&mut bus);
    }
    bus.t[1] = true;
    cpu.step(&mut bus);
    assert_eq!(cpu.a(), 10);

    // Once a machine cycle: MOV R2,#0 sees T1 low twice, one edge.
    let (mut cpu, mut bus) =
        machine(&[MOV_A_N, 0, MOV_T_A, STRT_CNT, 0xba, 0x00, NOP, NOP, MOV_A_T]);
    bus.t[1] = true;
    run(&mut cpu, &mut bus, 3);
    for t1 in [false, true, false, false] {
        bus.t[1] = t1;
        cpu.step(&mut bus);
    }
    assert_eq!(cpu.a(), 2);

    // Its overflow sets the flag.
    let (mut cpu, mut bus) = machine(&[MOV_A_N, 0xff, MOV_T_A, STRT_CNT, JTF, 0x40]);
    bus.t[1] = true;
    run(&mut cpu, &mut bus, 3);
    bus.t[1] = false;
    cpu.step(&mut bus);
    assert_eq!((cpu.pc(), cpu.timer()), (0x040, 0));
}

#[test]
fn the_external_interrupt_is_level_sensitive() {
    let (mut cpu, mut bus) = with_interrupts(&[EN_I, NOP, NOP, 0x04, 0x13]);
    run(&mut cpu, &mut bus, 3);
    assert_eq!(cpu.pc(), 0x012);
    cpu.set_interrupt(true);
    assert_eq!(cpu.step(&mut bus), 60);
    assert_eq!((cpu.pc(), cpu.in_interrupt()), (0x040, true));
    assert_eq!((cpu.ram()[8], cpu.ram()[9], cpu.psw() & 7), (0x12, 0x00, 1));
    // None within the interrupt.
    assert_eq!(cpu.step(&mut bus), 15);
    assert_eq!(cpu.step(&mut bus), 30);
    assert_eq!(
        (cpu.pc(), cpu.in_interrupt(), cpu.psw() & 7),
        (0x012, false, 0)
    );
    // Still asserted: again at once.
    assert_eq!(cpu.step(&mut bus), 60);
    assert_eq!(cpu.pc(), 0x040);
    cpu.set_interrupt(false);
    run(&mut cpu, &mut bus, 2);
    assert_eq!((cpu.pc(), cpu.in_interrupt()), (0x012, false));
    assert_eq!(cpu.step(&mut bus), 15);
    assert_eq!((cpu.pc(), cpu.register(6)), (0x013, 2));
}

#[test]
fn en_i_and_dis_i() {
    let (mut cpu, mut bus) = with_interrupts(&[NOP, EN_I, DIS_I, NOP, NOP]);
    cpu.set_interrupt(true);
    run(&mut cpu, &mut bus, 2);
    assert!(!cpu.in_interrupt(), "disabled since reset");
    assert_eq!(cpu.step(&mut bus), 15);
    assert_eq!(cpu.step(&mut bus), 60, "before the instruction after EN I");
    assert_eq!(cpu.ram()[8], 0x12);
    cpu.set_interrupt(false);
    run(&mut cpu, &mut bus, 2);
    assert_eq!(cpu.pc(), 0x012);
    cpu.step(&mut bus);
    cpu.set_interrupt(true);
    run(&mut cpu, &mut bus, 2);
    assert_eq!(
        (cpu.pc(), cpu.in_interrupt(), cpu.register(6)),
        (0x015, false, 1)
    );
}

/// A timer overflow waiting for its interrupt, the main program at 0x036, INT not asserted.
fn timer_pending() -> (Cpu, TestBus) {
    let main = code(&[&[EN_I, EN_TCNTI, MOV_A_N, 0xff, MOV_T_A, STRT_T], &nops(40)]);
    let (mut cpu, mut bus) = with_interrupts(&main);
    run(&mut cpu, &mut bus, 6 + 32);
    assert_eq!(
        (cpu.timer(), cpu.pc(), cpu.in_interrupt()),
        (0, 0x036, false)
    );
    (cpu, bus)
}

#[test]
fn the_external_interrupt_comes_before_the_timers() {
    let (mut cpu, mut bus) = timer_pending();
    cpu.set_interrupt(true);
    cpu.step(&mut bus);
    assert_eq!(cpu.pc(), 0x040);
    cpu.set_interrupt(false);
    run(&mut cpu, &mut bus, 2);
    assert_eq!(cpu.pc(), 0x036);
    cpu.step(&mut bus);
    assert_eq!((cpu.pc(), cpu.ram()[8]), (0x060, 0x36), "then the timer's");
    run(&mut cpu, &mut bus, 3);
    assert_eq!((cpu.pc(), cpu.register(6), cpu.register(7)), (0x037, 1, 1));
}

#[test]
fn dis_tcnti_drops_a_waiting_timer_interrupt() {
    let (mut cpu, mut bus) = timer_pending();
    bus.load(0x040, &[DIS_TCNTI, EN_TCNTI, RETR]);
    cpu.set_interrupt(true);
    cpu.step(&mut bus);
    cpu.set_interrupt(false);
    run(&mut cpu, &mut bus, 3);
    assert_eq!(cpu.pc(), 0x036);
    cpu.step(&mut bus);
    assert_eq!(
        (cpu.pc(), cpu.in_interrupt(), cpu.register(7)),
        (0x037, false, 0)
    );
}

#[test]
fn interrupts_run_in_memory_bank_0() {
    let mut bus = TestBus::new();
    bus.load(0x000, &[0x04, 0x10]);
    bus.load(0x003, &[0x04, 0x40]);
    bus.load(0x010, &[EN_I, SEL_MB1, 0x04, 0x20]); // JMP 0x820
    bus.load(0x820, &[NOP, 0x04, 0x20]); // JMP 0x820
    bus.load(0x040, &[0x04, 0x50]); // JMP 0x050, whatever SEL MB1
    bus.load(0x050, &[0x14, 0x58, RETR]); // CALL 0x058
    bus.load(0x058, &[RET]);
    let mut cpu = Cpu::new(Part::I8050);
    run(&mut cpu, &mut bus, 5);
    assert_eq!(cpu.pc(), 0x821);
    cpu.set_interrupt(true);
    cpu.step(&mut bus);
    cpu.set_interrupt(false);
    assert_eq!((cpu.pc(), cpu.ram()[8], cpu.ram()[9]), (0x040, 0x21, 0x08));
    for pc in [0x050, 0x058, 0x052, 0x821, 0x820] {
        cpu.step(&mut bus);
        assert_eq!(cpu.pc(), pc);
    }
}

#[test]
fn jni_jumps_while_the_line_is_asserted() {
    let (mut cpu, mut bus) = machine(&[JNI, 0x40]);
    cpu.step(&mut bus);
    assert_eq!(cpu.pc(), 0x002);
    let (mut cpu, mut bus) = machine(&[JNI, 0x40]);
    cpu.set_interrupt(true);
    cpu.step(&mut bus);
    assert_eq!((cpu.pc(), cpu.in_interrupt()), (0x040, false));
    // An interrupt right after a JNI that missed the line returns to its target, as in MAME.
    let (mut cpu, mut bus) = with_interrupts(&[EN_I, JNI, 0x30, NOP]);
    run(&mut cpu, &mut bus, 3);
    assert_eq!(cpu.pc(), 0x013);
    cpu.set_interrupt(true);
    assert_eq!(cpu.step(&mut bus), 60);
    assert_eq!((cpu.pc(), cpu.ram()[8]), (0x040, 0x30));
}
