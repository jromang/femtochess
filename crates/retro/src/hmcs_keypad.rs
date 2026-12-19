//! CXG Pocketchess and Chess King Pocket Micro De-Luxe. Wiring follows MAME
//! newcrest/pchess and chessking/pmicrodx (BSD-3-Clause, hap). Key sequences
//! and segment order follow Sandro Ronco's chessengine interfaces.
use crate::{
    cpu::hmcs40::{Bus, Part},
    follow::{Clocked, Halt, Hands, Shown, target},
    hmcs::{self, Core},
    keypad::{self, Keypad},
    leds::Matrix,
    opponent::{self, Program},
};
use shakmaty::{Chess, Move, Role};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Model {
    Pocket,
    Deluxe,
}

impl Model {
    pub(crate) fn of_set(set: &str) -> Option<Self> {
        Some(match set {
            "pchess" => Model::Pocket,
            "pmicrodx" => Model::Deluxe,
            _ => return None,
        })
    }

    // LCD segment pins in digit order, a through g.
    fn wiring(self) -> [[u8; 7]; 4] {
        match self {
            Self::Pocket => [
                [0, 12, 20, 4, 16, 8, 24],
                [1, 13, 21, 5, 17, 9, 25],
                [2, 14, 22, 6, 18, 10, 26],
                [3, 15, 23, 7, 19, 11, 27],
            ],
            Self::Deluxe => [
                [5, 6, 0, 1, 2, 4, 3],
                [9, 10, 20, 21, 22, 8, 23],
                [13, 14, 16, 17, 18, 12, 19],
                [25, 26, 31, 32, 33, 24, 34],
            ],
        }
    }
}

#[derive(Clone)]
struct Io {
    model: Model,
    now: u64,
    d: u16,
    segments: u64,
    key: Option<(u8, u8)>,
    lcd: Matrix<28>,
}
impl Io {
    fn display(&mut self) {
        let com = match self.model {
            Model::Pocket => self.d >> 3,
            Model::Deluxe => self.d >> 7,
        };
        // A common pin at the intermediate voltage blanks the display.
        let pins = match com & 3 {
            0 => self.segments,
            3 => !self.segments,
            _ => 0,
        };
        let mut visible = 0;
        for (i, pin) in self.model.wiring().into_iter().flatten().enumerate() {
            visible |= ((pins >> pin) as u32 & 1) << i;
        }
        self.lcd.set(self.now, 1, visible);
    }
    fn keys(&self) -> u8 {
        let Some((row, col)) = self.key else { return 0 };
        match self.model {
            Model::Pocket if !self.d & (1 << (9 + row)) != 0 => col,
            Model::Deluxe if (!self.d >> 4) as u8 & col != 0 => 1 << row,
            _ => 0,
        }
    }
}
impl Bus for Io {
    fn read_d(&mut self) -> u16 {
        match self.model {
            Model::Pocket => !(u16::from(self.keys()) << 13),
            Model::Deluxe => !u16::from(1 | (self.keys() & 12)), // healthy battery
        }
    }
    fn interrupt_pins(&self) -> Option<u8> {
        (self.model == Model::Deluxe).then(|| !self.keys() & 3)
    }
    fn write_r(&mut self, port: u8, value: u8) {
        if port < 7 {
            let shift = port * 4;
            self.segments = (self.segments & !(15 << shift)) | (u64::from(value) << shift);
            self.display();
        }
    }
    fn write_d(&mut self, value: u16) {
        self.d = value;
        if self.model == Model::Deluxe {
            self.segments = (self.segments & 0xfff_ffff) | (u64::from(value >> 9) << 28);
        }
        self.display();
    }
}
impl hmcs::Board for Io {
    fn set_now(&mut self, now: u64) {
        self.now = now;
    }
}
#[derive(Clone)]
struct Machine(Core<Io>);
pub(crate) fn engine(
    model: Model,
    set: &str,
    rom: &[u8],
) -> Option<Box<dyn femtochess_engines::Engine>> {
    let (part, hz) = match model {
        Model::Pocket => (Part::Hd44820, 400_000),
        Model::Deluxe => (Part::Hd44868, 800_000),
    };
    let io = Io {
        model,
        now: 0,
        d: 0,
        segments: 0,
        key: None,
        lcd: Matrix::new(28),
    };
    opponent::engine(set, Machine(Core::new(part, hmcs::image(rom), io, hz)))
}
impl Machine {
    fn key(&mut self, row: u8, col: u8, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let interval = match self.0.board.model {
            Model::Pocket => 0.5,
            Model::Deluxe => 0.6,
        };
        self.0.board.key = Some((row, col));
        let pressed = self.0.run(interval * 2.0 / 3.0, stop);
        self.0.board.key = None;
        pressed?;
        self.0.run(interval / 3.0, stop)
    }
    fn coordinate(&mut self, n: u8, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.key(n & 3, 1 << (n >> 2), stop)
    }
    fn digits(&mut self) -> [u8; 4] {
        let d = self.0.board.lcd.look(self.0.cycles());
        std::array::from_fn(|i| {
            (0..7).fold(0, |bits, j| {
                bits | (u8::from(d.lit(0, 7 * i as u32 + j, 0.05)) << j)
            })
        })
    }
}
impl Program for Machine {
    fn start(&mut self, level: &str, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.0.run(1.0, stop)?;
        let Ok(level @ 2..=8) = level.parse::<u8>() else {
            return Ok(());
        };
        match self.0.board.model {
            Model::Pocket => {
                for _ in 0..8 {
                    self.key(0, 4, stop)?;
                    self.digits();
                    self.0.run(0.1, stop)?;
                    if self.digits()[0] == keypad::RANKS[usize::from(level - 1)] {
                        return Ok(());
                    }
                }
                Err(Halt::Crashed)
            }
            Model::Deluxe => {
                self.key(0, 4, stop)?;
                self.key(0, 4, stop)?;
                self.coordinate(level - 1, stop)?;
                self.key(2, 4, stop)
            }
        }
    }
}
impl Clocked for Machine {
    fn seconds(&self) -> f64 {
        self.0.seconds()
    }
    fn run(&mut self, s: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.0.run(s, stop)
    }
}
impl Keypad for Machine {
    fn seconds(&self) -> f64 {
        self.0.seconds()
    }
    fn run(&mut self, s: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.0.run(s, stop)
    }
    fn shown_move(&mut self, p: &Chess) -> Option<Move> {
        let [a, b, c, d] = self.digits();
        keypad::move_shown(p, keypad::square_shown(a, b), keypad::square_shown(c, d))
    }
}
impl Hands for Machine {
    fn play(&mut self, p: &Chess, m: Move, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        if m.promotion().is_some_and(|r| r != Role::Queen) {
            return Err(Halt::Crashed);
        }
        for sq in [m.from().ok_or(Halt::Crashed)?, target(p, m)] {
            self.coordinate(u8::from(sq.file()), stop)?;
            self.coordinate(u8::from(sq.rank()), stop)?;
        }
        self.key(2, 4, stop)
    }
    fn go(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.key(
            if self.0.board.model == Model::Pocket {
                1
            } else {
                2
            },
            4,
            stop,
        )
    }
    fn answer_within(&mut self, p: &Chess, longest: f64, stop: &dyn Fn() -> bool) -> Option<Shown> {
        keypad::answer(self, p, longest, stop)
    }
}
