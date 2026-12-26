//! CXG Chess 3008. Wiring after MAME newcrest/chess3008.cpp (BSD-3-Clause,
//! copyright hap, thanks to Berger). The serial LC7580 drives the clocks.
//! The move and promotion piece can both be read from the LEDs.
use crate::cpu::bus8::{Io63, Map};
use crate::cpu::hd6301::Variant;
use crate::cpu::run::hitachi::{Core, Memories};
use crate::devices::board::Magnets;
use crate::devices::leds::{self, LedMatrix};
use crate::follow::{Clocked, FollowError, Halt, Hands, Shown};
use crate::opponent::{Program, square_named};
use crate::player::sensory::{self, Sensory};
use crate::rom::VerifiedSet;
use shakmaty::{Bitboard, Chess, Move, Role, Square};

models! {
    pub(crate) enum Model {
        Chess3008 = "ch3008",
    }
}

#[derive(Clone)]
struct Io {
    squares: Magnets,
    keys: [u8; 2],
    leds: LedMatrix<128>,
    mux: u8,
    data: u8,
}
impl Io63 for Io {
    fn port_read(&mut self, _: u64, port: u8) -> u8 {
        if port != 5 {
            return 0xff;
        }
        !match self.mux {
            0..=7 => self.squares.rank(self.mux),
            8 | 9 => self.keys[usize::from(self.mux - 8)],
            _ => 0,
        }
    }
    fn port_write(&mut self, now: u64, port: u8, value: u8) {
        match port {
            2 => self.mux = value & 15,
            6 => self.data = !value,
            _ => return,
        }
        self.leds.drive(now, 1 << self.mux, self.data.into());
    }
}
#[derive(Clone)]
pub(crate) struct Machine {
    core: Core<Io>,
    turned: bool,
    piece: Option<Role>,
}
impl Machine {
    pub(crate) fn new(_: Model, set: &VerifiedSet) -> Machine {
        let io = Io {
            squares: Magnets::start(),
            keys: [0; 2],
            leds: LedMatrix::new(8),
            mux: 0,
            data: 0,
        };
        let mem = Memories {
            map: Map::new()
                .window(0xc000..0x1_0000, 0)
                .ram_read(0x4000..0x8000, 0, 0x7ff)
                .ram_write(0x4000..0x8000, 0, 0x7ff),
            rom: crate::image::placed::<0x4000>(&[(0, set.bytes())]),
            ram: 0x800,
        };
        Machine {
            core: Core::new(Variant::Hd6301Y0, io, 8_000_000, mem),
            turned: false,
            piece: None,
        }
    }
    fn orient(&self, s: Square) -> Square {
        if self.turned {
            s.flip_horizontal().flip_vertical()
        } else {
            s
        }
    }
    fn key(&mut self, row: usize, bit: u8, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.core.board.keys[row] = bit;
        self.core.run(0.33, stop)?;
        self.core.board.keys[row] = 0;
        self.core.run(0.17, stop)
    }
}
impl Program for Machine {
    type Model = Model;
    type Level = Square;

    fn level(&self, text: &str) -> Option<Square> {
        square_named(text)
    }
    fn first_level(&self) -> Square {
        Square::A2
    }
    fn begin(&mut self, level: Square, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.core.run(2.0, stop)?;
        if level != Square::A2 {
            self.key(1, 2, stop)?;
            self.press_square(level, 0.5, stop)?;
            self.key(1, 2, stop)?;
        }
        self.core.run(0.5, stop)
    }
}
impl Sensory for Machine {
    fn magnets(&self) -> bool {
        true
    }
    fn press_square(&mut self, s: Square, t: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let was = self.core.board.squares.occupied(self.orient(s));
        self.set_square(s, !was, t * 0.5, stop)?;
        self.set_square(s, was, t * 0.5, stop)
    }
    fn set_square(
        &mut self,
        s: Square,
        on: bool,
        t: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        self.core.board.squares.set(self.orient(s), on);
        self.core.run(t, stop)
    }
    fn press_promotion(&mut self, r: Role, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.key(0, 1 << (r as u8 + 1), stop)
    }
    fn look(&mut self) -> Bitboard {
        let d = self.core.board.leds.look(self.core.cycles());
        self.piece = [Role::Knight, Role::Bishop, Role::Rook, Role::Queen]
            .into_iter()
            .rev()
            .find(|&r| d.lit(8, r as usize - 1, 0.01));
        leds::squares(|file, rank| d.lit(rank, file, 0.01))
            .into_iter()
            .map(|square| self.orient(square))
            .collect()
    }
    fn promotion(&mut self, _: Square) -> Result<Option<Role>, Halt> {
        Ok(self.piece)
    }
}
impl Clocked for Machine {
    fn seconds(&self) -> f64 {
        self.core.seconds()
    }
    fn run(&mut self, s: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.core.run(s, stop)
    }
}
impl Hands for Machine {
    fn play(&mut self, p: &Chess, m: Move, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        // The piece key must be pressed before the pawn lands (Ronco's interface).
        if let (Some(from), Some(role)) = (m.from(), m.promotion()) {
            self.set_square(from, false, 0.5, stop)?;
            if m.is_capture() {
                self.set_square(m.to(), false, 0.5, stop)?;
            }
            self.press_promotion(role, stop)?;
            return self.set_square(m.to(), true, 0.5, stop);
        }
        sensory::play(self, p, m, stop)
    }
    fn go(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.turned = true;
        self.key(0, 1, stop)
    }
    fn answer_within(
        &mut self,
        p: &Chess,
        longest: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<Shown, FollowError> {
        sensory::answer(self, p, longest, stop)
    }
}
