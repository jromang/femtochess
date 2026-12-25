mod conformance;

use super::*;

/// What the tests read and set, and no machine does.
impl Cpu {
    /// The program counter, a word address.
    fn pc(&self) -> u16 {
        self.pc as u16
    }

    fn set_pc(&mut self, pc: u16) {
        self.pc = u32::from(pc) & PC_MASK;
    }

    /// Register `n` (0 to 31).
    fn register(&self, n: usize) -> u8 {
        self.mem[n & 31]
    }

    fn set_register(&mut self, n: usize, value: u8) {
        self.mem[n & 31] = value;
    }

    /// The SRAM byte at `address` (`$100`–`$4FF`), or a register's or an I/O register's
    /// storage below, without a read's side effects; 0 past the SRAM.
    fn peek(&self, address: u16) -> u8 {
        match address {
            SPL => self.sp as u8,
            SPH => (self.sp >> 8) as u8,
            SREG => self.sreg,
            _ => self.mem.get(usize::from(address)).copied().unwrap_or(0),
        }
    }

    /// Writes the SRAM byte at `address` (`$100`–`$4FF`), without a write's side effects.
    fn poke(&mut self, address: u16, value: u8) {
        if let Some(byte) = self.mem.get_mut(usize::from(address))
            && address >= 0x100
        {
            *byte = value;
        }
    }

    /// The CPU sleeps, waiting for an interrupt.
    fn sleeping(&self) -> bool {
        self.attention & SLEEPING != 0
    }
}

/// A machine around the chip: pins that read what the test sets, and the outputs written.
#[derive(Debug, Default)]
struct TestBus {
    pins: [u8; 3],
    outputs: Vec<(Port, u8)>,
}

fn slot(port: Port) -> usize {
    match port {
        Port::B => 0,
        Port::C => 1,
        Port::D => 2,
    }
}

impl Bus for TestBus {
    fn pins(&mut self, port: Port) -> u8 {
        self.pins[slot(port)]
    }

    fn output(&mut self, port: Port, value: u8) {
        self.outputs.push((port, value));
    }
}

/// A chip with `code` at word 0; the stack at the top of SRAM.
fn cpu_with(code: &[u16]) -> Cpu {
    let mut bytes = Vec::new();
    for w in code {
        bytes.extend_from_slice(&w.to_le_bytes());
    }
    let mut cpu = Cpu::new(flash_image(&bytes));
    cpu.sp = 0x4ff;
    cpu
}

#[test]
fn arithmetic_table_matches_signed_and_unsigned_results() {
    let mut cpu = cpu_with(&[]);
    for x in 0..=u8::MAX {
        for y in 0..=u8::MAX {
            for carry in [0, 1] {
                let signed = |b: u8| i16::from(b as i8);
                for subtract in [false, true] {
                    let combine = |a: i16, b: i16| {
                        if subtract {
                            a - b - carry
                        } else {
                            a + b + carry
                        }
                    };
                    let wide = combine(i16::from(x), i16::from(y));
                    let half = combine(i16::from(x & 15), i16::from(y & 15));
                    let v = i8::try_from(combine(signed(x), signed(y))).is_err();
                    let n = (wide as i8) < 0;
                    let mut expected = I | T;
                    if v {
                        expected |= V;
                    }
                    if n {
                        expected |= N;
                    }
                    if n != v {
                        expected |= S;
                    }
                    if wide as u8 == 0 {
                        expected |= Z;
                    }
                    if !(0..16).contains(&half) {
                        expected |= H;
                    }
                    if u8::try_from(wide).is_err() {
                        expected |= C;
                    }
                    cpu.sreg = I | T;
                    if subtract {
                        cpu.sub_flags(x, y, wide as u32, true);
                        assert_eq!(cpu.sreg, expected & !Z);
                        cpu.sub_flags(x, y, wide as u32, false);
                    } else {
                        cpu.add_flags(x, y, wide as u32);
                    }
                    assert_eq!(cpu.sreg, expected);
                }
            }
        }
    }
}

