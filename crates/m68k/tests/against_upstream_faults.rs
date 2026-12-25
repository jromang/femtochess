//! The family engine against rc-m68k 0.4.2 when accesses are refused: the bus errors of the 68030's PMMU (`Bus::translate`)
//! and of a bus cycle (`Bus::read`, `Bus::write`) in the middle of an instruction, after which the 68030 and 68040 put the
//! registers back as they were at its start. `tests/against_upstream.rs` never refuses an access; the fast path keeps
//! what it restores in its own way (`fast.rs`), so this compares it case by case, as that test does: random programs,
//! registers, interrupts and copies, then after every step the registers, the clocks, every bus transaction (the
//! translations included) and the memory written.
//!
//!     cargo test --release -p femtochess-m68k --test against_upstream_faults
//!
//! `M68K_DIFF_CASES` sets the number of cases per model.

use std::collections::HashMap;

const MASK: u32 = 0xFF_FFFF;
const CODE: u32 = 0x2000;
const HANDLER: u32 = 0x0001_0000;

fn hash(a: u32) -> u8 {
    let mut x = a.wrapping_mul(0x9E37_79B1) ^ 0x5bd1_e995;
    x ^= x >> 15;
    x = x.wrapping_mul(0x85EB_CA6B);
    x ^= x >> 13;
    x as u8
}

#[derive(Clone, Default)]
struct Mem {
    written: HashMap<u32, u8>,
    program: HashMap<u32, u8>,
}

impl Mem {
    fn get(&self, a: u32) -> u8 {
        let a = a & MASK;
        *self
            .written
            .get(&a)
            .or_else(|| self.program.get(&a))
            .unwrap_or(&hash(a))
    }

    fn read(&self, a: u32, bytes: u32) -> u32 {
        (0..bytes).fold(0, |v, i| v << 8 | u32::from(self.get(a.wrapping_add(i))))
    }

    fn write(&mut self, a: u32, bytes: u32, v: u32) {
        for i in 0..bytes {
            self.written
                .insert(a.wrapping_add(i) & MASK, (v >> (8 * (bytes - 1 - i))) as u8);
        }
    }
}

/// Which accesses a case refuses: those whose 64-byte block hashes below `rate` (of 256), with `seed`; by the
/// translation (`translate`) or by the cycle (`read`/`write`); instruction fetches too or not. The stacks and the
/// vectors are never refused (a refusal there halts the CPU, which ends the case early).
#[derive(Clone, Copy)]
struct Refusal {
    seed: u32,
    rate: u8,
    by_translation: bool,
    fetches: bool,
    writes_only: bool,
}

impl Refusal {
    fn refuses(&self, addr: u32, write: bool, fc: u8) -> bool {
        let a = addr & MASK;
        if (0x4000..0x7000).contains(&a) || !(0x400..HANDLER).contains(&a) {
            return false;
        }
        if fc & 3 == 2 && !self.fetches || self.writes_only && !write {
            return false;
        }
        hash((a >> 6) ^ self.seed) < self.rate
    }
}

/// One bus event: its kind (read, write, interrupt acknowledge, internal clocks, reset, translation), the address or
/// level, the size, the function code and the value.
type Event = (u8, u32, u32, u8, u32);

macro_rules! refusing_bus {
    ($krate:ident, $name:ident) => {
        struct $name {
            mem: Mem,
            log: Vec<Event>,
            refusal: Refusal,
        }

        impl $krate::Bus for $name {
            fn read(
                &mut self,
                addr: u32,
                size: $krate::Size,
                fc: $krate::FunctionCode,
            ) -> Result<u32, $krate::BusFault> {
                if !self.refusal.by_translation && self.refusal.refuses(addr, false, fc.0) {
                    self.log.push((0, addr, size.bytes(), fc.0, 0xDEAD));
                    return Err($krate::BusFault);
                }
                let v = self.mem.read(addr, size.bytes());
                self.log.push((0, addr, size.bytes(), fc.0, v));
                Ok(v)
            }

            fn write(
                &mut self,
                addr: u32,
                size: $krate::Size,
                v: u32,
                fc: $krate::FunctionCode,
            ) -> Result<(), $krate::BusFault> {
                if !self.refusal.by_translation && self.refusal.refuses(addr, true, fc.0) {
                    self.log.push((1, addr, size.bytes(), fc.0, 0xDEAD));
                    return Err($krate::BusFault);
                }
                self.mem.write(addr, size.bytes(), v);
                self.log.push((1, addr, size.bytes(), fc.0, v));
                Ok(())
            }

            fn iack(&mut self, level: u8) -> $krate::IackResponse {
                self.log.push((2, u32::from(level), 0, 0, 0));
                $krate::IackResponse::Autovector
            }

            fn reset_devices(&mut self) {
                self.log.push((4, 0, 0, 0, 0));
            }

            fn translate(
                &mut self,
                addr: u32,
                fc: $krate::FunctionCode,
                write: bool,
            ) -> Result<u32, $krate::BusFault> {
                let refused =
                    self.refusal.by_translation && self.refusal.refuses(addr, write, fc.0);
                self.log
                    .push((5, addr, u32::from(write), fc.0, u32::from(refused)));
                if refused {
                    Err($krate::BusFault)
                } else {
                    Ok(addr)
                }
            }
        }
    };
}

refusing_bus!(m68k, NewBus);
refusing_bus!(m68k_ref, OldBus);

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 16) as u32
    }
}

