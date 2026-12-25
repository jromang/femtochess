//! The timers, the serial interface, the ports: the registers on the chip.

use super::{
    Bus, CHECK_IRQ, Cpu, STANDBY,
    variant::{Family, Reg},
};

// Timer control and status register (TCSR) bits.
const OLVL: u8 = 0x01;
pub(super) const IEDG: u8 = 0x02;
pub(super) const TOF: u8 = 0x20;
pub(super) const OCF: u8 = 0x40;
pub(super) const ICF: u8 = 0x80;
// TCSR2 bits (X and Y parts).
const OE1: u8 = 0x01;
const OE2: u8 = 0x02;
const OLVL2: u8 = 0x04;
pub(super) const EOCI2: u8 = 0x08;
pub(super) const OCF2: u8 = 0x20;
// TCSR3 bits (X and Y parts): compare match flag and interrupt enable, timer 2 enable.
pub(super) const CMF: u8 = 0x80;
pub(super) const ECMI: u8 = 0x40;
pub(super) const T2E: u8 = 0x10;
// Serial TRCSR bits.
pub(super) const RDRF: u8 = 0x80;
pub(super) const ORFE: u8 = 0x40;
pub(super) const TDRE: u8 = 0x20;
pub(super) const RIE: u8 = 0x10;
pub(super) const TIE: u8 = 0x04;
pub(super) const TE: u8 = 0x02;
pub(super) const RE: u8 = 0x08;
const WU: u8 = 0x01;
// Port 3 control and status register (V parts).
pub(super) const P3_LATCH: u8 = 0x08;
pub(super) const IS3_ENABLE: u8 = 0x40;
pub(super) const IS3_FLAG: u8 = 0x80;

impl Cpu {
    // ---- Time ----

    /// Lets `cycles` E cycles go by for the timers.
    #[inline(always)]
    pub(super) fn advance<B: Bus>(&mut self, bus: &mut B, cycles: u32) {
        if self.family != Family::V {
            if self.t2cnt_written {
                self.t2cnt_written = false;
            } else if self.tcsr3 & T2E != 0 {
                self.timer2(bus, cycles);
            }
        }
        self.counter += u64::from(cycles);
        if self.counter >= self.next_event {
            self.timer_events(bus);
        }
    }

    /// The output compares and the overflow the counter has reached.
    fn timer_events<B: Bus>(&mut self, bus: &mut B) {
        if self.counter >= self.oc_at[0] {
            self.oc_at[0] += 0x1_0000;
            self.tcsr |= OCF;
            self.pending_tcsr |= OCF;
            let output = match self.family {
                Family::V => self.ddr[1] & 0x02 != 0,
                Family::X | Family::Y => self.tcsr2 & OE1 != 0,
            };
            if output {
                self.latch[1] = (self.latch[1] & !0x02) | ((self.tcsr & OLVL) << 1);
                self.port2_written = true;
                self.write_port2(bus);
            }
        }
        if self.counter >= self.oc_at[1] {
            self.oc_at[1] += 0x1_0000;
            self.tcsr2 |= OCF2;
            self.pending_tcsr2 |= OCF2;
            if self.tcsr2 & OE2 != 0 {
                if self.tcsr2 & OLVL2 != 0 {
                    self.latch[1] |= 0x20;
                } else {
                    self.latch[1] &= !0x20;
                }
                self.port2_written = true;
                self.write_port2(bus);
            }
        }
        if self.counter >= self.tof_at {
            self.tof_at += 0x1_0000;
            self.tcsr |= TOF;
            self.pending_tcsr |= TOF;
        }
        while self.counter >= self.sci.at {
            self.sci.at += self.sci.period;
            self.sci_bit_time(bus);
        }
        self.pending |= CHECK_IRQ;
        self.set_next_event();
    }

    pub(super) fn set_next_event(&mut self) {
        self.next_event = self.oc_at[0]
            .min(self.oc_at[1])
            .min(self.tof_at)
            .min(self.sci.at);
    }

    /// After the counter or an output compare register changed: when each compare matches next.
    fn compares_changed(&mut self) {
        let base = self.counter & !0xffff;
        let now = self.counter as u16;
        let at = |ocr: u16| base + u64::from(ocr) + if ocr >= now { 0 } else { 0x1_0000 };
        self.oc_at[0] = at(self.ocr[0]);
        if self.family != Family::V {
            self.oc_at[1] = at(self.ocr[1]);
        }
        self.set_next_event();
    }

