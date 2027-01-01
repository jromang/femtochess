use super::{Color, HZ, Halt, Model, Piece, Role, Square, Wide, prompt, reach};

const PROMPT: u16 = 0x3abc;

pub(in super::super) struct Game {
    pub(super) poll: u32,
    board: usize,
}

pub(super) fn profile(model: Model) -> Option<Game> {
    Some(match model {
        Model::ChessFiz14 => Game {
            poll: 0xdcd5,
            board: 0x2048e,
        },
        Model::ChessFiz16 => Game {
            poll: 0xddd0,
            board: 0x2056e,
        },
        _ => return None,
    })
}

pub(in super::super::super) fn command(
    pc: &mut Wide,
    keys: &str,
    stop: &dyn Fn() -> bool,
) -> Result<(), Halt> {
    // The Pascal input loop flushes type-ahead between characters.
    for key in keys.bytes() {
        pc.text(&[key]);
        pc.run(HZ / 50, None, stop)?;
    }
    pc.text(b"\r");
    Ok(())
}

impl Game {
    pub(super) fn start(&self, pc: &mut Wide, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        reach(pc, self.poll, stop)?;
        pc.text(b"\r");
        prompt(pc, self.poll, PROMPT, stop)?;
        command(pc, "st", stop)?;
        pc.run(HZ / 50, None, stop)?;
        command(pc, "2", stop)?;
        prompt(pc, self.poll, PROMPT, stop)
    }

    pub(super) fn busy(&self, pc: &Wide) -> bool {
        // The splash screen, depth dialogue and search share this BIOS poll.
        pc.input_pending() || pc.stack_pointer() != PROMPT
    }

    pub(super) fn piece(&self, pc: &Wide, sq: Square) -> Option<Piece> {
        // Signed words on a ten-file board with a border of sentinels.
        let index = 10 * usize::from(sq.rank()) + usize::from(sq.file());
        let code = *pc.ram().get(self.board + 2 * index)? as i8;
        let role = match code.unsigned_abs() {
            1 => Role::Pawn,
            2 => Role::Rook,
            3 => Role::Bishop,
            4 => Role::Knight,
            5 => Role::Queen,
            6 => Role::King,
            _ => return None,
        };
        Some(role.of(Color::from_white(code > 0)))
    }
}
