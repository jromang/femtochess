mod conformance;
mod cycles;
mod differential;
mod flags;

use super::*;

/// A bus access, as the test bus logs it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Access {
    Fetch(u16),
    Arg(u16),
    Read(u16),
    Write(u16, u8),
    DummyRead(u16),
    DummyWrite(u16, u8),
}

/// 64 KB of memory, its accesses logged when `logging`.
#[derive(Clone, Debug)]
struct TestBus {
    mem: Vec<u8>,
    log: Vec<Access>,
    logging: bool,
}

impl TestBus {
    fn new() -> TestBus {
        TestBus {
            mem: vec![0; 0x1_0000],
            log: Vec::new(),
            logging: true,
        }
    }

    fn load(&mut self, address: u16, bytes: &[u8]) {
        let at = usize::from(address);
        self.mem[at..at + bytes.len()].copy_from_slice(bytes);
    }

    fn set_vector(&mut self, vector: u16, address: u16) {
        self.load(vector, &address.to_le_bytes());
    }

    fn byte(&self, address: u16) -> u8 {
        self.mem[usize::from(address)]
    }

    fn take_log(&mut self) -> Vec<Access> {
        std::mem::take(&mut self.log)
    }

    fn note(&mut self, access: Access) {
        if self.logging {
            self.log.push(access);
        }
    }
}

impl Bus for TestBus {
    fn read(&mut self, address: u16) -> u8 {
        self.note(Access::Read(address));
        self.mem[usize::from(address)]
    }

    fn write(&mut self, address: u16, value: u8) {
        self.note(Access::Write(address, value));
        self.mem[usize::from(address)] = value;
    }

    fn fetch(&mut self, address: u16) -> u8 {
        self.note(Access::Fetch(address));
        self.mem[usize::from(address)]
    }

    fn fetch_arg(&mut self, address: u16) -> u8 {
        self.note(Access::Arg(address));
        self.mem[usize::from(address)]
    }

    fn dummy_read(&mut self, address: u16) {
        self.note(Access::DummyRead(address));
    }

    fn dummy_write(&mut self, address: u16, value: u8) {
        self.note(Access::DummyWrite(address, value));
    }
}

const START: u16 = 0x0200;
const IRQ_HANDLER: u16 = 0x0800;
const NMI_HANDLER: u16 = 0x0900;

/// A CPU of model `M` reset into `program` at [`START`], the interrupt vectors set.
fn boot<M: Model>(program: &[u8]) -> (Cpu<M>, TestBus) {
    let mut bus = TestBus::new();
    bus.load(START, program);
    bus.set_vector(VECTOR_RESET, START);
    bus.set_vector(VECTOR_IRQ, IRQ_HANDLER);
    bus.set_vector(VECTOR_NMI, NMI_HANDLER);
    let mut cpu = Cpu::<M>::new();
    cpu.reset(&mut bus);
    bus.take_log();
    (cpu, bus)
}

/// Runs `steps` steps; their cycles.
fn run<M: Model>(cpu: &mut Cpu<M>, bus: &mut TestBus, steps: usize) -> Vec<u32> {
    (0..steps).map(|_| cpu.step(bus)).collect()
}

fn hex(digit: u8) -> u32 {
    char::from(digit).to_digit(16).unwrap_or(99)
}

#[test]
fn the_status_register_reads_and_writes_every_flag() {
    let mut cpu = Cpu::<M6502>::new();
    for p in 0..=255u8 {
        cpu.set_p(p);
        assert_eq!(cpu.p(), p | 0x30);
    }
}

/// A seed of its own for each model.
fn model_seed<M: Model>(seed: u64) -> u64 {
    M::NAME
        .bytes()
        .fold(seed, |h, b| h.wrapping_mul(31).wrapping_add(u64::from(b)))
}

/// A small random generator (SplitMix64) for the random programs.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    fn byte(&mut self) -> u8 {
        self.next() as u8
    }
}

// ---- Addressing ----

