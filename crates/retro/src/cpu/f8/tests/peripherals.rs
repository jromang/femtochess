//! The support chips' timer.

use super::super::peripherals::COUNTS;
use super::*;

// ---- The support chips' timer ----

/// The 3853's shift register, one count.
fn shift(value: u8) -> u8 {
    let bit = |n: u8| (value >> n) & 1;
    value << 1 | (bit(7) ^ bit(5) ^ bit(4) ^ bit(3) ^ 1)
}

#[test]
fn polynomial_counter_table() {
    // Every value but 0xFF takes a different number of counts, from 0 to 254.
    let mut seen = [false; 255];
    for value in 0..0xffu8 {
        let counts = COUNTS[usize::from(value)];
        assert!(counts < 255);
        assert!(!seen[usize::from(counts)]);
        seen[usize::from(counts)] = true;
    }
    assert_eq!(COUNTS[0xfe], 254);
    assert_eq!(shift(0xff), 0xff);
    // Each count brings the register one count nearer.
    for value in 0..0xffu8 {
        let counts = COUNTS[usize::from(value)];
        if counts > 0 {
            assert_eq!(COUNTS[usize::from(shift(value))], counts - 1);
        } else {
            assert_eq!(shift(value), 0xfe);
        }
    }
}

#[test]
fn smi_vector_registers() {
    let mut timer = Timer::new(Chip::F3853);
    assert_eq!((timer.read(0), timer.read(1)), (0, 0));
    timer.write(0x0c, 0x12);
    timer.write(0x0d, 0xb4);
    assert_eq!((timer.read(0x0c), timer.read(0x0d)), (0x12, 0xb4));
    // The control and timer ports are write-only.
    timer.write(2, 3);
    timer.write(3, 0x55);
    assert_eq!((timer.read(2), timer.read(3)), (0, 0));
    // A reset clears the vector.
    timer.reset();
    assert_eq!((timer.read(0), timer.read(1)), (0, 0));
}

#[test]
fn smi_timer_interrupt() {
    let mut timer = Timer::new(Chip::F3853);
    timer.write(0, 0x12);
    timer.write(1, 0xb4);
    timer.write(2, 3); // timer interrupts
    timer.write(3, 0xfe); // 254 counts of 31 cycles
    timer.clock(31 * 254 - 1);
    assert!(!timer.requesting());
    assert_eq!(timer.acknowledge(), None);
    timer.clock(1);
    assert!(timer.requesting());
    // The timer's vector has bit 7 clear.
    assert_eq!(timer.acknowledge(), Some(0x1234));
    assert!(!timer.requesting());
    assert_eq!(timer.acknowledge(), None);
    // Then every 255 counts, whatever was loaded.
    timer.clock(31 * 255 - 1);
    assert!(!timer.requesting());
    timer.clock(1);
    assert!(timer.requesting());
    // Big steps catch up.
    timer.acknowledge();
    timer.clock(31 * 255 * 3);
    assert!(timer.requesting());
    // Loading drops a pending request.
    timer.write(3, 0xfe);
    assert!(!timer.requesting());
    // Other values: their place in the sequence.
    for value in [0x00, 0x01, 0x80, 0xfd] {
        timer.write(3, value);
        let cycles = 31 * u32::from(COUNTS[usize::from(value)]);
        if cycles > 0 {
            timer.clock(cycles - 1);
            assert!(!timer.requesting(), "{value:02x}");
        }
        timer.clock(1);
        assert!(timer.requesting(), "{value:02x}");
    }
}

#[test]
fn smi_timer_stops_and_masks() {
    let mut timer = Timer::new(Chip::F3853);
    // 0xFF stops it.
    timer.write(2, 3);
    timer.write(3, 0xff);
    timer.clock(1_000_000);
    assert!(!timer.requesting());
    // Without timer interrupts enabled, time-outs are not latched.
    timer.write(2, 0);
    timer.write(3, 0xfe);
    timer.clock(31 * 254);
    timer.write(2, 3);
    assert!(!timer.requesting());
    timer.clock(31 * 255);
    assert!(timer.requesting());
    // 2 enables nothing.
    timer.write(3, 0xfe);
    timer.write(2, 2);
    timer.clock(31 * 254);
    assert!(!timer.requesting());
    // A request latched, then both sources disabled: it waits.
    timer.write(2, 3);
    timer.clock(31 * 255);
    timer.write(2, 0);
    assert!(!timer.requesting());
    assert_eq!(timer.acknowledge(), None);
    timer.write(2, 3);
    assert!(timer.acknowledge().is_some());
}

