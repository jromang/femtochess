//! The T-11 against MAME.

use super::super::{Bus, Cpu};
use crate::cpu::tests::{Board, Processor, Rules, json};

impl Bus for Board {
    fn read_word(&mut self, address: u16) -> u16 {
        let [low, high] = [0, 1].map(|at| self.read(u32::from(address & !1) | at));
        u16::from_le_bytes([low, high])
    }

    fn write_word(&mut self, address: u16, value: u16) {
        for (at, byte) in value.to_le_bytes().into_iter().enumerate() {
            self.write(u32::from(address & !1) | at as u32, byte);
        }
    }

    fn read_byte(&mut self, address: u16) -> u8 {
        self.read(address.into())
    }

    fn write_byte(&mut self, address: u16, value: u8) {
        self.write(address.into(), value);
    }
}

impl Processor for Cpu {
    fn set(&mut self, register: &str, value: u32) -> bool {
        match register.strip_prefix('r').map(str::parse) {
            Some(Ok(n)) => self.set_reg(n, value as u16),
            _ if register == "psw" => self.set_psw(value as u8),
            _ => return false,
        }
        true
    }

    fn get(&self, register: &str) -> Option<u32> {
        if register == "psw" {
            return Some(self.psw().into());
        }
        let n = register.strip_prefix('r')?.parse().ok()?;
        Some(self.reg(n).into())
    }

    fn step(&mut self, board: &mut Board) -> Option<u32> {
        Some(Cpu::step(self, board))
    }
}

/// Where the machine that was recorded starts its program.
const START: u16 = 0x2000;

#[test]
fn t11() {
    Rules::default().check(json::recorded("t11"), || Cpu::new(START));
}
