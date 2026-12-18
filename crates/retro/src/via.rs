//! A MOS 6522 VIA as the chess machines use it, after MAME's `src/devices/machine/6522via.cpp`
//! (BSD-3-Clause, copyright Peter Trauner, Mathis Rosenhauer): two ports with their data
//! direction registers; timer 1 (one-shot or free-running), timer 2 (one-shot, or counting
//! pulses on PB6); the shift register shifting out; the interrupt flags and enables, with CA2
//! and CB2 as interrupt inputs. Its time is the CPU's cycles: the machine gives the cycle at
//! each access and services its events ([`Via::next_event`], [`Via::advance`]).
//!
//! PB7 toggled by timer 1.
//!
//! Not modelled: CB1 (and the ports' input latches they would close: as on the chip, a
//! latch is transparent until they do), handshakes and pulses on CA2/CB2, shifting in, timer 2
//! as an 8-bit counter for the shift register.

const INT_CA2: u8 = 0x01;
const INT_CA1: u8 = 0x02;
const INT_SR: u8 = 0x04;
const INT_CB2: u8 = 0x08;
const INT_CB1: u8 = 0x10;
const INT_T2: u8 = 0x20;
const INT_T1: u8 = 0x40;

/// No event scheduled.
const NEVER: u64 = u64::MAX;

/// What a write changed outside the VIA.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Output {
    None,
    /// Port A's pins: its outputs, its inputs pulled high.
    A(u8),
    /// Port B's pins.
    B(u8),
}

/// The VIA's registers and timers.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Via {
    out_a: u8,
    ddr_a: u8,
    out_b: u8,
    ddr_b: u8,
    pcr: u8,
    acr: u8,
    ifr: u8,
    ier: u8,
    t1_latch: u16,
    /// The cycle timer 1 next reaches zero (and reloads), and whether it then interrupts.
    t1_end: u64,
    t1_active: bool,
    /// PB7 as timer 1 drives it.
    t1_pb7: bool,
    t2_latch_low: u8,
    /// The cycle timer 2 reaches zero, counting cycles.
    t2_end: u64,
    t2_active: bool,
    /// Timer 2 counting PB6's pulses.
    t2_count: u16,
    sr: u8,
    /// The cycle the shift register is done, and the byte it shifted out.
    sr_end: u64,
    in_ca2: bool,
    in_cb2: bool,
    in_pb6: bool,
}

impl Default for Via {
    fn default() -> Self {
        Via {
            out_a: 0,
            ddr_a: 0,
            out_b: 0,
            ddr_b: 0,
            pcr: 0,
            acr: 0,
            ifr: 0,
            ier: 0,
            t1_latch: 0xffff,
            t1_end: NEVER,
            t1_active: false,
            t1_pb7: true,
            t2_latch_low: 0xff,
            t2_end: NEVER,
            t2_active: false,
            t2_count: 0xffff,
            sr: 0,
            sr_end: NEVER,
            in_ca2: true,
            in_cb2: true,
            in_pb6: true,
        }
    }
}

impl Via {
    /// Whether it interrupts the CPU.
    #[inline]
    pub(crate) fn irq(&self) -> bool {
        self.ifr & self.ier & 0x7f != 0
    }

    /// Port A's pins as the CPU drives them, inputs pulled high.
    pub(crate) fn port_a(&self) -> u8 {
        (self.out_a & self.ddr_a) | !self.ddr_a
    }

    /// Port B's pins as the CPU drives them, inputs pulled high; PB7 timer 1's when it drives
    /// it.
    pub(crate) fn port_b(&self) -> u8 {
        let pb = (self.out_b & self.ddr_b) | !self.ddr_b;
        if self.acr & 0x80 != 0 {
            (pb & 0x7f) | u8::from(self.t1_pb7) << 7
        } else {
            pb
        }
    }

    /// Port B's inputs as read: the pins, the outputs where it drives them.
    fn input_b(&self, in_b: u8) -> u8 {
        let pb = (in_b & !self.ddr_b) | (self.out_b & self.ddr_b);
        if self.acr & 0x80 != 0 {
            (pb & 0x7f) | u8::from(self.t1_pb7) << 7
        } else {
            pb
        }
    }

