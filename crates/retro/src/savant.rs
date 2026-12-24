//! Novag's Savant (1981) and Savant II (1982), David Kittinger's MyChess program on a Z80, with
//! a Fairchild 3870 microcontroller (an F8) driving the LCD, its touch-sensitive overlay and the
//! keys. The hardware follows MAME's driver (`src/mame/novag/savant.cpp`, BSD-3-Clause,
//! copyright hap, thanks to Berger):
//!
//! - the Z80B at 6 MHz: 24 KB of ROM (32 KB on the Savant II, its fourth ROM at `$8000`), 4 KB
//!   of RAM at `$C000`, 256 nibbles of battery-backed RAM at `$D000`, no interrupt. Any access
//!   to its port `$C0` puts it in WAIT and BUSREQ with the address's high byte on the data bus
//!   for the 3870, and raises the 3870's external interrupt; once the 3870 lets it go, the
//!   access is made again: a read returns what the 3870 left on the bus. Port `$C4` reads the
//!   3870's P1.2;
//! - the 3870 at 2 MHz (its timer the 38T56's, vector `$0020`): its port 0 is the data bus
//!   (inverted), port 1 its control (bit 0 rising releases the Z80's WAIT and the external
//!   interrupt, bit 1 its BUSREQ, bit 2 the Z80's status, bit 4 the LCD drivers' strobe, bits 5
//!   to 7 the keys' lines), port 4 shifts a bit into each of the HLCD0538 and HLCD0539 (bits 0
//!   and 4, inverted) and selects the touchscreen's ranks, port 5 reads them;
//! - an LCD of 8 rows of 51 segments: the board's 64 squares and the clock; the pieces are
//!   drawn with their colours, which is how the machine's move is read.
//!
//! The two CPUs run apart: the Z80 up to a slice ahead of the 3870, the 3870 then catching up;
//! they meet only where the Z80 stalls on port `$C0` (the 3870 brought to that moment, given
//! the request, run until it lets the Z80 go, the Z80 resuming then), through [`Link`]. Each
//! could run on its own host core.
//!
//! The ROMs are the user's own (`engines/retro/savant.zip`… on the card), never in this
//! repository.

use std::sync::Arc;
use std::time::Duration;

use shakmaty::{Chess, Color, Move, Position, Role, Square};

use crate::bus8::{Io80, Map, Memory, Pins80};
use crate::cpu::f8;
use crate::cpu::z80;
pub use crate::follow::Halt;
use crate::r65c02::Press;
use crate::run80::Memories;

/// The machines of this driver, by their MAME set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Model {
    /// Savant, 1981.
    Savant,
    /// Savant II, 1982: a bigger opening book.
    Savant2,
}

/// The Z80's clock, 6 MHz, the machine's time unit; the 3870's is a third of it.
pub const CLOCK: u32 = 6_000_000;
const F8_RATIO: u32 = 3;

impl Model {
    pub const ALL: [Model; 2] = [Model::Savant, Model::Savant2];

    /// The MAME set, the name on the card (`savant.zip`, `savant2.zip`).
    pub fn set(self) -> &'static str {
        match self {
            Model::Savant => "savant",
            Model::Savant2 => "savant2",
        }
    }

    /// The machine's name for the screens.
    pub fn name(self) -> &'static str {
        match self {
            Model::Savant => "Savant 1981",
            Model::Savant2 => "Savant II 1982",
        }
    }

    /// The model of a MAME set.
    pub fn of_set(set: &str) -> Option<Model> {
        Model::ALL.into_iter().find(|m| m.set() == set)
    }

    /// The Z80's 48 KB of ROM space and the 3870's 2 KB, from the set's ROM
    /// (`rom::load_set`: the Z80's ROMs, then the 3870's).
    pub fn image(self, set: &[u8]) -> (Arc<[u8; 0xc000]>, Arc<[u8; 0x800]>) {
        let z80 = set.len().saturating_sub(0x800);
        let (main, mcu) = set.split_at(z80);
        let low = &main[..main.len().min(0x6000)];
        let high = main.get(0x6000..).unwrap_or(&[]);
        let mut rom = crate::r65c02::image::<0xc000>(&[(0, low), (0x8000, high)]);
        // Where no ROM is, the region reads 0.
        if let Some(rom) = Arc::get_mut(&mut rom) {
            rom[low.len()..0x8000].fill(0);
            rom[0x8000 + high.len()..].fill(0);
        }
        (rom, crate::r65c02::image(&[(0, mcu)]))
    }
}

