use super::{Chess, Color, HZ, Halt, Model, Piece, Position, Role, Square, Wide};

pub(in super::super) struct Game {
    pub(super) poll: u32,
    board: usize,
}

pub(super) fn profile(model: Model) -> Option<Game> {
    Some(match model {
        Model::EdChess202 => Game {
            poll: 0x6553,
            board: 0x1e974,
        },
        Model::EdChess230 => Game {
            poll: 0xa0f9,
            board: 0x1fb98,
        },
        Model::EdChess3 => Game {
            poll: 0x97e5,
            board: 0x28f4a,
        },
        _ => return None,
    })
}

impl Game {
    pub(super) fn start(&self, pc: &mut Wide, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        // Config > Difficulty accepts five seconds as the minimum.
        // Disable Think Ahead, then open the Play menu for either side.
        pc.text(b"\rcd5\rtqp");
        let end = pc.cycles().saturating_add(32 * HZ);
        while pc.cycles() < end && pc.run(end - pc.cycles(), Some(self.poll), stop)? {
            if !pc.input_pending() {
                return Ok(());
            }
        }
        Err(Halt::Refused)
    }

    pub(super) fn piece(&self, pc: &Wide, sq: Square) -> Option<Piece> {
        // The twelve-file board stores piece and colour in separate words.
        let index = 12 * usize::from(sq.rank()) + usize::from(sq.file());
        let at = self.board + 8 * index;
        let role = match *pc.ram().get(at)? {
            1 => Role::King,
            2 => Role::Queen,
            3 => Role::Rook,
            4 => Role::Bishop,
            5 => Role::Knight,
            6 => Role::Pawn,
            _ => return None,
        };
        Some(role.of(match *pc.ram().get(at + 2)? {
            0 => Color::White,
            1 => Color::Black,
            _ => return None,
        }))
    }
}

pub(in super::super::super) fn play(pc: &mut Wide, position: &Chess, keys: &str) {
    // Both sides start at the Play menu. Move stays active after each reply.
    if position.fullmoves().get() == 1 {
        pc.text(b"m");
    }
    pc.text(keys.as_bytes());
    pc.text(b"\r");
}
