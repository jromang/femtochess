mod conformance;

use super::*;
use crate::cpu::tests::measure;

/// What the tests read and set, and no machine does.
impl Cpu {
    /// Sets the CP lines' code (0 to 15; 0 for none).
    fn set_cp(&mut self, code: u8) {
        self.cp = code & 15;
        self.cp_hold = false;
    }

    /// A register (0 to 7: R0 to R5, SP, PC).
    fn reg(&self, r: usize) -> u16 {
        self.regs[r & 7]
    }

    /// Sets a register.
    fn set_reg(&mut self, r: usize, value: u16) {
        self.regs[r & 7] = value;
    }

    /// The processor status word.
    fn psw(&self) -> u8 {
        self.psw
    }

    /// Sets the processor status word.
    fn set_psw(&mut self, psw: u8) {
        self.psw = psw;
    }
}

/// 64 KB of RAM; a write to 0xFFF0 raises a bus error; logs of the acknowledges and RESETs.
struct TestBus {
    memory: Vec<u8>,
    bus_error: bool,
    vector: Option<u16>,
    acks: Vec<u8>,
    resets: usize,
}

impl TestBus {
    fn new() -> TestBus {
        TestBus {
            memory: vec![0; 0x10000],
            bus_error: false,
            vector: None,
            acks: Vec::new(),
            resets: 0,
        }
    }

    fn load(&mut self, at: u16, words: &[u16]) {
        for (i, &w) in words.iter().enumerate() {
            self.set_word(at.wrapping_add(2 * i as u16), w);
        }
    }

    fn word(&self, at: u16) -> u16 {
        u16::from_le_bytes([
            self.memory[usize::from(at)],
            self.memory[usize::from(at) + 1],
        ])
    }

    fn set_word(&mut self, at: u16, value: u16) {
        let [low, high] = value.to_le_bytes();
        self.memory[usize::from(at)] = low;
        self.memory[usize::from(at) + 1] = high;
    }
}

impl Bus for TestBus {
    fn read_word(&mut self, address: u16) -> u16 {
        self.word(address)
    }

    fn write_word(&mut self, address: u16, value: u16) {
        if address == 0xfff0 {
            self.bus_error = true;
        }
        self.set_word(address, value);
    }

    fn write_byte(&mut self, address: u16, value: u8) {
        self.memory[usize::from(address)] = value;
    }

    fn take_bus_error(&mut self) -> bool {
        std::mem::take(&mut self.bus_error)
    }

    fn interrupt_ack(&mut self, code: u8) -> Option<u16> {
        self.acks.push(code);
        self.vector
    }

    fn reset_devices(&mut self) {
        self.resets += 1;
    }
}

/// Code at 0o1000, the stack at 0o776, the PSW at priority 0.
fn machine(code: &[u16]) -> (Cpu, TestBus) {
    let mut bus = TestBus::new();
    bus.load(0o1000, code);
    let mut cpu = Cpu::new(0o1000);
    cpu.set_reg(SP, 0o776);
    cpu.set_psw(0);
    (cpu, bus)
}

fn run(cpu: &mut Cpu, bus: &mut TestBus, steps: usize) -> u64 {
    (0..steps).map(|_| u64::from(cpu.step(bus))).sum()
}

/// N, Z, V, C of a word result by the book.
fn nz(result: u32, bits: u32) -> u8 {
    let mask = (1u32 << bits) - 1;
    let mut f = 0;
    if result & (1 << (bits - 1)) != 0 {
        f |= N;
    }
    if result & mask == 0 {
        f |= Z;
    }
    f
}

