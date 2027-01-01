use super::{Chess, FollowError, HZ, Move, Piece, Square, Wide, board_reply};

// The same DOS call site checks for an interrupt during search and
// waits for the next command. Only the latter has the top-level stack.
pub(super) const POLL: u32 = 0x3733;

pub(in super::super) fn play(pc: &mut Wide, keys: &str, promotion: bool) {
    pc.text(keys.as_bytes());
    pc.text(b"\r");
    if promotion {
        pc.text(b"d\r");
    }
}

fn piece(pc: &Wide, sq: Square) -> Option<Piece> {
    let index = 10 * usize::from(sq.rank()) + usize::from(sq.file());
    let &[role, side] = pc.ram().get(0x21ed2 + 2 * index..)?.first_chunk()?;
    super::keyboard::numbered_piece(role, side)
}

pub(super) fn reply(
    pc: &mut Wide,
    position: &Chess,
    end: u64,
    stop: &dyn Fn() -> bool,
) -> Result<Move, FollowError> {
    // Escape ends the search at the last completed iteration.
    pc.run((2 * HZ).min(end.saturating_sub(pc.cycles())), None, stop)?;
    pc.key(1, 27, stop)?;
    while pc.cycles() < end {
        let hit = pc.run((end - pc.cycles()).min(2 * HZ), Some(POLL), stop)?;
        if hit && (pc.input_pending() || pc.stack_pointer() != 0x7f64) {
            continue;
        }
        if let Ok(m) = board_reply(position, |sq| piece(pc, sq))
            && (hit || super::keyboard::ends_game(position, m))
        {
            return Ok(m);
        }
    }
    Err(FollowError::Silent)
}
