use super::{Halt, Piece, Square, Wide, numbered_piece, prompt, reach};

pub(super) const POLL: u32 = 0x14f24;
const PROMPT: u16 = 0x3cc8;

pub(super) fn start(pc: &mut Wide, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
    // Interrupt the initial search and cap the depth before accepting moves.
    reach(pc, POLL, stop)?;
    pc.text(b"sd\r2\r");
    prompt(pc, POLL, PROMPT, stop)
}

pub(super) fn busy(pc: &Wide) -> bool {
    pc.input_pending() || pc.stack_pointer() != PROMPT
}

pub(super) fn piece(pc: &Wide, sq: Square) -> Option<Piece> {
    // The other board holds the line being searched during the player's turn.
    let index = 10 * usize::from(sq.rank()) + usize::from(sq.file());
    let value = *pc.ram().get(0x2fda8 + index)?;
    let side = match value >> 3 {
        1 => 1,
        2 => 0,
        _ => return None,
    };
    numbered_piece(value & 7, side)
}

pub(in super::super::super) fn play(pc: &mut Wide, keys: &str, promotion: bool) {
    pc.text(keys.as_bytes());
    if promotion {
        pc.text(b"q");
    }
}
