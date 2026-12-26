mod conformance;

use super::*;

/// What the tests read and set, and no machine does.
impl Cpu {
    /// Latch a non-maskable edge (the Star Diamond power switch).
    fn nmi(&mut self) {
        self.devices.nmi = true;
    }
}

#[derive(Default)]
struct Pins {
    tx: Vec<(u8, u8)>,
    driven: Vec<(u8, u8, u8)>,
}

impl Board for Pins {
    fn pins(&self, _: u64, port: u8) -> u8 {
        if port == 1 { 15 } else { 255 }
    }

    fn drive(&mut self, _: u64, p: u8, data: u8, mask: u8) {
        self.driven.push((p, data, mask));
    }

    fn serial(&mut self, _: u64, channel: u8, v: u8) {
        self.tx.push((channel, v));
    }
}

fn program(words: &[u16]) -> Cpu {
    let bytes = [0, 4]
        .iter()
        .chain(words)
        .flat_map(|w| w.to_be_bytes())
        .collect::<Vec<_>>();
    Cpu::new(&bytes)
}

fn execute(c: &mut Cpu, n: usize) {
    let mut pins = Pins::default();
    for _ in 0..n {
        c.elapsed += c.step(&mut pins).expect("instruction");
    }
}

#[test]
fn words_and_bytes_alias_er_and_preserve_unwritten_bits() {
    let mut c = program(&[
        0x7a00, 0xdead, 0xbeef, 0xf012, 0xf834, 0x7908, 0x8000, 0x7a10, 0x7fff, 0xedcc,
    ]);
    execute(&mut c, 3);
    assert_eq!(c.er[0], 0xdead1234);
    execute(&mut c, 1);
    assert_eq!(c.er[0], 0x80001234);
    execute(&mut c, 1);
    assert_eq!((c.er[0], c.ccr), (0, I | Z | C | H));
}

#[test]
fn inc_carry_shift_and_signed_division() {
    let mut c = program(&[0x0b70, 0x11f0, 0x01d0, 0x5310, 0x01d0, 0x5320]);
    c.er[0] = 0x7fff_ffff;
    c.er[1] = 3;
    c.ccr = C | H;
    execute(&mut c, 1);
    assert_eq!((c.er[0], c.ccr), (0x80000000, N | V | C | H));
    execute(&mut c, 1);
    assert_eq!((c.er[0], c.ccr), (0xe0000000, N | H));
    c.er[0] = (-17i32) as u32;
    execute(&mut c, 1);
    assert_eq!(c.er[0], 0xfffe_fffb);
    assert_eq!(c.ccr, N | H);
    execute(&mut c, 1);
    assert_eq!((c.er[0], c.ccr), (0xfffe_fffb, Z | H));
}

#[test]
fn signed_displacements_wrap_on_the_bus_and_keep_big_endian_order() {
    let mut c = program(&[
        0x0100, 0x6f90, 0xfffc, 0x7810, 0x6b22, 0xffff, 0xfffe, 0x6c1b,
    ]);
    c.er[0] = 0x76543210;
    c.er[1] = 0xab40_0004;
    c.external[4] = 0x80;
    execute(&mut c, 3);
    assert_eq!(&c.external[..4], &[0x76, 0x54, 0x32, 0x10]);
    assert_eq!(&c.er[1..4], &[0xab400005, 0x3210, 0x80]);
    assert_eq!(c.ccr, I | N);
}

#[test]
fn nested_stack_operations_and_absolute_call() {
    let mut c = program(&[0x5e00, 10, 0x0180, 0x0130, 0x6df0, 0x0130, 0x6d73, 0x5470]);
    c.er[..4].copy_from_slice(&[1, 2, 3, 4]);
    c.er[7] = 0xfffc00;
    execute(&mut c, 2);
    assert_eq!(c.er[7], 0xfffbec);
    assert_eq!(&c.internal[8172..8176], &4u32.to_be_bytes());
    c.er[..4].fill(0);
    execute(&mut c, 3);
    assert!(c.sleeping);
    assert_eq!(c.er, [1, 2, 3, 4, 0, 0, 0, 0xfffc00]);
}

