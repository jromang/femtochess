//! This crate against the one it was brought in from, rc-m68k 0.4.2 as published: whatever is
//! made faster here must not change what the cores do. Random programs (legal-looking and random
//! words, so exceptions too), random registers, interrupts at random, run side by side a few
//! instructions each: after every step the registers, the clocks `step` returns, every bus
//! transaction in order (with the 68000 engine's internal clocks between them) and the memory
//! written must agree. Address registers point into the program too, so code is overwritten.
//! A copy of the CPU is taken at random and goes on in its place (machines keep copies as
//! snapshots).
//!
//!     cargo test --release -p femtochess-m68k --test against_upstream
//!
//! `M68K_DIFF_CASES` sets the number of cases per engine and model.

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

    fn set(&mut self, a: u32, v: u8) {
        self.written.insert(a & MASK, v);
    }

    fn read(&self, a: u32, bytes: u32) -> u32 {
        (0..bytes).fold(0, |v, i| v << 8 | u32::from(self.get(a.wrapping_add(i))))
    }

    fn write(&mut self, a: u32, bytes: u32, v: u32) {
        for i in 0..bytes {
            self.set(a.wrapping_add(i), (v >> (8 * (bytes - 1 - i))) as u8);
        }
    }
}

/// One bus event: its kind (read, write, interrupt acknowledge, internal clocks, reset), the
/// address or level, the size, the function code and the value.
type Event = (u8, u32, u32, u8, u32);

macro_rules! logging_bus {
    ($krate:ident, $name:ident) => {
        struct $name {
            mem: Mem,
            log: Vec<Event>,
        }

        impl $krate::Bus for $name {
            fn read(
                &mut self,
                addr: u32,
                size: $krate::Size,
                fc: $krate::FunctionCode,
            ) -> Result<u32, $krate::BusFault> {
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
                self.mem.write(addr, size.bytes(), v);
                self.log.push((1, addr, size.bytes(), fc.0, v));
                Ok(())
            }

            fn iack(&mut self, level: u8) -> $krate::IackResponse {
                self.log.push((2, u32::from(level), 0, 0, 0));
                $krate::IackResponse::Autovector
            }

            fn sync(&mut self, internal_clocks: u32) {
                self.log.push((3, 0, 0, 0, internal_clocks));
            }

            fn reset_devices(&mut self) {
                self.log.push((4, 0, 0, 0, 0));
            }
        }
    };
}

logging_bus!(m68k, NewBus);
logging_bus!(m68k_ref, OldBus);

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 16) as u32
    }
}

/// A case: its memory (a program of legal-looking and random words, every vector pointing at a
/// handler of its own), its registers, its status register.
struct Case {
    mem: Mem,
    d: [u32; 8],
    a: [u32; 8],
    sr: u16,
    usp: u32,
    ssp: u32,
    words: Vec<u16>,
}

fn case(rng: &mut Rng) -> Case {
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
    let mut d = [0u32; 8];
    for r in d.iter_mut() {
        *r = match rng.next() % 4 {
            0 => 0,
            1 => rng.next() & 0xFF,
            2 => rng.next() & 0xFFFF,
            _ => rng.next(),
        };
    }
    let mut a = [0u32; 8];
    for r in a.iter_mut() {
        // Into the program sometimes: code overwritten.
        *r = (0x1F00 + (rng.next() % 0x3000)) & !1;
    }
    let supervisor = !rng.next().is_multiple_of(3);
    let sr = (if supervisor { 0x2000 } else { 0 })
        | (rng.next() as u16 & 0x1F)
        | ((rng.next() % 8) as u16) << 8;
    let usp = 0x6000;
    let ssp = 0x5000 + ((rng.next() % 0x400) & !1);
    a[7] = if supervisor { ssp } else { usp };
    Case {
        mem,
        d,
        a,
        sr,
        usp,
        ssp,
        words,
    }
}

const STEPS: usize = 6;

fn cases() -> usize {
    std::env::var("M68K_DIFF_CASES")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(30_000)
}

