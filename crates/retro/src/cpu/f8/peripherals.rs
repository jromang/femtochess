//! The timer and the external interrupt of the support chips: the SMI, the PSU and the single-chip
//! parts.

/// The support chip a [`Timer`] is part of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Chip {
    /// The 3853 static memory interface: its vector is programmed through its ports 0 and 1.
    F3853,
    /// The 3851 program storage unit: the 3853's timer and interrupts; its vector is a mask
    /// option, its ports 0 and 1 are its I/O ports A and B, the machine's.
    F3851 { vector: u16 },
    /// The 3856 program storage unit: a 3851 with a down-counting timer, its prescaler 2 to 128.
    F3856 { vector: u16 },
    /// The 38T56 of the 3870 microcontroller: a 3856 with a modulo and prescalers of 2 to 200;
    /// its port 2 reads the external interrupt pin.
    F38T56 { vector: u16 },
}

/// The 3853's timer counts from each value of its polynomial counter (an 8-bit shift register
/// fed back with the XNOR of bits 7, 5, 4 and 3) to its time-out: MAME's table, where 0xFE
/// takes 254 counts. 0xFF locks the register: the timer stops.
pub(super) const COUNTS: [u8; 256] = {
    let mut table = [0xff; 256];
    let mut value: u8 = 0xfe;
    let mut counts: u8 = 0xfe;
    loop {
        table[value as usize] = counts;
        value = value << 1 | (!((value >> 7) ^ (value >> 5) ^ (value >> 4) ^ (value >> 3)) & 1);
        if counts == 0 {
            break;
        }
        counts -= 1;
    }
    table
};

/// The 3853's clock cycles per timer count.
const PRESCALER: i32 = 31;

/// The timer and interrupt logic of an F8 support chip: an interrupt control port, a timer, the
/// interrupt vector and an external interrupt input. Its four ports are [`read`](Timer::read)
/// and [`write`](Timer::write) by their offset; it counts the CPU's clock cycles
/// ([`clock`](Timer::clock)). One request latch serves both sources; the vector's bit 7 tells
/// them apart: clear for the timer, set for the external input.
///
/// Not modelled, as in MAME: the priority daisy chain (one interrupting chip per machine here),
/// the 3856's and 38T56's pulse-width and event-counter modes, the 38T56's choice of the
/// external input's active level.
#[derive(Clone, Debug, PartialEq, Eq)]
#[expect(clippy::struct_field_names, reason = "the datasheet's names")]
pub struct Timer {
    pub(super) chip: Chip,
    pub(super) vector: u16,
    pub(super) external_enabled: bool,
    pub(super) timer_enabled: bool,
    /// The interrupt request latch.
    pub(super) request: bool,
    /// The external interrupt input, active.
    pub(super) external: bool,
    /// The timer counts.
    pub(super) running: bool,
    /// Clock cycles to the next time-out (3851, 3853) or count (3856, 38T56): at most 255
    /// counts of the 3853's prescaler, a 32-bit count is cheaper than a 64-bit one on a 32-bit
    /// host.
    pub(super) until: i32,
    /// Clock cycles per count of the 3856 and 38T56.
    pub(super) prescaler: u32,
    /// The 3856's and 38T56's count.
    pub(super) count: u8,
    /// The 38T56's reload value.
    pub(super) modulo: u8,
}

impl Timer {
    /// The chip at power-on.
    pub fn new(chip: Chip) -> Timer {
        let vector = match chip {
            Chip::F3853 => 0,
            Chip::F3851 { vector } | Chip::F3856 { vector } | Chip::F38T56 { vector } => vector,
        };
        let mut timer = Timer {
            chip,
            vector,
            external_enabled: false,
            timer_enabled: false,
            request: false,
            external: false,
            running: false,
            until: 0,
            prescaler: 32,
            count: 0,
            modulo: 0,
        };
        timer.reset();
        timer
    }

    /// Clears its ports (MAME's reset): no vector programmed, interrupts disabled, the timer
    /// loaded with 0 (a 3853's counts, a 38T56's is stopped).
    pub fn reset(&mut self) {
        for offset in 0..4 {
            self.write(offset, 0);
        }
    }

    /// Reads its port `offset` (taken modulo 4): a 3853's vector (0 high byte, 1 low byte), a
    /// 38T56's external interrupt pin (2, bit 7 high while inactive), a 3856's or 38T56's count
    /// (3). The others read 0; a PSU's ports 0 and 1 are the machine's.
    pub fn read(&self, offset: u8) -> u8 {
        match (self.chip, offset & 3) {
            (Chip::F3853, 0) => (self.vector >> 8) as u8,
            (Chip::F3853, 1) => self.vector as u8,
            (Chip::F38T56 { .. }, 2) => {
                if self.external {
                    0
                } else {
                    0x80
                }
            }
            (Chip::F3856 { .. } | Chip::F38T56 { .. }, 3) => self.count,
            _ => 0,
        }
    }

