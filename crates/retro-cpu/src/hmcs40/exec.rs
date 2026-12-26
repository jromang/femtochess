//! The HMCS40's instructions.

use super::{Bus, Cpu, ROM_WORDS};

/// The 4-bit immediate of most instructions: the opcode's low bits reversed.
#[inline(always)]
pub(super) fn immediate(op: u16) -> u8 {
    let op = op as u8;
    (op & 1) << 3 | (op & 2) << 1 | (op >> 1) & 2 | (op >> 3) & 1
}

impl Cpu {
    /// XSP's exchanges, as bits 0 (X with SPX) and 1 (Y with SPY) of `op` ask.
    #[inline(always)]
    fn exchange(&mut self, op: u16) {
        if op & 1 != 0 {
            std::mem::swap(&mut self.x, &mut self.spx);
        }
        if op & 2 != 0 {
            std::mem::swap(&mut self.y, &mut self.spy);
        }
    }

    /// Runs `op`: whether it took a cycle more (P).
    #[inline(always)]
    #[expect(clippy::too_many_lines, reason = "one arm for each group of opcodes")]
    pub(super) fn execute<B: Bus>(&mut self, bus: &mut B, op: u16) -> bool {
        let i = immediate(op);
        match op {
            // XSP (NOP when it exchanges nothing)
            0x000..=0x003 => self.exchange(op),
            // SEM n
            0x004..=0x007 => {
                let m = self.ram_r() | 1 << (op & 3);
                self.ram_w(m);
            }
            // LAM
            0x008..=0x00b => {
                self.a = self.ram_r();
                self.exchange(op);
            }
            // LMIIY i
            0x010..=0x01f => {
                self.ram_w(i);
                self.increment_y();
            }
            // LBM
            0x020..=0x023 => {
                self.b = self.ram_r();
                self.exchange(op);
            }
            // BLEM
            0x024 => self.s = self.b <= self.ram_r(),
            // AMC
            0x030 => {
                let sum = self.a + self.ram_r() + self.c;
                self.c = sum >> 4 & 1;
                self.s = self.c != 0;
                self.a = sum & 0xf;
            }
            // AM
            0x034 => {
                let sum = self.a + self.ram_r();
                self.s = sum & 0x10 != 0;
                self.a = sum & 0xf;
            }
            // LTA
            0x03c => {
                self.tc = self.a;
                self.prescaler = 0;
            }
            // LXA
            0x040 => self.x = self.a,
            // DAS
            0x045 => {
                if self.c == 0 || self.a > 9 {
                    self.a = (self.a + 10) & 0xf;
                    self.c = 0;
                }
            }
            // DAA
            0x046 => {
                if self.c != 0 || self.a > 9 {
                    self.a = (self.a + 6) & 0xf;
                    self.c = 1;
                }
            }
            // REC
            0x04c => self.c = 0,
            // SEC
            0x04f => self.c = 1,
            // LYA
            0x050 => self.y = self.a,
            // IY
            0x054 => self.increment_y(),
            // AYY
            0x058 => {
                let sum = self.y + self.a;
                self.s = sum & 0x10 != 0;
                self.y = sum & 0xf;
            }
            // LBA
            0x060 => self.b = self.a,
            // IB
            0x064 => {
                self.b = (self.b + 1) & 0xf;
                self.s = self.b != 0;
            }
            // LAI i
            0x070..=0x07f => self.a = i,
            // AI i
            0x080..=0x08f => {
                let sum = self.a + i;
                self.s = sum & 0x10 != 0;
                self.a = sum & 0xf;
            }
            // SED
            0x090 => self.write_d(bus, self.y, true),
            // TD
            0x094 => self.s = self.read_d(bus, self.y),
            // SEIF1, SECF, SEIF0, SEIE, SETF
            0x0a0 => self.if_mask[1] = true,
            0x0a1 => self.cf = true,
            0x0a2 => self.if_mask[0] = true,
            0x0a4 => self.ie = true,
            0x0a5 => self.tf = true,
            // LAR p
            0x0c0..=0x0c7 => self.a = self.read_r(bus, usize::from(op & 7)),
            // SEDD n
            0x0d0..=0x0d3 => self.write_d(bus, (op & 3) as u8, true),
            // LBR p
            0x0e0..=0x0e7 => self.b = self.read_r(bus, usize::from(op & 7)),
            // XAMR m: the memory registers, in the last file
            0x0f0..=0x0ff => {
                let at = self.part.ram_index(0xf0 | (op & 0xf) as u8);
                std::mem::swap(&mut self.a, &mut self.ram[at]);
            }
            // LMAIY
            0x110 | 0x111 => {
                self.ram_w(self.a);
                self.increment_y();
                self.exchange(op);
            }
            // LMADY
            0x114 | 0x115 => {
                self.ram_w(self.a);
                self.decrement_y();
                self.exchange(op);
            }
            // LAY
            0x118 => self.a = self.y,
            // OR
            0x120 => self.a |= self.b,
            // ANEM
            0x124 => self.s = self.a != self.ram_r(),
            // LXI i, LYI i, LBI i
            0x140..=0x14f => self.x = i,
            0x150..=0x15f => self.y = i,
            0x160..=0x16f => self.b = i,
            // LTI i
            0x170..=0x17f => {
                self.tc = i;
                self.prescaler = 0;
            }
            // TIF1, TI1, TIF0, TI0, TTF
            0x1a0 => self.s = self.if_mask[1],
            0x1a1 => self.s = self.int[1],
            0x1a2 => self.s = self.if_mask[0],
            0x1a3 => self.s = self.int[0],
            0x1a5 => self.s = self.tf,
            // BR a
            0x1c0..=0x1ff => {
                if self.s {
                    self.pc = (self.pc & !0x3f) | (op & 0x3f);
                } else {
                    self.s = true;
                }
            }
            // TM n
            0x200..=0x203 => self.s = self.ram_r() >> (op & 3) & 1 != 0,
            // REM n
            0x204..=0x207 => {
                let m = self.ram_r() & !(1 << (op & 3));
                self.ram_w(m);
            }
            // XMA
            0x208..=0x20b => {
                let m = self.ram_r();
                self.ram_w(self.a);
                self.a = m;
                self.exchange(op);
            }
            // MNEI i
            0x210..=0x21f => self.s = i != self.ram_r(),
            // XMB
            0x220..=0x223 => {
                let m = self.ram_r();
                self.ram_w(self.b);
                self.b = m;
                self.exchange(op);
            }
            // ROTR
            0x224 => {
                let c = self.a & 1;
                self.a = self.a >> 1 | self.c << 3;
                self.c = c;
            }
            // ROTL
            0x225 => {
                let a = self.a << 1 | self.c;
                self.c = a >> 4 & 1;
                self.a = a & 0xf;
            }
            // SMC
            0x230 => {
                let diff = self.ram_r().wrapping_sub(self.a).wrapping_sub(self.c ^ 1);
                self.c = !diff >> 4 & 1;
                self.s = self.c != 0;
                self.a = diff & 0xf;
            }
            // ALEM
            0x234 => self.s = self.a <= self.ram_r(),
            // LAT
            0x23c => self.a = self.tc,
            // LASPX
            0x240 => self.a = self.spx,
            // NEGA
            0x244 => self.a = self.a.wrapping_neg() & 0xf,
            // TC
            0x24f => self.s = self.c != 0,
            // LASPY
            0x250 => self.a = self.spy,
            // DY
            0x254 => self.decrement_y(),
            // SYY
            0x258 => {
                let diff = self.y.wrapping_sub(self.a);
                self.s = !diff & 0x10 != 0;
                self.y = diff & 0xf;
            }
            // LAB
            0x260 => self.a = self.b,
            // DB
            0x267 => {
                self.b = self.b.wrapping_sub(1) & 0xf;
                self.s = self.b != 0xf;
            }
            // ALEI i
            0x270..=0x27f => self.s = self.a <= i,
            // YNEI i
            0x280..=0x28f => self.s = self.y != i,
            // RED
            0x290 => self.write_d(bus, self.y, false),
            // REIF1, RECF, REIF0, REIE, RETF
            0x2a0 => self.if_mask[1] = false,
            0x2a1 => self.cf = false,
            0x2a2 => self.if_mask[0] = false,
            0x2a4 => self.ie = false,
            0x2a5 => self.tf = false,
            // LRA p
            0x2c0..=0x2c7 => self.write_r(bus, usize::from(op & 7), self.a),
            // REDD n
            0x2d0..=0x2d3 => self.write_d(bus, (op & 3) as u8, false),
            // LRB p
            0x2e0..=0x2e7 => self.write_r(bus, usize::from(op & 7), self.b),
            // COMB
            0x320 => self.b ^= 0xf,
            // BNEM
            0x324 => self.s = self.b != self.ram_r(),
            // LPU u
            0x340..=0x35f => {
                if self.s {
                    self.block_int = true;
                    self.pc_upper = (op & 0x1f) as u8;
                    // Sample the active-low bank select now, before the delay slot.
                    if self.part.banked() {
                        self.pc_upper |= (!self.r[7] & 1) << 5;
                    }
                    self.lpu |= 1;
                }
            }
            // TBR p
            0x360..=0x367 => self.pc = self.table_address(op) & self.part.pc_mask(),
            // P p
            0x368..=0x36f => {
                self.cycle();
                let data = self.rom[usize::from(self.table_address(op)) & (ROM_WORDS - 1)];
                if data & 0x100 != 0 {
                    self.a = immediate(data);
                    self.b = (data >> 4) as u8 & 0xf;
                }
                if data & 0x200 != 0 {
                    let pattern = (data as u8).reverse_bits();
                    self.write_r(bus, 2, pattern & 0xf);
                    self.write_r(bus, 3, pattern >> 4);
                }
                return true;
            }
            // RTNI
            0x3a4 => {
                self.ie = true;
                self.pop();
            }
            // RTN
            0x3a7 => self.pop(),
            // CAL a: a call into page 0
            0x3c0..=0x3ff => {
                if self.s {
                    self.block_int = true;
                    self.push();
                    self.pc = op & 0x3f;
                } else {
                    self.s = true;
                }
            }
            // The opcodes that do nothing.
            _ => {}
        }
        false
    }

    #[inline(always)]
    fn increment_y(&mut self) {
        self.y = (self.y + 1) & 0xf;
        self.s = self.y != 0;
    }

    #[inline(always)]
    fn decrement_y(&mut self) {
        self.y = self.y.wrapping_sub(1) & 0xf;
        self.s = self.y != 0xf;
    }

    /// The address TBR jumps to and P reads: A, B and the carry, the opcode's three bits, ORed
    /// with the PC's page.
    #[inline(always)]
    fn table_address(&self, op: u16) -> u16 {
        u16::from(self.a)
            | u16::from(self.b) << 4
            | u16::from(self.c) << 8
            | (op & 7) << 9
            | (self.pc & !0x3f)
    }
}
