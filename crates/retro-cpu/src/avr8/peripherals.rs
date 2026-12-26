//! The timer 2 and the registers of the I/O space.

use super::{
    Bus, Cpu, DDRB, DDRC, DDRD, FAR, GTCCR, I, OCF2A, OCF2B, PINB, PINC, PIND, PORTB, PORTC, PORTD,
    PSRASY, Port, SPH, SPL, SREG, STOPPED, TCCR2A, TCCR2B, TCNT2, TIFR2, TIMSK2, TOV2,
};

/// Timer 2's divisors by clock select, and their logarithms.
const T2_PRESCALE: [u16; 8] = [STOPPED, 1, 8, 32, 64, 128, 256, 1024];
const T2_SHIFT: [u8; 8] = [0, 0, 3, 5, 6, 7, 8, 10];

impl Cpu {
    /// The timer's event has come: brought up to date, its next event set.
    #[cold]
    pub(super) fn timer_due(&mut self) {
        self.sync_timer();
        self.update_pending();
        self.schedule_timer();
    }

    /// Brings the timer up to date: the counts since the last update, as MAME makes them one
    /// cycle at a time (a count when the prescaler's count passes its divisor).
    pub(super) fn sync_timer(&mut self) {
        let t = &mut self.timer;
        let elapsed = t.synced.wrapping_sub(t.event) as u32;
        t.synced = t.event;
        if elapsed == 0 || t.prescale == STOPPED {
            return;
        }
        let p = u32::from(t.prescale);
        let c = u32::from(t.count);
        let first = p + 1 - c;
        if elapsed < first {
            t.count = (c + elapsed) as u16;
            return;
        }
        let counts = 1 + ((elapsed - first) >> t.shift);
        t.count = (c + elapsed - counts * p) as u16;
        let mode = t.mode;
        self.count_timer(counts, mode);
    }

    /// `counts` counts of the timer in `mode`.
    fn count_timer(&mut self, counts: u32, mode: u8) {
        let tcnt = u32::from(self.mem[usize::from(TCNT2)]);
        let after = (tcnt + counts) as u8;
        self.mem[usize::from(TCNT2)] = after;
        if mode != 0 {
            return;
        }
        // Normal mode: a count from $FF sets the overflow flag, any other clears it (MAME);
        // an overflow before the last count stays if its interrupt was taken then.
        let overflowed = 0xff - tcnt < counts;
        let taken = self.mem[usize::from(TIMSK2)] & TOV2 != 0 && self.sreg & I != 0;
        let tifr = &mut self.mem[usize::from(TIFR2)];
        if after == 0 || (overflowed && taken) {
            *tifr |= TOV2;
        } else {
            *tifr &= !TOV2;
        }
    }

    /// Sets the timer's next event: the count that overflows it, or the next count if its
    /// overflow flag is set (that count clears it).
    pub(super) fn schedule_timer(&mut self) {
        let t = &mut self.timer;
        t.event = if t.prescale == STOPPED || t.mode != 0 {
            FAR
        } else {
            let p = i32::from(t.prescale);
            let first = p + 1 - i32::from(t.count);
            let counts = if self.mem[usize::from(TIFR2)] & TOV2 != 0 {
                1
            } else {
                0x100 - i32::from(self.mem[usize::from(TCNT2)])
            };
            first + (counts - 1) * p
        };
        t.synced = t.event;
    }

    /// TCCR2A or TCCR2B written: the mode and the prescaler (MAME's `update_timer_clock_source`).
    fn timer_control(&mut self) {
        let a = self.mem[usize::from(TCCR2A)];
        let b = self.mem[usize::from(TCCR2B)];
        let t = &mut self.timer;
        t.mode = (a & 3) | ((b >> 1) & 4);
        let select = usize::from(b & 7);
        let old = t.prescale;
        t.prescale = T2_PRESCALE[select];
        t.shift = T2_SHIFT[select];
        if old == STOPPED || t.count > t.prescale {
            t.count = t.prescale;
        }
    }

    /// Reads an I/O register (`$20`–`$FF`).
    pub(super) fn read_io<B: Bus>(&mut self, bus: &mut B, address: u16) -> u8 {
        match address {
            PINB => bus.pins(Port::B),
            PINC => bus.pins(Port::C),
            PIND => bus.pins(Port::D),
            // The pins of the ports MAME's map has and the ATmega88 lacks.
            0x20 | 0x2c | 0x2f | 0x32 => 0,
            TIFR2 | TCNT2 => {
                self.sync_timer();
                self.mem[usize::from(address & 0xff)]
            }
            SPL => self.sp as u8,
            SPH => (self.sp >> 8) as u8,
            SREG => self.sreg,
            _ => self.mem[usize::from(address & 0xff)],
        }
    }

    /// Writes an I/O register (`$20`–`$FF`).
    pub(super) fn write_io<B: Bus>(&mut self, bus: &mut B, address: u16, value: u8) {
        let a = usize::from(address & 0xff);
        match address {
            DDRB | PORTB => {
                self.mem[a] = value;
                bus.output(
                    Port::B,
                    self.mem[usize::from(PORTB)] | !self.mem[usize::from(DDRB)],
                );
            }
            DDRC | PORTC => {
                self.mem[a] = value;
                bus.output(
                    Port::C,
                    self.mem[usize::from(PORTC)] | !self.mem[usize::from(DDRC)],
                );
            }
            DDRD | PORTD => {
                self.mem[a] = value;
                bus.output(
                    Port::D,
                    self.mem[usize::from(PORTD)] | !self.mem[usize::from(DDRD)],
                );
            }
            TIFR2 => {
                // MAME clears every flag set, whatever is written.
                self.sync_timer();
                self.mem[a] &= !(TOV2 | OCF2A | OCF2B);
                self.update_pending();
                self.schedule_timer();
            }
            GTCCR => {
                // Not kept (MAME): only the prescaler's reset does something.
                if value & PSRASY != 0 {
                    self.sync_timer();
                    self.timer.count = 0;
                    self.schedule_timer();
                }
            }
            SPL => self.sp = (self.sp & 0xff00) | u32::from(value),
            SPH => self.sp = (self.sp & 0x00ff) | u32::from(value) << 8,
            SREG => self.sreg = value,
            TIMSK2 => {
                self.sync_timer();
                self.mem[a] = value;
                self.update_pending();
            }
            TCCR2A | TCCR2B => {
                self.sync_timer();
                self.mem[a] = value;
                self.timer_control();
                self.schedule_timer();
            }
            TCNT2 => {
                self.sync_timer();
                self.mem[a] = value;
                self.schedule_timer();
            }
            _ => self.mem[a] = value,
        }
    }
}
