//! Real-ROM games. A missing set skips that model. A present but invalid
//! archive fails the test so a broken ROM manifest can't hide the coverage.
mod roms;
pub use roms::load;
use shakmaty::{Chess, Move, Position, Role, uci::UciMove};

type Find<'a> = dyn FnMut(&Chess, &[Chess]) -> Option<Move> + 'a;

pub fn white(find: &mut Find<'_>) {
    let mut p = Chess::default();
    let mut history = vec![p.clone()];
    for _ in 0..2 {
        let mv = find(&p, &history).expect("White's move");
        assert!(p.is_legal(mv));
        p.play_unchecked(mv);
        history.push(p.clone());
        let reply = p.legal_moves()[0];
        p.play_unchecked(reply);
        history.push(p.clone());
    }
}

/// Only the player's moves are scripted. The ROM has to reply after each
/// one, including the final special move. For a queen-only program, try a
/// knight on the same square first and verify the refusal is recoverable.
pub fn black(find: &mut Find<'_>, line: &str) {
    let mut p = Chess::default();
    let mut history = vec![p.clone()];
    let mut special = false;
    for text in line.split_whitespace() {
        let mv = text
            .parse::<UciMove>()
            .expect("valid UCI move")
            .to_move(&p)
            .unwrap_or_else(|_| panic!("illegal {text} in {line}"));
        special |= mv.is_castle() || mv.is_en_passant() || mv.is_promotion();
        if mv.promotion() == Some(Role::Queen) {
            let knight = text
                .replace('q', "n")
                .parse::<UciMove>()
                .expect("valid UCI move")
                .to_move(&p)
                .expect("legal underpromotion");
            let next = p.clone().play(knight).expect("legal underpromotion");
            history.push(next.clone());
            assert!(find(&next, &history).is_none());
            history.pop();
        }
        p.play_unchecked(mv);
        history.push(p.clone());
        let reply = find(&p, &history).unwrap_or_else(|| panic!("no reply after {text} in {line}"));
        assert!(p.is_legal(reply));
        p.play_unchecked(reply);
        history.push(p.clone());
    }
    assert!(special, "no special move in {line}");
}
