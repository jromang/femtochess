//! The Z8 and MCS-48 chess computers on a sensory board: Ron Nelson's programs for Fidelity (The
//! Classic, 1985 and 1986, the Gambit Voice, 1987, both versions of the Mini Sensory Chess
//! Challenger (1981 and 1982), and the Eldorado, 1990, made by CXG) and Heuristic Software's for the Novag
//! Micro II (1982). The hardware follows MAME's drivers (`src/mame/fidelity/sc6.cpp`,
//! `src/mame/fidelity/eldorado.cpp`, `src/mame/novag/micro2.cpp`, BSD-3-Clause, copyright hap,
//! thanks to yoyo_chessboard, Berger and Sean Riddle):
//!
//! - the 1981 Mini Sensory uses a Z8601 at 8 MHz with a 2 KiB internal ROM.
//!   Its cartridges select the low 4 KiB bank, opposite to the 8049.
//!   P2 and P37 select files or keys. P35 and P36 drive the two LED rows.
//!   See also MAME fidelity/msc.cpp (BSD-3-Clause, hap, thanks to Sean Riddle).
//! - an Intel 8049 or 8050 (2 or 4 KB of ROM inside) at 6 MHz, or at 11 MHz on the Mini Sensory.
//!   The SC6 has an 8040 at 11 MHz with 4 KB of external ROM and two seven-segment digits;
//!   no interrupt: the program keeps its time with the CPU's own timer;
//! - a button board and eight keys. A press lasts 300 ms on the Z8 and a third of a second
//!   on the Micro II. The Intel Fidelity machines release a square once the program sees it.
//! - Fidelity's Classic, Gambit and Mini Sensory II: P24–P27 drive a 7442 whose outputs 0 to 7
//!   select a file of the board (read on P10–P15, T0 and T1, low for a pressed square, a bit per
//!   rank) and a column of LEDs, 8 the keys; P16 and P17, low, light the rank LEDs and the file
//!   LEDs;
//! - the Eldorado: the data bus selects files and LED columns (a low bit each), P1 reads them; a
//!   low P27 adds the keys, and T0 reads P27 back; P25 and P26 light the LED rows;
//! - the Micro II: the data bus selects ranks and LED columns, P1 reads them a bit per file; a
//!   low P21 adds the keys; P24 to P26 light three LED rows (ranks, files, and four status LEDs);
//! - the Gambit Voice's speech chip, not emulated: its busy line reads busy for a moment after
//!   each word is started.
//!
//! The ROMs are the user's own (`engines/retro/classic.zip`… on the card), never in this
//! repository.

use std::sync::Arc;
use std::time::Duration;

use shakmaty::{File, Rank, Role, Square};

use crate::cpu::mcs48::{self, Cpu, Part, Port};
use crate::cpu::z8;
pub use crate::follow::Halt;
use crate::r65c02::{Lamps, Leds, Press};

/// The machines of this family, by their MAME set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Model {
    /// The Classic (model 6079), 1986: the program of The Gambit too.
    Classic,
    /// The Classic (model CC8), 1985.
    ClassicCc8,
    GambitVoice,
    /// Sensory Chess Challenger 6 with its SC6 module.
    Sc6,
    /// Mini Sensory II with Challenger Advanced Chess.
    Advanced,
    /// The Mini Sensory Chess Challenger's MCS-48 version (the Mini Sensory II), 1982, without a
    /// program module.
    MiniSensory,
    MiniZ8,
    AdvancedZ8,
    OpeningsZ8,
    Eldorado,
    Micro2,
}

/// How the machine's ports are wired.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Wiring {
    Z8,
    Sc6,
    Eldorado,
    Micro2,
}

impl Model {
    pub const ALL: [Model; 11] = [
        Model::Sc6,
        Model::Advanced,
        Model::Classic,
        Model::ClassicCc8,
        Model::GambitVoice,
        Model::MiniSensory,
        Model::MiniZ8,
        Model::AdvancedZ8,
        Model::OpeningsZ8,
        Model::Eldorado,
        Model::Micro2,
    ];

