//! Pressure boards which answer by moving the pieces themselves. Use the
//! final position, since the Chesster Phantom often clears its LCD before
//! the travelling magnet has even reached the piece.

mod drive65;
mod mirage;

use crate::cpu::{h8, run::m6502};
use crate::devices::board::Buttons;
use crate::devices::gantry::{Gantry, Layout};
use crate::follow::{Clocked, FollowError, Halt, Hands, Shown};
use crate::opponent::Program;
use crate::player::pressure::{self, PressureBoard};
use crate::player::steady::Steady;
use crate::rom::VerifiedSet;
use shakmaty::{Chess, Move, Position, Role, Square};

models! {
    pub enum Model {
        Grand = "grandmas",
        Phantom = "fphantom",
        Chesster = "cphantom",
        Mirage = "emirage",
    }
}

#[derive(Clone, Debug)]
struct Panel {
    gantry: Gantry,
    switches: Buttons,
    keys: u16,
}

impl Panel {
    fn new(layout: Layout, clock: u32) -> Self {
        Self {
            gantry: Gantry::new(layout, clock),
            switches: Buttons::default(),
            keys: 0,
        }
    }

    fn row(&self, rank: u8) -> u16 {
        if rank == 8 {
            self.keys
        } else {
            u16::from(self.switches.rank(rank))
        }
    }
}

#[derive(Clone, Debug)]
enum Processor {
    Mos(Box<m6502::Core<drive65::Wiring>>),
    Hitachi(Box<h8::Core<mirage::Wiring>>),
}

#[derive(Clone, Debug)]
pub struct Machine {
    model: Model,
    core: Processor,
}

impl Machine {
    pub fn new(model: Model, set: &VerifiedSet) -> Self {
        use drive65::{Circuit, Wiring};
        let mos = |circuit| Processor::Mos(Box::new(Wiring::core(circuit, set)));
        let core = match model {
            Model::Mirage => Processor::Hitachi(Box::new(mirage::core(set))),
            Model::Grand => mos(Circuit::Grand),
            Model::Phantom => mos(Circuit::Phantom),
            Model::Chesster => mos(Circuit::Chesster {
                second: 0,
                sample: 512,
            }),
        };
        Self { model, core }
    }

    /// Pieces left by the travelling magnet, independent of the pressure switches.
    pub fn board(&self) -> &shakmaty::Board {
        match &self.core {
            Processor::Mos(core) => core.io().panel.gantry.board(),
            Processor::Hitachi(core) => core.board.panel.gantry.board(),
        }
    }

    fn panel(&mut self) -> &mut Panel {
        match &mut self.core {
            Processor::Mos(core) => &mut core.io_mut().panel,
            Processor::Hitachi(core) => &mut core.board.panel,
        }
    }

    fn press(&mut self, keys: u16, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.panel().keys = keys;
        let pressed = self.run(0.35, stop);
        self.panel().keys = 0;
        pressed?;
        self.run(0.35, stop)
    }

    fn reply(&mut self, position: &Chess) -> Option<Move> {
        let g = &self.panel().gantry;
        if !g.settled() || g.board() == position.board() {
            return None;
        }
        position.legal_moves().into_iter().find(|&m| {
            let mut after = position.clone();
            after.play_unchecked(m);
            if m.promotion() == Some(Role::Queen) {
                let mut board = after.board().clone();
                board.set_piece_at(m.to(), Role::Pawn.of(position.turn()));
                if &board == g.board() {
                    return true;
                }
            }
            after.board() == g.board()
        })
    }
}

impl Clocked for Machine {
    fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        match &mut self.core {
            Processor::Mos(core) => {
                let cycles = (seconds * f64::from(core.io().clock())) as u64;
                m6502::run(core, cycles, stop)
            }
            Processor::Hitachi(core) => mirage::run(core, seconds, stop),
        }
    }

    fn seconds(&self) -> f64 {
        match &self.core {
            Processor::Mos(core) => core.cycles() as f64 / f64::from(core.io().clock()),
            Processor::Hitachi(core) => core.seconds(),
        }
    }
}

impl PressureBoard for Machine {
    fn press_square(
        &mut self,
        square: Square,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        let cycles = match &self.core {
            Processor::Mos(core) => core.io().clock(),
            Processor::Hitachi(_) => mirage::CLOCK,
        };
        self.panel()
            .switches
            .press(square, 0, (f64::from(cycles) * seconds / 3.0) as u64);
        let pressed = self.run(seconds / 3.0, stop);
        self.panel().switches.let_go();
        pressed?;
        self.run(2.0 * seconds / 3.0, stop)
    }

    fn press_promotion(&mut self, role: Role, _: &dyn Fn() -> bool) -> Result<(), Halt> {
        if role == Role::Queen {
            Ok(())
        } else {
            Err(Halt::Refused)
        }
    }

    fn look(&mut self) -> (Option<Square>, Option<Role>) {
        // The reply comes from the pickup, independent of the keypad display.
        (None, None)
    }
}

impl Hands for Machine {
    fn play(&mut self, position: &Chess, m: Move, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        if m.promotion().is_some_and(|role| role != Role::Queen) {
            return Err(Halt::Refused);
        }
        let mut after = position.clone();
        after.play_unchecked(m);
        self.panel().gantry.place(after.board());
        pressure::play(self, position, m, stop)?;
        if self.model == Model::Chesster {
            // Clear dismisses the spoken prompt on moves outside the book.
            self.run(2.0, stop)?;
            self.press(128, stop)?;
        }
        Ok(())
    }

    fn go(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let key = match self.model {
            Model::Grand | Model::Mirage => 4,
            Model::Phantom => 32,
            Model::Chesster => 64,
        };
        self.press(key, stop)
    }

    fn answer_within(
        &mut self,
        position: &Chess,
        longest: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<Shown, FollowError> {
        let start = self.seconds();
        let mut steady = Steady::new(2, start);
        // These machines play at the power-on level. Use the normal
        // completion margin to bound a jam even in an untimed game.
        while self.seconds() - start < longest.min(crate::follow::MARGIN) {
            self.run(pressure::LOOK, stop)?;
            if let Some((m, at)) = steady.look(self.reply(position), self.seconds()) {
                if m.is_promotion() {
                    let mut after = position.clone();
                    after.play_unchecked(m);
                    self.panel().gantry.place(after.board());
                }
                return Ok(Shown { m, at });
            }
        }
        Err(FollowError::Silent)
    }
}

impl Program for Machine {
    type Model = Model;
    type Level = ();

    fn level(&self, text: &str) -> Option<()> {
        (text.trim() == "default").then_some(())
    }

    fn first_level(&self) {}

    fn begin(&mut self, (): (), stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        // Power-on homes both motors before scanning the starting position.
        self.run(
            match self.model {
                Model::Chesster | Model::Phantom => 9.0,
                Model::Grand | Model::Mirage => 3.0,
            },
            stop,
        )?;
        for _ in 0..120 {
            self.run(0.5, stop)?;
            if self.panel().gantry.settled() {
                self.run(1.0, stop)?;
                if self.panel().gantry.settled() {
                    return Ok(());
                }
            }
        }
        Err(Halt::Refused)
    }
}
