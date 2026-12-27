//! Synthetic instruction streams. Each starts with the reset vector.
mod conformance;

use super::*;
use crate::h8_flags::{C, H, N, V, Z};

struct Empty;
impl Board for Empty {}

fn program(words: &[u16]) -> Cpu {
    let rom: Vec<_> = [2]
        .into_iter()
        .chain(words.iter().copied())
        .flat_map(u16::to_be_bytes)
        .collect();
    Cpu::new(Part::H8325, &rom)
}

fn run(cpu: &mut Cpu, cycles: u64) {
    cpu.run(&mut Empty, cycles, &|| false)
        .expect("instruction stream runs");
}

#[test]
fn arithmetic_and_extended_carry() {
    // Load 7FFF, add one to the low byte, propagate carry to the high byte.
    let mut c = program(&[0x7900, 0x7fff, 0x8801, 0x9000, 0xb000, 0x1a08]);
    run(&mut c, 6);
    assert_eq!((c.r[0], c.ccr), (0x7f00, I | H | Z | C));
    run(&mut c, 2);
    assert_eq!((c.r[0], c.ccr), (0x8000, I | H | N | V));
    run(&mut c, 4);
    assert_eq!((c.r[0], c.ccr), (0x80ff, I | N));
    // Word carry, half carry and signed overflow.
    let mut c = program(&[0x0901, 0x1910, 0x1d10]);
    c.r[0] = 1;
    c.r[1] = 0x7fff;
    run(&mut c, 2);
    assert_eq!((c.r[1], c.ccr), (0x8000, I | H | V | N));
    run(&mut c, 2);
    assert_eq!((c.r[0], c.ccr), (0x8001, I | N | V | C));
    run(&mut c, 2);
    assert_eq!((c.r[0], c.ccr), (0x8001, I));
}
#[test]
fn decimal_adjust_multiply_divide() {
    let mut c = program(&[0xf817, 0x8805, 0x0f08, 0xf903, 0x5090, 0x5190, 0x5101]);
    run(&mut c, 6);
    assert_eq!(c.r[0], 0x22);
    run(&mut c, 16);
    assert_eq!(c.r[0], 0x66);
    run(&mut c, 14);
    assert_eq!(c.r[0], 0x22);
    run(&mut c, 14);
    assert_ne!(c.ccr & Z, 0);
}
#[test]
fn boolean_shift_rotate_and_bit_operations() {
    let mut c = program(&[
        0xf840, 0x1088, 0x1288, 0xc802, 0xd801, 0xe802, 0x7718, 0x6729, 0x7329, 0x7f00, 0x7030,
        0x7e00, 0x7330,
    ]);
    run(&mut c, 4);
    assert_eq!((c.byte(8), c.ccr), (128, I | N | V));
    run(&mut c, 2);
    assert_eq!((c.byte(8), c.ccr), (1, I | C));
    run(&mut c, 10);
    assert_eq!((c.r[0], c.r[1]), (2, 4));
    run(&mut c, 16);
    assert_eq!(c.read(&mut Empty, 0xff00), 8);
    assert_eq!(c.ccr & Z, 0);
}
#[test]
fn memory_displacement_predecrement_and_postincrement() {
    let mut c = program(&[
        0x7907, 0xff80, 0x7900, 0xface, 0x6df0, 0x6e71, 1, 0x6d72, 0x6b82, 0xff04,
    ]);
    run(&mut c, 14);
    assert_eq!(&c.ram[1022..], &[0xfa, 0xce]);
    run(&mut c, 12);
    assert_eq!((c.r[1], c.r[2], c.r[7]), (0xce00, 0xface, 0xff80));
    run(&mut c, 6);
    assert_eq!(c.word(&mut Empty, 0xff04), 0xface);
}
#[test]
fn block_copy_and_subroutine_branch() {
    let mut c = program(&[
        0x5504, 0x4708, 0x0000, 0x7b5c, 0x598f, 0x5470, 0x0000, 0x0180,
    ]);
    c.r[7] = 0xff80;
    c.r[4] = 2;
    c.r[5] = 2;
    c.r[6] = 0xff00;
    c.ccr |= Z;
    run(&mut c, 6 + 12 + 8 + 4);
    assert_eq!(c.pc, 14);
    assert_eq!(c.r[7], 0xff80);
    assert_eq!(c.word(&mut Empty, 0xff00), 0x5504);
    assert_eq!(&c.r[4..7], &[0, 4, 0xff02]);
}
#[test]
fn interrupt_wakes_sleep_and_rte_restores_stack() {
    // The IRQ is enabled before ANDC. The following SLEEP executes before entry.
    let mut c = program(&[0x067f, 0x0180, 0x0000, 12, 0, 0x5670]);
    c.r[7] = 0xff80;
    c.write(&mut Empty, 0xffc6, 1);
    c.write(&mut Empty, 0xffc7, 1);
    c.set_irq(0, true);
    c.set_irq(0, false);
    run(&mut c, 4);
    assert!(c.sleep);
    run(&mut c, 12);
    assert_eq!((c.pc, c.r[7], c.ccr), (12, 0xff7c, I));
    run(&mut c, 10);
    assert_eq!((c.pc, c.r[7], c.ccr), (6, 0xff80, 0));
}
#[test]
fn the_325_can_latch_the_release_of_an_encoder_line() {
    // SP, rising-edge IRQ1, enable IRQ1, clear I and sleep. The handler
    // writes to internal RAM so its effect is visible on the public bus.
    let words: [u16; 20] = [
        12, 0, 0, 0, 0, 32, 0x7907, 0xff80, 0xf822, 0x38c6, 0xf802, 0x38c7, 0x067f, 0x0180, 0x40fe,
        0, 0xf8ab, 0x6a88, 0xff00, 0x40fe,
    ];
    let rom: Vec<_> = words.into_iter().flat_map(u16::to_be_bytes).collect();
    let mut core = Core::new(Part::H83256, &rom, 10_000_000, Empty);
    core.run_until(100).expect("the program sleeps");
    core.set_irq(1, true);
    core.run_until(200)
        .expect("asserting the pin leaves it asleep");
    assert!(!core.ram().contains(&0xab));
    core.set_irq(1, false);
    core.run_until(300).expect("the interrupt handler runs");
    assert!(core.ram().contains(&0xab));
}

