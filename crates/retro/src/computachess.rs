//! HMCS40 pressure boards. Wiring after MAME's newcrest/computachess,
//! newcrest/computachess2 and saitek/electrio (BSD-3-Clause, hap).
//! Key sequences follow Sandro Ronco's chessengine interfaces.
use crate::{
    board::Buttons,
    cpu::hmcs40::{Bus, Part},
    follow::{Clocked, Halt, Hands, Shown},
    hmcs::{self, Core},
    leds::Matrix,
    opponent::{self, Program},
    pressure::{self, PressureBoard},
};
use shakmaty::{Chess, Move, Role, Square};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Model {
    Sensor,
    Early,
    II,
    Trio,
    Mk12,
}

impl Model {
    pub(crate) fn of_set(set: &str) -> Option<Self> {
        Some(match set {
            "scpchess" => Model::Sensor,
            "scpchessa" => Model::Early,
            "cpchess2" => Model::II,
            "electrio" => Model::Trio,
            "mk12" => Model::Mk12,
            _ => return None,
        })
    }

    fn hardware(self) -> (Part, u64) {
        match self {
            Self::Sensor | Self::Early => (Part::Cmos, 400_000),
            Self::II => (Part::Hd44840, 650_000),
            Self::Trio | Self::Mk12 => (Part::Hd44868, 600_000),
        }
    }

    fn scisys(self) -> bool {
        matches!(self, Self::Trio | Self::Mk12)
    }
}

