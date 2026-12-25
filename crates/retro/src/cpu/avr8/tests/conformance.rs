//! The AVR against MAME.

use super::super::{Bus, C, Cpu, N, S, V, flash_image};
use crate::cpu::tests::{Board, Known, Processor, RAM, Rules, json};

impl Bus for Board {}

/// The static RAM's addresses.
const SRAM: std::ops::Range<u16> = 0x100..0x500;

impl Processor for Cpu {
    fn set(&mut self, register: &str, value: u32) -> bool {
        match register {
            // In bytes, as MAME shows it.
            "pc" => self.set_pc((value / 2) as u16),
            "sreg" => self.sreg = value as u8,
            "spl" => self.sp = self.sp & !0xff | value,
            "sph" => self.sp = self.sp & 0xff | value << 8,
            _ => match register.strip_prefix('r').map(str::parse) {
                Some(Ok(n)) => self.set_register(n, value as u8),
                _ => return false,
            },
        }
        true
    }

    fn get(&self, register: &str) -> Option<u32> {
        Some(match register {
            "pc" => u32::from(self.pc()) * 2,
            "sreg" => self.sreg.into(),
            "spl" => self.sp & 0xff,
            "sph" => self.sp >> 8,
            _ => self
                .register(register.strip_prefix('r')?.parse().ok()?)
                .into(),
        })
    }

    fn step(&mut self, board: &mut Board) -> Option<u32> {
        let mut program = vec![0; 0x2000];
        for (address, value) in board.cells("flash") {
            program[address as usize] = value as u8;
        }
        self.flash = Cpu::new(flash_image(&program)).flash;
        for (address, value) in board.cells(RAM) {
            self.poke(address as u16, value as u8);
        }
        let cycles = Cpu::step(self, board);
        let sram: Vec<u8> = SRAM.map(|address| self.peek(address)).collect();
        board.found(RAM, SRAM.start.into(), &sram);
        Some(cycles)
    }
}

#[test]
fn avr8() {
    Rules {
        known: &[
            Known {
                kinds: "lsr,ror",
                field: "sreg",
                bits: u32::from(N | V | S),
                why: "MAME takes N from the operand's bit 7; the data sheet, from the result's",
            },
            Known {
                kinds: "fmul,fmuls,fmulsu",
                field: "sreg",
                bits: u32::from(C),
                why: "MAME takes C after the product's shift; the data sheet, from its bit 15 before",
            },
        ],
        ..Rules::default()
    }
    .check(json::recorded("avr8"), || Cpu::new(flash_image(&[])));
}