/// Runs `count` steps: their cycles.
fn run(cpu: &mut Cpu, bus: &mut TestBus, count: usize) -> Vec<u32> {
    (0..count).map(|_| cpu.step(bus)).collect()
}

// Encoders: two registers, a register and a constant (R16–R31), one register, IN/OUT,
// LDS/STS.
fn two(base: u16, d: u16, r: u16) -> u16 {
    base | (r & 0x10) << 5 | d << 4 | (r & 0x0f)
}
fn imm(base: u16, d: u16, k: u8) -> u16 {
    base | (u16::from(k) & 0xf0) << 4 | (d - 16) << 4 | u16::from(k) & 0x0f
}
fn ldi(d: u16, k: u8) -> u16 {
    imm(0xe000, d, k)
}
fn one(base: u16, d: u16) -> u16 {
    base | d << 4
}
fn io(base: u16, d: u16, a: u16) -> u16 {
    base | (a & 0x30) << 5 | d << 4 | (a & 0x0f)
}
fn sts(address: u16, r: u16) -> [u16; 2] {
    [0x9200 | r << 4, address]
}
fn lds(d: u16, address: u16) -> [u16; 2] {
    [0x9000 | d << 4, address]
}

const NOP: u16 = 0x0000;
const SEZ: u16 = 0x9418;
const SEI: u16 = 0x9478;
const CLI: u16 = 0x94f8;
const CLT: u16 = 0x94e8;
const SET: u16 = 0x9468;
const RET: u16 = 0x9508;
const RETI: u16 = 0x9518;
const SLEEP: u16 = 0x9588;
const ADD: u16 = 0x0c00;
const ADC: u16 = 0x1c00;
const SUB: u16 = 0x1800;
const SBC: u16 = 0x0800;
const CP: u16 = 0x1400;
const CPC: u16 = 0x0400;
const AND: u16 = 0x2000;
const EOR: u16 = 0x2400;
const OR: u16 = 0x2800;
const MOV: u16 = 0x2c00;
const CPSE: u16 = 0x1000;
const MUL: u16 = 0x9c00;
const SUBI: u16 = 0x5000;
const SBCI: u16 = 0x4000;
const CPI: u16 = 0x3000;
const ANDI: u16 = 0x7000;
const ORI: u16 = 0x6000;
const COM: u16 = 0x9400;
const NEG: u16 = 0x9401;
const SWAP: u16 = 0x9402;
const INC: u16 = 0x9403;
const ASR: u16 = 0x9405;
const LSR: u16 = 0x9406;
const ROR: u16 = 0x9407;
const DEC: u16 = 0x940a;
const PUSH: u16 = 0x920f;
const POP: u16 = 0x900f;
const IN: u16 = 0xb000;
const OUT: u16 = 0xb800;

/// Runs `op` on `rd` and `rr` (R16 and R17) with SREG `sreg`: R16 and SREG after.
fn alu(op: u16, rd: u8, rr: u8, sreg: u8) -> (u8, u8) {
    let mut cpu = cpu_with(&[op]);
    cpu.mem[16] = rd;
    cpu.mem[17] = rr;
    cpu.sreg = sreg;
    let mut bus = TestBus::default();
    assert_eq!(cpu.step(&mut bus), 1);
    (cpu.mem[16], cpu.sreg)
}

#[test]
fn addition_sets_every_flag() {
    let add = two(ADD, 16, 17);
    assert_eq!(alu(add, 0x7f, 0x01, 0), (0x80, H | V | N));
    assert_eq!(alu(add, 0xff, 0x01, 0), (0x00, H | Z | C));
    assert_eq!(alu(add, 0x80, 0x80, 0), (0x00, V | S | Z | C));
    assert_eq!(alu(add, 0x10, 0x20, I | T), (0x30, I | T));
    let adc = two(ADC, 16, 17);
    assert_eq!(alu(adc, 0x0f, 0x00, C), (0x10, H));
    // ADC's zero is its own result's.
    assert_eq!(alu(adc, 0xff, 0x00, C), (0x00, H | Z | C));
}

