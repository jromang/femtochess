mod conformance;

use super::exec::immediate;
use super::*;

/// What the tests read and set, and no machine does.
impl Cpu {
    /// The HLT input: while it is active the clock stops (a step lets a cycle go by).
    fn set_halt(&mut self, halted: bool) {
        self.halt = halted;
    }

    fn pc(&self) -> u16 {
        self.pc
    }

    /// R port `port`'s latch.
    fn r_latch(&self, port: usize) -> u8 {
        self.r[port & 7]
    }
}

#[derive(Debug, Default)]
struct TestBus {
    r_pins: [u8; 4],
    d_pins: u16,
    r_writes: Vec<(u8, u8)>,
    d_writes: Vec<u16>,
}

impl Bus for TestBus {
    fn read_r(&mut self, port: u8) -> u8 {
        self.r_pins[usize::from(port & 3)]
    }

    fn write_r(&mut self, port: u8, value: u8) {
        self.r_writes.push((port, value));
    }

    fn read_d(&mut self) -> u16 {
        self.d_pins
    }

    fn write_d(&mut self, value: u16) {
        self.d_writes.push(value);
    }
}

/// The PC's successive addresses from `start`, through the shift register.
fn addresses(start: u16, count: usize) -> Vec<u16> {
    let mut pc = start;
    let mut out = Vec::new();
    for _ in 0..count {
        out.push(pc);
        pc = (pc & !0x3f) | u16::from(NEXT_LOW[usize::from(pc & 0x3f)]);
    }
    out
}

/// A CMOS chip with `code` laid out from `start` in the PC's order; the bus set up.
fn chip(start: u16, code: &[u16]) -> (Cpu, TestBus) {
    let mut words = vec![0u16; ROM_WORDS];
    for (&at, &op) in addresses(start, code.len()).iter().zip(code) {
        words[usize::from(at)] = op;
    }
    chip_with(&words, start)
}

fn chip_with(words: &[u16], start: u16) -> (Cpu, TestBus) {
    let mut bytes = Vec::new();
    for w in words {
        bytes.extend_from_slice(&w.to_le_bytes());
    }
    let mut bus = TestBus {
        r_pins: [0xf; 4],
        d_pins: 0xffff,
        ..TestBus::default()
    };
    let mut cpu = Cpu::new(Part::Cmos, rom_image(&bytes), &mut bus);
    cpu.pc = start;
    bus.r_writes.clear();
    bus.d_writes.clear();
    (cpu, bus)
}

fn run(cpu: &mut Cpu, bus: &mut TestBus, count: usize) -> u32 {
    (0..count).map(|_| cpu.step(bus)).sum()
}

// Encoders.
fn rev(i: u8) -> u16 {
    u16::from(immediate(u16::from(i)))
}
fn lai(i: u8) -> u16 {
    0x070 | rev(i)
}
fn lbi(i: u8) -> u16 {
    0x160 | rev(i)
}
fn lxi(i: u8) -> u16 {
    0x140 | rev(i)
}
fn lyi(i: u8) -> u16 {
    0x150 | rev(i)
}
fn ai(i: u8) -> u16 {
    0x080 | rev(i)
}
fn lti(i: u8) -> u16 {
    0x170 | rev(i)
}
fn br(a: u16) -> u16 {
    0x1c0 | a
}
fn cal(a: u16) -> u16 {
    0x3c0 | a
}
fn lpu(u: u16) -> u16 {
    0x340 | u
}
const NOP: u16 = 0x000;
const XMA: u16 = 0x208;
const AMC: u16 = 0x030;
const SMC: u16 = 0x230;
const DAA: u16 = 0x046;
const DAS: u16 = 0x045;
const SEC: u16 = 0x04f;
const REC: u16 = 0x04c;
const RTN: u16 = 0x3a7;
const RTNI: u16 = 0x3a4;
const SEIE: u16 = 0x0a4;
const RETF: u16 = 0x2a5;
const LAT: u16 = 0x23c;
const ROTL: u16 = 0x225;
const ROTR: u16 = 0x224;
const NEGA: u16 = 0x244;
const IY: u16 = 0x054;
const DY: u16 = 0x254;
const TD: u16 = 0x094;
const SED: u16 = 0x090;
const RED: u16 = 0x290;