/// ADD, SUB, CMP, BIT, BIC, BIS of `s` and `d` (`bits` wide) by the book: the result
/// stored (CMP's and BIT's: `d`) and N, Z, V, C (C `c_in` where kept).
fn reference_double(op: u16, s: u32, d: u32, c_in: bool, bits: u32) -> (u32, u8) {
    let mask = (1u32 << bits) - 1;
    let sign = 1u32 << (bits - 1);
    let keep_c = if c_in { C } else { 0 };
    match op {
        0o06 => {
            let r = (s + d) & mask;
            let mut f = nz(r, bits);
            if (s ^ r) & (d ^ r) & sign != 0 {
                f |= V;
            }
            if s + d > mask {
                f |= C;
            }
            (r, f)
        }
        0o16 => {
            let r = d.wrapping_sub(s) & mask;
            let mut f = nz(r, bits);
            if (d ^ s) & (d ^ r) & sign != 0 {
                f |= V;
            }
            if d < s {
                f |= C;
            }
            (r, f)
        }
        0o02 => {
            let r = s.wrapping_sub(d) & mask;
            let mut f = nz(r, bits);
            if (s ^ d) & (s ^ r) & sign != 0 {
                f |= V;
            }
            if s < d {
                f |= C;
            }
            (d, f)
        }
        0o03 => (d, nz(s & d, bits) | keep_c),
        0o04 => (d & !s & mask, nz(d & !s, bits) | keep_c),
        _ => ((d | s) & mask, nz(d | s, bits) | keep_c),
    }
}

#[test]
fn reset_state() {
    let cpu = Cpu::new(0x2000);
    assert_eq!(cpu.reg(PC), 0x2000);
    assert_eq!(cpu.reg(SP), 0o376);
    assert_eq!(cpu.psw(), 0o340);
}

#[test]
fn double_operand_instructions_match_the_reference() {
    let values = [
        0u32, 1, 0x7f, 0x80, 0xff, 0x7fff, 0x8000, 0x8001, 0xffff, 0x1234,
    ];
    for op in [0o02u16, 0o03, 0o04, 0o05, 0o06, 0o16] {
        for &s in &values {
            for &d in &values {
                for c in [false, true] {
                    // op R1,R2 (word); then the byte form on R3,R4 (not for ADD, SUB)
                    let word = op << 12 | 0o0102;
                    let (mut cpu, mut bus) = machine(&[word, (op | 0o10) << 12 | 0o0304]);
                    cpu.set_reg(1, s as u16);
                    cpu.set_reg(2, d as u16);
                    cpu.set_psw(if c { C } else { 0 });
                    cpu.step(&mut bus);
                    let (r, f) = reference_double(op, s, d, c, 16);
                    assert_eq!(u32::from(cpu.reg(2)), r, "{op:o} {s:x} {d:x}");
                    assert_eq!(cpu.psw() & 15, f, "{op:o} {s:x} {d:x}");
                    if op == 0o06 || op == 0o16 {
                        continue;
                    }
                    cpu.set_reg(3, s as u16 | 0xab00);
                    cpu.set_reg(4, d as u16 | 0xcd00);
                    cpu.set_psw(if c { C } else { 0 });
                    cpu.step(&mut bus);
                    let (r, f) = reference_double(op, s & 0xff, d & 0xff, c, 8);
                    // A byte result to a register keeps its high byte.
                    assert_eq!(u32::from(cpu.reg(4)), (d & 0xff00) | 0xcd00 | r);
                    assert_eq!(cpu.psw() & 15, f, "byte {op:o} {s:x} {d:x}");
                }
            }
        }
    }
}

#[test]
fn moves_set_flags_and_movb_extends_into_registers() {
    // MOV R1,R2; MOVB R1,R3; MOVB R1,(R4)
    let (mut cpu, mut bus) = machine(&[0o010102, 0o110103, 0o110114]);
    cpu.set_reg(1, 0x1280);
    cpu.set_reg(4, 0o2001);
    cpu.set_psw(C | V);
    cpu.step(&mut bus);
    assert_eq!(cpu.reg(2), 0x1280);
    assert_eq!(cpu.psw() & 15, C);
    cpu.step(&mut bus);
    assert_eq!(cpu.reg(3), 0xff80);
    assert_eq!(cpu.psw() & 15, N | C);
    cpu.step(&mut bus);
    assert_eq!(bus.memory[0o2001], 0x80);
    assert_eq!(bus.memory[0o2000], 0);
}

