//! Complete Chess System keeps its live score in figurine algebraic notation.
use super::{Chess, Color, FollowError, HZ, Move, Position, Wide};
use shakmaty::san::{San, SanPlus};

pub(super) const POLL: u32 = 0x23f1;

pub(in crate::machines::dos) fn play(pc: &mut Wide, position: &Chess, m: Move) {
    pc.text(format!("{}\r", San::from_move(position, m)).as_bytes());
}

fn read(pc: &Wide, position: &Chess) -> Result<Option<Move>, FollowError> {
    let moves =
        usize::try_from(position.fullmoves().get() - 1).map_err(|_| FollowError::Misread)?;
    let side = usize::from(position.turn() == Color::Black);
    let at = moves
        .checked_mul(44)
        .and_then(|n| n.checked_add(0x457e5 + side * 22))
        .ok_or(FollowError::Misread)?;
    let row = pc
        .ram()
        .get(at..)
        .and_then(|data| data.get(..10))
        .ok_or(FollowError::Misread)?;
    let mut notation = [0; 10];
    let len = row.iter().position(|&b| b == 0).unwrap_or(row.len());
    if len == 0 {
        return Ok(None);
    }
    for (out, &b) in notation.iter_mut().zip(row) {
        *out = match b {
            1..=6 => b"PNBRQK"[usize::from(b - 1)],
            _ => b,
        };
    }
    SanPlus::from_ascii(&notation[..len])
        .map_err(|_| FollowError::Misread)?
        .san
        .to_move(position)
        .map(Some)
        .map_err(|_| FollowError::Misread)
}

pub(super) fn reply(
    pc: &mut Wide,
    position: &Chess,
    end: u64,
    stop: &dyn Fn() -> bool,
) -> Result<Move, FollowError> {
    while pc.cycles() < end {
        pc.run((HZ / 2).min(end - pc.cycles()), None, stop)?;
        if pc.run(end.saturating_sub(pc.cycles()), Some(POLL), stop)?
            // The book window polls while displaying its choice and consumes
            // the next keystroke. Pondering also polls, at varying stack depths.
            && pc.stack_pointer() != 0xf68e
            && !pc.input_pending()
            && let Some(m) = read(pc, position)?
        {
            return Ok(m);
        }
    }
    Err(FollowError::Silent)
}
