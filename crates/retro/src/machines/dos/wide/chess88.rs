use super::{Chess, FollowError, HZ, Halt, Move, Position, Square, Wide, reach};
use crate::player::mailbox_reply;

pub(super) const COLOUR: u32 = 0x96e;
const CURSOR: u32 = 0x7b0;
const RESULT: u32 = 0x36a;

pub(in super::super) fn white(pc: &mut Wide) {
    // The prompts ask for the human's colour and the look-ahead level.
    pc.text(b"B1");
}

pub(in super::super) fn play(
    pc: &mut Wide,
    position: &Chess,
    from: Square,
    to: Square,
    stop: &dyn Fn() -> bool,
) -> Result<(), Halt> {
    let white = position.turn().is_white();
    if white && position.fullmoves().get() == 1 {
        pc.text(b"W1");
    } else {
        // Acknowledge the computer move before the cursor reappears.
        pc.text(b"\r");
    }
    reach(pc, CURSOR, stop)?;
    // The cursor follows the king, including after castling.
    let cursor = position
        .board()
        .king_of(position.turn())
        .ok_or(Halt::Refused)?;
    select(pc, cursor, [(from, 0x53, 0), (to, 0x52, 0)], stop)
}

pub(super) fn select(
    pc: &mut Wide,
    mut cursor: Square,
    targets: [(Square, u8, u8); 2],
    stop: &dyn Fn() -> bool,
) -> Result<(), Halt> {
    for (sq, scan, ascii) in targets {
        let dx = i32::from(sq.file()) - i32::from(cursor.file());
        let dy = i32::from(sq.rank()) - i32::from(cursor.rank());
        for _ in 0..dx.abs() {
            pc.key(if dx < 0 { 0x4b } else { 0x4d }, 0, stop)?;
        }
        for _ in 0..dy.abs() {
            pc.key(if dy < 0 { 0x50 } else { 0x48 }, 0, stop)?;
        }
        pc.key(scan, ascii, stop)?;
        cursor = sq;
    }
    Ok(())
}

pub(super) fn reply(
    pc: &mut Wide,
    position: &Chess,
    end: u64,
    stop: &dyn Fn() -> bool,
) -> Result<Move, FollowError> {
    while pc.cycles() < end {
        let hit = pc.run((end - pc.cycles()).min(5 * HZ), Some(RESULT), stop)?;
        if !pc.input_pending()
            && let Ok(m) = mailbox_reply(position, pc.ram().get(0x111d6..).ok_or(Halt::Refused)?)
            && (hit || super::keyboard::ends_game(position, m))
        {
            return Ok(m);
        }
    }
    Err(FollowError::Silent)
}
