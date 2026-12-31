//! Battle Chess uses the BIOS keyboard only when no mouse driver is installed.
use super::{
    Chess, FollowError, HZ, Halt, Move, Position, Square, Wide, board_reply, command, reach,
    signed_piece,
};

pub(super) const POLL: u32 = 0xea37;

// The first keyboard probe after a menu change can precede the redraw.
// Wait for the handler to finish before sending another arrow.
fn menu_key(pc: &mut Wide, scan: u8, delay: u64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
    pc.key(scan, 0, stop)?;
    pc.run(delay, None, stop)?;
    reach(pc, POLL, stop)
}

enum Setting {
    Board2d,
    HumanBlue,
    ComputerRed,
}

fn select(pc: &mut Wide, setting: Setting, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
    menu_key(pc, 0x3b, HZ / 10, stop)?;
    menu_key(pc, 0x4d, HZ / 10, stop)?;
    menu_key(pc, 0x4d, HZ * 2, stop)?;
    let down = match setting {
        Setting::Board2d => 3,
        Setting::HumanBlue => 7,
        Setting::ComputerRed => 5,
    };
    for _ in 0..down {
        menu_key(pc, 0x50, HZ / 2, stop)?;
    }
    pc.key(0x1c, 13, stop)?;
    pc.run(HZ, None, stop)?;
    reach(pc, POLL, stop)
}

pub(super) fn start(pc: &mut Wide, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
    pc.omit_mouse_driver();
    reach(pc, POLL, stop)?;
    // The title clears the original keystrokes, then draws the 3D board
    // in two passes before the game menu can be opened.
    pc.run(HZ / 20, None, stop)?;
    pc.key(0x1c, 13, stop)?;
    for _ in 0..2 {
        pc.run(HZ / 10, None, stop)?;
        reach(pc, POLL, stop)?;
    }
    select(pc, Setting::Board2d, stop)
}

pub(in super::super) fn sides(pc: &mut Wide, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
    // Change Blue first so the two computer players never start a game.
    select(pc, Setting::HumanBlue, stop)?;
    select(pc, Setting::ComputerRed, stop)
}

pub(in super::super) fn play(
    pc: &mut Wide,
    from: Square,
    to: Square,
    stop: &dyn Fn() -> bool,
) -> Result<(), Halt> {
    for key in format!("{from}\r{to}\r").bytes() {
        command(pc, &[key], stop)?;
        pc.run(2 * HZ / 5, None, stop)?;
    }
    Ok(())
}

fn piece(pc: &Wide, square: Square) -> Option<super::Piece> {
    let at = 0x775da + 64 * usize::from(square.rank()) + 4 * usize::from(square.file());
    let cells = pc.ram().get(at..at + 2)?;
    let role = match cells[0] {
        1..=6 => 7 - cells[0] as i8,
        _ => return None,
    };
    signed_piece(if cells[1] == 0 { role } else { -role })
}

pub(super) fn reply(
    pc: &mut Wide,
    position: &Chess,
    end: u64,
    stop: &dyn Fn() -> bool,
) -> Result<Move, FollowError> {
    while pc.cycles() < end {
        let left = end - pc.cycles();
        if pc.run(left.min(5 * HZ), Some(POLL), stop)?
            && matches!(pc.stack_pointer(), 0xdb5e | 0xdb28)
            && !pc.input_pending()
            && let Ok(m) = board_reply(position, |sq| piece(pc, sq))
        {
            // A game-ending reply opens the result dialogue instead of
            // returning to the board. Ignore tentative moves during search.
            if pc.stack_pointer() == 0xdb5e {
                return Ok(m);
            }
            let mut after = position.clone();
            after.play_unchecked(m);
            if after.is_game_over() {
                return Ok(m);
            }
        }
        // The animation and thinking loops use the same keyboard poll.
        pc.run((HZ / 4).min(end.saturating_sub(pc.cycles())), None, stop)?;
    }
    Err(FollowError::Silent)
}
