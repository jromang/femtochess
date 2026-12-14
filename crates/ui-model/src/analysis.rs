//! What Gaia sees, while it watches (PicoChess's analysis, kibitz, observe and ponder modes) or
//! when the player asks for a hint: the evaluation from White's side, the depth, its best lines.
//! Never in an online game: the session gives no analysis there.

use femtochess_core::shakmaty::san::SanPlus;
use femtochess_core::shakmaty::{Chess, Color, Move, Position};
use femtochess_engines::{Analysis, Score};

use crate::{Action, figurine, text};

/// The analysis screen (mockup "Analysis").
#[derive(Clone, Debug, PartialEq)]
pub struct AnalysisView {
    /// The evaluation, from White's side: "+0.32", "#3"; empty before the first news.
    pub eval: String,
    /// "Gaia · depth 22".
    pub engine: String,
    /// "Black to move".
    pub to_move: String,
    /// The evaluation bar: White's share, 0 to 1 (½ before the first news).
    pub white_share: f32,
    /// The best lines, the best first.
    pub lines: Vec<AnalysisLine>,
    pub actions: Vec<Action>,
}

/// One line: its evaluation and its moves.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AnalysisLine {
    pub score: String,
    /// "5…♝e7 6.♖e1 b5 7.♗b3".
    pub moves: String,
}

/// An evaluation from White's side, `score` being the side to move's: "+0.32", "-1.05", "#3"
/// (White mates in 3), "#-2".
pub fn eval_text(score: Option<Score>, turn: Color) -> String {
    let sign = if turn == Color::White { 1 } else { -1 };
    match score {
        Some(Score::Centipawns(cp)) => {
            let cp = sign * cp;
            if cp == 0 {
                "0.00".to_string()
            } else {
                format!("{:+.2}", f64::from(cp) / 100.0)
            }
        }
        Some(Score::Mate(n)) => format!("#{}", sign * n),
        // The tables: the result, the fifty-move rule counted.
        Some(Score::Tablebase { wdl, .. }) => match sign * i32::from(wdl) {
            2 => "1-0",
            -2 => "0-1",
            _ => "½-½",
        }
        .to_string(),
        None => String::new(),
    }
}

/// White's share of the evaluation bar, `score` being the side to move's: Lichess's winning
/// chances, `2 / (1 + e^(−0.00368208 × cp)) − 1` with cp within ±1000, from −1 to 1, brought to
/// 0 to 1; a mate fills the bar.
pub fn white_share(score: Option<Score>, turn: Color) -> f32 {
    let sign = if turn == Color::White { 1.0 } else { -1.0 };
    let chances = match score {
        Some(Score::Centipawns(cp)) => {
            let cp = (sign * f64::from(cp)).clamp(-1000.0, 1000.0);
            2.0 / (1.0 + (-0.003_682_08 * cp).exp()) - 1.0
        }
        Some(Score::Mate(n)) if n != 0 => sign * f64::from(n.signum()),
        Some(Score::Tablebase { wdl, .. }) if wdl.abs() == 2 => sign * f64::from(wdl.signum()),
        _ => 0.0,
    };
    (0.5 + chances / 2.0) as f32
}

/// A line's first `count` moves from `position`, numbered, in figurines.
pub fn line_text(position: &Chess, moves: &[Move], count: usize) -> String {
    let mut pos = position.clone();
    let mut words = Vec::new();
    for (i, &m) in moves.iter().take(count).enumerate() {
        if !pos.is_legal(m) {
            break;
        }
        let mover = pos.turn();
        let number = pos.fullmoves().get();
        let san = figurine(&SanPlus::from_move(pos.clone(), m).to_string(), mover);
        words.push(match (mover, i) {
            (Color::White, _) => format!("{number}.{san}"),
            (Color::Black, 0) => format!("{number}…{san}"),
            (Color::Black, _) => san,
        });
        pos.play_unchecked(m);
    }
    words.join(" ")
}

