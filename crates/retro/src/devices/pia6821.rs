//! Motorola's 6821 PIA (or MOS's 6520), after MAME's `src/devices/machine/6821pia.cpp`
//! (BSD-3-Clause, copyright Aaron Giles, Nathan Woods): two 8-bit ports with their data direction
//! registers, the control registers that choose between a port and its DDR; CA1 and CB1 as inputs
//! whose edges raise a flag; CA2 and CB2 as outputs, set by the program or strobed by an access.
//!
//! Not modelled: CA2 and CB2 as inputs, and the interrupts, which these machines leave
//! unconnected.

/// The PIA's registers and lines. The ports' inputs are the machine's: it gives them to each
/// reading, `0xff` where nothing drives port A (it pulls up) and usually 0 on port B (MAME).
#[derive(Clone, Copy, Debug)]
pub(crate) struct Pia6821 {
    out_a: u8,
    ddr_a: u8,
    ctl_a: u8,
    out_b: u8,
    ddr_b: u8,
    ctl_b: u8,
    /// The flags of CA1's and CB1's active edges.
    edge_a: bool,
    edge_b: bool,
    ca1: bool,
    cb1: bool,
    ca2: bool,
    cb2: bool,
}

impl Default for Pia6821 {
    /// After a reset: CA2, an input then, pulled up.
    fn default() -> Self {
        Pia6821 {
            out_a: 0,
            ddr_a: 0,
            ctl_a: 0,
            out_b: 0,
            ddr_b: 0,
            ctl_b: 0,
            edge_a: false,
            edge_b: false,
            ca1: false,
            cb1: false,
            ca2: true,
            cb2: false,
        }
    }
}

/// What an access changed of the PIA's outputs (a port written counts, even with its value).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Changed {
    pub(crate) a: bool,
    pub(crate) b: bool,
    pub(crate) ca2: bool,
    pub(crate) cb2: bool,
}

impl Changed {
    pub(crate) fn any(self) -> bool {
        self != Changed::default()
    }
}

impl Pia6821 {
    /// Port A's pins: its outputs, and `inputs` where it has none.
    #[inline]
    pub(crate) fn port_a(&self, inputs: u8) -> u8 {
        (self.out_a & self.ddr_a) | (inputs & !self.ddr_a)
    }

    /// Port B's pins: its outputs, and `inputs` where it has none.
    #[inline]
    pub(crate) fn port_b(&self, inputs: u8) -> u8 {
        (self.out_b & self.ddr_b) | (inputs & !self.ddr_b)
    }

    pub(crate) fn ca2(&self) -> bool {
        self.ca2
    }

    pub(crate) fn cb2(&self) -> bool {
        self.cb2
    }

    /// Reads register `reg` (0 to 3), the ports' inputs `in_a` and `in_b`; with what it changed.
    #[inline]
    pub(crate) fn read(&mut self, reg: u16, in_a: u8, in_b: u8) -> (u8, Changed) {
        let mut changed = Changed::default();
        let value = match reg & 3 {
            0 if self.ctl_a & 4 != 0 => {
                self.edge_a = false;
                // CA2 as a read strobe: low until CA1's edge, or for a cycle.
                if self.ctl_a & 0x30 == 0x20 {
                    changed.ca2 = self.ca2;
                    self.ca2 = self.ctl_a & 8 != 0;
                }
                self.port_a(in_a)
            }
            0 => self.ddr_a,
            1 => self.ctl_a | u8::from(self.edge_a) << 7,
            2 if self.ctl_b & 4 != 0 => {
                // CB2 as a write strobe, low until CB1's edge: seen by this reading.
                if self.edge_b && self.ctl_b & 0x18 == 0 && !self.cb2 {
                    self.cb2 = true;
                    changed.cb2 = true;
                }
                self.edge_b = false;
                self.port_b(in_b)
            }
            2 => self.ddr_b,
            _ => self.ctl_b | u8::from(self.edge_b) << 7,
        };
        (value, changed)
    }

