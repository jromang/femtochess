use super::{Color, HZ, Halt, Model, Piece, Role, Square, Wide, reach};

pub(in super::super) struct Game {
    pub(super) poll: u32,
    board: usize,
    prompt: u16,
}

pub(super) fn profile(model: Model) -> Option<Game> {
    Some(match model {
        Model::YChess108 => Game {
            poll: 0x2a22,
            board: 0x25790,
            prompt: 0xf5a6,
        },
        Model::YChess109 => Game {
            poll: 0x2b8a,
            board: 0x25eb0,
            prompt: 0xf78e,
        },
        Model::YChess110 => Game {
            poll: 0x2b8a,
            board: 0x26740,
            prompt: 0xf7ee,
        },
        _ => return None,
    })
}

impl Game {
    pub(super) fn start(&self, pc: &mut Wide, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        // The splash screen also calls the BIOS keyboard routine.
        pc.run(6 * HZ, None, stop)?;
        reach(pc, self.poll, stop)?;
        // Alt-L opens Level. Disable randomisation and the book, select
        // three plies and enable Easy so the engine waits between turns.
        for (scan, key) in [(0x13, b'r'), (0x30, b'b'), (0x21, b'f'), (0x12, b'e')] {
            pc.key(0x26, 0, stop)?;
            pc.key(scan, key, stop)?;
            if key == b'f' {
                pc.key(0x04, b'3', stop)?;
            }
        }
        pc.run(HZ, None, stop)?;
        reach(pc, self.poll, stop)
    }

    pub(super) fn busy(&self, pc: &Wide) -> bool {
        // The keyboard loop can also run one frame higher, e.g. after a check.
        // Polls from the recursive search are below both prompt frames.
        pc.input_pending() || pc.stack_pointer() < self.prompt
    }

    pub(super) fn piece(&self, pc: &Wide, sq: Square) -> Option<Piece> {
        // The search has another copy that can hold a trial position.
        let index = 16 * usize::from(sq.rank()) + usize::from(sq.file());
        let code = *pc.ram().get(self.board + index)? as i8;
        let role = match code.unsigned_abs() {
            1 => Role::Pawn,
            2 => Role::Bishop,
            3 => Role::Knight,
            4 => Role::Rook,
            5 => Role::King,
            6 => Role::Queen,
            _ => return None,
        };
        Some(role.of(Color::from_white(code > 0)))
    }
}