    /// The MAME set, the name on the card (`classic.zip`…).
    pub fn set(self) -> &'static str {
        match self {
            Model::Classic => "classic",
            Model::ClassicCc8 => "classica",
            Model::GambitVoice => "gambitv",
            Model::Sc6 => "fscc6",
            Model::Advanced => "cac",
            Model::MiniZ8 => "miniscco",
            Model::AdvancedZ8 => "cac_z8",
            Model::OpeningsZ8 => "cbo_z8",
            Model::MiniSensory => "miniscc",
            Model::Eldorado => "feldo",
            Model::Micro2 => "nmicro2",
        }
    }

    /// The machine's name for the screens.
    pub fn name(self) -> &'static str {
        match self {
            Model::Classic => "Classic 1986",
            Model::ClassicCc8 => "Classic CC8 1985",
            Model::GambitVoice => "Gambit Voice 1987",
            Model::Sc6 => "Sensory Chess Challenger 6 1982",
            Model::Advanced => "Challenger Advanced Chess 1982",
            Model::MiniZ8 => "Mini Sensory Z8 1981",
            Model::AdvancedZ8 => "Challenger Advanced Chess Z8 1982",
            Model::OpeningsZ8 => "Challenger Book Openings Z8 1982",
            Model::MiniSensory => "Mini Sensory II 1982",
            Model::Eldorado => "Eldorado 1990",
            Model::Micro2 => "Micro II 1982",
        }
    }

    /// The model of a MAME set.
    pub fn of_set(set: &str) -> Option<Model> {
        Model::ALL.into_iter().find(|m| m.set() == set)
    }

    /// The first 4 KiB of program memory. The Z8 internal ROM occupies the low 2 KiB.
    /// Its cartridge is mapped separately by the bus.
    pub fn image(self, set: &[u8]) -> Arc<[u8; 0x1000]> {
        // A12 is high for the MCS-48 half of the dual-CPU MSC cartridge.
        let program = match self {
            Model::Advanced => set.get(0x1000..).unwrap_or_default(),
            Model::AdvancedZ8 | Model::OpeningsZ8 => set.get(..0x800).unwrap_or_default(),
            _ => set,
        };
        crate::r65c02::image(&[(0, program)])
    }

    /// The CPU clock, in Hz.
    pub fn clock(self) -> u64 {
        match self {
            Model::MiniZ8 | Model::AdvancedZ8 | Model::OpeningsZ8 => 8_000_000,
            Model::MiniSensory | Model::Advanced | Model::Sc6 => 11_000_000,
            _ => 6_000_000,
        }
    }

    fn processor(self, io: &mut Io) -> Processor {
        let part = match self {
            Model::MiniZ8 | Model::AdvancedZ8 | Model::OpeningsZ8 => {
                return Processor::Zilog(z8::Cpu::new());
            }
            Model::Sc6 => Part::I8040,
            Model::Classic | Model::ClassicCc8 | Model::GambitVoice => Part::I8050,
            Model::MiniSensory | Model::Advanced | Model::Eldorado | Model::Micro2 => Part::I8049,
        };
        let mut cpu = Cpu::new(part);
        cpu.reset(io);
        Processor::Intel(cpu)
    }

    fn wiring(self) -> Wiring {
        match self {
            Model::MiniZ8 | Model::AdvancedZ8 | Model::OpeningsZ8 => Wiring::Z8,
            Model::Eldorado => Wiring::Eldorado,
            Model::Micro2 => Wiring::Micro2,
            _ => Wiring::Sc6,
        }
    }

    /// How long a pressed square reads pressed, in cycles. The Z8 uses a fixed 300 ms.
    /// The Micro II uses MAME's two million
    /// clocks (a press must last from 307 to 436 ms at 6 MHz to count once). Intel Fidelity models wait until the
    /// program has read it pressed ([`Io::seen`]), three seconds at most: their program scans the
    /// board every 144 ms, but not for most of a second after it takes a press, and MAME's
    /// 150 ms press can come and go unseen then.
    fn pressed(self) -> u64 {
        match self {
            Model::MiniZ8 | Model::AdvancedZ8 | Model::OpeningsZ8 => self.clock() * 3 / 10,
            Model::Micro2 => 2_000_000,
            _ => self.clock() * 3,
        }
    }

    /// The highest level the machine has (its analysis level among them).
    pub fn levels(self) -> u8 {
        match self {
            Model::MiniSensory | Model::MiniZ8 | Model::OpeningsZ8 => 4,
            Model::Sc6 | Model::Advanced | Model::AdvancedZ8 => 6,
            _ => 8,
        }
    }
}

/// The keys, by what they do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Pawn,
    Knight,
    Bishop,
    Rook,
    Queen,
    King,
    /// Fidelity: LV, Level (the rook's key). Novag: Level (the bishop's).
    Level,
    /// Fidelity: PV, Verify (the queen's key). Novag: Verify (the pawn's).
    Verify,
    /// Fidelity: CL, Clear.
    Clear,
    /// Fidelity: RE, New Game.
    NewGame,
    /// The machine plays the side to move: Fidelity's RV (Reverse; Move on the Gambit Voice, the
    /// pawn's key), Novag's Go.
    Play,
    /// Novag: B/W, the other side.
    Color,
}

