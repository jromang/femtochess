use super::{
    Chess, Color, FollowError, HZ, Halt, Move, Piece, Position, Role, Square, Wide, board_reply,
    reach,
};

pub(super) const PROMPT: u32 = 0x3b5d;
const MOVE: u32 = 0x2da8;

fn setup(pc: &mut Wide) {
    // Initial position, printer off, player name, no time control, skill one.
    pc.text(b"N\rN\rFEMTO\rN\r1\r");
}

pub(in super::super) fn white(pc: &mut Wide) {
    setup(pc);
    pc.text(b"N\r");
}

pub(in super::super) fn play(
    pc: &mut Wide,
    position: &Chess,
    input: &str,
    stop: &dyn Fn() -> bool,
) -> Result<(), Halt> {
    if position.turn().is_white() && position.fullmoves().get() == 1 {
        setup(pc);
        pc.text(b"Y\r");
        reach(pc, MOVE, stop)?;
    }
    pc.text(input.as_bytes());
    pc.text(b"\r");
    Ok(())
}

fn piece(pc: &Wide, side: Color, sq: Square) -> Option<Piece> {
    // MyChess always searches from the bottom. Files run from h to a.
    let sq = if side.is_black() {
        sq.flip_vertical()
    } else {
        sq
    };
    let at = 0x10300 + 16 * (7 - usize::from(sq.file())) + usize::from(sq.rank());
    let code = *pc.ram().get(at)?;
    if code & 0x80 != 0 {
        return None;
    }
    let id = code & 31;
    let role = match id & 15 {
        0..=7 => match (*pc.ram().get(0x1039f + usize::from(id))? as i8).unsigned_abs() {
            18 => Role::Queen,
            _ => Role::Pawn,
        },
        8 | 9 => Role::Bishop,
        10 | 11 => Role::Knight,
        12 | 13 => Role::Rook,
        14 => Role::Queen,
        _ => Role::King,
    };
    Some(role.of(if id & 16 == 0 { side } else { !side }))
}

pub(super) fn reply(
    pc: &mut Wide,
    position: &Chess,
    end: u64,
    stop: &dyn Fn() -> bool,
) -> Result<Move, FollowError> {
    while pc.cycles() < end {
        let hit = pc.run((end - pc.cycles()).min(3 * HZ), Some(MOVE), stop)?;
        if !pc.input_pending()
            && let Ok(m) = board_reply(position, |sq| piece(pc, position.turn(), sq))
            && (hit || super::keyboard::ends_game(position, m))
        {
            return Ok(m);
        }
        if !hit && !pc.input_pending() {
            // Outside the book MyChess starts analysing the player's next
            // move. A blank line returns it to the played position.
            pc.text(b"\r");
        }
    }
    Err(FollowError::Silent)
}
