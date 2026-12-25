//! The HD6301 against MAME.

use super::super::{Bus, Cpu, Variant};
use crate::cpu::tests::{Board, Known, Processor, RAM, Rules, json};

impl Bus for Board {
    fn read(&mut self, address: u16) -> u8 {
        Board::read(self, address.into())
    }

    fn write(&mut self, address: u16, value: u8) {
        Board::write(self, address.into(), value);
    }
}

impl Processor for Cpu {
    fn set(&mut self, register: &str, value: u32) -> bool {
        match register {
            "a" => self.a = value as u8,
            "b" => self.b = value as u8,
            "x" => self.x = value as u16,
            "sp" => self.sp = value as u16,
            "pc" => self.pc = value as u16,
            "cc" => self.cc = value as u8,
            _ => return false,
        }
        true
    }

    fn get(&self, register: &str) -> Option<u32> {
        Some(match register {
            "a" => self.a.into(),
            "b" => self.b.into(),
            "x" => self.x.into(),
            "sp" => self.sp.into(),
            "pc" => self.pc.into(),
            "cc" => self.cc.into(),
            _ => return None,
        })
    }

    fn step(&mut self, board: &mut Board) -> Option<u32> {
        // The chip's own memory.
        let start = u32::from(self.variant().ram().0);
        for (address, value) in board.cells(RAM) {
            let at = address.checked_sub(start).map(|at| at as usize);
            if let Some(byte) = at.and_then(|at| self.ram_mut().get_mut(at)) {
                *byte = value as u8;
            }
        }
        let cycles = Cpu::step(self, board);
        board.found(RAM, start, self.ram());
        Some(cycles)
    }
}

#[test]
fn hd6301() {
    Rules {
        known: &[Known {
            kinds: "06,3b",
            field: "cc",
            bits: 0xc0,
            why: "MAME lets TAP and RTI clear bits 7 and 6, which always read 1 on the chip",
        }],
        ..Rules::default()
    }
    .check(json::recorded("hd6301"), || Cpu::new(Variant::Hd6301V1));
}
