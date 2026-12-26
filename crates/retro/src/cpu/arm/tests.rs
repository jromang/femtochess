mod conformance;

use super::*;
#[derive(Clone)]
struct Pins;
impl Port for Pins {
    fn read(&mut self, _: u32) -> u32 {
        0
    }
    fn write(&mut self, _: u32, _: u32, _: u32) {}
}
fn cpu() -> Core<Pins> {
    let mut cpu = Core::new(Board::Saitek, Arc::from([]), Pins);
    cpu.overlay = false;
    cpu
}

#[cfg(feature = "arm-jit")]
#[test]
fn serial_scan_matches_bus_order_flags_and_slice_boundaries() {
    #[derive(Clone, Debug, Default, PartialEq, Eq)]
    struct Serial(Vec<(u32, u32)>);
    impl Port for Serial {
        fn read(&mut self, a: u32) -> u32 {
            self.0.push((a, 0));
            0x80 | (self.0.len() as u32 & 1)
        }
        fn write(&mut self, a: u32, x: u32, mask: u32) {
            assert_eq!(mask, !0);
            self.0.push((a, x));
        }
    }
    let code: [u32; 7] = [
        0xe582_3000, // STR r3,[r2]
        0xe592_4000, // LDR r4,[r2]
        0xe314_0001, // TST r4,#1
        0xe582_5000, // STR r5,[r2]
        0x1746_7008, // STRBNE r7,[r6,-r8]
        0xe258_8001, // SUBS r8,r8,#1
        0x1aff_fff8, // BNE loop
    ];
    let mut c = Core::new(
        Board::Tasc30,
        Arc::from(bytemuck::bytes_of(&code)),
        Serial::default(),
    );
    c.overlay = false;
    c.fiq = true;
    c.regs.pc = ROM;
    c.regs.r[2..8].copy_from_slice(&[0x0100_0000, N, 0, 0, 0x104, 0x1234]);
    for (count, budget, iterations) in [
        (2, 97, 0),
        (2, 98, 1),
        (2, 188, 1),
        (2, 189, 2),
        (3, 300, 3),
        (0, 98, 1),
        (N, 98, 1),
    ] {
        c.regs.r[8] = count;
        let mut reference = c.clone();
        let mut fast = c.clone();
        let clocks = (0..iterations * 7)
            .map(|_| reference.step().expect("serial scan"))
            .sum::<u32>();
        assert_eq!(fast.scan_loop(budget), clocks);
        assert_eq!(fast.regs, reference.regs);
        assert_eq!(fast.fiq, reference.fiq);
        assert_eq!(fast.io, reference.io);
        assert_eq!(fast.ram, reference.ram);
    }
    c.regs.r[2] += 4;
    assert_eq!(c.scan_loop(1000), 0);
    c.regs.r[2] -= 4;
    Arc::make_mut(&mut c.rom)[24] ^= 1;
    assert_eq!(c.scan_loop(1000), 0);
    assert!(c.io.0.is_empty());
}

#[test]
fn tasc_ram_above_512k_is_only_present_on_the_r40() {
    for (board, upper) in [(Board::Tasc30, 0), (Board::Tasc40, 42)] {
        let mut c = Core::new(board, Arc::from([0; 8]), Pins);
        c.read(0x0100_0000, &mut 0);
        for (addr, value) in [
            (0, 1),
            (0x7fffc, 2),
            (0x80000, 42),
            (0xffffc, 42),
            (0x100000, 3),
        ] {
            c.write(addr, value, false);
        }
        assert_eq!(c.read(0, &mut 0), 1);
        assert_eq!(c.read(0x7fffc, &mut 0), 2);
        assert_eq!(c.read(0x80000, &mut 0), upper);
        assert_eq!(c.read(0xffffc, &mut 0), upper);
        assert_eq!(c.read(0x100000, &mut 0), 0);
    }
}

#[test]
fn fiq_banks_and_subs_return_to_user() {
    let mut c = cpu();
    c.regs.set_psr(C);
    c.regs.pc = 0x40;
    c.regs.r[8] = 42;
    c.regs.r[13] = 0x900;
    c.regs.status(C | 3 | F);
    assert_eq!(c.regs.r[15], C);
    c.write(0x1c, 0xe25e_f004, false); // SUBS pc,lr,#4
    c.fiq = true;
    assert_eq!(c.run(3).unwrap(), 3);
    assert_eq!(
        (c.regs.pc, c.regs.r[8], c.regs.r[13], c.regs.r[14]),
        (0x1c, 0, 0, C | 0x44)
    );
    c.regs.r[8] = 99;
    c.step().unwrap();
    assert_eq!(
        (c.regs.pc, c.regs.r[8], c.regs.r[13], c.regs.r[15]),
        (0x40, 42, 0x900, C)
    );
    c.regs.exception(0x1c, 0x0c00_0001);
    assert_eq!(c.regs.r[8], 99);
}