impl Key {
    /// The key's bit in the keypad's row; 0 if the model has none.
    fn bit(self, model: Model) -> u8 {
        if model == Model::Micro2 {
            return match self {
                Key::Color => 0x01,
                Key::Pawn | Key::Verify => 0x02,
                Key::Rook => 0x04,
                Key::Knight => 0x08,
                Key::Bishop | Key::Level => 0x10,
                Key::Queen => 0x20,
                Key::King => 0x40,
                Key::Play => 0x80,
                Key::Clear | Key::NewGame => 0,
            };
        }
        match self {
            Key::Pawn | Key::Play => 0x01,
            Key::Knight => 0x02,
            Key::Bishop => 0x04,
            Key::Rook | Key::Level => 0x08,
            Key::Queen | Key::Verify => 0x10,
            Key::King => 0x20,
            Key::Clear => 0x40,
            Key::NewGame => 0x80,
            Key::Color => 0,
        }
    }
}

/// Everything the CPU sees: program memory and the ports.
#[derive(Clone)]
struct Io {
    rom: Arc<[u8; 0x1000]>,
    cart: Option<Arc<[u8; 0x1000]>>,
    wiring: Wiring,
    gambit: bool,
    /// The Classic's 7442 input (0 to 15); the Eldorado's and Micro II's lines selected (a bit
    /// each).
    mux: u8,
    /// The LED rows lit (a bit each).
    rows: u8,
    /// The Eldorado's and Micro II's keys selected.
    keypad: bool,
    /// The last value written to P2 (the Eldorado's T0 reads its bit 7) and to the data bus.
    p2: u8,
    bus: u8,
    keys: u8,
    pressed: Press,
    /// The pressed square is let go once the program has read it pressed (Fidelity's).
    let_go_when_seen: bool,
    lamps: Lamps,
    now: u64,
    /// The Gambit Voice's speech chip is busy until then.
    speaking_until: u64,
}

impl Io {
    /// The program read `bits` of the input (`input`'s value, low for a key or square down): a
    /// pressed square it saw is let go, as a hand lifts once the machine has answered.
    #[inline]
    fn seen(&mut self, value: u8, bits: u8) {
        if self.let_go_when_seen
            && self.pressed.square.is_some()
            && !value & bits & self.board_bits() != 0
        {
            self.pressed.square = None;
        }
    }

    /// The input's bits of the pressed square, if the selected line holds it.
    #[inline]
    fn board_bits(&self) -> u8 {
        let Some(s) = self.pressed.square else {
            return 0;
        };
        match self.wiring {
            Wiring::Sc6 if u32::from(self.mux) == u32::from(s.file()) => {
                1 << (u32::from(s.rank()) & 7)
            }
            Wiring::Eldorado if self.mux & (1 << (u32::from(s.file()) & 7)) != 0 => {
                1 << (u32::from(s.rank()) & 7)
            }
            Wiring::Micro2 if self.mux & (1 << (u32::from(s.rank()) & 7)) != 0 => {
                1 << (u32::from(s.file()) & 7)
            }
            _ => 0,
        }
    }

    /// The keys and squares selected, a high bit each, before the inverters.
    #[inline]
    fn input(&self) -> u8 {
        let mut data = 0;
        match self.wiring {
            Wiring::Sc6 => {
                if self.mux < 8 {
                    data = self.pressed.file(u32::from(self.mux));
                } else if self.mux == 8 {
                    data = self.keys;
                }
            }
            Wiring::Eldorado | Wiring::Z8 => {
                if let Some(s) = self.pressed.square
                    && self.mux & (1 << (u32::from(s.file()) & 7)) != 0
                {
                    data = 1 << (u32::from(s.rank()) & 7);
                }
                if self.keypad {
                    data |= self.keys;
                }
            }
            Wiring::Micro2 => {
                if let Some(s) = self.pressed.square
                    && self.mux & (1 << (u32::from(s.rank()) & 7)) != 0
                {
                    data = 1 << (u32::from(s.file()) & 7);
                }
                if self.keypad {
                    data |= self.keys;
                }
            }
        }
        !data
    }

    /// The LEDs as the program drives them: a lamp row per column line (the 7442's output or a
    /// bus bit), a lamp column per LED row.
    #[inline]
    fn drive_lamps(&mut self) {
        let select = match self.wiring {
            Wiring::Sc6 => (1u16 << (self.mux & 15)) & 0x1ff,
            _ => u16::from(self.mux),
        };
        self.lamps.drive(self.now, select, self.rows);
    }
}

impl z8::Bus for Io {
    fn program(&self, address: u16) -> u8 {
        if address < 0x800 {
            self.rom[usize::from(address)]
        } else {
            self.cart
                .as_ref()
                .map_or(0xff, |c| c[usize::from(address) & 0xfff])
        }
    }

