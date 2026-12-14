//! The Intel 8255 programmable peripheral interface in mode 0, as MAME has it
//! (`src/devices/machine/i8255.cpp`, BSD-3-Clause, copyright Curt Coder): three 8-bit ports,
//! A, B and C (C in two halves), each an input or an output as the control word says. The
//! Fidelity machines on a Z80 or an 8080 drive their keys and displays through one. Modes 1
//! and 2 (strobed transfers) are not modelled: the chess machines use mode 0 only.

/// The control word's bits.
const PORT_C_LOWER_INPUT: u8 = 0x01;
const PORT_B_INPUT: u8 = 0x02;
const PORT_C_UPPER_INPUT: u8 = 0x08;
const PORT_A_INPUT: u8 = 0x10;
const MODE_SET: u8 = 0x80;

/// An 8255: its control word and output latches.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct I8255 {
    control: u8,
    output: [u8; 3],
    /// What a port's pins show while it is an input (MAME's `tri` callbacks): A, B, C.
    floating: [u8; 3],
}

impl I8255 {
    /// The chip after a reset (every port an input), its input pins showing `floating` (A, B,
    /// C) to the outputs' side.
    pub(crate) fn new(floating: [u8; 3]) -> I8255 {
        I8255 {
            control: 0x9b,
            output: [0; 3],
            floating,
        }
    }

    /// The pins of port C that are outputs.
    #[inline]
    fn c_outputs(&self) -> u8 {
        let mut mask = 0;
        if self.control & PORT_C_LOWER_INPUT == 0 {
            mask |= 0x0f;
        }
        if self.control & PORT_C_UPPER_INPUT == 0 {
            mask |= 0xf0;
        }
        mask
    }

    /// The pins of `port` (0 A, 1 B, 2 C) that are outputs.
    #[inline]
    fn outputs(&self, port: usize) -> u8 {
        match port {
            0 if self.control & PORT_A_INPUT == 0 => 0xff,
            1 if self.control & PORT_B_INPUT == 0 => 0xff,
            2 => self.c_outputs(),
            _ => 0,
        }
    }

    /// What the pins of `port` (0 A, 1 B, 2 C) show to the board: the output latch where they
    /// are outputs, the floating level elsewhere.
    #[inline]
    pub(crate) fn pins(&self, port: usize) -> u8 {
        let port = port.min(2);
        let mask = self.outputs(port);
        (self.output[port] & mask) | (self.floating[port] & !mask)
    }

    /// Reads register `offset` (0 to 3); `input` is what the board puts on that port's pins.
    #[inline]
    pub(crate) fn read(&self, offset: u8, input: u8) -> u8 {
        match offset & 3 {
            3 => self.control,
            port => {
                let port = usize::from(port);
                let mask = self.outputs(port);
                (self.output[port] & mask) | (input & !mask)
            }
        }
    }

    /// Writes register `offset` (0 to 3); returns the ports whose pins may have changed (bit 0
    /// A, bit 1 B, bit 2 C).
    #[inline]
    pub(crate) fn write(&mut self, offset: u8, data: u8) -> u8 {
        match offset & 3 {
            3 => {
                if data & MODE_SET != 0 {
                    // A mode set clears the output latches.
                    self.control = data;
                    self.output = [0; 3];
                    0b111
                } else {
                    let bit = 1 << (data >> 1 & 7);
                    if data & 1 != 0 {
                        self.output[2] |= bit;
                    } else {
                        self.output[2] &= !bit;
                    }
                    0b100
                }
            }
            2 => {
                self.output[2] = data;
                0b100
            }
            port => {
                // A byte written to an input port is lost.
                let port = usize::from(port);
                if self.outputs(port) == 0 {
                    return 0;
                }
                self.output[port] = data;
                1 << port
            }
        }
    }
}