#[test]
fn addressing_modes() {
    let (mut cpu, mut bus) = machine(&[
        0o011100, // MOV (R1),R0
        0o012100, // MOV (R1)+,R0
        0o112100, // MOVB (R1)+,R0
        0o013100, // MOV @(R1)+,R0
        0o014100, // MOV -(R1),R0
        0o015100, // MOV @-(R1),R0
        0o016100, 0o000004, // MOV 4(R1),R0
        0o017100, 0o000006, // MOV @6(R1),R0
        0o012700, 0o123456, // MOV #123456,R0
        0o013700, 0o002000, // MOV @#2000,R0
        0o016700, 0o000000, // MOV 0(PC),R0: the next word
        0o017700, 0o177772, // MOV @-6(PC),R0: through the word 0 before
        0o112600, // MOVB (SP)+,R0
        0o114600, // MOVB -(SP),R0
    ]);
    bus.load(0o2000, &[0o2010, 0o4444, 0o2020, 0o2020, 0, 0]);
    bus.set_word(0o2010, 0o5555);
    bus.set_word(0o2020, 0o6666);
    cpu.set_reg(1, 0o2000);
    cpu.step(&mut bus);
    assert_eq!(cpu.reg(0), 0o2010);
    cpu.step(&mut bus);
    assert_eq!((cpu.reg(0), cpu.reg(1)), (0o2010, 0o2002));
    cpu.step(&mut bus);
    assert_eq!((cpu.reg(0), cpu.reg(1)), (0o4444 & 0xff, 0o2003));
    cpu.set_reg(1, 0o2000);
    cpu.step(&mut bus);
    assert_eq!((cpu.reg(0), cpu.reg(1)), (0o5555, 0o2002));
    cpu.step(&mut bus);
    assert_eq!((cpu.reg(0), cpu.reg(1)), (0o2010, 0o2000));
    cpu.set_reg(1, 0o2006);
    cpu.step(&mut bus);
    assert_eq!((cpu.reg(0), cpu.reg(1)), (0o6666, 0o2004));
    cpu.set_reg(1, 0o2000);
    cpu.step(&mut bus);
    assert_eq!(cpu.reg(0), 0o2020);
    cpu.step(&mut bus);
    assert_eq!(cpu.reg(0), 0o6666);
    cpu.step(&mut bus);
    assert_eq!(cpu.reg(0), 0o123456);
    cpu.step(&mut bus);
    assert_eq!(cpu.reg(0), 0o2010);
    // 0(PC): the PC after the index word, 0o1040, holds the next instruction.
    cpu.step(&mut bus);
    assert_eq!(cpu.reg(0), 0o017700);
    // @-6(PC): PC 0o1044 - 6 = 0o1036 holds 0 (the index word before), a pointer to 0.
    bus.set_word(0, 0o7070);
    cpu.step(&mut bus);
    assert_eq!(cpu.reg(0), 0o7070);
    // Byte modes on SP step by two.
    cpu.set_reg(SP, 0o700);
    bus.set_word(0o700, 0x00ff);
    cpu.step(&mut bus);
    assert_eq!((cpu.reg(0), cpu.reg(SP)), (0xffff, 0o702));
    cpu.step(&mut bus);
    assert_eq!(cpu.reg(SP), 0o700);
}

