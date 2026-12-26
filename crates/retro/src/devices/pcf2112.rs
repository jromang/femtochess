//! Philips' PCF2112 LCD driver, as the Mephisto Super Mondial and Monte Carlo feed their two
//! 4-digit displays and the Mondial 68000XL its one, a bit at a time. It follows MAME's device
//! (`src/devices/video/pcf2100.cpp`, BSD-3-Clause, copyright hap): with DLEN high, each rising
//! edge of CLB shifts in a bit (a leading 0, 32 segments, the load bit); with DLEN low, a rising
//! edge loads the 32 segments if all 34 bits came and the load bit is set.

/// The driver's shift register and its segments.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Pcf2112 {
    shift: u64,
    count: u8,
    /// The segments shown.
    segments: u32,
    clb: bool,
    data: bool,
    dlen: bool,
}

impl Pcf2112 {
    #[inline]
    pub(crate) fn set_data(&mut self, state: bool) {
        self.data = state;
    }

    #[inline]
    pub(crate) fn set_dlen(&mut self, state: bool) {
        self.dlen = state;
    }

    /// The clock line: a bit in, or the segments loaded, on its rising edge.
    pub(crate) fn set_clb(&mut self, state: bool) {
        let rise = state && !self.clb;
        self.clb = state;
        if !rise {
            return;
        }
        if self.dlen {
            // A leading 0 first; nothing past the 34 bits.
            if (self.data && self.count == 0) || self.count > 34 {
                return;
            }
            self.shift |= u64::from(self.data) << self.count;
            self.count += 1;
        } else {
            if self.count == 34 && self.shift & (1 << 33) != 0 {
                self.segments = (self.shift >> 1) as u32;
            }
            self.shift = 0;
            self.count = 0;
        }
    }

    /// The four digits, as 7-segment patterns (bit 0: segment a … bit 6: g, bit 7: the dot),
    /// in the order of MAME's outputs.
    pub(crate) fn digits(&self) -> [u8; 4] {
        [0, 1, 2, 3].map(|i| {
            let x = (self.segments >> (8 * i)) as u8;
            // MAME's bitswap<8>(x, 7,4,5,0,1,2,3,6).
            let bit = |n: u8| (x >> n) & 1;
            bit(6)
                | bit(3) << 1
                | bit(2) << 2
                | bit(1) << 3
                | bit(0) << 4
                | bit(5) << 5
                | bit(4) << 6
                | bit(7) << 7
        })
    }
}

/// The two drivers of the Super Mondials' and the Monte Carlo's displays, on the outputs of a
/// 74259 latch set one at a time: data on 4, the clock on 6, DLEN on 7 (the upper display) and 5
/// (the lower); the first four select the keys.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Displays {
    latch: u8,
    upper: Pcf2112,
    lower: Pcf2112,
}

impl Displays {
    /// Sets the latch's output `output` (0 to 7).
    pub(crate) fn set(&mut self, output: u16, on: bool) {
        let bit = 1 << (output & 7);
        self.latch = if on {
            self.latch | bit
        } else {
            self.latch & !bit
        };
        match output & 7 {
            4 => {
                self.upper.set_data(on);
                self.lower.set_data(on);
            }
            5 => self.lower.set_dlen(on),
            6 => {
                self.upper.set_clb(on);
                self.lower.set_clb(on);
            }
            7 => self.upper.set_dlen(on),
            _ => {}
        }
    }

    /// The latch's outputs, a bit each.
    pub(crate) fn latch(&self) -> u8 {
        self.latch
    }

    /// The digits of the upper display, then of the lower.
    pub(crate) fn digits(&self) -> [u8; 8] {
        let ([a, b, c, d], [e, f, g, h]) = (self.upper.digits(), self.lower.digits());
        [a, b, c, d, e, f, g, h]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Sends 34 bits, then loads them.
    fn send(lcd: &mut Pcf2112, segments: u32) {
        lcd.set_dlen(true);
        let bits = (u64::from(segments) << 1) | (1 << 33);
        for i in 0..34 {
            lcd.set_data(bits >> i & 1 != 0);
            lcd.set_clb(true);
            lcd.set_clb(false);
        }
        lcd.set_dlen(false);
        lcd.set_clb(true);
        lcd.set_clb(false);
    }

    #[test]
    fn segments_are_loaded_after_34_bits() {
        let mut lcd = Pcf2112::default();
        send(&mut lcd, 0x0000_0040);
        // Bit 6 of the first byte is segment a of the first digit.
        assert_eq!(lcd.digits(), [0x01, 0, 0, 0]);
        send(&mut lcd, 0x8000_0000);
        assert_eq!(lcd.digits(), [0, 0, 0, 0x80]);
    }

    #[test]
    fn a_leading_one_is_refused() {
        let mut lcd = Pcf2112::default();
        lcd.set_dlen(true);
        lcd.set_data(true);
        lcd.set_clb(true);
        lcd.set_clb(false);
        lcd.set_dlen(false);
        lcd.set_clb(true);
        assert_eq!(lcd.digits(), [0; 4]);
    }

    #[test]
    fn each_display_loads_its_own_digits() {
        let mut displays = Displays::default();
        for (dlen, segments) in [(7, 0x40u32), (5, 0x4000_0000)] {
            displays.set(dlen, true);
            let bits = (u64::from(segments) << 1) | (1 << 33);
            for i in 0..34 {
                displays.set(4, bits >> i & 1 != 0);
                displays.set(6, true);
                displays.set(6, false);
            }
            displays.set(dlen, false);
            displays.set(6, true);
            displays.set(6, false);
        }
        assert_eq!(displays.digits(), [1, 0, 0, 0, 0, 0, 0, 1]);
        displays.set(2, true);
        assert_eq!(displays.latch() & 0x0f, 4);
    }
}