#[test]
fn counters_wrap_and_signal_on_each_family() {
    for (part, frt, t8) in [(Part::H8325, 9, 12), (Part::H83214, 20, 23)] {
        let mut c = Cpu::new(part, &[0, 0]);
        c.store(&mut Empty, 0xff94, 3);
        c.write(&mut Empty, 0xff91, 1);
        c.write(&mut Empty, 0xff90, 0x20);
        c.write(&mut Empty, 0xffca, 1);
        c.write(&mut Empty, 0xffc8, 0x49);
        c.sleep = true;
        run(&mut c, 8);
        c.sync();
        assert_eq!(c.pending, 1 << frt);
        c.pending = 0;
        run(&mut c, 8);
        c.sync();
        assert_eq!(c.pending, (1 << frt) | (1 << t8));
        assert_eq!(c.word(&mut Empty, 0xff92), 0);
        c.write(&mut Empty, 0xffc9, 0);
        assert_eq!(c.io[0x49] & 0x40, 0);
    }
}
#[test]
fn stopped_counter_keeps_its_value_until_the_clock_starts() {
    let mut c = Cpu::new(Part::H83214, &[0, 0]);
    c.sleep = true;
    c.write(&mut Empty, 0xffd0, 0);
    c.write(&mut Empty, 0xffd4, 42);
    run(&mut c, 512);
    assert_eq!(c.read(&mut Empty, 0xffd4), 42);
    c.write(&mut Empty, 0xffd0, 1);
    run(&mut c, 16);
    assert_eq!(c.read(&mut Empty, 0xffd4), 44);
    c.write(&mut Empty, 0xffd0, 0);
    run(&mut c, 512);
    assert_eq!(c.read(&mut Empty, 0xffd4), 44);
}
#[test]
fn watchdog_keyed_writes_and_interval_interrupt() {
    let mut c = Cpu::new(Part::H83214, &[0, 0]);
    c.store(&mut Empty, 0xffaa, 0xa520);
    c.store(&mut Empty, 0xffaa, 0x5aff);
    c.write(&mut Empty, 0xffab, 0);
    c.sleep = true;
    run(&mut c, 2);
    assert_eq!(c.read(&mut Empty, 0xffab), 0);
    assert_eq!(c.pending, 1 << 44);
}
#[test]
fn ports_combine_pin_inputs_latches_and_unbonded_bits() {
    #[derive(Default)]
    struct Pins(u8, u8, u8);
    impl Board for Pins {
        fn read_port(&mut self, _: u64, _: u8) -> u8 {
            0x15
        }
        fn write_port(&mut self, _: u64, p: u8, v: u8, m: u8) {
            *self = Self(p, v, m);
        }
    }
    let mut b = Pins::default();
    let mut c = program(&[]);
    c.write(&mut b, 0xffba, 0x2a);
    c.write(&mut b, 0xffb8, 0xf0);
    assert_eq!((b.0, b.1, b.2), (5, 0x2f, 0x30));
    assert_eq!(c.read(&mut b, 0xffba), 0xe5);
    assert_eq!(c.read(&mut b, 0xffb8), 0xff);
}