#[derive(Clone)]
struct Io {
    model: Model,
    buttons: Buttons,
    leds: Matrix<16>,
    keys: [u8; 2],
    mux: u8,
    rows: u8,
    now: u64,
}
impl Io {
    fn key_lines(&self) -> u8 {
        u8::from(self.keys[0] & self.mux == 0) | (u8::from(self.keys[1] & self.mux == 0) << 1)
    }
    fn display(&mut self) {
        self.leds.set(self.now, self.rows.into(), self.mux.into());
    }
}
impl Bus for Io {
    fn write_r(&mut self, port: u8, value: u8) {
        let shift = match (self.model.scisys(), port) {
            (true, 0) | (false, 2) => 0,
            (true, 1) | (false, 3) => 4,
            _ => return,
        };
        let value = if self.model == Model::Sensor || self.model == Model::Early {
            value
        } else {
            !value
        };
        self.mux = (self.mux & !(15 << shift)) | ((value & 15) << shift);
        if !self.model.scisys() {
            self.display();
        }
    }
    fn read_r(&mut self, port: u8) -> u8 {
        if !self.model.scisys() {
            return 15;
        }
        match port {
            2 | 3 => {
                let mut ranks = 0u8;
                for i in 0..8 {
                    if self.mux & (1 << i) != 0 {
                        ranks |= self.buttons.file(i).reverse_bits();
                    }
                }
                (!ranks >> (4 * (port - 2))) & 15
            }
            4 => {
                let straps = if self.model == Model::Trio {
                    0x08
                } else {
                    0x0c
                };
                straps | self.key_lines()
            }
            _ => 15,
        }
    }
    fn read_d(&mut self) -> u16 {
        if self.model.scisys() {
            return u16::MAX;
        }
        let mut data = u16::from(!self.key_lines() & 3) << 6;
        for i in 0..8 {
            if self.mux & (1 << i) != 0 {
                data |= u16::from(self.buttons.file(i ^ 7)) << 8;
            }
        }
        !data
    }
    fn write_d(&mut self, value: u16) {
        if self.model.scisys() {
            self.leds.set(self.now, 1, u32::from(!value));
        } else {
            self.rows = (!value >> 2) as u8 & 3;
            self.display();
        }
    }
}
impl hmcs::Board for Io {
    fn set_now(&mut self, now: u64) {
        self.now = now;
    }
    fn next_event(&self) -> u64 {
        self.buttons.next_event()
    }
    fn service(&mut self, now: u64) {
        self.buttons.advance(now);
    }
}
#[derive(Clone)]
struct Machine {
    core: Core<Io>,
}
pub(crate) fn engine(
    model: Model,
    set: &str,
    rom: &[u8],
) -> Option<Box<dyn femtochess_engines::Engine>> {
    let (part, clock) = model.hardware();
    let io = Io {
        model,
        buttons: Buttons::default(),
        leds: Matrix::new(if model.scisys() { 16 } else { 8 }),
        keys: [0; 2],
        mux: 0,
        rows: 0,
        now: 0,
    };
    opponent::engine(
        set,
        Machine {
            core: Core::new(part, hmcs::image(rom), io, clock),
        },
    )
}
impl Machine {
    fn key(&mut self, row: usize, bit: u8, time: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.core.board.keys[row] = bit;
        let pressed = self.core.run(time * 2.0 / 3.0, stop);
        self.core.board.keys[row] = 0;
        pressed?;
        self.core.run(time / 3.0, stop)
    }
}
impl Program for Machine {
    fn start(&mut self, level: &str, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let model = self.core.board.model;
        let level = level.parse::<usize>().unwrap_or(1);
        // Let the power-on display test finish before the first key or
        // level change. During startup these ROMs overwrite their settings.
        if model.scisys() {
            self.core
                .run(if model == Model::Trio { 10.0 } else { 8.0 }, stop)?;
            // These ROMs store the zero-based chess level at nibble $18.
            if (1..=8).contains(&level) {
                self.core.cpu.set_ram(0x18, level as u8 - 1);
            }
            return Ok(());
        }
        self.core
            .run(if model == Model::II { 3.0 } else { 1.0 }, stop)?;
        let max = if model == Model::Sensor { 16 } else { 8 };
        if !(2..=max).contains(&level) {
            return Ok(());
        }
        for _ in 0..max {
            self.key(1, 0x80, 0.6, stop)?;
            self.look();
            self.core.run(0.1, stop)?;
            let d = self.core.board.leds.look(self.core.cycles());
            let lit = (0..8).filter(|&i| d.lit(1, i, 0.01)).count()
                + if model != Model::Sensor {
                    0
                } else {
                    (0..8).filter(|&i| d.lit(0, i, 0.01)).count()
                };
            if lit == level {
                return Ok(());
            }
        }
        Err(Halt::Crashed)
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
impl PressureBoard for Machine {
    fn seconds(&self) -> f64 {
        self.core.seconds()
    }
    fn run(&mut self, s: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.core.run(s, stop)
    }
    fn press_square(&mut self, sq: Square, s: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.core
            .board
            .buttons
            .press(sq, self.core.cycles(), self.core.cycles_in(0.15));
        self.core.run(s, stop)
    }
    fn promotion_before_target(&self) -> bool {
        self.core.board.model == Model::II
    }
    fn press_promotion(&mut self, role: Role, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        if self.core.board.model != Model::II {
            return Ok(());
        }
        let key = match role {
            Role::Rook => 8,
            Role::Bishop => 16,
            Role::Knight => 32,
            _ => return Ok(()),
        };
        self.key(0, key, 0.6, stop)
    }
    fn promotion_after(
        &mut self,
        to: Square,
        stop: &dyn Fn() -> bool,
    ) -> Result<Option<Role>, Halt> {
        if !self.core.board.model.scisys() {
            return Ok(None);
        }
        self.core.run(0.5, stop)?;
        let at = u8::from(to.file()) * 16 + u8::from(to.rank());
        Ok(Some(match self.core.cpu.ram(at) & 7 {
            2 => Role::Knight,
            3 => Role::Bishop,
            4 => Role::Rook,
            _ => Role::Queen,
        }))
    }
    fn follows_extra_pieces(&self) -> bool {
        false
    }
    fn look(&mut self) -> (Option<Square>, Option<Role>) {
        let d = self.core.board.leds.look(self.core.cycles());
        if self.core.board.model.scisys() {
            let file = (0..8).find(|&i| d.lit(0, 7 - i, 0.01));
            let rank = (0..8).find(|&i| d.lit(0, 8 + i, 0.01));
            return (file.zip(rank).map(|(f, r)| Square::new(r * 8 + f)), None);
        }
        let coord = |row| (0..8).find(|&col| d.lit(row, col, 0.01)).map(|i| 7 - i);
        (
            coord(0).zip(coord(1)).map(|(f, r)| Square::new(r * 8 + f)),
            None,
        )
    }
}
impl Hands for Machine {
    fn play(&mut self, p: &Chess, m: Move, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        if self.core.board.model != Model::II && m.promotion().is_some_and(|r| r != Role::Queen) {
            return Err(Halt::Crashed);
        }
        pressure::play(self, p, m, stop)
    }
    fn go(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        match self.core.board.model {
            Model::Trio | Model::Mk12 => self.key(0, 4, 1.0, stop),
            Model::II => self.key(1, 0x20, 1.0, stop),
            _ => self.key(1, 0x40, 1.0, stop),
        }
    }
    fn answer_within(&mut self, p: &Chess, longest: f64, stop: &dyn Fn() -> bool) -> Option<Shown> {
        pressure::answer(self, p, longest, stop)
    }
}
