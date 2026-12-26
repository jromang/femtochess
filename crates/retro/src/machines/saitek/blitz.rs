//! Kasparov Blitz. Wiring, dial codes and sensor thresholds after MAME
//! saitek/blitz.cpp (BSD-3-Clause, copyright hap, thanks to Berger).
//! The board comparator is sampled on the falling edge of P36. During
//! calibration the empty-board threshold applies even with the pieces in place.
use crate::cpu::h8::{Board, Core, Part};
use crate::devices::board::Magnets;
use crate::devices::leds::{self, LedMatrix};
use crate::follow::{Clocked, FollowError, Halt, Hands, Shown};
use crate::opponent::{Program, square_named};
use crate::player::sensory::{self, Sensory};
use crate::rom::VerifiedSet;
use shakmaty::{Bitboard, Chess, Move, Role, Square};

models! {
    pub(crate) enum Model {
        Blitz = "kblitz" | "kblitza" | "kblitzx" | "kblitzxa",
    }
}

#[derive(Clone)]
struct Io {
    squares: Magnets,
    leds: LedMatrix<64>,
    rows: u8,
    mux: u8,
    p3: u8,
    p6: u8,
    strength: u8,
    sense: bool,
    mode: u8,
    shuttle: u8,
    common: u8,
    segment: bool,
    lcd: LedMatrix<4>,
}
impl Board for Io {
    fn read_port(&mut self, _: u64, p: u8) -> u8 {
        match p {
            3 if self.sense => 0x7f,
            4 => 0xbf,
            6 => {
                let dials = self.mode | ([0, 1, 3, 2][usize::from(self.shuttle)] << 3);
                if self.mux & dials != 0 { 0xbf } else { 0xff }
            }
            _ => 0xff,
        }
    }
    fn write_port(&mut self, now: u64, p: u8, v: u8, _: u8) {
        match p {
            1 => self.strength = v.reverse_bits() >> 2,
            2 => {
                self.rows = !v;
                self.leds.drive(now, self.rows.into(), self.mux.into());
            }
            3 => {
                if self.p3 & !v & 64 != 0 {
                    self.sense = self.strength > 0x38
                        || (self.strength > 0x30
                            && now > 17_500_000
                            && self.squares.occupied(Square::new((v & 63).into())));
                }
                self.p3 = v;
            }
            4 | 6 => {
                if p == 6 {
                    if !self.p6 & v & 1 != 0 {
                        self.mux = self.mux << 1 | (!v >> 1 & 1);
                        self.leds.drive(now, self.rows.into(), self.mux.into());
                    }
                    if !self.p6 & v & 16 != 0 {
                        self.common = self.common << 1 | (v >> 5 & 1);
                    }
                    self.p6 = v;
                } else {
                    self.segment = v & 32 != 0;
                }
                // LCD segment 10 on the four commons identifies a promotion.
                let mut bits = 0;
                for i in 0..4 {
                    if (self.common >> (i * 2) & 3) == if self.segment { 0 } else { 3 } {
                        bits |= 1 << i;
                    }
                }
                self.lcd.drive(now, 1, bits);
            }
            _ => {}
        }
    }
}
#[derive(Clone)]
pub(crate) struct Machine {
    core: Core<Io>,
    piece: Option<Role>,
}
impl Machine {
    pub(crate) fn new(_: Model, set: &VerifiedSet) -> Machine {
        let io = Io {
            squares: Magnets::start(),
            leds: LedMatrix::new(8),
            rows: 0,
            mux: 0,
            p3: 255,
            p6: 255,
            strength: 0,
            sense: false,
            mode: 5,
            shuttle: 0,
            common: 0,
            segment: false,
            lcd: LedMatrix::new(4),
        };
        Machine {
            core: Core::new(Part::H8325, set.bytes(), 10_000_000, io),
            piece: None,
        }
    }
    fn turn(&mut self, delta: u8, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.core.board.shuttle = (self.core.board.shuttle + delta) & 3;
        self.core.run(0.5, stop)
    }
}
impl Program for Machine {
    type Model = Model;
    type Level = Square;

    fn level(&self, text: &str) -> Option<Square> {
        square_named(text)
    }
    fn first_level(&self) -> Square {
        Square::A3
    }
    fn begin(&mut self, level: Square, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.core.ram_mut().fill(0xff);
        self.core.run(7., stop)?;
        if level != Square::A3 {
            // Like Ronco's interface, set both copies of the level word after calibration.
            for i in [0x394, 0x398] {
                self.core.ram_mut()[i + 1] = (level.file() as u8) * 16 + level.rank() as u8;
            }
        }
        Ok(())
    }
}
impl Sensory for Machine {
    fn magnets(&self) -> bool {
        true
    }
    fn press_square(&mut self, _: Square, _: f64, _: &dyn Fn() -> bool) -> Result<(), Halt> {
        unreachable!()
    }
    fn set_square(
        &mut self,
        s: Square,
        on: bool,
        t: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        self.core.board.squares.set(s, on);
        self.core.run(t, stop)
    }
    fn press_promotion(&mut self, r: Role, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        match r {
            Role::Rook => self.turn(1, stop)?,
            Role::Bishop => {
                self.turn(1, stop)?;
                self.turn(1, stop)?;
            }
            Role::Knight => self.turn(3, stop)?,
            _ => {}
        }
        self.core.run(0.5, stop)
    }
    fn look(&mut self) -> Bitboard {
        let now = self.core.cycles();
        let lcd = self.core.board.lcd.look(now);
        self.piece = [Role::Bishop, Role::Queen, Role::Rook, Role::Knight]
            .into_iter()
            .enumerate()
            .find(|&(i, _)| lcd.lit(0, i, 0.04))
            .map(|(_, r)| r);
        let d = self.core.board.leds.look(now);
        leds::squares(|file, rank| d.lit(rank, file, 0.01))
    }
    fn promotion(&mut self, _: Square) -> Result<Option<Role>, Halt> {
        Ok(self.piece)
    }
}
impl Clocked for Machine {
    fn run(&mut self, t: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.core.run(t, stop)
    }
    fn seconds(&self) -> f64 {
        self.core.seconds()
    }
}
impl Hands for Machine {
    fn play(&mut self, p: &Chess, m: Move, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        if let (Some(from), Some(r)) = (m.from(), m.promotion()) {
            self.set_square(from, false, 0.5, stop)?;
            if m.is_capture() {
                self.set_square(m.to(), false, 0.5, stop)?;
            }
            self.press_promotion(r, stop)?;
            return self.set_square(m.to(), true, 0.5, stop);
        }
        sensory::play(self, p, m, stop)
    }
    fn go(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.core.board.mode = 1;
        self.core.run(0.5, stop)?;
        self.turn(1, stop)?;
        self.core.board.mode = 5;
        self.core.run(0.5, stop)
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
