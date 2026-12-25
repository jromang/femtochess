//! H8S/2312 peripherals used by the Novag firmware. Internal clock sources,
//! timer-4/5 compare interrupts, GPIO, and byte-level SCI transfers.
use super::{Board, I};

// Offsets from the on-chip register base at 0xfffe00.
const TSTR: usize = 0x1c0;
const SYSCR: usize = 0x139;
const SCI: [usize; 2] = [0x178, 0x180];

#[derive(Clone, Debug)]
pub(super) struct Devices {
    io: [u8; 512],
    last: u64,
    // One bit per interrupt vector, starting at TGI4A (56).
    pending: u32,
    pub(super) nmi: bool,
    tx: [Option<u64>; 2],
}

impl Devices {
    pub(super) fn new() -> Self {
        let mut io = [0; 512];
        io[SYSCR] = 1;
        io[0xc4..=0xce].fill(0x77);
        for a in [0x90, 0xa0] {
            io[a + 4] = 0x40;
            io[a + 5] = 0xc0;
            io[a + 8..a + 12].fill(255);
        }
        for a in SCI {
            io[a + 1] = 255;
            io[a + 3] = 255;
            io[a + 4] = 0x84;
        }
        Self {
            io,
            last: 0,
            pending: 0,
            nmi: false,
            tx: [None; 2],
        }
    }

    pub(super) fn ram_enabled(&self) -> bool {
        self.io[SYSCR] & 1 != 0
    }

    pub(super) fn extended(&self) -> bool {
        self.io[SYSCR] & 0x20 != 0
    }

    pub(super) fn priority(&self, v: u8) -> u8 {
        let slot = match v {
            7 => return 7,
            56..=59 => 14,
            60..=63 => 15,
            80..=83 => 19,
            _ => 20,
        };
        (self.io[0xc4 + slot / 2] >> if slot % 2 == 0 { 4 } else { 0 }) & 7
    }

    pub(super) fn interrupt(&mut self, ccr: u8, exr: u8) -> Option<u8> {
        if std::mem::take(&mut self.nmi) {
            return Some(7);
        }
        let mut bits = self.pending;
        if bits == 0 || (!self.extended() && ccr & I != 0) {
            return None;
        }
        let mut result = None;
        let mut level = exr & 7;
        while bits != 0 {
            let v = 56 + bits.trailing_zeros() as u8;
            if !self.extended() {
                result = Some(v);
                break;
            }
            let p = self.priority(v);
            if p > level {
                level = p;
                result = Some(v);
            }
            bits &= bits - 1;
        }
        if let Some(v) = result {
            self.pending &= !(1 << (v - 56));
        }
        result
    }

    fn word(&self, i: usize) -> u32 {
        u16::from_be_bytes([self.io[i], self.io[i + 1]]).into()
    }

    fn timer(&mut self, index: usize, now: u64) -> u32 {
        if self.io[TSTR] & (16 << index) == 0 {
            return 32768;
        }
        let a = 0x90 + 16 * index;
        let mode = self.io[a];
        let shift = match mode & 7 {
            0..=3 => 2 * (mode & 7),
            6 => {
                if index == 0 {
                    10
                } else {
                    8
                }
            }
            _ => return 32768,
        };
        let cycle = match mode & 0x60 {
            0x20 => self.word(a + 8) + 1,
            0x40 => self.word(a + 10) + 1,
            _ => 65536,
        };
        let old = self.word(a + 6);
        let ticks = ((now >> shift) - (self.last >> shift)) as u32;
        let count = (old + ticks) % cycle;
        self.io[a + 6..a + 8].copy_from_slice(&(count as u16).to_be_bytes());
        let mut next = 32768;
        for (flag, reg, vector) in [(1, a + 8, 0), (2, a + 10, 1), (16, a + 6, 2)] {
            let point = if flag == 16 {
                65536
            } else {
                self.word(reg) + 1
            };
            if point > cycle {
                continue;
            }
            let distance = |v: u32| {
                if point > v {
                    point - v
                } else {
                    cycle - (v - point) % cycle
                }
            };
            let enabled = self.io[a + 4] & flag != 0;
            if ticks >= distance(old) {
                self.io[a + 5] |= flag;
                if enabled {
                    self.pending |= 1 << (4 * index + vector);
                }
            }
            if enabled {
                next = next.min((distance(count) << shift) - (now as u32 & ((1 << shift) - 1)));
            }
        }
        next
    }