    fn set_counter(&mut self, value: u16) {
        let base = self.counter & !0xffff;
        let counter = base | u64::from(value);
        self.cycles_offset = self
            .cycles_offset
            .wrapping_add(self.counter.wrapping_sub(counter));
        if self.sci.at != u64::MAX {
            // The SCI's clock goes on regardless of the counter: its next bit time keeps its
            // distance from now.
            self.sci.at = (self.sci.at + counter)
                .saturating_sub(self.counter)
                .max(counter);
        }
        self.counter = counter;
        self.tof_at = base | 0xffff;
        self.compares_changed();
    }

    /// Timer 2 counts `cycles` E cycles' worth (X and Y parts).
    #[inline(always)]
    fn timer2<B: Bus>(&mut self, bus: &mut B, cycles: u32) {
        let counts = match self.tcsr3 & 3 {
            0 => cycles,
            1 => (cycles + (self.counter & 0x07) as u32) >> 3,
            2 => (cycles + (self.counter & 0x7f) as u32) >> 7,
            _ => 0, // the external clock
        };
        // Most instructions finish before the next match. A counter
        // written above TCONR wraps before it reaches the compare value.
        if counts <= u32::from(self.tconr.wrapping_sub(self.t2cnt)) {
            self.t2cnt = self.t2cnt.wrapping_add(counts as u8);
        } else {
            // Skip the ticks before the first match. In a long slice
            // this can be most of a timer period.
            let before = self.tconr.wrapping_sub(self.t2cnt);
            self.t2cnt = self.tconr;
            self.timer2_ticks(bus, counts - u32::from(before));
        }
    }

    /// Keep every match, including repeated toggles and serial clock edges.
    #[inline(never)]
    pub(super) fn timer2_ticks<B: Bus>(&mut self, bus: &mut B, counts: u32) {
        for _ in 0..counts {
            self.t2cnt = self.t2cnt.wrapping_add(1);
            if self.t2cnt == self.tconr.wrapping_add(1) {
                self.t2cnt = 0;
                if self.tcsr3 & 0x08 != 0 {
                    let level = self.tcsr3 & 0x04 != 0;
                    if self.tout3 != level {
                        self.tout3 = level;
                        self.port2_written = true;
                        self.write_port2(bus);
                    }
                } else if self.tcsr3 & 0x04 != 0 {
                    self.tout3 = !self.tout3;
                    self.port2_written = true;
                    self.write_port2(bus);
                }
                if self.sci_on_timer2() {
                    self.sci.t2_matches += 1;
                    if self.sci.t2_matches >= 32 {
                        self.sci.t2_matches = 0;
                        self.sci_bit_time(bus);
                    }
                }
                self.tcsr3 |= CMF;
                self.pending |= CHECK_IRQ;
            }
        }
    }

    /// Cycles until timer 2 next matches, for a sleeping CPU's slices.
    pub(super) fn timer2_due(&self) -> u64 {
        if self.family == Family::V || self.tcsr3 & T2E == 0 {
            return u64::MAX;
        }
        if self.t2cnt_written {
            return 1;
        }
        let counts = u64::from(
            self.tconr
                .wrapping_add(1)
                .wrapping_sub(self.t2cnt)
                .wrapping_sub(1),
        ) + 1;
        match self.tcsr3 & 3 {
            0 => counts,
            1 => 8 * counts - (self.counter & 0x07),
            2 => 128 * counts - (self.counter & 0x7f),
            _ => u64::MAX,
        }
    }

