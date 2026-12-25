//! The ARM against MAME.

use std::sync::Arc;

use super::super::{Board as Machine, Core, PC};
use super::Pins;
use crate::cpu::tests::{Board, Processor, RAM, Rules, json};

/// The registers of the banks: the suite's name, the mode, the first register it has of its own.
const BANKS: [(&str, usize, usize); 3] = [("fiq", 1, 8), ("irq", 2, 13), ("svc", 3, 13)];

/// The registers as the suite has them: the user mode's, then each other mode's own.
struct Tested {
    core: Core<Pins>,
    user: [u32; 16],
    banks: [[u32; 7]; 4],
}

impl Tested {
    fn new() -> Self {
        let mut core = Core::new(Machine::Saitek, Arc::from([]), Pins);
        core.overlay = false;
        Self {
            core,
            user: [0; 16],
            banks: [[0; 7]; 4],
        }
    }

    fn place(&mut self, register: &str) -> Option<&mut u32> {
        if let Some(n) = register.strip_prefix('r') {
            return self.user.get_mut(n.parse::<usize>().ok()?);
        }
        let (mode, n) = BANKS.iter().find_map(|(name, mode, _)| {
            let n: usize = register.strip_prefix(name)?.parse().ok()?;
            Some((*mode, n.checked_sub(8)?))
        })?;
        self.banks[mode].get_mut(n)
    }

    /// The bank that holds a register while the processor is in a mode.
    fn bank(mode: usize, n: usize) -> usize {
        let own = BANKS.iter().find(|(_, bank, _)| *bank == mode);
        own.filter(|(_, _, first)| n >= *first).map_or(0, |_| mode)
    }
}

impl Processor for Tested {
    fn set(&mut self, register: &str, value: u32) -> bool {
        self.place(register).map(|place| *place = value).is_some()
    }

    fn get(&self, register: &str) -> Option<u32> {
        let mut copy = Self {
            core: self.core.clone(),
            ..*self
        };
        copy.place(register).copied()
    }

    fn step(&mut self, board: &mut Board) -> Option<u32> {
        let regs = &mut self.core.regs;
        regs.pc = self.user[15] & PC;
        regs.r[..8].copy_from_slice(&self.user[..8]);
        regs.r[15] = self.user[15] & !PC;
        let mode = regs.r[15] as usize & 3;
        self.banks[0].copy_from_slice(&self.user[8..15]);
        regs.banks = self.banks;
        for n in 8..15 {
            regs.r[n] = self.banks[Self::bank(mode, n)][n - 8];
        }
        for (address, value) in board.cells(RAM) {
            self.core.ram[address as usize] = value as u8;
        }

        let clocks = self.core.step().ok()?;

        let regs = &self.core.regs;
        let mode = regs.r[15] as usize & 3;
        self.banks = regs.banks;
        for n in 8..15 {
            self.banks[Self::bank(mode, n)][n - 8] = regs.r[n];
        }
        self.user[..8].copy_from_slice(&regs.r[..8]);
        self.user[8..15].copy_from_slice(&self.banks[0]);
        self.user[15] = regs.r[15] | regs.pc;
        board.found(RAM, 0, &self.core.ram);
        Some(clocks)
    }
}

#[test]
fn arm() {
    Rules::default().check(json::recorded("arm"), Tested::new);
}
