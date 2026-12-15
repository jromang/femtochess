//! What the 68000-family machines share: their one bus ([`Bus68k`]), their memories as
//! fixed-size arrays read and written big-endian through a mask, a CPU run for a slice of
//! cycles, a hash table shared by a machine's snapshots, and the on-time of multiplexed LEDs.

use std::sync::{Arc, Mutex};

mod bus;

pub(crate) use bus::{Bus68k, Io68k, Pins};

use m68k::m68000::RunState;
use m68k::{Bus, Processor, Size};

/// A zeroed array of `N` bytes on the heap.
pub(crate) fn zeroed<const N: usize>() -> Box<[u8; N]> {
    filled(0)
}

/// An array of `N` bytes on the heap, every one `value`.
pub(crate) fn filled<const N: usize>(value: u8) -> Box<[u8; N]> {
    match vec![value; N].into_boxed_slice().try_into() {
        Ok(array) => array,
        Err(_) => unreachable!("a vector of N bytes"),
    }
}

/// `bytes` at the start of an array of `N` bytes (padded with `pad`), shared.
pub(crate) fn rom<const N: usize>(bytes: &[u8], pad: u8) -> Arc<[u8; N]> {
    let mut image = vec![pad; N];
    let len = bytes.len().min(N);
    image[..len].copy_from_slice(&bytes[..len]);
    match Arc::<[u8]>::from(image).try_into() {
        Ok(array) => array,
        Err(_) => unreachable!("a vector of N bytes"),
    }
}

/// Reads `size` bytes big-endian at `at` (masked to the array; `N` a power of two).
#[inline(always)]
pub(crate) fn read<const N: usize>(mem: &[u8; N], at: u32, size: Size) -> u32 {
    let i = at as usize;
    let b = |k: usize| u32::from(mem[(i + k) & (N - 1)]);
    match size {
        Size::Byte => b(0),
        Size::Word => b(0) << 8 | b(1),
        Size::Long => b(0) << 24 | b(1) << 16 | b(2) << 8 | b(3),
    }
}

/// Writes `size` bytes of `value` big-endian at `at` (masked to the array).
#[inline(always)]
pub(crate) fn write<const N: usize>(mem: &mut [u8; N], at: u32, size: Size, value: u32) {
    let i = at as usize;
    let n = size.bytes() as usize;
    for k in 0..n {
        mem[(i + k) & (N - 1)] = (value >> (8 * (n - 1 - k))) as u8;
    }
}

/// The interrupt lines a bus drives, as the CPU samples them before each instruction.
pub(crate) trait Lines: Bus {
    /// The interrupt priority level on the CPU's pins.
    fn ipl(&self) -> u8;
    /// The cycles run in the slice so far, before the instruction about to run.
    fn set_elapsed(&mut self, cycles: u32);
}

impl Lines for Bus68k<'_> {
    #[inline(always)]
    fn ipl(&self) -> u8 {
        self.pins.ipl
    }

    #[inline(always)]
    fn set_elapsed(&mut self, cycles: u32) {
        self.pins.elapsed = cycles;
    }
}

/// Runs `cpu` on `bus` for at least `cycles` of its clocks; the clocks it ran.
#[inline]
pub(crate) fn run_slice<B: Lines>(cpu: &mut Processor, bus: &mut B, cycles: u32) -> u32 {
    let mut used = 0u32;
    match cpu {
        Processor::M68000(c) => {
            while used < cycles {
                bus.set_elapsed(used);
                c.set_ipl(bus.ipl());
                used += c.step(bus);
            }
        }
        Processor::M68k(c) => {
            while used < cycles {
                bus.set_elapsed(used);
                c.ipl = bus.ipl();
                used += c.step(bus);
            }
        }
    }
    used
}

/// The CPU stopped for good (a double fault).
pub(crate) fn halted(cpu: &Processor) -> bool {
    match cpu {
        Processor::M68000(c) => c.run_state() == RunState::Halted,
        Processor::M68k(c) => c.halted,
    }
}

/// A 68020 or later on the family engine, without its 68020 timing (a quarter slower here):
/// it counts four clocks a bus access. Its clock is raised to match the CPU's speed
/// ([`m68020_clock`]).
pub(crate) fn family(model: m68k::Model) -> Processor {
    Processor::M68k(Box::new(m68k::Cpu::new(model)))
}

