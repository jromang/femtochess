use super::{Color, HZ, Halt, Piece, Square, Wide, numbered_piece, prompt, reach};

pub(super) const POLL: u32 = 0x7784;
const MENU: u16 = 0xe92e;
const MOVE: u16 = 0xe916;

pub(super) fn start(pc: &mut Wide, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
    reach(pc, POLL, stop)?;
    pc.text(b"\r");
    pc.run(3 * HZ, None, stop)?;
    // The title, main menu and cursor loop all poll DOS function 0Bh.
    prompt(pc, POLL, MENU, stop)
}

pub(in super::super::super) fn white(pc: &mut Wide, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
    // New game, human plays Black. Escape enters play from the main menu.
    for _ in 0..2 {
        pc.key(0x50, 0, stop)?;
        pc.text(b"\r");
        pc.run(HZ, None, stop)?;
    }
    pc.key(1, 27, stop)
}

pub(super) fn busy(pc: &Wide) -> bool {
    pc.input_pending() || pc.stack_pointer() != MOVE
}

pub(super) fn piece(pc: &Wide, sq: Square, engine: Color) -> Option<Piece> {
    // The human is always at the bottom. The upper army uses codes 6 to 11.
    let cell = if engine.is_white() {
        sq.flip_horizontal()
    } else {
        sq.flip_vertical()
    };
    let i = 16 * usize::from(cell.rank()) + usize::from(cell.file());
    let code = *pc.ram().get(0x2f5e6 + 2 * i)?;
    let color = match code / 6 {
        0 => !engine,
        1 => engine,
        _ => return None,
    };
    numbered_piece(code % 6 + 1, u8::from(color.is_black()))
}

pub(in super::super::super) fn play(
    pc: &mut Wide,
    player: Color,
    from: Square,
    to: Square,
    stop: &dyn Fn() -> bool,
) -> Result<(), Halt> {
    pc.run(0, None, stop)?;
    if pc.stack_pointer() == MENU {
        pc.key(1, 27, stop)?;
        prompt(pc, POLL, MOVE, stop)?;
    }
    // The cursor byte packs row and column in a padded 16 by 16 board.
    let pos = *pc.ram().get(0x26064).ok_or(Halt::Refused)?;
    let file = (pos & 15).checked_sub(3).ok_or(Halt::Refused)?;
    let rank = 9_u8.checked_sub(pos >> 4).ok_or(Halt::Refused)?;
    let cursor = Square::from_coords(
        shakmaty::File::try_from(file).map_err(|_| Halt::Refused)?,
        shakmaty::Rank::try_from(rank).map_err(|_| Halt::Refused)?,
    );
    let targets = [from, to].map(|sq| {
        let shown = if player.is_white() {
            sq
        } else {
            sq.rotate_180()
        };
        (shown, 0x1c, 13)
    });
    super::super::chess88::select(pc, cursor, targets, stop)
}
