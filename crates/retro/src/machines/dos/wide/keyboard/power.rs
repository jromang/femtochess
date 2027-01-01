use super::{HZ, Halt, Model, Piece, Square, Wide, numbered_piece, reach};

pub(in super::super::super) struct Game {
    intro: u32,
    pub(super) poll: u32,
    prompt: u16,
    board: usize,
    cursor: usize,
    version: Version,
}

enum Version {
    V53,
    V60,
}

pub(in super::super::super) fn profile(model: Model) -> Option<Game> {
    Some(match model {
        Model::Power53 => Game {
            intro: 0x17d8a,
            poll: 0x17d73,
            prompt: 0x9b0e,
            board: 0x2b826,
            cursor: 0x2b7a0,
            version: Version::V53,
        },
        Model::Power60 => Game {
            intro: 0x1c1ca,
            poll: 0x1c1b3,
            prompt: 0x9bd8,
            board: 0x36e3e,
            cursor: 0x3c0f4,
            version: Version::V60,
        },
        _ => return None,
    })
}

impl Game {
    pub(super) fn busy(&self, pc: &Wide) -> bool {
        pc.input_pending() || pc.stack_pointer() != self.prompt
    }

    fn ready(&self, pc: &mut Wide, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        let end = pc.cycles().saturating_add(25 * HZ);
        while pc.cycles() < end {
            pc.run(HZ / 10, None, stop)?;
            if !pc.run(end.saturating_sub(pc.cycles()), Some(self.poll), stop)? {
                break;
            }
            if !self.busy(pc) {
                return Ok(());
            }
        }
        Err(Halt::Refused)
    }

    pub(super) fn start(&self, pc: &mut Wide, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        reach(pc, self.intro, stop)?;
        pc.key(0x1c, 13, stop)?;
        self.ready(pc, stop)?;
        match self.version {
            Version::V53 => {
                // F3 selects the time limit. Decline the mate search.
                pc.key(0x3d, 0, stop)?;
                pc.text(b"10\rn");
            }
            Version::V60 => {
                // Alt-P, Play > Beginners.
                pc.key(0x19, 0, stop)?;
                for _ in 0..3 {
                    pc.key(0x50, 0, stop)?;
                }
                pc.key(0x1c, 13, stop)?;
            }
        }
        self.ready(pc, stop)
    }

    pub(super) fn piece(&self, pc: &Wide, sq: Square) -> Option<Piece> {
        let index = 8 * usize::from(sq.file()) + usize::from(sq.rank());
        let &[piece, side] = pc.ram().get(self.board + 2 * index..)?.first_chunk()?;
        // The DOS board lists king, queen, rook, bishop, knight and pawn.
        numbered_piece(6_u8.checked_sub(piece)?, side)
    }

    pub(in super::super::super) fn search(
        &self,
        pc: &mut Wide,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        match self.version {
            Version::V53 => pc.key(0x3e, 0, stop),
            Version::V60 => {
                pc.key(0x19, 0, stop)?;
                pc.key(0x1c, 13, stop)
            }
        }
    }

    pub(in super::super::super) fn play(
        &self,
        pc: &mut Wide,
        from: Square,
        to: Square,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        // Restore the compact snapshot before reading the cursor.
        pc.run(0, None, stop)?;
        // Version 5.3 leaves the cursor on the human move. In 6.0 it
        // follows the reply, with two bytes per coordinate.
        let stride = match self.version {
            Version::V53 => 1,
            Version::V60 => 2,
        };
        let xy = pc
            .ram()
            .get(self.cursor..=self.cursor + stride)
            .ok_or(Halt::Refused)?;
        let file = shakmaty::File::try_from(xy[0]).map_err(|_| Halt::Refused)?;
        let rank = shakmaty::Rank::try_from(xy[stride]).map_err(|_| Halt::Refused)?;
        let cursor = Square::from_coords(file, rank);
        super::super::chess88::select(pc, cursor, [(from, 0x1c, 13), (to, 0x1c, 13)], stop)
    }
}