    fn read_sensors(&self) -> u8 {
        // P04..7 and P30..3 see opposite halves of the reversed sensor lines.
        self.input().reverse_bits()
    }

    fn output(&mut self, port: u8, value: u8) {
        if port == 2 {
            self.mux = value;
        } else {
            self.keypad = value & 0x80 != 0;
            self.rows = (!value >> 5) & 3;
        }
        let columns = u16::from(self.mux) | (u16::from(self.keypad) << 8);
        self.lamps.drive(self.now, columns, self.rows);
    }
}

#[derive(Clone)]
enum Processor {
    Intel(Cpu),
    Zilog(z8::Cpu),
}

impl Processor {
    fn cycles(&self) -> u64 {
        match self {
            Self::Intel(cpu) => cpu.cycles(),
            Self::Zilog(cpu) => cpu.cycles(),
        }
    }
}

impl mcs48::Bus for Io {
    #[inline]
    fn program_read(&mut self, address: u16) -> u8 {
        self.rom[usize::from(address) & 0xfff]
    }

    #[inline]
    fn port_read(&mut self, port: Port) -> u8 {
        match port {
            Port::P1 => {
                let value = self.input();
                match self.wiring {
                    Wiring::Sc6 => {
                        self.seen(value, 0x3f);
                        value | 0xc0
                    }
                    _ => {
                        self.seen(value, 0xff);
                        value
                    }
                }
            }
            // The Gambit Voice: the speech chip busy (P20 high) while it speaks, English (P21
            // high).
            Port::P2 => {
                if self.gambit {
                    0xfe | u8::from(self.now < self.speaking_until)
                } else {
                    0xff
                }
            }
            Port::Bus => match self.wiring {
                Wiring::Eldorado => self.bus,
                _ if self.gambit => self.bus,
                _ => 0xff,
            },
        }
    }

    #[inline]
    fn port_write(&mut self, port: Port, value: u8) {
        match (self.wiring, port) {
            (Wiring::Sc6, Port::P1) => {
                self.rows = !value >> 6 & 3;
                self.drive_lamps();
            }
            (Wiring::Sc6, Port::P2) => {
                self.mux = value >> 4 & 0x0f;
                self.drive_lamps();
            }
            (Wiring::Eldorado, Port::P2) => {
                self.p2 = value;
                self.rows = !value >> 5 & 3;
                self.keypad = value & 0x80 == 0;
                self.drive_lamps();
            }
            (Wiring::Micro2, Port::P2) => {
                self.p2 = value;
                self.rows = !value >> 4 & 7;
                self.keypad = value & 0x02 == 0;
                self.drive_lamps();
            }
            (Wiring::Eldorado | Wiring::Micro2, Port::Bus) => {
                self.bus = value;
                self.mux = !value;
                self.drive_lamps();
            }
            (_, Port::Bus) => {
                // The speech chip's start pin (DB7) rising: it speaks for a while.
                if self.gambit && value & !self.bus & 0x80 != 0 {
                    self.speaking_until = self.now + SPEAKING;
                }
                self.bus = value;
            }
            _ => {}
        }
    }

    #[inline]
    fn test(&mut self, n: u8) -> bool {
        match self.wiring {
            Wiring::Sc6 => {
                let (value, bit) = (self.input(), 0x40 << (n & 1));
                self.seen(value, bit);
                value & bit != 0
            }
            Wiring::Eldorado => n == 0 && self.p2 & 0x80 != 0,
            Wiring::Micro2 | Wiring::Z8 => false,
        }
    }
}

/// How long the Gambit Voice's speech chip says a word, in cycles (at 6 MHz): a twentieth of a
/// second, so that the machine is not deaf to the board while it speaks.
const SPEAKING: u64 = 300_000;

/// How long the Micro II's keys are held: it takes a press of 307 to 436 ms as one (MAME).
const MICRO2_KEY: f64 = 0.35;

/// The longest run between two looks at the board, in cycles.
const SLICE: u64 = 4096;
/// Slices between two looks at the stop flag (at 6 MHz, about 20 a second).
const STOP_EVERY: u32 = 64;

/// A machine of this family, its time counted in its own clock cycles.
#[derive(Clone)]
pub struct Machine {
    model: Model,
    cpu: Processor,
    io: Io,
    /// When the LEDs were last looked at.
    looked: u64,
    /// The machine plays White from the far side of its board (the Classic after RV): its
    /// squares are the real ones turned around.
    turned: bool,
    /// The square the LEDs showed alone at the last glimpse.
    glimpsed: Option<Square>,
}

impl std::fmt::Debug for Machine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Machine")
            .field("model", &self.model)
            .field("seconds", &self.seconds())
            .finish_non_exhaustive()
    }
}

