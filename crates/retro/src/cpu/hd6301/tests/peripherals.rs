//! The timers, the ports and the serial interface.

use super::*;

// ---- Timer ----

#[test]
fn the_counter_counts_e_cycles_and_reads_whole() {
    // Five NOPs, LDD $09.
    let (cpu, _, cycles) = run(
        Variant::Hd6301V1,
        &[0x01, 0x01, 0x01, 0x01, 0x01, 0xdc, 0x09],
    );
    assert_eq!((cpu.d(), cycles), (5, 9));
}

#[test]
fn writing_the_counter() {
    let code = [
        0xcc, 0x12, 0x34, // LDD #$1234
        0xdd, 0x09, // STD $09: the high byte latched, then the whole word
        0xde, 0x09, // LDX $09
        0x97, 0x09, // STAA $09 alone: $FFF8
        0xdc, 0x09, // LDD $09
    ];
    let (cpu, _, _) = run(Variant::Hd6301V1, &code);
    assert_eq!(cpu.x, 0x1234 + 4);
    assert_eq!(cpu.d(), 0xfff8 + 3);
}

#[test]
fn overflow_and_its_clearing_sequence() {
    let code = [
        0x97, 0x09, // STAA $09: the counter at $FFF8
        0x01, 0x01, 0x01, 0x01, // to $FFFF: TOF (and OCF, the compare being $FFFF)
        0x96, 0x09, // LDAA $09 before TCSR was read: TOF stays
        0xd6, 0x08, // LDAB $08: TCSR
        0x96, 0x09, // LDAA $09: TOF cleared
        0x96, 0x08, // LDAA $08
    ];
    let (cpu, _, _) = run(Variant::Hd6301V1, &code);
    assert_eq!((cpu.b, cpu.a), (TOF | OCF, OCF));
}

#[test]
fn a_flag_set_after_tcsr_was_read_is_not_cleared() {
    let (mut cpu, mut bus) = machine(Variant::Hd6301V1, &[]);
    cpu.tcsr = TOF;
    cpu.pending_tcsr = 0;
    // TCSR read, then the flag set again, then the counter read: it stays.
    one(&mut cpu, &mut bus, &[0x96, 0x08]);
    cpu.tcsr |= TOF;
    cpu.pending_tcsr |= TOF;
    one(&mut cpu, &mut bus, &[0x96, 0x09]);
    assert_eq!(cpu.tcsr & TOF, TOF);
}

#[test]
fn output_compare_sets_ocf_and_its_clearing_sequence() {
    let code = [
        0xcc, 0x00, 0x40, // LDD #$0040
        0xdd, 0x0b, // STD $0B
        0x96, 0x08, // loop: LDAA $08
        0x84, 0x40, // ANDA #$40
        0x27, 0xfa, // BEQ loop
        0xde, 0x09, // LDX $09: when it was seen
        0x97, 0x0c, // STAA $0C: OCF cleared (TCSR was read)
        0xd6, 0x08, // LDAB $08
    ];
    let (cpu, _, _) = run(Variant::Hd6301V1, &code);
    assert_eq!((cpu.a, cpu.b), (OCF, 0));
    assert!((0x40..0x60).contains(&cpu.x), "{:04x}", cpu.x);
    // Without reading TCSR, a compare write does not clear it.
    let (mut cpu, mut bus) = machine(Variant::Hd6301V1, &[]);
    cpu.tcsr = OCF;
    cpu.pending_tcsr = OCF;
    one(&mut cpu, &mut bus, &[0x97, 0x0c]);
    assert_eq!(cpu.tcsr, OCF);
}

#[test]
fn output_compare_interrupts_periodically() {
    let code = [
        0xcc, 0x01, 0x00, // LDD #$0100
        0xdd, 0x0b, // STD $0B
        0x86, 0x08, // LDAA #EOCI
        0x97, 0x08, // STAA $08
        0x0e, // CLI
    ];
    let (program, _) = ended(&code);
    let (mut cpu, mut bus) = machine(Variant::Hd6301V1, &program);
    bus.set_vector(VECTOR_OCI, HANDLER);
    let handler = [
        0x7c, 0x20, 0x00, // INC $2000
        0x96, 0x08, // LDAA $08
        0xdc, 0x0b, // LDD $0B
        0xc3, 0x01, 0x00, // ADDD #$0100
        0xdd, 0x0b, // STD $0B
        0x3b, // RTI
    ];
    bus.load(HANDLER, &handler);
    run_until(&mut cpu, &mut bus, 0xb40);
    assert_eq!(bus.byte(0x2000), 11, "at $100, $200 … $B00");
}