/// "Gaia · depth 22", or the tables': "Syzygy · DTZ 23".
pub fn engine_line(analysis: Option<&Analysis>) -> String {
    match analysis {
        Some(a) if tablebase(a).is_some() => match tablebase(a).flatten() {
            Some(dtz) => format!("{} · {} {dtz}", text::SYZYGY, text::DTZ),
            None => text::SYZYGY.to_string(),
        },
        Some(a) if a.depth > 0 => format!("{} · {} {}", text::GAIA.0, text::DEPTH_LOWER, a.depth),
        _ => format!("{} · {}", text::GAIA.0, text::THINKING_SHORT),
    }
}

/// The best line's distance to zeroing, if the analysis is the tables'.
fn tablebase(analysis: &Analysis) -> Option<Option<u32>> {
    match analysis.lines.first()?.score? {
        Score::Tablebase { dtz, .. } => Some(dtz),
        _ => None,
    }
}

/// The best move of the analysis, in figurines, and its evaluation with the depth:
/// ("♗e7", "+0.32 · depth 22").
pub fn best(position: &Chess, analysis: &Analysis) -> Option<(String, String)> {
    let line = analysis.lines.first()?;
    let &m = line.moves.first()?;
    if !position.is_legal(m) {
        return None;
    }
    let san = figurine(
        &SanPlus::from_move(position.clone(), m).to_string(),
        position.turn(),
    );
    Some((san, kibitz(position, analysis)))
}

/// The evaluation with the depth: "+0.32 · depth 22"; the tables': "1-0 · DTZ 23".
pub fn kibitz(position: &Chess, analysis: &Analysis) -> String {
    let eval = analysis
        .lines
        .first()
        .map(|l| eval_text(l.score, position.turn()))
        .unwrap_or_default();
    match tablebase(analysis) {
        Some(Some(dtz)) => format!("{eval} · {} {dtz}", text::DTZ),
        Some(None) => format!("{eval} · {}", text::SYZYGY),
        None => format!("{eval} · {} {}", text::DEPTH_LOWER, analysis.depth),
    }
}

