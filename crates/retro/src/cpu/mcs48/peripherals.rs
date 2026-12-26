//! What goes on beside the program: the timer and counter, the 8243 port expander.

use super::{Bus, Cpu, EXPANDER_READ, Port, TIMER, TIMER_SHIFT, TIMER_WRAP};

impl Cpu {
    /// Lets `count` machine cycles go by: the timer or the counter advances.
    #[inline(always)]
    pub(super) fn burn<B: Bus>(&mut self, bus: &mut B, count: u8) {
        self.machine_cycles += u64::from(count);
        if self.timecount == 0 {
            return;
        }
        let mut overflow = false;
        if self.timecount & TIMER != 0 {
            self.timer += u16::from(count);
            if self.timer >= TIMER_WRAP {
                self.timer -= TIMER_WRAP;
                overflow = true;
            }
        } else {
            // T1 sampled once a machine cycle: a high then a low sample count one.
            for _ in 0..count {
                self.t1_history = (self.t1_history << 1) | u8::from(bus.test(1));
                if self.t1_history & 3 == 2 {
                    self.timer += 1 << TIMER_SHIFT;
                    if self.timer >= TIMER_WRAP {
                        self.timer -= TIMER_WRAP;
                        overflow = true;
                    }
                }
            }
        }
        if overflow {
            self.timer_flag = true;
            // With its interrupt disabled, an overflow is not kept for later.
            if self.timer_irq_enabled {
                self.timer_overflow = true;
            }
        }
    }

    pub(super) fn expander<B: Bus>(&mut self, bus: &mut B, operation: u8, port: u8) {
        self.p2 = (self.p2 & 0xf0) | (operation << 2) | (port & 3);
        bus.port_write(Port::P2, self.p2);
        bus.prog_write(false);
        if operation == EXPANDER_READ {
            self.p2 |= 0x0f;
            bus.port_write(Port::P2, self.p2);
            self.a = bus.port_read(Port::P2) & 0x0f;
        } else {
            self.p2 = (self.p2 & 0xf0) | (self.a & 0x0f);
            bus.port_write(Port::P2, self.p2);
        }
        bus.prog_write(true);
    }
}