    pub(super) fn read_internal<B: Bus>(&mut self, bus: &mut B, address: u16) -> u8 {
        if address >= self.ram_start {
            return self.ram[usize::from(address - self.ram_start)];
        }
        if address >= 0x40 {
            return bus.read(address);
        }
        self.commit_time(bus);
        // Reading may clear flags: they are looked at again.
        self.pending |= CHECK_IRQ;
        match self.map[usize::from(address)] {
            Reg::External => bus.read(address),
            Reg::Ddr1
            | Reg::Ddr1Bit
            | Reg::Ddr2
            | Reg::Ddr2TwoBits
            | Reg::Ddr3
            | Reg::Ddr3Bit
            | Reg::Ddr4
            | Reg::Ddr5
            | Reg::Ddr6
            | Reg::Tconr
            | Reg::Tdr => 0xff,
            Reg::Port1 => self.port_in(bus, 0),
            Reg::Port2 => self.port_in(bus, 1),
            Reg::Port3 => self.port3_read(bus),
            Reg::Port4 => self.port_in(bus, 3),
            Reg::Port5 => self.port5_read(bus),
            Reg::Port6 => {
                if self.family == Family::Y {
                    self.clear_pending_isf();
                }
                self.port_in(bus, 5)
            }
            Reg::Port7 => 0xe0 | self.latch[6],
            Reg::Tcsr => {
                self.pending_tcsr = 0;
                self.tcsr
            }
            Reg::CounterHigh => {
                if self.pending_tcsr & TOF == 0 {
                    self.tcsr &= !TOF;
                }
                (self.counter >> 8) as u8
            }
            Reg::CounterLow => self.counter as u8,
            Reg::Ocr1High => (self.ocr[0] >> 8) as u8,
            Reg::Ocr1Low => self.ocr[0] as u8,
            Reg::IcrHigh => {
                if self.pending_tcsr & ICF == 0 {
                    self.tcsr &= !ICF;
                }
                (self.icr >> 8) as u8
            }
            Reg::IcrLow => self.icr as u8,
            Reg::P3csr => {
                if self.p3csr & IS3_FLAG != 0 {
                    self.pending_isf_clear = true;
                }
                self.p3csr
            }
            Reg::Rmcr => self.rmcr,
            Reg::Trcsr => {
                self.tdre_read |= self.trcsr & TDRE != 0;
                self.orfe_read |= self.trcsr & ORFE != 0;
                self.rdrf_read |= self.trcsr & RDRF != 0;
                self.trcsr
            }
            Reg::Rdr => {
                if self.orfe_read {
                    self.orfe_read = false;
                    self.trcsr &= !ORFE;
                }
                if self.rdrf_read {
                    self.rdrf_read = false;
                    self.trcsr &= !RDRF;
                }
                self.rdr
            }
            Reg::Rcr => match self.family {
                Family::V => self.ram_ctrl | 0x3f,
                Family::X => self.ram_ctrl | 0x30,
                Family::Y => self.ram_ctrl,
            },
            Reg::Tcsr2 => {
                self.pending_tcsr &= !(ICF | OCF);
                self.pending_tcsr2 = 0;
                self.tcsr2 | (self.tcsr & (ICF | OCF)) | 0x10
            }
            Reg::Ocr2High => (self.ocr[1] >> 8) as u8,
            Reg::Ocr2Low => self.ocr[1] as u8,
            Reg::Tcsr3 => self.tcsr3,
            Reg::T2cnt => self.t2cnt,
            Reg::P6csr => {
                self.pending_isf_clear = true;
                self.p6csr | 7
            }
        }
    }

