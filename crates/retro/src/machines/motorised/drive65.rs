//! The Grand Master's three interrupt latches and the Phantoms' motor
//! interlock. Wiring after MAME miltonbradley/grandmaster.cpp and
//! fidelity/phantom.cpp at e26608f1 (BSD-3-Clause, hap and Sandro Ronco).

use super::{Model, Panel};
use crate::cpu::bus65::{Io65, Mem, Memory, Pins};
use crate::cpu::run::m6502::{Chip, Core, Hardware};
use crate::devices::gantry::{Drive, Layout};
use crate::rom::VerifiedSet;

const CLOCK: u32 = 4_915_200;
const MASTER: u32 = 1_790_000;

#[derive(Clone, Debug)]
enum Circuit {
    Grand,
    Phantom,
    Chesster { second: u8, sample: u64 },
}

#[derive(Clone, Debug)]
pub(super) struct Wiring {
    pub panel: Panel,
    circuit: Circuit,
    select: u8,
    bank: usize,
    irq: u8,
    brake: u8,
    tick: u64,
}

const X: u8 = 1;
const Y: u8 = 2;
const TIMER: u8 = 4;

impl Wiring {
    pub(super) fn core(model: Model, set: &VerifiedSet) -> Core<Self> {
        let grand = model == Model::Grand;
        let mut mem = Memory::new(set.bytes().into(), if grand { 2048 } else { 8192 });
        if grand {
            for base in [0, 0x8000] {
                mem.map.ram(base, base + 0x1fff, |a| usize::from(a & 0x7ff));
                mem.map
                    .rom(base + 0x4000, base + 0x7fff, |a| usize::from(a & 0x3fff));
            }
        } else {
            mem.map.ram(0, 0x1fff, usize::from);
            mem.map.rom(0x8000, 0xffff, |a| usize::from(a - 0x8000));
        }
        let (circuit, layout) = match model {
            Model::Grand => (Circuit::Grand, Layout::GrandMaster),
            Model::Chesster => (
                Circuit::Chesster {
                    second: 0,
                    sample: 512,
                },
                Layout::Chesster,
            ),
            Model::Phantom => (Circuit::Phantom, Layout::Phantom),
            Model::Mirage => unreachable!("Mirage uses the H8 board"),
        };
        let wiring = Self {
            panel: Panel::new(layout, if grand { MASTER } else { CLOCK }),
            circuit,
            select: 0,
            bank: 0,
            irq: 0,
            brake: 0,
            tick: if grand { 4096 } else { 8192 },
        };
        Core::new(if grand { Chip::Nmos } else { Chip::Rockwell }, mem, wiring)
    }

    pub(super) fn clock(&self) -> u32 {
        if self.grand() { MASTER } else { CLOCK }
    }

    fn grand(&self) -> bool {
        matches!(self.circuit, Circuit::Grand)
    }

    fn motors(&mut self, pins: &mut Pins, value: u8) {
        let now = pins.now();
        let gantry = &mut self.panel.gantry;
        if self.brake & X == 0 {
            gantry.x.drive(now, Drive::from_pins(value >> 2));
        }
        if self.brake & Y == 0 {
            gantry
                .y
                .drive(now, Drive::from_pins((value & 3).reverse_bits() >> 6));
        }
        gantry.energise(value & 16 != 0);
        if let Some(at) = gantry.next_edge() {
            pins.set_deadline(pins.deadline.min(at));
        }
    }

    fn clear(&mut self, pins: &mut Pins, line: u8) -> u8 {
        self.irq &= !line;
        pins.set_irq(self.irq != 0);
        0xff
    }

    fn master_status(&self) -> u8 {
        let board = &self.panel.gantry;
        let phase = |q: u8| (q ^ (q >> 1)) & 1;
        0xc0 | u8::from(!board.senses_piece())
            | (self.irq & Y)
            | (phase(board.y.quad()) << 2)
            | ((self.irq & X) << 3)
            | (phase(board.x.quad()) << 4)
            | ((self.irq & TIMER) << 3)
    }

    fn master_input(&self, port: u16) -> u8 {
        let row = self.panel.row(self.select);
        let boxes = ((row & 0x500) << 1) | ((row & 0xa00) >> 1);
        let switches = (row & 0xff) | boxes;
        !(switches >> (6 * (6 - port))) as u8 | 0xc0
    }

