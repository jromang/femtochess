//! The 8080 against SingleStepTests and the CP/M programs that test it.

use super::super::{Bus, Cpu};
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
        Board::input(self, u32::from(port) & 0xff)
    }

    fn output(&mut self, port: u16, value: u8) {
        Board::output(self, u32::from(port) & 0xff, value);
    }
}

const REGISTERS: [&str; 8] = ["b", "c", "d", "e", "h", "l", "flags", "a"];

impl Processor for Cpu {
    fn set(&mut self, register: &str, value: u32) -> bool {
        if let Some(at) = REGISTERS.iter().position(|name| *name == register) {
            self.regs[at] = value as u8;
            return true;
        }
        match register {
            "pc" => self.pc = value as u16,
            "sp" => self.sp = value as u16,
            "inte" => self.inte = value != 0,
            "ei_pending" => self.after_ei = value != 0,
            "halted" => self.halted = value != 0,
            _ => return false,
        }
        true
    }

    fn get(&self, register: &str) -> Option<u32> {
        if let Some(at) = REGISTERS.iter().position(|name| *name == register) {
            return Some(self.regs[at].into());
        }
        Some(match register {
            "pc" => self.pc.into(),
            "sp" => self.sp.into(),
            // The core's EI enables the interrupts at once and holds them off for an instruction;
            // the suite's enables them after that instruction.
            "inte" => (self.inte && !self.after_ei).into(),
            "ei_pending" => self.after_ei.into(),
            "halted" => self.halted.into(),
            _ => return None,
        })
    }

    fn step(&mut self, board: &mut Board) -> Option<u32> {
        self.inte |= self.after_ei;
        Some(Cpu::step(self, board))
    }
}

#[test]
#[ignore = "needs the processors' suites"]
fn i8080() {
    for suite in ["8080/minimal", "8080/full"] {
        Rules {
            known: &[Known {
                kinds: "76",
                field: "pc",
                bits: 0xffff,
                why: "the core stays on HLT, as MAME does, and goes past it when it wakes",
            }],
            ..Rules::default()
        }
        .check(json::fetched(suite), Cpu::new);
    }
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
fn cp_m_exercisers() {
    for (name, passed) in [
        ("TST8080.COM", "CPU IS OPERATIONAL"),
        ("8080PRE.COM", "8080 Preliminary tests complete"),
        ("CPUTEST.COM", "CPU TESTS OK"),
        ("8080EXM.COM", "Tests complete"),
    ] {
        let mut cpu = Cpu::new();
        cpu.set_pc(programs::START);
        cpu.set_sp(programs::TOP);
        let output = programs::cpm(&mut cpu, name);
        assert!(!output.contains("ERROR"), "{name}: {output}");
        assert!(output.contains(passed), "{name}: {output}");
    }
}
