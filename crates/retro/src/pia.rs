//! A Motorola 6821 (or 6520) PIA as the chess machines use it, after MAME's
//! `src/devices/machine/6821pia.cpp` (BSD-3-Clause, copyright Aaron Giles, Nathan Woods): two
//! 8-bit ports with their data direction registers, the control registers that choose between a
//! port and its DDR.
//! Not modelled: CA1/CB1 inputs and the interrupts, which these machines leave unconnected.

/// The PIA's registers.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Pia {
    out_a: u8,
    ddr_a: u8,
    ctl_a: u8,
    out_b: u8,
    ddr_b: u8,
    ctl_b: u8,
}

/// A port the CPU wrote, with what it puts on its pins.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Written {
    None,
    A(u8),
    B(u8),
}

impl Pia {
    /// Port A's pins: its outputs as written, inputs pulled high.
    pub(crate) fn out_a(&self) -> u8 {
        (self.out_a & self.ddr_a) | !self.ddr_a
    }

    /// Port B's outputs; its inputs read as zeros (MAME).
    pub(crate) fn out_b(&self) -> u8 {
        self.out_b & self.ddr_b
    }

    /// Reads register `offset` (0 to 3); `in_a` and `in_b` are the ports' pins.
    #[inline]
    pub(crate) fn read(&self, offset: u16, in_a: u8, in_b: u8) -> u8 {
        match offset & 3 {
            0 if self.ctl_a & 4 != 0 => (in_a & !self.ddr_a) | (self.out_a & self.ddr_a),
            0 => self.ddr_a,
            1 => self.ctl_a,
            2 if self.ctl_b & 4 != 0 => (self.out_b & self.ddr_b) | (in_b & !self.ddr_b),
            2 => self.ddr_b,
            _ => self.ctl_b,
        }
    }

    /// Writes register `offset`: the port written, if one was (a DDR's change counts).
    #[inline]
    pub(crate) fn write(&mut self, offset: u16, value: u8) -> Written {
        match offset & 3 {
            0 => {
                if self.ctl_a & 4 != 0 {
                    self.out_a = value;
                } else {
                    self.ddr_a = value;
                }
                Written::A(self.out_a())
            }
            1 => {
                self.ctl_a = value & 0x3f;
                Written::None
            }
            2 => {
                if self.ctl_b & 4 != 0 {
                    self.out_b = value;
                } else {
                    self.ddr_b = value;
                }
                Written::B(self.out_b())
            }
            _ => {
                self.ctl_b = value & 0x3f;
                Written::None
            }
        }
    }
}
