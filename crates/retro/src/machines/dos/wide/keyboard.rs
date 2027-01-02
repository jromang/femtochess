//! DOS programs that poll the BIOS keyboard while waiting for the player.

use super::super::castle_or_coordinates;
use super::{
    Chess, Color, FollowError, HZ, Halt, Machine, Model, Move, Piece, Position, Role, Square, Wide,
    board_reply, reach,
};

mod chessfiz;
mod classic;
mod edchess;
mod kchess;
mod nova;
mod now;
mod philidor;
mod power;
mod siberian;
mod world;
mod ychess;

pub(super) enum Game {
    ChessFiz(chessfiz::Game),
    Classic(classic::Game),
    EdChess(edchess::Game),
    KChess(kchess::Game),
    Nova(nova::Game),
    Now,
    Philidor,
    Power(power::Game),
    Siberian(siberian::Game),
    World,
    YChess(ychess::Game),
}

pub(super) fn uses_com(model: Model) -> bool {
    matches!(
        model,
        Model::Sargon3 | Model::MyChess | Model::Bluebush | Model::Cyrus | Model::Spoc
    ) || philidor::supports(model)
}

pub(super) fn profile(model: Model) -> Option<Game> {
    kchess::profile(model)
        .map(Game::KChess)
        .or_else(|| nova::profile(model).map(Game::Nova))
        .or_else(|| (model == Model::Now).then_some(Game::Now))
        .or_else(|| philidor::supports(model).then_some(Game::Philidor))
        .or_else(|| chessfiz::profile(model).map(Game::ChessFiz))
        .or_else(|| classic::profile(model).map(Game::Classic))
        .or_else(|| edchess::profile(model).map(Game::EdChess))
        .or_else(|| power::profile(model).map(Game::Power))
        .or_else(|| siberian::profile(model).map(Game::Siberian))
        .or_else(|| (model == Model::World).then_some(Game::World))
        .or_else(|| ychess::profile(model).map(Game::YChess))
}

// The same profile supplies the prompt, menu, move entry and board reader.
// A program with no such profile must use its own PC input path.
impl Machine {
    pub(in super::super) fn keyboard_white(&mut self, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let game = profile(self.model).ok_or(Halt::Refused)?;
        let pc = self.wide()?;
        match game {
            Game::ChessFiz(_) => chessfiz::command(pc, "sp", stop)?,
            Game::Classic(game) => game.white(pc, stop)?,
            Game::EdChess(_) => pc.text(b"p"),
            Game::KChess(_) => kchess::search(pc, stop)?,
            Game::Nova(_) => nova::white(pc, stop)?,
            Game::Now => pc.text(b"s\r"),
            Game::Philidor => pc.key(0x3e, 0, stop)?, // Menu 1, F4 selects White.
            Game::Power(game) => game.search(pc, stop)?,
            Game::Siberian(_) => siberian::search(pc, stop)?,
            Game::World => world::white(pc, stop)?,
            Game::YChess(_) => pc.key(0x19, b'p', stop)?,
        }
        Ok(())
    }

    pub(in super::super) fn keyboard_input(
        &mut self,
        position: &Chess,
        m: Move,
        from: Square,
        to: Square,
        keys: &str,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        match profile(self.model).ok_or(Halt::Refused)? {
            Game::ChessFiz(_) => chessfiz::command(self.wide()?, keys, stop)?,
            Game::Classic(game) => game.play(self.wide()?, position, from, to, stop)?,
            Game::EdChess(_) => {
                edchess::play(self.wide()?, position, castle_or_coordinates(m, keys));
            }
            Game::KChess(_) => kchess::play(self.wide()?, keys, stop)?,
            Game::Nova(_) => nova::play(self.wide()?, from, to, stop)?,
            Game::Now => now::play(self.wide()?, keys, m.is_promotion()),
            Game::Philidor => self.enter_coordinates(keys)?,
            Game::Power(game) => game.play(self.wide()?, from, to, stop)?,
            Game::Siberian(_) | Game::YChess(_) => self.wide()?.text(keys.as_bytes()),
            Game::World => world::play(self.wide()?, position.turn(), from, to, stop)?,
        }
        Ok(())
    }
}

fn prompt(pc: &mut Wide, poll: u32, stack: u16, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
    let start = pc.cycles();
    while pc.cycles() - start < 12 * HZ {
        reach(pc, poll, stop)?;
        if !pc.input_pending() && pc.stack_pointer() == stack {
            return Ok(());
        }
        pc.run(HZ / 100, None, stop)?;
    }
    Err(Halt::Refused)
}

pub(super) fn numbered_piece(code: u8, side: u8) -> Option<Piece> {
    let role = Role::ALL.get(usize::from(code.checked_sub(1)?))?;
    Some(role.of(match side {
        0 => Color::White,
        1 => Color::Black,
        _ => return None,
    }))
}

// Mate can open a dialogue or end the game before the ordinary keyboard prompt.
pub(super) fn ends_game(position: &Chess, m: Move) -> bool {
    let mut after = position.clone();
    after.play_unchecked(m);
    after.is_game_over()
}

