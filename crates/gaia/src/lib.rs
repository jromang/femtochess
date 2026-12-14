//! Gaia as FemtoChess's strong opponent: Jean-François Romang and David Rabel's engine
//! (github.com/jromang/gaiachess, GPL-3.0-or-later), in the same process as the rest, at full
//! strength. The human-like opponent is Maia's job; Gaia's openings vary with FemtoChess's
//! Polyglot book, as the other engines'.
//!
//! Gaia keeps its network and its stop flag process-wide: one Gaia at a time.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::time::Duration;

use femtochess_engines::{Analysis, Engine, Limits, Line, Score, SearchResult};
use gaiachess::movegen::generate_legal_moves;
use gaiachess::position::Position as GaiaPosition;
use gaiachess::threads::{STOP, ThreadPool};
use gaiachess::timeman::SearchLimits;
use gaiachess::types::{ArrayBuf, MAX_MOVES, Move as GaiaMove};
use shakmaty::fen::Fen;
use shakmaty::uci::UciMove;
use shakmaty::{Chess, Color, EnPassantMode, Position};

/// Where the network is on the card.
pub const NETWORK: &str = "engines/gaia/gaianet-t7-t8.bin";
/// The transposition table, in MB.
const HASH_MB: usize = 16;

/// Gaia, playing the side to move at full strength.
pub struct Gaia {
    pool: ThreadPool,
}

impl std::fmt::Debug for Gaia {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Gaia").finish_non_exhaustive()
    }
}

impl Gaia {
    /// Gaia with the network at `network`. The network is read once in the process, before
    /// anything else of Gaia's is built (without it, Gaia would allocate a placeholder as large
    /// as the network).
    pub fn new(network: &Path) -> Result<Gaia, String> {
        let path = network.to_str().ok_or("the network's path is not UTF-8")?;
        gaiachess::init_cpu_dispatch();
        if !gaiachess::nnue::network::is_loaded_from(path) {
            gaiachess::nnue::network::load_from_file(path)?;
        }
        // Full strength, whatever was set before in the process.
        gaiachess::skill::set(gaiachess::skill::FULL_STRENGTH, 0);
        // Its protocol lines (`info`, `bestmove`) are not wanted: the move comes back from the
        // search itself. Without a sink they are dropped.
        gaiachess::out::set_sink(None);
        Ok(Gaia {
            pool: ThreadPool::new(1, HASH_MB),
        })
    }
}

/// The game in Gaia's terms: its first position, then its moves, so that Gaia sees the
/// repetitions; the position alone if `history` does not lead to it.
fn gaia_position(position: &Chess, history: &[Chess]) -> Option<GaiaPosition> {
    let fen = |p: &Chess| Fen::from_position(p, EnPassantMode::Legal).to_string();
    let game = history.last().is_some_and(|last| last == position);
    let Some(first) = history.first().filter(|_| game) else {
        return GaiaPosition::from_fen(&fen(position)).ok();
    };
    let mut gaia = GaiaPosition::from_fen(&fen(first)).ok()?;
    for pair in history.windows(2) {
        let m = pair[0].legal_moves().into_iter().find(|&m| {
            let mut after = pair[0].clone();
            after.play_unchecked(m);
            after == pair[1]
        })?;
        let uci = UciMove::from_standard(m).to_string();
        gaia.make_move(gaia_move(&gaia, &uci)?);
        gaia.rebase_history();
    }
    Some(gaia)
}

/// Gaia's legal move written `uci`.
fn gaia_move(position: &GaiaPosition, uci: &str) -> Option<GaiaMove> {
    let mut moves = ArrayBuf::<GaiaMove, MAX_MOVES>::new();
    let count = generate_legal_moves(position, &mut moves);
    (0..count).map(|i| moves[i]).find(|m| m.to_uci() == uci)
}