/// The keys.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Review,
    PrintBoard,
    /// Sound on/off, Knight.
    Knight,
    SolveMate,
    ShowMoves,
    FormSize,
    /// Best Move, Bishop.
    Bishop,
    ClearBoard,
    TraceForward,
    PrintList,
    /// Set Rate, Rook.
    Rook,
    ClassicGame,
    Return,
    AutoPlay,
    /// Mate Alert, Queen.
    Queen,
    ChangeColor,
    TraceBack,
    PrintMoves,
    /// Set Level, Pawn.
    Level,
    NewGame,
    Go,
    Hint,
    Promote,
    SetUp,
}

impl Key {
    /// The key's line (0 to 2) and bit.
    fn line_bit(self) -> (usize, u8) {
        match self {
            Key::Review => (0, 0x01),
            Key::PrintBoard => (0, 0x02),
            Key::Knight => (0, 0x04),
            Key::SolveMate => (0, 0x08),
            Key::ShowMoves => (0, 0x10),
            Key::FormSize => (0, 0x20),
            Key::Bishop => (0, 0x40),
            Key::ClearBoard => (0, 0x80),
            Key::TraceForward => (1, 0x01),
            Key::PrintList => (1, 0x02),
            Key::Rook => (1, 0x04),
            Key::ClassicGame => (1, 0x08),
            Key::Return => (1, 0x10),
            Key::AutoPlay => (1, 0x20),
            Key::Queen => (1, 0x40),
            Key::ChangeColor => (1, 0x80),
            Key::TraceBack => (2, 0x01),
            Key::PrintMoves => (2, 0x02),
            Key::Level => (2, 0x04),
            Key::NewGame => (2, 0x08),
            Key::Go => (2, 0x10),
            Key::Hint => (2, 0x20),
            Key::Promote => (2, 0x40),
            Key::SetUp => (2, 0x80),
        }
    }
}

/// What the two CPUs tell each other where they meet.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Link {
    /// The Z80 stalled on port `$C0`: the byte it put on the bus, and whether it reads.
    pub request: Option<(u8, bool)>,
    /// The 3870 has the request (its external interrupt raised).
    pub delivered: bool,
    /// The 3870 let the Z80's WAIT go: when (in the machine's time) and the bus then.
    pub released: Option<(u64, u8)>,
    /// The 3870 let the Z80's BUSREQ go: when.
    pub unheld: Option<u64>,
    /// The 3870's P1.2, as the Z80 reads it on port `$C4`.
    pub status: bool,
}

// ---- The Z80's side ----

/// The Z80's board beyond its ROM and RAM: its battery-backed RAM (4 bits wide) and its two
/// ports.
#[derive(Clone)]
struct MainIo {
    nvram: [u8; 0x100],
    /// The access on port `$C0` is the retried one (MAME's `m_z80_wait`).
    retry: bool,
    /// The stall this instruction made: the byte on the bus, a read.
    stall: Option<(u8, bool)>,
    status: bool,
}

impl MainIo {
    /// What serves each page: the ROM at `$0000`, the RAM at `$C000`.
    fn map() -> Map {
        Map::new()
            .window(0x0000..0xc000, 0)
            .ram(0xc000..0xd000, 0, u32::MAX)
    }

    /// An access to port `$C0`: the first stalls the Z80 (the retried one does not), which
    /// ends its run.
    fn access(&mut self, pins: &mut Pins80, port: u16, read: bool) {
        if !self.retry {
            self.stall = Some(((port >> 8) as u8, read));
            pins.stall = true;
        }
        self.retry = !self.retry;
    }
}

