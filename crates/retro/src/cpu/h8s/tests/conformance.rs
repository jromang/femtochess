//! The H8S against MAME.

use super::super::{Board as Pins, Cpu, EXTERNAL, INTERNAL, N};
use crate::cpu::tests::{Board, Known, Processor, RAM, Rules, json};

impl Pins for Board {}

const ROM: usize = 0x80000;

impl Processor for Cpu {
    fn set(&mut self, register: &str, value: u32) -> bool {
        match register {
            "pc" => self.pc = value,
            "ccr" => self.ccr = value as u8,
            "exr" => self.exr = value as u8,
            _ => match register.strip_prefix("er").map(str::parse::<usize>) {
                Some(Ok(n)) => self.er[n] = value,
                _ => return false,
            },
        }
        true
    }

    fn get(&self, register: &str) -> Option<u32> {
        Some(match register {
            "pc" => self.pc,
            "ccr" => self.ccr.into(),
            "exr" => self.exr.into(),
            _ => self.er[register.strip_prefix("er")?.parse::<usize>().ok()?],
        })
    }

    fn step(&mut self, board: &mut Board) -> Option<u32> {
        let mut rom = vec![0; ROM];
        for (address, value) in board.cells(RAM) {
            let value = value as u8;
            if address >= INTERNAL {
                self.internal[(address - INTERNAL) as usize] = value;
            } else if address >= EXTERNAL {
                self.external[(address - EXTERNAL) as usize] = value;
            } else {
                rom[address as usize] = value;
            }
        }
        self.rom = Cpu::new(&rom).rom;
        let clocks = Cpu::step(self, board).ok()?;
        board.found(RAM, INTERNAL, &self.internal);
        board.found(RAM, EXTERNAL, &self.external);
        Some(clocks)
    }
}

#[test]
fn h8s() {
    Rules {
        unlike: &[(
            |_, case, _| case.name.ends_with("(no decimal digits)"),
            "DAA and DAS after what no addition or subtraction of decimal digits leaves: the manual \
             does not say",
        )],
        known: &[Known {
            kinds: "divxu.w",
            field: "ccr",
            bits: u32::from(N),
            why: "MAME takes N from the divisor's bit 7; the manual, from its sign, bit 15",
        }],
        ..Rules::default()
    }
    .check(json::recorded("h8s"), || Cpu::new(&[0; 4]));
}