#[test]
fn a_waiting_cpu_wakes_at_the_compare() {
    let code = [
        0xcc, 0x00, 0x30, // LDD #$0030: 3
        0xdd, 0x0b, // STD $0B: 7
        0x86, 0x08, // LDAA #EOCI: 9
        0x97, 0x08, // STAA $08: 12
        0x0e, // CLI: 13
        0x3e, // WAI: 22
    ];
    let (mut cpu, mut bus) = machine(Variant::Hd6301V1, &code);
    bus.set_vector(VECTOR_OCI, HANDLER);
    run_to(&mut cpu, &mut bus, HANDLER);
    assert_eq!(cpu.cycles(), 0x30 + 4);
}

#[test]
fn the_compare_drives_p21_when_it_is_an_output() {
    let code = [
        0x86, 0x02, 0x97, 0x01, // DDR2: P21 an output
        0x86, 0x01, 0x97, 0x08, // TCSR: OLVL
        0xcc, 0x00, 0x20, 0xdd, 0x0b, // compare at $20
    ];
    let (mut cpu, mut bus) = machine(Variant::Hd6301V1, &ended(&code).0);
    run_until(&mut cpu, &mut bus, 0x18);
    assert!(
        bus.outputs.iter().all(|&(port, _)| port != 2),
        "port 2 not written yet"
    );
    run_until(&mut cpu, &mut bus, 0x28);
    assert_eq!(bus.outputs.last(), Some(&(2, 0x1f)));
    assert_eq!(cpu.port_latch(2) & 0x02, 0x02);
}

#[test]
fn input_capture_on_the_selected_edge() {
    let (program, _) = ended(&[0x01; 10]);
    let (mut cpu, mut bus) = machine(Variant::Hd6301V1, &program);
    for _ in 0..10 {
        cpu.step(&mut bus);
    }
    cpu.set_tin(true);
    assert_eq!(cpu.tcsr & ICF, 0, "a rising edge, the falling one selected");
    cpu.set_tin(false);
    assert_eq!(cpu.tcsr & ICF, ICF);
    // LDAA $08, LDX $0D: the capture, ICF cleared; LDAB $08.
    bus.load(
        START,
        &[0x96, 0x08, 0xde, 0x0d, 0xd6, 0x08, 0x86, IEDG, 0x97, 0x08],
    );
    cpu.pc = START;
    for _ in 0..3 {
        cpu.step(&mut bus);
    }
    assert_eq!((cpu.a, cpu.x, cpu.b), (ICF, 10, 0));
    // The rising edge selected.
    cpu.step(&mut bus);
    cpu.step(&mut bus);
    let now = cpu.counter as u16;
    cpu.set_tin(true);
    assert_eq!((cpu.tcsr & ICF, cpu.icr), (ICF, now));
}

#[test]
fn capture_and_overflow_interrupts() {
    // EICI | ETOI, CLI, NOP.
    let (program, end) = ended(&[0x86, 0x14, 0x97, 0x08, 0x0e, 0x01]);
    let (mut cpu, mut bus) = machine(Variant::Hd6301V1, &program);
    bus.set_vector(VECTOR_ICI, 0x1801);
    bus.set_vector(VECTOR_TOI, 0x1802);
    run_to(&mut cpu, &mut bus, end);
    cpu.set_tin(true);
    cpu.set_tin(false);
    cpu.step(&mut bus);
    assert_eq!(cpu.pc, 0x1801);
    cpu.cc &= !I;
    cpu.tcsr &= !ICF;
    cpu.pc = end;
    run_until(&mut cpu, &mut bus, 0x1_0004);
    assert_eq!(cpu.pc, 0x1802, "the overflow at $FFFF");
}