impl Io80 for MainIo {
    fn read(&mut self, _memory: &mut Memory<'_>, _pins: &mut Pins80, address: u16) -> u8 {
        match address {
            0xd000..=0xd3ff => self.nvram[usize::from(address & 0xff)] & 0x0f,
            _ => 0xff,
        }
    }

    fn write(&mut self, _memory: &mut Memory<'_>, _pins: &mut Pins80, address: u16, value: u8) {
        if let 0xd000..=0xd3ff = address {
            self.nvram[usize::from(address & 0xff)] = value & 0x0f;
        }
    }

    fn input(&mut self, pins: &mut Pins80, port: u16) -> u8 {
        match port & 0xc7 {
            0xc0 => {
                self.access(pins, port, true);
                0xff
            }
            0xc4 => u8::from(self.status),
            _ => 0xff,
        }
    }

    fn output(&mut self, pins: &mut Pins80, port: u16, _value: u8) {
        if port & 0xc7 == 0xc0 {
            self.access(pins, port, false);
        }
    }

    /// Nothing to look at: the machine runs on its own loop, its LCD on the 3870's side.
    fn sample(&mut self) {}
}

// ---- The 3870's side ----

/// The HLCD0538 and HLCD0539: a shift register each, latched to the LCD at the strobe.
#[derive(Clone, Copy, Debug, Default)]
struct Lcd {
    shift: [u64; 2],
    strobe: bool,
    /// The segments of each row (51 bits) seen lit since the last look.
    lit: [u64; 8],
}

impl Lcd {
    /// Port 4's two data bits (inverted), the drivers' clock pulsed.
    fn shift_in(&mut self, data: u8) {
        self.shift[0] = (self.shift[0] << 1 | u64::from(!data & 1)) & 0x3_ffff_ffff;
        self.shift[1] = (self.shift[1] << 1 | u64::from(!data >> 4 & 1)) & 0x3_ffff_ffff;
    }

    /// The drivers' LCD pin (port 1 bit 4, inverted): its rising edge latches both.
    fn pin(&mut self, high: bool) {
        if high && !self.strobe {
            // The 0539's C6 to C32, then the 0538's C9 to C32; the 0538's C1 to C8 the rows.
            let segments =
                (self.shift[1] >> 5 & 0x7ff_ffff) << 24 | (self.shift[0] >> 8 & 0xff_ffff);
            let mut rows = (self.shift[0] & 0xff) as u8;
            while rows != 0 {
                let row = rows.trailing_zeros() as usize & 7;
                rows &= rows - 1;
                self.lit[row] |= segments;
            }
            self.shift = [0; 2];
        }
        self.strobe = high;
    }

    /// The segments lit since the last look; the look started again.
    fn take(&mut self) -> [u64; 8] {
        std::mem::take(&mut self.lit)
    }
}

/// The 3870's board: its ROM, its timer, the bus to the Z80, the LCD, the keys and the
/// touchscreen.
#[derive(Clone)]
struct McuIo {
    rom: Arc<[u8; 0x800]>,
    timer: f8::Timer,
    /// The data bus (as the Z80 sees it), the control port.
    bus: u8,
    control: u8,
    /// The touchscreen's ranks selected (bit n for rank n + 1).
    mux: u8,
    lcd: Lcd,
    keys: [u8; 3],
    pressed: Press,
    /// The machine's time at the slice's start, and in the slice at the instruction running.
    base: u64,
    done: u32,
    /// The Z80's WAIT and BUSREQ, and when the 3870 let them go.
    wait: bool,
    busreq: bool,
    released: Option<(u64, u8)>,
    unheld: Option<u64>,
    /// The 3870 just let the Z80's WAIT or BUSREQ go: the slice ends.
    let_go: bool,
}

impl McuIo {
    /// Port 5: the touchscreen's selected ranks and the keys' selected lines.
    fn input(&self) -> u8 {
        let mut data = 0;
        for rank in 0..8u32 {
            if self.mux & (1 << rank) != 0 {
                data |= self.pressed.rank(rank);
            }
        }
        for line in 0..3 {
            if self.control >> 5 & (1 << line) != 0 {
                data |= self.keys[line];
            }
        }
        // MAME's bitswap<8>(data, 3,2,1,0,4,5,6,7).
        (data & 0x0f) << 4 | (data >> 4).reverse_bits() >> 4
    }