#[test]
fn zero_page_indexes_and_pointers_wrap_in_page_zero() {
    // LDA $F0,X with X = $20 reads $10; LDX $F8,Y wraps too; LDA ($FF,X) takes its pointer
    // from $FF and $00; LDA ($FF),Y too; the CMOS's LDA ($FF) as well.
    let program = [
        0xa2, 0x20, // LDX #$20
        0xb5, 0xf0, // LDA $F0,X
        0xa0, 0x18, // LDY #$18
        0xb6, 0xf8, // LDX $F8,Y
        0xa2, 0x00, // LDX #0
        0xa1, 0xff, // LDA ($FF,X)
        0xa0, 0x01, // LDY #1
        0xb1, 0xff, // LDA ($FF),Y
        0xb2, 0xff, // LDA ($FF) (CMOS)
    ];
    fn check<M: Model>(program: &[u8]) {
        let (mut cpu, mut bus) = boot::<M>(program);
        bus.mem[0x10] = 0x11;
        bus.mem[0xff] = 0x34;
        bus.mem[0x00] = 0x12;
        bus.mem[0x1234] = 0x77;
        bus.mem[0x1235] = 0x88;
        let cycles = run(&mut cpu, &mut bus, 2);
        assert_eq!((cpu.a, cycles[1]), (0x11, 4));
        run(&mut cpu, &mut bus, 2);
        assert_eq!(cpu.x, 0x11);
        let cycles = run(&mut cpu, &mut bus, 2);
        assert_eq!((cpu.a, cycles[1]), (0x77, 6));
        let cycles = run(&mut cpu, &mut bus, 2);
        assert_eq!((cpu.a, cycles[1]), (0x88, 5));
        if M::CMOS {
            cpu.a = 0;
            let cycles = run(&mut cpu, &mut bus, 1);
            assert_eq!((cpu.a, cycles[0]), (0x77, 5));
        }
    }
    check::<M6502>(&program);
    check::<R65c02>(&program);
    check::<W65c02s>(&program);
}

#[test]
fn indexed_reads_take_a_cycle_more_across_a_page() {
    let program = [
        0xa2, 0x20, // LDX #$20
        0xbd, 0xe0, 0x12, // LDA $12E0,X: $1300, crossed
        0xbd, 0x00, 0x12, // LDA $1200,X: not crossed
        0x9d, 0x00, 0x12, // STA $1200,X: a store always takes 5
        0xa0, 0x10, // LDY #$10
        0xb1, 0x40, // LDA ($40),Y: $12F0 + $10, crossed
    ];
    fn check<M: Model>(program: &[u8]) {
        let (mut cpu, mut bus) = boot::<M>(program);
        bus.mem[0x1300] = 0x13;
        bus.mem[0x1220] = 0x12;
        bus.load(0x40, &[0xf0, 0x12]);
        let cycles = run(&mut cpu, &mut bus, 6);
        assert_eq!(cycles, [2, 5, 4, 5, 2, 6], "{}", M::NAME);
        assert_eq!((cpu.a, bus.byte(0x1220)), (0x13, 0x12));
    }
    check::<M6502>(&program);
    check::<G65sc02>(&program);
    check::<W65c02s>(&program);
}

#[test]
fn jmp_indirect_takes_its_high_byte_from_the_same_page_on_the_nmos_only() {
    // JMP ($12FF): the NMOS reads the high byte at $1200, the CMOS at $1300 (a cycle more).
    fn check<M: Model>() -> (u16, u32) {
        let (mut cpu, mut bus) = boot::<M>(&[0x6c, 0xff, 0x12]);
        bus.mem[0x12ff] = 0x34;
        bus.mem[0x1200] = 0x56;
        bus.mem[0x1300] = 0x78;
        let cycles = cpu.step(&mut bus);
        (cpu.pc, cycles)
    }
    assert_eq!(check::<M6502>(), (0x5634, 5));
    assert_eq!(check::<G65sc02>(), (0x7834, 6));
    assert_eq!(check::<W65c02s>(), (0x7834, 6));
}

