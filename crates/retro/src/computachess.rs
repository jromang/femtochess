//! CXG Sensor Computachess. Wiring after MAME newcrest/computachess.cpp
//! (BSD-3-Clause, copyright hap, thanks to Sean Riddle). Play follows Sandro
//! Ronco's interface. Both revisions promote only to a queen.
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

#[derive(Clone)]
struct Io {
    buttons: Buttons,
    leds: Matrix<16>,
    keys: u8,
    mux: u8,
    rows: u8,
    now: u64,
}
impl Io {
    fn display(&mut self) {
        self.leds.set(self.now, self.rows.into(), self.mux.into());
    }
}
impl Bus for Io {
    fn write_r(&mut self, port: u8, value: u8) {
        let shift = match port {
            2 => 0,
            3 => 4,
            _ => return,
        };
        self.mux = (self.mux & !(15 << shift)) | ((value & 15) << shift);
        self.display();
    }
    fn read_d(&mut self) -> u16 {
        let mut data = if self.mux & self.keys != 0 { 0x80 } else { 0 };
        for i in 0..8 {
            if self.mux & (1 << i) != 0 {
                data |= u16::from(self.buttons.file(i ^ 7)) << 8;
            }
        }
        !data
    }
    fn write_d(&mut self, value: u16) {
        self.rows = (!value >> 2) as u8 & 3;
        self.display();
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
    early: bool,
}
pub(crate) fn engine(set: &str, rom: &[u8]) -> Option<Box<dyn femtochess_engines::Engine>> {
    let io = Io {
        buttons: Buttons::default(),
        leds: Matrix::new(8),
        keys: 0,
        mux: 0,
        rows: 0,
        now: 0,
    };
    opponent::engine(
        set,
        Machine {
            core: Core::new(Part::Cmos, hmcs::image(rom), io, 400_000),
            early: set == "scpchessa",
        },
    )
}
impl Machine {
    fn key(&mut self, bit: u8, time: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.core.board.keys = bit;
        self.core.run(time * 2.0 / 3.0, stop)?;
        self.core.board.keys = 0;
        self.core.run(time / 3.0, stop)
    }
}
impl Program for Machine {
    fn start(&mut self, level: &str, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.core.run(1.0, stop)?;
        let max = if self.early { 8 } else { 16 };
        let level = level.parse::<usize>().unwrap_or(1);
        if !(2..=max).contains(&level) {
            return Ok(());
        }
        for _ in 0..max {
            self.key(0x80, 0.6, stop)?;
            self.look();
            self.core.run(0.1, stop)?;
            let d = self.core.board.leds.look(self.core.cycles());
            let lit = (0..8).filter(|&i| d.lit(1, i, 0.01)).count()
                + if self.early {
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
            .press(sq, self.core.cycles(), 15_000);
        self.core.run(s, stop)
    }
    fn press_promotion(&mut self, _: Role, _: &dyn Fn() -> bool) -> Result<(), Halt> {
        Ok(())
    }
    fn follows_extra_pieces(&self) -> bool {
        false
    }
    fn look(&mut self) -> (Option<Square>, Option<Role>) {
        let d = self.core.board.leds.look(self.core.cycles());
        let coord = |row| (0..8).find(|&col| d.lit(row, col, 0.01)).map(|i| 7 - i);
        (
            coord(0).zip(coord(1)).map(|(f, r)| Square::new(r * 8 + f)),
            None,
        )
    }
}
impl Hands for Machine {
    fn play(&mut self, p: &Chess, m: Move, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        if m.promotion().is_some_and(|r| r != Role::Queen) {
            return Err(Halt::Crashed);
        }
        pressure::play(self, p, m, stop)
    }
    fn go(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.key(0x40, 1.0, stop)
    }
    fn answer_within(&mut self, p: &Chess, longest: f64, stop: &dyn Fn() -> bool) -> Option<Shown> {
        pressure::answer(self, p, longest, stop)
    }
}
