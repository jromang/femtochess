//! What the 68000-family machines share: their one bus ([`Bus68k`]), memories as fixed-size
//! arrays, a CPU run for a slice of cycles, a hash table shared by a machine's snapshots, and
//! the on-time of multiplexed LEDs.

use std::sync::{Arc, Mutex};

mod bus;

pub(crate) use bus::{Bus68k, Io68k, Pins};

use m68k::Processor;
use m68k::m68000::RunState;

/// One RV32 register carries a 24-bit latch address and its status.
/// Neither V5 status port can match the absent address 0xff_ffff.
#[cfg(feature = "m68k-jit")]
#[derive(Clone, Copy)]
pub(crate) struct LinkStatus(pub(crate) u32);
#[cfg(feature = "m68k-jit")]
impl LinkStatus {
    pub(crate) const ABSENT: Self = Self(u32::MAX);

    pub(crate) fn new(address: u32, byte: u8) -> Self {
        debug_assert!(address < 0xff_ffff);
        Self(address << 8 | u32::from(byte))
    }
}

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

/// Runs `cpu` on `bus` for at least `cycles` of its clocks, the interrupt level on its pins
/// looked at before each instruction; the clocks it ran.
#[inline]
pub(crate) fn run_slice(cpu: &mut Processor, bus: &mut Bus68k<'_>, cycles: u32) -> u32 {
    run_inner(cpu, bus, cycles, false).0
}

/// Borrow a processor for a run including every link rendezvous. The CPU
/// cannot be observed by a snapshot until Drop has restored its registers.
pub(crate) struct Slices<'a> {
    cpu: &'a mut Processor,
    #[cfg(feature = "m68k-jit")]
    native: Option<crate::jit68k::Classic>,
    #[cfg(feature = "m68k-jit")]
    frame: crate::jit68k::Frame,
}

impl<'a> Slices<'a> {
    #[cfg_attr(
        not(feature = "m68k-jit"),
        expect(unused_variables, reason = "what it has for the translator")
    )]
    pub(crate) fn new(cpu: &'a mut Processor, bus: &Bus68k<'_>) -> Self {
        Self {
            cpu,
            #[cfg(feature = "m68k-jit")]
            native: if bus.classic {
                bus.pins.classic.clone()
            } else {
                None
            },
            #[cfg(feature = "m68k-jit")]
            frame: crate::jit68k::Frame::default(),
        }
    }
    #[inline]
    pub(crate) fn run(&mut self, bus: &mut Bus68k<'_>, slice: u32) -> u32 {
        #[cfg(feature = "m68k-jit")]
        if let (Some(jit), Processor::M68000(cpu)) = (&self.native, &mut *self.cpu) {
            return jit.run(cpu, bus, slice, &mut self.frame).0;
        }
        run_slice(self.cpu, bus, slice)
    }
    /// Try a chain of clean V5 slices. Any unspent clocks
    /// return to the ordinary run loop, including on an interpreter exit.
    #[cfg(feature = "m68k-jit")]
    #[inline]
    pub(crate) fn run_private(
        &mut self,
        bus: &mut Bus68k<'_>,
        left: u32,
        flow: &crate::eag68k::Handoff<'_>,
    ) -> Option<u32> {
        if let (Some(jit), Processor::M68000(cpu)) = (&self.native, &mut *self.cpu) {
            return jit.run_private(cpu, bus, left, &mut self.frame, flow);
        }
        None
    }

    /// Complete a partial native slice from the exact guard that failed.
    #[cfg(feature = "m68k-jit")]
    pub(crate) fn finish_private(&mut self, bus: &mut Bus68k<'_>, clocks: u32, slice: u32) -> u32 {
        let (Some(jit), Processor::M68000(cpu)) = (&self.native, &mut *self.cpu) else {
            unreachable!("only a linked 68000 can start a private slice");
        };
        jit.after_native(cpu, bus, &mut self.frame, clocks, slice).0
    }

    /// Only expose a running, non-tracing CPU executing the current ROM.
    pub(crate) fn rom_pc_a5(&self, rom: &[u8]) -> Option<(u32, u32)> {
        #[cfg(feature = "m68k-jit")]
        if let Some(jit) = &self.native
            && let Some(state) = jit.live_pc_a5(&self.frame)
        {
            return Some(state);
        }
        let Processor::M68000(cpu) = &*self.cpu else {
            return None;
        };
        let queue = rom.get(cpu.pc as usize..)?.first_chunk::<4>()?;
        let [a, b] = cpu.prefetch();
        (cpu.run_state() == RunState::Running
            && cpu.sr() & 0x8000 == 0
            && cpu.pc & 1 == 0
            && u32::from_be_bytes(*queue) == (u32::from(a) << 16 | u32::from(b)))
        .then_some((cpu.pc, cpu.a[5]))
    }

    pub(crate) fn halted(&self) -> bool {
        halted(self.cpu)
    }
    pub(crate) fn reset(&mut self, bus: &mut Bus68k<'_>) {
        self.flush();
        self.cpu.reset(bus);
    }
    fn flush(&mut self) {
        #[cfg(feature = "m68k-jit")]
        if let (Some(jit), Processor::M68000(cpu)) = (&self.native, &mut *self.cpu) {
            jit.flush(cpu, &mut self.frame);
        }
    }
}
impl Drop for Slices<'_> {
    fn drop(&mut self) {
        self.flush();
    }
}