/// FemtoChess's limits in Gaia's terms.
fn search_limits(position: &Chess, limits: &Limits) -> SearchLimits {
    let ms = |d: Duration| d.as_millis() as u64;
    if limits.infinite {
        return SearchLimits {
            infinite: true,
            ..SearchLimits::default()
        };
    }
    let mut gaia = SearchLimits {
        depth: limits.depth.map(|d| d as i32),
        nodes: limits.nodes,
        movetime: limits.movetime.map(ms),
        ..SearchLimits::default()
    };
    if let Some(clock) = limits.clock {
        let own = match position.turn() {
            Color::White => clock.white,
            Color::Black => clock.black,
        };
        gaia.time = Some(ms(own));
        gaia.inc = ms(clock.increment);
        gaia.movestogo = clock.moves_to_go.map(u64::from);
    }
    if gaia.depth.is_none()
        && gaia.nodes.is_none()
        && gaia.movetime.is_none()
        && gaia.time.is_none()
    {
        // Nothing to go by: a few seconds, as a player would take.
        gaia.movetime = Some(3000);
    }
    gaia
}

impl Engine for Gaia {
    fn name(&self) -> &str {
        "Gaia"
    }

    /// Gaia's own lines, as it goes deeper: its protocol's `info` lines, read as it writes them.
    fn analyze(
        &mut self,
        position: &Chess,
        history: &[Chess],
        limits: &Limits,
        lines: usize,
        report: &mut dyn FnMut(Analysis),
    ) -> Option<SearchResult> {
        let gaia = gaia_position(position, history)?;
        let gaia_limits = search_limits(position, limits);
        let (tx, rx) = mpsc::channel::<String>();
        gaiachess::out::set_sink(Some(Box::new(move |line: &str| {
            let _ = tx.send(line.to_string());
        })));
        self.pool.multi_pv = lines.max(1);
        let pool = &mut self.pool;
        let (best, ponder) = std::thread::scope(|scope| {
            let search = scope.spawn(|| pool.start_search(&gaia, gaia_limits));
            let mut seen = Analysis::default();
            let mut read = |text: String| {
                if let Some((place, depth, line)) = parse_info(&text, position) {
                    if place == 1 {
                        seen.depth = depth;
                    }
                    if seen.lines.len() < place {
                        seen.lines.resize(place, line.clone());
                    }
                    seen.lines[place - 1] = line;
                    report(seen.clone());
                }
            };
            loop {
                if limits.stop.is_stopped() {
                    STOP.store(true, Ordering::Relaxed);
                }
                match rx.recv_timeout(Duration::from_millis(5)) {
                    Ok(text) => read(text),
                    Err(_) if search.is_finished() => break,
                    Err(_) => {}
                }
            }
            while let Ok(text) = rx.try_recv() {
                read(text);
            }
            search
                .join()
                .unwrap_or_else(|e| std::panic::resume_unwind(e))
        });
        gaiachess::out::set_sink(None);
        self.pool.multi_pv = 1;
        let to_move = |m: GaiaMove| {
            UciMove::from_ascii(m.to_uci().as_bytes())
                .ok()?
                .to_move(position)
                .ok()
        };
        let best = to_move(best)?;
        let after = position.clone().play(best).ok();
        let ponder = after.zip(ponder).and_then(|(p, m)| {
            UciMove::from_ascii(m.to_uci().as_bytes())
                .ok()?
                .to_move(&p)
                .ok()
        });
        Some(SearchResult {
            best,
            ponder,
            score: None,
        })
    }

    /// None: Gaia plays at full strength.
    fn set_option(&mut self, _name: &str, _value: &str) {}

    fn new_game(&mut self) {
        self.pool.clear();
    }

    fn go(&mut self, position: &Chess, history: &[Chess], limits: &Limits) -> Option<SearchResult> {
        let gaia = gaia_position(position, history)?;
        let gaia_limits = search_limits(position, limits);
        // The search blocks; a watcher turns FemtoChess's stop into Gaia's.
        let done = AtomicBool::new(false);
        let (best, _ponder) = std::thread::scope(|scope| {
            scope.spawn(|| {
                while !done.load(Ordering::Relaxed) {
                    if limits.stop.is_stopped() {
                        STOP.store(true, Ordering::Relaxed);
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(5));
                }
            });
            let result = self.pool.start_search(&gaia, gaia_limits);
            done.store(true, Ordering::Relaxed);
            result
        });
        let best = UciMove::from_ascii(best.to_uci().as_bytes())
            .ok()?
            .to_move(position)
            .ok()?;
        Some(SearchResult {
            best,
            ponder: None,
            score: None,
        })
    }
}