#[test]
fn gpio_and_serial_have_separate_data_direction_and_status() {
    let mut pins = Pins::default();
    let mut c = program(&[0x0180]);
    c.write(&mut pins, 0xfffeb1, Byte, 0xf0);
    c.write(&mut pins, 0xffff61, Byte, 0x50);
    assert_eq!(pins.driven.last(), Some(&(1, 0x5f, 0xf0)));
    assert_eq!(c.read(&mut pins, 0xffff51, Byte), 0x5f);
    for (a, x) in [
        (0xffff79, 0),
        (0xffff7a, 0x20),
        (0xffff7b, 42),
        (0xffff7c, 4),
    ] {
        c.write(&mut pins, a, Byte, x);
    }
    assert_eq!(pins.tx, [(0, 42)]);
    c.run(&mut pins, 319, &|| false).expect("run");
    assert_eq!(c.read(&mut pins, 0xffff7c, Byte), 0);
    c.run(&mut pins, 1, &|| false).expect("run");
    assert_eq!(c.read(&mut pins, 0xffff7c, Byte), 0x84);
}

#[test]
fn idle_load_stops_at_timer_interrupt_and_rte_restores_status() {
    // Poll an internal byte until timer 4 sets its top bit. Compare a run
    // of each length against an independent instruction boundary at each call.
    let mut rom = vec![0u16; 128];
    rom[1] = 4;
    rom[2..6].copy_from_slice(&[0x6a08, 0xdc00, 0x4afa, 0x0180]);
    rom[56 * 2 + 1] = 240;
    rom[120..124].copy_from_slice(&[0x6a18, 0xdc00, 0x7070, 0x5670]);
    let mut start = Cpu::new(
        &rom.into_iter()
            .flat_map(u16::to_be_bytes)
            .collect::<Vec<_>>(),
    );
    let mut b = Pins::default();
    start.er[7] = 0xfffc00;
    start.exr = 0x78;
    for (a, x) in [
        (0xffff39, 0x21),
        (0xfffe94, 1),
        (0xfffe98, 0),
        (0xfffe99, 120),
        (0xffffc0, 16),
    ] {
        start.write(&mut b, a, Byte, x);
    }
    let (mut c, mut reference) = (start.clone(), start.clone());
    for clocks in 1..=200 {
        c = start.clone();
        c.run(&mut b, clocks, &|| false).expect("run");
        while reference.now() < clocks {
            reference.run(&mut b, 1, &|| false).expect("run");
        }
        assert_eq!(
            (c.er, c.pc, c.exr, c.ccr, c.now()),
            (
                reference.er,
                reference.pc,
                reference.exr,
                reference.ccr,
                reference.now()
            ),
            "{clocks} clocks"
        );
        assert_eq!(c.internal, reference.internal, "{clocks} clocks");
    }
    assert!(c.sleeping);
    assert_eq!(
        (c.er[0], c.er[7], c.pc, c.exr, c.ccr),
        (128, 0xfffc00, 12, 0x78, I | N)
    );
}

#[test]
fn reserved_encodings_and_cancellation_stop_cleanly() {
    for op in [0x0001, 0x7a08, 0x6b10, 0x7cf0, 0x17a0] {
        let mut c = program(&[op]);
        assert_eq!(c.run(&mut Pins::default(), 1, &|| true), Err(Halt::Stopped));
        assert_eq!(c.pc, 4);
        assert_eq!(
            c.run(&mut Pins::default(), 1, &|| false),
            Err(Halt::Crashed)
        );
    }
}

#[test]
fn nmi_wakes_sleep_even_with_i_set() {
    let mut c = program(&[0x0180, 0x40fe, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 32, 0x5670]);
    let mut pins = Pins::default();
    c.er[7] = 0xfffc00;
    c.run(&mut pins, 32, &|| false).expect("run");
    assert!(c.sleeping);
    c.nmi();
    c.run(&mut pins, 8, &|| false).expect("run");
    assert!(!c.sleeping);
    assert_eq!(c.pc, 32);
    execute(&mut c, 1);
    assert_eq!((c.pc, c.ccr, c.er[7]), (6, I, 0xfffc00));
}

