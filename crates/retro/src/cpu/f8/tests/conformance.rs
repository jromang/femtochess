//! The F8 against MAME.

use super::super::{Bus, Cpu};
use crate::cpu::tests::{Board, Processor, Rules, json};

impl Bus for Board {
    fn read(&mut self, address: u16) -> u8 {
        Board::read(self, address.into())
    }

    fn write(&mut self, address: u16, value: u8) {
        Board::write(self, address.into(), value);
    }

    fn port_read(&mut self, port: u8) -> u8 {
        self.cell("ports", port.into()) as u8
    }

    fn port_write(&mut self, port: u8, value: u8) {
        self.set_cell("ports", port.into(), value.into());
    }
}

impl Processor for Cpu {
    fn set(&mut self, register: &str, value: u32) -> bool {
        match register {
            "a" => self.a = value as u8,
            "w" => self.w = value as u8,
            "isar" => self.isar = value as u8,
            "pc0" => self.pc0 = value as u16,
            "pc1" => self.pc1 = value as u16,
            "dc0" => self.dc0 = value as u16,
            "dc1" => self.dc1 = value as u16,
            _ => return false,
        }
        true
    }

    fn get(&self, register: &str) -> Option<u32> {
        Some(match register {
            "a" => self.a.into(),
            "w" => self.w.into(),
            "isar" => self.isar.into(),
            "pc0" => self.pc0.into(),
            "pc1" => self.pc1.into(),
            "dc0" => self.dc0.into(),
            "dc1" => self.dc1.into(),
            _ => return None,
        })
    }

    fn step(&mut self, board: &mut Board) -> Option<u32> {
        for (address, value) in board.cells("scratchpad") {
            self.scratchpad[address as usize] = value as u8;
        }
        let clocks = Cpu::step(self, board);
        board.found("scratchpad", 0, &self.scratchpad);
        Some(clocks)
    }
}

#[test]
fn f8() {
    Rules::default().check(json::recorded("f8"), Cpu::new);
}
