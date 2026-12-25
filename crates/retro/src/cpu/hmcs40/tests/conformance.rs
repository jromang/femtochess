//! The HMCS40 family against MAME.

use super::super::{Bus, Cpu, Part, ROM_WORDS, rom_image};
use crate::cpu::tests::{Board, Processor, RAM, Rules, json};

impl Bus for Board {}

impl Processor for Cpu {
    fn set(&mut self, register: &str, value: u32) -> bool {
        let digit = value as u8;
        match register {
            "pc" => self.pc = value as u16,
            "a" => self.a = digit,
            "b" => self.b = digit,
            "x" => self.x = digit,
            "y" => self.y = digit,
            "spx" => self.spx = digit,
            "spy" => self.spy = digit,
            "c" => self.c = digit,
            "s" => self.s = value != 0,
            _ => return false,
        }
        true
    }

    fn get(&self, register: &str) -> Option<u32> {
        Some(match register {
            "pc" => self.pc.into(),
            "a" => self.a.into(),
            "b" => self.b.into(),
            "x" => self.x.into(),
            "y" => self.y.into(),
            "spx" => self.spx.into(),
            "spy" => self.spy.into(),
            "c" => self.c.into(),
            "s" => self.s.into(),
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
            self.set_ram(address as u8, value as u8);
        }
        let cycles = Cpu::step(self, board);
        // Where the suite reads or writes a mirror of a place, it is that address that counts.
        let mut held = self.ram;
        let given = board.cells(RAM);
        for (address, _) in &given {
            held[self.part.ram_index(*address as u8)] = 0;
        }
        for (address, _) in &given {
            held[*address as usize] = self.ram(*address as u8);
        }
        board.found(RAM, 0, &held);
        Some(cycles)
    }
}

#[test]
fn hmcs44() {
    Rules::default().check(json::recorded("hmcs44"), || {
        Cpu::new(Part::Cmos, rom_image(&[]), &mut Board::default())
    });
}

#[test]
fn hmcs46() {
    Rules::default().check(json::recorded("hmcs46"), || {
        Cpu::new(Part::Hd44840, rom_image(&[]), &mut Board::default())
    });
}
