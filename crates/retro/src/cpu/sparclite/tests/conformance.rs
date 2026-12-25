//! The SPARClite against MAME.

use super::super::{Core, RAM as RAM_START, ROM};
use super::Pins;
use crate::cpu::tests::{Board, Known, Processor, RAM, Rules, json};

/// The processor, and its eight windows of registers as the suite has them.
struct Tested {
    core: Core<Pins>,
    windows: [u32; 128],
}

impl Tested {
    /// Where the current window's register is among the windows' (its outs first).
    fn place(&self, register: usize) -> usize {
        let window = (self.core.cpu.psr & 7) as usize;
        (16 * window + register - 8) % 128
    }
}

/// A memory's cells as the core's words.
fn words(cells: &[(u32, u32)], ram: &mut [u32]) {
    for (address, value) in cells {
        let at = address - RAM_START;
        let shift = 8 * (3 - at % 4);
        let word = &mut ram[at as usize / 4];
        *word = *word & !(0xff << shift) | value << shift;
    }
}

impl Processor for Tested {
    fn set(&mut self, register: &str, value: u32) -> bool {
        let cpu = &mut self.core.cpu;
        match register {
            "pc" => cpu.pc = value,
            "npc" => cpu.npc = value,
            "psr" => cpu.psr = value,
            "wim" => cpu.wim = value,
            "tbr" => cpu.tbr = value,
            "y" => cpu.y = value,
            _ => match (register.split_at(1).0, register[1..].parse::<usize>()) {
                ("g", Ok(n)) => cpu.regs[n] = value,
                ("w", Ok(n)) => self.windows[n] = value,
                _ => return false,
            },
        }
        true
    }

    fn get(&self, register: &str) -> Option<u32> {
        let cpu = &self.core.cpu;
        Some(match register {
            "pc" => cpu.pc,
            "npc" => cpu.npc,
            "psr" => cpu.psr,
            "wim" => cpu.wim,
            "tbr" => cpu.tbr,
            "y" => cpu.y,
            _ => match (register.split_at(1).0, register[1..].parse::<usize>()) {
                ("g", Ok(n)) => cpu.regs[n],
                ("w", Ok(n)) => self.windows[n],
                _ => return None,
            },
        })
    }

    fn step(&mut self, board: &mut Board) -> Option<u32> {
        self.core.cpu.regs[32..].copy_from_slice(&self.windows);
        for register in 8..32 {
            self.core.cpu.regs[register] = self.windows[self.place(register)];
        }
        let given = [board.cells(RAM), board.cells("data")];
        for cells in &given {
            words(cells, &mut self.core.ram);
        }

        let clocks = self.core.step().ok()?;

        self.windows.copy_from_slice(&self.core.cpu.regs[32..]);
        for register in 8..32 {
            self.windows[self.place(register)] = self.core.cpu.regs[register];
        }
        let words = self.core.ram.iter();
        let mut held: Vec<u8> = words.flat_map(|word| word.to_be_bytes()).collect();
        // The program is there too: the suite has it apart.
        for (address, _) in &given[0] {
            held[(address - RAM_START) as usize] = 0;
        }
        board.found("data", RAM_START, &held);
        Some(clocks)
    }
}

#[test]
fn sparclite() {
    let chips = vec![0; ROM];
    Rules {
        known: &[
            Known {
                kinds: "ldstub,taddcc,tsubcc,ticc",
                field: "stopped",
                bits: 0,
                why: "the module's program has none of them: the core stops at one",
            },
            Known {
                kinds: "wrwim",
                field: "wim",
                bits: 0x80,
                why: "MAME keeps 7 bits; the processor has 8 windows, and the manual a bit for each",
            },
        ],
        ..Rules::default()
    }
    .check(json::recorded("sparclite"), || Tested {
        core: Core::new(&chips, Pins::default()),
        windows: [0; 128],
    });
}