/// A 68020's clock in the family engine's clocks: its own times this, per thousand. The
/// engine counts 7.35 clocks an instruction where rc-m68k's own 68020 timing counts 3.4
/// (measured on the Elite Avant Garde 2325's program, searching).
pub(crate) const FAMILY_PER_MILLE: u64 = 2162;

/// A 68020 at `hz` in the family engine's clocks.
pub(crate) const fn m68020_clock(hz: u64) -> u64 {
    hz * FAMILY_PER_MILLE / 1000
}

/// A memory the snapshots of a machine share, for its hash table: a cache of the program's
/// searches, so a snapshot taken back to needs no copy of its own (its entries are other
/// positions' and stay valid). The machine running holds it for the time of a run.
#[derive(Clone, Debug)]
pub(crate) struct Shared<const N: usize>(Arc<Mutex<Box<[u8; N]>>>);

impl<const N: usize> Shared<N> {
    pub(crate) fn new() -> Self {
        Shared(Arc::new(Mutex::new(zeroed())))
    }

    /// The memory, for the time of a run.
    pub(crate) fn lock(&self) -> std::sync::MutexGuard<'_, Box<[u8; N]>> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// The time each LED of a multiplexed matrix was on: up to 16 rows (one or more selected at a
/// time) of 8 LEDs, and the segments each row showed last (for 7-segment digits).
#[derive(Clone, Debug)]
pub(crate) struct Matrix {
    /// Cycles each LED was on since the last look: row × 8 + column.
    on: [u64; 128],
    /// When each LED was last seen on, and since when it has been on without a gap.
    last_on: [u64; 128],
    on_since: [u64; 128],
    /// A gap longer than this (cycles) between two times an LED is on breaks it: longer than
    /// the program's scan of its rows.
    gap: u64,
    /// The segments each row showed the longest at a time since the last look (the others are
    /// passing states, between the program's writes), and for how long.
    pub(crate) digits: [u8; 16],
    held: [u64; 16],
    /// When the on-times were last brought up to date, and the last look.
    since: u64,
    looked: u64,
}

/// An LED on for less than this share of a look is a ghost: the LEDs of the line before shown
/// for a moment on the next, between the program's writes.
const GHOST: f32 = 0.01;

/// What a look at the LEDs saw.
#[derive(Clone, Debug)]
pub(crate) struct Look {
    /// The share of the look each LED was on (row × 8 + column).
    pub(crate) duty: [f32; 128],
    /// The LEDs on all through the look, without a gap.
    pub(crate) steady: [bool; 128],
}

impl Matrix {
    /// An LED off for longer than `gap` cycles has gone off.
    pub(crate) fn new(gap: u64) -> Self {
        Matrix {
            on: [0; 128],
            last_on: [0; 128],
            on_since: [0; 128],
            gap,
            digits: [0; 16],
            held: [0; 16],
            since: 0,
            looked: 0,
        }
    }

    /// Adds the time since the last change to the LEDs that were on: `rows` selected (a bit
    /// each), `leds` lit in them, `segments` shown on them; `now` in cycles.
    pub(crate) fn settle(&mut self, now: u64, rows: u16, leds: u8, segments: u8) {
        let since = self.since;
        let elapsed = now.saturating_sub(since);
        self.since = now;
        if elapsed == 0 {
            return;
        }
        let mut rest = rows;
        while rest != 0 {
            let row = rest.trailing_zeros() as usize & 15;
            rest &= rest - 1;
            if elapsed >= self.held[row] {
                self.digits[row] = segments;
                self.held[row] = elapsed;
            }
            if leds == 0 {
                continue;
            }
            for column in 0..8 {
                if leds & (1 << column) != 0 {
                    let i = row * 8 + column;
                    self.on[i] += elapsed;
                    if since.saturating_sub(self.last_on[i]) > self.gap {
                        self.on_since[i] = since;
                    }
                    self.last_on[i] = now;
                }
            }
        }
    }

    /// What the LEDs did since the last look, as of `now`; the next look starts.
    pub(crate) fn look(&mut self, now: u64) -> Look {
        let start = self.looked;
        let span = now.saturating_sub(start).max(1) as f32;
        self.looked = now;
        self.held = [0; 16];
        let on = std::mem::replace(&mut self.on, [0; 128]);
        let duty = on.map(|t| t as f32 / span);
        let mut steady = [false; 128];
        for (i, s) in steady.iter_mut().enumerate() {
            *s = self.on_since[i] <= start
                && self.last_on[i] > start
                && now.saturating_sub(self.last_on[i]) <= self.gap
                && duty[i] > GHOST;
        }
        Look { duty, steady }
    }
}