#[test]
#[ignore = "needs the ROMs"]
fn novag_reset_vectors_and_controller_handshake() {
    for (name, crc, entry) in [
        ("sdiamond", 0xee9a4fee, 0x1758),
        ("ssapphire", 0x3854c8cb, 0x5232),
    ] {
        let archive = femtochess_test_support::rom_archive(name);
        let chip = femtochess_romset::from_zip(&archive, crc).expect(name);
        let mut c = Cpu::word_swapped(&chip);
        assert_eq!(c.pc, 0x1c4);
        execute(&mut c, 3);
        assert_eq!((c.er[7], c.exr, c.ccr), (0xfffc00, 0x7f, I));
        execute(&mut c, 1);
        assert_eq!(c.pc, entry);
        let mut pins = Pins::default();
        if name == "ssapphire" {
            // The auxiliary controller is absent. With its pins high the
            // program keeps polling P3 through a short delay subroutine.
            c.run(&mut pins, 100_000, &|| false).expect("run");
            assert!((0x1d4..=0x238).contains(&c.pc));
            assert!(pins.driven.iter().filter(|(p, _, _)| *p == 2).count() > 60);
            assert!(pins.tx.is_empty());
        } else {
            c.run(&mut pins, 26_000_000, &|| false).expect("run");
            assert!(pins.tx.starts_with(&b"New Game \r\n".map(|x| (0, x))));
        }
    }
}

#[test]
fn sci_receive_preserves_unread_data_and_reports_overrun() {
    let mut c = program(&[]);
    let mut b = Pins::default();
    c.receive(1, 0x99);
    assert_eq!(c.read(&mut b, 0xffff84, Byte), 0x84);
    c.write(&mut b, 0xffff82, Byte, 0x50);
    c.receive(1, 0x41);
    assert_eq!(c.devices.interrupt(0, 0), Some(85));
    c.receive(1, 0x42);
    assert_eq!(c.devices.interrupt(0, 0), Some(84));
    assert_eq!(c.read(&mut b, 0xffff84, Byte), 0xe4);
    assert_eq!(c.read(&mut b, 0xffff85, Byte), 0x41);
    c.write(&mut b, 0xffff84, Byte, 0x84);
    c.receive(1, 0x43);
    assert_eq!(c.read(&mut b, 0xffff85, Byte), 0x43);
}

#[test]
fn eepmov_word_count_copies_bytes_and_preserves_flags() {
    let mut c = program(&[0x7bd4, 0x598f]);
    c.er[4] = 0x10003;
    c.er[5] = 0x400000;
    c.er[6] = 0xffdc00;
    c.external[..3].copy_from_slice(&[0x80, 1, 2]);
    execute(&mut c, 1);
    assert_eq!(&c.internal[..3], &[0x80, 1, 2]);
    assert_eq!(&c.er[4..7], &[0x10000, 0x400003, 0xffdc03]);
    assert_eq!(c.ccr, I);
}

#[test]
fn byte_count_and_peripheral_transfers_preserve_other_register_views() {
    let mut c = program(&[0x6ac8, 0xdc00, 0x6a49, 0xdc00, 0x7b5c, 0x598f]);
    c.er[0] = 0x81;
    c.er[4] = 0x1234_0101;
    c.er[5] = 0xffdc00;
    c.er[6] = 0x400000;
    execute(&mut c, 3);
    assert_eq!(
        (c.er[1], c.er[4], c.external[0], c.external[1]),
        (0x81, 0x12340100, 0x81, 0)
    );
}

#[test]
fn trap_stacks_the_return_pc_and_original_mask_before_rte() {
    let mut c = program(&[0x5720, 0x40fe]);
    let mut words = c.rom.to_vec();
    words.resize(23, 0);
    words[21] = 44;
    words[22] = 0x5670;
    c.rom = words.into();
    c.er[7] = 0xfffc00;
    c.ccr = C;
    execute(&mut c, 1);
    assert_eq!((c.pc, c.ccr), (44, I | C));
    execute(&mut c, 1);
    assert_eq!((c.pc, c.ccr, c.er[7]), (6, C, 0xfffc00));
}

