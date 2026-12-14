//! The Zilog Z80 PIO (and the East German U855), as MAME has it
//! (`src/devices/machine/z80pio.cpp`, BSD-3-Clause, copyright Curt Coder): two 8-bit ports, A
//! and B, each in output, input, bidirectional (A only) or bit control mode, with an interrupt
//! of its own: a vector and an enable. In a daisy chain it asks for an interrupt while none of
//! its ports is under service, gives its vector when the CPU acknowledges, and ends the service
//! at RETI.
//!
//! The chess machines use what is here: the ports' modes and data, the strobes of input and
//! output modes (the 555 of the Chess-Master Diamond, the Chess-Master's HALT key), the vector
//! and the daisy chain. Not modelled: bit control mode's interrupt on a logic equation of the
//! inputs (its mask word is taken and ignored), the READY lines' outputs (nothing reads them),
//! the bidirectional mode's handshake on port B.

/// A port's operating mode.
const OUTPUT: u8 = 0;
const INPUT: u8 = 1;
const BIDIRECTIONAL: u8 = 2;
const BIT_CONTROL: u8 = 3;

/// What the next control word is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Next {
    Any,
    /// The data direction of bit control mode: a set bit is an input.
    Directions,
    /// The interrupt mask of bit control mode (ignored).
    Mask,
}

/// One port of the PIO.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Port {
    mode: u8,
    next: Next,
    input: u8,
    output: u8,
    /// Bit control mode's data directions: a set bit is an input.
    directions: u8,
    ready: bool,
    strobe: bool,
    /// Interrupts enabled, pending, under service.
    enabled: bool,
    pending: bool,
    in_service: bool,
    /// The interrupt control word.
    control: u8,
    vector: u8,
}

impl Port {
    fn reset() -> Port {
        Port {
            mode: INPUT,
            next: Next::Any,
            input: 0,
            output: 0,
            directions: 0,
            ready: false,
            strobe: false,
            enabled: false,
            pending: false,
            in_service: false,
            control: 0,
            vector: 0,
        }
    }

    /// The level on the port's pins as the board sees them where the PIO drives them: the
    /// output latch, or in bit control mode the outputs with the inputs high.
    fn pins(&self) -> u8 {
        if self.mode == BIT_CONTROL {
            self.directions | (self.output & !self.directions)
        } else {
            self.output
        }
    }
}

/// A Z80 PIO.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Z80Pio {
    ports: [Port; 2],
}

impl Default for Z80Pio {
    fn default() -> Self {
        Z80Pio::new()
    }
}

/// What a write did to the PIO's outputs: the port whose pins changed (0 A, 1 B) and their
/// level.
pub(crate) type Pins = Option<(usize, u8)>;

impl Z80Pio {
    /// The PIO after a reset: both ports inputs, interrupts disabled.
    pub(crate) fn new() -> Z80Pio {
        Z80Pio {
            ports: [Port::reset(); 2],
        }
    }

    /// The INT line: asserted while a port with interrupts enabled has one pending and none
    /// is under service.
    pub(crate) fn int(&self) -> bool {
        let serving = self.ports.iter().any(|p| p.in_service);
        !serving && self.ports.iter().any(|p| p.enabled && p.pending)
    }

    /// The CPU acknowledges the interrupt: the vector of the first port asking, now under
    /// service.
    pub(crate) fn acknowledge(&mut self) -> u8 {
        for port in &mut self.ports {
            if port.pending {
                port.pending = false;
                port.in_service = true;
                return port.vector;
            }
        }
        0
    }

    /// RETI: the service of the first port under service ends.
    pub(crate) fn reti(&mut self) {
        if let Some(port) = self.ports.iter_mut().find(|p| p.in_service) {
            port.in_service = false;
        }
    }

    /// Reads register `offset` (MAME's `read`: bit 0 the port, bit 1 control or data); `input`
    /// is what the board puts on that port's pins.
    pub(crate) fn read(&mut self, offset: u8, input: u8) -> u8 {
        if offset & 2 != 0 {
            return (self.ports[0].control & 0xc0) | (self.ports[1].control >> 4);
        }
        let index = usize::from(offset & 1);
        let port = &mut self.ports[index];
        match port.mode {
            OUTPUT => port.output,
            INPUT => {
                if !port.strobe {
                    port.input = input;
                }
                port.input
            }
            BIDIRECTIONAL => port.input,
            _ => {
                port.input = input;
                (port.input & port.directions) | (port.output & !port.directions)
            }
        }
    }

    /// Writes register `offset`; returns the port whose pins changed, if any.
    pub(crate) fn write(&mut self, offset: u8, data: u8) -> Pins {
        let index = usize::from(offset & 1);
        if offset & 2 != 0 {
            return self.control(index, data);
        }
        let port = &mut self.ports[index];
        port.output = data;
        match port.mode {
            OUTPUT | BIT_CONTROL => {
                port.ready = true;
                Some((index, port.pins()))
            }
            BIDIRECTIONAL if !port.strobe => Some((index, data)),
            _ => None,
        }
    }

    fn control(&mut self, index: usize, data: u8) -> Pins {
        let port = &mut self.ports[index];
        match port.next {
            Next::Directions => {
                port.directions = data;
                port.enabled = port.control & 0x80 != 0;
                port.next = Next::Any;
                return Some((index, port.pins()));
            }
            Next::Mask => {
                port.enabled = port.control & 0x80 != 0;
                port.next = Next::Any;
                return None;
            }
            Next::Any => {}
        }
        if data & 1 == 0 {
            port.vector = data;
            return None;
        }
        match data & 0x0f {
            0x0f => {
                let mode = data >> 6;
                if mode == BIDIRECTIONAL && index == 1 {
                    return None;
                }
                port.mode = mode;
                match mode {
                    OUTPUT => {
                        port.ready = true;
                        return Some((index, port.output));
                    }
                    BIT_CONTROL => {
                        port.ready = false;
                        port.enabled = false;
                        port.next = Next::Directions;
                    }
                    _ => {}
                }
            }
            0x07 => {
                port.control = data;
                if data & 0x10 != 0 {
                    port.enabled = false;
                    port.pending = false;
                    port.next = Next::Mask;
                } else {
                    port.enabled = data & 0x80 != 0;
                }
            }
            0x03 => {
                port.control = (data & 0x80) | (port.control & 0x7f);
                port.enabled = data & 0x80 != 0;
            }
            _ => {}
        }
        None
    }

    /// The port's strobe line (ASTB or BSTB, high when inactive). An output port's rising edge
    /// while it is ready asks for an interrupt; an input port latches its pins (`input`) while
    /// the strobe is low and asks for an interrupt at its rising edge.
    pub(crate) fn strobe(&mut self, index: usize, state: bool, input: u8) {
        let port = &mut self.ports[index & 1];
        match port.mode {
            OUTPUT => {
                if port.ready && !port.strobe && state {
                    port.pending = true;
                    port.ready = false;
                }
            }
            INPUT => {
                if !state {
                    port.input = input;
                } else if !port.strobe {
                    port.pending = true;
                    port.ready = false;
                }
            }
            _ => {}
        }
        port.strobe = state;
    }
}
