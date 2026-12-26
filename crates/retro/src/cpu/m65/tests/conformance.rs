//! The 6502s against SingleStepTests and Klaus Dormann's programs.

use super::super::{Bus, Cpu, G65sc02, M6502, Model, R65c02, W65c02s};
use crate::cpu::tests::{Access, Board, Known, Processor, Rules, json};
use femtochess_test_support::data;

impl Bus for Board {
    fn read(&mut self, address: u16) -> u8 {
        Board::read(self, address.into())
    }

    fn write(&mut self, address: u16, value: u8) {
        Board::write(self, address.into(), value);
    }
}

/// A board that sees the dummy accesses too.
struct Watched<'a>(&'a mut Board);

impl Bus for Watched<'_> {
    fn read(&mut self, address: u16) -> u8 {
        self.0.read(address.into())
    }

    fn write(&mut self, address: u16, value: u8) {
        self.0.write(address.into(), value);
    }

    fn dummy_read(&mut self, address: u16) {
        self.0.read(address.into());
    }

    fn dummy_write(&mut self, address: u16, value: u8) {
        self.0.log.push(Access {
            address: address.into(),
            value,
            write: true,
        });
    }
}

/// The NMOS 6502, whose every access is compared.
struct Nmos(Cpu<M6502>);

impl Processor for Nmos {
    fn set(&mut self, register: &str, value: u32) -> bool {
        self.0.set(register, value)
    }

    fn get(&self, register: &str) -> Option<u32> {
        self.0.get(register)
    }

    fn step(&mut self, board: &mut Board) -> Option<u32> {
        Some(self.0.step(&mut Watched(board)))
    }
}

impl<M: Model> Processor for Cpu<M> {
    fn set(&mut self, register: &str, value: u32) -> bool {
        match register {
            "pc" => self.pc = value as u16,
            "a" => self.a = value as u8,
            "x" => self.x = value as u8,
            "y" => self.y = value as u8,
            "s" => self.s = value as u8,
            "p" => self.set_p(value as u8),
            _ => return false,
        }
        true
    }

    fn get(&self, register: &str) -> Option<u32> {
        Some(match register {
            "pc" => self.pc.into(),
            "a" => self.a.into(),
            "x" => self.x.into(),
            "y" => self.y.into(),
            "s" => self.s.into(),
            "p" => self.p().into(),
            _ => return None,
        })
    }

    fn step(&mut self, board: &mut Board) -> Option<u32> {
        Some(Cpu::step(self, board))
    }
}

const B: Known = Known {
    kinds: "*",
    field: "p",
    bits: 0x30,
    why: "bits 4 and 5 exist only in the byte that is pushed",
};

/// The CMOS parts' cycles, where MAME, which the core follows, and the suite differ. The order of
/// their accesses is not compared: the suite and MAME do not agree on the dummy ones of any part,
/// and no machine sees them.
const SHIFTS: Known = Known {
    kinds: "1e,3e,5e,7e",
    field: "cycles",
    bits: 0,
    why: "ASL, ROL, LSR and ROR abs,X without a page crossing: 7 cycles as in MAME, 6 in the suite",
};
const fn undefined(kinds: &'static str, field: &'static str) -> Known {
    Known {
        kinds,
        field,
        bits: 0xffff,
        why: "a no-operation that the part leaves undefined: MAME's is of 1 byte, the suite's longer",
    }
}
const LONG_NOP: Known = Known {
    kinds: "5c",
    field: "cycles",
    bits: 0,
    why: "a no-operation of 8 cycles in MAME and on the chip, of 4 in the suite",
};

#[test]
#[ignore = "needs the processors' suites"]
fn m6502() {
    /// KIL, which locks the processor up.
    const JAMS: &str = "02,12,22,32,42,52,62,72,92,b2,d2,f2";
    /// ANE, LXA and LAS, whose results depend on the chip and its temperature.
    const UNSTABLE: &str = "8b,ab,bb";
    const fn unstable(field: &'static str) -> Known {
        Known {
            kinds: UNSTABLE,
            field,
            bits: 0xff,
            why: "an unstable undocumented opcode: MAME's constants are others",
        }
    }
    const fn jam(field: &'static str) -> Known {
        Known {
            kinds: JAMS,
            field,
            bits: 0xffff,
            why: "locked up for good: how long the first step lasts is a convention",
        }
    }
    Rules {
        accesses: true,
        known: &[
            B,
            jam("pc"),
            jam("cycles"),
            jam("accesses"),
            unstable("a"),
            unstable("x"),
            unstable("s"),
            unstable("p"),
        ],
        ..Rules::default()
    }
    .check(json::fetched("65x02/6502"), || Nmos(Cpu::new()));
}

#[test]
#[ignore = "needs the processors' suites"]
fn g65sc02() {
    Rules {
        known: &[
            B,
            SHIFTS,
            LONG_NOP,
            undefined("?7,?f,cb,db", "cycles"),
            undefined("?7,?f,db", "pc"),
        ],
        ..Rules::default()
    }
    .check(json::fetched("65x02/synertek65c02"), Cpu::<G65sc02>::new);
}

#[test]
#[ignore = "needs the processors' suites"]
fn r65c02() {
    Rules {
        known: &[
            B,
            SHIFTS,
            LONG_NOP,
            undefined("cb,db", "cycles"),
            undefined("db", "pc"),
        ],
        ..Rules::default()
    }
    .check(json::fetched("65x02/rockwell65c02"), Cpu::<R65c02>::new);
}

#[test]
#[ignore = "needs the processors' suites"]
fn w65c02s() {
    Rules {
        known: &[
            B,
            LONG_NOP,
            Known {
                kinds: "de,fe",
                field: "cycles",
                bits: 0,
                why: "DEC and INC abs,X without a page crossing: 6 cycles as in MAME, 7 in the suite",
            },
        ],
        ..Rules::default()
    }
    .check(json::fetched("65x02/wdc65c02"), Cpu::<W65c02s>::new);
}

/// 64 KB of memory.
struct Memory(Vec<u8>);

impl Bus for Memory {
    fn read(&mut self, address: u16) -> u8 {
        self.0[usize::from(address)]
    }

    fn write(&mut self, address: u16, value: u8) {
        self.0[usize::from(address)] = value;
    }
}

/// Runs one of Klaus Dormann's programs, which start at $0400 and end in a loop of one
/// instruction: at `success`, or where a check failed.
fn dormann<M: Model>(program: &str, success: u16) {
    let path = data(&format!("exercisers/{program}"));
    let mut memory = Memory(std::fs::read(&path).expect("the program should be readable"));
    assert_eq!(memory.0.len(), 0x1_0000, "{program} fills the memory");
    let mut cpu = Cpu::<M>::new();
    cpu.pc = 0x0400;
    loop {
        let before = cpu.pc;
        cpu.step(&mut memory);
        if cpu.pc == before {
            break;
        }
    }
    let test = memory.0[0x0200];
    let at = cpu.pc;
    assert_eq!(
        at, success,
        "{program} stopped at {at:#x} in test {test:#x}"
    );
}

#[test]
#[ignore = "needs the processors' suites"]
fn dormann_programs() {
    dormann::<M6502>("6502_functional_test.bin", 0x3469);
    dormann::<G65sc02>("6502_functional_test.bin", 0x3469);
    dormann::<R65c02>("65C02_extended_opcodes_test.bin", 0x24f1);
}