#[test]
fn the_second_compare_of_the_y_parts() {
    let code = [
        0xcc, 0x00, 0x40, 0xdd, 0x19, // OCR2 = $0040
        0x86, 0x08, 0x97, 0x0f, // TCSR2: EOCI2
        0x0e, // CLI
    ];
    let (program, _) = ended(&code);
    let (mut cpu, mut bus) = machine(Variant::Hd6301Y0, &program);
    bus.set_vector(VECTOR_OCI, HANDLER);
    let handler = [
        0x96, 0x0f, // LDAA $0F: TCSR2
        0x97, 0x50, // STAA $50 (internal RAM)
        0xc6, 0x80, 0xd7, 0x1a, // OCR2 low = $80: OCF2 cleared
        0x7c, 0x20, 0x00, // INC $2000
        0x3b,
    ];
    bus.load(HANDLER, &handler);
    run_until(&mut cpu, &mut bus, 0x100);
    assert_eq!(bus.byte(0x2000), 2, "at $40 and $80");
    assert_eq!(cpu.ram()[0x10], OCF2 | 0x10 | EOCI2);
    assert_eq!(cpu.tcsr & OCF, 0, "the first compare is apart");
}

#[test]
fn the_compares_drive_p21_and_p25_on_the_y_parts() {
    let code = [
        0x86, 0x01, 0x97, 0x08, // TCSR: OLVL
        0x86, 0x07, 0x97, 0x0f, // TCSR2: OE1, OE2, OLVL2
        0xcc, 0x00, 0x30, 0xdd, 0x0b, // OCR1 = $30
        0xcc, 0x00, 0x60, 0xdd, 0x19, // OCR2 = $60
    ];
    let (mut cpu, mut bus) = machine(Variant::Hd6303Y, &ended(&code).0);
    run_until(&mut cpu, &mut bus, 0x38);
    assert_eq!(
        bus.outputs.last(),
        Some(&(2, 0xdf)),
        "P21 high, P25 still low"
    );
    run_until(&mut cpu, &mut bus, 0x68);
    assert_eq!(bus.outputs.last(), Some(&(2, 0xff)));
}

#[test]
fn timer_2_counts_to_its_constant() {
    let code = [
        0x86, 0x09, 0x97, 0x1c, // TCONR = 9
        0x86, 0x10, 0x97, 0x1b, // TCSR3: T2E, the E clock: counts this store's 3 cycles
        0x01, 0x01, 0x01, 0x01, 0x01, 0x01, // 9
    ];
    let (mut cpu, mut bus, _) = run(Variant::Hd6301X0, &code);
    assert_eq!((cpu.t2cnt, cpu.tcsr3), (9, T2E));
    one(&mut cpu, &mut bus, &[0x01]);
    assert_eq!((cpu.t2cnt, cpu.tcsr3), (0, T2E | CMF));
    // LDAA $1B; ANDA #$7F; STAA $1B: CMF cleared by writing 0.
    bus.load(START, &[0x96, 0x1b, 0x84, 0x7f, 0x97, 0x1b]);
    cpu.pc = START;
    for _ in 0..3 {
        cpu.step(&mut bus);
    }
    assert_eq!(cpu.a, T2E);
    assert_eq!(cpu.tcsr3 & CMF, 0);
    // A write to the counter stops it for the next instruction.
    one(&mut cpu, &mut bus, &[0x97, 0x1d]);
    assert_eq!(cpu.t2cnt, 0x10);
    one(&mut cpu, &mut bus, &[0x01]);
    assert_eq!(cpu.t2cnt, 0x11);
}

#[test]
fn timer_2_fast_count_matches_individual_ticks_across_wrap_and_compare() {
    let (mut original, mut bus) = machine(Variant::Hd6303Y, &[]);
    original.pending &= !CHECK_IRQ;
    original.counter = 127;
    for limit in [0, 1, 74, 254, 255] {
        original.tconr = limit;
        for start in 0..=255 {
            original.t2cnt = start;
            let until = u32::from(limit.wrapping_sub(start)) + 1;
            for (clock, divider) in [(0, 1), (1, 8), (2, 128), (3, 0)] {
                original.tcsr3 = T2E | 4 | clock; // toggle on every match
                for cycles in [1, 3, until - 1, until, until + 1, 256] {
                    let mut fast = original.clone();
                    let mut reference = original.clone();
                    fast.advance(&mut bus, cycles);
                    let ticks = if divider == 0 {
                        0
                    } else {
                        cycles.div_ceil(divider)
                    };
                    reference.timer2_ticks(&mut bus, ticks);
                    assert_eq!(fast.t2cnt, reference.t2cnt);
                    assert_eq!(fast.tcsr3, reference.tcsr3);
                    assert_eq!(fast.tout3, reference.tout3);
                    assert_eq!(fast.pending, reference.pending);
                }
            }
        }
    }
}

