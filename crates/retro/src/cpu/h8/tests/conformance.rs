//! The H8/300 against MAME.

use super::super::{Board as Pins, Cpu, Part};
use crate::cpu::tests::{Board, Known, Processor, RAM, Rules, json};

impl Pins for Board {
    fn read(&mut self, _: u64, address: u16) -> u8 {
        Board::read(self, address.into())
    }

    fn write(&mut self, _: u64, address: u16, value: u8) {
        Board::write(self, address.into(), value);
    }
}

/// The end of the chip's memory, which starts its length before.
const RAM_END: u32 = 0xff80;

impl Processor for Cpu {
    fn set(&mut self, register: &str, value: u32) -> bool {
        match register {
            "pc" => self.pc = value as u16,
            "ccr" => self.ccr = value as u8,
            _ => match register.strip_prefix('r').map(str::parse::<usize>) {
                Some(Ok(n)) => self.r[n] = value as u16,
                _ => return false,
            },
        }
        true
    }

    fn get(&self, register: &str) -> Option<u32> {
        Some(match register {
            "pc" => self.pc.into(),
            "ccr" => self.ccr.into(),
            _ => self.r[register.strip_prefix('r')?.parse::<usize>().ok()?].into(),
        })
    }

    fn step(&mut self, board: &mut Board) -> Option<u32> {
        let start = RAM_END - self.ram.len() as u32;
        for (address, value) in board.cells(RAM) {
            if address >= start {
                self.ram[(address - start) as usize] = value as u8;
            }
        }
        let clocks = Cpu::step(self, board).ok()?;
        board.found(RAM, start, &self.ram);
        Some(clocks)
    }
}

#[test]
fn h8() {
    // No ROM: every address below the chip's memory is the board's.
    Rules {
        unlike: &[(
            |_, case, _| case.name.ends_with("(no decimal digits)"),
            "DAA and DAS after what no addition or subtraction of decimal digits leaves: the manual \
             does not say",
        )],
        known: &[Known {
            kinds: "jsr @@aa",
            field: "cycles",
            bits: 0,
            why: "a defect: the manual's 8 states, not 10; the translator counts 10 too",
        }],
        ..Rules::default()
    }
    .check(json::recorded("h8"), || Cpu::new(Part::H83212, &[0; 2]));
}