/// Single-operand word instructions by the book: (result, N Z V C).
fn reference_single(op: u16, d: u32, c_in: bool, bits: u32) -> (u32, u8) {
    let mask = (1u32 << bits) - 1;
    let sign = 1u32 << (bits - 1);
    let c = u32::from(c_in);
    let keep_c = if c_in { C } else { 0 };
    let shift_flags = |r: u32, carry: bool| {
        let mut f = nz(r, bits);
        if carry {
            f |= C;
        }
        if (f & N != 0) != carry {
            f |= V;
        }
        f
    };
    match op {
        0o50 => (0, Z),
        0o51 => (!d & mask, nz(!d & mask, bits) | C),
        0o52 => {
            let r = (d + 1) & mask;
            (r, nz(r, bits) | if d == sign - 1 { V } else { 0 } | keep_c)
        }
        0o53 => {
            let r = d.wrapping_sub(1) & mask;
            (r, nz(r, bits) | if d == sign { V } else { 0 } | keep_c)
        }
        0o54 => {
            let r = 0u32.wrapping_sub(d) & mask;
            let mut f = nz(r, bits);
            if d == sign {
                f |= V;
            }
            if r != 0 {
                f |= C;
            }
            (r, f)
        }
        0o55 => {
            let r = (d + c) & mask;
            let mut f = nz(r, bits);
            if d == sign - 1 && c_in {
                f |= V;
            }
            if d == mask && c_in {
                f |= C;
            }
            (r, f)
        }
        0o56 => {
            let r = d.wrapping_sub(c) & mask;
            let mut f = nz(r, bits);
            if d == sign && c_in {
                f |= V;
            }
            if d == 0 && c_in {
                f |= C;
            }
            (r, f)
        }
        0o57 => (d, nz(d, bits)),
        0o60 => {
            let r = (d >> 1) | (c << (bits - 1));
            (r, shift_flags(r, d & 1 != 0))
        }
        0o61 => {
            let r = ((d << 1) | c) & mask;
            (r, shift_flags(r, d & sign != 0))
        }
        0o62 => {
            let r = (d >> 1) | (d & sign);
            (r, shift_flags(r, d & 1 != 0))
        }
        _ => {
            let r = (d << 1) & mask;
            (r, shift_flags(r, d & sign != 0))
        }
    }
}

#[test]
fn single_operand_instructions_match_the_reference() {
    let values = [
        0u32, 1, 0x7f, 0x80, 0x81, 0xff, 0x7fff, 0x8000, 0x8001, 0xffff,
    ];
    for op in 0o50..=0o63u16 {
        for &d in &values {
            for c in [false, true] {
                // op R1 (word), then op R2 (byte)
                let (mut cpu, mut bus) = machine(&[op << 6 | 1, 0o100000 | op << 6 | 2]);
                cpu.set_reg(1, d as u16);
                cpu.set_reg(2, d as u16);
                cpu.set_psw(if c { C } else { 0 });
                cpu.step(&mut bus);
                let (r, f) = reference_single(op, d, c, 16);
                assert_eq!(u32::from(cpu.reg(1)), r, "{op:o} {d:x} {c}");
                assert_eq!(cpu.psw() & 15, f, "{op:o} {d:x} {c}");
                cpu.set_psw(if c { C } else { 0 });
                cpu.step(&mut bus);
                let (r, f) = reference_single(op, d & 0xff, c, 8);
                assert_eq!(
                    u32::from(cpu.reg(2)),
                    (d & 0xff00) | r,
                    "byte {op:o} {d:x} {c}"
                );
                assert_eq!(cpu.psw() & 15, f, "byte {op:o} {d:x} {c}");
            }
        }
    }
}