#[test]
fn timer_2_prescaler_follows_the_counter() {
    let (mut cpu, mut bus) = machine(Variant::Hd6301Y0, &[]);
    one(&mut cpu, &mut bus, &[0x86, 0x11]);
    one(&mut cpu, &mut bus, &[0x97, 0x1b]); // T2E, E/8
    let first = cpu.t2cnt;
    for _ in 0..64 {
        one(&mut cpu, &mut bus, &[0x01]);
    }
    assert_eq!(cpu.t2cnt, first + 8);
}

#[test]
fn timer_2_interrupts_and_toggles_its_output() {
    let code = [
        0x86, 199, 0x97, 0x1c, // TCONR = 199
        0x86, 0x54, 0x97, 0x1b, // TCSR3: ECMI, T2E, toggle the output
        0x0e, // CLI
    ];
    let (program, _) = ended(&code);
    let (mut cpu, mut bus) = machine(Variant::Hd6301Y0, &program);
    bus.set_vector(VECTOR_CMI, HANDLER);
    let handler = [
        0x96, 0x1b, 0x84, 0x7f, 0x97, 0x1b, // CMF cleared
        0x7c, 0x20, 0x00, // INC $2000
        0x3b,
    ];
    bus.load(HANDLER, &handler);
    run_until(&mut cpu, &mut bus, 2050);
    assert_eq!(bus.byte(0x2000), 10, "every 200 cycles from 207");
    let p2: Vec<u8> = bus
        .outputs
        .iter()
        .filter(|o| o.0 == 2)
        .map(|o| o.1)
        .collect();
    assert_eq!(p2.len(), 11);
    assert!(p2.iter().step_by(2).all(|&v| v == 0xbf));
    assert!(p2.iter().skip(1).step_by(2).all(|&v| v == 0xff));
}

// ---- Ports ----

#[test]
fn ports_apply_their_direction() {
    let code = [
        0x86, 0x0f, 0x97, 0x00, // DDR1 = $0F
        0x86, 0xa5, 0x97, 0x02, // P1 = $A5
        0x96, 0x02, // LDAA P1
        0xb7, 0x20, 0x00, // STAA $2000
        0x86, 0x0f, 0x97, 0x00, // DDR1 again, unchanged: no output
        0x86, 0xff, 0x97, 0x04, // DDR3 = $FF
        0xd6, 0x06, // LDAB P3: the latch alone
    ];
    let (program, end) = ended(&code);
    let (mut cpu, mut bus) = machine(Variant::Hd6301V1, &program);
    bus.pins[1] = 0x3c;
    run_to(&mut cpu, &mut bus, end);
    assert_eq!(bus.outputs, [(1, 0xf0), (1, 0xf5), (3, 0x00)]);
    assert_eq!((bus.byte(0x2000), cpu.b), (0x35, 0x00));
    assert_eq!(bus.port_reads, [1]);
    // A device pulling the output pins.
    cpu.set_input_override(3, 0x0f);
    bus.pins[3] = 0x0a;
    one(&mut cpu, &mut bus, &[0xd6, 0x06]);
    assert_eq!(cpu.b, 0x0a);
    assert_eq!((cpu.port_ddr(3), cpu.port_latch(1)), (0xff, 0xa5));
}

#[test]
fn port_2_of_the_v_parts_has_five_pins() {
    let code = [
        0x86, 0x15, 0x97, 0x03, // P2 = $15, all inputs
        0x86, 0x03, 0x97, 0x01, // DDR2 = $03
        0x86, 0x1f, 0x97, 0x01, // DDR2 = $1F
    ];
    let (_, bus, _) = run(Variant::Hd6301V1, &code);
    assert_eq!(bus.outputs, [(2, 0x15), (2, 0x1d), (2, 0x15)]);
}

