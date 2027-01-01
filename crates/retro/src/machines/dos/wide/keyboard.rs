//! DOS programs that poll the BIOS keyboard while waiting for the player.

use super::{
    Chess, Color, FollowError, HZ, Halt, Model, Move, Piece, Position, Role, Square, Wide,
    board_reply, reach,
};

pub(in super::super) mod chessfiz;
pub(in super::super) mod edchess;
pub(in super::super) mod kchess;
pub(in super::super) mod nova;
pub(in super::super) mod now;
mod philidor;
pub(in super::super) mod power;
pub(in super::super) mod siberian;
pub(in super::super) mod world;
mod ychess;

pub(super) enum Game {
    ChessFiz(chessfiz::Game),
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
    matches!(model, Model::Sargon3 | Model::MyChess) || philidor::supports(model)
}

pub(super) fn profile(model: Model) -> Option<Game> {
    kchess::profile(model)
        .map(Game::KChess)
        .or_else(|| nova::profile(model).map(Game::Nova))
        .or_else(|| (model == Model::Now).then_some(Game::Now))
        .or_else(|| philidor::supports(model).then_some(Game::Philidor))
        .or_else(|| chessfiz::profile(model).map(Game::ChessFiz))
        .or_else(|| edchess::profile(model).map(Game::EdChess))
        .or_else(|| power::profile(model).map(Game::Power))
        .or_else(|| siberian::profile(model).map(Game::Siberian))
        .or_else(|| (model == Model::World).then_some(Game::World))
        .or_else(|| ychess::profile(model).map(Game::YChess))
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
        while pc.cycles() < end {
            let hit = pc.run((end - pc.cycles()).min(5 * HZ), Some(self.poll()), stop)?;
            let busy = match self {
                Self::ChessFiz(game) => game.busy(pc),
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
            if let Ok(m) = board_reply(position, |sq| self.piece(pc, sq, position.turn()))
                && ((hit && !busy) || ends_game(position, m))
            {
                return Ok(m);
            }
            if matches!(self, Self::Siberian(_))
                && !interrupted
                && pc.cycles() - start >= 5 * HZ
                && !pc.input_pending()
            {
                pc.key(0x39, 32, stop)?;
                interrupted = true;
            }
            // EdChess 2.30 blocks on every character. Even when a search
            // outlasts the slice, keep watching for its next DOS read.
            if !matches!(self, Self::EdChess(_)) {
                pc.run((HZ / 50).min(end.saturating_sub(pc.cycles())), None, stop)?;
            }
        }
        Err(FollowError::Silent)
    }
}