/// Select the CPU once per slice. The family engine can keep its hot
/// registers across instructions and only save its host registers once.
#[inline(never)]
pub(crate) fn run_cycles(cpu: &mut Processor, bus: &mut Bus68k<'_>, cycles: u32) -> (u32, u32) {
    run_inner(cpu, bus, cycles, true)
}

#[cfg_attr(
    not(feature = "m68k-jit"),
    expect(
        unused_variables,
        reason = "for the translator, which may not count them"
    )
)]
#[inline(never)]
fn run_inner(
    cpu: &mut Processor,
    bus: &mut Bus68k<'_>,
    cycles: u32,
    count_steps: bool,
) -> (u32, u32) {
    // Some classic ROMs reuse the step register for latch status.
    #[cfg(feature = "m68k-jit")]
    if bus.classic
        && (!count_steps
            || bus
                .pins
                .classic
                .as_ref()
                .is_some_and(crate::jit68k::Classic::counts_steps))
        && let Processor::M68000(c) = cpu
        && let Some(jit) = bus.pins.classic.take()
    {
        let mut frame = crate::jit68k::Frame::default();
        let result = jit.run(c, bus, cycles, &mut frame);
        jit.flush(c, &mut frame);
        bus.pins.classic = Some(jit);
        return result;
    }
    #[cfg(feature = "m68k-jit")]
    if let Processor::M68k(c) = cpu
        && c.model.at_least_020()
        && !c.timing
        && cycles > 0
        && let Some(mut jit) = bus.pins.jit.take().or_else(crate::jit68k::Cache::new)
    {
        let result = jit.run(cpu, bus, cycles, count_steps);
        bus.pins.jit = Some(jit);
        return result;
    }
    interpret(cpu, bus, cycles, 0, NO_LOOP)
}

/// No counted loop to watch. The first element is the entry PC, the second
/// is the branch PC. The translator only accepts even entry addresses.
pub(crate) const NO_LOOP: (u32, u32) = (1, 1);

/// Resume at a cycle offset within the original slice. Timed I/O must see
/// the elapsed clocks even when translated blocks precede the access.
#[cfg_attr(
    not(feature = "m68k-jit"),
    expect(unused_variables, reason = "for the translator's loops")
)]
#[inline(never)]
pub(crate) fn interpret(
    cpu: &mut Processor,
    bus: &mut Bus68k<'_>,
    cycles: u32,
    start: u32,
    watch: (u32, u32),
) -> (u32, u32) {
    let mut used = start;
    let mut steps = 0;
    match cpu {
        Processor::M68000(c) => {
            while used < cycles {
                bus.pins.elapsed = used;
                c.set_ipl(bus.pins.ipl);
                used += c.step(bus) + std::mem::take(&mut bus.pins.waits);
                steps += 1;
            }
        }
        Processor::M68k(c) => {
            let c = &mut **c;
            while used < cycles {
                bus.pins.elapsed = used;
                c.ipl = bus.pins.ipl;
                used += c.step(bus) + std::mem::take(&mut bus.pins.waits);
                steps += 1;
                // Keep one cheap entry comparison in the interpreter even
                // while full trace discovery is on cooldown. Re-decode
                // the entire loop on a hit in case its code has changed.
                #[cfg(feature = "m68k-jit")]
                if c.pc == watch.0
                    && used < cycles
                    && crate::jit68k::eligible(c, bus)
                    && let Some((cost, n)) =
                        crate::jit68k::counted::run(c, bus, watch.1, cycles - used)
                {
                    used += cost;
                    steps += n;
                }
            }
        }
    }
    (used, steps)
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

    #[cfg(any(feature = "board-bench", feature = "rv32-bench"))]
    pub(crate) fn isolate(&mut self) {
        let copy = Self::new();
        copy.lock().copy_from_slice(self.lock().as_slice());
        *self = copy;
    }

    /// The memory, for the time of a run.
    pub(crate) fn lock(&self) -> std::sync::MutexGuard<'_, Box<[u8; N]>> {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

/// The time each LED of a multiplexed matrix was on: up to 16 rows (one or more selected at a
/// time) of 8 LEDs, and the segments each row showed last (for 7-segment digits).
#[derive(Clone, Debug)]
#[cfg_attr(any(test, feature = "rv32-bench"), derive(PartialEq, Eq))]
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