    fn control_w(&mut self, data: u8) {
        let rising = data & !self.control;
        if rising & 1 != 0 {
            self.timer.set_external_interrupt(false);
            if self.wait {
                self.wait = false;
                self.released = Some((self.base + u64::from(self.done), self.bus));
                self.let_go = true;
            }
        }
        if rising & 2 != 0 && self.busreq {
            self.busreq = false;
            self.unheld = Some(self.base + u64::from(self.done));
            self.let_go = true;
        }
        self.lcd.pin(data & 0x10 == 0);
        self.control = data;
    }
}

impl f8::Bus for McuIo {
    #[inline]
    fn read(&mut self, address: u16) -> u8 {
        self.rom[usize::from(address & 0x7ff)]
    }

    #[inline]
    fn write(&mut self, _address: u16, _value: u8) {}

    fn port_read(&mut self, port: u8) -> u8 {
        match port {
            0 => !self.bus,
            1 => self.control,
            5 => self.input(),
            6 | 7 => self.timer.read(port - 4),
            _ => 0,
        }
    }

    fn port_write(&mut self, port: u8, value: u8) {
        match port {
            0 => self.bus = !value,
            1 => self.control_w(value),
            4 => {
                self.lcd.shift_in(value);
                // The touchscreen's ranks: MAME's bitswap<8>(data, 7,3,6,2,5,1,4,0).
                let d = value;
                self.mux = (d & 1)
                    | (d >> 3 & 2)
                    | (d << 1 & 4)
                    | (d >> 2 & 8)
                    | (d << 2 & 0x10)
                    | (d >> 1 & 0x20)
                    | (d << 3 & 0x40)
                    | (d & 0x80);
            }
            6 | 7 => self.timer.write(port - 4, value),
            _ => {}
        }
    }

    #[inline]
    fn interrupt(&mut self) -> Option<u16> {
        self.timer.acknowledge()
    }
}

/// The longest the Z80 runs ahead of the 3870, in the machine's time (1 ms).
const SLICE: u64 = CLOCK as u64 / 1000;
/// The machine's time between two looks at the stop flag.
const STOP_EVERY: u64 = 1 << 17;

/// A Savant, its time counted in the Z80's cycles.
#[derive(Clone)]
pub struct Machine {
    model: Model,
    z80: z80::Cpu,
    /// The Z80's ROM and RAM.
    memories: Memories,
    main: Box<MainIo>,
    /// The Z80's time.
    z80_now: u64,
    mcu: f8::Cpu,
    mcu_io: Box<McuIo>,
    /// The 3870's time.
    mcu_now: u64,
    link: Link,
}

impl std::fmt::Debug for Machine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Machine")
            .field("model", &self.model)
            .field("seconds", &self.seconds())
            .field("link", &self.link)
            .finish_non_exhaustive()
    }
}

impl Machine {
    /// The machine switched on for the first time (its battery-backed memory all ones), from
    /// its set's ROM (`rom::load_set`).
    pub fn new(model: Model, set: &[u8]) -> Machine {
        let (rom, mcu_rom) = model.image(set);
        Machine {
            model,
            z80: z80::Cpu::new(),
            memories: Memories::new(MainIo::map(), rom, vec![0; 0x1000]),
            main: Box::new(MainIo {
                nvram: [0xff; 0x100],
                retry: false,
                stall: None,
                status: false,
            }),
            z80_now: 0,
            mcu: f8::Cpu::new(),
            mcu_io: Box::new(McuIo {
                rom: mcu_rom,
                timer: f8::Timer::new(f8::Chip::F38T56 { vector: 0x0020 }),
                bus: 0,
                control: 0,
                mux: 0,
                lcd: Lcd::default(),
                keys: [0; 3],
                pressed: Press::default(),
                base: 0,
                done: 0,
                wait: false,
                busreq: false,
                released: None,
                unheld: None,
                let_go: false,
            }),
            mcu_now: 0,
            link: Link::default(),
        }
    }