#[test]
fn subtraction_keeps_zero_across_bytes() {
    let sub = two(SUB, 16, 17);
    assert_eq!(alu(sub, 0x00, 0x01, 0), (0xff, H | N | S | C));
    assert_eq!(alu(sub, 0x80, 0x01, 0), (0x7f, H | V | S));
    assert_eq!(alu(sub, 0x05, 0x05, 0), (0x00, Z));
    // SBC, SBCI and CPC keep Z only if it was set.
    let sbc = two(SBC, 16, 17);
    assert_eq!(alu(sbc, 0x05, 0x05, Z), (0x00, Z));
    assert_eq!(alu(sbc, 0x05, 0x05, 0), (0x00, 0));
    assert_eq!(alu(sbc, 0x05, 0x04, C | Z), (0x00, Z));
    let cp = two(CP, 16, 17);
    assert_eq!(alu(cp, 0x10, 0x20, 0), (0x10, N | S | C));
    let cpc = two(CPC, 16, 17);
    assert_eq!(alu(cpc, 0x10, 0x0f, C), (0x10, H));
    assert_eq!(alu(cpc, 0x10, 0x0f, C | Z), (0x10, H | Z));
    assert_eq!(alu(imm(SUBI, 16, 0x01), 0x00, 0, 0), (0xff, H | N | S | C));
    assert_eq!(
        alu(imm(SBCI, 16, 0x00), 0x00, 0, C | Z),
        (0xff, H | N | S | C)
    );
    assert_eq!(alu(imm(CPI, 16, 0x42), 0x42, 0, 0), (0x42, Z));
}

#[test]
fn logic_clears_overflow_and_keeps_carry() {
    assert_eq!(alu(two(AND, 16, 17), 0xf0, 0x0f, V | C), (0x00, Z | C));
    assert_eq!(alu(two(OR, 16, 17), 0x80, 0x01, V), (0x81, N | S));
    assert_eq!(alu(two(EOR, 16, 17), 0x55, 0x55, 0), (0x00, Z));
    assert_eq!(alu(imm(ANDI, 16, 0x80), 0xff, 0, H), (0x80, H | N | S));
    assert_eq!(alu(imm(ORI, 16, 0x00), 0x00, 0, 0), (0x00, Z));
    assert_eq!(alu(two(MOV, 16, 17), 0x00, 0x99, C), (0x99, C));
}

#[test]
fn one_operand_instructions() {
    assert_eq!(alu(one(COM, 16), 0xff, 0, 0), (0x00, Z | C));
    assert_eq!(alu(one(COM, 16), 0x00, 0, V), (0xff, N | S | C));
    assert_eq!(alu(one(NEG, 16), 0x80, 0, 0), (0x80, N | V | C));
    assert_eq!(alu(one(NEG, 16), 0x00, 0, C), (0x00, Z));
    assert_eq!(alu(one(NEG, 16), 0x01, 0, 0), (0xff, H | N | S | C));
    assert_eq!(alu(one(SWAP, 16), 0x12, 0, 0), (0x21, 0));
    assert_eq!(alu(one(INC, 16), 0x7f, 0, C), (0x80, N | V | C));
    assert_eq!(alu(one(INC, 16), 0xff, 0, 0), (0x00, Z));
    assert_eq!(alu(one(DEC, 16), 0x80, 0, 0), (0x7f, V | S));
    assert_eq!(alu(one(DEC, 16), 0x01, 0, 0), (0x00, Z));
    assert_eq!(alu(one(ASR, 16), 0x81, 0, 0), (0xc0, N | S | C));
    assert_eq!(alu(one(LSR, 16), 0x01, 0, 0), (0x00, Z | C | V | S));
    // LSR's N is the result's: always clear (MAME takes the operand's).
    assert_eq!(alu(one(LSR, 16), 0x80, 0, 0), (0x40, 0));
    assert_eq!(alu(one(ROR, 16), 0x02, 0, C), (0x81, N | V));
}

