use super::{HZ, Halt, Model, Piece, Square, Wide, numbered_piece, reach};

pub(in super::super) struct Game {
    pub(super) poll: u32,
    board: usize,
    stack: u16,
}

pub(super) fn profile(model: Model) -> Option<Game> {
    Some(match model {
        Model::Siberian106 => Game {
            poll: 0xea51,
            board: 0x2a4a0,
            stack: 0xebca,
        },
        Model::Siberian201 => Game {
            poll: 0xefb1,
            board: 0x2aad2,
            stack: 0xebd2,
        },
        Model::Siberian215 => Game {
            poll: 0xfe05,
            board: 0x235b4,
            stack: 0xedf0,
        },
        _ => return None,
    })
}

impl Game {
    pub(super) fn start(&self, pc: &mut Wide, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        reach(pc, self.poll, stop)?;
        pc.key(0x1c, 13, stop)?;
        pc.run(HZ, None, stop)?;
        // Alt-Y enables Easy mode. Alt-Z disables random play.
        pc.key(0x15, 0, stop)?;
        pc.key(0x2c, 0, stop)?;
        // The shortest preset is 60 moves in five minutes. Space asks
        // for the best move if a single search consumes the whole average.
        for scan in [0x44, 0x4d, 0x4d, 0x4d] {
            pc.key(scan, 0, stop)?;
        }
        pc.key(0x1c, 13, stop)?;
        pc.key(1, 27, stop)?;
        pc.run(HZ, None, stop)?;
        reach(pc, self.poll, stop)
    }

    pub(super) fn busy(&self, pc: &Wide) -> bool {
        pc.input_pending() || pc.stack_pointer() != self.stack
    }

    pub(super) fn piece(&self, pc: &Wide, sq: Square) -> Option<Piece> {
        let index = self.board + 16 * usize::from(sq.rank()) + usize::from(sq.file());
        numbered_piece(*pc.ram().get(index)?, *pc.ram().get(index + 128)?)
    }
}

pub(in super::super::super) fn search(pc: &mut Wide, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
    // F10, Game > Computer, change Black to White and return to Play.
    for scan in [0x44, 0x4d, 0x4d, 0x50, 0x50, 0x50] {
        pc.key(scan, 0, stop)?;
    }
    pc.key(0x1c, 13, stop)?;
    pc.key(1, 27, stop)
}