impl Machine {
    /// The machine switched on for the first time, from its set's ROM (`rom::load_set`).
    pub fn new(model: Model, set: &[u8]) -> Machine {
        let mut io = Io {
            rom: model.image(set),
            cart: if matches!(model, Model::AdvancedZ8 | Model::OpeningsZ8) {
                set.get(0x800..0x1800)
                    .map(|bank| crate::r65c02::image(&[(0, bank)]))
            } else {
                None
            },
            wiring: model.wiring(),
            gambit: model == Model::GambitVoice,
            mux: 0xff,
            rows: 0,
            keypad: false,
            p2: 0xff,
            bus: 0xff,
            keys: 0,
            pressed: Press::default(),
            let_go_when_seen: model != Model::Micro2,
            lamps: Lamps::default(),
            now: 0,
            speaking_until: 0,
        };
        let cpu = model.processor(&mut io);
        Machine {
            model,
            cpu,
            io,
            looked: 0,
            turned: false,
            glimpsed: None,
        }
    }

    pub fn model(&self) -> Model {
        self.model
    }

    /// The machine's time since it was switched on.
    pub fn seconds(&self) -> f64 {
        self.cpu.cycles() as f64 / self.model.clock() as f64
    }

    /// Runs the machine for `seconds` of its time; `stop` is looked at now and then.
    pub fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let end = self.cpu.cycles() + (seconds.max(0.0) * self.model.clock() as f64) as u64;
        let mut slices = 0u32;
        loop {
            let now = self.cpu.cycles();
            if now >= end {
                return Ok(());
            }
            self.io.pressed.service(now);
            let deadline = end
                .min(now + SLICE)
                .min(self.io.pressed.next_event().max(now + 1));
            match &mut self.cpu {
                Processor::Intel(cpu) => {
                    while cpu.cycles() < deadline {
                        self.io.now = cpu.cycles();
                        cpu.step(&mut self.io);
                    }
                }
                Processor::Zilog(cpu) => {
                    while cpu.cycles() < deadline {
                        self.io.now = cpu.cycles();
                        if cpu.step(&mut self.io).is_err() {
                            return Err(Halt::Crashed);
                        }
                    }
                }
            }
            slices = slices.wrapping_add(1);
            if slices.is_multiple_of(STOP_EVERY) && stop() {
                return Err(Halt::Stopped);
            }
        }
    }

    /// Presses a key for two thirds of `seconds` (a third of a second at most on the Micro II,
    /// which takes a longer press for two), then lets it go for the rest.
    pub fn press(&mut self, key: Key, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let mut held = seconds * 2.0 / 3.0;
        if self.model == Model::Micro2 {
            held = held.min(MICRO2_KEY);
        }
        self.io.keys |= key.bit(self.model);
        self.run(held, stop)?;
        self.io.keys &= !key.bit(self.model);
        self.run(seconds - held, stop)
    }

    /// The square as the machine sees it.
    fn seen(&self, square: Square) -> Square {
        if self.turned {
            square.rotate_180()
        } else {
            square
        }
    }

    /// Presses `square` for a moment, then waits for the rest of `seconds`.
    pub fn press_square(
        &mut self,
        square: Square,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        self.io.pressed = Press {
            square: Some(self.seen(square)),
            until: self.cpu.cycles() + self.model.pressed(),
        };
        self.run(seconds, stop)
    }

    /// The LEDs since the last look: MAME's LED `r.c` is `duty(c, r)`.
    pub fn leds(&mut self) -> Leds {
        let now = self.cpu.cycles();
        let since = std::mem::replace(&mut self.looked, now);
        self.io.lamps.take(since, now)
    }

    /// The LED rows of the ranks and of the files (MAME's `r.` indices).
    fn rank_and_file_rows(&self) -> (usize, usize) {
        match self.model.wiring() {
            Wiring::Sc6 | Wiring::Micro2 | Wiring::Z8 => (0, 1),
            Wiring::Eldorado => (1, 0),
        }
    }

    /// The LEDs of one row lit since the last look, a bit each (bit 0 the first).
    fn lit(leds: &Leds, row: usize) -> u8 {
        (0..8).fold(0, |bits, n| {
            if leds.duty(n, row) > LIT {
                bits | 1 << n
            } else {
                bits
            }
        })
    }

    // SC6 multiplexes the segments on the same lines as the other boards' LEDs.
    // Return the same one-hot masks as those boards, blank for a partial digit.
    fn digit(leds: &Leds, row: usize) -> u8 {
        const SEGMENTS: [[u8; 8]; 2] = [
            [0x77, 0x7c, 0x39, 0x5e, 0x79, 0x71, 0x3d, 0x76], // A–H
            [0x06, 0x5b, 0x4f, 0x66, 0x6d, 0x7d, 0x07, 0x7f], // 1–8
        ];
        let segments = Self::lit(leds, row) & 0x7f;
        SEGMENTS[row]
            .iter()
            .position(|&s| s == segments)
            .map_or(0, |i| 1 << i)
    }

    /// The level LEDs lit (the rank LEDs on Fidelity's, the first row on the Micro II).
    pub fn level_leds(&mut self) -> u8 {
        let leds = self.leds();
        if self.model == Model::Sc6 {
            return Self::digit(&leds, 1);
        }
        let row = match self.model.wiring() {
            Wiring::Eldorado => 1,
            _ => 0,
        };
        Machine::lit(&leds, row)
    }

    /// The rank LEDs and the file LEDs lit since the last look, a bit each (bit 0 the first rank,
    /// the a-file), as the machine sees the board.
    fn ranks_and_files(&mut self) -> (u8, u8) {
        let leds = self.leds();
        if self.model == Model::Sc6 {
            return (Self::digit(&leds, 1), Self::digit(&leds, 0));
        }
        let (ranks, files) = self.rank_and_file_rows();
        (Machine::lit(&leds, ranks), Machine::lit(&leds, files))
    }

    /// Whether the LEDs of `square`'s rank and file were both lit since the last look (others may
    /// have been too).
    pub fn lights(&mut self, square: Square) -> bool {
        let (ranks, files) = self.ranks_and_files();
        let seen = self.seen(square);
        ranks & (1 << (u32::from(seen.rank()) & 7)) != 0
            && files & (1 << (u32::from(seen.file()) & 7)) != 0
    }

    /// The square the LEDs showed since the last look: one rank LED and one file LED lit.
    pub fn shown_square(&mut self) -> Option<Square> {
        let (ranks, files) = self.ranks_and_files();
        self.square_of(ranks, files)
    }

    /// Runs the machine for `seconds`, glancing at its LEDs every [`GLIMPSE`]: the square they
    /// show alone, if any, is the one looked at, kept through an announcement (four LEDs of a row
    /// or more: the Mini Sensory alternates its move's square with a rank and all the files).
    fn watch(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let mut left = seconds;
        while left > 0.0 {
            let step = left.min(GLIMPSE);
            self.run(step, stop)?;
            left -= step;
            let (ranks, files) = self.ranks_and_files();
            let announcing = ranks.count_ones() >= 4 || files.count_ones() >= 4;
            if !announcing {
                self.glimpsed = self.square_of(ranks, files);
            }
        }
        Ok(())
    }

    /// The square one rank LED and one file LED show; none if more or fewer are lit.
    fn square_of(&self, ranks: u8, files: u8) -> Option<Square> {
        if !ranks.is_power_of_two() || !files.is_power_of_two() {
            return None;
        }
        let square = Square::from_coords(
            File::new(files.trailing_zeros()),
            Rank::new(ranks.trailing_zeros()),
        );
        Some(self.seen(square))
    }
}

