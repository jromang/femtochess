//! The CDP1806's counter and timer.

use super::{Bus, Counter, Cpu};

impl Cpu {
    pub(super) fn stop_counter(&mut self) {
        self.counter = Counter::Stopped;
        self.prescaler = 0;
    }

    /// STM, SCM1, SCM2, SPM1, SPM2: the counter starts in `mode`, from EF1 and EF2 as they are.
    pub(super) fn set_counter<B: Bus + ?Sized>(&mut self, mode: Counter, bus: &mut B) {
        if mode != Counter::Timer {
            self.prescaler = 0;
        }
        self.counter_ef = [bus.ef(1), bus.ef(2)];
        self.counter = mode;
    }

    /// One count: at 1, the counter takes its load value back, sets CIL and toggles Q under ETQ.
    pub(super) fn decrement_counter<B: Bus + ?Sized>(&mut self, bus: &mut B) {
        if self.count == 1 {
            self.count = self.load;
            self.cil = true;
            if self.etq {
                self.set_q(!self.q, bus);
            }
        } else {
            self.count = self.count.wrapping_sub(1);
        }
    }

    /// EF1 (`line` 0) or EF2 (1) seen at `asserted`: an event counted on its assertion, a pulse
    /// measured until its end.
    fn counter_ef<B: Bus + ?Sized>(&mut self, line: usize, asserted: bool, bus: &mut B) {
        if self.counter_ef[line] == asserted {
            return;
        }
        self.counter_ef[line] = asserted;
        let (event, pulse) = if line == 0 {
            (Counter::Event1, Counter::Pulse1)
        } else {
            (Counter::Event2, Counter::Pulse2)
        };
        if asserted {
            if self.counter == event {
                self.decrement_counter(bus);
            }
        } else if self.counter == pulse {
            self.counter = Counter::Stopped;
            self.cil = true;
        }
    }

    /// The counter at the start of a machine cycle (`idle`: one after IDL's first, where the
    /// CDP1806's clock outputs stop).
    pub(super) fn clock_counter<B: Bus + ?Sized>(&mut self, bus: &mut B, idle: bool) {
        if !matches!(self.counter, Counter::Stopped | Counter::Timer) {
            let ef1 = bus.ef(1);
            self.counter_ef(0, ef1, bus);
            let ef2 = bus.ef(2);
            self.counter_ef(1, ef2, bus);
        }
        if idle {
            return;
        }
        match self.counter {
            Counter::Timer => {
                self.prescaler = (self.prescaler + 1) & 0x1f;
                if self.prescaler == 0 {
                    self.decrement_counter(bus);
                }
            }
            Counter::Pulse1 if self.counter_ef[0] => self.decrement_counter(bus),
            Counter::Pulse2 if self.counter_ef[1] => self.decrement_counter(bus),
            _ => {}
        }
    }
}
