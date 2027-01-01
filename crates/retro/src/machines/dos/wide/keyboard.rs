//! DOS programs that poll the BIOS keyboard from both the main loop and search.

use super::{
    Chess, Color, FollowError, HZ, Halt, Model, Move, Piece, Position, Role, Square, Wide,
    board_reply, reach,
};

pub(in super::super) mod kchess;
pub(in super::super) mod power;
pub(in super::super) mod siberian;
mod ychess;

pub(super) enum Game {
    KChess(kchess::Game),
    Power(power::Game),
    Siberian(siberian::Game),
    YChess(ychess::Game),
}

pub(super) fn profile(model: Model) -> Option<Game> {
    kchess::profile(model)
        .map(Game::KChess)
        .or_else(|| power::profile(model).map(Game::Power))
        .or_else(|| siberian::profile(model).map(Game::Siberian))
        .or_else(|| ychess::profile(model).map(Game::YChess))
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
            Self::KChess(game) => game.poll,
            Self::Power(game) => game.poll,
            Self::Siberian(game) => game.poll,
            Self::YChess(game) => game.poll,
        }
    }

    pub(super) fn start(&self, pc: &mut Wide, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        match self {
            Self::KChess(game) => game.start(pc, stop),
            Self::Power(game) => game.start(pc, stop),
            Self::Siberian(game) => game.start(pc, stop),
            Self::YChess(game) => game.start(pc, stop),
        }
    }

    fn piece(&self, pc: &Wide, sq: Square) -> Option<Piece> {
        match self {
            Self::KChess(game) => game.piece(pc, sq),
            Self::Power(game) => game.piece(pc, sq),
            Self::Siberian(game) => game.piece(pc, sq),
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
                Self::KChess(_) => kchess::busy(pc),
                Self::Power(game) => game.busy(pc),
                Self::Siberian(game) => game.busy(pc),
                Self::YChess(game) => game.busy(pc),
            };
            if let Ok(m) = board_reply(position, |sq| self.piece(pc, sq))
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
            pc.run((HZ / 50).min(end.saturating_sub(pc.cycles())), None, stop)?;
        }
        Err(FollowError::Silent)
    }
}
