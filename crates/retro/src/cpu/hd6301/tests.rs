mod conformance;
mod instructions;
mod interrupts;
mod peripherals;

use super::peripherals::{RE, TE};
use super::*;

/// What the tests read and set, and no machine does.
impl Cpu {
    /// The internal RAM, from its first address ([`Variant::ram`]).
    fn ram(&self) -> &[u8] {
        &self.ram[..self.variant.ram().1]
    }

    fn variant(&self) -> Variant {
        self.variant
    }

    /// Whether the CPU waits for an interrupt, after WAI or SLP.
    fn waiting(&self) -> bool {
        self.run != Run::Running
    }

    fn ram_mut(&mut self) -> &mut [u8] {
        let size = self.variant.ram().1;
        &mut self.ram[..size]
    }

    /// The output latch of `port` (1 to 7).
    fn port_latch(&self, port: u8) -> u8 {
        self.latch[usize::from(port.clamp(1, 7) - 1)]
    }

    /// The data direction of `port` (1 to 7): a set bit is an output.
    fn port_ddr(&self, port: u8) -> u8 {
        self.ddr[usize::from(port.clamp(1, 7) - 1)]
    }

    /// The IRQ1 input, active when `true` (the X and Y parts take it only once their RAM control
    /// register enables it).
    fn set_irq1(&mut self, level: bool) {
        self.irq1 = level;
        self.pending |= CHECK_IRQ;
    }

    /// The IRQ2 input of the X and Y parts, active when `true`, enabled by the RAM control
    /// register.
    fn set_irq2(&mut self, level: bool) {
        self.irq2 = level;
        self.pending |= CHECK_IRQ;
    }

    /// A rising edge of the NMI input.
    fn request_nmi(&mut self) {
        self.pending |= NMI_PENDING;
    }

    /// An edge of the input capture pin (TIN, P20) that latches the counter.
    fn capture(&mut self) {
        self.tcsr |= ICF;
        self.pending_tcsr |= ICF;
        self.icr = self.counter as u16;
        self.pending |= CHECK_IRQ;
    }

    /// The STBY pin: active, it stops the clock until a reset.
    fn set_standby(&mut self, level: bool) {
        if level {
            self.pending |= STANDBY;
        }
    }
}

const START: u16 = 0x1000;
/// The stack, in external memory.
const STACK: u16 = 0x0fff;
/// Where the interrupt handlers go.
const HANDLER: u16 = 0x1800;

const ALL: [Variant; 4] = [
    Variant::Hd6301V1,
    Variant::Hd6301X0,
    Variant::Hd6301Y0,
    Variant::Hd6303Y,
];

/// 64 KB of memory and the port pins.
#[derive(Clone, Debug)]
struct TestBus {
    mem: Vec<u8>,
    /// What the pins of each port read, by port number.
    pins: [u8; 8],
    outputs: Vec<(u8, u8)>,
    port_reads: Vec<u8>,
}

impl TestBus {
    fn new() -> TestBus {
        TestBus {
            mem: vec![0; 0x1_0000],
            pins: [0xff; 8],
            outputs: Vec::new(),
            port_reads: Vec::new(),
        }
    }

    fn load(&mut self, address: u16, bytes: &[u8]) {
        let at = usize::from(address);
        self.mem[at..at + bytes.len()].copy_from_slice(bytes);
    }

    fn set_vector(&mut self, vector: u16, address: u16) {
        self.load(vector, &address.to_be_bytes());
    }

    fn byte(&self, address: u16) -> u8 {
        self.mem[usize::from(address)]
    }

    fn word(&self, address: u16) -> u16 {
        u16::from_be_bytes([self.byte(address), self.byte(address.wrapping_add(1))])
    }
}

impl Bus for TestBus {
    fn read(&mut self, address: u16) -> u8 {
        self.mem[usize::from(address)]
    }

    fn write(&mut self, address: u16, value: u8) {
        self.mem[usize::from(address)] = value;
    }

    fn port_read(&mut self, port: u8) -> u8 {
        self.port_reads.push(port);
        self.pins[usize::from(port)]
    }

    fn port_write(&mut self, port: u8, value: u8) {
        self.outputs.push((port, value));
    }
}

/// A chip reset into `code` at START, its stack in external memory.
fn machine(variant: Variant, code: &[u8]) -> (Cpu, TestBus) {
    let mut bus = TestBus::new();
    bus.load(START, code);
    bus.set_vector(VECTOR_RESET, START);
    let mut cpu = Cpu::new(variant);
    cpu.reset(&mut bus);
    cpu.sp = STACK;
    (cpu, bus)
}