/// Optional coverage check against a local MAME source tree. Expand the
/// variable fields in every applicable opcode mask, with zero displacements
/// and immediate extension words. This checks decoding, not ALU semantics.
#[test]
#[ignore = "set H8_LST to MAME's src/devices/cpu/h8/h8.lst"]
fn measure_mame_h8s_encodings_decode() {
    let source = std::env::var_os("H8_LST").expect("path to h8.lst");
    let mut c = Cpu::new(&[0; 16]);
    let mut pins = Pins::default();
    let mut checked = 0;
    for line in std::fs::read_to_string(source).expect("h8.lst").lines() {
        let fields: Vec<_> = line.split_whitespace().collect();
        if fields.len() < 6 || !matches!(fields.get(6).copied(), None | Some("h" | "s20")) {
            continue;
        }
        let Ok(opcode) = u64::from_str_radix(fields[0], 16) else {
            continue;
        };
        let mask = u64::from_str_radix(fields[1], 16).expect("opcode mask");
        let gap = fields[2].parse::<usize>().expect("address words");
        let len = fields[0].len() / 4;
        let free = (!mask) & ((1 << (len * 16)) - 1);
        let mut bits = free;
        loop {
            let code = Arc::get_mut(&mut c.rom).expect("single owner");
            code.fill(0);
            for i in 0..len {
                let pos = if i == 0 { 0 } else { i + gap };
                code[pos] = ((opcode | bits) >> (16 * (len - 1 - i))) as u16;
            }
            c.pc = 0;
            c.er = [0; 8];
            c.er[7] = 0xfffc00;
            c.ccr = 0;
            c.step(&mut pins)
                .unwrap_or_else(|_| panic!("rejected {:04x?} for {line}", c.rom));
            checked += 1;
            if bits == 0 {
                break;
            }
            bits = (bits - 1) & free;
        }
    }
    assert!(checked > 100_000, "incomplete H8 instruction table");
    eprintln!("{checked} H8S/2000 encodings decoded");
}

#[test]
fn byte_arithmetic_matches_wide_signed_and_unsigned_results() {
    let mut c = program(&[]);
    for op in [0x08, 0x0e, 0x18, 0x1e] {
        let sub = op & 16 != 0;
        let extend = op & 2 != 0;
        let sign = if sub { -1 } else { 1 };
        for x in 0..=255i32 {
            for y in 0..=255i32 {
                for carry in 0..=i32::from(extend) {
                    c.ccr = I | Z | carry as u8;
                    c.er[0] = x as u32;
                    c.arithmetic(Byte, 8, y as u32, sub, extend, true);
                    let wide = x + sign * (y + carry);
                    let signed = i32::from(x as i8) + sign * (i32::from(y as i8) + carry);
                    let half = (x & 15) + sign * ((y & 15) + carry);
                    let low = wide as u8;
                    let flags = I
                        | if (0..16).contains(&half) { 0 } else { H }
                        | if low & 128 != 0 { N } else { 0 }
                        | if low == 0 { Z } else { 0 }
                        | if i8::try_from(signed).is_err() { V } else { 0 }
                        | if u8::try_from(wide).is_err() { C } else { 0 };
                    assert_eq!(
                        (c.er[0], c.ccr),
                        (u32::from(low), flags),
                        "{op:x} {x} {y} {carry}"
                    );
                }
            }
        }
    }
    c.er[0] = 0;
    c.ccr = 0;
    c.arithmetic(Byte, 8, 0, false, true, true);
    assert_eq!(c.ccr & Z, 0, "ADDX keeps a previously cleared Z");
}

#[test]
fn star_sapphire_clocks_sci0_externally() {
    let mut c = program(&[]);
    let mut b = Pins::default();
    c.write(&mut b, 0xffff78, Byte, 0x83);
    c.write(&mut b, 0xffff79, Byte, 13);
    c.write(&mut b, 0xffff7a, Byte, 0x72);
    c.write(&mut b, 0xffff7b, Byte, 0x5a);
    c.write(&mut b, 0xffff7c, Byte, 4);
    assert_eq!(b.tx, [(0, 0x5a)]);
    c.elapsed += 1_000_000;
    assert_eq!(c.read(&mut b, 0xffff7c, Byte) & 0x84, 0);
    c.receive(0, 0x24);
    assert_eq!(c.read(&mut b, 0xffff7c, Byte), 0xc4);
    assert_eq!(c.devices.interrupt(0, 0), Some(81));
    c.write(&mut b, 0xffff7c, Byte, 4);
    assert_eq!(c.read(&mut b, 0xffff7c, Byte) & 0x84, 0);
    c.write(&mut b, 0xffff7a, Byte, 0);
    assert_eq!(c.read(&mut b, 0xffff7c, Byte), 0x84);
}
