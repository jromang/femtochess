use super::{Color, HZ, Halt, Piece, Role, Square, Wide, reach};

// The main keyboard loop runs after the final redraw, including on mate.
pub(super) const POLL: u32 = 0x102df;

fn click(pc: &mut Wide, x: i16, y: i16, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
    for down in [true, false] {
        pc.mouse_event(x, y, down, stop)?;
        // Allow a full BIOS tick between button changes so the menu
        // sees both events even when the press just missed a tick.
        pc.run(HZ / 16, None, stop)?;
    }
    Ok(())
}

pub(super) fn start(pc: &mut Wide, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
    reach(pc, POLL, stop)?;
    // Settings > Level. Replace the five-second average in the edit box.
    click(pc, 136, 4, stop)?;
    click(pc, 144, 68, stop)?;
    click(pc, 147, 42, stop)?;
    pc.key(0x0e, 8, stop)?;
    pc.text(b"1");
    pc.run(HZ / 10, None, stop)?;
    click(pc, 465, 76, stop)?;
    // With Permanent brain enabled, Quest searches during the player's turn
    // instead of returning to the main input loop.
    click(pc, 136, 4, stop)?;
    click(pc, 144, 60, stop)?;
    reach(pc, POLL, stop)
}

pub(in super::super) fn search(pc: &mut Wide, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
    click(pc, 420, 138, stop)
}

pub(in super::super) fn play(
    pc: &mut Wide,
    keys: &str,
    stop: &dyn Fn() -> bool,
) -> Result<(), Halt> {
    pc.text(keys.as_bytes());
    pc.text(b"\r");
    pc.run(HZ / 10, None, stop)?;
    Ok(())
}

pub(super) fn piece(pc: &Wide, sq: Square) -> Option<Piece> {
    // The score sheet includes predictions. Read the centre of each
    // five-column, two-row tile in the 80-column text buffer instead.
    let row = 2 + 2 * usize::from(sq.flip_vertical().rank());
    let col = 2 + 5 * usize::from(sq.file());
    let at = 0xb8000 + 2 * (80 * row + col);
    let &[glyph, attribute] = pc.ram().get(at..)?.first_chunk()?;
    let role = match glyph {
        0xc0 => Role::Pawn,
        0xc3 => Role::Knight,
        0xc7 => Role::Bishop,
        0xc9 => Role::Rook,
        0xd0 => Role::Queen,
        0xdd => Role::King,
        _ => return None,
    };
    let color = match attribute & 15 {
        15 => Color::White,
        8 => Color::Black,
        _ => return None,
    };
    Some(role.of(color))
}
