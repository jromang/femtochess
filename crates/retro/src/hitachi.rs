//! What the machines on a Hitachi HD6301 or HD6303 ([`crate::cpu::hd6301`]) share: the CPU run
//! by deadlines, LEDs in a matrix and their on-times, and the board's squares (buttons pressed
//! for a moment, or pieces seen by magnets).
//!
//! The CPU runs in slices: each ends at the next deadline (the end of the run, a change the
//! board makes by itself such as a pressed square let go, or at most [`SLICE`] cycles), where the
//! board is serviced. Nothing is polled per instruction; the board is told the cycle count of
//! each instruction it sees, so the LEDs' on-times and a serial line's bits are timed to the
//! cycle.
//!
//! Every machine drives its CPU through the same bus, [`Bus63`]: its memory map as data, its own
//! code ([`Io63`]) behind a call. The core and the run loop are built once.
//!
//! Time is counted in E cycles, a quarter of the crystal's frequency.

use std::sync::Arc;

use shakmaty::{Bitboard, Rank, Square};

use crate::bus8::{Bus63, Io63, Map, Pins63};
use crate::cpu::hd6301::{Cpu, Variant};
use crate::follow::Halt;

/// The longest slice, in E cycles.
pub(crate) const SLICE: u64 = 256;
/// Slices between two looks at the stop flag (at 3 MHz, about 45 a second).
const STOP_EVERY: u32 = 256;

/// The machine around the CPU: its I/O, cloned with the machine.
pub(crate) trait Board: Io63 + Clone {}

impl<B: Io63 + Clone> Board for B {}

/// A machine's memories: what serves each page, its ROM image (shared by the machine's
/// snapshots), the size of its RAM (zeroed at first).
pub(crate) struct Memories {
    pub(crate) map: Map,
    pub(crate) rom: Arc<[u8]>,
    pub(crate) ram: usize,
}

/// The CPU and the machine around it, its time counted in E cycles.
#[derive(Clone)]
pub(crate) struct Core<B: Board> {
    pub(crate) cpu: Cpu,
    pub(crate) board: B,
    map: Arc<Map>,
    rom: Arc<[u8]>,
    ram: Box<[u8]>,
    /// The cycle count of the instruction under way, as the bus tells the board.
    pins: Pins63,
    /// E cycles a second.
    clock: u64,
}

impl<B: Board> Core<B> {
    /// The CPU `variant` on `board` and `memories`, reset, its crystal at `crystal` Hz.
    pub(crate) fn new(variant: Variant, board: B, crystal: u64, memories: Memories) -> Core<B> {
        let mut core = Core {
            cpu: Cpu::new(variant),
            board,
            map: Arc::new(memories.map),
            rom: memories.rom,
            ram: vec![0; memories.ram].into_boxed_slice(),
            pins: Pins63::default(),
            clock: (crystal / 4).max(1),
        };
        core.reset();
        core
    }

    /// The CPU and its bus.
    fn parts(&mut self) -> (&mut Cpu, Bus63<'_>) {
        let bus = Bus63::new(
            &self.map,
            &self.rom,
            &mut self.ram,
            &mut self.pins,
            &mut self.board,
        );
        (&mut self.cpu, bus)
    }

    /// A reset: the program starts again, the RAM kept (a machine woken from standby).
    pub(crate) fn reset(&mut self) {
        let (cpu, mut bus) = self.parts();
        cpu.reset(&mut bus);
    }

    /// The strobe input IS3 (IS on the Y parts) at `level`.
    pub(crate) fn set_is3(&mut self, level: bool) {
        let (cpu, mut bus) = self.parts();
        cpu.set_is3(&mut bus, level);
    }

    pub(crate) fn cycles(&self) -> u64 {
        self.cpu.cycles()
    }

    /// E cycles a second.
    pub(crate) fn clock(&self) -> u64 {
        self.clock
    }

    /// The machine's time since it was switched on.
    pub(crate) fn seconds(&self) -> f64 {
        self.cpu.cycles() as f64 / self.clock as f64
    }

    /// `seconds` of the machine's time in E cycles.
    pub(crate) fn cycles_in(&self, seconds: f64) -> u64 {
        (seconds.max(0.0) * self.clock as f64) as u64
    }

    /// Runs the machine for `seconds` of its time; `stop` is looked at now and then.
    pub(crate) fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let end = self.cpu.cycles() + self.cycles_in(seconds);
        self.run_until(end, stop)
    }

    /// Runs the machine until its cycle count reaches `end`.
    pub(crate) fn run_until(&mut self, end: u64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let (cpu, mut bus) = self.parts();
        run_until(cpu, &mut bus, end, stop)
    }
}

/// Runs `cpu` on `bus` until its cycle count reaches `end`: the one run loop of all the
/// machines.
#[inline(never)]
fn run_until(
    cpu: &mut Cpu,
    bus: &mut Bus63<'_>,
    end: u64,
    stop: &dyn Fn() -> bool,
) -> Result<(), Halt> {
    let mut slices = 0u32;
    loop {
        let now = cpu.cycles();
        if now >= end {
            return Ok(());
        }
        let mut next = bus.io.next_event();
        if now >= next {
            bus.io.service(cpu, now);
            next = bus.io.next_event();
        }
        let deadline = end.min(now + SLICE).min(next.max(now + 1));
        // At most SLICE cycles: counted in 32 bits.
        let budget = (deadline - now) as u32;
        bus.pins.start = now;
        // Long host slices often start in a polling loop. Try once per
        // slice so that ordinary interpretation has no extra per-step cost.
        let mut used = if budget >= 16 {
            cpu.poll_rom(bus, bus.rom_window(), budget)
        } else {
            0
        };
        while used < budget {
            bus.pins.elapsed = used;
            used += cpu.step(bus);
        }
        slices = slices.wrapping_add(1);
        if slices.is_multiple_of(STOP_EVERY) && stop() {
            return Err(Halt::Stopped);
        }
    }
}

