//! What the log says of the board and of the game.

use femtochess_core::session::Announcement;
use femtochess_core::shakmaty::{CastlingMode, Move};
use femtochess_eboard_proto::PieceCode;
use log::info;

/// A board snapshot as a FEN placement, its eighth rank first as the board sends it (`?` for a
/// code that is no piece), for the log.
pub(crate) fn placement(codes: &[PieceCode; 64]) -> String {
    let ranks: Vec<String> = codes
        .chunks(8)
        .map(|rank| {
            let mut row = String::new();
            let mut empty = 0;
            for &code in rank {
                match code {
                    PieceCode::Empty => empty += 1,
                    code => {
                        if empty > 0 {
                            row.push_str(&empty.to_string());
                            empty = 0;
                        }
                        row.push(code.fen_char().unwrap_or('?'));
                    }
                }
            }
            if empty > 0 {
                row.push_str(&empty.to_string());
            }
            row
        })
        .collect();
    ranks.join("/")
}

/// Logs what happened to the game: the moves (their SAN, and their squares as UCI writes them,
/// the engine's to be played on the board), takebacks, the end, the board's commands; the log
/// is what a board under test or a scripted run has to go by.
pub(crate) fn log_announcement(announcement: &Announcement) {
    let uci = |m: Move| m.to_uci(CastlingMode::Standard).to_string();
    match announcement {
        Announcement::NewGame => info!("game: a new game"),
        Announcement::Moved(played) => info!(
            "game: {} ({}) on the board, by {}",
            played.san,
            uci(played.m),
            if played.by_engine {
                "the engine"
            } else {
                "the player"
            }
        ),
        Announcement::EngineMove(played) => info!(
            "game: the engine plays {} ({}), to be played on the board",
            played.san,
            uci(played.m)
        ),
        Announcement::BoardWrong => info!("game: the board shows another position"),
        Announcement::BoardFixed => info!("game: the board is right again"),
        Announcement::BoardLost => info!("game: the board's link lost"),
        Announcement::BoardBack => info!("game: the board's link back"),
        Announcement::GameResumed => info!("game: resumed"),
        Announcement::TakenBack(moves) => info!("game: {moves} move(s) taken back"),
        Announcement::GameOver(end) => info!("game: over, {end:?}"),
        Announcement::Command(command) => info!("game: the board's command {command:?}"),
        Announcement::TrainingDone => info!("training: done"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use femtochess_core::board::{Orientation, codes_from_board};
    use femtochess_core::shakmaty::Board;

    /// The board's first snapshot is logged as a FEN placement, its eighth rank first.
    #[test]
    fn a_snapshot_is_logged_as_a_placement() {
        let start = codes_from_board(&Board::new(), Orientation::WhiteBottom);
        assert_eq!(
            placement(&start),
            "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR"
        );
        let mut codes = [PieceCode::Empty; 64];
        codes[4] = PieceCode::BlackKing;
        codes[63] = PieceCode::Other(13);
        assert_eq!(placement(&codes), "4k3/8/8/8/8/8/8/7?");
    }
}