#[test]
fn swab_sxt_and_xor() {
    // SWAB R1; SXT R2; XOR R3,R4
    let (mut cpu, mut bus) = machine(&[0o000301, 0o006702, 0o074304]);
    cpu.set_reg(1, 0x80ff);
    cpu.set_reg(3, 0x0ff0);
    cpu.set_reg(4, 0x00ff);
    cpu.set_psw(C | V);
    cpu.step(&mut bus);
    assert_eq!(cpu.reg(1), 0xff80);
    assert_eq!(cpu.psw() & 15, N);
    cpu.step(&mut bus);
    assert_eq!(cpu.reg(2), 0xffff);
    assert_eq!(cpu.psw() & 15, N);
    cpu.set_psw(C);
    cpu.step(&mut bus);
    assert_eq!(cpu.reg(4), 0x0f0f);
    assert_eq!(cpu.psw() & 15, C);
    // SXT with N clear: 0 and Z.
    let (mut cpu, mut bus) = machine(&[0o006702]);
    cpu.set_reg(2, 0x1234);
    cpu.step(&mut bus);
    assert_eq!((cpu.reg(2), cpu.psw() & 15), (0, Z));
}

#[test]
fn branches() {
    type Taken = fn(u8) -> bool;
    let branches: [(u16, Taken); 15] = [
        (0o000400, |_| true),
        (0o001000, |p| p & Z == 0),
        (0o001400, |p| p & Z != 0),
        (0o002000, |p| (p & N != 0) == (p & V != 0)),
        (0o002400, |p| (p & N != 0) != (p & V != 0)),
        (0o003000, |p| p & Z == 0 && (p & N != 0) == (p & V != 0)),
        (0o003400, |p| p & Z != 0 || (p & N != 0) != (p & V != 0)),
        (0o100000, |p| p & N == 0),
        (0o100400, |p| p & N != 0),
        (0o101000, |p| p & (C | Z) == 0),
        (0o101400, |p| p & (C | Z) != 0),
        (0o102000, |p| p & V == 0),
        (0o102400, |p| p & V != 0),
        (0o103000, |p| p & C == 0),
        (0o103400, |p| p & C != 0),
    ];
    for (op, taken) in branches {
        for psw in 0..16u8 {
            // Bxx +3 words; then -2 words.
            let (mut cpu, mut bus) = machine(&[op | 3]);
            cpu.set_psw(psw);
            assert_eq!(cpu.step(&mut bus), 12);
            let expected = if taken(psw) { 0o1010 } else { 0o1002 };
            assert_eq!(cpu.reg(PC), expected, "{op:o} {psw:o}");
            let (mut cpu, mut bus) = machine(&[op | 0o376]);
            cpu.set_psw(psw);
            cpu.step(&mut bus);
            let expected = if taken(psw) { 0o776 } else { 0o1002 };
            assert_eq!(cpu.reg(PC), expected);
        }
    }
}

#[test]
fn subroutines_jumps_and_sob() {
    // JSR PC,@#1100; HALT … at 1100: MOV #3,R0; loop: INC R1; SOB R0,loop; RTS PC
    let (mut cpu, mut bus) = machine(&[0o004737, 0o001100]);
    bus.load(0o1100, &[0o012700, 3, 0o005201, 0o077002, 0o000207]);
    cpu.step(&mut bus);
    assert_eq!(cpu.reg(PC), 0o1100);
    assert_eq!(bus.word(0o774), 0o1004);
    run(&mut cpu, &mut bus, 1 + 2 * 3);
    assert_eq!(cpu.reg(1), 3);
    assert_eq!(cpu.reg(0), 0);
    cpu.step(&mut bus);
    assert_eq!(cpu.reg(PC), 0o1004);
    assert_eq!(cpu.reg(SP), 0o776);
    // JSR R5,(R2): the old R5 pushed, R5 the return address.
    let (mut cpu, mut bus) = machine(&[0o004512]);
    cpu.set_reg(2, 0o3000);
    cpu.set_reg(5, 0o1234);
    cpu.step(&mut bus);
    assert_eq!((cpu.reg(PC), cpu.reg(5)), (0o3000, 0o1002));
    assert_eq!(bus.word(0o774), 0o1234);
    // JMP (R3)+ and JMP @#addr.
    let (mut cpu, mut bus) = machine(&[0o000123]);
    cpu.set_reg(3, 0o2000);
    cpu.step(&mut bus);
    assert_eq!((cpu.reg(PC), cpu.reg(3)), (0o2000, 0o2002));
}