#[test]
fn multiplications() {
    let mut cpu = cpu_with(&[
        two(MUL, 16, 17),
        0x0211, // MULS R17,R17
        0x032b, // FMUL R18,R19
        0x03a3, // FMULS R18,R19
    ]);
    cpu.mem[16] = 200;
    cpu.mem[17] = 0xff; // -1 for MULS
    cpu.mem[18] = 0xc0; // 1.5 unsigned, -0.5 signed
    cpu.mem[19] = 0xc0;
    let mut bus = TestBus::default();
    assert_eq!(run(&mut cpu, &mut bus, 1), [2]);
    assert_eq!(cpu.pair(0), 200 * 255);
    assert_eq!(cpu.sreg, C);
    assert_eq!(cpu.step(&mut bus), 2);
    assert_eq!(cpu.pair(0), 1);
    assert_eq!(cpu.sreg, 0);
    // 1.5 × 1.5 = 2.25: shifted out of 1.15, the carry its bit 15 before the shift.
    assert_eq!(cpu.step(&mut bus), 2);
    assert_eq!(cpu.pair(0), 0x2000);
    assert_eq!(cpu.sreg, C);
    // -0.5 × -0.5 = 0.25.
    cpu.step(&mut bus);
    assert_eq!(cpu.pair(0), 0x2000);
    assert_eq!(cpu.sreg, 0);
}

#[test]
fn word_arithmetic() {
    // ADIW R24,1; SBIW R30,1; MOVW R2,R24
    let mut cpu = cpu_with(&[0x9601, 0x9731, 0x011c]);
    cpu.set_pair(24, 0x7fff);
    cpu.set_pair(30, 0x0000);
    let mut bus = TestBus::default();
    assert_eq!(run(&mut cpu, &mut bus, 2), [2, 2]);
    assert_eq!(cpu.pair(24), 0x8000);
    assert_eq!(cpu.pair(30), 0xffff);
    assert_eq!(cpu.sreg, N | S | C);
    cpu.sreg = 0;
    cpu.pc = 0;
    cpu.set_pair(24, 0x7fff);
    cpu.step(&mut bus);
    assert_eq!(cpu.sreg, N | V);
    cpu.pc = 2;
    assert_eq!(cpu.step(&mut bus), 1);
    assert_eq!(cpu.pair(2), 0x8000);
}

#[test]
fn loads_and_stores_through_the_pointers() {
    let mut code = vec![
        0x920d, // ST X+,R0
        0x920d, // ST X+,R0
        0x921e, // ST -X,R1
        0x921c, // ST X,R1 (1 cycle)
        0x9109, // LD R16,Y+
        0x8128, // LDD R18,Y+0
        0x8e39, // STD Y+25,R3 (q = 011001)
    ];
    code.extend(sts(0x480, 16));
    code.extend(lds(20, 0x480));
    let mut cpu = cpu_with(&code);
    cpu.mem[0] = 0x11;
    cpu.mem[1] = 0x22;
    cpu.mem[3] = 0x33;
    cpu.set_pair(26, 0x200);
    cpu.set_pair(28, 0x200);
    let mut bus = TestBus::default();
    assert_eq!(run(&mut cpu, &mut bus, 9), [2, 2, 2, 1, 2, 2, 2, 2, 2]);
    assert_eq!(cpu.peek(0x200), 0x11);
    assert_eq!(cpu.peek(0x201), 0x22);
    assert_eq!(cpu.pair(26), 0x201);
    assert_eq!(cpu.mem[16], 0x11);
    assert_eq!(cpu.mem[18], 0x22);
    assert_eq!(cpu.pair(28), 0x201);
    assert_eq!(cpu.peek(0x201 + 25), 0x33);
    assert_eq!(cpu.peek(0x480), 0x11);
    assert_eq!(cpu.mem[20], 0x11);
    assert_eq!(cpu.pc, 11);
}

#[test]
fn registers_and_io_are_in_the_data_space() {
    // LD R16,X with X = 5 reads R5; then ST X,R17 with X = $5F writes SREG.
    let mut cpu = cpu_with(&[0x910c, 0x931c]);
    cpu.mem[5] = 0x5a;
    cpu.mem[17] = I | C;
    cpu.set_pair(26, 5);
    let mut bus = TestBus::default();
    cpu.step(&mut bus);
    assert_eq!(cpu.mem[16], 0x5a);
    cpu.set_pair(26, SREG);
    cpu.step(&mut bus);
    assert_eq!(cpu.sreg, I | C);
}