    #[expect(clippy::too_many_lines, reason = "one arm for each group of opcodes")]
    pub(super) fn write_internal<B: Bus>(&mut self, bus: &mut B, address: u16, value: u8) {
        if address >= self.ram_start {
            self.ram[usize::from(address - self.ram_start)] = value;
            return;
        }
        if address >= 0x40 {
            bus.write(address, value);
            return;
        }
        self.commit_time(bus);
        // A write can change the next deadline or freeze timer 2 for
        // this instruction. Account for it individually.
        self.deadline = 0;
        // The enables and flags may change.
        self.pending |= CHECK_IRQ;
        match self.map[usize::from(address)] {
            Reg::External => bus.write(address, value),
            Reg::Ddr1 => self.set_ddr(bus, 0, value),
            Reg::Ddr1Bit => self.set_ddr(bus, 0, if value & 1 != 0 { 0xff } else { 0 }),
            Reg::Ddr2 => self.set_ddr2(bus, value),
            Reg::Ddr2TwoBits => {
                let ddr = (if value & 2 != 0 { 0xfe } else { 0 }) | (value & 1);
                self.set_ddr2(bus, ddr);
            }
            Reg::Ddr3 => self.set_ddr(bus, 2, value),
            Reg::Ddr3Bit => self.set_ddr(bus, 2, if value & 1 != 0 { 0xff } else { 0 }),
            Reg::Ddr4 => self.set_ddr(bus, 3, value),
            Reg::Ddr5 => self.set_ddr(bus, 4, value),
            Reg::Ddr6 => self.set_ddr(bus, 5, value),
            Reg::Port1 => self.port_out(bus, 0, value),
            Reg::Port2 => {
                self.latch[1] = value;
                self.port2_written = true;
                self.write_port2(bus);
            }
            Reg::Port3 => {
                if self.family == Family::V && self.pending_isf_clear {
                    self.p3csr &= !IS3_FLAG;
                    self.pending_isf_clear = false;
                }
                self.port_out(bus, 2, value);
            }
            Reg::Port4 => self.port_out(bus, 3, value),
            Reg::Port5 => {
                if self.family == Family::Y {
                    self.port_out(bus, 4, value);
                }
            }
            Reg::Port6 => {
                if self.family == Family::Y {
                    self.clear_pending_isf();
                }
                self.port_out(bus, 5, value);
            }
            Reg::Port7 => {
                self.latch[6] = value & 0x1f;
                bus.port_write(7, value & 0x1f);
            }
            Reg::Tcsr => {
                self.tcsr = (value & 0x1f) | (self.tcsr & 0xe0);
                self.pending_tcsr &= self.tcsr;
            }
            Reg::CounterHigh => {
                self.counter_latch = value;
                self.set_counter(0xfff8);
            }
            Reg::CounterLow => {
                self.set_counter(u16::from_be_bytes([self.counter_latch, value]));
            }
            Reg::Ocr1High | Reg::Ocr1Low => {
                if self.pending_tcsr & OCF == 0 {
                    self.tcsr &= !OCF;
                }
                self.set_ocr(0, address == 0x0b, value);
            }
            Reg::Ocr2High | Reg::Ocr2Low => {
                if self.pending_tcsr2 & OCF2 == 0 {
                    self.tcsr2 &= !OCF2;
                }
                self.set_ocr(1, address == 0x19, value);
            }
            Reg::P3csr => self.p3csr = (self.p3csr & IS3_FLAG) | (value & !IS3_FLAG),
            Reg::Rmcr => {
                if value != self.rmcr {
                    self.rmcr = value;
                    self.set_sci_clock();
                }
            }
            Reg::Trcsr => {
                if self.sci.pins {
                    if value & TE != 0 && self.trcsr & TE == 0 {
                        self.sci.tx_ready = false;
                        self.sci.tx_bits = 0;
                        self.sci.tx = true;
                    }
                    if value & RE != 0 && self.trcsr & RE == 0 {
                        self.sci.rx_bits = 0;
                    }
                }
                self.trcsr = (self.trcsr & 0xe0) | (value & 0x1f);
                // A byte written while the transmitter was off is sent once it is on (at once,
                // unless the bits go through the pins: then the transmitter takes it).
                if self.trcsr & TE != 0 && !self.sci.pins {
                    self.trcsr |= TDRE;
                }
            }
            Reg::Tdr => {
                if self.tdre_read {
                    self.tdre_read = false;
                    self.trcsr &= !TDRE;
                }
                self.tdr = value;
                // Sent at once, unless the bits go through the pins.
                if self.trcsr & TE != 0 && !self.sci.pins {
                    self.trcsr |= TDRE;
                }
            }
            Reg::Rcr => {
                self.ram_ctrl = value;
                if self.family == Family::Y && value & 0x20 == 0 {
                    // Software standby.
                    self.pending |= STANDBY;
                }
            }
            Reg::Tcsr2 => {
                self.tcsr2 = (value & (OE1 | OE2 | OLVL2 | EOCI2)) | (self.tcsr2 & OCF2);
                self.pending_tcsr2 &= self.tcsr2;
            }
            Reg::Tcsr3 => self.write_tcsr3(bus, value),
            Reg::Tconr => self.tconr = value,
            Reg::T2cnt => {
                self.t2cnt = value;
                self.t2cnt_written = true;
            }
            Reg::P6csr => self.p6csr = (self.p6csr & 0x80) | (value & 0x7f),
            Reg::IcrHigh | Reg::IcrLow | Reg::Rdr => {}
        }
    }

    fn set_ocr(&mut self, which: usize, high: bool, value: u8) {
        let [h, l] = self.ocr[which].to_be_bytes();
        let ocr = if high {
            u16::from_be_bytes([value, l])
        } else {
            u16::from_be_bytes([h, value])
        };
        if ocr != self.ocr[which] {
            self.ocr[which] = ocr;
            self.compares_changed();
        }
    }