    /// Port A's inputs as read.
    fn input_a(&self, in_a: u8) -> u8 {
        (in_a & !self.ddr_a) | (self.out_a & self.ddr_a)
    }

    /// The cycle of its next event.
    #[inline]
    pub(crate) fn next_event(&self) -> u64 {
        self.t1_end.min(self.t2_end).min(self.sr_end)
    }

    /// Brings it up to cycle `now`: timers run out, the shift register done; port B's pins if
    /// timer 1 toggled PB7.
    pub(crate) fn advance(&mut self, now: u64) -> Output {
        let mut output = Output::None;
        if now >= self.t1_end {
            self.ifr |= INT_T1;
            if self.acr & 0x80 != 0 {
                self.t1_pb7 = !self.t1_pb7;
                output = Output::B(self.port_b());
            }
            if self.acr & 0x40 != 0 {
                let period = u64::from(self.t1_latch) + 2;
                while self.t1_end <= now {
                    self.t1_end += period;
                }
            } else {
                // One-shot: it counts on unheard.
                self.t1_active = false;
                self.t1_end = NEVER;
            }
        }
        if now >= self.t2_end {
            self.t2_active = false;
            self.t2_end = NEVER;
            self.ifr |= INT_T2;
        }
        if now >= self.sr_end {
            self.sr_end = NEVER;
            // Shifting at timer 2's rate goes on without an interrupt.
            if self.acr & 0x1c != 0x10 {
                self.ifr |= INT_SR;
            }
        }
        output
    }

    /// Timer 1's count at `now`.
    fn t1_value(&self, now: u64) -> u16 {
        if self.t1_end == NEVER {
            0xffff
        } else {
            (self.t1_end.saturating_sub(now + 1)) as u16
        }
    }

    /// Timer 2's count at `now`.
    fn t2_value(&self, now: u64) -> u16 {
        if self.acr & 0x20 != 0 {
            self.t2_count
        } else if self.t2_end == NEVER {
            0xffff
        } else {
            (self.t2_end.saturating_sub(now + 1)) as u16
        }
    }

    /// Reads register `reg` at cycle `now`; `in_a` and `in_b` are the ports' pins.
    pub(crate) fn read(&mut self, reg: u16, now: u64, in_a: u8, in_b: u8) -> u8 {
        match reg & 0x0f {
            0x0 => {
                self.clear_port_b();
                self.input_b(in_b)
            }
            0x1 => {
                self.clear_port_a();
                self.input_a(in_a)
            }
            0xf => self.input_a(in_a),
            0x2 => self.ddr_b,
            0x3 => self.ddr_a,
            0x4 => {
                self.ifr &= !INT_T1;
                self.t1_value(now) as u8
            }
            0x5 => (self.t1_value(now) >> 8) as u8,
            0x6 => self.t1_latch as u8,
            0x7 => (self.t1_latch >> 8) as u8,
            0x8 => {
                self.ifr &= !INT_T2;
                self.t2_value(now) as u8
            }
            0x9 => (self.t2_value(now) >> 8) as u8,
            0xa => {
                self.ifr &= !INT_SR;
                self.sr
            }
            0xb => self.acr,
            0xc => self.pcr,
            0xd => self.ifr | if self.irq() { 0x80 } else { 0 },
            _ => self.ier | 0x80,
        }
    }