    fn select(&mut self, pins: &mut Pins, bit: u8, data: u8) {
        let mask = 1 << bit;
        if let Circuit::Chesster { second, .. } = &mut self.circuit {
            self.select = (self.select & !mask) | ((data & 1) << bit);
            *second = (*second & !mask) | (((data >> 1) & 1) << bit);
            if *second & 8 == 0 {
                pins.set_nmi(false);
            }
            self.bank =
                usize::from((self.select >> 4 & 1) | (*second >> 3 & 2) | (self.select >> 3 & 4));
        } else {
            self.select = (self.select & !mask) | (((data >> 1) & 1) << bit);
            self.bank = usize::from(self.select >> 6 & 1);
        }
    }

    fn input(&self, now: u64, port: u8) -> u8 {
        let (mux, motion) = match self.circuit {
            Circuit::Chesster { second, .. } => {
                let pair = |i: u8| (self.select >> i & 1) | ((second >> i & 1) << 1);
                (
                    pair(0) | (pair(1) << 2),
                    u8::from((now / u64::from(CLOCK / 50)) & 255 == 0),
                )
            }
            _ => (self.select & 15, 0),
        };
        let row = self.panel.row(mux);
        let pair = if port < 4 || mux == 8 {
            (row >> (port * 2)) & 3
        } else {
            ((row >> (11 - (port & 1))) & 1) | ((row >> (8 + (port & 1)) & 1) << 1)
        };
        !((pair as u8).reverse_bits() | motion)
    }
}

impl Hardware for Wiring {
    fn next_event(&self) -> u64 {
        let tick = match self.circuit {
            Circuit::Chesster { sample, second } if second & 8 != 0 => self.tick.min(sample),
            _ => self.tick,
        };
        self.panel
            .gantry
            .next_edge()
            .map_or(tick, |at| at.min(tick))
    }

    fn advance(&mut self, pins: &mut Pins, now: u64) {
        let grand = self.grand();
        if now >= self.tick {
            self.tick += if grand { 4096 } else { 8192 };
            self.irq |= TIMER;
            self.brake = 0;
        }
        if let Circuit::Chesster { sample, second } = &mut self.circuit
            && now >= *sample
        {
            *sample = (now | 511) + 1;
            if *second & 8 != 0 {
                pins.set_nmi(true);
            }
        }
        let g = &mut self.panel.gantry;
        for (line, axis) in [(X, &mut g.x), (Y, &mut g.y)] {
            let prev = axis.quad();
            axis.step(now);
            let rise = axis.quad() & !prev;
            if rise & (if grand { 2 } else { 1 }) != 0 {
                self.irq |= line;
                if !grand {
                    self.brake |= line;
                    axis.drive(now, Drive::Off);
                }
            }
        }
        pins.set_irq(self.irq != 0);
    }
}

impl Io65 for Wiring {
    fn read(&mut self, mem: &mut Mem<'_>, addr: u16) -> u8 {
        let port = addr & 7;
        if self.grand() {
            return match port {
                0..=2 => self.clear(mem.pins, [TIMER, X, Y][usize::from(port)]),
                3 => self.master_status(),
                5 | 6 => self.master_input(port),
                _ => 0xff,
            };
        }
        match addr >> 8 {
            0x24 if port < 6 => self.input(mem.pins.now(), port as u8),
            0x24 if port == 6 => {
                0x3f | ((self.panel.gantry.y.quad() & 2) << 5)
                    | ((self.panel.gantry.x.quad() & 2) << 6)
            }
            0x24 => 0x3f | ((self.irq & Y) << 5) | ((self.irq & X) << 7),
            0x25 => self.clear(mem.pins, X),
            0x26 => self.clear(mem.pins, Y),
            0x27 => self.clear(mem.pins, TIMER),
            0x40..=0x7f => mem
                .rom
                .get(0x8000 + self.bank * 0x4000 + usize::from(addr & 0x3fff))
                .copied()
                .unwrap_or(0xff),
            _ => 0xff,
        }
    }

    fn write(&mut self, mem: &mut Mem<'_>, addr: u16, value: u8) {
        let port = addr & 7;
        if self.grand() {
            match port {
                0..=2 => {
                    self.clear(mem.pins, [TIMER, X, Y][usize::from(port)]);
                }
                4 => self.motors(mem.pins, value),
                7 => self.select = value & 15,
                _ => {}
            }
        } else {
            match addr >> 8 {
                0x20 => self.select(mem.pins, port as u8, value),
                0x22 => self.motors(mem.pins, value),
                _ => {}
            }
        }
    }
}