/// An LED on for this share of a look is lit.
const LIT: f32 = 0.01;
/// How long a glance at the LEDs lasts, in seconds: several refreshes of their multiplexing.
const GLIMPSE: f64 = 0.0625;

// ---- The machine as an engine ----

use femtochess_engines::{Engine, Limits, SearchResult};
use shakmaty::{Bitboard, Chess, Move, Position};

use crate::follow::{Clocked, Follower, Hands, Shown};
use crate::pressure::{self, FINGER, LOOK, PAUSE, PressureBoard};

/// How many times the piece of a move is pressed before the machine is given up on.
const TRIES: u32 = 4;
/// How long a hand waits once the machine's move is made: the machine is not ready for the next
/// move at once (a Classic that has just captured ignores a press for more than a second).
const SETTLE: f64 = 1.0;

/// How long a finger stays on a key while setting the level or asking for a promotion (Ronco's
/// interfaces).
const TAP: f64 = 0.6;

/// A level of the table: its number, from 1 to the model's highest.
fn level_number(model: Model, level: &str) -> Option<u8> {
    let n: u8 = level.trim().parse().ok()?;
    (1..=model.levels()).contains(&n).then_some(n)
}

impl Machine {
    /// Sets `level` as Ronco's interfaces do. Fidelity's: Level until the level's LED lights,
    /// then Clear. The Micro II's: Level shows the current level; Level again as many times as
    /// it takes. The machines start at level 1.
    pub fn set_level(&mut self, level: u8, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        if level <= 1 {
            return Ok(());
        }
        let wanted = 1u8 << ((level - 1) & 7);
        if self.model == Model::Micro2 {
            self.press(Key::Level, 0.75, stop)?;
            self.leds();
            self.run(LOOK, stop)?;
            let current = 8 - self.level_leds().leading_zeros() as u8;
            for _ in 0..(level + 8 - current.max(1)) % 8 {
                self.press(Key::Level, 0.75, stop)?;
            }
            return Ok(());
        }
        for _ in 0..16 {
            self.press(Key::Level, TAP, stop)?;
            self.leds();
            self.run(LOOK, stop)?;
            if self.level_leds() & wanted != 0 {
                break;
            }
        }
        self.press(Key::Clear, TAP, stop)
    }

