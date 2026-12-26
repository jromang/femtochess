//! MOS's 6530 RRIOT, as MAME has it on the Chessmate (`src/mame/commodore/chessmate.cpp`,
//! BSD-3-Clause, copyright Peter Trauner, hap): 64 bytes of RAM, two ports with their data
//! direction registers, and a timer that counts down by 1, 8, 64 or 1024 cycles, whose interrupt
//! comes out on PB7 while that is an input. Its ROM is the machine's to map.

/// The 6530's memory, ports and timer; its time is the CPU's cycles.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Riot6530 {
    ram: [u8; 0x40],
    out_a: u8,
    ddr_a: u8,
    out_b: u8,
    ddr_b: u8,
    timer: Timer,
}

impl Default for Riot6530 {
    fn default() -> Self {
        Riot6530 {
            ram: [0; 0x40],
            out_a: 0,
            ddr_a: 0,
            out_b: 0,
            ddr_b: 0,
            timer: Timer::new(),
        }
    }
}

impl Riot6530 {
    /// Port A's pins as the CPU drives them, inputs pulled high.
    #[inline]
    pub(crate) fn port_a(&self) -> u8 {
        (self.out_a & self.ddr_a) | !self.ddr_a
    }

    /// Port B's pins as the CPU drives them, inputs pulled high.
    #[inline]
    pub(crate) fn port_b(&self) -> u8 {
        (self.out_b & self.ddr_b) | !self.ddr_b
    }

    pub(crate) fn ram(&self, address: u16) -> u8 {
        self.ram[usize::from(address & 0x3f)]
    }

    pub(crate) fn set_ram(&mut self, address: u16, value: u8) {
        self.ram[usize::from(address & 0x3f)] = value;
    }

    /// Reads register `reg` at cycle `now`, port A's pins at `in_a`, port B's pulled high.
    #[inline]
    pub(crate) fn read(&mut self, reg: u16, now: u64, in_a: u8) -> u8 {
        match reg & 0x0f {
            0x0 | 0x8 => (self.out_a & self.ddr_a) | (in_a & !self.ddr_a),
            0x1 | 0x9 => self.ddr_a,
            0x2 | 0xa => self.port_b(),
            0x3 | 0xb => self.ddr_b,
            // A read restarts the count once it has run out.
            reg @ (0x4 | 0x6 | 0xc | 0xe) => self.timer.read(now, reg & 8 != 0),
            _ => u8::from(self.timer.irq) << 7,
        }
    }

    /// Writes register `reg` at cycle `now`.
    #[inline]
    pub(crate) fn write(&mut self, reg: u16, value: u8, now: u64) {
        match reg & 0x0f {
            0x0 | 0x8 => self.out_a = value,
            0x1 | 0x9 => self.ddr_a = value,
            0x2 | 0xa => self.out_b = value,
            0x3 | 0xb => self.ddr_b = value,
            reg => self.timer.write(now, reg, value, reg & 8 != 0),
        }
    }

    /// The cycle its timer next reaches zero.
    #[inline]
    pub(crate) fn next_event(&self) -> u64 {
        self.timer.end
    }

    /// Brings it up to cycle `now`.
    pub(crate) fn advance(&mut self, now: u64) {
        if now >= self.timer.end {
            self.timer.expire(now);
        }
    }

    /// Whether PB7, tied to the CPU's interrupt, asks for it: the timer's flag while PB7 is an
    /// input, else the output's low level.
    #[inline]
    pub(crate) fn irq(&self) -> bool {
        if self.ddr_b & 0x80 == 0 {
            self.timer.enabled && self.timer.irq
        } else {
            self.out_b & 0x80 == 0
        }
    }
}

/// The timer: a count down by 1, 8, 64 or 1024 cycles, then by 1 while it waits.
#[derive(Clone, Copy, Debug)]
struct Timer {
    /// The cycle it next reaches zero.
    end: u64,
    shift: u8,
    counting: bool,
    irq: bool,
    enabled: bool,
    /// When it last reached zero counting.
    timeout: u64,
}

impl Timer {
    fn new() -> Timer {
        Timer {
            end: 256 << 10,
            shift: 10,
            counting: true,
            irq: false,
            enabled: false,
            timeout: 0,
        }
    }

    fn start(&mut self, now: u64, value: u8) {
        self.counting = true;
        self.end = now + 1 + (u64::from(value) << self.shift);
    }

    /// Its count at cycle `now`.
    fn value(&self, now: u64) -> u8 {
        let shift = if self.counting { self.shift } else { 0 };
        let remain = self.end.saturating_sub(now);
        let value = (remain >> shift) as u8;
        // It times out at 255: rounded down.
        if remain & ((1 << shift) - 1) != 0 {
            value
        } else {
            value.wrapping_sub(1)
        }
    }

    /// It reaches zero at `now`.
    fn expire(&mut self, now: u64) {
        if self.counting {
            self.timeout = now;
            self.irq = true;
        }
        self.counting = false;
        self.end = now + 256;
    }

    /// The count read, the interrupt enabled or not.
    fn read(&mut self, now: u64, enable: bool) -> u8 {
        let value = self.value(now);
        if self.timeout < now {
            self.irq = false;
            if !self.counting {
                self.start(now, value);
            }
        }
        self.enabled = enable;
        value
    }

    /// The count written at `offset` (its divider in bits 0 and 1), the interrupt enabled or not.
    fn write(&mut self, now: u64, offset: u16, value: u8, enable: bool) {
        self.shift = [0, 3, 6, 10][usize::from(offset & 3)];
        self.start(now, value);
        self.irq = false;
        self.enabled = enable;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ports_read_their_outputs_and_the_pins_of_their_inputs() {
        let mut riot = Riot6530::default();
        assert_eq!(riot.port_a(), 0xff);
        riot.write(0x1, 0xf0, 0);
        riot.write(0x0, 0x3c, 0);
        assert_eq!(riot.port_a(), 0x3f);
        assert_eq!(riot.read(0x0, 0, 0xa5), 0x35);
        riot.write(0x3, 0x07, 0);
        riot.write(0x2, 0x05, 0);
        assert_eq!(riot.port_b(), 0xfd);
        assert_eq!((riot.read(0x1, 0, 0), riot.read(0x3, 0, 0)), (0xf0, 0x07));
        riot.set_ram(0x41, 9);
        assert_eq!(riot.ram(0x01), 9);
    }

    #[test]
    fn the_timer_counts_by_its_divider_then_interrupts() {
        let mut riot = Riot6530::default();
        riot.write(0xd, 10, 100); // ten times eight cycles, the interrupt enabled
        assert_eq!(riot.next_event(), 181);
        assert_eq!(riot.read(0x7, 120, 0xff), 0);
        assert_eq!(riot.read(0xc, 141, 0xff), 4);
        riot.advance(180);
        assert!(!riot.irq());
        riot.advance(181);
        assert!(riot.irq());
        assert_eq!(riot.read(0x7, 182, 0xff), 0x80);
        // Read after it ran out: the flag falls, the count starts again from there.
        riot.read(0xc, 190, 0xff);
        assert!(!riot.irq());
        // Without the interrupt, the flag alone.
        riot.write(0x4, 1, 200);
        riot.advance(202);
        assert_eq!(riot.read(0x7, 202, 0xff), 0x80);
        assert!(!riot.irq());
    }

    #[test]
    fn pb7_as_an_output_is_the_interrupt() {
        let mut riot = Riot6530::default();
        assert!(!riot.irq());
        riot.write(0x3, 0x80, 0);
        assert!(riot.irq());
        riot.write(0x2, 0x80, 0);
        assert!(!riot.irq());
    }
}