#[test]
fn traps_and_returns() {
    // EMT 5; TRAP 7; BPT; IOT; MUL (illegal on the T-11); JMP R0 (trap to 4)
    for (op, vector) in [
        (0o104005u16, 0o30u16),
        (0o104407, 0o34),
        (0o000003, 0o14),
        (0o000004, 0o20),
        (0o070102, 0o10),
        (0o000100, 0o04),
        (0o106500, 0o10),
        (0o170000, 0o10),
        (0o006400, 0o10),
    ] {
        let (mut cpu, mut bus) = machine(&[op]);
        bus.set_word(vector, 0o4000);
        bus.set_word(vector + 2, 0o345);
        cpu.set_psw(N | C);
        assert_eq!(cpu.step(&mut bus), 48, "{op:o}");
        assert_eq!(cpu.reg(PC), 0o4000);
        assert_eq!(cpu.psw(), 0o345);
        assert_eq!(bus.word(0o772), 0o1002);
        assert_eq!(bus.word(0o774), u16::from(N | C));
        // RTI back.
        bus.set_word(0o4000, 0o000002);
        assert_eq!(cpu.step(&mut bus), 24);
        assert_eq!((cpu.reg(PC), cpu.psw()), (0o1002, N | C));
    }
    // HALT on the T-11: to the start address + 4, priority 7.
    let (mut cpu, mut bus) = machine(&[0o000000]);
    cpu.step(&mut bus);
    assert_eq!((cpu.reg(PC), cpu.psw()), (0o1004, 0o340));
    // RESET pulses the devices; MFPT gives 4 in R0's low byte.
    let (mut cpu, mut bus) = machine(&[0o000005, 0o000007]);
    cpu.set_reg(0, 0xab00);
    assert_eq!(cpu.step(&mut bus), 110);
    cpu.step(&mut bus);
    assert_eq!(bus.resets, 1);
    assert_eq!(cpu.reg(0), 0xab04);
}

#[test]
fn processor_status_instructions() {
    // SEC; SEN; CLC; MFPS R1; MTPS #0347; MFPS (R2); NOP (CCC 0)
    let (mut cpu, mut bus) = machine(&[
        0o000261, 0o000270, 0o000241, 0o106701, 0o106427, 0o000357, 0o106712, 0o000240,
    ]);
    cpu.set_reg(2, 0o2001);
    cpu.set_psw(0);
    run(&mut cpu, &mut bus, 3);
    assert_eq!(cpu.psw(), N);
    cpu.step(&mut bus);
    assert_eq!(cpu.reg(1), 0o10);
    // MTPS keeps the T bit and sets the rest.
    cpu.set_psw(0x10); // the trace bit
    cpu.step(&mut bus);
    assert_eq!(cpu.psw(), 0o377);
    cpu.step(&mut bus);
    assert_eq!(bus.memory[0o2001], 0o377);
    assert_eq!(cpu.step(&mut bus), 18);
}