/// The ROM image, `N` bytes (a power of two), from `bytes` placed at `at`; the rest `0xFF`.
pub(crate) fn image<const N: usize>(parts: &[(usize, &[u8])]) -> std::sync::Arc<[u8; N]> {
    crate::r65c02::image(parts)
}

/// LEDs in a matrix of up to 16 rows of 16: rows chosen by a select mask, columns by a data
/// word (a row's column lit when both are); their on-times added up as the program drives them.
#[derive(Clone, Debug)]
pub(crate) struct Lamps {
    select: u16,
    data: u16,
    since: u64,
    on: [u32; 256],
}

impl Default for Lamps {
    fn default() -> Self {
        Lamps {
            select: 0,
            data: 0,
            since: 0,
            on: [0; 256],
        }
    }
}

impl Lamps {
    /// The program drives rows `select` (bit n for row n) with columns `data`, at `now`.
    #[inline]
    pub(crate) fn drive(&mut self, now: u64, select: u16, data: u16) {
        if select == self.select && data == self.data {
            return;
        }
        self.settle(now);
        self.select = select;
        self.data = data;
    }

    /// Adds the time since the last change to the LEDs that were lit.
    fn settle(&mut self, now: u64) {
        let elapsed = now.saturating_sub(self.since).min(u64::from(u32::MAX)) as u32;
        self.since = now;
        if elapsed == 0 || self.data == 0 {
            return;
        }
        let mut rows = self.select;
        while rows != 0 {
            let row = rows.trailing_zeros() as usize & 15;
            rows &= rows - 1;
            let mut columns = self.data;
            while columns != 0 {
                let column = columns.trailing_zeros() as usize & 15;
                columns &= columns - 1;
                let on = &mut self.on[row * 16 + column];
                *on = on.saturating_add(elapsed);
            }
        }
    }

    /// The LEDs' duty since `since` (the last look), up to `now`; their counts started again.
    pub(crate) fn take(&mut self, since: u64, now: u64) -> Lights {
        self.settle(now);
        let span = now.saturating_sub(since).max(1) as f32;
        let on = std::mem::replace(&mut self.on, [0; 256]);
        Lights {
            duty: on.map(|t| t as f32 / span),
        }
    }
}

/// LEDs over a look: the share of the time each was on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lights {
    duty: [f32; 256],
}

impl Lights {
    /// The share of the look the LED of `row` (0 to 15) and `column` (0 to 15) was on.
    pub fn duty(&self, row: usize, column: usize) -> f32 {
        self.duty[(row & 15) * 16 + (column & 15)]
    }
}

/// A board's squares: pieces seen by magnets (reed switches), or buttons pressed one at a time,
/// the one pressed reading pressed until `until` (MAME's sensor board delay).
#[derive(Clone, Copy, Debug)]
pub(crate) struct Squares {
    pub(crate) occupied: Bitboard,
    pub(crate) pressed: Option<Square>,
    pub(crate) until: u64,
}

impl Default for Squares {
    /// The pieces in the starting position, nothing pressed.
    fn default() -> Self {
        Squares {
            occupied: Bitboard::from_rank(Rank::First)
                | Bitboard::from_rank(Rank::Second)
                | Bitboard::from_rank(Rank::Seventh)
                | Bitboard::from_rank(Rank::Eighth),
            pressed: None,
            until: 0,
        }
    }
}

impl Squares {
    /// The pieces of file `file` (0 for a): bit n for the rank n + 1.
    #[inline]
    pub(crate) fn pieces_of_file(&self, file: u32) -> u8 {
        // Bit 8n of the file's squares gathered into bit n.
        let file = (self.occupied.0 >> (file & 7)) & 0x0101_0101_0101_0101;
        (file.wrapping_mul(0x0102_0408_1020_4080) >> 56) as u8
    }

    /// The square pressed on file `file` (0 for a): bit n for the rank n + 1.
    #[inline]
    pub(crate) fn pressed_on_file(&self, file: u32) -> u8 {
        match self.pressed {
            Some(s) if u32::from(s.file()) == file => 1 << (u32::from(s.rank()) & 7),
            _ => 0,
        }
    }

    /// The square pressed on rank `rank` (0 for the first): bit n for the file n (a = 0).
    #[inline]
    pub(crate) fn pressed_on_rank(&self, rank: u32) -> u8 {
        match self.pressed {
            Some(s) if u32::from(s.rank()) == rank => 1 << (u32::from(s.file()) & 7),
            _ => 0,
        }
    }

    pub(crate) fn next_event(&self) -> u64 {
        if self.pressed.is_some() {
            self.until
        } else {
            u64::MAX
        }
    }

    /// Lets go of the pressed square once its time is up.
    pub(crate) fn service(&mut self, now: u64) {
        if now >= self.until {
            self.pressed = None;
        }
    }
}
