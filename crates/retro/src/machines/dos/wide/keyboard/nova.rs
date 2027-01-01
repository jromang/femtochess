use super::super::{input::timed_click, tasc_click};
use super::{HZ, Halt, Model, Piece, Square, Wide, numbered_piece, reach};

// The menus accept shorter clicks than the board. Version 1.00 can
// lose the second square of a move with the menu interval.
const MENU_INTERVAL: u64 = HZ / 4;

pub(in super::super) struct Game {
    pub(super) poll: u32,
    board: usize,
    depth_y: u16,
}

pub(super) fn profile(model: Model) -> Option<Game> {
    Some(match model {
        Model::Nova100 => Game {
            poll: 0x10bc1,
            board: 0x3d166,
            depth_y: 142,
        },
        Model::Nova111 => Game {
            poll: 0x11721,
            board: 0x3d516,
            depth_y: 158,
        },
        Model::Nova112 => Game {
            poll: 0x1176d,
            board: 0x3d956,
            depth_y: 158,
        },
        _ => return None,
    })
}

fn menu(pc: &mut Wide, x: u16, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
    // The menu bar is hidden until the pointer enters the top strip.
    pc.pointer(x, 8, false);
    pc.run(3 * HZ / 10, None, stop)?;
    timed_click(pc, x, 8, MENU_INTERVAL, stop)
}

fn select(pc: &mut Wide, x: u16, y: u16, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
    // The click accepts the highlighted row, which follows pointer motion.
    pc.pointer(x, y, false);
    pc.run(HZ / 10, None, stop)?;
    timed_click(pc, x, y, MENU_INTERVAL, stop)
}

impl Game {
    pub(super) fn start(&self, pc: &mut Wide, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        // The title clears early input. Allow it to initialise, then
        // queue Return while the guest finishes drawing the splash.
        pc.run(HZ / 4, None, stop)?;
        pc.pointer(320, 175, false);
        pc.text(b"\r");
        reach(pc, self.poll, stop)?;
        pc.run(HZ / 2, None, stop)?;
        // Sound waits for an edge on the PC speaker port after each move.
        menu(pc, 177, stop)?;
        select(pc, 177, 34, stop)?;
        // The EGA depth list starts at two plies in 1.00 and one in 1.11/1.12.
        menu(pc, 104, stop)?;
        select(pc, 104, 51, stop)?;
        select(pc, 320, self.depth_y, stop)?;
        reach(pc, self.poll, stop)
    }

    pub(super) fn piece(&self, pc: &Wide, sq: Square) -> Option<Piece> {
        // The twelve-file board uses a word per square. Bit 3 denotes Black.
        let index = 12 * usize::from(sq.rank()) + usize::from(sq.file());
        let code = *pc.ram().get(self.board + 2 * index)?;
        numbered_piece(code & 7, code >> 3)
    }
}

pub(in super::super::super) fn white(pc: &mut Wide, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
    menu(pc, 40, stop)?;
    select(pc, 40, 52, stop)
}

pub(in super::super::super) fn play(
    pc: &mut Wide,
    from: Square,
    to: Square,
    stop: &dyn Fn() -> bool,
) -> Result<(), Halt> {
    // Change sides keeps White at the bottom.
    for sq in [from, to] {
        let x = 251 + 49 * u16::from(u8::from(sq.file()));
        let y = 280 - 35 * u16::from(u8::from(sq.rank()));
        tasc_click(pc, x, y, stop)?;
    }
    Ok(())
}