/// `code` followed by `BRA *`, and the address of that end.
fn ended(code: &[u8]) -> (Vec<u8>, u16) {
    let mut program = code.to_vec();
    program.extend([0x20, 0xfe]);
    (program, START + code.len() as u16)
}

#[test]
fn slices_match_steps_across_timer_events_and_register_accesses() {
    for code in [
        &[0x01, 0x20, 0xfd][..], // NOP, BRA
        &[0x01, 0x96, 0x09, 0x96, 0x0a, 0x97, 0x1d, 0x20, 0xf7],
        &[0x01, 0x96, 0x1d, 0x97, 0x0a, 0x20, 0xf9],
        &[0x0e, 0x01, 0x1a, 0x20, 0xfc], // CLI, NOP, SLP, BRA
    ] {
        let (mut original, mut bus) = machine(Variant::Hd6303Y, code);
        bus.set_vector(VECTOR_CMI, HANDLER);
        bus.load(HANDLER, &[0x86, T2E, 0x97, 0x1b, 0x3b]);
        original.tconr = 8;
        original.tcsr3 = T2E | ECMI | 4;
        original.t2cnt = 0xff;
        original.oc_at[0] = 45;
        original.set_next_event();
        original.rmcr = 0x20; // clock the serial pins from timer 2
        original.trcsr |= TE | RE;
        original.set_serial_pins(true);
        original.sci.t2_matches = 29;
        for budget in 1..=256 {
            let mut slow = original.clone();
            let mut fast = original.clone();
            let mut reference = bus.clone();
            let mut actual = bus.clone();
            let mut used = 0;
            let mut steps = Vec::new();
            while used < budget {
                steps.push(used);
                used += slow.step(&mut reference);
            }
            let mut marks = Vec::new();
            fast.run_slice(&mut actual, 0, budget, |_, now| marks.push(now));
            assert_eq!(marks, steps);
            assert_eq!(actual.outputs, reference.outputs);
            assert_eq!(actual.port_reads, reference.port_reads);
            assert_eq!(actual.mem, reference.mem);
            assert_eq!(fast.serial_clock(), slow.serial_clock());
            assert_eq!(fast.elapsed, 0);
            assert_eq!(
                (fast.pc, fast.cc, fast.a, fast.sp),
                (slow.pc, slow.cc, slow.a, slow.sp)
            );
            assert_eq!(fast.cycles(), slow.cycles());
            assert_eq!(
                (fast.counter, fast.tcsr, fast.pending),
                (slow.counter, slow.tcsr, slow.pending)
            );
            assert_eq!(
                (fast.t2cnt, fast.tcsr3, fast.tout3),
                (slow.t2cnt, slow.tcsr3, slow.tout3)
            );
        }
    }
}

#[test]
fn rom_polling_matches_single_steps_at_every_deadline() {
    for code in [
        &[0x96, 0x6a, 0x9a, 0x6e, 0x2a, 0xfa, 0][..],
        &[0x7b, 0x04, 0xa1, 0x27, 0xfb, 0],
        &[0x09, 0x26, 0xfd],
        &[0x96, 0x08, 0x27, 0xfc, 0], // peripheral, must fall back
    ] {
        let (mut original, mut bus) = machine(Variant::Hd6303Y, code);
        original.x = 8;
        original.pending &= !CHECK_IRQ;
        original.ram.fill(0);
        let mut covered = 0;
        for deadline in 1..=192 {
            let mut fast = original.clone();
            let mut slow = original.clone();
            let mut elapsed = fast.poll_rom(&mut bus, (u32::from(START), code), deadline);
            covered += elapsed;
            assert!(elapsed <= deadline);
            if code[1] == 8 {
                assert_eq!(elapsed, 0);
                continue;
            }
            while elapsed < deadline {
                elapsed += fast.step(&mut bus);
            }
            let mut wall = 0;
            while wall < deadline {
                wall += slow.step(&mut bus);
            }
            assert_eq!(
                (elapsed, fast.pc, fast.a, fast.x, fast.cc, fast.counter),
                (wall, slow.pc, slow.a, slow.x, slow.cc, slow.counter)
            );
        }
        if code[1] != 8 {
            assert!(covered > 0);
        }
        original.next_event = original.counter + 1;
        assert_eq!(
            original.poll_rom(&mut bus, (u32::from(START), code), 192),
            0
        );
    }
}

/// Steps until PC is `address`; returns the cycles it took.
fn run_to(cpu: &mut Cpu, bus: &mut TestBus, address: u16) -> u64 {
    let start = cpu.cycles();
    for _ in 0..1_000_000 {
        if cpu.pc == address && !cpu.waiting() {
            return cpu.cycles() - start;
        }
        cpu.step(bus);
    }
    panic!("never reached {address:04x}, at {:04x}", cpu.pc);
}