    /// Writes register `reg`; what it changed.
    #[inline]
    pub(crate) fn write(&mut self, reg: u16, value: u8) -> Changed {
        let mut changed = Changed::default();
        match reg & 3 {
            0 => {
                if self.ctl_a & 4 != 0 {
                    self.out_a = value;
                } else {
                    self.ddr_a = value;
                }
                changed.a = true;
            }
            1 => {
                self.ctl_a = value & 0x3f;
                // High but where the program sets it low: a strobe at rest, an input pulled up.
                let level = self.ctl_a & 0x30 != 0x30 || self.ctl_a & 8 != 0;
                changed.ca2 = self.ca2 != level;
                self.ca2 = level;
            }
            2 => {
                if self.ctl_b & 4 != 0 {
                    self.out_b = value;
                    if self.ctl_b & 0x10 == 0 {
                        self.cb2 = self.ctl_b & 8 != 0;
                        changed.cb2 = true;
                    }
                } else {
                    self.ddr_b = value;
                }
                changed.b = true;
            }
            _ => {
                self.ctl_b = value & 0x3f;
                let level = self.ctl_b & 0x10 == 0 || self.ctl_b & 8 != 0;
                changed.cb2 = self.cb2 != level;
                self.cb2 = level;
            }
        }
        changed
    }

    /// CA1's level: its active edge (bit 1 of the control register: rising, else falling)
    /// raises its flag.
    #[inline]
    pub(crate) fn set_ca1(&mut self, level: bool) {
        if level != self.ca1 && level == (self.ctl_a & 2 != 0) {
            self.edge_a = true;
        }
        self.ca1 = level;
    }

    /// CB1's level, as [`Pia6821::set_ca1`]'s.
    #[inline]
    pub(crate) fn set_cb1(&mut self, level: bool) {
        if level != self.cb1 && level == (self.ctl_b & 2 != 0) {
            self.edge_b = true;
        }
        self.cb1 = level;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: Changed = Changed {
        a: true,
        b: false,
        ca2: false,
        cb2: false,
    };

    #[test]
    fn a_control_bit_chooses_the_direction_or_the_port() {
        let mut pia = Pia6821::default();
        assert_eq!(pia.write(0, 0x0f), A); // four outputs
        assert_eq!(pia.read(0, 0xff, 0).0, 0x0f);
        assert_eq!(pia.write(1, 0x04), Changed::default());
        assert_eq!(pia.write(0, 0xa5), A);
        assert_eq!(pia.port_a(0xff), 0xf5);
        assert_eq!(pia.read(0, 0x3c, 0).0, 0x35);
        assert_eq!(pia.read(1, 0, 0).0, 0x04);
        // Port B, its inputs low.
        pia.write(2, 0xf0);
        pia.write(3, 0x34);
        assert!(pia.write(2, 0xff).b);
        assert_eq!(pia.port_b(0), 0xf0);
        assert_eq!(pia.read(2, 0, 0x81).0, 0xf1);
    }

    #[test]
    fn the_active_edge_raises_a_flag_until_the_port_is_read() {
        let mut pia = Pia6821::default();
        pia.write(1, 0x06); // the rising edge
        pia.set_ca1(true);
        assert_eq!(pia.read(1, 0, 0).0, 0x86);
        pia.read(0, 0, 0);
        assert_eq!(pia.read(1, 0, 0).0, 0x06);
        pia.set_ca1(false);
        assert_eq!(pia.read(1, 0, 0).0, 0x06);
        pia.set_cb1(true);
        pia.write(3, 0x34); // the falling edge
        pia.set_cb1(false);
        assert_eq!(pia.read(3, 0, 0).0, 0xb4);
    }

    #[test]
    fn the_program_sets_ca2_and_cb2() {
        let mut pia = Pia6821::default();
        assert!(pia.ca2());
        assert!(pia.write(1, 0x34).ca2);
        assert!(!pia.ca2());
        assert!(!pia.write(1, 0x34).any());
        assert!(pia.write(1, 0x3c).ca2);
        assert!(pia.ca2());
        assert!(pia.write(3, 0x3c).cb2);
        assert!(pia.cb2());
    }

    #[test]
    fn a_read_strobes_ca2_and_a_write_cb2() {
        let mut pia = Pia6821::default();
        pia.write(1, 0x24);
        assert!(pia.read(0, 0, 0).1.ca2);
        assert!(!pia.ca2());
        pia.write(3, 0x24);
        assert!(pia.cb2());
        assert!(pia.write(2, 1).cb2);
        assert!(!pia.cb2());
        // CB1's edge, then the port read, end it.
        pia.set_cb1(true);
        pia.set_cb1(false);
        assert!(pia.read(2, 0, 0).1.cb2);
        assert!(pia.cb2());
    }
}