    /// The machine's time since it was switched on.
    pub fn seconds(&self) -> f64 {
        self.mcu_now as f64 / f64::from(CLOCK)
    }

    /// Runs the Z80 until `end` or until it stalls on port `$C0`.
    fn run_z80(&mut self, end: u64) {
        let budget = end.saturating_sub(self.z80_now).min(u64::from(u32::MAX)) as u32;
        let mut done = 0u32;
        let mut bus = self.memories.bus(&mut *self.main);
        while done < budget {
            done += self.z80.step(&mut bus);
            if bus.pins.stall {
                bus.pins.stall = false;
                break;
            }
        }
        self.z80_now += u64::from(done);
        if let Some(request) = self.main.stall.take() {
            self.link.request = Some(request);
        }
    }

    /// Runs the 3870 until `end`, or until it lets the Z80 go.
    fn run_mcu(&mut self, end: u64) {
        let io = &mut *self.mcu_io;
        io.let_go = false;
        while self.mcu_now < end && !io.let_go {
            // A slice up to the end, or the touched square let go.
            let mut limit = end;
            if io.pressed.square.is_some() {
                if self.mcu_now >= io.pressed.until {
                    io.pressed.square = None;
                } else {
                    limit = limit.min(io.pressed.until);
                }
            }
            let budget = (limit - self.mcu_now).min(1 << 24) as u32;
            io.base = self.mcu_now;
            io.done = 0;
            while io.done < budget {
                let cycles = self.mcu.step(io);
                io.timer.clock(cycles);
                io.done += cycles * F8_RATIO;
                if io.let_go {
                    break;
                }
            }
            self.mcu_now += u64::from(io.done);
        }
        if let Some(released) = io.released.take() {
            self.link.released = Some(released);
        }
        if let Some(unheld) = io.unheld.take() {
            self.link.unheld = Some(unheld);
        }
        self.link.status = io.control & 4 == 0;
    }

    /// Runs the machine until its time reaches `end`.
    fn run_until(&mut self, end: u64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let mut next_stop = self.mcu_now + STOP_EVERY;
        while self.mcu_now < end {
            if self.link.request.is_none() {
                self.run_z80(end.min(self.mcu_now + SLICE));
            }
            match self.link.request {
                None => self.run_mcu(self.z80_now),
                Some((byte, _)) if !self.link.delivered => {
                    // The 3870 brought to the stall, then given the request.
                    self.run_mcu(self.z80_now);
                    let io = &mut *self.mcu_io;
                    io.bus = byte;
                    io.wait = true;
                    io.busreq = true;
                    io.timer.set_external_interrupt(true);
                    self.link.delivered = true;
                }
                Some(_) => self.run_mcu(end.min(self.mcu_now + SLICE)),
            }
            self.resume();
            if self.mcu_now >= next_stop {
                next_stop = self.mcu_now + STOP_EVERY;
                if stop() {
                    return Err(Halt::Stopped);
                }
            }
        }
        Ok(())
    }

    /// The Z80 resumes once the 3870 let both its WAIT and its BUSREQ go: the access made
    /// again (a read gets the bus as it was when WAIT went), at the later of the two moments.
    fn resume(&mut self) {
        self.main.status = self.link.status;
        let (Some((read, data)), Some(unheld)) = (self.link.released, self.link.unheld) else {
            return;
        };
        if let Some((_, true)) = self.link.request {
            self.z80
                .set_af(u16::from(data) << 8 | (self.z80.af() & 0xff));
        }
        self.main.retry = false;
        self.z80_now = self.z80_now.max(read).max(unheld);
        self.link = Link {
            status: self.link.status,
            ..Link::default()
        };
    }