#[test]
fn interrupts_by_priority() {
    // NOP; MTPS #0; NOP; NOP — the handler at 0o3000: RTI
    let (mut cpu, mut bus) = machine(&[0o000240, 0o106427, 0, 0o000240, 0o000240]);
    bus.set_word(0o100, 0o3000);
    bus.set_word(0o102, 0o340);
    bus.set_word(0o3000, 0o000002);
    cpu.set_psw(0o340);
    // Code 11 (CP0, CP1, CP3): priority 6, vector 0100; masked at priority 7.
    cpu.hold_cp(0b1011);
    cpu.step(&mut bus);
    assert_eq!(cpu.reg(PC), 0o1002);
    cpu.step(&mut bus);
    assert_eq!(cpu.psw(), 0);
    assert_eq!(cpu.step(&mut bus), 114);
    assert_eq!(cpu.reg(PC), 0o3000);
    assert_eq!(cpu.psw(), 0o340);
    assert_eq!(cpu.cp(), 0, "held lines drop when acknowledged");
    assert_eq!(bus.acks, [11]);
    cpu.step(&mut bus);
    assert_eq!((cpu.reg(PC), cpu.psw()), (0o1006, 0));
    // A level code stays: it comes again after RTI (priority 4 at vector 070).
    let (mut cpu, mut bus) = machine(&[0o000240]);
    bus.set_word(0o70, 0o3000);
    bus.set_word(0o72, 0o200);
    bus.set_word(0o3000, 0o000002);
    cpu.set_cp(1);
    cpu.step(&mut bus);
    assert_eq!(cpu.reg(PC), 0o3000);
    cpu.step(&mut bus);
    cpu.step(&mut bus);
    assert_eq!(cpu.reg(PC), 0o3000);
    // A device's vector.
    let (mut cpu, mut bus) = machine(&[0o000240]);
    bus.vector = Some(0o330);
    bus.set_word(0o330, 0o3100);
    cpu.hold_cp(15);
    cpu.step(&mut bus);
    assert_eq!(cpu.reg(PC), 0o3100);
}

#[test]
fn wait_until_an_interrupt() {
    // WAIT; INC R0
    let (mut cpu, mut bus) = machine(&[0o000001, 0o005200]);
    bus.set_word(0o120, 0o3000);
    bus.set_word(0o3000, 0o000002);
    cpu.step(&mut bus);
    run(&mut cpu, &mut bus, 10);
    assert!(cpu.waiting());
    assert_eq!(cpu.reg(0), 0);
    cpu.hold_cp(7);
    run(&mut cpu, &mut bus, 3);
    assert!(!cpu.waiting());
    assert_eq!(cpu.reg(0), 1);
}

#[test]
fn a_bus_error_traps_to_4() {
    // MOV R0,@#177760; INC R1
    let (mut cpu, mut bus) = machine(&[0o010037, 0o177760, 0o005201]);
    bus.set_word(0o4, 0o3000);
    bus.set_word(0o6, 0o340);
    cpu.step(&mut bus);
    assert_eq!(cpu.reg(PC), 0o1004);
    assert_eq!(cpu.step(&mut bus), 114);
    assert_eq!(cpu.reg(PC), 0o3000);
    assert_eq!(bus.word(0o772), 0o1004);
}

#[test]
fn t11_bus_cycles_of_mov_and_clr() {
    // MOV and CLR read their destination first (no change seen here but the cycles).
    let (mut cpu, mut bus) = machine(&[0o010112, 0o005012, 0o105012]);
    cpu.set_reg(1, 0o1234);
    cpu.set_reg(2, 0o2000);
    bus.set_word(0o2000, 0xffff);
    assert_eq!(cpu.step(&mut bus), 21);
    assert_eq!(bus.word(0o2000), 0o1234);
    assert_eq!(cpu.step(&mut bus), 21);
    assert_eq!(bus.word(0o2000), 0);
    assert_eq!(cpu.psw() & 15, Z);
    bus.set_word(0o2000, 0xffff);
    cpu.step(&mut bus);
    assert_eq!(bus.word(0o2000), 0xff00);
}