pub(crate) fn analysis_view(
    position: &Chess,
    analysis: Option<&Analysis>,
    actions: Vec<Action>,
) -> AnalysisView {
    let turn = position.turn();
    AnalysisView {
        eval: analysis
            .and_then(|a| a.lines.first())
            .map(|l| eval_text(l.score, turn))
            .unwrap_or_default(),
        engine: engine_line(analysis),
        to_move: match turn {
            Color::White => text::WHITE_TO_MOVE,
            Color::Black => text::BLACK_TO_MOVE,
        }
        .to_string(),
        white_share: analysis
            .and_then(|a| a.lines.first())
            .map_or(0.5, |l| white_share(l.score, turn)),
        lines: analysis
            .map(|a| {
                a.lines
                    .iter()
                    .map(|l| AnalysisLine {
                        score: eval_text(l.score, turn),
                        moves: match l.score {
                            // The tables' moves, one each, with their distance to zeroing.
                            Some(Score::Tablebase { dtz: Some(dtz), .. }) => {
                                format!("{}  {} {dtz}", line_text(position, &l.moves, 1), text::DTZ)
                            }
                            _ => line_text(position, &l.moves, 8),
                        },
                    })
                    .collect()
            })
            .unwrap_or_default(),
        actions,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use femtochess_core::shakmaty::fen::Fen;
    use femtochess_core::shakmaty::uci::UciMove;
    use femtochess_core::shakmaty::{CastlingMode, Chess};
    use femtochess_engines::Line;

    fn position(fen: &str) -> Chess {
        fen.parse::<Fen>()
            .expect("FEN")
            .into_position(CastlingMode::Standard)
            .expect("legal")
    }

    fn moves(position: &Chess, ucis: &[&str]) -> Vec<Move> {
        let mut pos = position.clone();
        ucis.iter()
            .map(|u| {
                let m = u
                    .parse::<UciMove>()
                    .expect("uci")
                    .to_move(&pos)
                    .expect("legal");
                pos.play_unchecked(m);
                m
            })
            .collect()
    }

    /// The tables' verdict: a result, the distance to zeroing, a full bar for a won ending.
    #[test]
    fn the_tables_verdict() {
        let pos = position("8/8/8/4k3/8/8/8/R3K3 b - - 0 1");
        let analysis = Analysis {
            depth: 0,
            lines: vec![Line {
                score: Some(Score::Tablebase {
                    wdl: -2,
                    dtz: Some(30),
                }),
                moves: moves(&pos, &["e5d4"]),
            }],
        };
        let view = analysis_view(&pos, Some(&analysis), Vec::new());
        assert_eq!(
            (view.eval.as_str(), view.engine.as_str(), view.white_share),
            ("1-0", "Syzygy · DTZ 30", 1.0)
        );
        assert_eq!(view.lines[0].moves, "1…♚d4  DTZ 30");
        assert_eq!(kibitz(&pos, &analysis), "1-0 · DTZ 30");
        let draw = Some(Score::Tablebase { wdl: 0, dtz: None });
        assert_eq!(eval_text(draw, Color::White), "½-½");
        assert_eq!(white_share(draw, Color::White), 0.5);
    }

    #[test]
    fn the_evaluation_bar() {
        assert_eq!(white_share(Some(Score::Centipawns(0)), Color::White), 0.5);
        let up = white_share(Some(Score::Centipawns(300)), Color::White);
        assert!((0.74..0.76).contains(&up), "{up}");
        // The same evaluation, Black to move: Black's.
        let down = white_share(Some(Score::Centipawns(300)), Color::Black);
        assert!((up + down - 1.0).abs() < 1e-6);
        assert_eq!(white_share(Some(Score::Mate(3)), Color::White), 1.0);
        assert_eq!(white_share(Some(Score::Mate(3)), Color::Black), 0.0);
        assert_eq!(white_share(None, Color::White), 0.5);
    }

    #[test]
    fn evaluations_from_whites_side() {
        assert_eq!(
            eval_text(Some(Score::Centipawns(32)), Color::White),
            "+0.32"
        );
        assert_eq!(
            eval_text(Some(Score::Centipawns(32)), Color::Black),
            "-0.32"
        );
        assert_eq!(eval_text(Some(Score::Centipawns(0)), Color::Black), "0.00");
        assert_eq!(eval_text(Some(Score::Mate(3)), Color::White), "#3");
        assert_eq!(eval_text(Some(Score::Mate(2)), Color::Black), "#-2");
        assert_eq!(eval_text(None, Color::White), "");
    }

    /// The mockup's line: Black to move at move 5 of a Ruy Lopez.
    #[test]
    fn lines_numbered_in_figurines() {
        let pos = position("r1bqkb1r/1ppp1ppp/p1n2n2/4p3/B3P3/5N2/PPPP1PPP/RNBQ1RK1 b kq - 5 5");
        let line = moves(&pos, &["f8e7", "f1e1", "b7b5", "a4b3", "d7d6"]);
        assert_eq!(line_text(&pos, &line, 8), "5…♝e7 6.♖e1 b5 7.♗b3 d6");
        let analysis = Analysis {
            depth: 22,
            lines: vec![Line {
                score: Some(Score::Centipawns(-32)),
                moves: line,
            }],
        };
        assert_eq!(
            best(&pos, &analysis),
            Some(("♝e7".to_string(), "+0.32 · depth 22".to_string()))
        );
        let view = analysis_view(&pos, Some(&analysis), Vec::new());
        assert_eq!(
            (
                view.eval.as_str(),
                view.engine.as_str(),
                view.to_move.as_str()
            ),
            ("+0.32", "Gaia · depth 22", "Black to move")
        );
    }

    mod flows {
        use super::*;
        use crate::{Command, Ui, View, view};
        use femtochess_core::board::{Orientation, codes_from_board};
        use femtochess_core::commands::{BoardCommand, Mode};
        use femtochess_core::preferences::{Opponent, Preferences};
        use femtochess_core::session::{Effect, Session, Settings};
        use femtochess_core::shakmaty::{Board, Square};
        use std::time::Duration;

        const T: fn(u64) -> Duration = Duration::from_millis;

        fn started(gaia: bool) -> (Session, Ui) {
            let mut s = Session::new(Settings::default());
            s.on_board(
                &codes_from_board(&Board::new(), Orientation::WhiteBottom),
                T(0),
            );
            let mut available = vec![Opponent::HumanLike];
            if gaia {
                available.push(Opponent::Strong);
            }
            (s, Ui::new(Preferences::default(), available, 1))
        }

        fn e4(s: &mut Session, now: Duration) -> Vec<Effect> {
            let mut board = s.game().current().board().clone();
            let pawn = board.remove_piece_at(Square::E2).expect("pawn");
            board.set_piece_at(Square::E4, pawn);
            s.on_board(&codes_from_board(&board, Orientation::WhiteBottom), now)
        }

        fn analysis_id(effects: &[Effect]) -> u64 {
            effects
                .iter()
                .find_map(|e| match e {
                    Effect::Analyze { id, .. } => Some(*id),
                    _ => None,
                })
                .expect("an analysis")
        }

        fn news(s: &Session, depth: u32, ucis: &[&str], cp: i32) -> Analysis {
            Analysis {
                depth,
                lines: vec![Line {
                    score: Some(Score::Centipawns(cp)),
                    moves: moves(s.game().current(), ucis),
                }],
            }
        }

        /// The white queen on c5: Gaia analyses, its news on the analysis screen; news of a
        /// position no longer on the board are dropped.
        #[test]
        fn analysis_mode_from_the_board() {
            let (mut s, mut ui) = started(true);
            let applied = ui.on_board_command(&mut s, BoardCommand::Mode(Mode::Analysis), T(10));
            assert!(applied.preferences_changed);
            let id = analysis_id(&applied.effects);
            assert_eq!(ui.preferences().mode, Mode::Analysis);
            ui.on_analysis(&s, id, news(&s, 14, &["e2e4", "e7e5"], 31));
            let View::Analysis(a) = view(&s, &ui, "Maia", T(20)) else {
                panic!("the analysis screen")
            };
            assert_eq!(a.eval, "+0.31");
            assert_eq!(a.engine, "Gaia · depth 14");
            assert_eq!(a.lines[0].moves, "1.e4 e5");

            let next = analysis_id(&e4(&mut s, T(1000)));
            ui.on_analysis(&s, id, news(&s, 20, &["e7e5"], 0));
            let View::Analysis(a) = view(&s, &ui, "Maia", T(1010)) else {
                panic!("the analysis screen")
            };
            assert_eq!(a.eval, "", "the old position's news are not shown");
            ui.on_analysis(&s, next, news(&s, 9, &["c7c5"], 20));
            let View::Analysis(a) = view(&s, &ui, "Maia", T(1020)) else {
                panic!("the analysis screen")
            };
            assert_eq!(
                (a.eval.as_str(), a.to_move.as_str()),
                ("-0.20", "Black to move")
            );

            // Back to playing: the analysis stops, Black is the engine's.
            let applied = ui.apply(&mut s, Command::SetMode(Mode::Normal), T(2000));
            assert!(matches!(
                applied.effects.first(),
                Some(Effect::StopAnalysis)
            ));
            assert!(
                applied
                    .effects
                    .iter()
                    .any(|e| matches!(e, Effect::Search { .. }))
            );
        }

        /// The settings' row goes through the modes, Brain first after Normal; Brain thinks on
        /// the player's time.
        #[test]
        fn the_modes_in_turn() {
            let (mut s, mut ui) = started(true);
            let applied = ui.apply(&mut s, Command::NextMode, T(10));
            assert_eq!(ui.preferences().mode, Mode::Brain);
            assert!(matches!(
                applied.effects.as_slice(),
                [Effect::Ponder { .. }]
            ));
            for mode in [
                Mode::Analysis,
                Mode::Kibitz,
                Mode::Observe,
                Mode::Ponder,
                Mode::Normal,
            ] {
                ui.apply(&mut s, Command::NextMode, T(20));
                assert_eq!(ui.preferences().mode, mode);
            }
        }

        #[test]
        fn without_gaia_no_watching() {
            let (mut s, mut ui) = started(false);
            let applied = ui.on_board_command(&mut s, BoardCommand::Mode(Mode::Kibitz), T(10));
            assert!(applied.effects.is_empty());
            assert_eq!(ui.preferences().mode, Mode::Normal);
            assert_eq!(ui.notice(T(20)), Some("Kibitz: needs Gaia's network"));
            let View::Game(g) = view(&s, &ui, "Maia", T(5000)) else {
                panic!("the game")
            };
            assert!(
                g.actions.iter().all(|a| a.command != Command::Hint),
                "no hint without Gaia"
            );
        }

        /// Kibitz: the evaluation and the depth under the last move; ponder: the best move.
        #[test]
        fn kibitz_and_ponder() {
            let (mut s, mut ui) = started(true);
            let id = analysis_id(
                &ui.apply(&mut s, Command::SetMode(Mode::Kibitz), T(10))
                    .effects,
            );
            ui.on_analysis(&s, id, news(&s, 12, &["d2d4"], 25));
            let View::Game(g) = view(&s, &ui, "Maia", T(5000)) else {
                panic!("the game")
            };
            assert_eq!(g.detail, "+0.25 · depth 12");

            ui.apply(&mut s, Command::SetMode(Mode::Ponder), T(6000));
            let id = s.analysis_id();
            ui.on_analysis(&s, id, news(&s, 12, &["g1f3"], 25));
            let View::Game(g) = view(&s, &ui, "Maia", T(9000)) else {
                panic!("the game")
            };
            assert_eq!(
                (g.caption.as_str(), g.headline.as_str()),
                ("Gaia's best move", "♘f3")
            );
        }

        /// Observing: the clocks run, the analysis comes on request.
        #[test]
        fn observing() {
            let (mut s, mut ui) = started(true);
            ui.apply(&mut s, Command::SetMode(Mode::Observe), T(10));
            let View::Game(g) = view(&s, &ui, "Maia", T(5000)) else {
                panic!("the game")
            };
            assert_eq!(g.actions[0].command, Command::ShowAnalysis);
            ui.apply(&mut s, Command::ShowAnalysis, T(5100));
            let View::Analysis(a) = view(&s, &ui, "Maia", T(5200)) else {
                panic!("the analysis on request")
            };
            assert_eq!(a.actions[0].command, Command::CloseAnalysis);
            ui.apply(&mut s, Command::CloseAnalysis, T(5300));
            assert!(matches!(view(&s, &ui, "Maia", T(5400)), View::Game(_)));
        }

        /// A hint against the engine: Gaia's move for the player, until they play.
        #[test]
        fn a_hint() {
            let (mut s, mut ui) = started(true);
            let View::Game(g) = view(&s, &ui, "Maia", T(5000)) else {
                panic!("the game")
            };
            assert_eq!(g.actions[0].command, Command::Hint);
            let applied = ui.apply(&mut s, Command::Hint, T(5100));
            let Some(Effect::Hint { id, .. }) = applied.effects.first() else {
                panic!("a hint search")
            };
            let best = moves(s.game().current(), &["g1f3"])[0];
            ui.on_hint(&s, *id, best);
            let View::Game(g) = view(&s, &ui, "Maia", T(9000)) else {
                panic!("the game")
            };
            assert_eq!(g.detail, "Hint: ♘f3");
            e4(&mut s, T(10_000));
            let View::Game(g) = view(&s, &ui, "Maia", T(14_000)) else {
                panic!("the game")
            };
            assert_ne!(g.detail, "Hint: ♘f3", "no longer once played");
        }
    }
}