#[test]
fn x_ports_have_their_narrow_directions_and_port_7() {
    let code = [
        0x86, 0x02, 0x97, 0x01, // DDR2 bit 1: P21–P27 outputs
        0x86, 0x00, 0x97, 0x03, // P2 = 0
        0x86, 0x01, 0x97, 0x04, // DDR3 bit 0: all outputs
        0x86, 0xff, 0x97, 0x18, // P7
        0x96, 0x18, // LDAA P7
        0xd6, 0x07, // LDAB P4: output only, the latch
        0x97, 0x00, // $00 and $05 are not registers on the X parts
        0x97, 0x05,
    ];
    let (program, end) = ended(&code);
    let (mut cpu, mut bus) = machine(Variant::Hd6301X0, &program);
    bus.pins[4] = 0x00;
    run_to(&mut cpu, &mut bus, end);
    assert_eq!(bus.outputs, [(2, 0x01), (3, 0x00), (7, 0x1f)]);
    assert_eq!((cpu.port_ddr(2), cpu.port_ddr(3)), (0xfe, 0xff));
    assert_eq!((cpu.a, cpu.b), (0xff, 0x00));
    assert!(!bus.port_reads.contains(&4));
    assert_eq!((bus.byte(0x00), bus.byte(0x05)), (0xff, 0xff));
    // Port 5 reads IRQ1 and IRQ2 low while they are active.
    cpu.set_irq1(true);
    cpu.set_irq2(true);
    one(&mut cpu, &mut bus, &[0x96, 0x15]);
    assert_eq!(cpu.a, 0xfc);
}

#[test]
fn y_ports_have_port_5_and_6_with_directions() {
    let code = [
        0x86, 0x01, 0x97, 0x00, // DDR1 bit 0: all outputs
        0x86, 0x0f, 0x97, 0x20, // DDR5 = $0F
        0x86, 0xa5, 0x97, 0x15, // P5 = $A5
        0x96, 0x15, // LDAA P5
        0xc6, 0xf0, 0xd7, 0x16, // DDR6 = $F0
        0xd6, 0x17, // LDAB P6
    ];
    let (program, end) = ended(&code);
    let (mut cpu, mut bus) = machine(Variant::Hd6301Y0, &program);
    bus.pins[5] = 0x3c;
    bus.pins[6] = 0x5a;
    run_to(&mut cpu, &mut bus, end);
    assert_eq!(bus.outputs, [(1, 0x00), (5, 0xf0), (5, 0xf5), (6, 0x0f)]);
    assert_eq!((cpu.a, cpu.b), (0x35, 0x0a));
}

#[test]
fn the_y_strobe_sets_port_6_flag_and_interrupts() {
    let (mut cpu, mut bus) = machine(Variant::Hd6301Y0, &[]);
    bus.set_vector(VECTOR_IRQ1, HANDLER);
    one(&mut cpu, &mut bus, &[0x86, 0x40]);
    one(&mut cpu, &mut bus, &[0x97, 0x21]); // P6CSR: IS interrupt enabled
    cpu.set_is3(&mut bus, true);
    assert_eq!(cpu.p6csr & 0x80, 0, "the falling edge sets the flag");
    cpu.set_is3(&mut bus, false);
    one(&mut cpu, &mut bus, &[0x96, 0x21]);
    assert_eq!(cpu.a, 0xc7);
    // Read the control register, then port 6: cleared.
    one(&mut cpu, &mut bus, &[0x96, 0x17]);
    assert_eq!(cpu.p6csr & 0x80, 0);
    cpu.set_is3(&mut bus, true);
    cpu.set_is3(&mut bus, false);
    cpu.cc &= !I;
    one(&mut cpu, &mut bus, &[0x01]);
    assert_eq!(cpu.pc, HANDLER);
}

#[test]
fn the_v_strobe_latches_port_3() {
    let (mut cpu, mut bus) = machine(Variant::Hd6301V1, &[]);
    bus.set_vector(VECTOR_IRQ1, HANDLER);
    one(&mut cpu, &mut bus, &[0x86, IS3_ENABLE | P3_LATCH]);
    one(&mut cpu, &mut bus, &[0x97, 0x0f]);
    bus.pins[3] = 0x5a;
    cpu.set_is3(&mut bus, true);
    bus.pins[3] = 0x00;
    one(&mut cpu, &mut bus, &[0x96, 0x06]);
    assert_eq!(cpu.a, 0x5a, "the latched pins");
    one(&mut cpu, &mut bus, &[0x96, 0x0f]);
    assert_eq!(cpu.a, IS3_FLAG | IS3_ENABLE | P3_LATCH);
    cpu.cc &= !I;
    one(&mut cpu, &mut bus, &[0x01]);
    assert_eq!(cpu.pc, HANDLER);
    one(&mut cpu, &mut bus, &[0x96, 0x06]);
    assert_eq!(
        cpu.p3csr & IS3_FLAG,
        0,
        "cleared by reading port 3 after the register"
    );
}

