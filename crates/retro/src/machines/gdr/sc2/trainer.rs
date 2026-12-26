//! Chess on two U880 training computers. Board wiring follows the MAME
//! ddr/lc80.cpp and ddr/poly880.cpp drivers (Curt Coder and hap, BSD-3-Clause).
//! Only the ports used by the chess programs and the LC 80 monitor are wired.

use super::{Io80, Map, Panel, Pins80, Z80Pio};

#[derive(Clone)]
pub(super) struct Trainer {
    pub(super) panel: Panel,
    lc80: bool,
    pio: [Z80Pio; 2],
    mux: u8,
    segments: u8,
}

impl Trainer {
    pub(super) fn new(lc80: bool) -> Self {
        Self {
            panel: Panel::default(),
            lc80,
            pio: [Z80Pio::new(), Z80Pio::new()],
            mux: 0,
            segments: 0,
        }
    }

    pub(super) fn map(&self) -> Map {
        if self.lc80 {
            // A15 is not decoded. The third ROM contains the monitor at C000.
            let mut map = Map::new()
                .window(0..0x2000, 0)
                .rom(0x8000..0xa000, 0, u32::MAX);
            for base in [0, 0x8000] {
                map = map
                    .rom(base + 0x4000..base + 0x5000, 0x2000, u32::MAX)
                    .ram(base + 0x2000..base + 0x4000, 0, 0xfff)
                    .ram(base + 0x6000..base + 0x8000, 0, 0xfff);
            }
            map
        } else {
            Map::new()
                .window(0..0x1000, 0)
                .ram(0x4000..0x8000, 0, 0x3ff)
        }
    }

    fn port(&self, port: u16) -> Option<(usize, u8)> {
        let p = port as u8;
        if self.lc80 {
            match p & 0x1c {
                0x14 => Some((0, p & 3)),
                0x18 => Some((1, p & 3)),
                _ => None,
            }
        } else if p & 0x88 == 0x80 {
            // The Poly interchanges the PIO's port and command select lines.
            Some((usize::from((p >> 2) & 1), ((p & 1) << 1) | ((p >> 1) & 1)))
        } else {
            None
        }
    }

    fn lines(&self) -> u8 {
        self.panel.keys.iter().enumerate().fold(0, |v, (i, &keys)| {
            if keys & self.mux == 0 { v } else { v | 1 << i }
        })
    }
}

impl Io80 for Trainer {
    fn input(&mut self, _pins: &mut Pins80, port: u16) -> u8 {
        let Some((chip, offset)) = self.port(port) else {
            return 0xff;
        };
        let pins = match (self.lc80, chip, offset) {
            (true, 1, 1) => !self.lines() << 4,
            (true, 0, 1) => 0,
            (false, 0, 1) => 0x4c | (self.lines() << 4),
            _ => 0xff,
        };
        self.pio[chip].read(offset, pins)
    }
    fn output(&mut self, _pins: &mut Pins80, port: u16, value: u8) {
        if !self.lc80 && port & 0xa0 == 0xa0 {
            self.mux = value;
        }
        let Some((chip, offset)) = self.port(port) else {
            return;
        };
        if let Some((out, data)) = self.pio[chip].write(offset, value)
            && chip == 0
        {
            if out == 0 {
                let (bits, pins) = if self.lc80 {
                    ([2, 0, 5, 7, 6, 1, 3], !data)
                } else {
                    ([5, 7, 2, 1, 0, 6, 4], data)
                };
                self.segments = bits
                    .into_iter()
                    .enumerate()
                    .fold(0, |v, (i, b)| v | ((pins >> b) & 1) << i);
            } else if self.lc80 {
                self.mux = !data >> 2;
            }
        }
    }
    fn sample(&mut self) {
        self.panel
            .display
            .sample(u32::from(self.mux), u32::from(self.segments));
    }
}

/// Row of the selected PIO port and column mask for each physical key.
pub(super) fn line_bit(key: super::Key, model: super::Model) -> Option<(usize, u8)> {
    use super::{Key, Model};
    if model == Model::Lc80E {
        return Some(match key {
            Key::Number(6) => (1, 32),
            Key::Number(n @ 0..=9) => (usize::from(3 - n % 4), 2 << (n / 4)),
            Key::C => (3, 16),
            Key::Enter => (3, 1),
            Key::Level => (3, 32),
            Key::White => (0, 32),
            Key::Switch => (2, 32),
            _ => return None,
        });
    }
    Some(match key {
        Key::Number(n @ 1..=8) => [
            (1, 8),
            (1, 2),
            (1, 4),
            (3, 1),
            (3, 8),
            (3, 2),
            (3, 4),
            (1, 16),
        ][usize::from(n - 1)],
        Key::Enter => (3, 64),
        Key::Clear => (3, 128),
        Key::View => (3, 32),
        Key::C => (3, 16),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cpu::bus8::Memory;
    use crate::machines::gdr::sc2::{Key, Model};

    #[test]
    fn lc80_monitor_and_ram_decode() {
        let map = Trainer::new(true).map();
        let mut rom = [0; 0x3000];
        rom[0x2800] = 0x42;
        let mut ram = [0; 0x1000];
        let mut memory = Memory::new(&map, &rom, &mut ram);
        assert_eq!(memory.read(0xc800), Some(0x42));
        assert_eq!(memory.read(0x4800), Some(0x42));
        assert!(!memory.write(0xc800, 0));
        assert!(memory.write(0x2123, 0xab));
        for address in [0x3123, 0x6123, 0xa123, 0xf123] {
            assert_eq!(memory.read(address), Some(0xab));
        }
    }

    #[test]
    fn lc80_reads_the_six_key_on_the_address_column() {
        let mut io = Trainer::new(true);
        let mut pins = Pins80::default();
        let (row, mask) = line_bit(Key::Number(6), Model::Lc80E).expect("six");
        io.panel.keys[row] = mask;
        io.output(&mut pins, 0x77, 0x0f); // PIO 1 B output
        io.output(&mut pins, 0x75, 0xfb);
        assert_eq!(io.input(&mut pins, 0x79), 0xf0);
        io.output(&mut pins, 0x75, 0x7f);
        assert_eq!(io.input(&mut pins, 0x79), 0xd0);
    }

    #[test]
    fn poly_uses_alternate_pio_addressing_and_positive_key_inputs() {
        let mut io = Trainer::new(false);
        let mut pins = Pins80::default();
        let (row, mask) = line_bit(Key::Enter, Model::Poly880S).expect("enter");
        io.panel.keys[row] = mask;
        io.output(&mut pins, 0x81, 0x0f); // PIO 1 A output
        io.output(&mut pins, 0x80, 0x20);
        assert_eq!(io.segments, 1);
        assert_eq!(io.input(&mut pins, 0x82), 0x4c);
        io.output(&mut pins, 0xac, 0x40);
        assert_eq!(io.input(&mut pins, 0x82), 0xcc);
        assert_eq!(io.input(&mut pins, 0x02), 0xff);
    }
}