/// Runs `code` to its end on a new chip; returns the chip, the bus and the cycles.
fn run(variant: Variant, code: &[u8]) -> (Cpu, TestBus, u64) {
    let (program, end) = ended(code);
    let (mut cpu, mut bus) = machine(variant, &program);
    let cycles = run_to(&mut cpu, &mut bus, end);
    (cpu, bus, cycles)
}

/// Steps until the chip has run `cycles` since it was made.
fn run_until(cpu: &mut Cpu, bus: &mut TestBus, cycles: u64) {
    while cpu.cycles() < cycles {
        cpu.step(bus);
    }
}

/// Runs the single instruction `code` from START; returns its cycles.
fn one(cpu: &mut Cpu, bus: &mut TestBus, code: &[u8]) -> u32 {
    bus.load(START, code);
    cpu.pc = START;
    cpu.step(bus)
}

/// A small linear congruential generator for sampled operands.
struct Lcg(u32);

impl Lcg {
    fn word(&mut self) -> u16 {
        self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (self.0 >> 16) as u16
    }
}

// ---- Reset ----

#[test]
fn reset_starts_at_its_vector_with_interrupts_masked() {
    let mut bus = TestBus::new();
    bus.set_vector(VECTOR_RESET, 0x1234);
    for variant in ALL {
        let mut cpu = Cpu::new(variant);
        cpu.reset(&mut bus);
        assert_eq!((cpu.pc, cpu.cc), (0x1234, 0xd0), "{variant:?}");
        assert!(!cpu.waiting() && !cpu.standby());
    }
}

#[test]
fn reset_sets_the_registers_of_each_layout() {
    // LDAA $14 (RAM control), LDAB $11 (serial status).
    let code = [0x96, 0x14, 0xd6, 0x11];
    for (variant, rcr) in [
        (Variant::Hd6301V1, 0x7f),
        (Variant::Hd6301X0, 0x7c),
        (Variant::Hd6303Y, 0x78),
    ] {
        let (cpu, _, _) = run(variant, &code);
        assert_eq!((cpu.a, cpu.b), (rcr, TDRE), "{variant:?}");
    }
    let (cpu, _, _) = run(Variant::Hd6301V1, &[0x96, 0x08]);
    assert_eq!(cpu.a, 0, "TCSR");
    assert_eq!(Variant::Hd6301V1.rom_base(), Some(0xf000));
    assert_eq!(Variant::Hd6301Y0.rom_base(), Some(0xc000));
    assert_eq!(Variant::Hd6303Y.rom_base(), None);
}

// ---- Memory map ----

#[test]
fn internal_ram_and_the_bus_on_each_layout() {
    let store = |address: u16| [0xb7, (address >> 8) as u8, address as u8];
    let cases: [(Variant, &[u16], &[u16], usize); 4] = [
        (
            Variant::Hd6301V1,
            &[0x0080, 0x00ff],
            &[0x0015, 0x007f, 0x0100],
            128,
        ),
        (
            Variant::Hd6301X0,
            &[0x0040, 0x00ff],
            &[0x001e, 0x003f, 0x0100],
            192,
        ),
        (
            Variant::Hd6301Y0,
            &[0x0040, 0x013f],
            &[0x0022, 0x003f, 0x0140],
            256,
        ),
        (
            Variant::Hd6303Y,
            &[0x0040, 0x013f],
            &[
                0x0000, 0x0002, 0x0004, 0x0005, 0x0006, 0x0007, 0x0018, 0x0140,
            ],
            256,
        ),
    ];
    for (variant, internal, external, size) in cases {
        let mut code = vec![0x86, 0xaa];
        for &address in internal.iter().chain(external) {
            code.extend(store(address));
        }
        let (cpu, bus, _) = run(variant, &code);
        assert_eq!(cpu.ram().len(), size);
        for &address in internal {
            let index = usize::from(address - variant.ram().0);
            assert_eq!(
                (cpu.ram()[index], bus.byte(address)),
                (0xaa, 0),
                "{address:04x}"
            );
        }
        for &address in external {
            assert_eq!(bus.byte(address), 0xaa, "{variant:?} {address:04x}");
        }
    }
}

#[test]
fn code_runs_from_internal_ram() {
    let (mut cpu, mut bus) = machine(Variant::Hd6301V1, &ended(&[0x9d, 0x90]).0);
    cpu.ram_mut()[0x10..0x12].copy_from_slice(&[0x4c, 0x39]);
    run_to(&mut cpu, &mut bus, START + 2);
    assert_eq!(cpu.a, 1);
}

// ---- Cycles, programs ----