#[test]
fn the_pc_counts_through_all_64_addresses_of_its_page() {
    let seen = addresses(0x7c0, 64);
    let mut sorted = seen.clone();
    sorted.sort_unstable();
    sorted.dedup();
    assert_eq!(sorted.len(), 64);
    assert!(seen.iter().all(|&a| a & !0x3f == 0x7c0));
    // MAME's disassembler starts its sequence at $3F.
    assert_eq!(addresses(0x3f, 3), [0x3f, 0x3e, 0x3d]);
    // Back to the start after 64.
    assert_eq!(addresses(0x7c0, 65)[64], 0x7c0);
}

#[test]
fn immediates_are_bit_reversed() {
    assert_eq!(immediate(0x071), 8);
    assert_eq!(immediate(0x07e), 7);
    let (mut cpu, mut bus) = chip(0, &[lai(5), lbi(0xc), lxi(3), lyi(9)]);
    run(&mut cpu, &mut bus, 4);
    assert_eq!((cpu.a, cpu.b, cpu.x, cpu.y), (5, 0xc, 3, 9));
}

#[test]
fn arithmetic_and_its_status() {
    let (mut cpu, mut bus) = chip(0, &[lai(9), ai(8), SEC, AMC, DAA, lai(3), REC, SMC, DAS]);
    cpu.set_ram(0x00, 7);
    run(&mut cpu, &mut bus, 2);
    // 9 + 8 = 17: A = 1, S set (carry out), the carry unchanged.
    assert_eq!((cpu.a, cpu.s, cpu.c), (1, true, 0));
    run(&mut cpu, &mut bus, 2);
    // 1 + 7 + 1 = 9.
    assert_eq!((cpu.a, cpu.s, cpu.c), (9, false, 0));
    cpu.step(&mut bus);
    assert_eq!((cpu.a, cpu.c), (9, 0));
    run(&mut cpu, &mut bus, 3);
    // 7 - 3 - 1 (no carry: a borrow) = 3, no borrow out: C set.
    assert_eq!((cpu.a, cpu.c, cpu.s), (3, 1, true));
    cpu.step(&mut bus);
    assert_eq!((cpu.a, cpu.c), (3, 1));
    // A borrow: 0 - 1 = 15, C clear; DAS adds 10.
    let (mut cpu, mut bus) = chip(0, &[lai(1), SEC, SMC, DAS]);
    run(&mut cpu, &mut bus, 3);
    assert_eq!((cpu.a, cpu.c, cpu.s), (15, 0, false));
    cpu.step(&mut bus);
    assert_eq!((cpu.a, cpu.c), (9, 0));
}

#[test]
fn rotations_and_negation() {
    let (mut cpu, mut bus) = chip(0, &[lai(0x9), SEC, ROTL, ROTR, ROTR, NEGA]);
    run(&mut cpu, &mut bus, 3);
    assert_eq!((cpu.a, cpu.c), (0x3, 1));
    cpu.step(&mut bus);
    assert_eq!((cpu.a, cpu.c), (0x9, 1));
    cpu.step(&mut bus);
    assert_eq!((cpu.a, cpu.c), (0xc, 1));
    cpu.step(&mut bus);
    assert_eq!(cpu.a, 0x4);
}

#[test]
fn memory_and_ports_vary_independently() {
    for (part, banked, extended) in [
        (Part::Cmos, false, false),
        (Part::Hd44820, false, true),
        (Part::Hd44840, true, false),
        (Part::Hd44868, true, true),
    ] {
        let mut bus = TestBus::default();
        let mut cpu = Cpu::new(part, rom_image(&[]), &mut bus);
        assert_eq!(cpu.pc(), if banked { 0xfff } else { 0x7ff });
        cpu.set_ram(0x80, 3);
        cpu.set_ram(0xb0, 7);
        assert_eq!(cpu.ram(0x80), if banked { 3 } else { 7 });
        cpu.write_r(&mut bus, 6, 2);
        cpu.write_r(&mut bus, 7, 0);
        assert_eq!(cpu.r_latch(6), if extended { 2 } else { 15 });
        assert_eq!(cpu.r_latch(7), if banked { 0 } else { 15 });
        assert_eq!(cpu.read_r(&mut bus, 4), if extended { 0 } else { 15 });
    }
}