    /// The piece of the machine's promotion on `square`, as Ronco's interfaces ask Fidelity's
    /// machines: (Verify on the Classic and the Gambit, then) each piece's key pressed until the
    /// LEDs show `square` among that piece's squares; Clear after.
    fn asked_promotion(&mut self, square: Square, stop: &dyn Fn() -> bool) -> Result<Role, Halt> {
        if matches!(
            self.model,
            Model::Classic | Model::ClassicCc8 | Model::GambitVoice
        ) {
            self.press(Key::Verify, FINGER, stop)?;
        }
        let mut found = Role::Queen;
        'roles: for (key, role) in [
            (Key::Queen, Role::Queen),
            (Key::Knight, Role::Knight),
            (Key::Bishop, Role::Bishop),
            (Key::Rook, Role::Rook),
        ] {
            for _ in 0..8 {
                self.press(key, 0.5, stop)?;
                self.leds();
                for _ in 0..4 {
                    self.run(0.15, stop)?;
                    if self.lights(square) {
                        found = role;
                        break 'roles;
                    }
                }
            }
        }
        self.run(1.0, stop)?;
        self.press(Key::Clear, FINGER, stop)?;
        Ok(found)
    }
}

impl PressureBoard for Machine {
    /// The machine run, glanced at ([`Machine::watch`]).
    fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.watch(seconds, stop)
    }

    fn seconds(&self) -> f64 {
        Machine::seconds(self)
    }

    fn press_square(
        &mut self,
        square: Square,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        Machine::press_square(self, square, seconds, stop)
    }

    /// A queen is taken without a key (Ronco's interfaces press none); another piece's key is
    /// pressed.
    fn press_promotion(&mut self, role: Role, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let key = match role {
            Role::Rook => Key::Rook,
            Role::Bishop => Key::Bishop,
            Role::Knight => Key::Knight,
            _ => return Ok(()),
        };
        self.press(key, FINGER, stop)
    }

    /// The square the last glimpse showed ([`Machine::watch`]); the promotion's piece is asked
    /// once the move is made ([`Hands::answer`]).
    fn look(&mut self) -> (Option<Square>, Option<Role>) {
        (self.glimpsed, None)
    }

    /// The castling's rook and the pawn taken en passant are moved unseen (Ronco's interfaces).
    fn follows_extra_pieces(&self) -> bool {
        false
    }
}

impl Clocked for Machine {
    fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        Machine::run(self, seconds, stop)
    }

    fn seconds(&self) -> f64 {
        Machine::seconds(self)
    }
}

impl Hands for Machine {
    /// The move pressed as [`pressure::play`] presses it, the piece's square pressed again if the
    /// machine does not light it.
    fn play(&mut self, position: &Chess, m: Move, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        // These modules give the player a queen automatically. A piece key
        // here would issue another command instead of changing the promotion.
        if matches!(self.model, Model::Sc6 | Model::Advanced | Model::AdvancedZ8)
            && m.promotion().is_some_and(|role| role != Role::Queen)
        {
            return Err(Halt::Stopped);
        }
        let Some(from) = m.from() else {
            return Ok(());
        };
        let to = crate::follow::target(position, m);
        for _ in 0..TRIES {
            self.leds();
            self.press_square(from, FINGER, stop)?;
            // The previous and current seven-segment patterns can overlap during
            // the press (E and F, for example). Read a fresh display cycle.
            if self.model == Model::Sc6 {
                self.leds();
                self.run(GLIMPSE, stop)?;
            }
            if self.lights(from) {
                break;
            }
            // Not taken: a press that comes just as the machine starts thinking on the player's
            // time stays pending, unseen, and the same square again counts for nothing; a press
            // on an empty square stops its thinking (the Classic), and the piece is pressed anew.
            let elsewhere = (!position.board().occupied() & !Bitboard::from(to)).first();
            if let Some(square) = elsewhere {
                self.press_square(square, FINGER, stop)?;
            }
            self.run(FINGER, stop)?;
        }
        self.run(PAUSE, stop)?;
        self.press_square(to, FINGER, stop)?;
        if let Some(role) = m.promotion() {
            self.run(PAUSE + FINGER, stop)?;
            self.press_promotion(role, stop)?;
        }
        Ok(())
    }