#[test]
fn every_branch_matches_the_nzvc_condition() {
    let mut cpu = program(&[]);
    for flags in 0..16 {
        cpu.ccr = I | H | flags;
        let c = flags & C != 0;
        let v = flags & V != 0;
        let z = flags & Z != 0;
        let n = flags & N != 0;
        let conditions = [
            true,
            false,
            !c && !z,
            c || z,
            !c,
            c,
            !z,
            z,
            !v,
            v,
            !n,
            n,
            n == v,
            n != v,
            n == v && !z,
            n != v || z,
        ];
        for (i, expected) in conditions.into_iter().enumerate() {
            assert_eq!(
                cpu.condition(0x40 + i as u8),
                expected,
                "branch {i} flags {flags}"
            );
        }
    }
}

#[test]
fn byte_arithmetic_flags_including_chained_zero_and_borrow() {
    let mut cpu = program(&[]);
    for x in 0..=255u16 {
        for y in 0..=255u16 {
            for sub in [false, true] {
                for initial in [0, C, Z, C | Z] {
                    cpu.ccr = I | initial;
                    let carry = u16::from(initial & C);
                    let rhs = y + carry;
                    let result = if sub { x.wrapping_sub(rhs) } else { x + rhs } & 255;
                    let half = if sub {
                        x & 15 < (y & 15) + carry
                    } else {
                        (x & 15) + (y & 15) + carry > 15
                    };
                    let signed = |v: u16| i16::from(v as i8);
                    let delta = signed(y) + carry as i16;
                    let total = signed(x) + if sub { -delta } else { delta };
                    let mut flags = I;
                    if result & 128 != 0 {
                        flags |= N;
                    }
                    if result == 0 {
                        flags |= initial & Z;
                    }
                    if half {
                        flags |= H;
                    }
                    if !(-128..=127).contains(&total) {
                        flags |= V;
                    }
                    if if sub { x < rhs } else { x + rhs > 255 } {
                        flags |= C;
                    }
                    assert_eq!(cpu.arithmetic(x, y, false, sub, true), result);
                    assert_eq!(cpu.ccr, flags, "x={x} y={y} sub={sub} initial={initial}");
                }
            }
        }
    }
}

#[test]
fn rom_and_internal_ram_use_big_endian_aligned_words() {
    let mut c = program(&[0x1234, 0xabcd]);
    assert_eq!(c.read(&mut Empty, 2), 0x12);
    assert_eq!(c.read(&mut Empty, 3), 0x34);
    assert_eq!(c.word(&mut Empty, 5), 0xabcd);
    for a in [0xfb80, 0xff7e] {
        c.store(&mut Empty, a | 1, 0x7654);
        assert_eq!(c.read(&mut Empty, a), 0x76);
        assert_eq!(c.read(&mut Empty, a + 1), 0x54);
        assert_eq!(c.word(&mut Empty, a), 0x7654);
        c.io[0x44] &= !1;
        c.store(&mut Empty, a, 0);
        assert_eq!(c.word(&mut Empty, a), 0xffff);
        c.io[0x44] |= 1;
        assert_eq!(c.word(&mut Empty, a | 1), 0x7654);
    }
}