#[test]
fn bank_select_is_latched_before_the_delay_slot() {
    let mut bus = TestBus::default();
    let mut cpu = Cpu::new(Part::Hd44868, rom_image(&[]), &mut bus);
    cpu.write_r(&mut bus, 7, 0);
    cpu.execute(&mut bus, lpu(3));
    cpu.write_r(&mut bus, 7, 1);
    cpu.step(&mut bus);
    cpu.step(&mut bus);
    assert_eq!(cpu.pc() >> 6, 0x23);
}

#[test]
fn ram_mirrors_and_the_memory_registers() {
    let (mut cpu, mut bus) = chip(
        0,
        &[
            lxi(0xb),
            lyi(5),
            lai(6),
            XMA,
            lxi(0xf),
            lyi(2),
            lai(4),
            0x0f3,
            IY,
            lai(7),
            0x111,
        ],
    );
    run(&mut cpu, &mut bus, 4);
    // $B5 is $85.
    assert_eq!(cpu.ram(0x85), 6);
    assert_eq!(cpu.ram(0xa5), 6);
    assert_eq!(cpu.a, 0);
    run(&mut cpu, &mut bus, 4);
    // XAMR 3: MR3 is $F3, that is $C3.
    assert_eq!(cpu.ram(0xc3), 4);
    assert_eq!(cpu.a, 0);
    // IY from 2 to 3; LMAIY X: writes at $F3 (that is $C3), Y + 1, X ⇄ SPX.
    run(&mut cpu, &mut bus, 3);
    assert_eq!(cpu.ram(0xc3), 7);
    assert_eq!((cpu.x, cpu.spx, cpu.y), (0, 0xf, 4));
}

#[test]
fn y_counts_with_its_status() {
    let (mut cpu, mut bus) = chip(0, &[lyi(0xf), IY, DY]);
    run(&mut cpu, &mut bus, 2);
    assert_eq!((cpu.y, cpu.s), (0, false));
    cpu.step(&mut bus);
    assert_eq!((cpu.y, cpu.s), (0xf, false));
}

#[test]
fn branches_stay_in_their_page() {
    // At $105: BR $2A goes to $12A, then a BR not taken sets S.
    let mut words = vec![0u16; ROM_WORDS];
    words[0x105] = br(0x2a);
    let (mut cpu, mut bus) = chip_with(&words, 0x105);
    cpu.step(&mut bus);
    assert_eq!(cpu.pc, 0x12a);
    cpu.s = false;
    cpu.pc = 0x105;
    cpu.step(&mut bus);
    assert!(cpu.s);
    assert_eq!(cpu.pc, 0x100 | u16::from(NEXT_LOW[5]));
}

#[test]
fn long_jumps_and_calls_through_lpu() {
    // LPU $1A, BR $05: to $685; there CAL $10 (page 0, with LPU $0C: $310); RTN back.
    let mut words = vec![0u16; ROM_WORDS];
    let at = addresses(0x040, 2);
    words[usize::from(at[0])] = lpu(0x1a);
    words[usize::from(at[1])] = br(0x05);
    let there = addresses(0x685, 2);
    words[usize::from(there[0])] = lpu(0x0c);
    words[usize::from(there[1])] = cal(0x10);
    words[0x310] = RTN;
    let (mut cpu, mut bus) = chip_with(&words, 0x040);
    run(&mut cpu, &mut bus, 2);
    assert_eq!(cpu.pc, 0x045, "the upper bits not yet");
    cpu.step(&mut bus);
    // The step applied them, then ran the instruction at $685 (LPU).
    assert_eq!(cpu.pc, there[1]);
    cpu.step(&mut bus);
    assert_eq!(
        cpu.stack[0],
        0x680 | u16::from(NEXT_LOW[usize::from(there[1] & 0x3f)])
    );
    // RTN at $310, run after the upper bits apply.
    let back = cpu.stack[0];
    cpu.step(&mut bus);
    assert_eq!(cpu.pc, back);
}

