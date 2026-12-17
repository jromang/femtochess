//! How a move is judged: PicoTutor's watcher, ported from PicoChess's `picotutor.py`
//! (`PicoTutor.get_user_move_eval`) and `picotutor_constants.py` (GPL-3.0, Jean-François Romang,
//! Shivkumar Shivaji, Jürgen Précour, Molli, Johan Sjöblom): its thresholds, its classes, its
//! quality gates, and the position pair of its delayed evaluation
//! (`docs/picotutor_delayed_move_evaluation.md`).
//!
//! **The judge's scale.** Gaia writes its `score cp` on Stockfish's normalised scale (gaiachess's
//! `NormalizeScore`, on by default, and `wdl.rs`: +100 means that the side to move wins half its
//! games at 58 points of material, a cubic in the material as Stockfish's), the scale PicoChess's
//! tutor runs on with today's Stockfish: PicoTutor's thresholds keep their meaning in Gaia's
//! centipawns, unscaled. What is Gaia's own is on no scale and is never subtracted as centipawns:
//! its `cp ±10000` (a win the fifty-move rule may void) and `cp ±20000` (a tablebase's), and the
//! card's tables' verdicts; they are decisive values here, below every mate ([`value`]). A mate
//! counts as python-chess's `score(mate_score=99999)`, as PicoTutor reads one: 99 999 less its
//! moves.
//!
//! **What is judged with what.** The judge analyses the position the player moves from, its
//! [`LINES`] best lines ("deep", to [`DEEP_DEPTH`]); the same analysis at [`LOW_DEPTH`] is the
//! "obvious" one (PicoTutor's second engine, here the same search's early iteration). PicoTutor
//! asks for 30 lines of each; on the board's core Gaia reaches the depths that matter only with
//! a few ([`LINES`]), as PicoChess's own plan for its tutor proposes: a move outside them is
//! judged by the position pair, the score of the position before against the score after the
//! move, from the same engine (`?` and `??` only, as there).

use femtochess_core::shakmaty::{Chess, Color, Move, Position, Role};
use femtochess_engines::{Analysis, Score};

/// The depth of the "obvious" analysis (PicoTutor's `LOW_DEPTH`).
pub const LOW_DEPTH: u32 = 5;
/// The depth both evaluations of a move must reach for a verdict (PicoTutor's
/// `MIN_WATCHER_EVAL_DEPTH`).
pub const MIN_DEPTH: u32 = 10;
/// Where the judge stops analysing the position the player moves from, if they have not moved
/// yet (PicoTutor's `DEEP_DEPTH` is 20, for Stockfish on a Raspberry Pi). Gaia P4-B with 3 lines,
/// measured on the PC (one thread, its scalar kernels, the board's): depth 10 in 0.13 to 0.23 s,
/// 12 in 0.34 to 0.68 s, 14 in 0.73 to 1.6 s; on the board's core, estimated 25 to 50 times
/// slower, depth 10 in some 3 to 12 s, 14 in half a minute to a minute and a half, within a
/// player's usual thinking at 15+10. A deeper one would keep the engines' core busy for little.
pub const DEEP_DEPTH: u32 = 14;
/// The lines the judge analyses (PicoTutor's `VALID_ROOT_MOVES`, 30): PicoChess's delayed
/// evaluation's first candidate.
pub const LINES: usize = 3;

// PicoTutor's thresholds, in centipawns (`picotutor_constants.py`).
/// `??`: the move loses more than this against the best one.
pub const VERY_BAD_MOVE: i32 = 250;
/// `?`.
pub const BAD_MOVE: i32 = 150;
/// `?!`, with an unclear move whose score rose since the previous one.
pub const DUBIOUS: i32 = 30;
/// `!!`: the best move, much better at depth than at first sight.
pub const VERY_GOOD_MOVE: i32 = 0;
/// `!`.
pub const GOOD_MOVE: i32 = 30;
/// `!?`.
pub const INTERESTING: i32 = 30;
/// The score's rise since the player's previous move for `?!`, its fall for `!?`.
pub const POS_INCREASE: i32 = 50;
pub const POS_DECREASE: i32 = -50;
/// How much better the move looks at depth than at first sight, for `!!` and `!`.
pub const VERY_GOOD_IMPROVE: i32 = 350;
pub const GOOD_IMPROVE: i32 = 250;
/// How much its score changes between the two, for an unclear move (`?!`, `!?`).
pub const UNCLEAR_DIFF: i32 = 70;

