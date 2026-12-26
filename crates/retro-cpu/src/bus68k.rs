//! What the 68000-family machines share: their one bus ([`Bus68k`]), memories as fixed-size
//! arrays, a CPU run for a slice of cycles, and a hash table shared by a machine's snapshots.

use std::sync::{Arc, Mutex};

mod bus;
pub mod link;

pub use bus::{Bus68k, Io68k, Pins};

use m68k::Processor;
use m68k::m68000::RunState;

/// A zeroed array of `N` bytes on the heap.
pub fn zeroed<const N: usize>() -> Box<[u8; N]> {
    filled(0)
}

/// An array of `N` bytes on the heap, every one `value`.
pub fn filled<const N: usize>(value: u8) -> Box<[u8; N]> {
    match vec![value; N].into_boxed_slice().try_into() {
        Ok(array) => array,
        Err(_) => unreachable!("a vector of N bytes"),
    }
}

// Leave room for a 16-byte aligned window even when the allocator
// only guarantees byte alignment. A clone can have different padding.
pub struct FastRam(Box<[u8; 0x8000 + 15]>);

debug_of! { [impl std::fmt::Debug for FastRam] "FastRam" }

impl Default for FastRam {
    fn default() -> Self {
        Self::new()
    }
}

impl FastRam {
    pub fn new() -> Self {
        Self(zeroed())
    }

    pub fn bytes(&mut self) -> &mut [u8] {
        let start = self.0.as_ptr().align_offset(16);
        &mut self.0[start..start + 0x8000]
    }
}

impl Clone for FastRam {
    fn clone(&self) -> Self {
        let mut copy = Self::new();
        let start = self.0.as_ptr().align_offset(16);
        copy.bytes().copy_from_slice(&self.0[start..start + 0x8000]);
        copy
    }
}

#[test]
fn cloned_fast_ram_preserves_the_aligned_guest_window() {
    let mut ram = FastRam::new();
    assert!(ram.bytes().as_ptr().addr().is_multiple_of(16));
    ram.bytes()[0] = 23;
    ram.bytes()[0x7fff] = 91;
    let mut snapshot = ram.clone();
    assert!(snapshot.bytes().as_ptr().addr().is_multiple_of(16));
    assert_eq!(snapshot.bytes(), ram.bytes());
    ram.bytes().fill(0);
    assert_eq!(snapshot.bytes()[0], 23);
    assert_eq!(snapshot.bytes()[0x7fff], 91);
}

/// `bytes` at the start of an array of `N` bytes (padded with `pad`), shared.
pub fn rom<const N: usize>(bytes: &[u8], pad: u8) -> Arc<[u8; N]> {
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
pub fn run_slice(cpu: &mut Processor, bus: &mut Bus68k<'_>, cycles: u32) -> u32 {
    run_inner(cpu, bus, cycles, false).0
}

/// Borrow a processor for a run including every link rendezvous. The CPU
/// cannot be observed by a snapshot until Drop has restored its registers.
pub struct Slices<'a> {
    cpu: &'a mut Processor,
    #[cfg(feature = "m68k-jit")]
    native: Option<crate::jit68k::Classic>,
    #[cfg(feature = "m68k-jit")]
    frame: crate::jit68k::Frame,
}

debug_of! { [impl std::fmt::Debug for Slices<'_>] "Slices" }

impl<'a> Slices<'a> {
    #[cfg_attr(
        not(feature = "m68k-jit"),
        expect(unused_variables, reason = "what it has for the translator")
    )]
    pub fn new(cpu: &'a mut Processor, bus: &Bus68k<'_>) -> Self {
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
    pub fn run(&mut self, bus: &mut Bus68k<'_>, slice: u32) -> u32 {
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
    pub fn run_private(
        &mut self,
        bus: &mut Bus68k<'_>,
        left: u32,
        flow: &link::Handoff<'_>,
    ) -> Option<u32> {
        if let (Some(jit), Processor::M68000(cpu)) = (&self.native, &mut *self.cpu) {
            return jit.run_private(cpu, bus, left, &mut self.frame, flow);
        }
        None
    }

    /// Complete a partial native slice from the exact guard that failed.
    #[cfg(feature = "m68k-jit")]
    pub fn finish_private(&mut self, bus: &mut Bus68k<'_>, clocks: u32, slice: u32) -> u32 {
        let (Some(jit), Processor::M68000(cpu)) = (&self.native, &mut *self.cpu) else {
            unreachable!("only a linked 68000 can start a private slice");
        };
        jit.after_native(cpu, bus, &mut self.frame, clocks, slice).0
    }

    /// Only expose a running, non-tracing CPU executing the current ROM.
    pub fn rom_pc_a5(&self, rom: &[u8]) -> Option<(u32, u32)> {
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

    pub fn halted(&self) -> bool {
        halted(self.cpu)
    }
    pub fn reset(&mut self, bus: &mut Bus68k<'_>) {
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
pub fn run_cycles(cpu: &mut Processor, bus: &mut Bus68k<'_>, cycles: u32) -> (u32, u32) {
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
pub fn halted(cpu: &Processor) -> bool {
    match cpu {
        Processor::M68000(c) => c.run_state() == RunState::Halted,
        Processor::M68k(c) => c.halted,
    }
}

/// A 68020 or later on the family engine, without its 68020 timing (a quarter slower here):
/// it counts four clocks a bus access. Its clock is raised to match the CPU's speed
/// ([`m68020_clock`]).
pub fn family(model: m68k::Model) -> Processor {
    Processor::M68k(Box::new(m68k::Cpu::new(model)))
}

/// A 68020's clock in the family engine's clocks: its own times this, per thousand. The
/// engine counts 7.35 clocks an instruction where rc-m68k's own 68020 timing counts 3.4
/// (measured on the Elite Avant Garde 2325's program, searching).
pub(crate) const FAMILY_PER_MILLE: u64 = 2162;

/// A 68020 at `hz` in the family engine's clocks.
pub const fn m68020_clock(hz: u64) -> u64 {
    hz * FAMILY_PER_MILLE / 1000
}

/// A memory the snapshots of a machine share, for its hash table: a cache of the program's
/// searches, so a snapshot taken back to needs no copy of its own (its entries are other
/// positions' and stay valid). The machine running holds it for the time of a run.
#[derive(Clone, Debug)]
pub struct Shared<const N: usize>(Arc<Mutex<Box<[u8; N]>>>);

impl<const N: usize> Default for Shared<N> {
    fn default() -> Self {
        Self::new()
    }
}

impl<const N: usize> Shared<N> {
    pub fn new() -> Self {
        Shared(Arc::new(Mutex::new(zeroed())))
    }

    #[cfg(any(feature = "board-bench", feature = "rv32-bench"))]
    pub fn isolate(&mut self) {
        let copy = Self::new();
        copy.lock().copy_from_slice(self.lock().as_slice());
        *self = copy;
    }

    /// The memory, for the time of a run.
    pub fn lock(&self) -> std::sync::MutexGuard<'_, Box<[u8; N]>> {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}