const STEPS: usize = 8;

fn cases() -> usize {
    std::env::var("M68K_DIFF_CASES")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(30_000)
}

#[expect(
    clippy::too_many_lines,
    reason = "one scenario, told from start to end"
)]
fn one_case(rng: &mut Rng, model: m68k::Model) -> Result<(), String> {
    let mut mem = Mem::default();
    let mut words = Vec::new();
    for _ in 0..24 {
        let w = if rng.next().is_multiple_of(4) {
            rng.next() as u16
        } else {
            loop {
                let w = rng.next() as u16;
                if m68k::m68000::opcodes::find(w).is_some() {
                    break w;
                }
            }
        };
        words.push(w);
    }
    for (i, w) in words.iter().enumerate() {
        mem.program.insert(CODE + 2 * i as u32, (w >> 8) as u8);
        mem.program.insert(CODE + 2 * i as u32 + 1, *w as u8);
    }
    for v in 2..256u32 {
        let h = HANDLER + v * 0x10;
        for (i, b) in h.to_be_bytes().into_iter().enumerate() {
            mem.program.insert(v * 4 + i as u32, b);
        }
    }
    let refusal = Refusal {
        seed: rng.next(),
        rate: [32, 96, 160, 255][(rng.next() % 4) as usize],
        by_translation: rng.next().is_multiple_of(2),
        fetches: rng.next().is_multiple_of(4),
        writes_only: rng.next().is_multiple_of(4),
    };
    let old_model = match model {
        m68k::Model::M68000 => m68k_ref::Model::M68000,
        m68k::Model::M68008 => m68k_ref::Model::M68008,
        m68k::Model::M68010 => m68k_ref::Model::M68010,
        m68k::Model::M68020 => m68k_ref::Model::M68020,
        m68k::Model::M68030 => m68k_ref::Model::M68030,
        m68k::Model::M68040 => m68k_ref::Model::M68040,
    };
    let mut new = m68k::Cpu::new(model);
    let mut old = m68k_ref::Cpu::new(old_model);
    for r in 0..8 {
        let v = match rng.next() % 4 {
            0 => 0,
            1 => rng.next() & 0xFF,
            2 => rng.next() & 0xFFFF,
            _ => rng.next(),
        };
        new.d[r] = v;
        old.d[r] = v;
        // into the program and the refused blocks
        let a = (0x1F00 + (rng.next() % 0x3000)) & !1;
        new.a[r] = a;
        old.a[r] = a;
    }
    let supervisor = !rng.next().is_multiple_of(3);
    let sr = (if supervisor { 0x2000 } else { 0 })
        | (rng.next() as u16 & 0x1F)
        | ((rng.next() % 8) as u16) << 8;
    let (usp, ssp) = (0x6000, 0x5000 + ((rng.next() % 0x400) & !1));
    new.usp = usp;
    old.usp = usp;
    new.isp = ssp;
    old.isp = ssp;
    new.msp = ssp;
    old.msp = ssp;
    new.set_sr(sr);
    old.set_sr(sr);
    let a7 = if supervisor { ssp } else { usp };
    new.a[7] = a7;
    old.a[7] = a7;
    new.pc = CODE;
    old.pc = CODE;
    let mut nb = NewBus {
        mem: mem.clone(),
        log: Vec::new(),
        refusal,
    };
    let mut ob = OldBus {
        mem,
        log: Vec::new(),
        refusal,
    };
    for step in 0..STEPS {
        let ipl = if rng.next().is_multiple_of(7) {
            (rng.next() % 8) as u8
        } else {
            0
        };
        new.ipl = ipl;
        old.ipl = ipl;
        if rng.next().is_multiple_of(7) {
            new = new.clone();
            old = old.clone();
        }
        let (nc, oc) = (new.step(&mut nb), old.step(&mut ob));
        let n = format!(
            "d {:08X?} a {:08X?} pc {:08X} sr {:04X} usp {:08X} isp {:08X} msp {:08X} stopped {} halted {}",
            new.d,
            new.a,
            new.pc,
            new.sr(),
            new.usp,
            new.isp,
            new.msp,
            new.stopped,
            new.halted,
        );
        let o = format!(
            "d {:08X?} a {:08X?} pc {:08X} sr {:04X} usp {:08X} isp {:08X} msp {:08X} stopped {} halted {}",
            old.d,
            old.a,
            old.pc,
            old.sr(),
            old.usp,
            old.isp,
            old.msp,
            old.stopped,
            old.halted,
        );
        if n != o || nc != oc || nb.log != ob.log || nb.mem.written != ob.mem.written {
            return Err(format!(
                "{model:?}, step {step}, program {:04X?}:\n new {n} clocks {nc}\n old {o} clocks {oc}\n bus log equal: {}, memory equal: {}\n new log {:X?}\n old log {:X?}",
                words,
                nb.log == ob.log,
                nb.mem.written == ob.mem.written,
                nb.log,
                ob.log,
            ));
        }
        if new.halted {
            break;
        }
    }
    Ok(())
}

#[test]
fn refused_accesses_do_what_they_did() {
    use m68k::Model;
    let mut rng = Rng(0x5555_AAAA_1234_9876);
    for model in [
        Model::M68000,
        Model::M68010,
        Model::M68020,
        Model::M68030,
        Model::M68040,
    ] {
        for _ in 0..cases() {
            if let Err(e) = one_case(&mut rng, model) {
                panic!("{e}");
            }
        }
    }
}