#[test]
fn supervisor_pop_updates_the_supervisor_stack_before_return() {
    let mut c = cpu();
    c.regs.r[13] = 0x100;
    c.regs.banks[0][5] = 0x400;
    c.write(0, 0xe8fd_8001, false); // LDMIA sp!,{r0,pc}^
    c.write(0x100, 42, false);
    c.write(0x104, C | 0x80, false);
    assert_eq!(c.step().expect("LDM"), 6);
    assert_eq!(c.regs.r[0], 42);
    assert_eq!((c.regs.pc, c.regs.r[15]), (0x80, C));
    assert_eq!(c.regs.r[13], 0x400);
    assert_eq!(c.regs.banks[3][5], 0x108);
}

#[test]
fn barrel_shift_boundaries_and_extend() {
    let mut r = Registers::default();
    r.r[0] = N | 1;
    r.r[15] = C;
    assert_eq!(r.operand(0x60), (N | 0x4000_0000, true)); // RRX
    assert_eq!(r.operand(0x20), (0, true)); // LSR #32
    assert_eq!(r.operand(0x110), (N | 1, true)); // LSL r1
    r.r[1] = 32;
    assert_eq!(r.operand(0x110), (0, true));
    assert_eq!(r.operand(0x170), (N | 1, true));
    r.r[1] = 33;
    assert_eq!(r.operand(0x110), (0, false));
    assert_eq!(r.operand(0x150), (u32::MAX, true));
}

#[test]
fn overlay_prefetch_and_rotated_load() {
    let rom = [0x03a0_0001u32, 0xe3a0_002au32]
        .into_iter()
        .flat_map(u32::to_le_bytes)
        .collect();
    let mut c = Core::new(Board::Saitek, rom, Pins);
    assert_eq!(c.step().unwrap(), 8); // MOVEQ skipped
    assert_eq!(c.regs.r[0], 0);
    c.regs.pc = 0;
    c.read(0x1800000, &mut 0);
    c.regs.pc = 4;
    assert_eq!(c.step().unwrap(), 8);
    assert_eq!(c.regs.r[0], 42);
    c.write(8, 0xe591_2001, false); // LDR r2,[r1,#1]
    c.regs.r[1] = 0x100;
    c.write(0x100, 0x1234_5678, false);
    assert_eq!(c.step().unwrap(), 3);
    assert_eq!(c.regs.r[2], 0x7812_3456);
}

#[test]
fn takeback_pages_share_only_unchanged_data() {
    let mut c = cpu();
    let mut saved = c.clone();
    saved.compact();
    c.write(0, 12, true);
    c.compact();
    assert!(!Arc::ptr_eq(&c.history.saved[0], &saved.history.saved[0]));
    assert!(Arc::ptr_eq(&c.history.saved[1], &saved.history.saved[1]));
    assert_eq!(saved.history.saved[0][0], 0);
}

#[cfg(feature = "arm-jit")]
#[test]
fn poll_requires_same_registers_and_memory() {
    let mut c = cpu();
    c.write(0, 0xe581_0000, false); // STR r0,[r1]
    c.write(4, 0xeaff_fffd, false); // B 0
    c.regs.r[0] = 42;
    c.regs.r[1] = 0x200;
    assert_eq!(c.poll(102).unwrap(), 5);
    assert_eq!(word(&c.ram, 0x200), 42);
    assert_eq!(c.poll(102).unwrap(), 100);
    c.regs.r[1] = 0x01000000;
    assert_eq!(c.poll(102).unwrap(), 2);
}

/// A loop run whole, stopped by any budget, is where the interpreter gets in the same clocks.
#[cfg(feature = "arm-jit")]
#[test]
fn poll_matches_the_interpreter_at_every_budget() {
    let mut start = cpu();
    for (at, word) in [
        0xe591_2000, // LDR r2,[r1]
        0xe152_0000, // CMP r2,r0
        0x0aff_fffc, // BEQ 0
        0xe280_0001, // ADD r0,r0,#1
        0xeaff_fffe, // B .
    ]
    .into_iter()
    .enumerate()
    {
        start.write(at as u32 * 4, word, false);
    }
    start.regs.r[1] = 0x200;
    for waits in [true, false] {
        // What the loop waits for has come, or not.
        start.regs.r[0] = u32::from(!waits);
        for budget in 1..=200 {
            let (mut fast, mut reference) = (start.clone(), start.clone());
            // The first lap sets the flags: the second is the first that repeats.
            let mut clocks = fast.poll(budget).expect("a lap");
            if clocks < budget {
                clocks += fast.poll(budget - clocks).expect("laps");
            }
            let mut spent = 0;
            while spent < clocks {
                spent += reference.step().expect("the interpreter's");
            }
            assert_eq!((spent, &fast.regs), (clocks, &reference.regs), "{budget}");
            assert_eq!(fast.ram, reference.ram);
        }
    }
}
