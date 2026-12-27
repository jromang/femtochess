//! Register indices are relative to FF80. The free-running counter and byte
//! timers advance together on register accesses and at the next match or wrap.
use super::{Board, Cpu};
pub(super) fn reset(newer: bool) -> [u8; 128] {
    let mut io = [0; 128];
    io[0x14..0x1a].fill(255);
    for base in [0x48, 0x50, 0x1a] {
        io[base + 1] = 0x10;
        io[base + 2] = 255;
        io[base + 3] = 255;
    }
    io[0x44] = if newer { 9 } else { 11 };
    io[0x45] = 0xe7;
    for i in [0x59, 0x5b, 0x61, 0x63] {
        io[i] = 255;
    }
    io[0x5c] = 0x84;
    io[0x64] = 0x84;
    io
}
fn port(i: usize) -> (u8, u8) {
    let p = 1 + (((i - 0x30) >> 2) * 2 + (i & 1)) as u8;
    (
        p,
        match p {
            5 => 0xc0,
            6 => 0x80,
            _ => 0,
        },
    )
}
impl Cpu {
    pub(super) fn set_irq(&mut self, line: u8, active: bool) {
        let mask = 1 << line;
        // The H8/325 can select either edge. A rising pin releases
        // the active-low line. See MAME h8_intc.cpp (e26608f1, Olivier Galibert).
        let sense = self.io[0x46];
        let rising = !self.newer && (sense & (sense >> 4) & mask) != 0;
        let changed = (self.lines & mask != 0) != active;
        if changed && active != rising && self.io[0x47] & mask != 0 {
            self.pending |= 1 << (4 + line);
        }
        if active {
            self.lines |= mask;
        } else {
            self.lines &= !mask;
            if self.io[0x46] & mask == 0 {
                self.pending &= !(1 << (4 + line));
            }
        }
    }
    pub(super) fn level_irq(&mut self) {
        self.pending |= u64::from(self.lines & !self.io[0x46] & self.io[0x47]) << 4;
    }
    // The GK 2000 uses a stopped timer's counter as scratch storage while
    // polling the board. Its contents cannot change until the clock starts.
    fn stopped_counter(&self, i: usize) -> bool {
        matches!(i, 0x1e | 0x4c | 0x54) && self.io[i - 4] & 7 == 0
    }
    pub(super) fn pin_data(&self, i: usize, pins: u8) -> u8 {
        let dir = self.io[i - 2];
        port(i).1 | (self.io[i] & dir) | (pins & !dir)
    }
    #[inline(never)]
    pub(super) fn read_io(&mut self, b: &mut dyn Board, i: usize) -> u8 {
        if !self.newer && matches!(i,0..=15|0x20..=0x2f) {
            return b.read(self.now(), 0xff80 + i as u16);
        }
        match i {
            0x30..=0x3e => {
                if i & 2 == 0 {
                    return 255;
                }
                let (p, missing) = port(i);
                let dir = self.io[i - 2];
                let pins = if dir | missing == 255 {
                    0
                } else {
                    b.read_port(self.now(), p)
                };
                return self.pin_data(i, pins);
            }
            0x2a | 0x2b => {
                self.sync();
                self.next = 0;
                return self.io[i] | if i == 0x2a { 16 } else { 0 };
            }
            0x46 | 0x47 => return self.io[i] | if self.newer { 0xb8 } else { 0x88 },
            // Timer control registers only change on writes.
            0x10 | 0x1a | 0x48 | 0x50 => {}
            _ if self.stopped_counter(i) => {}
            0x10..=0x1e | 0x48..=0x4c | 0x50..=0x54 => {
                self.sync();
                self.next = 0;
            }
            _ => {}
        }
        self.io[i]
    }
    #[inline(never)]
    pub(super) fn write_io(&mut self, b: &mut dyn Board, i: usize, mut v: u8) {
        if !self.newer && matches!(i,0..=15|0x20..=0x2f) {
            b.write(self.now(), 0xff80 + i as u16, v);
            return;
        }
        match i {
            0x30..=0x3e => {
                let (p, missing) = port(i);
                if self.io[i] == v {
                    return;
                }
                self.io[i] = v;
                let dir = self.io[i & !2] & !missing;
                b.write_port(self.now(), p, (self.io[i | 2] | !dir) & !missing, dir);
                return;
            }
            _ if self.stopped_counter(i) => {}
            0x10..=0x1e | 0x43 | 0x48..=0x4c | 0x50..=0x54 => {
                self.sync();
                if i == 0x11 {
                    v &= self.io[i] | 15;
                }
                if matches!(i, 0x49 | 0x51 | 0x1b) {
                    v = (v & (self.io[i] | 15)) | 16;
                }
                // A flag which was already set when its interrupt was enabled
                // also requests an interrupt on the byte timers.
                if matches!(i, 0x48 | 0x50 | 0x1a) {
                    let vector = match i {
                        0x48 if self.newer => 23,
                        0x48 => 12,
                        0x50 if self.newer => 26,
                        0x50 => 15,
                        _ => 47,
                    };
                    let rising = v & !self.io[i] & self.io[i + 1];
                    for (flag, offset) in [(0x40, 0), (0x80, 1), (0x20, 2)] {
                        if rising & flag != 0 {
                            self.pending |= 1 << (vector + offset);
                        }
                    }
                }
                self.next = 0;
            }
            // No serial peer. The transmit shift register accepts the byte
            // immediately, leaving TDRE and TEND asserted.
            0x5c | 0x64 => v = 0x84 | (v & 1),
            0x2a | 0x2b => return, // Only keyed word writes reach this peripheral.
            0x44 if !self.newer => v |= 10,
            0x45 => return,
            0x46 | 0x47 => {
                self.io[i] = v & if self.newer { 0x47 } else { 0x77 };
                self.level_irq();
                self.next = 0;
                return;
            }
            _ => {}
        }
        self.io[i] = v;
    }
    pub(super) fn sync(&mut self) {
        let now = self.now() as u32;
        self.next = 65536;
        self.timer(0x10, if self.newer { 20 } else { 9 }, [1, 3, 5, 0]);
        let stcr = if self.newer { self.io[0x43] } else { 0 };
        self.timer(
            0x48,
            if self.newer { 23 } else { 12 },
            if stcr & 1 != 0 {
                [0, 1, 5, 8]
            } else {
                [0, 3, 6, 10]
            },
        );
        self.timer(
            0x50,
            if self.newer { 26 } else { 15 },
            if stcr & 2 != 0 {
                [0, 1, 7, 11]
            } else {
                [0, 3, 6, 10]
            },
        );
        if self.newer {
            self.timer(0x1a, 47, [0, 0, 1, 9]);
            self.watchdog();
        }
        self.last = now;
        self.next += self.elapsed;
    }
    pub(super) fn watchdog_write(&mut self, word: u16) {
        self.sync();
        let [key, data] = word.to_be_bytes();
        match key {
            0xa5 => {
                self.io[0x2a] = data & (self.io[0x2a] | 127);
                if data & 32 == 0 {
                    self.io[0x2b] = 0;
                }
            }
            0x5a if self.io[0x2a] & 32 != 0 => self.io[0x2b] = data,
            _ => return,
        }
        self.next = 0;
    }
    fn watchdog(&mut self) {
        let ctrl = self.io[0x2a];
        if ctrl & 0x20 == 0 {
            return;
        }
        let shift = [1, 5, 6, 7, 8, 9, 11, 12][(ctrl & 7) as usize];
        let now = self.now() as u32;
        let mask = (1 << shift) - 1;
        let count = u32::from(self.io[0x2b]) + (now.wrapping_sub(self.last & !mask) >> shift);
        self.io[0x2b] = count as u8;
        if count >= 256 {
            match ctrl & 0x48 {
                0x40 => self.pending |= 1 << 3,
                0x48 => {
                    self.pc = self.rom[0];
                    self.ccr = super::I;
                    self.sleep = false;
                    self.io = reset(true);
                    self.pending = 0;
                    self.next = 1;
                    return;
                }
                _ if ctrl & 0x80 == 0 => {
                    self.io[0x2a] |= 0x80;
                    self.pending |= 1 << 44;
                }
                _ => {}
            }
        }
        self.next = self
            .next
            .min(((256 - (count & 255)) << shift) - (now & mask));
    }
    fn timer(&mut self, i: usize, vector: u8, shifts: [u32; 4]) {
        let full = i == 0x10;
        let ctrl = self.io[i];
        let status = self.io[i + 1];
        let mode = (ctrl & if full { 3 } else { 7 }) as usize;
        if (full && mode == 3) || (!full && !(1..=3).contains(&mode)) {
            return;
        }
        let shift = shifts[mode];
        let div = 1 << shift;
        let phase = if full { 0 } else { div / 2 };
        let now = (self.now() as u32).wrapping_add(phase);
        let ticks = (now.wrapping_sub(self.last.wrapping_add(phase) & !(div - 1))) >> shift;
        let (count, a, b, wrap, clear, flag) = if full {
            let word = |k: usize| u32::from(u16::from_be_bytes([self.io[k], self.io[k + 1]]));
            (
                word(i + 2),
                word(i + 4) + 1,
                word(i + 6) + 1,
                65536,
                status & 1,
                16,
            )
        } else {
            (
                u32::from(self.io[i + 4]),
                u32::from(self.io[i + 2]) + 1,
                u32::from(self.io[i + 3]) + 1,
                256,
                (ctrl >> 3) & 3,
                32,
            )
        };
        let period = match clear {
            1 => a,
            2 => b,
            _ => wrap,
        };
        let limit = if count >= period { wrap } else { period };
        let total = count + ticks;
        let val = if total >= limit {
            (total - limit) % period
        } else {
            total
        };
        if full {
            self.io[i + 2..i + 4].copy_from_slice(&(val as u16).to_be_bytes());
        } else {
            self.io[i + 4] = val as u8;
        }
        let mut next = if val >= period {
            wrap - val
        } else {
            period - val
        };
        for (target, mask, irq) in [
            (a, flag * 2, vector),
            (b, flag * 4, vector + 1),
            (wrap, flag, vector + 2),
        ] {
            if (count < target && target <= limit && target <= total)
                || (target <= period && total >= limit + target)
            {
                self.io[i + 1] |= mask;
                if ctrl & mask != 0 && (full || status & mask == 0) {
                    self.pending |= 1 << irq;
                }
            }
            if target > val {
                next = next.min(target - val);
            }
        }
        self.next = self.next.min((next << shift) - (now & (div - 1)));
    }
}