#[test]
fn the_6504_puts_13_address_lines_on_the_bus() {
    // Its reset vector at $1FFC; STA $E123 writes at $0123; JMP $C000 runs from $0000 with
    // the program counter at $C000.
    let mut bus = TestBus::new();
    bus.set_vector(0x1ffc, 0xe200);
    bus.load(0x0200, &[0xa9, 0x5a, 0x8d, 0x23, 0xe1, 0x4c, 0x00, 0xc0]);
    bus.load(0x0000, &[0xe8]);
    let mut cpu = Cpu::<M6504>::new();
    cpu.reset(&mut bus);
    assert_eq!(cpu.pc, 0xe200);
    run(&mut cpu, &mut bus, 4);
    assert_eq!(bus.byte(0x0123), 0x5a);
    assert_eq!(cpu.pc, 0xc001);
    assert!(bus.log.iter().all(|a| match *a {
        Access::Fetch(x) | Access::Arg(x) | Access::Read(x) | Access::DummyRead(x) => x < 0x2000,
        Access::Write(x, _) | Access::DummyWrite(x, _) => x < 0x2000,
    }));
}

#[test]
fn the_dummy_accesses_are_mames() {
    use Access::*;
    // INC $1234: the NMOS writes the byte back unchanged first, the CMOS reads it again.
    let (mut cpu, mut bus) = boot::<M6502>(&[0xee, 0x34, 0x12]);
    bus.mem[0x1234] = 9;
    cpu.step(&mut bus);
    assert_eq!(
        bus.take_log(),
        [
            Fetch(0x200),
            Arg(0x201),
            Arg(0x202),
            Read(0x1234),
            DummyWrite(0x1234, 9),
            Write(0x1234, 10)
        ]
    );
    let (mut cpu, mut bus) = boot::<R65c02>(&[0xee, 0x34, 0x12]);
    cpu.step(&mut bus);
    assert_eq!(
        bus.take_log(),
        [
            Fetch(0x200),
            Arg(0x201),
            Arg(0x202),
            Read(0x1234),
            DummyRead(0x1234),
            Write(0x1234, 1)
        ]
    );
    // STA $12F0,X with X = $20: first a read at $1210 (the high byte not yet carried); the
    // W65C02S reads its last operand byte again instead.
    let program = [0xa2, 0x20, 0x9d, 0xf0, 0x12];
    let (mut cpu, mut bus) = boot::<M6502>(&program);
    run(&mut cpu, &mut bus, 2);
    assert_eq!(bus.log[5..], [DummyRead(0x1210), Write(0x1310, 0)]);
    let (mut cpu, mut bus) = boot::<W65c02s>(&program);
    run(&mut cpu, &mut bus, 2);
    assert_eq!(bus.log[5..], [DummyRead(0x0204), Write(0x1310, 0)]);
    // A branch taken across a page: the next opcode, then the target in the old page.
    let (mut cpu, mut bus) = boot::<M6502>(&[]);
    bus.load(0x02f0, &[0x18, 0x90, 0x20]);
    cpu.pc = 0x02f0;
    run(&mut cpu, &mut bus, 2);
    assert_eq!(
        bus.log[2..],
        [Fetch(0x2f1), Arg(0x2f2), DummyRead(0x2f3), DummyRead(0x213)]
    );
    assert_eq!(cpu.pc, 0x0313);
    // An implied instruction reads the next byte; a pull reads the stack first.
    let (mut cpu, mut bus) = boot::<M6502>(&[0x68]);
    cpu.step(&mut bus);
    assert_eq!(
        bus.take_log(),
        [
            Fetch(0x200),
            DummyRead(0x201),
            DummyRead(0x1fd),
            Read(0x1fe)
        ]
    );
}

// ---- Interrupts ----