#[test]
fn the_stack_has_four_levels() {
    let (mut cpu, mut bus) = chip(0x000, &[NOP]);
    for pc in [0x100, 0x200, 0x300, 0x400, 0x500] {
        cpu.pc = pc;
        cpu.push();
    }
    assert_eq!(cpu.stack, [0x500, 0x400, 0x300, 0x200]);
    cpu.pop();
    cpu.pop();
    cpu.pop();
    cpu.pop();
    assert_eq!(cpu.pc, 0x200);
    // The last level is repeated as the stack empties.
    cpu.pop();
    assert_eq!(cpu.pc, 0x200);
    let _ = &mut bus;
}

#[test]
fn the_timer_interrupts_after_its_overflow() {
    // TF cleared, I/E set, the timer loaded with 14: 2 counts of 64 cycles to the overflow.
    let mut words = vec![0u16; ROM_WORDS];
    let main = addresses(0x400, 4);
    words[usize::from(main[0])] = lti(14);
    words[usize::from(main[1])] = RETF;
    words[usize::from(main[2])] = SEIE;
    words[usize::from(main[3])] = br(main[3] & 0x3f); // loop
    // The timer's vector at $3F: LAT, RTNI.
    let vector = addresses(0x3f, 2);
    words[usize::from(vector[0])] = LAT;
    words[usize::from(vector[1])] = RTNI;
    let (mut cpu, mut bus) = chip_with(&words, 0x400);
    let mut cycles = 0;
    // LTI clears the prescaler: the overflow 128 cycles after it.
    cycles += cpu.step(&mut bus);
    let loaded = cycles;
    while cpu.pc & !0x3f != 0 {
        cycles += cpu.step(&mut bus);
    }
    // The step that took the interrupt (one cycle more) ran LAT.
    assert_eq!(cycles - loaded, 128 + 2);
    assert_eq!(cpu.a, 0);
    assert!(cpu.tf);
    assert!(!cpu.ie);
    cpu.step(&mut bus);
    assert!(cpu.ie);
    assert_eq!(cpu.pc, main[3]);
    // TF set: no second interrupt.
    cycles = 0;
    while cycles < 64 * 16 * 2 {
        cycles += cpu.step(&mut bus);
        assert_eq!(cpu.pc & !0x3f, 0x400);
    }
}

#[test]
fn interrupts_wait_after_cal_and_lpu() {
    let mut words = vec![0u16; ROM_WORDS];
    let main = addresses(0x400, 2);
    words[usize::from(main[0])] = lpu(0x15);
    words[usize::from(main[1])] = br(0x00);
    let (mut cpu, mut bus) = chip_with(&words, 0x400);
    cpu.ie = true;
    cpu.irt = true;
    cpu.block_int = true;
    cpu.step(&mut bus);
    // Held off once, then the LPU holds it off again; after the BR, taken.
    assert_eq!(cpu.pc, main[1]);
    cpu.step(&mut bus);
    assert_eq!(cpu.pc, 0x400);
    assert_eq!(cpu.step(&mut bus), 2);
    // The PC pushed is the BR's target with LPU's upper bits.
    assert_eq!(cpu.stack[0], 0x540);
}

#[test]
fn external_interrupts_on_rising_edges() {
    let mut words = vec![0u16; ROM_WORDS];
    words[0x400] = NOP;
    let (mut cpu, mut bus) = chip_with(&words, 0x400);
    cpu.ie = true;
    // Masked: no request.
    cpu.set_irq(0, true);
    assert!(!cpu.iri);
    cpu.set_irq(0, false);
    cpu.if_mask[0] = false;
    cpu.set_irq(0, true);
    assert!(cpu.iri && cpu.if_mask[0]);
    assert_eq!(cpu.step(&mut bus), 2);
    assert_eq!(cpu.stack[0], 0x400);
    assert_eq!(cpu.pc, 0x7f & !0x3f | u16::from(NEXT_LOW[0x3f]));
}

