//! x87 operations used by the Watcom runtime. Registers have binary64 precision.
use super::{AX, Halt, Long, Mem, Mode, Reg, Wide, Word};
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub(super) struct Fpu {
    fp: [f64; 8],
    sw: u16,
    control: u16,
}
impl Default for Fpu {
    fn default() -> Self {
        Self {
            fp: [0.; 8],
            sw: 0,
            control: 0x37f,
        }
    }
}
impl Wide {
    pub(super) fn float(&mut self, op: u8) -> Result<(), Halt> {
        let m = self.decode()?;
        let Mode::Flat(ext) = &mut self.mode else {
            // The real-mode runtime probes for a coprocessor with FNINIT
            // and FNSTCW. An absent chip leaves its test word untouched.
            if matches!((op, m.reg, m.rm), (0xdb, 4, Reg(3)) | (0xd9, 7, Mem(_))) {
                return Ok(());
            }
            return Err(Halt::Refused);
        };
        let f = &mut ext.fpu;
        let k = m.reg;
        if let Reg(i) = m.rm {
            if (op, k, i) == (0xdf, 4, 0) {
                let s = f.sw;
                self.set(AX, Word, u32::from(s));
                return Ok(());
            }
            return f.register(op, k, i);
        }
        let Mem(i) = m.rm else {
            return Err(Halt::Crashed);
        };
        let a = f.fp[0];
        let control = f.control;
        let n = match op {
            0xde | 0xdf => Word,
            _ => Long,
        };
        match (op, k) {
            (0xdd, 7) => {
                let sw = f.sw;
                self.write(i, Word, u32::from(sw))?;
            }
            (0xdb, 7) => {
                let bytes = extended(a);
                f.fpop();
                self.pc
                    .mem
                    .edit(i as usize, bytes.len())?
                    .copy_from_slice(&bytes);
                self.pc.mem.written(i as usize, bytes.len());
            }
            (0xdb, 5) => {
                let bytes = self
                    .pc
                    .mem
                    .ram
                    .get(i as usize..)
                    .and_then(|b| b.first_chunk())
                    .ok_or(Halt::Crashed)?;
                f.fld(binary64(bytes));
            }
            (0xd9, 7) => self.write(i, Word, u32::from(control))?,
            (0xd9, 5) => {
                let v = self.read(i, Word)?;
                if let Mode::Flat(ext) = &mut self.mode {
                    ext.fpu.control = v as u16;
                }
            }
            (0xd9 | 0xdd | 0xdb | 0xdf, 2 | 3) => {
                let rounded = f.round(a);
                if k == 3 {
                    f.fpop();
                }
                match op {
                    0xd9 => self.write(i, Long, (a as f32).to_bits())?,
                    0xdd => {
                        self.write(i, Long, a.to_bits() as u32)?;
                        self.write(
                            i.checked_add(4).ok_or(Halt::Crashed)?,
                            Long,
                            (a.to_bits() >> 32) as u32,
                        )?;
                    }
                    _ => self.write(i, n, rounded as i32 as u32)?,
                }
            }
            _ => {
                let l = self.read(i, n)?;
                let v = match op {
                    0xd8 | 0xd9 => f64::from(f32::from_bits(l)),
                    0xdd | 0xdc => f64::from_bits(
                        u64::from(l)
                            | (u64::from(self.read(i.checked_add(4).ok_or(Halt::Crashed)?, Long)?)
                                << 32),
                    ),
                    _ => f64::from(n.signed(l)),
                };
                let Mode::Flat(ext) = &mut self.mode else {
                    return Err(Halt::Refused);
                };
                match (op, k) {
                    (0xd9 | 0xdd | 0xdb | 0xdf, 0) => ext.fpu.fld(v),
                    (0xd8 | 0xda | 0xdc | 0xde, _) => ext.fpu.fmath(k, 0, v),
                    _ => return Err(Halt::Refused),
                }
            }
        }
        Ok(())
    }
}
// The guest spills ten-byte x87 values. Keep the explicit integer bit in
// memory even though arithmetic uses the host's binary64 precision.
fn extended(v: f64) -> [u8; 10] {
    let bits = v.to_bits();
    let sign = ((bits >> 48) as u16) & 0x8000;
    let frac = bits & ((1 << 52) - 1);
    let (exponent, mantissa) = match (bits >> 52) & 2047 {
        0 if frac == 0 => (0, 0),
        0 => {
            let shift = frac.leading_zeros();
            (15372 - shift as u16, frac << shift)
        }
        2047 => (32767, 1 << 63 | frac << 11),
        e => (e as u16 + 15360, 1 << 63 | frac << 11),
    };
    let mut b = [0; 10];
    b[..8].copy_from_slice(&mantissa.to_le_bytes());
    b[8..].copy_from_slice(&(sign | exponent).to_le_bytes());
    b
}
fn binary64(b: &[u8; 10]) -> f64 {
    let exponent = u16::from_le_bytes([b[8], b[9]]);
    let mut raw = [0; 8];
    raw.copy_from_slice(&b[..8]);
    let mantissa = u64::from_le_bytes(raw);
    let sign = u64::from(exponent & 0x8000) << 48;
    let fraction = (mantissa << 1) >> 12;
    let value = match exponent & 32767 {
        32767 => 2047 << 52 | fraction,
        17407.. => 2047 << 52,
        15361.. => u64::from((exponent & 32767) - 15360) << 52 | fraction,
        e => mantissa.checked_shr(u32::from(15372 - e)).unwrap_or(0),
    };
    f64::from_bits(sign | value)
}
impl Fpu {
    fn round(&self, v: f64) -> f64 {
        match self.control >> 10 & 3 {
            0 => v.round_ties_even(),
            1 => v.floor(),
            2 => v.ceil(),
            _ => v.trunc(),
        }
    }
    fn fld(&mut self, v: f64) {
        self.fp.rotate_right(1);
        self.fp[0] = v;
    }
    fn fpop(&mut self) {
        self.fp.rotate_left(1);
        self.fp[7] = 0.;
    }
    fn register(&mut self, op: u8, k: usize, i: usize) -> Result<(), Halt> {
        let a = self.fp[0];
        let b = self.fp[i];
        match (op, k, i) {
            (0xdb, 4, 3) => *self = Self::default(),
            (0xdb, 4, 2) => self.sw = 0,
            (0xd9, 5, 0) => self.fld(1.),
            (0xd9, 5, 5) => self.fld(std::f64::consts::LN_2),
            (0xd9, 6, 1) => {
                self.fp[1] *= a.log2();
                self.fpop();
            }
            (0xd9, 5, 6) => self.fld(0.),
            (0xd9, 4, 0) => self.fp[0] = -a,
            (0xd9, 7, 2) => self.fp[0] = a.sqrt(),
            (0xd9, 7, 4) => self.fp[0] = self.round(a),
            (0xd9, 7, 6 | 7) => {
                if a.abs() >= (1_u64 << 63) as f64 {
                    self.sw |= 0x400;
                } else {
                    self.sw &= !0x400;
                    self.fp[0] = if i == 6 { a.sin() } else { a.cos() };
                }
            }
            (0xd9, 4, 1) => self.fp[0] = a.abs(),
            (0xd9, 4, 4) => self.fmath(2, 0, 0.),
            (0xd9, 4, 5) => {
                use std::num::FpCategory;
                let class = match a.classify() {
                    FpCategory::Nan => 0x100,
                    FpCategory::Infinite => 0x500,
                    FpCategory::Zero => 0x4000,
                    FpCategory::Normal => 0x400,
                    FpCategory::Subnormal => 0x4400,
                };
                self.sw = (self.sw & !0x4700) | class | (u16::from(a.is_sign_negative()) << 9);
            }
            (0xd9, 0, _) => self.fld(b),
            (0xd9, 1, _) => self.fp.swap(0, i),
            (0xdd, 3, _) => {
                self.fp[i] = a;
                self.fpop();
            }
            (0xde, 3, 1) => {
                self.fmath(3, 0, b);
                self.fpop();
            }
            (0xdd, 4 | 5, _) => self.fmath(k - 2, 0, b),
            (0xd8, _, _) => self.fmath(k, 0, b),
            (0xdc | 0xde, _, _) => {
                self.fmath(if k >= 4 { k ^ 1 } else { k }, i, a);
                if op == 0xde {
                    self.fpop();
                }
            }
            _ => return Err(Halt::Refused),
        }
        Ok(())
    }
    fn fmath(&mut self, k: usize, i: usize, b: f64) {
        let a = self.fp[i];
        if k == 2 || k == 3 {
            self.sw = match a.partial_cmp(&b) {
                Some(std::cmp::Ordering::Equal) => 0x4000,
                Some(std::cmp::Ordering::Less) => 0x100,
                Some(std::cmp::Ordering::Greater) => 0,
                None => 0x4500,
            };
            if k == 3 {
                self.fpop();
            }
        } else {
            self.fp[i] = match k {
                0 => a + b,
                1 => a * b,
                4 => a - b,
                5 => b - a,
                6 => a / b,
                _ => b / a,
            };
        }
    }
}