#[test]
fn cycle_counts() {
    let cases: &[(&[u16], u32)] = &[
        (&[0o010102], 12),       // MOV R1,R2
        (&[0o011102], 18),       // MOV (R1),R2
        (&[0o012700, 5], 18),    // MOV #5,R0
        (&[0o016162, 2, 4], 45), // MOV 2(R1),4(R2)
        (&[0o017172, 2, 4], 57), // MOV @2(R1),@4(R2)
        (&[0o020102], 12),       // CMP R1,R2
        (&[0o021112], 24),       // CMP (R1),(R2)
        (&[0o061112], 27),       // ADD (R1),(R2)
        (&[0o005201], 12),       // INC R1
        (&[0o005211], 21),       // INC (R1)
        (&[0o005711], 18),       // TST (R1)
        (&[0o005771, 2], 33),    // TST @2(R1)
        (&[0o000111], 15),       // JMP (R1)
        (&[0o004711], 27),       // JSR PC,(R1)
        (&[0o000400], 12),       // BR .+2
        (&[0o077101], 18),       // SOB R1
        (&[0o000207], 21),       // RTS PC
        (&[0o106401], 24),       // MTPS R1
        (&[0o106711], 21),       // MFPS (R1)
        (&[0o000300], 12),       // SWAB R0
        (&[0o104000], 48),       // EMT
    ];
    for &(code, cycles) in cases {
        let (mut cpu, mut bus) = machine(code);
        cpu.set_reg(1, 0o2000);
        cpu.set_reg(2, 0o2002);
        bus.set_word(0o2002, 0o2004);
        bus.set_word(0o2006, 0o2010);
        assert_eq!(cpu.step(&mut bus), cycles, "{:o}", code[0]);
    }
}

#[test]
fn program_multiply_by_shifts() {
    // R0 × R1 into R2 by shifts and adds:
    // CLR R2; MOV #16,R3; loop: ASL R2; ASL R1; BCC skip; ADD R0,R2; skip: SOB R3,loop; HALT
    let (mut cpu, mut bus) = machine(&[
        0o005002, 0o012703, 16, 0o006302, 0o006301, 0o103001, 0o060002, 0o077305, 0o000000,
    ]);
    cpu.set_reg(0, 123);
    cpu.set_reg(1, 45);
    for _ in 0..200 {
        if cpu.reg(PC) == 0o1020 {
            break;
        }
        cpu.step(&mut bus);
    }
    assert_eq!(cpu.reg(PC), 0o1020);
    assert_eq!(cpu.reg(2), 123 * 45);
}

#[test]
fn program_string_copy() {
    // MOV #2000,R1; MOV #3000,R2; loop: MOVB (R1)+,(R2)+; BNE loop; HALT
    let (mut cpu, mut bus) = machine(&[
        0o012701, 0o2000, 0o012702, 0o3000, 0o112122, 0o001376, 0o000000,
    ]);
    let text = b"PDP-11\0";
    bus.memory[0o2000..0o2000 + text.len()].copy_from_slice(text);
    for _ in 0..100 {
        if cpu.reg(PC) == 0o1014 {
            break;
        }
        cpu.step(&mut bus);
    }
    assert_eq!(&bus.memory[0o3000..0o3000 + text.len()], text);
    assert_eq!(cpu.reg(2), 0o3000 + text.len() as u16);
}

#[test]
fn snapshots_by_clone() {
    let (mut cpu, mut bus) = machine(&[
        0o005002, 0o012703, 16, 0o006302, 0o006301, 0o103001, 0o060002, 0o077305, 0o000771,
    ]);
    cpu.set_reg(0, 123);
    cpu.set_reg(1, 45);
    run(&mut cpu, &mut bus, 10);
    let snapshot = cpu.clone();
    let memory = bus.memory.clone();
    run(&mut cpu, &mut bus, 500);
    let mut again = snapshot.clone();
    let mut bus2 = TestBus::new();
    bus2.memory = memory;
    run(&mut again, &mut bus2, 500);
    assert_eq!(again, cpu);
    assert_ne!(snapshot, cpu);
}

/// Instructions per second on this machine (`--ignored --nocapture`, in release).
#[test]
#[ignore = "a measure, read by hand"]
fn measure_speed() {
    let (mut cpu, mut bus) = machine(&[
        0o005002, 0o012703, 16, 0o006302, 0o006301, 0o103001, 0o060002, 0o077305, 0o000771,
    ]);
    cpu.set_reg(0, 123);
    cpu.set_reg(1, 45);
    measure("T-11", &mut cpu, &mut bus);
}