#[test]
fn calls_returns_and_the_stack() {
    let mut cpu = cpu_with(&[
        0xd003, // 0: RCALL 4
        0x940e,
        0x0007,        // 1: CALL 7
        NOP,           // 3
        one(PUSH, 16), // 4
        one(POP, 17),  // 5
        RET,           // 6
        RET,           // 7
    ]);
    cpu.mem[16] = 0x77;
    let mut bus = TestBus::default();
    assert_eq!(cpu.step(&mut bus), 3);
    assert_eq!(cpu.pc, 4);
    assert_eq!(cpu.sp, 0x4fd);
    // The return address low byte first, at the top.
    assert_eq!((cpu.peek(0x4ff), cpu.peek(0x4fe)), (0x01, 0x00));
    assert_eq!(run(&mut cpu, &mut bus, 3), [2, 2, 4]);
    assert_eq!(cpu.mem[17], 0x77);
    assert_eq!(cpu.pc, 1);
    // CALL returns after its two words.
    assert_eq!(cpu.step(&mut bus), 4);
    assert_eq!(cpu.pc, 7);
    assert_eq!(cpu.step(&mut bus), 4);
    assert_eq!(cpu.pc, 3);
    assert_eq!(cpu.sp, 0x4ff);
}

#[test]
fn jumps_and_branches() {
    let mut cpu = cpu_with(&[
        0xc001, // 0: RJMP 2
        NOP,    // 1
        0x940c, 0x0006, // 2: JMP 6
        NOP, NOP, SEZ,    // 6
        0xf3c9, // 7: BREQ 1
    ]);
    let mut bus = TestBus::default();
    assert_eq!(run(&mut cpu, &mut bus, 2), [2, 3]);
    assert_eq!(cpu.pc, 6);
    assert_eq!(run(&mut cpu, &mut bus, 2), [1, 2]);
    assert_eq!(cpu.pc, 1);
    // Not taken: one cycle.
    cpu.sreg = 0;
    cpu.pc = 7;
    assert_eq!(cpu.step(&mut bus), 1);
    assert_eq!(cpu.pc, 8);
    // IJMP and ICALL through Z.
    let mut cpu = cpu_with(&[0x9409, NOP, NOP, 0x9509]);
    cpu.set_pair(30, 3);
    assert_eq!(cpu.step(&mut bus), 2);
    assert_eq!(cpu.pc, 3);
    assert_eq!(cpu.step(&mut bus), 3);
    assert_eq!(cpu.pc, 3);
    assert_eq!(cpu.pop_pc(&mut bus), 4);
}

#[test]
fn skips_step_over_two_word_instructions() {
    let mut code = vec![two(CPSE, 16, 17)];
    code.extend(lds(16, 0x123)); // skipped: two words
    code.extend([
        0xfd07, // 3: SBRC R16,7 (bit 7 clear: skips)
        NOP, 0xff07, // 5: SBRS R16,7 (no skip)
        NOP, 0x9b18, // 7: SBIS PINB,0
        NOP,
    ]);
    let mut cpu = cpu_with(&code);
    let mut bus = TestBus::default();
    bus.pins[0] = 0x01;
    assert_eq!(cpu.step(&mut bus), 3);
    assert_eq!(cpu.pc, 3);
    assert_eq!(cpu.step(&mut bus), 2);
    assert_eq!(cpu.pc, 5);
    assert_eq!(run(&mut cpu, &mut bus, 2), [1, 1]);
    assert_eq!(cpu.step(&mut bus), 2);
    assert_eq!(cpu.pc, 9);
}

#[test]
fn bits_and_the_t_flag() {
    // BST R0,7; BLD R1,3; CLT; SET
    let mut cpu = cpu_with(&[0xfa07, 0xf813, CLT, SET]);
    cpu.mem[0] = 0x80;
    let mut bus = TestBus::default();
    run(&mut cpu, &mut bus, 2);
    assert_eq!(cpu.sreg, T);
    assert_eq!(cpu.mem[1], 0x08);
    cpu.step(&mut bus);
    assert_eq!(cpu.sreg, 0);
    cpu.step(&mut bus);
    assert_eq!(cpu.sreg, T);
}