    /// Writes its port `offset` (taken modulo 4): a 3853's vector (0 high byte, 1 low byte), the
    /// interrupt control (2), the timer (3, which also drops a pending request). A PSU's ports 0
    /// and 1 are the machine's: ignored.
    pub fn write(&mut self, offset: u8, value: u8) {
        match offset & 3 {
            0 => {
                if self.chip == Chip::F3853 {
                    self.vector = u16::from(value) << 8 | (self.vector & 0x00ff);
                }
            }
            1 => {
                if self.chip == Chip::F3853 {
                    self.vector = (self.vector & 0xff00) | u16::from(value);
                }
            }
            2 => self.control(value),
            _ => {
                self.request = false;
                match self.chip {
                    Chip::F3853 | Chip::F3851 { .. } => {
                        self.running = value != 0xff;
                        self.until = PRESCALER * i32::from(COUNTS[usize::from(value)]);
                    }
                    Chip::F3856 { .. } | Chip::F38T56 { .. } => {
                        if let Chip::F38T56 { .. } = self.chip {
                            self.modulo = value;
                        }
                        self.count = value;
                        self.until = self.prescaler as i32;
                    }
                }
            }
        }
    }

    /// The interrupt control port. A 3851 or 3853: bits 0 and 1 are 1 for external interrupts,
    /// 3 for timer interrupts. A 3856: bits 0 and 1 are 1 for external interrupts, 2 for both, 3
    /// for timer interrupts; bits 2 and 3 select a prescaler of 32, 128, 8 or 2; bit 4 stops the
    /// timer. A 38T56: bit 0 enables external interrupts, bit 1 timer interrupts, bit 3 starts the
    /// timer, bits 5, 6 and 7 multiply its prescaler by 2, 5 and 20.
    fn control(&mut self, value: u8) {
        let start = match self.chip {
            Chip::F3853 | Chip::F3851 { .. } => {
                self.external_enabled = value & 3 == 1;
                self.timer_enabled = value & 3 == 3;
                return;
            }
            Chip::F3856 { .. } => {
                self.prescaler = [32, 128, 8, 2][usize::from(value >> 2 & 3)];
                self.external_enabled = value & 3 == 1 || value & 3 == 2;
                self.timer_enabled = value & 2 != 0;
                value & 0x10 == 0
            }
            Chip::F38T56 { .. } => {
                self.prescaler = 1;
                if value & 0x20 != 0 {
                    self.prescaler *= 2;
                }
                if value & 0x40 != 0 {
                    self.prescaler *= 5;
                }
                if value & 0x80 != 0 {
                    self.prescaler *= 20;
                }
                self.external_enabled = value & 1 != 0;
                self.timer_enabled = value & 2 != 0;
                value & 0x08 != 0
            }
        };
        // Started or stopped: the count goes on from where it was, a whole count away.
        if start != self.running {
            self.running = start;
            self.until = self.prescaler as i32;
        }
    }

    /// Lets `cycles` CPU clock cycles go by.
    #[inline]
    pub fn clock(&mut self, cycles: u32) {
        if !self.running {
            return;
        }
        // Beyond the countdown's range, in slices.
        let mut cycles = cycles;
        while cycles > i32::MAX as u32 {
            self.count_down(i32::MAX);
            cycles -= i32::MAX as u32;
        }
        self.count_down(cycles as i32);
    }

    /// `cycles` (0 to `i32::MAX`) of a running timer; `until` is not negative between calls, so
    /// that the difference does not overflow.
    #[inline]
    fn count_down(&mut self, cycles: i32) {
        self.until -= cycles;
        if self.until <= 0 {
            self.time_out();
        }
    }

    /// The counts and time-outs the countdown has reached.
    fn time_out(&mut self) {
        while self.until <= 0 {
            match self.chip {
                // A time-out, then again every 255 counts.
                Chip::F3853 | Chip::F3851 { .. } => {
                    self.request |= self.timer_enabled;
                    self.until += PRESCALER * 255;
                }
                // A count; reaching 0 reloads the modulo (0 on a 3856) and times out.
                Chip::F3856 { .. } | Chip::F38T56 { .. } => {
                    self.count = self.count.wrapping_sub(1);
                    if self.count == 0 {
                        self.count = self.modulo;
                        self.request |= self.timer_enabled;
                    }
                    self.until += self.prescaler as i32;
                }
            }
        }
    }

    /// The external interrupt input: becoming active while external interrupts are enabled
    /// latches a request.
    pub fn set_external_interrupt(&mut self, active: bool) {
        if active && !self.external && self.external_enabled {
            self.request = true;
        }
        self.external = active;
    }

    /// The interrupt request line. A request latched while both sources are disabled waits for
    /// one to be enabled again (MAME would vector to 0 at once).
    pub fn requesting(&self) -> bool {
        self.request && (self.external_enabled || self.timer_enabled)
    }

    /// The CPU takes the interrupt: the vector (bit 7 set if external interrupts are enabled,
    /// clear if timer interrupts are), the request dropped. `None` without a request.
    pub fn acknowledge(&mut self) -> Option<u16> {
        if !self.request {
            return None;
        }
        let vector = if self.external_enabled {
            self.vector | 0x0080
        } else if self.timer_enabled {
            self.vector & !0x0080
        } else {
            return None;
        };
        self.request = false;
        Some(vector)
    }
}