    /// Runs the machine for `seconds` of its time; `stop` is looked at now and then.
    pub fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let end = self.mcu_now + (seconds.max(0.0) * f64::from(CLOCK)) as u64;
        self.run_until(end, stop)
    }

    /// Presses a key for two thirds of `seconds`, then lets it go for the rest.
    pub fn press(&mut self, key: Key, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let (line, bit) = key.line_bit();
        self.mcu_io.keys[line % 3] |= bit;
        self.run(seconds * 2.0 / 3.0, stop)?;
        self.mcu_io.keys[line % 3] &= !bit;
        self.run(seconds / 3.0, stop)
    }

    /// Touches `square` on the screen for a moment (MAME's sensor delay: 200 ms), then waits
    /// for the rest of `seconds`.
    pub fn touch(
        &mut self,
        square: Square,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        self.mcu_io.pressed = Press {
            square: Some(square),
            until: self.mcu_now + u64::from(CLOCK) / 5,
        };
        self.run(seconds, stop)
    }

    /// The LCD's segments lit since the last look, a row each (51 bits): MAME's `x.y` for row
    /// x, segment y.
    pub fn lcd(&mut self) -> [u64; 8] {
        self.mcu_io.lcd.take()
    }
}

// ---- The machine as an engine ----

use femtochess_engines::{Engine, Limits, SearchResult};

use crate::follow::{Clocked, Follower, Hands, Shown};

/// How long a finger stays on a key or a square, and the pause after a move (Ronco's
/// interface).
const FINGER: f64 = 1.0;
const AFTER_MOVE: f64 = 2.0;
/// How often the LCD is looked at while the machine thinks.
const LOOK: f64 = 0.5;
/// A board shown for this many looks is the machine's move made.
const STEADY: u32 = 3;
/// The LCD's pictures of the levels 0 to 9 (Ronco's interface): the segments 29, 38 and 47 of
/// the eight rows.
const LEVELS: [u32; 10] = [
    0x18_2418, 0x38_1010, 0x3c_1818, 0x3c_383c, 0x20_7c20, 0x1c_1c3c, 0x18_1c18, 0x04_103c,
    0x18_1818, 0x18_3818,
];

/// A level of the table: 0 to 9.
fn level_number(level: &str) -> Option<u8> {
    let n: u8 = level.trim().parse().ok()?;
    (n <= 9).then_some(n)
}

impl Machine {
    /// The level the LCD shows after Set Level.
    fn level_shown(&mut self, stop: &dyn Fn() -> bool) -> Result<Option<u8>, Halt> {
        self.lcd();
        self.run(0.25, stop)?;
        let lcd = self.lcd();
        let mut picture = 0u32;
        for (x, row) in lcd.iter().enumerate() {
            for (n, segment) in [29, 38, 47].into_iter().enumerate() {
                picture |= ((row >> segment & 1) as u32) << (8 * n + x);
            }
        }
        Ok(LEVELS.iter().position(|&p| p == picture).map(|n| n as u8))
    }

    /// Sets the level as Ronco's interface does: Set Level until the LCD shows it, then Return.
    /// Whether it was shown.
    pub fn set_level(&mut self, level: &str, stop: &dyn Fn() -> bool) -> Result<bool, Halt> {
        let Some(n) = level_number(level) else {
            return Ok(false);
        };
        let mut shown = false;
        for _ in 0..12 {
            self.press(Key::Level, FINGER, stop)?;
            if self.level_shown(stop)? == Some(n) {
                shown = true;
                break;
            }
        }
        self.press(Key::Return, FINGER, stop)?;
        Ok(shown)
    }
}

/// The colour on each square the LCD draws, as Ronco's interface reads it: two segments, the
/// first alone for a white piece, both for a black one.
fn colours(lcd: &[u64; 8]) -> [Option<Color>; 64] {
    let mut board = [None; 64];
    for (i, colour) in board.iter_mut().enumerate() {
        let (file, rank) = (i & 7, (i >> 3) as u32);
        let first = lcd[file] >> (50 - 3 * rank) & 1;
        let second = lcd[file] >> (23 - 3 * rank) & 1;
        *colour = match (first, second) {
            (1, 1) => Some(Color::Black),
            (1, 0) => Some(Color::White),
            _ => None,
        };
    }
    board
}