#[test]
fn program_memory_reads() {
    // LPM R16,Z+; LPM R16,Z+; LPM (R0)
    let mut cpu = cpu_with(&[0x9105, 0x9105, 0x95c8, 0xbeef]);
    cpu.set_pair(30, 6);
    let mut bus = TestBus::default();
    assert_eq!(cpu.step(&mut bus), 3);
    assert_eq!(cpu.mem[16], 0xef);
    cpu.step(&mut bus);
    assert_eq!(cpu.mem[16], 0xbe);
    assert_eq!(cpu.pair(30), 8);
    cpu.set_pair(30, 7);
    assert_eq!(cpu.step(&mut bus), 3);
    assert_eq!(cpu.mem[0], 0xbe);
}

#[test]
fn ports_drive_their_latch_or_float_high() {
    let mut cpu = cpu_with(&[
        ldi(16, 0x0f),
        io(OUT, 16, 0x07), // DDRC = $0F
        ldi(16, 0x05),
        io(OUT, 16, 0x08),        // PORTC = $05
        0x9800 | (0x08 << 3) | 2, // CBI PORTC,2
        io(IN, 17, 0x06),         // IN R17,PINC
        io(IN, 18, 0x08),         // IN R18,PORTC
    ]);
    let mut bus = TestBus::default();
    bus.pins[1] = 0xa5;
    assert_eq!(run(&mut cpu, &mut bus, 7), [1, 1, 1, 1, 2, 1, 1]);
    assert_eq!(
        bus.outputs,
        [(Port::C, 0xf0), (Port::C, 0xf5), (Port::C, 0xf1)]
    );
    assert_eq!(cpu.mem[17], 0xa5);
    assert_eq!(cpu.mem[18], 0x01);
}

/// Timer 2 at clock/128 in normal mode with its overflow interrupt, the CPU asleep between
/// interrupts; the vector at word 9 counts them in R20.
fn timer_program() -> Vec<u16> {
    let mut code = vec![0xc00b]; // 0: RJMP 12
    code.resize(9, NOP);
    code.extend([one(INC, 20), RETI, NOP]); // 9: the vector
    code.push(ldi(16, 0x01)); // 12
    code.extend(sts(TIMSK2, 16));
    code.push(ldi(16, 0x05));
    code.extend(sts(TCCR2B, 16)); // 16: clock/128
    code.extend([
        SEI,               // 18
        ldi(16, 0x01),     // 19
        io(OUT, 16, 0x33), // 20: SMCR = SE
        SLEEP,             // 21
        0xcffe,            // 22: RJMP 21
    ]);
    code
}

#[test]
fn the_timer_overflows_and_wakes_the_sleeper() {
    let mut cpu = cpu_with(&timer_program());
    let mut bus = TestBus::default();
    let mut cycles = 0u32;
    while cpu.pc != 18 {
        cycles += cpu.step(&mut bus);
    }
    // MAME: the first count a cycle after the write to TCCR2B (two cycles before the end
    // of its STS), then one every 128; the overflow is the 256th count.
    let mut overflow = cycles - 1 + 255 * 128;
    for n in 1..=3 {
        let mut asleep = 0;
        loop {
            let before = cycles;
            if cpu.sleeping() {
                asleep += 1;
            }
            cycles += cpu.step(&mut bus);
            if cpu.pc == 10 {
                // The vector's first instruction ran in this step.
                assert_eq!(before, overflow, "interrupt {n}");
                break;
            }
        }
        assert!(asleep > 100, "{asleep} idle steps");
        assert_eq!(cpu.mem[20], n);
        // RETI back after SLEEP.
        cycles += cpu.step(&mut bus);
        assert_eq!(cpu.pc, 22);
        assert!(!cpu.sleeping());
        cpu.sync_timer();
        assert_eq!(cpu.peek(TCNT2), 0);
        overflow += 256 * 128;
    }
}

