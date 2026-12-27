//! Excalibur Mirage 702E, following MAME excalibur/mirage.cpp at e26608f1 (BSD-3-Clause, hap).
//! The encoder A phases drive IRQ1 and IRQ2. B tells the program the direction.

use super::Panel;
use crate::cpu::h8::{Board, Core, Part};
use crate::devices::gantry::{Drive, Layout};
use crate::follow::Halt;
use crate::rom::VerifiedSet;

pub(super) const CLOCK: u32 = 10_000_000;

#[derive(Clone, Debug)]
pub(super) struct Wiring {
    pub panel: Panel,
    files: u16,
    buttons: u8,
}

impl Board for Wiring {
    fn read_port(&mut self, _: u64, port: u8) -> u8 {
        let x = self.panel.gantry.x.quad();
        let y = self.panel.gantry.y.quad();
        match port {
            4 => {
                let mut data = self.panel.switches.on_files(self.files as u8);
                if self.buttons & 1 != 0 {
                    data |= self.panel.keys as u8;
                }
                if self.buttons & 2 != 0 {
                    data |= (self.panel.keys >> 8) as u8;
                }
                !(data & 0xf0 | data.reverse_bits() >> 4)
            }
            5 => !((y & 2) << 4),
            6 => !((x & 1) << 5 | (y & 1) << 6),
            7 => !((x & 2) << 2),
            _ => 0xff,
        }
    }

    fn write_port(&mut self, now: u64, port: u8, data: u8, _: u8) {
        let g = &mut self.panel.gantry;
        match port {
            1 => self.files = (self.files & !0x3fc) | (u16::from(!data.reverse_bits()) << 2),
            2 => self.files = (self.files & !3) | u16::from((!data & 3).reverse_bits() >> 6),
            5 => g.y.drive(
                now,
                Drive::from_pins(((data >> 4) & 1) << ((data >> 3) & 1)),
            ),
            6 => self.buttons = !data & 3,
            7 => {
                g.x.drive(
                    now,
                    Drive::from_pins(((data >> 5) & 1) << ((data >> 4) & 1)),
                );
                g.energise(data & 0x40 != 0);
            }
            _ => {}
        }
    }
}

pub(super) fn core(set: &VerifiedSet) -> Core<Wiring> {
    let panel = Panel::new(Layout::Mirage, CLOCK);
    Core::new(
        Part::H83256,
        set.bytes(),
        CLOCK,
        Wiring {
            panel,
            files: 0,
            buttons: 0,
        },
    )
}

pub(super) fn run(
    core: &mut Core<Wiring>,
    seconds: f64,
    stop: &dyn Fn() -> bool,
) -> Result<(), Halt> {
    let end = core.cycles() + (seconds * f64::from(CLOCK)) as u64;
    // The CPU can start a motor from a port write in the middle of a slice.
    // Bound the slice below half the time to the first encoder edge.
    while core.cycles() < end {
        if stop() {
            return Err(Halt::Stopped);
        }
        let until = end.min(core.cycles() + (1 << 17));
        while core.cycles() < until {
            let limit = until.min(core.cycles() + 2048);
            let edge = core.board.panel.gantry.next_edge();
            core.run_until(edge.map_or(limit, |at| at.min(limit)))?;
            let now = core.cycles();
            if edge.is_some_and(|at| at <= now) {
                let g = &mut core.board.panel.gantry;
                g.x.step(now);
                g.y.step(now);
                let x = g.x.quad();
                let y = g.y.quad();
                core.set_irq(1, x & 1 != 0);
                core.set_irq(2, y & 1 != 0);
            }
        }
    }
    Ok(())
}
