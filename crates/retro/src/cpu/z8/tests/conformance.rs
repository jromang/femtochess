//! The Z8 against MAME.

use super::super::{Bus, Cpu, FLAGS, RP, SP};
use crate::cpu::Halt;
use crate::cpu::tests::{Board, Known, Processor, Rules, json};

/// The program memory.
struct Rom(Vec<u8>);

impl Bus for Rom {
    fn program(&self, address: u16) -> u8 {
        self.0[usize::from(address)]
    }

    fn read_sensors(&self) -> u8 {
        0xff
    }

    fn output(&mut self, _: u8, _: u8) {}
}

fn place(register: &str) -> Option<usize> {
    match register {
        "flags" => Some(FLAGS),
        "rp" => Some(RP),
        "sp" => Some(SP),
        _ => None,
    }
}

impl Processor for Cpu {
    fn set(&mut self, register: &str, value: u32) -> bool {
        if let Some(at) = place(register) {
            self.r[at] = value as u8;
        } else if register == "pc" {
            self.pc = value as u16;
        } else {
            return false;
        }
        true
    }

    fn get(&self, register: &str) -> Option<u32> {
        if register == "pc" {
            return Some(self.pc.into());
        }
        place(register).map(|at| self.r[at].into())
    }

    fn step(&mut self, board: &mut Board) -> Option<u32> {
        let mut rom = Rom(vec![0; 0x1_0000]);
        for (address, value) in board.cells("rom") {
            rom.0[address as usize] = value as u8;
        }
        for (register, value) in board.cells("registers") {
            self.r[register as usize] = value as u8;
        }
        let before = self.cycles();
        // MAME's goes on after a reserved opcode, where this core tells the machine.
        assert!(matches!(
            Cpu::step(self, &mut rom),
            Ok(_) | Err(Halt::Crashed)
        ));
        board.found("registers", 4, &self.r[4..0x80]);
        Some(((self.cycles() - before) / 2) as u32)
    }
}

#[test]
fn z8() {
    Rules {
        known: &[Known {
            kinds: "31",
            field: "rp",
            bits: 0x0f,
            why: "SRP: the core drops the low digit, which nothing uses; MAME keeps it",
        }],
        ..Rules::default()
    }
    .check(json::recorded("z8"), Cpu::new);
}
