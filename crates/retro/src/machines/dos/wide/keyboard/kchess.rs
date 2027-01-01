use super::{HZ, Halt, Model, Piece, Square, Wide, numbered_piece, reach};

pub(in super::super) struct Game {
    model: Model,
    pub(super) poll: u32,
    board: usize,
}

pub(super) fn profile(model: Model) -> Option<Game> {
    Some(match model {
        Model::KChess12 => Game {
            model,
            poll: 0x25a8a,
            board: 0x3c280,
        },
        Model::KChess15 => Game {
            model,
            poll: 0x2672a,
            board: 0x3cfde,
        },
        Model::KChess20 => Game {
            model,
            poll: 0x2859a,
            board: 0x3f052,
        },
        Model::KChess22 => Game {
            model,
            poll: 0x27c2a,
            board: 0x413e8,
        },
        _ => return None,
    })
}

impl Game {
    pub(super) fn start(&self, pc: &mut Wide, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        reach(pc, self.poll, stop)?;
        if self.model == Model::KChess22 {
            // Acknowledge the shareware reminder at the first prompt.
            pc.key(0x1c, 13, stop)?;
            pc.run(HZ / 2, None, stop)?;
            reach(pc, self.poll, stop)?;
        }
        // F10, Game > Options. The first menu differs between editions.
        pc.key(0x44, 0, stop)?;
        pc.key(0x4d, 0, stop)?;
        if matches!(self.model, Model::KChess12 | Model::KChess15) {
            pc.key(0x4d, 0, stop)?;
        }
        pc.key(0x50, 0, stop)?;
        pc.text(b"o");
        // One second per turn, with Think ahead off so the board stays
        // at the played position while the player considers a move.
        pc.key(0x0f, 9, stop)?;
        pc.text(b"1");
        pc.key(0x0f, 9, stop)?;
        for _ in 0..4 {
            pc.key(0x50, 0, stop)?;
        }
        pc.key(0x39, 32, stop)?;
        pc.key(0x1c, 13, stop)?;
        pc.run(HZ / 2, None, stop)?;
        reach(pc, self.poll, stop)
    }

    pub(super) fn piece(&self, pc: &Wide, sq: Square) -> Option<Piece> {
        let index = 16 * usize::from(sq.rank()) + usize::from(sq.file());
        let &[role, side] = pc.ram().get(self.board + 3 * index..)?.first_chunk()?;
        // K-Chess numbers the roles in reverse, starting with the king.
        numbered_piece(7_u8.checked_sub(role)?, side)
    }
}

pub(super) fn busy(pc: &Wide) -> bool {
    // The search calls the same keyboard routine with trial moves on the board.
    pc.input_pending() || pc.stack_pointer() != 0x3fb2
}

pub(in super::super::super) fn search(pc: &mut Wide, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
    pc.key(0x44, 0, stop)?;
    pc.text(b"mc");
    Ok(())
}

pub(in super::super::super) fn play(
    pc: &mut Wide,
    keys: &str,
    stop: &dyn Fn() -> bool,
) -> Result<(), Halt> {
    pc.text(keys.as_bytes());
    pc.key(0x1c, 13, stop)
}