#[test]
fn cycles_of_representative_instructions() {
    let cases: &[(&[u8], u32)] = &[
        (&[0x01], 1),
        (&[0x86, 0], 2),
        (&[0x96, 0x90], 3),
        (&[0xa6, 0], 4),
        (&[0xb6, 0x20, 0], 4),
        (&[0x97, 0x90], 3),
        (&[0xa7, 0], 4),
        (&[0xb7, 0x20, 0], 4),
        (&[0xcc, 0, 0], 3),
        (&[0xdc, 0x90], 4),
        (&[0xec, 0], 5),
        (&[0xfc, 0x20, 0], 5),
        (&[0xdd, 0x90], 4),
        (&[0xed, 0], 5),
        (&[0xfd, 0x20, 0], 5),
        (&[0xc3, 0, 0], 3),
        (&[0xd3, 0x90], 4),
        (&[0x83, 0, 0], 3),
        (&[0x8c, 0, 0], 3),
        (&[0x8e, 0, 0], 3),
        (&[0x9f, 0x90], 4),
        (&[0x8d, 0], 5),
        (&[0x9d, 0x90], 5),
        (&[0xad, 0], 5),
        (&[0xbd, 0x20, 0], 6),
        (&[0x6e, 0], 3),
        (&[0x7e, 0x20, 0], 3),
        (&[0x20, 0], 3),
        (&[0x21, 0], 3),
        (&[0x36], 4),
        (&[0x32], 3),
        (&[0x3c], 5),
        (&[0x38], 4),
        (&[0x39], 5),
        (&[0x3b], 10),
        (&[0x3f], 12),
        (&[0x3e], 9),
        (&[0x3d], 7),
        (&[0x3a], 1),
        (&[0x18], 2),
        (&[0x19], 2),
        (&[0x1a], 4),
        (&[0x08], 1),
        (&[0x30], 1),
        (&[0x35], 1),
        (&[0x04], 1),
        (&[0x05], 1),
        (&[0x1b], 1),
        (&[0x61, 0, 0], 7),
        (&[0x71, 0, 0x90], 6),
        (&[0x6b, 0, 0], 5),
        (&[0x7b, 0, 0x90], 4),
        (&[0x6c, 0], 6),
        (&[0x7c, 0x20, 0], 6),
        (&[0x6d, 0], 4),
        (&[0x7d, 0x20, 0], 4),
        (&[0x6f, 0], 5),
        (&[0x7f, 0x20, 0], 5),
        (&[0x4c], 1),
        (&[0x00], 16),
    ];
    for &(code, cycles) in cases {
        let (mut cpu, mut bus) = machine(Variant::Hd6301V1, code);
        assert_eq!(cpu.step(&mut bus), cycles, "{code:02x?}");
        assert_eq!(cpu.cycles(), u64::from(cycles));
    }
}

#[test]
fn a_sorting_program() {
    let code = [
        0xc6, 0x0f, // LDAB #15: passes
        0xce, 0x20, 0x00, // outer: LDX #$2000
        0x37, // PSHB
        0xa6, 0x00, // inner: LDAA 0,X
        0xe6, 0x01, // LDAB 1,X
        0x11, // CBA
        0x23, 0x04, // BLS +4
        0xe7, 0x00, // STAB 0,X
        0xa7, 0x01, // STAA 1,X
        0x08, // INX
        0x8c, 0x20, 0x0f, // CPX #$200F
        0x26, 0xef, // BNE inner
        0x33, // PULB
        0x5a, // DECB
        0x26, 0xe7, // BNE outer
    ];
    let (program, end) = ended(&code);
    let (mut cpu, mut bus) = machine(Variant::Hd6301V1, &program);
    let mut data = [
        9u8, 200, 3, 3, 0, 255, 17, 128, 127, 1, 64, 99, 42, 7, 250, 5,
    ];
    bus.load(0x2000, &data);
    run_to(&mut cpu, &mut bus, end);
    data.sort_unstable();
    assert_eq!(&bus.mem[0x2000..0x2010], &data);
    assert_eq!(cpu.sp, STACK);
}

#[test]
fn a_copy_continues_the_same() {
    let (program, _) = ended(&[0x4c, 0x20, 0xfd]);
    let (mut cpu, mut bus) = machine(Variant::Hd6301Y0, &program);
    for _ in 0..100 {
        cpu.step(&mut bus);
    }
    let mut copy = cpu.clone();
    for _ in 0..100 {
        cpu.step(&mut bus);
        copy.step(&mut bus);
    }
    assert_eq!(
        (cpu.a, cpu.pc, cpu.cycles()),
        (copy.a, copy.pc, copy.cycles())
    );
    assert!(format!("{cpu:?}").contains("Hd6301Y0"));
}