/// A mate in `n`, as PicoTutor counts it: 99 999 less its moves.
const MATE: i32 = 99_999;
/// A win (or a loss) that is not a mate: a tablebase's, or one the fifty-move rule may void.
/// Below every mate: missing a mate for a won ending still loses something.
const DECISIVE: i32 = 90_000;

/// A move's mark, as the PGN writes it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    /// `??`
    Blunder,
    /// `?`
    Mistake,
    /// `?!`
    Dubious,
    /// `!!`
    Brilliant,
    /// `!`
    Good,
    /// `!?`
    Interesting,
}

impl Mark {
    pub fn symbol(self) -> &'static str {
        match self {
            Mark::Blunder => "??",
            Mark::Mistake => "?",
            Mark::Dubious => "?!",
            Mark::Brilliant => "!!",
            Mark::Good => "!",
            Mark::Interesting => "!?",
        }
    }

    /// Its NAG (PicoTutor's `symbol_to_nag`).
    pub fn nag(self) -> u8 {
        match self {
            Mark::Good => 1,
            Mark::Mistake => 2,
            Mark::Brilliant => 3,
            Mark::Blunder => 4,
            Mark::Interesting => 5,
            Mark::Dubious => 6,
        }
    }

    /// `??` and `?` stop the game on the tutor's screen; the others never do.
    pub fn stops(self) -> bool {
        matches!(self, Mark::Blunder | Mark::Mistake)
    }

    /// The marks of a bad move: the watcher says them.
    pub fn bad(self) -> bool {
        matches!(self, Mark::Blunder | Mark::Mistake | Mark::Dubious)
    }
}

/// A score as one number to compare and subtract, from the side to move's point of view (see the
/// module's notes): centipawns as they are; a mate in `n` 99 999 − n, being mated −99 999 − n
/// (n negative); a decisive result that is not a mate ±90 000; a tablebase's draw the fifty-move
/// rule saves (or spoils) 0.
pub fn value(score: Score) -> i32 {
    match score {
        Score::Mate(n) if n > 0 => MATE - n,
        Score::Mate(n) => -MATE - n,
        Score::Centipawns(cp) if cp.abs() >= 10_000 => DECISIVE * cp.signum(),
        Score::Centipawns(cp) => cp,
        Score::Tablebase { wdl, .. } => match wdl {
            2 => DECISIVE,
            -2 => -DECISIVE,
            _ => 0,
        },
    }
}

/// The score with the other side to move: a line's score after a move, read for the side who
/// moved.
pub fn flip(score: Score) -> Score {
    match score {
        Score::Centipawns(cp) => Score::Centipawns(-cp),
        Score::Mate(n) => Score::Mate(-n),
        Score::Tablebase { wdl, dtz } => Score::Tablebase { wdl: -wdl, dtz },
    }
}

/// What the judge saw of the move's own value at first sight (the "obvious" analysis).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shallow {
    /// Among the obvious lines: its value there.
    Exact(i32),
    /// Not among them, all of which were there: at most the last one's value (the Cambridge
    /// analysis's boundary for `!` and `!!`, `docs/picotutor_cambridge_analysis.md`).
    AtMost(i32),
    /// Unknown.
    Unknown,
}

/// What the judge knows of a move, to mark it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Evidence {
    /// The best line's value at depth.
    pub best: i32,
    /// The move's value at depth, for the side who played it.
    pub played: i32,
    pub shallow: Shallow,
    /// The value of the same side's previous move, judged at depth.
    pub history: Option<i32>,
    /// The legal moves there were.
    pub legal: usize,
    /// The move's value is the position pair's (the move outside the deep lines): only `?` and
    /// `??` may be given, as PicoChess's delayed evaluation restores them.
    pub pair: bool,
}

