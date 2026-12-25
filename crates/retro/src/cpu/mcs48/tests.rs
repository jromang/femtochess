mod conformance;
mod instructions;
mod peripherals;

use super::*;

/// What the tests read and set, and no machine does.
impl Cpu {
    /// Sets the INT line: true while it is asserted (low on the pin). The CPU takes the
    /// interrupt before its next instruction if it is enabled and none is in progress, and again
    /// after RETR while the line stays asserted.
    fn set_irq(&mut self, asserted: bool) {
        self.irq_line = asserted;
    }

    /// The part emulated.
    fn part(&self) -> Part {
        self.part
    }

    /// The program counter (12 bits).
    fn pc(&self) -> u16 {
        self.pc
    }

    /// The accumulator.
    fn a(&self) -> u8 {
        self.a
    }

    /// The PSW as MOV A,PSW reads it: carry, auxiliary carry, F0, register bank, 1, stack pointer.
    fn psw(&self) -> u8 {
        self.psw | PSW_UNUSED
    }

    /// The F1 flag, outside the PSW.
    fn f1(&self) -> bool {
        self.f1
    }

    /// Register `n` (0 to 7) of the selected bank.
    fn register(&self, n: u8) -> u8 {
        self.ram[usize::from(self.bank | (n & 7))]
    }

    /// P1's latch.
    fn p1(&self) -> u8 {
        self.p1
    }

    /// P2's latch.
    fn p2(&self) -> u8 {
        self.p2
    }

    /// The timer/counter's value.
    fn timer(&self) -> u8 {
        (self.timer >> TIMER_SHIFT) as u8
    }

    /// An interrupt is being served (until RETR).
    fn in_interrupt(&self) -> bool {
        self.irq_in_progress
    }

    /// Internal RAM, to set up or inspect.
    fn ram_mut(&mut self) -> &mut [u8] {
        &mut self.ram[..self.part.ram_size()]
    }
}

const NOP: u8 = 0x00;
const OUTL_BUS: u8 = 0x02;
const ADD_N: u8 = 0x03;
const EN_I: u8 = 0x05;
const DEC_A: u8 = 0x07;
const INS_BUS: u8 = 0x08;
const IN_P1: u8 = 0x09;
const IN_P2: u8 = 0x0a;
const ADDC_N: u8 = 0x13;
const DIS_I: u8 = 0x15;
const JTF: u8 = 0x16;
const INC_A: u8 = 0x17;
const MOV_A_N: u8 = 0x23;
const EN_TCNTI: u8 = 0x25;
const JNT0: u8 = 0x26;
const CLR_A: u8 = 0x27;
const DIS_TCNTI: u8 = 0x35;
const JT0: u8 = 0x36;
const CPL_A: u8 = 0x37;
const OUTL_P1: u8 = 0x39;
const OUTL_P2: u8 = 0x3a;
const MOV_A_T: u8 = 0x42;
const ORL_N: u8 = 0x43;
const STRT_CNT: u8 = 0x45;
const JNT1: u8 = 0x46;
const SWAP: u8 = 0x47;
const ANL_N: u8 = 0x53;
const STRT_T: u8 = 0x55;
const JT1: u8 = 0x56;
const DA: u8 = 0x57;
const MOV_T_A: u8 = 0x62;
const STOP_TCNT: u8 = 0x65;
const RRC: u8 = 0x67;
const JF1: u8 = 0x76;
const RR: u8 = 0x77;
const RET: u8 = 0x83;
const CLR_F0: u8 = 0x85;
const JNI: u8 = 0x86;
const ORL_BUS: u8 = 0x88;
const ORL_P1: u8 = 0x89;
const ORL_P2: u8 = 0x8a;
const RETR: u8 = 0x93;
const CPL_F0: u8 = 0x95;
const JNZ: u8 = 0x96;
const CLR_C: u8 = 0x97;
const ANL_BUS: u8 = 0x98;
const ANL_P1: u8 = 0x99;
const ANL_P2: u8 = 0x9a;
const MOVP: u8 = 0xa3;
const CLR_F1: u8 = 0xa5;
const CPL_C: u8 = 0xa7;
const JMPP: u8 = 0xb3;
const CPL_F1: u8 = 0xb5;
const JF0: u8 = 0xb6;
const SEL_RB0: u8 = 0xc5;
const JZ: u8 = 0xc6;
const MOV_A_PSW: u8 = 0xc7;
const XRL_N: u8 = 0xd3;
const SEL_RB1: u8 = 0xd5;
const MOV_PSW_A: u8 = 0xd7;
const MOVP3: u8 = 0xe3;
const SEL_MB0: u8 = 0xe5;
const JNC: u8 = 0xe6;
const RL: u8 = 0xe7;
const SEL_MB1: u8 = 0xf5;
const JC: u8 = 0xf6;
const RLC: u8 = 0xf7;