#[test]
fn smi_external_interrupt() {
    let mut timer = Timer::new(Chip::F3853);
    timer.write(0, 0x0a);
    timer.write(1, 0x00);
    // Disabled: ignored.
    timer.set_external_interrupt(true);
    timer.set_external_interrupt(false);
    assert!(!timer.requesting());
    timer.write(2, 1);
    timer.set_external_interrupt(true);
    assert!(timer.requesting());
    // Its vector has bit 7 set.
    assert_eq!(timer.acknowledge(), Some(0x0a80));
    // Held active: no new request; released and active again: one.
    timer.set_external_interrupt(true);
    assert!(!timer.requesting());
    timer.set_external_interrupt(false);
    timer.set_external_interrupt(true);
    assert!(timer.requesting());
    // Timer time-outs are not latched while external interrupts are chosen.
    timer.acknowledge();
    timer.write(3, 0xfe);
    timer.clock(31 * 255 * 2);
    assert!(!timer.requesting());
}

#[test]
fn psu_mask_vector_and_ports() {
    let mut timer = Timer::new(Chip::F3851 { vector: 0x0300 });
    // Ports 0 and 1 are the machine's I/O ports.
    timer.write(0, 0x12);
    timer.write(1, 0x34);
    assert_eq!((timer.read(0), timer.read(1)), (0, 0));
    timer.write(2, 3);
    timer.write(3, 0x00);
    timer.clock(31 * u32::from(COUNTS[0]));
    assert_eq!(timer.acknowledge(), Some(0x0300));
    timer.write(2, 1);
    timer.set_external_interrupt(true);
    assert_eq!(timer.acknowledge(), Some(0x0380));
}

#[test]
fn f38t56_timer() {
    let mut timer = Timer::new(Chip::F38T56 { vector: 0x5020 });
    // Stopped at power-on.
    timer.write(7, 3);
    timer.clock(100_000);
    assert_eq!(timer.read(7), 3);
    // Start, prescaler 2 (bit 5), timer interrupts; modulo 10.
    timer.write(6, 0x08 | 0x20 | 0x02);
    timer.write(7, 10);
    timer.clock(2 * 3);
    assert_eq!(timer.read(7), 7);
    timer.clock(2 * 7 - 1);
    assert!(!timer.requesting());
    timer.clock(1);
    assert!(timer.requesting());
    assert_eq!(timer.read(7), 10); // reloaded
    assert_eq!(timer.acknowledge(), Some(0x5020));
    // Every 10 counts after.
    timer.clock(2 * 10 * 5);
    assert!(timer.requesting());
    assert_eq!(timer.read(7), 10);
    // Prescalers: 2, 5, 20 and their products.
    for (bits, prescaler) in [
        (0x20, 2),
        (0x40, 5),
        (0x80, 20),
        (0x60, 10),
        (0xa0, 40),
        (0xc0, 100),
        (0xe0, 200),
    ] {
        let mut timer = Timer::new(Chip::F38T56 { vector: 0 });
        timer.write(2, 0x08 | bits);
        timer.write(3, 100);
        timer.clock(prescaler * 30 - 1);
        assert_eq!(timer.read(3), 71, "{bits:02x}");
        timer.clock(1);
        assert_eq!(timer.read(3), 70, "{bits:02x}");
    }
    // Stopping freezes the count.
    let mut timer = Timer::new(Chip::F38T56 { vector: 0 });
    timer.write(2, 0x08 | 0x20);
    timer.write(3, 50);
    timer.clock(20);
    timer.write(2, 0x20);
    timer.clock(1000);
    assert_eq!(timer.read(3), 40);
    // Modulo 0: 256 counts.
    let mut timer = Timer::new(Chip::F38T56 { vector: 0 });
    timer.write(2, 0x08 | 0x20 | 0x02);
    timer.write(3, 0);
    timer.clock(2 * 255);
    assert!(!timer.requesting());
    timer.clock(2);
    assert!(timer.requesting());
}

