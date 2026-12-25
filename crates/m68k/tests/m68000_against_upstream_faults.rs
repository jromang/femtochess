//! The 68000 engine against rc-m68k 0.4.2 as published, where `tests/against_upstream.rs` does not go: the trace bit
//! set, a bus that answers some cycles with a bus error (so double faults halt the CPU), a level 7 request held over
//! several instructions, a PC at an odd address now and then; and besides the registers, the clocks, the bus
//! transactions and the memory, the exception each step took and why the CPU halted.
//!
//!     cargo test --release -p femtochess-m68k --test m68000_against_upstream_faults
//!
//! `M68K_DIFF_CASES` sets the number of cases.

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
    /// Addresses whose 256-byte page answers with a bus error: `page_hash % refused == 0`.
    refused: u32,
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

    fn refuses(&self, a: u32) -> bool {
        self.refused != 0 && u32::from(hash((a & MASK) >> 8 ^ 0x5A5A)) % self.refused == 0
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

/// One bus event: its kind (read, write, interrupt acknowledge, internal clocks, reset, refused read, refused write),
/// the address or level, the size, the function code and the value.
type Event = (u8, u32, u32, u8, u32);

macro_rules! logging_bus {
    ($krate:ident, $name:ident) => {
        struct $name {
            mem: Mem,
            log: Vec<Event>,
            /// The level 7 interrupt answers with a vector of its own, the others with the autovector.
            vector: u8,
        }

        impl $krate::Bus for $name {
            fn read(
                &mut self,
                addr: u32,
                size: $krate::Size,
                fc: $krate::FunctionCode,
            ) -> Result<u32, $krate::BusFault> {
                if self.mem.refuses(addr) {
                    self.log.push((5, addr, size.bytes(), fc.0, 0));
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
                if self.mem.refuses(addr) {
                    self.log.push((6, addr, size.bytes(), fc.0, v));
                    return Err($krate::BusFault);
                }
                self.mem.write(addr, size.bytes(), v);
                self.log.push((1, addr, size.bytes(), fc.0, v));
                Ok(())
            }

            fn iack(&mut self, level: u8) -> $krate::IackResponse {
                self.log.push((2, u32::from(level), 0, 0, 0));
                match level {
                    7 => $krate::IackResponse::Vector(self.vector),
                    6 => $krate::IackResponse::Spurious,
                    _ => $krate::IackResponse::Autovector,
                }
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

const STEPS: usize = 12;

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
fn case(rng: &mut Rng) -> Result<(), String> {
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
    // Every vector at a handler of its own, now and then at an odd address.
    for v in 2..256u32 {
        let h = HANDLER + v * 0x10 + u32::from(rng.next().is_multiple_of(40));
        for (i, b) in h.to_be_bytes().into_iter().enumerate() {
            mem.program.insert(v * 4 + i as u32, b);
        }
    }
    mem.refused = match rng.next() % 4 {
        0 => 0,
        1 => 64,
        2 => 16,
        _ => 4,
    };
    let mut d = [0u32; 8];
    for r in &mut d {
        *r = match rng.next() % 4 {
            0 => 0,
            1 => rng.next() & 0xFF,
            2 => rng.next() & 0xFFFF,
            _ => rng.next(),
        };
    }
    let mut a = [0u32; 7];
    for r in &mut a {
        *r = (0x1F00 + (rng.next() % 0x3000)) & !1;
    }
    let supervisor = !rng.next().is_multiple_of(3);
    let trace = rng.next().is_multiple_of(3);
    let sr = (if supervisor { 0x2000 } else { 0 })
        | (if trace { 0x8000 } else { 0 })
        | (rng.next() as u16 & 0x1F)
        | ((rng.next() % 8) as u16) << 8;
    let pc = CODE + u32::from(rng.next().is_multiple_of(50));
    let vector = rng.next() as u8;
    let mut new = m68k::m68000::Cpu::new();
    let mut old = m68k_ref::m68000::Cpu::new();
    new.d = d;
    old.d = d;
    new.a = a;
    old.a = a;
    new.usp = 0x6000;
    old.usp = 0x6000;
    let ssp = 0x5000 + ((rng.next() % 0x400) & !1);
    new.ssp = ssp;
    old.ssp = ssp;
    new.set_sr(sr);
    old.set_sr(sr);
    new.pc = pc;
    old.pc = pc;
    new.set_prefetch([words[0], words[1]]);
    old.set_prefetch([words[0], words[1]]);
    let mut nb = NewBus {
        mem: mem.clone(),
        log: Vec::new(),
        vector,
    };
    let mut ob = OldBus {
        mem,
        log: Vec::new(),
        vector,
    };
    let mut ipl = 0;
    for step in 0..STEPS {
        // A level held for a few steps at a time, so that a level 7 is seen again while still requested.
        if rng.next().is_multiple_of(3) {
            ipl = match rng.next() % 6 {
                0 | 1 => 0,
                2 => 7,
                _ => (rng.next() % 8) as u8,
            };
        }
        new.set_ipl(ipl);
        old.set_ipl(ipl);
        if rng.next().is_multiple_of(7) {
            new = new.clone();
            old = old.clone();
        }
        if rng.next().is_multiple_of(40) {
            let (n, o) = (new.reset(&mut nb), old.reset(&mut ob));
            if n != o {
                return Err(format!("reset clocks {n} {o}"));
            }
        }
        let (nc, oc) = (new.step(&mut nb), old.step(&mut ob));
        let (ne, oe) = (new.take_exception(), old.take_exception());
        let n = format!(
            "d {:08X?} a {:08X?} a7 {:08X} usp {:08X} ssp {:08X} sr {:04X} pc {:08X} prefetch {:04X?} {:?} exception {:?} halt {:?}",
            new.d,
            new.a,
            new.a7(),
            new.usp,
            new.ssp,
            new.sr(),
            new.pc,
            new.prefetch(),
            new.run_state(),
            ne,
            new.halt_reason(),
        );
        let o = format!(
            "d {:08X?} a {:08X?} a7 {:08X} usp {:08X} ssp {:08X} sr {:04X} pc {:08X} prefetch {:04X?} {:?} exception {:?} halt {:?}",
            old.d,
            old.a,
            old.a7(),
            old.usp,
            old.ssp,
            old.sr(),
            old.pc,
            old.prefetch(),
            old.run_state(),
            oe,
            old.halt_reason(),
        );
        if n != o || nc != oc || nb.log != ob.log || nb.mem.written != ob.mem.written {
            let first = nb
                .log
                .iter()
                .zip(&ob.log)
                .position(|(a, b)| a != b)
                .unwrap_or(nb.log.len().min(ob.log.len()));
            return Err(format!(
                "step {step}, program {words:04X?}:\n new {n} clocks {nc}\n old {o} clocks {oc}\n bus log equal: {}, memory equal: {}\n bus logs from event {first}:\n new {:X?}\n old {:X?}",
                nb.log == ob.log,
                nb.mem.written == ob.mem.written,
                &nb.log[first.saturating_sub(3)..],
                &ob.log[first.saturating_sub(3)..],
            ));
        }
    }
    Ok(())
}

#[test]
fn the_68000_engine_does_what_it_did_with_traces_bus_errors_and_level_7() {
    let mut rng = Rng(0x0F1E_2D3C_4B5A_6978);
    for _ in 0..cases() {
        if let Err(e) = case(&mut rng) {
            panic!("{e}");
        }
    }
}
