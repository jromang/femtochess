//! The CDP1802 against SingleStepTests, checked on a real one, and the CDP1806's additions
//! against MAME.

use super::super::{Bus, Cpu, MACHINE_CYCLE, Model, State};
use crate::cpu::tests::{Board, Known, Processor, Rules, json};

/// The processor, and the EF lines that the suite asserts.
struct Tested {
    cpu: Cpu,
    ef: u8,
}

struct Machine<'a> {
    board: &'a mut Board,
    ef: u8,
}

impl Bus for Machine<'_> {
    fn read(&mut self, address: u16) -> u8 {
        self.board.read(address.into())
    }

    fn write(&mut self, address: u16, value: u8) {
        self.board.write(address.into(), value);
    }

    fn input(&mut self, port: u8) -> u8 {
        self.board.input(port.into())
    }

    fn output(&mut self, port: u8, value: u8) {
        self.board.output(port.into(), value);
    }

    fn ef(&mut self, line: u8) -> bool {
        self.ef >> (line - 1) & 1 != 0
    }
}

/// The number of a register R0 to R15.
fn numbered(register: &str) -> Option<usize> {
    register.strip_prefix('r')?.parse().ok()
}

impl Processor for Tested {
    fn set(&mut self, register: &str, value: u32) -> bool {
        let cpu = &mut self.cpu;
        if let Some(n) = numbered(register) {
            cpu.r[n] = value as u16;
            return true;
        }
        match register {
            "p" => cpu.p = value as u8,
            "x" => cpu.x = value as u8,
            "t" => cpu.t = value as u8,
            "d" => cpu.d = value as u8,
            "b" => cpu.b = value as u8,
            "df" => cpu.df = value != 0,
            "ie" => cpu.ie = value != 0,
            "q" => cpu.q = value != 0,
            "ef" => self.ef = value as u8,
            _ => return false,
        }
        true
    }

    fn get(&self, register: &str) -> Option<u32> {
        let cpu = &self.cpu;
        if let Some(n) = numbered(register) {
            return Some(cpu.r[n].into());
        }
        Some(match register {
            "p" => cpu.p.into(),
            "x" => cpu.x.into(),
            "t" => cpu.t.into(),
            "d" => cpu.d.into(),
            "b" => cpu.b.into(),
            "df" => cpu.df.into(),
            "ie" => cpu.ie.into(),
            "q" => cpu.q.into(),
            "ef" => self.ef.into(),
            _ => return None,
        })
    }

    fn step(&mut self, board: &mut Board) -> Option<u32> {
        // Past the initialisation cycle that follows a reset.
        self.cpu.state = State::Ready;
        let ef = self.ef;
        Some(self.cpu.step(&mut Machine { board, ef }) / MACHINE_CYCLE)
    }
}

fn tested(model: Model) -> Tested {
    let cpu = Cpu::new(model);
    Tested { cpu, ef: 0 }
}

#[test]
#[ignore = "needs the processors' suites"]
fn cdp1802() {
    Rules {
        absent: &[
            (
                "n",
                "the opcode's low half, which no later instruction sees",
            ),
            ("i", "the opcode's high half, likewise"),
        ],
        ..Rules::default()
    }
    .check(json::fetched("cdp1802"), || tested(Model::Cdp1802));
}

#[test]
fn cdp1806() {
    Rules {
        known: &[
            Known {
                kinds: "68??",
                field: "t",
                bits: 0xff,
                why: "MAME 0.289 does not pass the bytes through T and B; its next version does",
            },
            Known {
                kinds: "68??",
                field: "b",
                bits: 0xff,
                why: "likewise",
            },
        ],
        ..Rules::default()
    }
    .check(json::recorded("cdp1806"), || tested(Model::Cdp1806));
}
