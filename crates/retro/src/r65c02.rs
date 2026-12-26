//! What the R65C02 machines of [`crate::sexpert`], [`crate::cexpert`], [`crate::dominator`] and
//! [`crate::yeno`] share: the CPU run by deadlines, their periodic interrupt and the
//! LEDs' on-times.
//!
//! The CPU runs in slices of a few dozen instructions: each slice ends at the next deadline (the
//! interrupt line rising or falling, a pressed square let go, the end of the run, or at most
//! [`SLICE`] cycles), where the board is serviced. Nothing is polled per instruction; the board
//! knows the time a slice started, close enough for the LEDs' duty.

use crate::bus65::{self, Io65, Memory};
use crate::cpu::m65::{Cpu, R65c02};
use shakmaty::Square;

use crate::follow::Halt;

/// The longest slice, in cycles: the resolution of the LEDs' timing.
pub(crate) const SLICE: u64 = 128;
/// Slices between two looks at the stop flag (at 4 MHz, about 30 a second).
const STOP_EVERY: u32 = 1024;

/// A periodic interrupt: every `cycles / per` cycles (`clock / hz` for `hz` times a second), the
/// fraction of a cycle carried from one period to the next; the line held `pulse` cycles each
/// time.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Ticker {
    whole: u64,
    fraction: u32,
    per: u32,
    carried: u32,
    pulse: u64,
    next: u64,
    falls: u64,
    high: bool,
}

impl Ticker {
    pub(crate) fn new(cycles: u64, per: u32, pulse: u64) -> Ticker {
        let per = per.max(1);
        let whole = cycles / u64::from(per);
        Ticker {
            whole,
            fraction: (cycles % u64::from(per)) as u32,
            per,
            carried: 0,
            pulse: pulse.max(1),
            next: whole,
            falls: 0,
            high: false,
        }
    }

    /// The next time the line changes.
    #[inline]
    fn deadline(&self) -> u64 {
        if self.high { self.falls } else { self.next }
    }

    /// The line's change due at `now`, if any: `Some(level)`. A line raised stays up for at
    /// least an instruction, however late the instruction before ended: the CPU sees every
    /// pulse.
    #[inline]
    fn update(&mut self, now: u64) -> Option<bool> {
        if self.high && now >= self.falls {
            self.high = false;
            return Some(false);
        }
        if !self.high && now >= self.next {
            self.high = true;
            self.falls = (self.next + self.pulse).max(now + 1);
            self.next += self.whole;
            self.carried += self.fraction;
            if self.carried >= self.per {
                self.carried -= self.per;
                self.next += 1;
            }
            return Some(true);
        }
        None
    }
}

/// The board around the CPU on the shared bus, as the run loop drives it.
pub(crate) trait Board: Io65 + Clone {
    /// The cycle count the next slice starts at.
    fn set_now(&mut self, now: u64);
    /// The periodic interrupt's line, high or low: the IRQ or the NMI in `pins`.
    fn set_interrupt(&mut self, pins: &mut bus65::Pins, on: bool);
    /// When the board next changes by itself (a pressed square let go); `u64::MAX` if never.
    fn next_event(&self) -> u64 {
        u64::MAX
    }
    /// The change due at `now`.
    fn service(&mut self, _now: u64) {}
}

/// The CPU (a Rockwell R65C02, or a CMOS part running the same code), its memory and its
/// board, on the shared bus, its time counted in its own cycles.
#[derive(Clone)]
pub(crate) struct Core<B: Board> {
    cpu: Cpu<R65c02>,
    mem: Memory,
    board: B,
    ticker: Ticker,
    pub(crate) clock: u64,
}

impl<B: Board> Core<B> {
    /// The CPU reset, on `mem` and `board`, clocked at `clock` Hz, its interrupt from `ticker`.
    /// A CPU that waits (WAI) idles to the end of the slice.
    pub(crate) fn new(mut mem: Memory, mut board: B, clock: u64, ticker: Ticker) -> Core<B> {
        let mut cpu = Cpu::new();
        mem.pins.idle_on_wait = true;
        cpu.reset(&mut mem.bus(&mut board));
        Core {
            cpu,
            mem,
            board,
            ticker,
            clock,
        }
    }

    pub(crate) fn board(&mut self) -> &mut B {
        &mut self.board
    }

    /// The memories.
    pub(crate) fn mem(&mut self) -> &mut Memory {
        &mut self.mem
    }