/// The piece the LCD draws on a square (its first two segments' column, as Ronco's interface
/// reads a promotion), on the LCD's own board.
fn piece_drawn(lcd: &[u64; 8], square: Square) -> Option<Role> {
    let (file, rank) = (usize::from(square.file()), 3 * u32::from(square.rank()));
    let bit = |segment: u32| lcd[file] >> (segment - rank) & 1;
    match (bit(22), bit(49), bit(21), bit(48)) {
        (0, 1, 1, 0) => Some(Role::Queen),
        (0, 1, 0, 0) => Some(Role::Rook),
        (0, 0, 1, 1) => Some(Role::Bishop),
        (1, 0, 0, 0) => Some(Role::Knight),
        _ => None,
    }
}

/// The colour on each square of a position.
fn colours_of(position: &Chess) -> [Option<Color>; 64] {
    let board = position.board();
    std::array::from_fn(|i| board.color_at(Square::new(i as u32)))
}

/// A Savant in a game: its board turned round or not.
#[derive(Clone, Debug)]
pub struct Player {
    machine: Machine,
    /// The machine plays White: the LCD shows the board from Black's side.
    turned: bool,
}

impl Player {
    /// A square of the real board on the LCD's board (the same square turned round or not).
    fn seen(&self, square: Square) -> Square {
        if self.turned {
            square.flip_vertical().flip_horizontal()
        } else {
            square
        }
    }

    /// The colours on the real board's squares, as the LCD shows them since the last look.
    fn board(&mut self) -> [Option<Color>; 64] {
        let lcd = colours(&self.machine.lcd());
        std::array::from_fn(|i| lcd[usize::from(self.seen(Square::new(i as u32)))])
    }

    /// The piece the LCD draws on `square` of the real board.
    fn piece(&mut self, square: Square) -> Option<Role> {
        self.machine.lcd();
        self.machine.run(LOOK, &|| false).ok()?;
        let seen = self.seen(square);
        piece_drawn(&self.machine.lcd(), seen)
    }

    fn touch(&mut self, square: Square, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let seen = self.seen(square);
        self.machine.touch(seen, FINGER, stop)
    }

    /// The key of a promotion's piece.
    fn piece_key(role: Role) -> Key {
        match role {
            Role::Rook => Key::Rook,
            Role::Bishop => Key::Bishop,
            Role::Knight => Key::Knight,
            _ => Key::Queen,
        }
    }
}

impl Clocked for Player {
    fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.machine.run(seconds, stop)
    }

    fn seconds(&self) -> f64 {
        self.machine.seconds()
    }
}

impl Hands for Player {
    /// The piece's square touched, then the square it goes to (a castling as the king's move:
    /// the machine moves the rook, and takes a pawn en passant, itself); a promotion's piece,
    /// if the LCD does not draw it, chosen with Promote and its key (Ronco's interface).
    fn play(&mut self, position: &Chess, m: Move, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let Some(from) = m.from() else {
            return Ok(());
        };
        let to = crate::follow::target(position, m);
        self.touch(from, stop)?;
        self.touch(to, stop)?;
        self.machine.run(AFTER_MOVE, stop)?;
        if let Some(role) = m.promotion()
            && self.piece(to) != Some(role)
        {
            self.machine.press(Key::Promote, FINGER, stop)?;
            self.machine.press(Player::piece_key(role), FINGER, stop)?;
        }
        Ok(())
    }

    /// Go alone.
    fn hurry(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.machine.press(Key::Go, FINGER, stop)
    }

    /// Change Color and Go: the machine plays White, the LCD's board turned round (Ronco's
    /// interface).
    fn go(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.machine.press(Key::ChangeColor, FINGER, stop)?;
        self.machine.press(Key::Go, FINGER, stop)?;
        self.turned = !self.turned;
        Ok(())
    }