#[test]
fn an_irq_waits_for_the_i_flag_and_takes_7_cycles() {
    // SEI masked by the reset; CLI then lets one more instruction run (MAME's delay).
    let program = [0xea, 0x58, 0xe8, 0xe8, 0xe8];
    fn check<M: Model>(program: &[u8]) {
        let (mut cpu, mut bus) = boot::<M>(program);
        cpu.set_irq(true);
        assert_eq!(run(&mut cpu, &mut bus, 3), [2, 2, 2]);
        assert_eq!((cpu.pc, cpu.x), (0x0203, 0x81));
        assert_eq!(cpu.step(&mut bus), 7);
        assert_eq!(cpu.pc, IRQ_HANDLER);
        // The return address, the flags with B clear and I clear, I now set.
        assert_eq!(bus.byte(0x01fd), 0x02);
        assert_eq!(bus.byte(0x01fc), 0x03);
        assert_eq!(bus.byte(0x01fb) & (FLAG_B | FLAG_I), 0);
        assert_eq!(cpu.p() & FLAG_I, FLAG_I);
        assert_eq!(cpu.s, 0xfa);
    }
    check::<M6502>(&program);
    check::<G65sc02>(&program);
    check::<W65c02s>(&program);
}

#[test]
fn sei_lets_a_pending_irq_in_with_i_set_in_the_pushed_flags() {
    // The line rises while SEI runs: the interrupt is looked at with I as it was.
    let (mut cpu, mut bus) = boot::<M6502>(&[0x58, 0xea, 0x78, 0xea]);
    run(&mut cpu, &mut bus, 3);
    cpu.set_irq(true);
    assert_eq!(cpu.step(&mut bus), 7);
    assert_eq!(cpu.pc, IRQ_HANDLER);
    assert_eq!(bus.byte(0x01fb) & FLAG_I, FLAG_I);
}

#[test]
fn rti_unmasks_at_once_and_plp_one_instruction_late() {
    // RTI to flags with I clear: the IRQ is taken before the next instruction.
    let (mut cpu, mut bus) = boot::<M6502>(&[0xea]);
    bus.load(IRQ_HANDLER, &[0x40]);
    cpu.pc = IRQ_HANDLER;
    cpu.s = 0xfa;
    bus.load(0x01fb, &[0x30, 0x00, 0x02]);
    cpu.set_irq(true);
    assert_eq!(cpu.step(&mut bus), 6);
    assert_eq!(cpu.pc, START);
    assert_eq!(cpu.step(&mut bus), 7);
    assert_eq!(cpu.pc, IRQ_HANDLER);
    // PLP clearing I: one more instruction first.
    let (mut cpu, mut bus) = boot::<R65c02>(&[0xa9, 0x00, 0x48, 0x28, 0xe8, 0xe8]);
    run(&mut cpu, &mut bus, 2);
    cpu.set_irq(true);
    assert_eq!(run(&mut cpu, &mut bus, 2), [4, 2]);
    assert_eq!(cpu.x, 0x81);
    assert_eq!(cpu.step(&mut bus), 7);
    assert_eq!(cpu.pc, IRQ_HANDLER);
}

#[test]
fn the_nmi_is_an_edge_and_goes_first() {
    let (mut cpu, mut bus) = boot::<M6502>(&[0x58, 0xea, 0xea, 0xea]);
    bus.load(NMI_HANDLER, &[0xea, 0xea, 0xea, 0xea]);
    cpu.step(&mut bus);
    cpu.set_irq(true);
    cpu.set_nmi(true);
    // CLI's delay is the IRQ's only; the NMI goes first.
    assert_eq!(cpu.step(&mut bus), 7);
    assert_eq!(cpu.pc, NMI_HANDLER);
    assert_eq!(cpu.p() & FLAG_I, FLAG_I);
    // Held, it is not taken again.
    cpu.set_irq(false);
    cpu.set_nmi(true);
    assert_eq!(run(&mut cpu, &mut bus, 2), [2, 2]);
    // A new edge is.
    cpu.set_nmi(false);
    cpu.set_nmi(true);
    assert_eq!(cpu.step(&mut bus), 7);
    assert_eq!(cpu.pc, NMI_HANDLER);
}

