//! The Z80 against SingleStepTests and Frank Cringle's exercisers.

use super::super::{ATTN_AFTER_EI, Bus, Cpu, FLAG_X, FLAG_Y};
use crate::cpu::tests::programs::{self, CpM};
use crate::cpu::tests::{Board, Known, Processor, Rules, json};

impl Bus for Board {
    fn read(&mut self, address: u16) -> u8 {
        Board::read(self, address.into())
    }

    fn write(&mut self, address: u16, value: u8) {
        Board::write(self, address.into(), value);
    }

    fn input(&mut self, port: u16) -> u8 {
        Board::input(self, port.into())
    }

    fn output(&mut self, port: u16, value: u8) {
        Board::output(self, port.into(), value);
    }
}

const PAIRS: [&str; 8] = ["b", "c", "d", "e", "h", "l", "f", "a"];

impl Processor for Cpu {
    fn set(&mut self, register: &str, value: u32) -> bool {
        let word = value as u16;
        if let Some(at) = PAIRS.iter().position(|name| *name == register) {
            self.regs[at] = value as u8;
            return true;
        }
        match register {
            "pc" => self.pc = word,
            "sp" => self.sp = word,
            "ix" => self.ix = word,
            "iy" => self.iy = word,
            "wz" => self.wz = word,
            "af_" => self.af_alt = word,
            "bc_" => self.bc_alt = word,
            "de_" => self.de_alt = word,
            "hl_" => self.hl_alt = word,
            "i" => self.i = value as u8,
            "r" => self.set_r(value as u8),
            "im" => self.im = value as u8,
            "iff1" => self.iff1 = value != 0,
            "iff2" => self.iff2 = value != 0,
            "ei" if value != 0 => self.attention |= ATTN_AFTER_EI,
            "ei" => self.attention &= !ATTN_AFTER_EI,
            // The suite's Q is the flags that the instruction before changed; the core's, what
            // SCF and CCF add of the flags' X and Y: nothing after such an instruction.
            "q" => self.qt = !(value as u8) & (FLAG_X | FLAG_Y),
            _ => return false,
        }
        true
    }

    fn get(&self, register: &str) -> Option<u32> {
        if let Some(at) = PAIRS.iter().position(|name| *name == register) {
            return Some(self.regs[at].into());
        }
        Some(match register {
            "pc" => self.pc.into(),
            "sp" => self.sp.into(),
            "ix" => self.ix.into(),
            "iy" => self.iy.into(),
            "wz" => self.wz.into(),
            "af_" => self.af_alt.into(),
            "bc_" => self.bc_alt.into(),
            "de_" => self.de_alt.into(),
            "hl_" => self.hl_alt.into(),
            "i" => self.i.into(),
            "r" => self.r().into(),
            "im" => self.im.into(),
            "iff1" => self.iff1.into(),
            "iff2" => self.iff2.into(),
            "ei" => (self.attention & ATTN_AFTER_EI != 0).into(),
            _ => return None,
        })
    }

    fn step(&mut self, board: &mut Board) -> Option<u32> {
        Some(Cpu::step(self, board))
    }
}

#[test]
#[ignore = "needs the processors' suites"]
fn z80() {
    Rules {
        absent: &[
            (
                "p",
                "whether LD A,I or LD A,R ran last, for an interrupt's sake",
            ),
            (
                "q",
                "the core's Q is another: SCF and CCF show what it does",
            ),
        ],
        known: &[Known {
            kinds: "ed b2,ed b3,ed ba,ed bb",
            field: "wz",
            bits: 0xffff,
            why: "INIR, OTIR, INDR and OTDR that go on: WZ is PC + 1 as in MAME, BC and 1 in the \
                  suite; only the X and Y flags of a BIT n,(HL) would show it",
        }],
        ..Rules::default()
    }
    .check(json::fetched("z80"), Cpu::new);
}

struct Memory<'a>(&'a mut [u8]);

impl Bus for Memory<'_> {
    fn read(&mut self, address: u16) -> u8 {
        self.0[usize::from(address)]
    }

    fn write(&mut self, address: u16, value: u8) {
        self.0[usize::from(address)] = value;
    }
}

impl CpM for Cpu {
    fn at(&self) -> (u16, u8, u16) {
        (self.pc(), self.c(), self.de())
    }

    fn halted(&self) -> bool {
        Cpu::halted(self)
    }

    fn step(&mut self, memory: &mut [u8]) {
        Cpu::step(self, &mut Memory(memory));
    }
}

#[test]
#[ignore = "needs the processors' suites"]
fn zexdoc() {
    exercise("zexdoc.cim");
}

#[test]
#[ignore = "needs the processors' suites"]
fn zexall() {
    exercise("zexall.cim");
}

fn exercise(name: &str) {
    let mut cpu = Cpu::new();
    cpu.set_pc(programs::START);
    cpu.set_sp(programs::TOP);
    let output = programs::cpm(&mut cpu, name);
    assert!(!output.contains("ERROR"), "{name}: {output}");
    assert!(output.contains("Tests complete"), "{name}: {output}");
}