    /// Writes register `reg` at cycle `now`; what it changed outside.
    pub(crate) fn write(&mut self, reg: u16, value: u8, now: u64) -> Output {
        match reg & 0x0f {
            0x0 => {
                self.out_b = value;
                self.clear_port_b();
                return Output::B(self.port_b());
            }
            0x1 | 0xf => {
                self.out_a = value;
                if reg & 0x0f == 0x1 {
                    self.clear_port_a();
                }
                return Output::A(self.port_a());
            }
            0x2 => {
                self.ddr_b = value;
                return Output::B(self.port_b());
            }
            0x3 => {
                self.ddr_a = value;
                return Output::A(self.port_a());
            }
            0x4 | 0x6 => self.t1_latch = (self.t1_latch & 0xff00) | u16::from(value),
            0x5 => {
                self.t1_latch = (self.t1_latch & 0x00ff) | u16::from(value) << 8;
                self.ifr &= !INT_T1;
                self.t1_end = now + u64::from(self.t1_latch) + 2;
                self.t1_active = true;
                if self.acr & 0x80 != 0 {
                    self.t1_pb7 = false;
                    return Output::B(self.port_b());
                }
            }
            0x7 => {
                self.t1_latch = (self.t1_latch & 0x00ff) | u16::from(value) << 8;
                self.ifr &= !INT_T1;
            }
            0x8 => self.t2_latch_low = value,
            0x9 => {
                let count = u16::from(value) << 8 | u16::from(self.t2_latch_low);
                self.ifr &= !INT_T2;
                self.t2_active = true;
                if self.acr & 0x20 != 0 {
                    self.t2_count = count;
                    self.t2_end = NEVER;
                } else {
                    self.t2_end = now + u64::from(count) + 2;
                }
            }
            0xa => {
                self.sr = value;
                self.ifr &= !INT_SR;
                self.start_shift(now);
            }
            0xb => {
                // Timer 2 changing to or from counting pulses keeps its count.
                let count = self.t2_value(now);
                let was_counting = self.acr & 0x20 != 0;
                self.acr = value;
                if value & 0x20 != 0 && !was_counting {
                    self.t2_count = count;
                    self.t2_end = NEVER;
                } else if value & 0x20 == 0 && was_counting && self.t2_active {
                    self.t2_end = now + u64::from(count) + 2;
                }
                if value & 0x40 == 0 && !self.t1_active {
                    self.t1_end = NEVER;
                }
                return Output::B(self.port_b());
            }
            0xc => self.pcr = value,
            0xd => self.ifr &= !(value & 0x7f),
            _ => {
                if value & 0x80 != 0 {
                    self.ier |= value & 0x7f;
                } else {
                    self.ier &= !(value & 0x7f);
                }
            }
        }
        Output::None
    }

    /// Starts shifting the register out (modes 4 to 6), done after its eight bits.
    fn start_shift(&mut self, now: u64) {
        let bit = match self.acr & 0x1c {
            0x18 => 2,
            0x10 | 0x14 => 2 * (u64::from(self.t2_latch_low) + 2),
            _ => {
                self.sr_end = NEVER;
                return;
            }
        };
        self.sr_end = now + 8 * bit;
    }

    /// The byte the shift register shifts out: its value.
    pub(crate) fn shift_out(&self) -> Option<u8> {
        matches!(self.acr & 0x1c, 0x10 | 0x14 | 0x18 | 0x1c).then_some(self.sr)
    }

    fn clear_port_a(&mut self) {
        let ca2_independent = self.pcr & 0x0a == 0x02;
        self.ifr &= !(INT_CA1 | if ca2_independent { 0 } else { INT_CA2 });
    }

    fn clear_port_b(&mut self) {
        let cb2_independent = self.pcr & 0xa0 == 0x20;
        self.ifr &= !(INT_CB1 | if cb2_independent { 0 } else { INT_CB2 });
    }

    /// An edge on CA1, rising or falling as selected by PCR bit zero.
    pub(crate) fn ca1_edge(&mut self, rising: bool) {
        if rising == (self.pcr & 1 != 0) {
            self.ifr |= INT_CA1;
        }
    }

    /// CA2's level, an input: its active edge interrupts.
    pub(crate) fn set_ca2(&mut self, state: bool) {
        if state != self.in_ca2 {
            self.in_ca2 = state;
            if self.pcr & 0x08 == 0 && state == (self.pcr & 0x04 != 0) {
                self.ifr |= INT_CA2;
            }
        }
    }

    /// CB2's level, an input: its active edge interrupts.
    pub(crate) fn set_cb2(&mut self, state: bool) {
        if state != self.in_cb2 {
            self.in_cb2 = state;
            if self.pcr & 0x80 == 0 && state == (self.pcr & 0x40 != 0) {
                self.ifr |= INT_CB2;
            }
        }
    }

    /// PB6's level: timer 2 counts its falling edges when told to.
    pub(crate) fn set_pb6(&mut self, state: bool) {
        if !state && self.in_pb6 && self.acr & 0x20 != 0 {
            let (count, borrow) = self.t2_count.overflowing_sub(1);
            self.t2_count = count;
            // Underflow interrupts once between two loads.
            if borrow && self.t2_active {
                self.t2_active = false;
                self.ifr |= INT_T2;
            }
        }
        self.in_pb6 = state;
    }
}