    fn write_tcsr3<B: Bus>(&mut self, bus: &mut B, value: u8) {
        let was_enabled = self.tcsr3 & 0x0c != 0;
        // Bit 5 does not exist, bit 7 can only be cleared.
        self.tcsr3 = value & (0x5f | (self.tcsr3 & CMF));
        if self.tout3 && value & T2E == 0 {
            self.tout3 = false;
            self.write_port2(bus);
        } else if was_enabled != (value & 0x0c != 0) {
            self.port2_written = true;
            self.write_port2(bus);
        }
    }

    // ---- Serial, through the pins ----

    /// Whether RMCR selects an internal clock (E or timer 2) rather than an external one.
    fn sci_internal(&self) -> bool {
        match self.family {
            Family::V => matches!((self.rmcr >> 2) & 3, 1 | 2),
            Family::X | Family::Y => matches!((self.rmcr >> 2) & 7, 1 | 2 | 4 | 5 | 6),
        }
    }

    /// Whether the SCI's bit times come from timer 2's matches (X and Y parts).
    #[inline]
    pub(super) fn sci_on_timer2(&self) -> bool {
        self.sci.pins && self.family != Family::V && self.rmcr & 0x20 != 0 && self.sci_internal()
    }

    /// After RMCR changed: the internal clock's bit times, one period from now.
    pub(super) fn set_sci_clock(&mut self) {
        const SPEEDS: [u64; 4] = [16, 128, 1024, 4096];
        let on_e = self.sci.pins
            && self.sci_internal()
            && (self.family == Family::V || self.rmcr & 0x20 == 0);
        if on_e {
            self.sci.period = SPEEDS[usize::from(self.rmcr & 3)];
            self.sci.at = self.counter + self.sci.period;
        } else {
            self.sci.period = 0;
            self.sci.at = u64::MAX;
        }
        self.set_next_event();
    }

    /// A bit time: the transmitter's next bit, the receiver's sample (MAME's `serial_transmit`
    /// and `serial_receive`).
    fn sci_bit_time<B: Bus>(&mut self, bus: &mut B) {
        if self.trcsr & TE != 0 {
            let sci = &mut self.sci;
            let mut send = true;
            if sci.tx_ready {
                match sci.tx_bits {
                    0 if self.trcsr & TDRE != 0 => send = false,
                    0 => {
                        sci.shift = self.tdr;
                        self.trcsr |= TDRE;
                        self.pending |= CHECK_IRQ;
                        sci.tx = false;
                        sci.tx_bits = 1;
                    }
                    9 => {
                        sci.tx = true;
                        sci.tx_bits = 0;
                    }
                    _ => {
                        sci.tx = sci.shift & 1 != 0;
                        sci.shift >>= 1;
                        sci.tx_bits += 1;
                    }
                }
            } else {
                // Ten idle bits after TE is set.
                sci.tx = true;
                sci.tx_bits += 1;
                if sci.tx_bits == 10 {
                    sci.tx_ready = true;
                    sci.tx_bits = 0;
                }
            }
            if send {
                self.port2_written = true;
                self.write_port2(bus);
            }
        }
        if self.trcsr & RE == 0 {
            return;
        }
        let rx = bus.port_read(2) & 0x08 != 0;
        let sci = &mut self.sci;
        if self.trcsr & WU != 0 {
            // Asleep until ten bits of 1.
            sci.rx_bits = if rx { sci.rx_bits + 1 } else { 0 };
            if sci.rx_bits == 10 {
                self.trcsr &= !WU;
                sci.rx_bits = 0;
            }
            return;
        }
        match sci.rx_bits {
            0 => {
                if !rx {
                    sci.rx_bits = 1;
                }
            }
            9 => {
                if rx {
                    if self.trcsr & RDRF != 0 {
                        self.trcsr |= ORFE;
                    } else if self.trcsr & ORFE == 0 {
                        self.rdr = sci.rx_shift;
                        self.trcsr |= RDRF;
                    }
                } else {
                    // A framing error.
                    if self.trcsr & ORFE == 0 {
                        self.rdr = sci.rx_shift;
                    }
                    self.trcsr = (self.trcsr | ORFE) & !RDRF;
                }
                sci.rx_bits = 0;
                self.pending |= CHECK_IRQ;
            }
            _ => {
                sci.rx_shift = (sci.rx_shift >> 1) | (u8::from(rx) << 7);
                sci.rx_bits += 1;
            }
        }
    }

