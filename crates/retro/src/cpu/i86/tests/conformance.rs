//! The 8086 and the V20 against SingleStepTests, recorded from real ones.

use super::super::{AUX, Bus, CARRY, Cpu, I8086, OVERFLOW, PARITY, SIGN, V20, ZERO};
use crate::cpu::tests::{Board, Case, Known, Processor, RAM, Rules, Unlike, moo};

impl Bus for Board {
    fn read(&mut self, address: u32) -> u8 {
        Board::read(self, address)
    }

    fn write(&mut self, address: u32, value: u8) {
        Board::write(self, address, value);
    }
}

/// The suite's names, in the order of the instructions' encoding.
const WORDS: [&str; 8] = ["ax", "cx", "dx", "bx", "sp", "bp", "si", "di"];
const SEGMENTS: [&str; 4] = ["es", "cs", "ss", "ds"];

impl<const NEC: bool> Processor for Cpu<NEC> {
    fn set(&mut self, register: &str, value: u32) -> bool {
        let value = value as u16;
        if let Some(at) = WORDS.iter().position(|name| *name == register) {
            self.set_reg(at, value);
        } else if let Some(at) = SEGMENTS.iter().position(|name| *name == register) {
            self.set_sreg(at, value);
        } else if register == "ip" {
            self.set_ip(value);
        } else if register == "flags" {
            self.set_flags(value);
        } else {
            return false;
        }
        true
    }

    fn get(&self, register: &str) -> Option<u32> {
        let value = if let Some(at) = WORDS.iter().position(|name| *name == register) {
            self.reg(at)
        } else if let Some(at) = SEGMENTS.iter().position(|name| *name == register) {
            self.sreg(at)
        } else if register == "ip" {
            self.ip()
        } else if register == "flags" {
            self.flags()
        } else {
            return None;
        };
        Some(value.into())
    }

    fn step(&mut self, board: &mut Board) -> Option<u32> {
        // LOCK takes a step of its own.
        let mut cycles = 0;
        while matches!(board.cell(RAM, self.pc()), 0xf0 | 0xf1) {
            cycles += Cpu::step(self, board);
        }
        let start = self.ip();
        let repeated = (self.pc()..self.pc() + 15)
            .map(|address| board.cell(RAM, address))
            .take_while(|byte| PREFIXES.contains(byte))
            .any(|byte| matches!(byte, 0x64 | 0x65 | 0xf2 | 0xf3));
        cycles += Cpu::step(self, board);
        // So does each part of a long repetition.
        while repeated && self.ip() == start {
            cycles += Cpu::step(self, board);
        }
        Some(cycles)
    }
}

/// The segments, REP, and the V20's REPC and REPNC.
const PREFIXES: [u32; 8] = [0x26, 0x2e, 0x36, 0x3e, 0x64, 0x65, 0xf2, 0xf3];

const fn undefined(kinds: &'static str, flags: u16) -> Known {
    Known {
        kinds,
        field: "flags",
        bits: flags as u32,
        why: "flags that the instruction leaves undefined",
    }
}

/// Whether an instruction has a REP prefix.
fn repeated(case: &Case) -> bool {
    let registers = &case.initial.registers;
    let start = registers["cs"] * 16 + registers["ip"];
    (start..)
        .map(|address| case.initial.memories[RAM].get(&(address & 0xf_ffff)))
        .map_while(|byte| byte.filter(|byte| **byte == 0xf0 || PREFIXES.contains(byte)))
        .any(|byte| matches!(byte, 0xf2 | 0xf3))
}

/// The memory a segment ends with: a word at offset 0xFFFF.
fn wraps(_: &str, case: &Case, elsewhere: &[u32]) -> bool {
    let end = |name: &&str| (case.initial.registers[*name] * 16 + 0x1_0000) & 0xf_ffff;
    SEGMENTS.iter().any(|name| elsewhere.contains(&end(name)))
}
const PUSHED: Known = Known {
    kinds: "F6.6,F6.7,F7.6,F7.7",
    field: "memory",
    bits: 0,
    why: "a divide error pushes the flags, some of them undefined",
};
const WRAPS: (Unlike, &str) = (
    wraps,
    "a word at offset 0xFFFF: its second byte is the segment's first; the core, as MAME, reads \
     the one after the segment",
);

/// SZP after an arithmetic instruction that does not define them, and AF.
const SZP: u16 = SIGN | ZERO | PARITY;

#[test]
#[ignore = "needs the processors' suites"]
fn i8086() {
    Rules {
        known: &[
            undefined("27,2F", OVERFLOW),
            undefined("37,3F", SZP | OVERFLOW),
            undefined("D4,D5", CARRY | OVERFLOW | AUX),
            undefined("F6.0,F6.1,F7.0,F7.1", AUX),
            undefined("D0.4,D0.5,D0.7,D1.4,D1.5,D1.7", AUX),
            undefined("D2.?,D3.?", OVERFLOW | AUX),
            PUSHED,
            undefined("F6.4,F6.5,F7.4,F7.5", SZP | AUX),
            undefined("F6.6,F6.7,F7.6,F7.7", SZP | AUX | CARRY | OVERFLOW),
        ],
        unlike: &[
            WRAPS,
            (
                |kind, _, _| matches!(kind, "D0.6" | "D1.6" | "D2.6" | "D3.6"),
                "SETMO, undocumented: all ones on the chip; SHL in the core, as in MAME",
            ),
            (
                |kind, case, _| matches!(kind, "F6.5" | "F6.7" | "F7.5" | "F7.7") && repeated(case),
                "REP before IMUL or IDIV, undocumented: it negates the result on the chip",
            ),
            (
                |kind, case, _| kind == "D4" && case.name.ends_with("aam 0"),
                "a divide error of AAM: the flags are undefined, and pushed",
            ),
        ],
        ..Rules::default()
    }
    .check(moo::fetched("8086"), I8086::new);
}

#[test]
#[ignore = "needs the processors' suites"]
fn v20() {
    Rules {
        known: &[
            undefined("27,2F,C0.?,C1.?,D2.?,D3.?", OVERFLOW | AUX),
            undefined("D0.4,D0.5,D0.6,D0.7,D1.4,D1.5,D1.6,D1.7", AUX),
            PUSHED,
            Known {
                kinds: "0F39",
                field: "stray",
                bits: 0,
                why: "INS of a whole word: the core reads the word that it replaces",
            },
            undefined("37,3F", SZP | OVERFLOW),
            undefined("D4,D5", CARRY | OVERFLOW | AUX),
            undefined("69,6B,F6.4,F6.5,F7.4,F7.5", SZP | AUX),
            undefined("0F1?", SIGN | PARITY | AUX),
            undefined("0F20,0F22,0F26", SIGN | PARITY | AUX | OVERFLOW),
            undefined(
                "F6.6,F6.7,F7.6,F7.7,0F31,0F33,0F39,0F3B",
                SZP | AUX | CARRY | OVERFLOW,
            ),
        ],
        unlike: &[WRAPS],
        ..Rules::default()
    }
    .check(moo::fetched("v20"), V20::new);
}