/// The bus-cycle-exact 68000 engine.
fn m68000_case(rng: &mut Rng) -> Result<(), String> {
    let c = case(rng);
    let mut new = m68k::m68000::Cpu::new();
    let mut old = m68k_ref::m68000::Cpu::new();
    new.d = c.d;
    old.d = c.d;
    new.a.copy_from_slice(&c.a[..7]);
    old.a.copy_from_slice(&c.a[..7]);
    new.usp = c.usp;
    old.usp = c.usp;
    new.ssp = c.ssp;
    old.ssp = c.ssp;
    new.set_sr(c.sr);
    old.set_sr(c.sr);
    new.pc = CODE;
    old.pc = CODE;
    new.set_prefetch([c.words[0], c.words[1]]);
    old.set_prefetch([c.words[0], c.words[1]]);
    let mut nb = NewBus {
        mem: c.mem.clone(),
        log: Vec::new(),
    };
    let mut ob = OldBus {
        mem: c.mem,
        log: Vec::new(),
    };
    for step in 0..STEPS {
        let ipl = if rng.next().is_multiple_of(5) {
            (rng.next() % 8) as u8
        } else {
            0
        };
        new.set_ipl(ipl);
        old.set_ipl(ipl);
        if rng.next().is_multiple_of(7) {
            new = new.clone();
            old = old.clone();
        }
        let (nc, oc) = (new.step(&mut nb), old.step(&mut ob));
        let state = |d: [u32; 8], a: [u32; 7], a7, usp, ssp, sr, pc, q: [u16; 2], run: String| {
            format!(
                "d {d:08X?} a {a:08X?} a7 {a7:08X} usp {usp:08X} ssp {ssp:08X} sr {sr:04X} pc {pc:08X} prefetch {q:04X?} {run}"
            )
        };
        let n = state(
            new.d,
            new.a,
            new.a7(),
            new.usp,
            new.ssp,
            new.sr(),
            new.pc,
            new.prefetch(),
            format!("{:?}", new.run_state()),
        );
        let o = state(
            old.d,
            old.a,
            old.a7(),
            old.usp,
            old.ssp,
            old.sr(),
            old.pc,
            old.prefetch(),
            format!("{:?}", old.run_state()),
        );
        if n != o || nc != oc || nb.log != ob.log || nb.mem.written != ob.mem.written {
            return Err(format!(
                "68000 engine, step {step}, program {:04X?}:\n new {n} clocks {nc}\n old {o} clocks {oc}\n bus log equal: {}, memory equal: {}",
                c.words,
                nb.log == ob.log,
                nb.mem.written == ob.mem.written
            ));
        }
    }
    Ok(())
}

/// The family engine, as `model`, its timing on or off.
fn family_case(rng: &mut Rng, model: m68k::Model, timing: bool) -> Result<(), String> {
    let c = case(rng);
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
    new.timing = timing;
    old.timing = timing;
    new.d = c.d;
    old.d = c.d;
    new.a = c.a;
    old.a = c.a;
    new.usp = c.usp;
    old.usp = c.usp;
    new.isp = c.ssp;
    old.isp = c.ssp;
    new.msp = c.ssp;
    old.msp = c.ssp;
    new.set_sr(c.sr);
    old.set_sr(c.sr);
    new.a[7] = c.a[7];
    old.a[7] = c.a[7];
    new.pc = CODE;
    old.pc = CODE;
    let mut nb = NewBus {
        mem: c.mem.clone(),
        log: Vec::new(),
    };
    let mut ob = OldBus {
        mem: c.mem,
        log: Vec::new(),
    };
    for step in 0..STEPS {
        let ipl = if rng.next().is_multiple_of(5) {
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
            "d {:08X?} a {:08X?} pc {:08X} sr {:04X} usp {:08X} isp {:08X} msp {:08X} vbr {:08X} sfc {} dfc {} cacr {:08X} caar {:08X} stopped {} halted {} {:?}",
            new.d,
            new.a,
            new.pc,
            new.sr(),
            new.usp,
            new.isp,
            new.msp,
            new.vbr,
            new.sfc,
            new.dfc,
            new.cacr,
            new.caar,
            new.stopped,
            new.halted,
            new.regs040
        );
        let o = format!(
            "d {:08X?} a {:08X?} pc {:08X} sr {:04X} usp {:08X} isp {:08X} msp {:08X} vbr {:08X} sfc {} dfc {} cacr {:08X} caar {:08X} stopped {} halted {} {:?}",
            old.d,
            old.a,
            old.pc,
            old.sr(),
            old.usp,
            old.isp,
            old.msp,
            old.vbr,
            old.sfc,
            old.dfc,
            old.cacr,
            old.caar,
            old.stopped,
            old.halted,
            old.regs040
        );
        if n != o || nc != oc || nb.log != ob.log || nb.mem.written != ob.mem.written {
            return Err(format!(
                "{model:?} (timing {timing}), step {step}, program {:04X?}:\n new {n} clocks {nc}\n old {o} clocks {oc}\n bus log equal: {}, memory equal: {}",
                c.words,
                nb.log == ob.log,
                nb.mem.written == ob.mem.written
            ));
        }
        if new.halted {
            break;
        }
    }
    Ok(())
}

#[test]
fn the_68000_engine_does_what_it_did() {
    let mut rng = Rng(0x0123_4567_89AB_CDEF);
    for _ in 0..cases() {
        if let Err(e) = m68000_case(&mut rng) {
            panic!("{e}");
        }
    }
}

#[test]
fn the_family_engine_does_what_it_did() {
    use m68k::Model;
    let mut rng = Rng(0xFEDC_BA98_7654_3210);
    for model in [
        Model::M68000,
        Model::M68008,
        Model::M68010,
        Model::M68020,
        Model::M68030,
        Model::M68040,
    ] {
        for timing in [false, true] {
            for _ in 0..cases() {
                if let Err(e) = family_case(&mut rng, model, timing) {
                    panic!("{e}");
                }
            }
        }
    }
}