impl Game {
    pub(super) fn poll(&self) -> u32 {
        match self {
            Self::ChessFiz(game) => game.poll,
            Self::Classic(game) => game.poll(),
            Self::EdChess(game) => game.poll,
            Self::KChess(game) => game.poll,
            Self::Nova(game) => game.poll,
            Self::Now => now::POLL,
            Self::Philidor => philidor::POLL,
            Self::Power(game) => game.poll,
            Self::Siberian(game) => game.poll,
            Self::World => world::POLL,
            Self::YChess(game) => game.poll,
        }
    }

    pub(super) fn start(&self, pc: &mut Wide, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        match self {
            Self::ChessFiz(game) => game.start(pc, stop),
            Self::Classic(game) => game.start(pc, stop),
            Self::EdChess(game) => game.start(pc, stop),
            Self::KChess(game) => game.start(pc, stop),
            Self::Nova(game) => game.start(pc, stop),
            Self::Now => now::start(pc, stop),
            Self::Philidor => philidor::start(pc, stop),
            Self::Power(game) => game.start(pc, stop),
            Self::Siberian(game) => game.start(pc, stop),
            Self::World => world::start(pc, stop),
            Self::YChess(game) => game.start(pc, stop),
        }
    }

    fn piece(&self, pc: &Wide, sq: Square, engine: Color) -> Option<Piece> {
        match self {
            Self::ChessFiz(game) => game.piece(pc, sq),
            Self::Classic(game) => game.piece(pc, sq, engine),
            Self::EdChess(game) => game.piece(pc, sq),
            Self::KChess(game) => game.piece(pc, sq),
            Self::Nova(game) => game.piece(pc, sq),
            Self::Now => now::piece(pc, sq),
            Self::Philidor => philidor::piece(pc, sq),
            Self::Power(game) => game.piece(pc, sq),
            Self::Siberian(game) => game.piece(pc, sq),
            Self::World => world::piece(pc, sq, engine),
            Self::YChess(game) => game.piece(pc, sq),
        }
    }

    pub(super) fn reply(
        &self,
        pc: &mut Wide,
        position: &Chess,
        end: u64,
        stop: &dyn Fn() -> bool,
    ) -> Result<Move, FollowError> {
        let start = pc.cycles();
        let mut interrupted = false;
        let slice = if matches!(self, Self::Classic(classic::Game::Mirage)) {
            7 * HZ
        } else {
            5 * HZ
        };
        let delay = match self {
            Self::Classic(classic::Game::Gandalf) => 6 * HZ,
            Self::Classic(classic::Game::Diep) => 10 * HZ,
            _ => slice,
        };
        while pc.cycles() < end {
            let hit = match pc.run((end - pc.cycles()).min(slice), Some(self.poll()), stop) {
                Err(Halt::Refused) if matches!(self, Self::Classic(classic::Game::Spoc)) => {
                    let m = board_reply(position, |sq| self.piece(pc, sq, position.turn()))?;
                    return if ends_game(position, m) {
                        Ok(m)
                    } else {
                        Err(Halt::Refused.into())
                    };
                }
                other => other?,
            };
            let busy = match self {
                Self::ChessFiz(game) => game.busy(pc),
                Self::Classic(game) => game.busy(pc),
                Self::EdChess(_) if pc.input_pending() => continue,
                Self::EdChess(_) => false,
                Self::KChess(_) => kchess::busy(pc),
                Self::Nova(_) => pc.input_pending() || pc.stack_pointer() != 0x3fe8,
                Self::Now => now::busy(pc),
                Self::Philidor => philidor::busy(pc),
                Self::Power(game) => game.busy(pc),
                Self::Siberian(game) => game.busy(pc),
                Self::World => world::busy(pc),
                Self::YChess(game) => game.busy(pc),
            };
            let ready = hit || matches!(self, Self::Classic(game) if game.has_display_copy());
            if (hit || !matches!(self, Self::Classic(classic::Game::Virtua)))
                && let Ok(m) = board_reply(position, |sq| self.piece(pc, sq, position.turn()))
                && ((ready && !busy) || ends_game(position, m))
            {
                return Ok(m);
            }
            if !interrupted && pc.cycles() - start >= delay && !pc.input_pending() {
                match self {
                    Self::Siberian(_) => pc.key(0x39, 32, stop)?,
                    Self::Classic(game) => game.force(pc, stop)?,
                    _ => {}
                }
                interrupted = true;
            }
            // KnightStalker consumes a coordinate one character per poll.
            if hit
                && matches!(self, Self::Classic(classic::Game::KnightStalker))
                && pc.input_pending()
            {
                continue;
            }
            // Do not advance past a blocking DOS read between characters.
            if !matches!(
                self,
                Self::EdChess(_) | Self::Classic(classic::Game::Bluebush)
            ) {
                pc.run((HZ / 50).min(end.saturating_sub(pc.cycles())), None, stop)?;
            }
        }
        Err(FollowError::Silent)
    }
}