    /// RV or Go: the machine plays White; the Classic and the Gambit then see the board turned
    /// around (Ronco's interface).
    fn go(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        if matches!(
            self.model,
            Model::Classic | Model::ClassicCc8 | Model::GambitVoice
        ) {
            self.turned = true;
        }
        self.press(Key::Play, TAP, stop)
    }

    /// The machine's move; a promotion's piece asked on Fidelity's machines (the Micro II always
    /// takes a queen).
    fn answer_within(
        &mut self,
        position: &Chess,
        longest: f64,
        stop: &dyn Fn() -> bool,
    ) -> Option<Shown> {
        let Shown { m, at } = pressure::answer(self, position, longest, stop)?;
        self.run(SETTLE, stop).ok()?;
        if !m.is_promotion() || matches!(self.model, Model::Micro2 | Model::Sc6) {
            return Some(Shown { m, at });
        }
        // The CAC can still be flashing the promotion when Verify starts.
        // Wait for it to clear or the next piece key can appear to match instead.
        if matches!(self.model, Model::Advanced | Model::AdvancedZ8) {
            self.run(2.0, stop).ok()?;
        }
        let role = self.asked_promotion(m.to(), stop).ok()?;
        let promoted = position.legal_moves().into_iter().find(|&other| {
            other.from() == m.from() && other.to() == m.to() && other.promotion() == Some(role)
        });
        promoted.or(Some(m)).map(|m| Shown { m, at })
    }
}

/// The machine switched on, its game new and set to `level` (Ronco's interfaces: New Game and
/// Clear on the Mini Sensory and the Eldorado; a few seconds for the Gambit Voice's greeting).
fn switched_on(fresh: &Machine, level: u8, stop: &dyn Fn() -> bool) -> Result<Machine, Halt> {
    let mut m = fresh.clone();
    match m.model {
        Model::MiniZ8
        | Model::AdvancedZ8
        | Model::OpeningsZ8
        | Model::MiniSensory
        | Model::Advanced
        | Model::Eldorado => {
            m.press(Key::NewGame, TAP, stop)?;
            m.run(TAP, stop)?;
            m.press(Key::Clear, TAP, stop)?;
            m.run(TAP, stop)?;
        }
        Model::Sc6 => {
            m.press(Key::Clear, TAP, stop)?;
            m.run(1.0, stop)?;
        }
        Model::GambitVoice => m.run(5.0, stop)?,
        _ => m.run(1.0, stop)?,
    }
    m.set_level(level, stop)?;
    Ok(m)
}

/// A machine of this family playing the side to move, kept in step with the game.
#[derive(Clone, Debug)]
pub struct Sensory48 {
    model: Model,
    fresh: Machine,
    level: u8,
    follower: Follower<Machine>,
}

impl Sensory48 {
    /// Start from the set's ROM at the requested level, defaulting to 1 if out of range.
    pub fn new(model: Model, set: &[u8], level: &str) -> Sensory48 {
        Sensory48 {
            model,
            fresh: Machine::new(model, set),
            level: level_number(model, level).unwrap_or(1),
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
        let (fresh, level) = (&self.fresh, self.level);
        self.follower.find(
            || switched_on(fresh, level, stop),
            position,
            history,
            longest,
            stop,
        )
    }
}

impl Engine for Sensory48 {
    fn name(&self) -> &str {
        self.model.name()
    }

    /// Level numbers start at 1 and run through [`Model::levels`].
    fn set_option(&mut self, name: &str, value: &str) {
        if self.follower.set_option(name, value) {
            return;
        }
        if !name.eq_ignore_ascii_case("level") {
            return;
        }
        if let Some(level) = level_number(self.model, value)
            && level != self.level
        {
            self.level = level;
            self.follower.clear();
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cpu::z8::Bus;

    #[test]
    fn internal_rom_overlays_the_mirrored_low_cartridge_bank() {
        let mut bytes = vec![1; 0x800];
        bytes.extend([2; 0x800]);
        bytes.extend([3; 0x800]);
        bytes.extend([4; 0x1000]);
        for model in [Model::AdvancedZ8, Model::OpeningsZ8] {
            let m = Machine::new(model, &bytes);
            assert_eq!(m.io.program(0x07ff), 1);
            assert_eq!(m.io.program(0x0800), 3);
            assert_eq!(m.io.program(0x1000), 2);
            assert_eq!(m.io.program(0xffff), 3);
        }
        let bare = Machine::new(Model::MiniZ8, &bytes[..0x800]);
        assert_eq!(bare.io.program(0x800), 0xff);
    }
}
