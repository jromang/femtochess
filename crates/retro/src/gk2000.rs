//! Saitek Kasparov pressure boards with Hitachi H8/300 controllers. The wiring
//! follows hap's MAME drivers saitek/gk2000.cpp and tatrain.cpp, and playing
//! follows Sandro Ronco's mame-chessengine interfaces (both BSD-3-Clause).
use crate::cpu::h8::{Board, Core, Part};
use crate::follow::{Clocked, Follower, Halt, Hands, Shown};
use crate::leds::Matrix;
use crate::pressure::{self, PressureBoard};
use femtochess_engines::{Engine, Limits, SearchResult};
use shakmaty::{Chess, Move, Role, Square};
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Model {
    Gk2000,
    Gk2000a,
    Gk2100,
    Centurion,
    Cougar,
    Trainer,
    TrainerA,
}
impl Model {
    pub fn of_set(set: &str) -> Option<Self> {
        Some(match set {
            "gk2000" => Self::Gk2000,
            "gk2000a" => Self::Gk2000a,
            "gk2100" => Self::Gk2100,
            "centurion" => Self::Centurion,
            "cougar" => Self::Cougar,
            "tatrain" => Self::Trainer,
            "tatraina" => Self::TrainerA,
            _ => return None,
        })
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::Gk2000 => "Saitek Kasparov GK 2000 (1997)",
            Self::Gk2000a => "Saitek Kasparov GK 2000 (1992)",
            Self::Gk2100 => "Saitek Kasparov GK 2100",
            Self::Centurion => "Saitek Kasparov Centurion",
            Self::Cougar => "Saitek Kasparov Cougar",
            Self::Trainer => "Saitek Kasparov Turbo Advanced Trainer (1997)",
            Self::TrainerA => "Saitek Kasparov Turbo Advanced Trainer (1992)",
        }
    }
    fn trainer(self) -> bool {
        matches!(self, Self::Trainer | Self::TrainerA)
    }
    fn default_level(self) -> Square {
        if matches!(self, Self::Gk2000 | Self::Gk2000a) {
            Square::D1
        } else {
            Square::A4
        }
    }
    fn machine(self, rom: &[u8]) -> Machine {
        let (part, diodes) = match self {
            Self::Gk2000 | Self::Trainer => (Part::H83212, 0),
            Self::TrainerA => (Part::H8323, 0),
            Self::Gk2000a => (Part::H8323, 2),
            Self::Gk2100 => (Part::H8325, 2),
            Self::Centurion => (Part::H83214, 0x3b),
            Self::Cougar => (Part::H83214, 8),
        };
        let clock = if self == Self::Cougar {
            16_000_000
        } else {
            10_000_000
        };
        let mut inputs = [0; 11];
        inputs[10] = diodes;
        Core::new(
            part,
            rom,
            clock,
            Pins {
                model: self,
                ports: [255; 8],
                inputs,
                rotated: false,
                leds: [Matrix::new(8), Matrix::new(8)],
                lcd: Matrix::new(24),
            },
        )
    }
}
#[derive(Clone, Debug)]
struct Pins {
    model: Model,
    ports: [u8; 8],
    inputs: [u8; 11],
    rotated: bool,
    leds: [Matrix<8>; 2],
    lcd: Matrix<24>,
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
                value |= row
            }
        }
        !value
    }
    fn write_port(&mut self, now: u64, port: u8, value: u8, _mask: u8) {
        self.ports[port as usize] = value;
        let p = &self.ports;
        if self.model.trainer() {
            if (1..=2).contains(&port) {
                self.leds[port as usize - 1].set(now, 1, (!value).into())
            }
        } else if matches!(port, 2 | 5) {
            for (i, row) in self.leds.iter_mut().enumerate() {
                row.set(now, u32::from(!p[5] >> (i + 1) & 1), (!p[2]).into())
            }
        } else {
            // The two pins driving the second LCD common produce three voltage levels.
            let seg = u32::from_le_bytes([p[1], p[3], p[7], 0]);
            let lit = match p[6] & 12 {
                0 => seg,
                12 => !seg & 0xffffff,
                _ => 0,
            };
            self.lcd.set(now, 1, lit)
        }
    }
}
type Machine = Core<Pins>;
impl Machine {
    fn press(
        &mut self,
        row: usize,
        mask: u8,
        duration: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        self.board.inputs[row] = mask;
        let result = self.run(duration / 2., stop);
        self.board.inputs[row] = 0;
        result?;
        self.run(duration / 2., stop)
    }
    fn start(&mut self, level: Square, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let default = self.board.model.default_level();
        self.run(if default == Square::D1 { 1. } else { 5. }, stop)?;
        if level == default {
            return Ok(());
        }
        if self.board.model.trainer() {
            let steps = (level.file() as usize * 8 + level.rank() as usize + 64 - 3) % 64;
            self.press(9, 64, 1., stop)?;
            for _ in 0..steps / 8 {
                self.press(9, 128, 1., stop)?
            }
            for _ in 0..steps % 8 {
                self.press(9, 64, 1., stop)?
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
impl PressureBoard for Machine {
    fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.run(seconds, stop)
    }
    fn seconds(&self) -> f64 {
        self.seconds()
    }
    fn press_square(
        &mut self,
        s: Square,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        let square = self.board.orient(s);
        self.press(
            square.rank() as usize,
            1 << square.file() as u8,
            seconds,
            stop,
        )
    }
    fn press_promotion(&mut self, role: Role, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let (row, key) = if self.board.model.trainer() {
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
        let now = self.cycles();
        let [rank, file] = self.board.leds.each_mut().map(|led| {
            let duty = led.look(now);
            (0..8).find(|&n| duty.lit(0, n, 0.005))
        });
        let square = rank
            .zip(file)
            .map(|(r, f)| self.board.orient(Square::new(8 * r + f)));
        let lcd = self.board.lcd.look(now);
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
        if self.board.model.trainer() {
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
        self.run(seconds, stop)
    }
    fn seconds(&self) -> f64 {
        self.seconds()
    }
}
impl Hands for Machine {
    fn play(&mut self, position: &Chess, m: Move, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        pressure::play(self, position, m, stop)
    }
    fn go(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.board.rotated = matches!(self.board.model, Model::Centurion | Model::Cougar);
        self.press(
            8,
            if self.board.model.trainer() { 2 } else { 128 },
            1.,
            stop,
        )
    }
    fn answer_within(
        &mut self,
        position: &Chess,
        longest: f64,
        stop: &dyn Fn() -> bool,
    ) -> Option<Shown> {
        pressure::answer(self, position, longest, stop)
    }
}
#[derive(Clone, Debug)]
pub struct Gk2000 {
    fresh: Machine,
    level: Square,
    follower: Follower<Machine>,
}
impl Gk2000 {
    pub fn new(model: Model, rom: &[u8], level: &str) -> Self {
        Self {
            fresh: model.machine(rom),
            level: level
                .trim()
                .to_ascii_lowercase()
                .parse()
                .unwrap_or_else(|_| model.default_level()),
            follower: Follower::default(),
        }
    }
    pub fn find_within(
        &mut self,
        position: &Chess,
        history: &[Chess],
        longest: f64,
        stop: &dyn Fn() -> bool,
    ) -> Option<Move> {
        self.follower.find(
            || {
                let mut m = self.fresh.clone();
                m.start(self.level, stop)?;
                Ok(m)
            },
            position,
            history,
            longest,
            stop,
        )
    }
    pub fn find(
        &mut self,
        position: &Chess,
        history: &[Chess],
        stop: &dyn Fn() -> bool,
    ) -> Option<Move> {
        self.find_within(position, history, crate::follow::LONGEST, stop)
    }
}
impl Engine for Gk2000 {
    fn name(&self) -> &str {
        self.fresh.board.model.name()
    }
    fn set_option(&mut self, name: &str, value: &str) {
        if !self.follower.set_option(name, value)
            && name.eq_ignore_ascii_case("level")
            && let Ok(level) = value.trim().to_ascii_lowercase().parse::<Square>()
            && level != self.level
        {
            self.level = level;
            self.follower.clear()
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

/// Enter a short position on the real keys, underpromote and move that knight.
/// This also checks that the machine took the selected piece.
#[test]
fn underpromote_and_move_the_knight() -> Result<(), Halt> {
    use shakmaty::{CastlingMode, Position, fen::Fen, uci::UciMove};
    let Some(dir) = std::env::var_os("FEMTOCHESS_ROMS")
        .map(std::path::PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME").map(|h| {
                std::path::PathBuf::from(h).join(".local/share/femtochess/sd/engines/retro")
            })
        })
    else {
        return Ok(());
    };
    let path = dir.join("gk2000.zip");
    if !path.exists() {
        return Ok(());
    }
    let rom = crate::rom::load_set(&std::fs::read(path).expect("read archive"), "gk2000")
        .expect("valid GK 2000 ROM");
    let mut machine = Model::Gk2000.machine(&rom);
    let stop = || false;
    machine.start(Square::A1, &stop)?;

    // Position, Enter, Enter clears the board. Select piece and colour for
    // each square, then White and Clear to resume play.
    for key in [2, 128, 128] {
        machine.press(8, key, 1., &stop)?;
    }
    for (colour, piece, square) in [
        (128, 32, Square::H8),
        (64, 1, Square::A7),
        (64, 32, Square::H1),
    ] {
        machine.press(9, piece, 1., &stop)?;
        machine.press(9, colour, 1., &stop)?;
        machine.press_square(square, 1., &stop)?;
    }
    machine.press(9, 64, 1., &stop)?;
    machine.press(8, 64, 1., &stop)?;

    let mut position: Chess = "7k/P7/8/8/8/8/8/7K w - - 0 1"
        .parse::<Fen>()
        .expect("valid FEN")
        .into_position(CastlingMode::Standard)
        .expect("legal position");
    for text in ["a7a8n", "a8b6"] {
        let mv = text
            .parse::<UciMove>()
            .expect("valid UCI")
            .to_move(&position)
            .expect("legal move");
        machine.play(&position, mv, &stop)?;
        position.play_unchecked(mv);
        let reply = machine
            .answer_within(&position, 15., &stop)
            .expect("reply from the GK 2000");
        assert!(position.is_legal(reply.m));
        position.play_unchecked(reply.m);
    }
    Ok(())
}