#[test]
fn the_counter_reads_as_mame_counts_it() {
    let mut code = vec![ldi(16, 0x02)];
    code.extend(sts(TCCR2B, 16)); // clock/8
    code.push(NOP);
    code.extend(lds(17, TCNT2));
    let mut cpu = cpu_with(&code);
    let mut bus = TestBus::default();
    // The STS's two cycles and the NOP's after the write: one count, the first coming a
    // cycle after the write.
    run(&mut cpu, &mut bus, 4);
    assert_eq!(cpu.mem[17], 1);
    // 80 cycles later (and the LDS's 2): ten more counts.
    cpu.timer.event -= 80;
    cpu.pc = 4;
    cpu.step(&mut bus);
    assert_eq!(cpu.mem[17], 11);
}

#[test]
fn an_overflow_not_taken_clears_at_the_next_count() {
    let mut code = vec![ldi(16, 0x01)];
    code.extend(sts(TCCR2B, 16)); // clock/1, no interrupt
    code.push(ldi(16, 0xfe));
    code.extend(sts(TCNT2, 16)); // its two cycles count $FE, $FF: overflow
    code.extend(lds(17, TIFR2));
    code.extend(lds(18, TIFR2)); // two counts later: cleared
    let mut cpu = cpu_with(&code);
    let mut bus = TestBus::default();
    run(&mut cpu, &mut bus, 6);
    assert_eq!(cpu.mem[17], TOV2);
    assert_eq!(cpu.mem[18], 0);
}

#[test]
fn writing_tifr2_clears_its_flags() {
    let mut cpu = cpu_with(&[io(OUT, 16, 0x17)]); // OUT TIFR2,R16 with R16 = 0
    cpu.mem[usize::from(TIFR2)] = TOV2;
    cpu.mem[usize::from(TIMSK2)] = TOV2;
    cpu.update_pending();
    let mut bus = TestBus::default();
    cpu.step(&mut bus);
    assert_eq!(cpu.peek(TIFR2), 0);
    assert_eq!(cpu.attention, 0);
}

#[test]
fn interrupts_wait_for_the_flag_i() {
    let mut code = vec![CLI, NOP, NOP, SEI, NOP];
    code.resize(9, NOP);
    code.push(RETI);
    let mut cpu = cpu_with(&code);
    cpu.mem[usize::from(TIFR2)] = TOV2;
    cpu.mem[usize::from(TIMSK2)] = TOV2;
    cpu.update_pending();
    let mut bus = TestBus::default();
    run(&mut cpu, &mut bus, 4);
    assert_eq!(cpu.pc, 4);
    // Taken right after SEI, as in MAME: the vector's RETI, then back to 4.
    assert_eq!(cpu.step(&mut bus), 4);
    assert_eq!(cpu.pc, 4);
    assert_eq!(cpu.peek(TIFR2), 0);
    assert_eq!(cpu.sreg, I);
    assert_eq!(cpu.sp, 0x4ff);
}

#[test]
fn sleep_needs_its_enable_bit() {
    let mut cpu = cpu_with(&[SLEEP, NOP]);
    let mut bus = TestBus::default();
    cpu.step(&mut bus);
    assert!(!cpu.sleeping());
    cpu.mem[usize::from(SMCR)] = 1;
    cpu.pc = 0;
    cpu.step(&mut bus);
    assert!(cpu.sleeping());
    // Asleep with nothing to wake it: slices of idle time.
    assert_eq!(cpu.step(&mut bus), IDLE_SLICE);
    assert_eq!(cpu.pc, 1);
}

#[test]
fn reset_keeps_the_sram() {
    let mut cpu = cpu_with(&[NOP]);
    cpu.poke(0x123, 0x45);
    cpu.mem[3] = 9;
    cpu.reset();
    assert_eq!(cpu.peek(0x123), 0x45);
    assert_eq!(cpu.register(3), 0);
    // Power-on, then the RESET pin.
    assert_eq!(cpu.peek(MCUSR), 0x03);
}