/// The move's mark, if it earns one (PicoTutor's `get_user_move_eval`): the bad marks first, the
/// good ones only when there is none.
pub fn mark(e: &Evidence) -> Option<Mark> {
    // No point in judging the only move.
    if e.legal < 2 {
        return None;
    }
    let lost = e.best - e.played;
    // Δ2 − ΔS: how much better the move looks at depth than at first sight, exactly or at least.
    let (rise, exact) = match e.shallow {
        Shallow::Exact(low) if !e.pair => (Some(e.played - low), true),
        Shallow::AtMost(low) if !e.pair => (Some(e.played - low), false),
        _ => (None, false),
    };
    let since = e.history.map(|before| e.played - before);
    let unclear = exact && rise.is_some_and(|r| r.abs() > UNCLEAR_DIFF);
    let bad = if lost > VERY_BAD_MOVE {
        Some(Mark::Blunder)
    } else if lost > BAD_MOVE {
        Some(Mark::Mistake)
    } else if unclear && lost > DUBIOUS && since.is_some_and(|s| s > POS_INCREASE) {
        Some(Mark::Dubious)
    } else {
        None
    };
    if bad.is_some() || e.pair {
        return bad;
    }
    let rise = rise?;
    if lost <= VERY_GOOD_MOVE && rise > VERY_GOOD_IMPROVE {
        // PicoTutor's exception, kept as it is: a "mate" at its full value, the same as the
        // move's, with two legal moves at most (python-chess never scores a mate in n > 0 so).
        if e.best == MATE && e.best == e.played && e.legal <= 2 {
            None
        } else {
            Some(Mark::Brilliant)
        }
    } else if lost <= GOOD_MOVE && rise > GOOD_IMPROVE {
        Some(Mark::Good)
    } else if unclear && lost < INTERESTING && since.is_some_and(|s| s < POS_DECREASE) {
        Some(Mark::Interesting)
    } else {
        None
    }
}

/// Why a move is bad, in a few words, for the tutor's screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    /// The opponent mates now.
    AllowsMate,
    /// The player had a mate, and no longer has.
    MissesMate,
    LosesQueen,
    LosesRook,
    /// A rook for a bishop or a knight.
    LosesExchange,
    LosesPiece,
    LosesPawn,
    /// The player was better, and no longer is.
    LosesAdvantage,
    /// Nothing so plain: a better move was there.
    BetterMove,
}

/// What a role is worth, in pawns.
fn worth(role: Role) -> i32 {
    match role {
        Role::Pawn => 1,
        Role::Knight | Role::Bishop => 3,
        Role::Rook => 5,
        Role::Queen => 9,
        Role::King => 0,
    }
}

/// The position after `line` from `position`, `plies` moves of it at most (as far as they are
/// legal).
fn after(position: &Chess, line: &[Move], plies: usize) -> Chess {
    let mut position = position.clone();
    for &m in line.iter().take(plies) {
        if !position.is_legal(m) {
            break;
        }
        position.play_unchecked(m);
    }
    position
}

/// How many pieces of `role` `color` has.
fn count(position: &Chess, color: Color, role: Role) -> i32 {
    let board = position.board();
    (board.by_color(color) & board.by_role(role)).count() as i32
}

/// The material of `color` less its opponent's, in pawns.
fn balance(position: &Chess, color: Color) -> i32 {
    Role::ALL
        .iter()
        .map(|&role| worth(role) * (count(position, color, role) - count(position, !color, role)))
        .sum()
}

/// Why `played` is bad, from `before`: a mate allowed or missed (from the scores, the mover's),
/// else the material the move and the opponent's best answer (`reply`) lose against the best
/// line (`best`) over the same plies (five at most: the move, the answer, and the exchanges
/// after, the player's move last), named by the largest piece lost (a knight for a pawn is a
/// piece, a rook for a knight the exchange), else the advantage gone.
pub fn reason(
    before: &Chess,
    played: Move,
    best: &[Move],
    reply: &[Move],
    scores: (Score, Score),
) -> Reason {
    let (was, is) = (value(scores.0), value(scores.1));
    if is <= -DECISIVE && matches!(scores.1, Score::Mate(_)) {
        return Reason::AllowsMate;
    }
    if matches!(scores.0, Score::Mate(n) if n > 0) && !matches!(scores.1, Score::Mate(n) if n > 0) {
        return Reason::MissesMate;
    }
    let mover = before.turn();
    let line: Vec<Move> = std::iter::once(played)
        .chain(reply.iter().copied())
        .collect();
    let plies = line.len().min(5);
    let (good, bad) = (after(before, best, plies), after(before, &line, plies));
    let net = balance(&good, mover) - balance(&bad, mover);
    let lost = |role| count(&good, mover, role) - count(&bad, mover, role);
    let minor = lost(Role::Knight) + lost(Role::Bishop);
    match net {
        3.. if lost(Role::Queen) > 0 => Reason::LosesQueen,
        3.. if lost(Role::Rook) > 0 => Reason::LosesRook,
        1.. if lost(Role::Rook) > 0 => Reason::LosesExchange,
        2.. if minor > 0 => Reason::LosesPiece,
        3.. => Reason::LosesPiece,
        1.. => Reason::LosesPawn,
        _ if was >= 100 && is < 50 => Reason::LosesAdvantage,
        _ => Reason::BetterMove,
    }
}