// ---- Standby, serial ----

#[test]
fn standby_stops_the_clock_until_reset() {
    let (mut cpu, mut bus) = machine(Variant::Hd6301V1, &ended(&[]).0);
    cpu.set_standby(true);
    let counter = cpu.counter;
    assert_eq!(cpu.step(&mut bus), IDLE_SLICE);
    assert_eq!((cpu.pc, cpu.counter), (START, counter));
    assert!(cpu.standby());
    cpu.set_standby(false);
    assert!(cpu.standby(), "only a reset leaves it");
    cpu.reset(&mut bus);
    assert!(!cpu.standby());
    // The Y parts' software standby: the RAM control register's bit 5 cleared.
    let (cpu, _, _) = run(Variant::Hd6301Y0, &[0x86, 0x58]);
    assert!(!cpu.standby());
    let (mut cpu, mut bus) = machine(Variant::Hd6301Y0, &[0x86, 0x58, 0x97, 0x14, 0x4c]);
    for _ in 0..4 {
        cpu.step(&mut bus);
    }
    assert!(cpu.standby());
    assert_eq!(cpu.pc, START + 4);
}

#[test]
fn serial_sends_at_once_and_interrupts_while_empty() {
    let code = [
        0x86, TE, 0x97, 0x11, // TRCSR: TE
        0x96, 0x11, // LDAA TRCSR
        0x97, 0x13, // STAA TDR: sent at once
        0xd6, 0x11, // LDAB TRCSR
    ];
    let (cpu, _, _) = run(Variant::Hd6301V1, &code);
    assert_eq!((cpu.a, cpu.b), (TDRE | TE, TDRE | TE));
    let code = [0x86, TE | TIE, 0x97, 0x11, 0x0e];
    let (mut cpu, mut bus) = machine(Variant::Hd6301V1, &ended(&code).0);
    bus.set_vector(VECTOR_SCI, HANDLER);
    for _ in 0..5 {
        cpu.step(&mut bus);
    }
    assert_eq!(cpu.pc, HANDLER);
}

#[test]
fn serial_through_the_pins_shifts_bits_at_the_programmed_rate() {
    // E/16: ten idle bits after TE, then start, 0x55 from its lowest bit, stop.
    let code = [
        0x86,
        0x04,
        0x97,
        0x10, // RMCR: internal clock, E/16
        0x86,
        TE | RE,
        0x97,
        0x11, // TRCSR
        0xd6,
        0x11, // LDAB TRCSR: TDRE read, cleared by the write
        0x86,
        0x55,
        0x97,
        0x13, // TDR
    ];
    let (program, end) = ended(&code);
    let (mut cpu, mut bus) = machine(Variant::Hd6301V1, &program);
    cpu.set_serial_pins(true);
    run_to(&mut cpu, &mut bus, end);
    let (bit, _) = cpu.serial_clock().expect("a clock");
    assert_eq!(bit, 16);
    bus.outputs.clear();
    let start = cpu.cycles();
    run_until(&mut cpu, &mut bus, start + 16 * 30);
    let sent: Vec<u8> = bus
        .outputs
        .iter()
        .filter(|&&(port, _)| port == 2)
        .map(|&(_, value)| value >> 4 & 1)
        .collect();
    let mut frame = vec![1; 9];
    frame.extend([0, 1, 0, 1, 0, 1, 0, 1, 0, 1]);
    assert_eq!(sent, frame, "the last idle bits, the frame");
    assert_eq!(cpu.trcsr & TDRE, TDRE);
    // Received: P23 read at each bit time, 0xA5 framed.
    let mut line = vec![1, 1, 0];
    line.extend((0..8).map(|i| (0xa5u8 >> i) & 1));
    line.extend([1, 1]);
    let (_, next) = cpu.serial_clock().expect("a clock");
    for (i, &level) in line.iter().enumerate() {
        bus.pins[2] = if level == 1 { 0xff } else { 0xf7 };
        run_until(&mut cpu, &mut bus, next + 16 * i as u64 + 8);
    }
    assert_eq!(cpu.trcsr & (RDRF | ORFE), RDRF);
    assert_eq!(cpu.rdr, 0xa5);
    // Without the pins, a byte is sent at once and nothing is read.
    let (_, bus, _) = run(Variant::Hd6301V1, &code);
    assert!(bus.port_reads.is_empty());
}