/// The opcodes Intel left undefined.
const UNDEFINED: [u8; 26] = [
    0x01, 0x06, 0x0b, 0x22, 0x33, 0x38, 0x3b, 0x63, 0x66, 0x73, 0x82, 0x87, 0x8b, 0x9b, 0xa2, 0xa6,
    0xb7, 0xc0, 0xc1, 0xc2, 0xc3, 0xd6, 0xe0, 0xe1, 0xe2, 0xf3,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Event {
    Read(Port),
    Write(Port, u8),
    Prog(bool),
}

/// A machine around the CPU: 4 KB of program memory, 256 bytes of data memory, port pins
/// that read what the test sets, and a log of the port accesses.
#[derive(Debug)]
struct TestBus {
    rom: Vec<u8>,
    xdata: [u8; 256],
    /// What the pins of BUS, P1 and P2 read.
    pins: [u8; 3],
    t: [bool; 2],
    events: Vec<Event>,
}

fn slot(port: Port) -> usize {
    match port {
        Port::Bus => 0,
        Port::P1 => 1,
        Port::P2 => 2,
    }
}

impl TestBus {
    fn new() -> TestBus {
        TestBus {
            rom: vec![NOP; 0x1000],
            xdata: [0; 256],
            pins: [0xff; 3],
            t: [false; 2],
            events: Vec::new(),
        }
    }

    fn load(&mut self, at: u16, code: &[u8]) {
        for (i, &byte) in code.iter().enumerate() {
            self.rom[(usize::from(at) + i) & 0xfff] = byte;
        }
    }

    fn writes(&self) -> Vec<(Port, u8)> {
        self.events
            .iter()
            .filter_map(|event| match *event {
                Event::Write(port, value) => Some((port, value)),
                _ => None,
            })
            .collect()
    }
}

impl Bus for TestBus {
    fn program_read(&mut self, address: u16) -> u8 {
        assert!(
            address < 0x1000,
            "program address {address:#x} beyond 12 bits"
        );
        self.rom[usize::from(address)]
    }

    fn data_read(&mut self, address: u8) -> u8 {
        self.xdata[usize::from(address)]
    }

    fn data_write(&mut self, address: u8, value: u8) {
        self.xdata[usize::from(address)] = value;
    }

    fn port_read(&mut self, port: Port) -> u8 {
        self.events.push(Event::Read(port));
        self.pins[slot(port)]
    }

    fn port_write(&mut self, port: Port, value: u8) {
        self.events.push(Event::Write(port, value));
    }

    fn test(&mut self, n: u8) -> bool {
        self.t[usize::from(n)]
    }

    fn prog_write(&mut self, level: bool) {
        self.events.push(Event::Prog(level));
    }
}

fn code(parts: &[&[u8]]) -> Vec<u8> {
    parts.concat()
}

fn nops(count: usize) -> Vec<u8> {
    vec![NOP; count]
}

/// An 8050 with `code` at 0.
fn machine(code: &[u8]) -> (Cpu, TestBus) {
    let mut bus = TestBus::new();
    bus.load(0, code);
    (Cpu::new(Part::I8050), bus)
}

/// An 8050 with `main` at 0x010, its external interrupt routine at 0x040 (INC R6, RETR) and
/// its timer interrupt routine at 0x060 (INC R7, RETR).
fn with_interrupts(main: &[u8]) -> (Cpu, TestBus) {
    let mut bus = TestBus::new();
    bus.load(0x000, &[0x04, 0x10]);
    bus.load(0x003, &[0x04, 0x40]);
    bus.load(0x007, &[0x04, 0x60]);
    bus.load(0x010, main);
    bus.load(0x040, &[0x1e, RETR]);
    bus.load(0x060, &[0x1f, RETR]);
    (Cpu::new(Part::I8050), bus)
}

/// Runs `steps` instructions and returns the clock cycles they took.
fn run(cpu: &mut Cpu, bus: &mut TestBus, steps: usize) -> u64 {
    let start = cpu.cycles();
    for _ in 0..steps {
        cpu.step(bus);
    }
    cpu.cycles() - start
}

/// Runs until the PC is `pc`, and returns the instructions run.
fn run_until(cpu: &mut Cpu, bus: &mut TestBus, pc: u16) -> usize {
    for steps in 0..10_000 {
        if cpu.pc() == pc {
            return steps;
        }
        cpu.step(bus);
    }
    panic!("the PC never reached {pc:#05x}");
}

#[test]
fn parts_differ_in_ram() {
    for (part, ram) in [(Part::I8049, 128), (Part::I8040, 256), (Part::I8050, 256)] {
        assert_eq!(part.ram_size(), ram);
        let mut cpu = Cpu::new(part);
        let mut bus = TestBus::new();
        // MOV R0,#FF; MOV A,#5A; MOV @R0,A; MOV R1,#FF; INC @R1; MOV A,@R1
        bus.load(
            0,
            &[0xb8, 0xff, MOV_A_N, 0x5a, 0xa0, 0xb9, 0xff, 0x11, 0xf1],
        );
        run(&mut cpu, &mut bus, 6);
        assert_eq!(cpu.part(), part);
        assert_eq!(cpu.ram().len(), ram);
        assert_eq!(cpu.ram()[ram - 1], 0x5b, "{part:?}: @R0 wraps around RAM");
        assert_eq!(cpu.a(), 0x5b);
        assert_eq!(
            cpu.ram().iter().filter(|&&b| b != 0).count(),
            3,
            "R0, R1, the byte"
        );
    }
}

#[test]
fn power_on_and_reset() {
    let mut cpu = Cpu::new(Part::I8049);
    assert_eq!(
        (cpu.pc(), cpu.a(), cpu.psw(), cpu.f1()),
        (0, 0, 0x08, false)
    );
    assert_eq!(
        (cpu.p1(), cpu.p2(), cpu.timer(), cpu.cycles()),
        (0xff, 0xff, 0, 0)
    );
    assert!(cpu.ram().iter().all(|&b| b == 0));
    assert!(!cpu.in_interrupt());

    let mut bus = TestBus::new();
    bus.load(
        0,
        &[
            MOV_A_N, 0xd5,      // carry, aux carry, bank 1, stack pointer 5
            MOV_PSW_A, // MOV PSW,A
            0xbf, 0x77, // MOV R7,#77: RAM 31
            CPL_F0, CPL_F1, SEL_MB1, EN_I, EN_TCNTI, STRT_T, OUTL_P1, OUTL_P2,
        ],
    );
    run(&mut cpu, &mut bus, 11);
    assert_eq!(cpu.psw(), 0xfd);
    assert!(cpu.f1());
    assert_eq!((cpu.p1(), cpu.p2(), cpu.ram()[31]), (0xd5, 0xd5, 0x77));

    bus.events.clear();
    cpu.reset(&mut bus);
    assert_eq!(
        bus.writes(),
        [(Port::Bus, 0xff), (Port::P1, 0xff), (Port::P2, 0xff)]
    );
    assert_eq!(cpu.pc(), 0);
    assert_eq!(
        cpu.psw(),
        0xc8,
        "the carries stay; F0, the bank, the stack pointer go"
    );
    assert!(!cpu.f1());
    assert_eq!((cpu.p1(), cpu.p2(), cpu.a()), (0xff, 0xff, 0xd5));
    assert_eq!((cpu.ram()[31], cpu.register(7)), (0x77, 0));

    // Memory bank 0, the timer stopped, the interrupts disabled.
    let timer = cpu.timer();
    bus.load(0, &[0x04, 0x20]);
    cpu.set_irq(true);
    run(&mut cpu, &mut bus, 65);
    assert_eq!(
        (cpu.pc(), cpu.in_interrupt(), cpu.timer()),
        (0x060, false, timer)
    );
}

#[test]
fn a_clone_is_a_snapshot() {
    let (mut cpu, mut bus) = machine(&code(&[
        &[STRT_T, EN_TCNTI, 0xba, 50, 0xea, 0x04],
        &nops(60),
    ]));
    run(&mut cpu, &mut bus, 30);
    let mut snapshot = cpu.clone();
    run(&mut cpu, &mut bus, 40);
    run(&mut snapshot, &mut bus, 40);
    assert_eq!(format!("{snapshot:?}"), format!("{cpu:?}"));
}
