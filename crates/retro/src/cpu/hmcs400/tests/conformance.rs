//! The HMCS400 family against MAME.

use super::super::{Bus, Cpu, Part, ROM_WORDS, rom_image};
use crate::cpu::tests::{Board, Processor, RAM, Rules, json};

impl Bus for Board {
    fn read_d(&self) -> u16 {
        0xffff
    }

    fn read_r(&self, _: u8) -> u8 {
        0xf
    }

    fn write_d(&mut self, _: u64, _: u16) {}

    fn write_r(&mut self, _: u64, _: u8, _: u8) {}
}

/// The stack's place in the data memory.
const STACK: u32 = 0x3c0;

impl Processor for Cpu {
    fn set(&mut self, register: &str, value: u32) -> bool {
        let digit = value as u8;
        match register {
            "pc" => self.pc = value as u16,
            "sp" => self.sp = digit & 0x3f,
            "a" => self.a = digit,
            "b" => self.b = digit,
            "w" => self.w = digit,
            "x" => self.x = digit,
            "y" => self.y = digit,
            "spx" => self.spx = digit,
            "spy" => self.spy = digit,
            "carry" => self.carry = value != 0,
            "st" => self.st = value != 0,
            _ => return false,
        }
        true
    }

    fn get(&self, register: &str) -> Option<u32> {
        Some(match register {
            "pc" => self.pc.into(),
            "sp" => STACK | u32::from(self.sp),
            "a" => self.a.into(),
            "b" => self.b.into(),
            "w" => self.w.into(),
            "x" => self.x.into(),
            "y" => self.y.into(),
            "spx" => self.spx.into(),
            "spy" => self.spy.into(),
            "carry" => self.carry.into(),
            "st" => self.st.into(),
            _ => return None,
        })
    }

    fn step(&mut self, board: &mut Board) -> Option<u32> {
        let mut program = vec![0; 2 * ROM_WORDS];
        for (address, word) in board.cells("rom") {
            let at = 2 * address as usize;
            program[at..at + 2].copy_from_slice(&(word as u16).to_le_bytes());
        }
        self.rom = rom_image(&program);
        for (address, value) in board.cells(RAM) {
            if address >= STACK {
                self.stack[(address - STACK) as usize] = value as u8;
            } else {
                self.ram[address as usize - 0x20] = value as u8;
            }
        }
        let before = self.cycles();
        Cpu::step(self, board).ok()?;
        board.found(RAM, 0x20, &self.ram);
        board.found(RAM, STACK, &self.stack);
        Some((self.cycles() - before) as u32)
    }
}

#[test]
fn hmcs400() {
    let image = vec![0; 2 * ROM_WORDS];
    Rules::default().check(json::recorded("hmcs400"), || {
        Cpu::new(Part::Hd614140, &image, &mut Board::default()).expect("a whole program")
    });
}
