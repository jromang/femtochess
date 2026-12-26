//! Saitek Kasparov pressure boards with Hitachi H8/300 controllers. The wiring
//! follows hap's MAME drivers saitek/gk2000.cpp and tatrain.cpp, and playing
//! follows Sandro Ronco's mame-chessengine interfaces (both BSD-3-Clause).
use crate::cpu::h8::{Board, Core, Part};
use crate::devices::leds::LedMatrix;
use crate::follow::{Clocked, FollowError, Halt, Hands, Shown};
use crate::opponent::{Program, square_named};
use crate::player::pressure::{self, PressureBoard};
use crate::rom::VerifiedSet;
use shakmaty::{Chess, Move, Role, Square};

models! {
    pub(crate) enum Model {
        Gk2000 = "gk2000",
        Gk2000a = "gk2000a",
        Gk2100 = "gk2100",
        Centurion = "centurion",
        Cougar = "cougar",
        Trainer = "tatrain",
        TrainerA = "tatraina",
    }
}
impl Model {
    fn trainer(self) -> bool {
        matches!(self, Self::Trainer | Self::TrainerA)
    }
    fn first_level(self) -> Square {
        if matches!(self, Self::Gk2000 | Self::Gk2000a) {
            Square::D1
        } else {
            Square::A4
        }
    }
}
#[derive(Clone, Debug)]
struct Pins {
    model: Model,
    ports: [u8; 8],
    inputs: [u8; 11],
    rotated: bool,
    leds: [LedMatrix<8>; 2],
    lcd: LedMatrix<24>,
}
impl Pins {
    fn orient(&self, s: Square) -> Square {
        if self.rotated { s.rotate_180() } else { s }
    }
}
impl Board for Pins {
    fn read_port(&mut self, _now: u64, port: u8) -> u8 {
        if port != 4 {
            return 255;
        }
        let p = &self.ports;
        let mux = if self.model.trainer() {
            u16::from((!p[7]).reverse_bits()) | u16::from(!p[5] & 12) << 6
        } else {
            u16::from(!p[2]) | u16::from(!p[5] & 56) << 5
        };
        let mut value = 0;
        for (i, &row) in self.inputs.iter().enumerate() {
            if mux & (1 << i) != 0 {
                value |= row;
            }
        }
        !value
    }
    fn write_port(&mut self, now: u64, port: u8, value: u8, _mask: u8) {
        self.ports[port as usize] = value;
        let p = &self.ports;
        if self.model.trainer() {
            if (1..=2).contains(&port) {
                self.leds[port as usize - 1].drive(now, 1, (!value).into());
            }
        } else if matches!(port, 2 | 5) {
            for (i, row) in self.leds.iter_mut().enumerate() {
                row.drive(now, u32::from(!p[5] >> (i + 1) & 1), (!p[2]).into());
            }
        } else {
            // The two pins driving the second LCD common produce three voltage levels.
            let seg = u32::from_le_bytes([p[1], p[3], p[7], 0]);
            let lit = match p[6] & 12 {
                0 => seg,
                12 => !seg & 0xffffff,
                _ => 0,
            };
            self.lcd.drive(now, 1, lit);
        }
    }
}
#[derive(Clone, Debug)]
pub(crate) struct Machine(Core<Pins>);
impl Machine {
    pub(crate) fn new(model: Model, set: &VerifiedSet) -> Machine {
        let (part, diodes) = match model {
            Model::Gk2000 | Model::Trainer => (Part::H83212, 0),
            Model::TrainerA => (Part::H8323, 0),
            Model::Gk2000a => (Part::H8323, 2),
            Model::Gk2100 => (Part::H8325, 2),
            Model::Centurion => (Part::H83214, 0x3b),
            Model::Cougar => (Part::H83214, 8),
        };
        let clock = if model == Model::Cougar {
            16_000_000
        } else {
            10_000_000
        };
        let mut inputs = [0; 11];
        inputs[10] = diodes;
        Machine(Core::new(
            part,
            set.bytes(),
            clock,
            Pins {
                model,
                ports: [255; 8],
                inputs,
                rotated: false,
                leds: [LedMatrix::new(8), LedMatrix::new(8)],
                lcd: LedMatrix::new(24),
            },
        ))
    }
    fn press(
        &mut self,
        row: usize,
        mask: u8,
        duration: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        self.0.board.inputs[row] = mask;
        let result = self.run(duration / 2., stop);
        self.0.board.inputs[row] = 0;
        result?;
        self.run(duration / 2., stop)
    }
}
impl PressureBoard for Machine {
    fn press_square(
        &mut self,
        s: Square,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        let square = self.0.board.orient(s);
        self.press(
            square.rank() as usize,
            1 << square.file() as u8,
            seconds,
            stop,
        )
    }
    fn press_promotion(&mut self, role: Role, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let (row, key) = if self.0.board.model.trainer() {
            match role {
                Role::Knight => (9, 8),
                Role::Bishop => (8, 16),
                Role::Rook => (9, 16),
                _ => (9, 4),
            }
        } else {
            (9, 1 << (role as u8 - 1))
        };
        self.press(row, key, 1., stop)
    }
    fn look(&mut self) -> (Option<Square>, Option<Role>) {
        let now = self.0.cycles();
        let [rank, file] = self.0.board.leds.each_mut().map(|led| {
            let duty = led.look(now);
            (0..8).find(|&n| duty.lit(0, n as usize, 0.005))
        });
        let square = rank
            .zip(file)
            .map(|(r, f)| self.0.board.orient(Square::new(8 * r + f)));
        let lcd = self.0.board.lcd.look(now);
        let role = [
            (14, Role::Queen),
            (16, Role::Rook),
            (17, Role::Bishop),
            (19, Role::Knight),
        ]
        .into_iter()
        .find(|&(n, _)| lcd.lit(0, n, 0.05))
        .map(|(_, role)| role);
        (square, role)
    }
    fn promotion_after(
        &mut self,
        to: Square,
        stop: &dyn Fn() -> bool,
    ) -> Result<Option<Role>, Halt> {
        if self.0.board.model.trainer() {
            for role in [Role::Queen, Role::Rook, Role::Bishop, Role::Knight] {
                self.press_promotion(role, stop)?;
                self.look();
                self.run(0.5, stop)?;
                if self.look().0 != Some(to) {
                    return Ok(Some(role));
                }
            }
        }
        Ok(None)
    }
}
impl Clocked for Machine {
    fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.0.run(seconds, stop)
    }
    fn seconds(&self) -> f64 {
        self.0.seconds()
    }
}
impl Hands for Machine {
    fn play(&mut self, position: &Chess, m: Move, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        pressure::play(self, position, m, stop)
    }
    fn go(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.0.board.rotated = matches!(self.0.board.model, Model::Centurion | Model::Cougar);
        self.press(
            8,
            if self.0.board.model.trainer() { 2 } else { 128 },
            1.,
            stop,
        )
    }
    fn answer_within(
        &mut self,
        position: &Chess,
        longest: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<Shown, FollowError> {
        pressure::answer(self, position, longest, stop)
    }
}
impl Program for Machine {
    type Model = Model;
    type Level = Square;

    fn level(&self, text: &str) -> Option<Square> {
        square_named(text)
    }
    fn first_level(&self) -> Square {
        self.0.board.model.first_level()
    }
    fn begin(&mut self, level: Square, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let first = self.first_level();
        self.run(if first == Square::D1 { 1. } else { 5. }, stop)?;
        if level == first {
            return Ok(());
        }
        if self.0.board.model.trainer() {
            let steps = (level.file() as usize * 8 + level.rank() as usize + 64 - 3) % 64;
            self.press(9, 64, 1., stop)?;
            for _ in 0..steps / 8 {
                self.press(9, 128, 1., stop)?;
            }
            for _ in 0..steps % 8 {
                self.press(9, 64, 1., stop)?;
            }
            self.press(8, 32, 1., stop)?;
            self.press(8, 32, 1., stop)
        } else {
            self.press(8, 4, 1., stop)?;
            self.press_square(level, 1., stop)?;
            self.press(8, 64, 1., stop)
        }
    }
}