#[test]
fn f38t56_external_interrupt() {
    let mut timer = Timer::new(Chip::F38T56 { vector: 0x0020 });
    assert_eq!(timer.read(2), 0x80);
    timer.set_external_interrupt(true);
    assert_eq!(timer.read(2), 0x00);
    assert!(!timer.requesting());
    timer.set_external_interrupt(false);
    timer.write(2, 0x01);
    timer.set_external_interrupt(true);
    assert_eq!(timer.acknowledge(), Some(0x00a0));
}

#[test]
fn f3856_timer() {
    let mut timer = Timer::new(Chip::F3856 { vector: 0x0100 });
    // Running at power-on (bit 4 clear), prescaler 32.
    timer.write(3, 5);
    timer.clock(32 * 2);
    assert_eq!(timer.read(3), 3);
    // Prescaler 2, timer interrupts; stops with bit 4.
    timer.write(2, 0x0c | 0x03);
    timer.write(3, 4);
    timer.clock(2 * 4);
    assert_eq!(timer.acknowledge(), Some(0x0100));
    assert_eq!(timer.read(3), 0); // no modulo: reloaded with 0
    timer.write(2, 0x10 | 0x0c | 0x03);
    timer.clock(10_000);
    assert!(!timer.requesting());
    // 2 enables both; the external vector wins.
    timer.write(2, 0x02);
    timer.set_external_interrupt(true);
    assert_eq!(timer.acknowledge(), Some(0x0180));
}

#[test]
fn cpu_with_smi_timer_interrupts() {
    // 0000: LI 0; OUT 0C; LI 0x40; OUT 0D      vector 0x0040
    // 0008: LIS 0; LR 0,A                       r0 counts the interrupts
    // 000a: LI 0xfe; OUT 0F; LIS 3; OUT 0E      254 counts, timer interrupts
    // 0011: EI
    // 0012: NOP; BR 0x12
    // 0040: LR A,0; INC; LR 0,A; EI; POP
    let program = [
        0x20, 0x00, 0x27, 0x0c, 0x20, 0x40, 0x27, 0x0d, 0x70, 0x50, 0x20, 0xfe, 0x27, 0x0f, 0x73,
        0x27, 0x0e, 0x1b, 0x2b, 0x90, 0xfe,
    ];
    let (mut cpu, mut bus) = load(&program);
    bus.memory[0x40..0x45].copy_from_slice(&[0x40, 0x1f, 0x50, 0x1b, 0x1c]);
    let mut first = None;
    while cpu.cycles < 70 + 31 * (254 + 255 * 10) + 2000 {
        let cycles = cpu.step(&mut bus);
        bus.timer.clock(cycles);
        if first.is_none() && cpu.pc0 == 0x40 {
            first = Some(cpu.cycles);
        }
    }
    assert_eq!(cpu.scratchpad[0], 11);
    assert_eq!(bus.acknowledged, 11);
    // The first comes 254 counts after the timer was loaded (by the OUT at cycle 70),
    // within an instruction or two.
    let first = first.unwrap_or(0);
    assert!(
        (70 + 31 * 254..70 + 31 * 254 + 60).contains(&first),
        "{first}"
    );
    // The main loop goes on.
    assert!((0x12..0x15).contains(&cpu.pc0) || (0x40..0x45).contains(&cpu.pc0));
}

#[test]
fn a_clock_beyond_the_countdown_range_is_exact() {
    // The countdown is 32-bit: a longer clock is split, the counts are the same as in steps.
    for chip in [Chip::F3853, Chip::F3856 { vector: 0 }] {
        let mut once = Timer::new(chip);
        once.write(2, 0x03);
        once.write(3, 0x37);
        let mut steps = once.clone();
        once.clock(u32::MAX);
        let mut left = u32::MAX;
        while left > 0 {
            let slice = left.min(999_983);
            steps.clock(slice);
            left -= slice;
        }
        assert_eq!(once, steps, "{chip:?}");
        assert!(once.requesting());
    }
}
