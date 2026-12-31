//! The two real-mode EMS opponents use different DOS mouse interfaces.
use super::{
    Chess, FollowError, HZ, Halt, Model, Move, Piece, Square, Wide, board_reply, reach,
    signed_piece,
};

pub(super) const BATTLE: u32 = 0x76aba;
const DISPLAY: u32 = 0x30b15;
pub(super) const GAMBIT: u32 = 0xb9e3;

pub(super) fn start_battle(pc: &mut Wide, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
    pc.enable_vbe()?;
    // The top edge opens a menu. Park the mouse in the empty score pane.
    pc.pointer(337, 78, false);
    // The installed launcher queues three returns before BC4000 starts.
    // Send each after the preceding screen has accepted input.
    for delay in [22, 5, 5] {
        pc.run(delay * HZ, None, stop)?;
        pc.key(0x1c, 13, stop)?;
    }
    reach(pc, BATTLE, stop)?;
    // Control > Thinking. Pondering replaces the main input loop with
    // occasional mouse samples, which can miss an entire click.
    for (x, y, down, half_seconds) in [
        (264, 8, false, 3),
        (266, 276, false, 1),
        (266, 276, true, 1),
        (266, 276, false, 3),
        (337, 78, false, 2),
    ] {
        pc.pointer(x, y, down);
        pc.run(half_seconds * HZ / 2, None, stop)?;
    }
    reach(pc, BATTLE, stop)?;
    // Alt-T, Strong, Average. Tournament can spend the entire remaining
    // clock on a single move. The seconds field expects both digits.
    pc.alt_key(0x14, stop)?;
    pc.run(2 * HZ, None, stop)?;
    pc.key(0x1c, 13, stop)?;
    pc.run(2 * HZ, None, stop)?;
    for (scan, ascii) in [(0x0e, 8), (0x0e, 8), (0x0b, b'0'), (6, b'5')] {
        pc.key(scan, ascii, stop)?;
        pc.run(HZ / 2, None, stop)?;
    }
    battle_click(pc, 136, 231, stop)?;
    pc.key(0x1c, 13, stop)?;
    pc.run(2 * HZ, None, stop)?;
    reach(pc, BATTLE, stop)
}

pub(in super::super) fn gambit_white(pc: &mut Wide, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
    // W changes sides but leaves play paused until F (Play).
    pc.key(0x11, b'w', stop)?;
    reach(pc, GAMBIT, stop)?;
    pc.key(0x21, b'f', stop)
}

pub(in super::super) fn battle_move(
    pc: &mut Wide,
    from: Square,
    to: Square,
    stop: &dyn Fn() -> bool,
) -> Result<(), Halt> {
    // The installed 2D board polls for two complete clicks, even on captures.
    for square in [from, to] {
        let x = 400 + 32 * u16::from(square.file());
        let y = 356 - 32 * u16::from(square.rank());
        battle_click(pc, x, y, stop)?;
    }
    // A one-square move may have finished during the release interval.
    // Waiting for another display write would consume the opponent's move.
    if battle_piece(pc, from).is_some() {
        reach(pc, DISPLAY, stop)?;
    }
    Ok(())
}

fn battle_click(pc: &mut Wide, x: u16, y: u16, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
    for (down, delay) in [(false, HZ / 4), (true, HZ / 2), (false, HZ / 2)] {
        pc.pointer(x, y, down);
        pc.run(delay, None, stop)?;
    }
    Ok(())
}

pub(in super::super) fn gambit_move(
    pc: &mut Wide,
    from: Square,
    to: Square,
    stop: &dyn Fn() -> bool,
) -> Result<(), Halt> {
    // Gambit sets the mouse ranges to eight units per screen pixel.
    for (square, down) in [(from, false), (from, true), (to, true), (to, false)] {
        let x = 34 + 37 * i16::from(u8::from(square.file()));
        let y = 369 - 30 * i16::from(u8::from(square.rank()));
        pc.mouse_event(x * 8, y * 8, down, stop)?;
        pc.run(HZ / 5, None, stop)?;
    }
    Ok(())
}

pub(super) fn gambit_piece(pc: &Wide, sq: Square) -> Option<Piece> {
    let index = 0x68b7c + usize::from(sq);
    // Gambit stores the colour separately, so a negative byte cannot be a piece.
    let code = pc.ram().get(index)?.cast_signed();
    if code <= 0 {
        return None;
    }
    match pc.ram().get(index + 64)? {
        0 => signed_piece(code),
        1 => signed_piece(-code),
        _ => None,
    }
}

pub(super) fn battle_piece(pc: &Wide, sq: Square) -> Option<Piece> {
    let index = 0x74066 + usize::from(sq.flip_vertical());
    let cell = *pc.ram().get(index)?;
    let role = match cell & 15 {
        1 => 3,
        2 => 6,
        3 => 2,
        4 => 1,
        5 => 5,
        6 => 4,
        _ => return None,
    };
    match cell >> 4 {
        2 => signed_piece(-role),
        4 => signed_piece(role),
        _ => None,
    }
}

pub(super) fn reply(
    pc: &mut Wide,
    model: Model,
    position: &Chess,
    end: u64,
    stop: &dyn Fn() -> bool,
) -> Result<Move, FollowError> {
    let poll = super::goal(model).ok_or(Halt::Refused)?;
    if model == Model::Battle4000 {
        // The game animates a capture of the king after delivering mate.
        // Read the real move before that second update destroys the board.
        // Average time is a target. Alt-M asks for the current best move
        // when a search has exceeded it.
        if !pc.run(
            (end.saturating_sub(pc.cycles())).min(5 * HZ),
            Some(DISPLAY),
            stop,
        )? {
            pc.alt_key(0x32, stop)?;
            pc.run(end.saturating_sub(pc.cycles()), Some(DISPLAY), stop)?;
        }
        if let Some(m) = super::terminal_reply(pc, model, position) {
            return Ok(m);
        }
    }
    while pc.cycles() < end {
        let hit = pc.run((end - pc.cycles()).min(5 * HZ), Some(poll), stop)?;
        if let Some(m) = super::terminal_reply(pc, model, position) {
            return Ok(m);
        }
        if hit {
            // Modal dialogues share the input loop but use a nested frame.
            if matches!(
                (model, pc.stack_pointer()),
                (Model::Battle4000, 0xfc70) | (Model::Gambit, 0xb0e4)
            ) && let Ok(m) = board_reply(position, |sq| super::piece(pc, model, sq))
            {
                return Ok(m);
            }
            pc.run(HZ / 10, None, stop)?;
        }
    }
    Err(FollowError::Silent)
}