#[test]
fn a_held_irq_falls_when_taken() {
    let (mut cpu, mut bus) = boot::<M6502>(&[0x58, 0xea, 0xea]);
    bus.load(IRQ_HANDLER, &[0x40]);
    cpu.hold_irq();
    assert_eq!(run(&mut cpu, &mut bus, 3), [2, 2, 7]);
    assert!(!cpu.irq());
    assert_eq!(run(&mut cpu, &mut bus, 2), [6, 2]);
    assert_eq!(cpu.pc, 0x0203);
}

#[test]
fn brk_pushes_b_and_skips_its_padding_byte_and_the_cmos_clears_d() {
    fn check<M: Model>() -> (u8, u8) {
        let (mut cpu, mut bus) = boot::<M>(&[0xf8, 0x00, 0xff, 0xea]);
        bus.load(IRQ_HANDLER, &[0x40]);
        assert_eq!(run(&mut cpu, &mut bus, 2), [2, 7]);
        assert_eq!(cpu.pc, IRQ_HANDLER);
        assert_eq!((bus.byte(0x01fd), bus.byte(0x01fc)), (0x02, 0x03));
        let pushed = bus.byte(0x01fb);
        let p = cpu.p();
        assert_eq!(run(&mut cpu, &mut bus, 1), [6]);
        assert_eq!(cpu.pc, 0x0203);
        (pushed, p)
    }
    let (pushed, p) = check::<M6502>();
    assert_eq!(pushed & (FLAG_B | FLAG_D), FLAG_B | FLAG_D);
    assert_eq!(p & (FLAG_I | FLAG_D), FLAG_I | FLAG_D);
    let (pushed, p) = check::<R65c02>();
    assert_eq!(pushed & (FLAG_B | FLAG_D), FLAG_B | FLAG_D);
    assert_eq!(p & (FLAG_I | FLAG_D), FLAG_I);
}

#[test]
fn an_interrupt_clears_d_on_the_cmos_only() {
    fn check<M: Model>() -> u8 {
        let (mut cpu, mut bus) = boot::<M>(&[0xf8, 0x58, 0xea, 0xea]);
        run(&mut cpu, &mut bus, 3);
        cpu.set_irq(true);
        assert_eq!(cpu.step(&mut bus), 7);
        cpu.p() & FLAG_D
    }
    assert_eq!(check::<M6502>(), FLAG_D);
    assert_eq!(check::<G65sc02>(), 0);
    assert_eq!(check::<W65c02s>(), 0);
}

#[test]
fn wai_waits_for_a_line_masked_or_not() {
    fn check<M: Model>() {
        // Masked: the line ends the wait, the program goes on.
        let (mut cpu, mut bus) = boot::<M>(&[0xcb, 0xe8, 0x58, 0xcb, 0xe8]);
        assert_eq!(cpu.step(&mut bus), 3);
        assert_eq!(cpu.state(), State::Waiting);
        assert_eq!(run(&mut cpu, &mut bus, 3), [1, 1, 1]);
        let before = cpu.cycles();
        cpu.idle(100);
        assert_eq!(cpu.cycles(), before + 100);
        cpu.set_irq(true);
        assert_eq!(cpu.step(&mut bus), 2);
        assert_eq!((cpu.state(), cpu.x), (State::Running, 0x81));
        // Unmasked: the interrupt is taken.
        cpu.set_irq(false);
        run(&mut cpu, &mut bus, 2);
        assert_eq!(cpu.state(), State::Waiting);
        cpu.set_irq(true);
        assert_eq!(cpu.step(&mut bus), 7);
        assert_eq!(cpu.pc, IRQ_HANDLER);
        // An NMI ends it too.
        let (mut cpu, mut bus) = boot::<M>(&[0xcb, 0xe8]);
        run(&mut cpu, &mut bus, 2);
        cpu.set_nmi(true);
        assert_eq!(cpu.step(&mut bus), 7);
        assert_eq!(cpu.pc, NMI_HANDLER);
    }
    check::<R65c02>();
    check::<W65c02s>();
    // MAME's W65C02 and G65SC02 run $CB as a NOP of one cycle.
    let (mut cpu, mut bus) = boot::<G65sc02>(&[0xcb, 0xdb, 0xe8]);
    assert_eq!(run(&mut cpu, &mut bus, 3), [1, 1, 2]);
    assert_eq!(cpu.state(), State::Running);
}

