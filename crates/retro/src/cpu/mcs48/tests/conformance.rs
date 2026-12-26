//! The MCS-48 against MAME.

use super::super::{Bus, CLOCKS_PER_CYCLE, Cpu, PRESCALER_MASK, Part, TIMER_SHIFT};
use crate::cpu::tests::{Board, Processor, Rules, json};

impl Bus for Board {
    fn program_read(&mut self, address: u16) -> u8 {
        self.read(address.into())
    }

    fn data_read(&mut self, address: u8) -> u8 {
        self.cell("external", address.into()) as u8
    }

    fn data_write(&mut self, address: u8, value: u8) {
        self.set_cell("external", address.into(), value.into());
    }
}

impl Processor for Cpu {
    fn set(&mut self, register: &str, value: u32) -> bool {
        match register {
            "a" => self.a = value as u8,
            "pc" => self.pc = value as u16,
            "p1" => self.p1 = value as u8,
            "p2" => self.p2 = value as u8,
            "psw" => {
                self.psw = value as u8;
                self.update_bank();
            }
            "f1" => self.f1 = value != 0,
            "a11" => self.a11 = value as u16,
            "timer" => {
                let prescaler = self.timer & PRESCALER_MASK;
                self.timer = (value as u16) << TIMER_SHIFT | prescaler;
            }
            "prescaler" => self.timer = self.timer & !PRESCALER_MASK | value as u16,
            "timer_flag" => self.timer_flag = value != 0,
            "timer_overflow" => self.timer_overflow = value != 0,
            "timecount" => self.timecount = value as u8,
            "timer_irq" => self.timer_irq_enabled = value != 0,
            "external_irq" => self.external_irq_enabled = value != 0,
            "in_interrupt" => self.irq_in_progress = value != 0,
            _ => return false,
        }
        true
    }

    fn get(&self, register: &str) -> Option<u32> {
        Some(match register {
            "a" => self.a.into(),
            "pc" => self.pc.into(),
            "p1" => self.p1.into(),
            "p2" => self.p2.into(),
            "psw" => self.psw.into(),
            "f1" => self.f1.into(),
            "a11" => self.a11.into(),
            "timer" => (self.timer >> TIMER_SHIFT).into(),
            "prescaler" => (self.timer & PRESCALER_MASK).into(),
            "timer_flag" => self.timer_flag.into(),
            "timer_overflow" => self.timer_overflow.into(),
            "timecount" => self.timecount.into(),
            "timer_irq" => self.timer_irq_enabled.into(),
            "external_irq" => self.external_irq_enabled.into(),
            "in_interrupt" => self.irq_in_progress.into(),
            _ => return None,
        })
    }

    fn step(&mut self, board: &mut Board) -> Option<u32> {
        for (address, value) in board.cells("data") {
            self.ram_mut()[address as usize] = value as u8;
        }
        let clocks = Cpu::step(self, board);
        board.found("data", 0, self.ram());
        Some(clocks / CLOCKS_PER_CYCLE)
    }
}

#[test]
fn mcs48() {
    Rules::default().check(json::recorded("mcs48"), || Cpu::new(Part::I8050));
}