    pub(crate) fn cycles(&self) -> u64 {
        self.cpu.cycles()
    }

    /// The machine's time since it was switched on.
    pub(crate) fn seconds(&self) -> f64 {
        self.cpu.cycles() as f64 / self.clock as f64
    }

    /// `seconds` of the machine's time in cycles.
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
        let mut slices = 0u32;
        loop {
            let now = self.cpu.cycles();
            if now >= end {
                return Ok(());
            }
            if let Some(level) = self.ticker.update(now) {
                self.board.set_interrupt(&mut self.mem.pins, level);
            }
            let event = self.board.next_event();
            if now >= event {
                self.board.service(now);
            }
            let deadline = end
                .min(now + SLICE)
                .min(self.ticker.deadline())
                .min(self.board.next_event().max(now + 1));
            self.board.set_now(now);
            // The lines change only here, between two slices. WAI waits for the next interrupt;
            // anything else is a CPU gone astray.
            self.mem.pins.deadline = deadline;
            if !bus65::run(&mut self.cpu, &mut self.mem.bus(&mut self.board)) {
                return Err(Halt::Crashed);
            }
            slices = slices.wrapping_add(1);
            if slices.is_multiple_of(STOP_EVERY) && stop() {
                return Err(Halt::Stopped);
            }
        }
    }
}

/// LEDs in a matrix: rows chosen by a select mask, columns by a data byte (a row's column
/// lit when both are); their on-times added up as the program drives them.
#[derive(Clone, Debug)]
pub(crate) struct Lamps {
    select: u16,
    data: u8,
    since: u64,
    on: [u64; 128],
}

impl Default for Lamps {
    fn default() -> Self {
        Lamps {
            select: 0,
            data: 0,
            since: 0,
            on: [0; 128],
        }
    }
}

impl Lamps {
    /// The program drives rows `select` (bit n for row n) with columns `data`, at `now`.
    #[inline]
    pub(crate) fn drive(&mut self, now: u64, select: u16, data: u8) {
        if select == self.select && data == self.data {
            return;
        }
        self.settle(now);
        self.select = select;
        self.data = data;
    }

    /// Adds the time since the last change to the LEDs that were lit.
    fn settle(&mut self, now: u64) {
        let elapsed = now.saturating_sub(self.since);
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
                let column = columns.trailing_zeros() as usize & 7;
                columns &= columns - 1;
                self.on[row * 8 + column] += elapsed;
            }
        }
    }

    /// The LEDs' duty since `since` (the last look), up to `now`; their counts started again.
    pub(crate) fn take(&mut self, since: u64, now: u64) -> Leds {
        self.settle(now);
        let span = now.saturating_sub(since).max(1) as f32;
        let on = std::mem::replace(&mut self.on, [0; 128]);
        Leds {
            duty: on.map(|t| t as f32 / span),
        }
    }
}

/// The LEDs over a look: the share of the time each was on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Leds {
    duty: [f32; 128],
}

impl Leds {
    /// The share of the look the LED of `row` (0 to 15) and `column` (0 to 7) was on.
    pub fn duty(&self, row: usize, column: usize) -> f32 {
        self.duty[(row & 15) * 8 + (column & 7)]
    }
}

/// A sensory board's squares pressed one at a time: the one pressed reads as pressed until
/// `until` (MAME's sensor board delay).
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Press {
    pub(crate) square: Option<Square>,
    pub(crate) until: u64,
}

impl Press {
    /// The rank's squares pressed, for `rank` 0 (the first) to 7: bit 0 for the a-file.
    #[inline]
    pub(crate) fn rank(&self, rank: u32) -> u8 {
        match self.square {
            Some(s) if u32::from(s.rank()) == rank => 1 << (u32::from(s.file()) & 7),
            _ => 0,
        }
    }

    /// The file's squares pressed, for `file` 0 (a) to 7: bit 0 for the first rank.
    #[inline]
    pub(crate) fn file(&self, file: u32) -> u8 {
        match self.square {
            Some(s) if u32::from(s.file()) == file => 1 << (u32::from(s.rank()) & 7),
            _ => 0,
        }
    }

    pub(crate) fn next_event(&self) -> u64 {
        if self.square.is_some() {
            self.until
        } else {
            u64::MAX
        }
    }

    pub(crate) fn service(&mut self, now: u64) {
        if now >= self.until {
            self.square = None;
        }
    }
}
