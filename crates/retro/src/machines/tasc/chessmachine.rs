//! Tasc ChessMachine DR. The ARM monitor on the disk supplies the supervisor
//! calls. FemtoChess takes the PC's place at its command and reply buffers.

use super::chesscard::{FIRST_DEPTH, depth, reply, squares};
use crate::cpu::arm::LoadedModule;
use crate::follow::{Clocked, FollowError, Halt, Hands, Shown};
use crate::models::Catalogued;
use crate::opponent::Program;
use crate::rom::{self, VerifiedSet};
use shakmaty::{Chess, Move};

models! {
    pub enum Model {
        King = "chessm31" | "cmking220" | "cmtking220",
        EarlyKing = "cmking05o" | "cmking05",
        King10 = "cmking10",
        King20 = "cmking20",
        King223 = "cmtking223",
        King250 = "cmtking250",
        King254 = "cmking254",
        Risc = "cmsrisc103" | "cmsrisc104",
        Montreux = "cmmontreux",
        Gideon17 = "cmgideon17",
        Gideon21 = "cmgideon21" | "cmgide21n",
        Gideon3 = "cmgideon30" | "cmgideon31",
        Rebel = "cmmrisc0" | "cmmrisc1",
        Rebel2 = "cmmrisc2",
    }
}

#[cfg(feature = "arm-jit")]
mod pages;

const HZ: u64 = 15_000_000;
const POLL: u64 = HZ / 1000;
const TICK: u64 = HZ / 100;

#[derive(Clone, Debug)]
pub struct Machine {
    #[cfg(feature = "arm-jit")]
    model: Model,
    arm: LoadedModule,
    depth: u8,
    clocks: u64,
}

impl Machine {
    pub fn new(model: Model, set: &VerifiedSet) -> Option<Self> {
        match Self::load(model, set) {
            Ok(machine) => Some(machine),
            Err(error) => {
                log::warn!("ChessMachine: {error}");
                None
            }
        }
    }

    fn load(model: Model, set: &VerifiedSet) -> Result<Self, Halt> {
        if Model::of_set(set.set()) != Some(model) {
            return Err(Halt::Refused);
        }
        let length = rom::set_files(set.set()).next().ok_or(Halt::Refused)?.size;
        let (monitor, image) = set.bytes().split_at_checked(length).ok_or(Halt::Refused)?;
        let arm = LoadedModule::new(monitor, image)?;
        Ok(Self {
            #[cfg(feature = "arm-jit")]
            model,
            arm,
            depth: FIRST_DEPTH,
            clocks: 0,
        })
    }

    fn advance(&mut self, clocks: u64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        if stop() {
            return Err(Halt::Stopped);
        }
        let before = self.clocks / TICK;
        let spent = self.arm.run(clocks.min(POLL) as u32)?;
        self.clocks += u64::from(spent);
        if self.clocks / TICK != before {
            self.arm.tick();
        }
        Ok(())
    }

    fn wait(
        &mut self,
        wanted: u8,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<Option<[u8; 3]>, Halt> {
        let end = self.seconds() + seconds;
        while self.seconds() < end {
            self.advance(POLL, stop)?;
            // The monitor also reports the line under consideration. Only
            // the final frame commits a move on the card's internal board.
            if let Some(message) = self.arm.receive()?
                && message.kind == wanted
            {
                return Ok(Some(message.data));
            }
        }
        Ok(None)
    }
}

impl Program for Machine {
    type Model = Model;
    type Level = u8;

    fn level(&self, text: &str) -> Option<u8> {
        depth(text)
    }

    fn first_level(&self) -> u8 {
        FIRST_DEPTH
    }

    fn wake(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        // Translate the search code in one batch while the monitor starts.
        #[cfg(feature = "arm-jit")]
        self.arm.seed_code(self.model.code());
        // Share the initial megabyte with the first saved positions.
        self.wait(0x1e, 1.0, stop)?.ok_or(Halt::Refused)?;
        self.arm.compact();
        Ok(())
    }

    fn begin(&mut self, level: u8, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        self.depth = level;
        self.arm.command(0x0c, &[])?;
        self.run(0.02, stop)
    }
}

impl Clocked for Machine {
    fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let end = self.clocks.saturating_add((seconds * HZ as f64) as u64);
        while self.clocks < end {
            self.advance(end - self.clocks, stop)?;
        }
        Ok(())
    }
    fn seconds(&self) -> f64 {
        self.clocks as f64 / HZ as f64
    }
}

impl Hands for Machine {
    fn compact(&mut self) {
        self.arm.compact();
    }

    fn play(&mut self, _: &Chess, m: Move, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        // The ARM monitor delivers the same square codes as the synchronous
        // ChessCard, already in the engine's byte order.
        let codes = squares(m, true).ok_or(Halt::Refused)?;
        self.arm.command(0x0a, &codes)?;
        match self.wait(8, 1., stop)? {
            None | Some([0, ..]) => Err(Halt::Refused),
            Some(_) => Ok(()),
        }
    }

    fn go(&mut self, _: &dyn Fn() -> bool) -> Result<(), Halt> {
        // Both colours use the same search command in answer_within.
        Ok(())
    }

    fn answer_within(
        &mut self,
        position: &Chess,
        longest: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<Shown, FollowError> {
        self.arm.command(0x0d, &[0, 0, self.depth, 0x80, 0, 0])?;
        let frame = self.wait(7, longest.min(crate::follow::MARGIN), stop)?;
        reply(position, true, frame, self.seconds())
    }
}