#[test]
fn stp_and_kil_halt_until_a_reset() {
    let (mut cpu, mut bus) = boot::<W65c02s>(&[0xdb, 0xe8]);
    assert_eq!(cpu.step(&mut bus), 1);
    cpu.set_irq(true);
    cpu.set_nmi(true);
    assert_eq!(run(&mut cpu, &mut bus, 3), [1, 1, 1]);
    assert_eq!((cpu.state(), cpu.pc), (State::Stopped, 0x0201));
    cpu.reset(&mut bus);
    assert_eq!((cpu.state(), cpu.pc), (State::Running, START));
    let (mut cpu, mut bus) = boot::<M6502>(&[0x02, 0xe8]);
    assert_eq!(cpu.step(&mut bus), 5);
    assert_eq!(run(&mut cpu, &mut bus, 2), [1, 1]);
    assert_eq!(cpu.state(), State::Jammed);
    cpu.reset(&mut bus);
    assert_eq!(cpu.state(), State::Running);
}

#[test]
fn the_so_pin_sets_v_on_its_rising_edge() {
    let (mut cpu, mut bus) = boot::<M6502>(&[0xb8, 0xea]);
    cpu.set_so(true);
    assert_eq!(cpu.p() & FLAG_V, FLAG_V);
    cpu.step(&mut bus);
    cpu.set_so(true);
    assert_eq!(cpu.p() & FLAG_V, 0);
    cpu.set_so(false);
    cpu.set_so(true);
    assert_eq!(cpu.p() & FLAG_V, FLAG_V);
}

// ---- Reset, snapshots ----

#[test]
fn the_reset_takes_7_cycles_and_sets_i_and_the_cmos_clears_d() {
    fn check<M: Model>() -> Cpu<M> {
        let mut bus = TestBus::new();
        bus.set_vector(VECTOR_RESET, 0x1234);
        let mut cpu = Cpu::<M>::new();
        assert_eq!((cpu.a, cpu.x, cpu.y, cpu.s, cpu.p()), (0, 0x80, 0, 0, 0x36));
        cpu.set_p(0x38);
        cpu.set_nmi(true);
        cpu.reset(&mut bus);
        assert_eq!(bus.take_log().len(), 7);
        assert_eq!((cpu.pc, cpu.s, cpu.cycles()), (0x1234, 0xfd, 7));
        assert!(!cpu.nmi_pending());
        cpu
    }
    assert_eq!(check::<M6502>().p(), 0x3c);
    assert_eq!(check::<R65c02>().p(), 0x34);
}

#[test]
fn a_clone_is_a_snapshot() {
    let mut rng = Rng(2026);
    let mut bus = TestBus::new();
    bus.logging = false;
    for byte in &mut bus.mem {
        *byte = rng.byte();
    }
    bus.set_vector(VECTOR_RESET, START);
    let mut cpu = Cpu::<R65c02>::new();
    cpu.reset(&mut bus);
    let mut taken = Vec::new();
    for i in 0..5000 {
        if i % 1000 == 0 {
            taken.push((cpu.clone(), bus.clone()));
        }
        cpu.set_irq(i % 300 < 20);
        cpu.step(&mut bus);
    }
    let end = (cpu.clone(), bus.mem.clone());
    // Each snapshot, run again with the same lines, ends in the same state.
    for (n, (mut cpu, mut bus)) in taken.into_iter().enumerate() {
        for i in n * 1000..5000 {
            cpu.set_irq(i % 300 < 20);
            cpu.step(&mut bus);
        }
        assert_eq!(cpu, end.0);
        assert_eq!(bus.mem, end.1);
    }
    // Equality is on the flags as they read, however they were set.
    let mut a = Cpu::<M6502>::new();
    let mut b = Cpu::<M6502>::new();
    a.set_p(0x30);
    b.set_p(0x30);
    a.n = 0x12;
    a.z = 0x34;
    assert_eq!(a, b);
}