    // ---- Ports ----

    /// What reading port `i` (0 for port 1) gives: input pins from the bus, outputs latched.
    fn port_in<B: Bus>(&mut self, bus: &mut B, i: usize) -> u8 {
        let ddr = self.ddr[i] & !self.input_override[i];
        if ddr == 0xff {
            self.latch[i]
        } else {
            (bus.port_read(i as u8 + 1) & !ddr) | (self.latch[i] & ddr)
        }
    }

    fn port_out<B: Bus>(&mut self, bus: &mut B, i: usize, value: u8) {
        self.latch[i] = value;
        bus.port_write(i as u8 + 1, (value & self.ddr[i]) | !self.ddr[i]);
    }

    fn set_ddr<B: Bus>(&mut self, bus: &mut B, i: usize, ddr: u8) {
        if self.ddr[i] != ddr {
            self.ddr[i] = ddr;
            bus.port_write(i as u8 + 1, (self.latch[i] & ddr) | !ddr);
        }
    }

    fn set_ddr2<B: Bus>(&mut self, bus: &mut B, ddr: u8) {
        if self.ddr[1] != ddr {
            self.ddr[1] = ddr;
            self.write_port2(bus);
        }
    }

    /// Port 2's pins, once it has been written: the timer outputs and the serial output may
    /// take some.
    fn write_port2<B: Bus>(&mut self, bus: &mut B) {
        if !self.port2_written {
            return;
        }
        let data = match self.family {
            Family::V => {
                let ddr = self.ddr[1] & 0x1f;
                let mut data = self.latch[1];
                if ddr != 0x1f && ddr != 0 {
                    data = (data & ddr) | !ddr;
                }
                if self.trcsr & TE != 0 {
                    // The serial output: idle high, or the bit being sent.
                    data = (data & !0x10) | (u8::from(self.sci.tx) << 4);
                }
                data & 0x1f
            }
            Family::X | Family::Y => {
                let mut ddr = self.ddr[1];
                if self.tcsr2 & OE1 != 0 {
                    ddr |= 0x02;
                }
                if self.tcsr2 & OE2 != 0 {
                    ddr |= 0x20;
                }
                let mut data = (self.latch[1] & ddr) | !ddr;
                if self.trcsr & TE != 0 {
                    data = (data & !0x10) | (u8::from(self.sci.tx) << 4);
                }
                if self.tcsr3 & 0x0c != 0 {
                    data = (data & !0x40) | (u8::from(self.tout3) << 6);
                }
                data
            }
        };
        bus.port_write(2, data);
    }

    fn port3_read<B: Bus>(&mut self, bus: &mut B) -> u8 {
        if self.family != Family::V {
            return self.port_in(bus, 2);
        }
        if self.pending_isf_clear {
            self.p3csr &= !IS3_FLAG;
            self.pending_isf_clear = false;
        }
        let ddr = self.ddr[2] & !self.input_override[2];
        let data = if self.p3csr & P3_LATCH != 0 || ddr == 0xff {
            self.latch[2]
        } else {
            (bus.port_read(3) & !ddr) | (self.latch[2] & ddr)
        };
        self.port3_latched = false;
        data
    }

    /// Port 5: the X parts' inputs, IRQ1 and IRQ2 reading low on P50 and P51 while active; the
    /// Y parts' port, with its direction.
    fn port5_read<B: Bus>(&mut self, bus: &mut B) -> u8 {
        let ddr = self.ddr[4] & !self.input_override[4];
        if self.family == Family::Y && ddr == 0xff {
            return self.latch[4];
        }
        let mut data = bus.port_read(5);
        if self.irq1 {
            data &= !0x01;
        }
        if self.irq2 {
            data &= !0x02;
        }
        if self.family != Family::Y {
            return data;
        }
        if self.is3 {
            data |= 0x10;
        }
        (data & !ddr) | (self.latch[4] & ddr)
    }

    /// The Y parts' IS flag clears on reading or writing port 6 after reading its control
    /// register.
    fn clear_pending_isf(&mut self) {
        if self.pending_isf_clear {
            self.p6csr &= 0x7f;
            self.pending_isf_clear = false;
        }
    }
}