/// One line of Gaia's protocol, `info depth 12 … multipv 2 score cp 31 … pv e2e4 e7e5 …`: its
/// place among the lines (1 the best), its depth and the line, the moves read from `position`.
/// `None` for the other lines, and for a score that is only a bound.
fn parse_info(text: &str, position: &Chess) -> Option<(usize, u32, Line)> {
    let mut words = text.split_whitespace();
    if words.next() != Some("info") {
        return None;
    }
    let (mut depth, mut multipv, mut score) = (None, 1, None);
    let mut moves = Vec::new();
    while let Some(word) = words.next() {
        match word {
            "depth" => depth = words.next()?.parse().ok(),
            "multipv" => multipv = words.next()?.parse().ok()?,
            "score" => {
                score = match (words.next()?, words.next()?.parse().ok()?) {
                    ("cp", cp) => Some(Score::Centipawns(cp)),
                    ("mate", n) => Some(Score::Mate(n)),
                    _ => return None,
                };
            }
            "lowerbound" | "upperbound" => return None,
            "pv" => {
                let mut pos = position.clone();
                for uci in words.by_ref() {
                    let Some(m) = UciMove::from_ascii(uci.as_bytes())
                        .ok()
                        .and_then(|u| u.to_move(&pos).ok())
                    else {
                        break;
                    };
                    moves.push(m);
                    pos.play_unchecked(m);
                }
            }
            _ => {}
        }
    }
    if moves.is_empty() || multipv == 0 {
        return None;
    }
    Some((multipv, depth?, Line { score, moves }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gaias_info_lines() {
        let start = Chess::default();
        let line = "info depth 12 seldepth 18 multipv 2 score cp -31 nodes 1000 nps 5 hashfull 1 \
                    tbhits 0 time 2 pv e2e4 e7e5 g1f3";
        let (place, depth, read) = parse_info(line, &start).expect("a line");
        assert_eq!(
            (place, depth, read.score),
            (2, 12, Some(Score::Centipawns(-31)))
        );
        let ucis: Vec<String> = read
            .moves
            .iter()
            .map(|&m| UciMove::from_standard(m).to_string())
            .collect();
        assert_eq!(ucis, ["e2e4", "e7e5", "g1f3"]);
        let mate = parse_info("info depth 5 score mate -2 pv e2e4", &start).expect("a line");
        assert_eq!(mate.2.score, Some(Score::Mate(-2)));
        // Bounds, lines without moves, other lines.
        assert!(parse_info("info depth 5 score cp 10 lowerbound pv e2e4", &start).is_none());
        assert!(parse_info("info depth 13 seldepth 35 nodes 10 nps 4 time 2", &start).is_none());
        assert!(parse_info("bestmove e2e4", &start).is_none());
        // A line cut where a move is unknown.
        let cut = parse_info("info depth 3 score cp 0 pv e2e4 e2e4", &start).expect("a line");
        assert_eq!(cut.2.moves.len(), 1);
    }

    /// A game with every kind of move FemtoChess and Gaia must agree on: castling, en passant,
    /// a promotion.
    #[test]
    fn the_game_is_the_same_on_gaias_side() {
        let moves = [
            "e2e4", "d7d5", "e4e5", "f7f5", "e5f6", "g8f6", "g1f3", "e7e6", "f1e2", "f8e7", "e1g1",
            "e8g8", "d2d4", "b8c6", "b1c3", "a7a5", "c1f4", "a5a4", "b2b4", "a4b3", "a2a4", "b3b2",
            "e2d3", "b2a1q",
        ];
        let mut position = Chess::default();
        let mut history = vec![position.clone()];
        for uci in moves {
            let m = UciMove::from_ascii(uci.as_bytes())
                .expect("UCI")
                .to_move(&position)
                .unwrap_or_else(|e| panic!("{uci}: {e}"));
            position.play_unchecked(m);
            history.push(position.clone());
            let gaia = gaia_position(&position, &history).expect("Gaia's position");
            let ours = Fen::from_position(&position, EnPassantMode::Legal).to_string();
            assert_eq!(gaia.to_fen(), ours, "after {uci}");
        }
        // A position alone, when the history does not lead to it.
        let alone = gaia_position(&position, &history[..3]).expect("the position alone");
        assert_eq!(
            alone.to_fen(),
            Fen::from_position(&position, EnPassantMode::Legal).to_string()
        );
    }
}