/// The best line of an analysis, its score and its moves: the line of the highest value (an
/// engine's lines are its best first, but one may be a depth behind the others while it
/// searches; PicoTutor sorts them by their scores too).
pub fn best_line(analysis: &Analysis) -> Option<(Score, &[Move])> {
    analysis
        .lines
        .iter()
        .filter_map(|l| Some((l.score?, l.moves.as_slice())))
        .filter(|(_, moves)| !moves.is_empty())
        .max_by_key(|(score, _)| value(*score))
}

/// The lowest value of an analysis's lines: a move outside them is worth this at most.
pub fn worst_value(analysis: &Analysis) -> Option<i32> {
    analysis
        .lines
        .iter()
        .filter_map(|l| l.score)
        .map(value)
        .min()
}

/// The analysis's line that begins with `m`, if it has one.
pub fn line_of(analysis: &Analysis, m: Move) -> Option<(Score, &[Move])> {
    let line = analysis
        .lines
        .iter()
        .find(|l| l.moves.first() == Some(&m))?;
    Some((line.score?, line.moves.as_slice()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use femtochess_core::shakmaty::CastlingMode;
    use femtochess_core::shakmaty::fen::Fen;
    use femtochess_core::shakmaty::uci::UciMove;

    fn evidence(best: i32, played: i32) -> Evidence {
        Evidence {
            best,
            played,
            shallow: Shallow::Exact(played),
            history: None,
            legal: 30,
            pair: false,
        }
    }

    /// PicoTutor's classes on fixed evaluations, each at its thresholds.
    #[test]
    fn marks_as_picotutor_does() {
        let mark_of = |e: Evidence| mark(&e).map(Mark::symbol);
        // ??: more than 250 lost; ?: more than 150.
        assert_eq!(mark_of(evidence(30, -221)), Some("??"));
        assert_eq!(mark_of(evidence(30, -220)), Some("?"));
        assert_eq!(mark_of(evidence(30, -121)), Some("?"));
        assert_eq!(mark_of(evidence(30, -120)), None);
        // ?!: more than 30 lost, an unclear move (its score far from its first sight's), the
        // score risen since the previous move.
        let dubious = Evidence {
            shallow: Shallow::Exact(120),
            history: Some(-20),
            ..evidence(100, 40)
        };
        assert_eq!(mark_of(dubious), Some("?!"));
        assert_eq!(
            mark_of(Evidence {
                history: Some(-9),
                ..dubious
            }),
            None
        );
        assert_eq!(
            mark_of(Evidence {
                history: None,
                ..dubious
            }),
            None
        );
        assert_eq!(
            mark_of(Evidence {
                shallow: Shallow::Exact(110),
                ..dubious
            }),
            None
        );
        // !!: the best move, much better at depth than at first sight.
        let brilliant = Evidence {
            shallow: Shallow::Exact(-300),
            ..evidence(60, 60)
        };
        assert_eq!(mark_of(brilliant), Some("!!"));
        // !: close to the best, better at depth by more than 250.
        assert_eq!(
            mark_of(Evidence {
                shallow: Shallow::Exact(-220),
                ..evidence(60, 40)
            }),
            Some("!")
        );
        assert_eq!(
            mark_of(Evidence {
                shallow: Shallow::Exact(-230),
                ..evidence(60, 29)
            }),
            None
        );
        // !?: close to the best, unclear, the score fallen since the previous move.
        let interesting = Evidence {
            shallow: Shallow::Exact(-60),
            history: Some(120),
            ..evidence(60, 40)
        };
        assert_eq!(mark_of(interesting), Some("!?"));
        // The only move: nothing.
        assert_eq!(
            mark_of(Evidence {
                legal: 1,
                ..evidence(30, -500)
            }),
            None
        );
    }

    /// The good marks need the move's first sight: a move outside the obvious lines earns `!!`
    /// or `!` by their last line's bound, never `!?` or `?!`; by the position pair, only `?` and
    /// `??` are given.
    #[test]
    fn what_each_kind_of_evidence_allows() {
        let mark_of = |e: Evidence| mark(&e).map(Mark::symbol);
        let unseen = Evidence {
            shallow: Shallow::AtMost(-320),
            ..evidence(60, 60)
        };
        assert_eq!(mark_of(unseen), Some("!!"));
        assert_eq!(
            mark_of(Evidence {
                shallow: Shallow::AtMost(-100),
                ..unseen
            }),
            None,
            "the bound proves nothing"
        );
        let unclear = Evidence {
            shallow: Shallow::AtMost(-60),
            history: Some(120),
            ..evidence(60, 40)
        };
        assert_eq!(mark_of(unclear), None);
        let pair = Evidence {
            shallow: Shallow::Unknown,
            pair: true,
            ..evidence(60, 60)
        };
        assert_eq!(
            mark_of(Evidence {
                played: -200,
                ..pair
            }),
            Some("??")
        );
        assert_eq!(
            mark_of(Evidence {
                played: -100,
                ..pair
            }),
            Some("?")
        );
        assert_eq!(
            mark_of(Evidence {
                shallow: Shallow::Exact(-400),
                ..pair
            }),
            None
        );
    }

    /// Gaia's own values: a mate, a tablebase's verdict, its sentinel for a win the fifty-move
    /// rule may void; missing a mate, or allowing one, is a blunder whatever the centipawns.
    #[test]
    fn decisive_scores_are_on_no_scale() {
        assert_eq!(value(Score::Mate(3)), 99_996);
        assert_eq!(value(Score::Mate(-2)), -99_997);
        assert_eq!(value(Score::Centipawns(20_000)), 90_000);
        assert_eq!(value(Score::Centipawns(-10_000)), -90_000);
        assert_eq!(
            value(Score::Tablebase {
                wdl: 1,
                dtz: Some(80)
            }),
            0
        );
        assert_eq!(value(Score::Tablebase { wdl: -2, dtz: None }), -90_000);
        let mate_missed = evidence(value(Score::Mate(2)), 900);
        assert_eq!(mark(&mate_missed), Some(Mark::Blunder));
        // A longer mate is no mistake.
        let longer = evidence(value(Score::Mate(2)), value(Score::Mate(4)));
        assert_eq!(mark(&longer), None);
        assert_eq!(flip(Score::Mate(3)), Score::Mate(-3));
    }

    fn position(fen: &str) -> Chess {
        fen.parse::<Fen>()
            .expect("FEN")
            .into_position(CastlingMode::Standard)
            .expect("legal")
    }

    fn line(position: &Chess, moves: &[&str]) -> Vec<Move> {
        let mut p = position.clone();
        moves
            .iter()
            .map(|uci| {
                let m = uci
                    .parse::<UciMove>()
                    .expect("uci")
                    .to_move(&p)
                    .expect("legal");
                p.play_unchecked(m);
                m
            })
            .collect()
    }

    /// The reasons: a piece lost to the answer (the mock-up's 5.Nxe5?? Nxe5), the advantage gone,
    /// a mate allowed, a mate missed.
    #[test]
    fn says_why() {
        let ruy = position("r1bqkb1r/1ppp1ppp/p1n2n2/4p3/B3P3/5N2/PPPP1PPP/RNBQK2R w KQkq - 2 5");
        let played = line(&ruy, &["f3e5"])[0];
        let best = line(&ruy, &["e1g1", "f8e7", "f1e1"]);
        let reply = line(
            &{
                let mut p = ruy.clone();
                p.play_unchecked(played);
                p
            },
            &["c6e5", "d2d4"],
        );
        let scores = (Score::Centipawns(30), Score::Centipawns(-260));
        assert_eq!(
            reason(&ruy, played, &best, &reply, scores),
            Reason::LosesPiece
        );
        // Nothing lost but the advantage.
        let quiet = line(&ruy, &["d2d3"])[0];
        let scores = (Score::Centipawns(180), Score::Centipawns(20));
        assert_eq!(
            reason(&ruy, quiet, &best, &[], scores),
            Reason::LosesAdvantage
        );
        let scores = (Score::Centipawns(10), Score::Centipawns(-160));
        assert_eq!(reason(&ruy, quiet, &best, &[], scores), Reason::BetterMove);
        let scores = (Score::Centipawns(10), Score::Mate(-2));
        assert_eq!(reason(&ruy, quiet, &best, &[], scores), Reason::AllowsMate);
        let scores = (Score::Mate(3), Score::Centipawns(400));
        assert_eq!(reason(&ruy, quiet, &best, &[], scores), Reason::MissesMate);
    }
}