    /// Lets the machine think until the LCD shows, for a few looks, the board after one of the
    /// legal moves; the piece of a promotion read on its square.
    fn answer_within(
        &mut self,
        position: &Chess,
        longest: f64,
        stop: &dyn Fn() -> bool,
    ) -> Option<Shown> {
        let moves: Vec<(Move, [Option<Color>; 64])> = position
            .legal_moves()
            .into_iter()
            .filter(|m| m.promotion().is_none_or(|role| role == Role::Queen))
            .map(|m| {
                let mut after = position.clone();
                after.play_unchecked(m);
                (m, colours_of(&after))
            })
            .collect();
        let start = self.machine.seconds();
        let mut steady = 0;
        let mut last = None;
        let mut since = start;
        self.machine.lcd();
        while self.machine.seconds() - start < longest {
            self.machine.run(LOOK, stop).ok()?;
            let board = self.board();
            let shown = moves.iter().find(|(_, b)| *b == board).map(|&(m, _)| m);
            if shown.is_some() && shown == last {
                steady += 1;
            } else {
                steady = 0;
                since = self.machine.seconds();
            }
            last = shown;
            if steady >= STEADY {
                let m = shown?;
                if !m.is_promotion() {
                    return Some(Shown { m, at: since });
                }
                let piece = self.piece(m.to()).unwrap_or(Role::Queen);
                return crate::follow::move_from_to(position, m.from()?, m.to(), Some(piece))
                    .map(|m| Shown { m, at: since });
            }
        }
        None
    }
}

/// The machine switched on, its game new and set to `level` (Ronco's interface: a second,
/// New Game, a second, the level unless it is the one it starts at, 1).
fn switched_on(fresh: &Machine, level: &str, stop: &dyn Fn() -> bool) -> Result<Player, Halt> {
    let mut m = fresh.clone();
    m.run(1.0, stop)?;
    m.press(Key::NewGame, FINGER, stop)?;
    m.run(1.0, stop)?;
    if level_number(level) != Some(1) {
        m.set_level(level, stop)?;
    }
    Ok(Player {
        machine: m,
        turned: false,
    })
}

/// A Savant playing the side to move, kept in step with the game.
#[derive(Clone, Debug)]
pub struct Savant {
    model: Model,
    fresh: Machine,
    level: String,
    follower: Follower<Player>,
}

impl Savant {
    /// The machine from its set's ROM (`rom::load_set`), at `level`: `0` (the quickest) to `9`.
    pub fn new(model: Model, set: &[u8], level: &str) -> Savant {
        let n = level_number(level).unwrap_or(0);
        Savant {
            model,
            fresh: Machine::new(model, set),
            level: n.to_string(),
            follower: Follower::default(),
        }
    }

    /// The machine's move in `position` after the game `history`, or `None` if it cannot follow
    /// the game or was stopped.
    pub fn find(
        &mut self,
        position: &Chess,
        history: &[Chess],
        stop: &dyn Fn() -> bool,
    ) -> Option<Move> {
        self.find_within(position, history, crate::follow::LONGEST, stop)
    }

    /// [`Self::find`], the machine given up if it shows no move within `longest` seconds of its
    /// time.
    pub fn find_within(
        &mut self,
        position: &Chess,
        history: &[Chess],
        longest: f64,
        stop: &dyn Fn() -> bool,
    ) -> Option<Move> {
        let (fresh, level) = (&self.fresh, self.level.as_str());
        self.follower.find(
            || switched_on(fresh, level, stop),
            position,
            history,
            longest,
            stop,
        )
    }
}

impl Engine for Savant {
    fn name(&self) -> &str {
        self.model.name()
    }

    /// `Level`: `0` to `9`.
    fn set_option(&mut self, name: &str, value: &str) {
        if self.follower.set_option(name, value) {
            return;
        }
        if !name.eq_ignore_ascii_case("level") {
            return;
        }
        if let Some(n) = level_number(value) {
            let level = n.to_string();
            if level != self.level {
                self.level = level;
                self.follower.clear();
            }
        }
    }

    fn new_game(&mut self) {
        self.follower.clear();
    }

    fn idle(&mut self) -> Option<Duration> {
        self.follower.idle()
    }

    fn hurried_by(&mut self, hurry: &femtochess_engines::StopFlag) -> bool {
        self.follower.hurried_by(hurry)
    }

    fn go(&mut self, position: &Chess, history: &[Chess], limits: &Limits) -> Option<SearchResult> {
        let stop = || limits.stop.is_stopped();
        let longest = crate::follow::longest(limits, position);
        let best = self.find_within(position, history, longest, &stop)?;
        Some(SearchResult {
            best,
            ponder: None,
            score: None,
        })
    }
}
