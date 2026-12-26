mod conformance;

use super::*;

#[derive(Default)]
struct Pins {
    r: [u8; 11],
    d: u16,
}
impl Bus for Pins {
    fn read_r(&self, port: u8) -> u8 {
        if port >= 3 { 15 } else { 0 }
    }
    fn read_d(&self) -> u16 {
        15
    }
    fn write_r(&mut self, _: u64, port: u8, pins: u8) {
        self.r[usize::from(port)] = pins;
    }
    fn write_d(&mut self, _: u64, pins: u16) {
        self.d = pins;
    }
}

fn program(part: Part, words: &[u16]) -> (Cpu, Pins) {
    let mut bus = Pins::default();
    let mut image: Vec<_> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
    image.resize(ROM_WORDS * 2, 0);
    let cpu = Cpu::new(part, &image, &mut bus).expect("4K words");
    (cpu, bus)
}
fn run(cpu: &mut Cpu, bus: &mut Pins, n: usize) {
    for _ in 0..n {
        cpu.step(bus).expect("valid instruction");
    }
}

#[test]
fn direct_and_indirect_nibbles_and_decimal_carry() {
    // X=2, Y=15, store 9 and increment Y, skip the branch on wrap.
    let (mut c, mut pins) = program(
        Part::Hd614042,
        &[
            0x222, 0x21f, 0x299, 0x3ff, 0x231, 0x108, 0x2f, 0x0a6, 0x198, 0x2f, 0x0aa,
        ],
    );
    run(&mut c, &mut pins, 4);
    assert_eq!((c.pc, c.y, c.read(0x2f), c.st), (4, 0, 9, true));
    run(&mut c, &mut pins, 3);
    assert_eq!((c.a, c.carry, c.cycles()), (0, true, 8));
    run(&mut c, &mut pins, 2);
    assert_eq!((c.a, c.carry, c.cycles()), (9, true, 11));
}

#[test]
fn parts_have_different_ram_ports_and_timers() {
    for (part, ram, port, div) in [(Part::Hd614042, 7, 5, 1), (Part::Hd614140, 15, 0, 1024)] {
        let (mut c, mut pins) = program(part, &[0x1a7, 0x80, 0x235, 0x2d5, 0x1a7, 8]);
        run(&mut c, &mut pins, 4);
        assert_eq!((c.read(0x80), pins.r[5], c.timers.div[0]), (ram, port, div));
        assert_eq!(c.read(0xe0), 15);
    }
}

#[test]
fn pattern_can_drive_both_registers_and_ports() {
    let (mut c, mut pins) = program(Part::Hd614140, &[0x233, 0x1b0, 0x14d, 0x3ba]);
    run(&mut c, &mut pins, 2);
    assert_eq!(
        (c.a, c.b, pins.r[1], pins.r[2], c.cycles()),
        (10, 11, 10, 11, 3)
    );
    run(&mut c, &mut pins, 3);
    assert_eq!((c.pc, c.timers.phase, c.cycles()), (3, 4, 6));
}

#[test]
fn short_call_returns_across_a_page_and_stack_wraps() {
    let (mut c, mut pins) = program(Part::Hd614042, &[0x150, 0xff, 0x010]);
    Arc::make_mut(&mut c.rom)[0xff] = 0x1c2;
    c.sp = 1;
    run(&mut c, &mut pins, 2);
    assert_eq!((c.pc, c.sp, c.cycles()), (2, 61, 4));
    assert_eq!(c.read(0x3c1), 15);
    run(&mut c, &mut pins, 1);
    assert_eq!((c.pc, c.sp, c.cycles()), (0x100, 1, 7));
}

#[test]
fn standby_wakes_on_overflow_and_rtni_restores_flags() {
    // B vector at word 8. Clear carry, acknowledge B then return.
    let (mut c, mut pins) = program(
        Part::Hd614140,
        &[0x14c, 0x231, 0, 0, 0, 0, 0, 0, 0x0ec, 0x188, 2, 0x011],
    );
    c.st = false;
    c.carry = true;
    c.change_bit(&mut pins, 0, 0, true);
    c.change_bit(&mut pins, 2, 1, false);
    c.change_bit(&mut pins, 2, 0, true);
    assert!(!c.test_bit(2, 0), "request is clear-only");
    c.write(&mut pins, 9, 14);
    c.write(&mut pins, 10, 14);
    c.write(&mut pins, 11, 15);
    run(&mut c, &mut pins, 3);
    assert!(c.standby && c.test_bit(2, 0));
    assert_eq!((c.pc, c.timers.count[1]), (1, 0xfe));
    c.write(&mut pins, 9, 7); // external counter, no further ticks
    run(&mut c, &mut pins, 1);
    assert_eq!((c.pc, c.sp, c.carry, c.flags & 1), (9, 59, false, 0));
    run(&mut c, &mut pins, 2);
    assert_eq!(
        (c.pc, c.sp, c.carry, c.st, c.flags & 0x101),
        (1, 63, true, false, 1)
    );
    assert_eq!(c.cycles(), 11);
}

#[test]
fn timer_low_is_latched_only_by_a_full_high_read() {
    let (mut c, mut pins) = program(Part::Hd614042, &[]);
    c.write(&mut pins, 9, 6);
    c.write(&mut pins, 10, 15);
    c.write(&mut pins, 11, 3);
    assert!(c.test_bit(11, 3));
    assert_eq!(c.read(10), 0);
    assert_eq!(c.read(11), 3);
    c.cycle();
    assert_eq!(c.read(10), 15);
    assert_eq!((c.read(11), c.read(10)), (4, 0));
}