    pub(super) fn receive(&mut self, channel: usize, byte: u8) {
        let Some(&a) = SCI.get(channel) else { return };
        if self.io[a + 2] & 0x10 == 0 {
            return;
        }
        // In externally clocked synchronous mode each incoming byte also
        // finishes the outgoing byte on the same eight clock edges.
        if self.external_sync(a) && self.io[a + 2] & 0x20 != 0 && self.io[a + 4] & 0x80 == 0 {
            self.tx_complete(channel, a);
        }
        let overrun = self.io[a + 4] & 0x40 != 0;
        if overrun {
            self.io[a + 4] |= 0x20;
        } else {
            self.io[a + 5] = byte;
            self.io[a + 4] |= 0x40;
        }
        // ERI and RXI are adjacent on both serial channels.
        if self.io[a + 2] & 0x40 != 0 {
            self.pending |= 1 << (24 + 4 * channel + usize::from(!overrun));
        }
    }

    fn external_sync(&self, a: usize) -> bool {
        self.io[a] & 0x80 != 0 && self.io[a + 2] & 2 != 0
    }

    fn tx_complete(&mut self, k: usize, a: usize) {
        self.tx[k] = None;
        self.io[a + 4] |= 0x84;
        if self.io[a + 2] & 0x80 != 0 {
            self.pending |= 1 << (26 + k * 4);
        }
        if self.io[a + 2] & 4 != 0 {
            self.pending |= 1 << (27 + k * 4);
        }
    }

    pub(super) fn sync(&mut self, now: u64) -> u32 {
        let mut delay = self.timer(0, now).min(self.timer(1, now));
        self.last = now;
        for (k, a) in SCI.into_iter().enumerate() {
            if let Some(end) = self.tx[k] {
                if now >= end {
                    self.tx_complete(k, a);
                } else {
                    delay = delay.min((end - now) as u32);
                }
            }
        }
        delay
    }

    pub(super) fn read(&mut self, b: &impl Board, now: u64, i: usize) -> u8 {
        match i {
            0xb0..=0xbf => 255,
            0x150..=0x15f => {
                let p = i - 0x150;
                let mask = self.io[0xb0 + p];
                (self.io[0x160 + p] & mask) | (b.pins(now, p as u8) & !mask)
            }
            0x90..=0xab | 0x17c | 0x184 => {
                self.sync(now);
                self.io[i]
            }
            _ => self.io[i],
        }
    }

    pub(super) fn write(&mut self, b: &mut impl Board, now: u64, i: usize, v: u8) {
        if matches!(i, 0x90..=0xab | TSTR | 0x178..=0x186) {
            self.sync(now);
        }
        let old = self.io[i];
        self.io[i] = v;
        match i {
            0x95 | 0xa5 => self.io[i] = old & (v | 0xc0),
            0x94 | 0xa4 => self.io[i] = (v & !0x0c) | 0x40,
            0xb0..=0xbf | 0x160..=0x16f => {
                let port = i & 15;
                let mask = self.io[0xb0 + port];
                b.drive(now, port as u8, self.io[0x160 + port] | !mask, mask);
            }
            0x17a | 0x182 => {
                if old & 0x20 != 0 && v & 0x20 == 0 {
                    // Disabling TE resets the transmitter, including a byte
                    // still waiting for an external clock.
                    self.tx[usize::from(i == 0x182)] = None;
                    self.io[i + 2] |= 0x84;
                }
                if v & 0xa0 == 0xa0 && old & 0x80 == 0 && self.io[i + 2] & 0x80 != 0 {
                    self.pending |= 1 << if i == 0x17a { 26 } else { 30 };
                }
            }
            0x17c | 0x184 => {
                let k = usize::from(i == 0x184);
                self.io[i] = old & (v | 0x04);
                if old & 0x80 != 0 && v & 0x80 == 0 && self.io[i - 2] & 0x20 != 0 {
                    b.serial(now, k as u8, self.io[i - 1]);
                    self.io[i] &= !4;
                    self.tx[k] = (!self.external_sync(i - 4)).then(|| {
                        now + ((320 * (1 + u64::from(self.io[i - 3])))
                            << (2 * (self.io[i - 4] & 3)))
                    });
                }
            }
            _ => (),
        }
    }
}
