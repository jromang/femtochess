use super::{Color, Halt, Model, Piece, Role, Square, Wide, prompt};

pub(super) const POLL: u32 = 0x3303;
const PLAYER: u16 = 0x05fc;

pub(super) fn supports(model: Model) -> bool {
    matches!(model, Model::Phil1360 | Model::Phil1420 | Model::Phil1502)
}

pub(super) fn start(pc: &mut Wide, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
    prompt(pc, POLL, PLAYER, stop)?;
    // Each menu loads a different overlay. Allow the game to process one
    // key before sending the next, including the blitz time in seconds.
    for (scan, ascii) in [
        (0x1e, 1), // Ctrl-A opens the information screen.
        (3, b'2'),
        (0x3d, 0),
        (0x3e, 0), // Think and beep off
        (2, b'1'),
        (0x41, 0), // Blitz
        (6, b'5'),
        (0x3d, 0),
        (2, b'1'),
        (0x1c, 13),
        (2, b'1'), // Play White is on the first menu.
    ] {
        pc.key(scan, ascii, stop)?;
        prompt(pc, POLL, PLAYER, stop)?;
    }
    Ok(())
}

pub(super) fn busy(pc: &Wide) -> bool {
    // The engine also checks for commands while exploring variations.
    pc.input_pending() || pc.stack_pointer() != PLAYER
}

pub(super) fn piece(pc: &Wide, sq: Square) -> Option<Piece> {
    board_piece(pc, sq, 0x11108)
}

pub(super) fn board_piece(pc: &Wide, sq: Square, base: usize) -> Option<Piece> {
    // The file-major board reserves 16 bytes per file. Bit 4 records
    // whether a piece has moved. The opening diagram is a separate copy.
    let i = 16 * usize::from(sq.file()) + usize::from(sq.rank());
    let code = *pc.ram().get(base + i)?;
    let role = match code & !0x11 {
        0 => Role::Pawn,
        2 => Role::Knight,
        4 => Role::King,
        6 => Role::Queen,
        8 => Role::Rook,
        10 => Role::Bishop,
        _ => return None,
    };
    Some(role.of(if code & 1 == 0 {
        Color::White
    } else {
        Color::Black
    }))
}