#[test]
fn the_pattern_instruction_reads_the_upper_rom() {
    // P 1 with A = 2, B = 3, C = 1: word $2|$30|$100|$200 = $332 (page 0 ORed in).
    let mut words = vec![0u16; ROM_WORDS];
    let main = addresses(0, 4);
    words[usize::from(main[0])] = lai(2);
    words[usize::from(main[1])] = lbi(3);
    words[usize::from(main[2])] = SEC;
    words[usize::from(main[3])] = 0x369;
    // To A and B (bit 8) and to R2, R3 (bit 9).
    words[0x332] = 0x300 | 0x5c;
    let (mut cpu, mut bus) = chip_with(&words, 0);
    assert_eq!(run(&mut cpu, &mut bus, 3), 3);
    assert_eq!(cpu.step(&mut bus), 2);
    // A = the low bits reversed (C = 1100 → 0011), B = 5.
    assert_eq!((cpu.a, cpu.b), (3, 5));
    // R20–R23, R30–R33 = the data's bits 7 to 0.
    assert_eq!(bus.r_writes, [(2, 0xa), (3, 0x3)]);
}

#[test]
fn table_branch() {
    let mut words = vec![0u16; ROM_WORDS];
    let main = addresses(0x040, 3);
    words[usize::from(main[0])] = lai(0xa);
    words[usize::from(main[1])] = lbi(0x1);
    words[usize::from(main[2])] = 0x361; // TBR 1
    let (mut cpu, mut bus) = chip_with(&words, 0x040);
    run(&mut cpu, &mut bus, 3);
    // $A | $10 | $200 | $040.
    assert_eq!(cpu.pc, 0x25a);
}

#[test]
fn ports_read_their_pins_and_latches() {
    let mut words = vec![0u16; ROM_WORDS];
    let main = addresses(0, 8);
    words[usize::from(main[0])] = lai(0x6);
    words[usize::from(main[1])] = 0x2c2; // LRA 2
    words[usize::from(main[2])] = 0x0c2; // LAR 2
    words[usize::from(main[3])] = lyi(5);
    words[usize::from(main[4])] = RED;
    words[usize::from(main[5])] = TD;
    words[usize::from(main[6])] = SED;
    words[usize::from(main[7])] = TD;
    let (mut cpu, mut bus) = chip_with(&words, 0);
    bus.r_pins[2] = 0xc;
    run(&mut cpu, &mut bus, 3);
    // CMOS: the pins ANDed with the latch.
    assert_eq!(cpu.a, 0x4);
    assert_eq!(bus.r_writes, [(2, 6)]);
    run(&mut cpu, &mut bus, 3);
    assert!(!cpu.s);
    run(&mut cpu, &mut bus, 2);
    assert!(cpu.s);
    assert_eq!(bus.d_writes, [0xffdf, 0xffff]);
}

#[test]
fn reset_sets_the_outputs_and_masks() {
    let mut bus = TestBus::default();
    let cpu = Cpu::new(Part::Cmos, rom_image(&[]), &mut bus);
    assert_eq!(cpu.pc, 0x7ff);
    assert_eq!(bus.d_writes, [0xffff]);
    assert_eq!(bus.r_writes.len(), 6);
    assert!(cpu.tf && cpu.if_mask == [true, true] && !cpu.ie);
    let mut bus = TestBus::default();
    let cpu = Cpu::new(Part::Pmos, rom_image(&[]), &mut bus);
    assert_eq!(bus.d_writes, [0]);
    assert_eq!(cpu.r_latch(0), 0);
}

#[test]
fn halted_the_clock_stops() {
    let (mut cpu, mut bus) = chip(0, &[lai(1)]);
    cpu.set_halt(true);
    assert_eq!(cpu.step(&mut bus), 1);
    assert_eq!(cpu.a, 0);
    cpu.set_halt(false);
    cpu.step(&mut bus);
    assert_eq!(cpu.a, 1);
}
