//! What Gaia sees, while it watches (PicoChess's analysis, kibitz, observe and ponder modes) or
//! when the player asks for a hint: the evaluation from White's side, the depth, its best lines.
//! Never in an online game: the session gives no analysis there.

use femtochess_core::shakmaty::san::SanPlus;
use femtochess_core::shakmaty::uci::UciMove;
use femtochess_core::shakmaty::{Chess, Color, EnPassantMode, Move, Position};
use femtochess_engines::{Analysis, Line, Score};
use femtochess_lichess::analysis::{
    Ask, Category, CloudEval, Explorer, Help, TablebaseAnswer, rating_group,
};
use femtochess_otree::{Header as TreeHeader, Results as TreeResults, TreeMove};

use crate::{Action, Language, figurine, text};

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
    /// Lichess's help, under the lines: its players' moves, or its cloud evaluation.
    pub lichess: Option<LichessSection>,
    pub actions: Vec<Action>,
}

/// Lichess's part of the analysis screen.
#[derive(Clone, Debug, PartialEq)]
pub struct LichessSection {
    /// "Lichess 1400–1599 · 12 345 games", "Lichess cloud · depth 60".
    pub title: String,
    pub rows: Vec<LichessRow>,
}

/// A move its players played (with its share, as a bar), or a cloud line.
#[derive(Clone, Debug, PartialEq)]
pub struct LichessRow {
    /// The move, or the line's evaluation.
    pub label: String,
    /// "38%", or the line's moves.
    pub text: String,
    /// The move's share of the games, 0 to 1; none for a line.
    pub share: Option<f32>,
}

/// What to ask Lichess about the position on the board, while Gaia watches: its tablebase up
/// to 7 pieces; else its players' moves in the opening (signed in, the player's rating group),
/// and its cloud evaluation.
pub(crate) fn ask(position: &Chess, signed_in: bool, elo: u32) -> Ask {
    let pieces = position.board().occupied().count();
    Ask {
        fen: femtochess_core::shakmaty::fen::Fen::from_position(position, EnPassantMode::Legal)
            .to_string(),
        tablebase: pieces <= 7,
        explorer: (signed_in && pieces > 7 && position.fullmoves().get() <= 25).then_some(elo),
    }
}

/// The moves of a UCI line from `position`, as far as they are legal.
fn uci_moves(position: &Chess, ucis: impl IntoIterator<Item = impl AsRef<str>>) -> Vec<Move> {
    let mut pos = position.clone();
    let mut moves = Vec::new();
    for uci in ucis {
        let Some(m) = UciMove::from_ascii(uci.as_ref().as_bytes())
            .ok()
            .and_then(|u| u.to_move(&pos).ok())
        else {
            break;
        };
        moves.push(m);
        pos.play_unchecked(m);
    }
    moves
}

/// A tablebase category as the tables' verdict: 2 a win … −2 a loss.
fn category_wdl(category: &Category) -> Option<i8> {
    Some(match category {
        Category::Win => 2,
        Category::CursedWin | Category::MaybeWin => 1,
        Category::Draw => 0,
        Category::BlessedLoss | Category::MaybeLoss => -1,
        Category::Loss => -2,
        Category::Unknown | Category::Other(_) => return None,
    })
}

/// Lichess's tablebase as an analysis: each move with its verdict for its player.
pub(crate) fn tablebase_analysis(position: &Chess, answer: &TablebaseAnswer) -> Option<Analysis> {
    category_wdl(&answer.category)?;
    let lines: Vec<Line> = answer
        .moves
        .iter()
        .filter_map(|m| {
            let theirs = category_wdl(&m.category)?;
            let moves = uci_moves(position, [&m.uci]);
            (!moves.is_empty()).then(|| Line {
                score: Some(Score::Tablebase {
                    wdl: -theirs,
                    dtz: m.dtz.map(|d| d.unsigned_abs() + 1).filter(|_| theirs != 0),
                }),
                moves,
            })
        })
        .collect();
    (!lines.is_empty()).then_some(Analysis { depth: 0, lines })
}

/// The section of Lichess's players: the moves played most, with their share.
fn players_section(
    lang: Language,
    position: &Chess,
    explorer: &Explorer,
    elo: u32,
) -> Option<LichessSection> {
    let games = explorer.games();
    if games == 0 || explorer.moves.is_empty() {
        return None;
    }
    let (low, high) = rating_group(elo);
    let band = band_text(low, high);
    Some(LichessSection {
        title: format!("{} {band} · {}", text::LICHESS, text::games(lang, games)),
        rows: explorer
            .moves
            .iter()
            .take(2)
            .map(|m| {
                let share = m.games() as f32 / games as f32;
                LichessRow {
                    label: figurine(&m.san, position.turn()),
                    text: text::percent(lang, share * 100.0),
                    share: Some(share),
                }
            })
            .collect(),
    })
}

/// "1400–1599", "2500+".
fn band_text(low: u32, high: Option<u32>) -> String {
    match high {
        Some(high) => format!("{low}–{high}"),
        None => format!("{low}+"),
    }
}

/// Games of the player's band below which the tree's section counts all players.
const BAND_GAMES: u64 = 20;

/// The section of the card's opening tree: the moves players of the player's rating band
/// played most here, and how often; all players' when that band played here too rarely.
pub(crate) fn tree_section(
    lang: Language,
    position: &Chess,
    moves: &[TreeMove],
    header: &TreeHeader,
    rating: u32,
) -> Option<LichessSection> {
    let band = header.band(rating);
    let in_band = |m: &TreeMove| m.bands.get(band).map_or(0, TreeResults::games);
    let by_band = moves.iter().map(in_band).sum::<u64>() >= BAND_GAMES;
    let games_of = |m: &TreeMove| {
        if by_band {
            in_band(m)
        } else {
            m.total().games()
        }
    };
    let games: u64 = moves.iter().map(games_of).sum();
    if games == 0 {
        return None;
    }
    let mut ranked: Vec<&TreeMove> = moves.iter().collect();
    ranked.sort_by_key(|m| std::cmp::Reverse(games_of(m)));
    let who = if by_band {
        let (low, high) = header.band_range(band);
        format!(
            "{} {}",
            text::players(lang),
            band_text(u32::from(low), high.map(u32::from))
        )
    } else {
        text::players(lang)
    };
    Some(LichessSection {
        title: format!("{who} · {}", text::games(lang, games)),
        rows: ranked
            .iter()
            .take(2)
            .map(|m| {
                let share = games_of(m) as f32 / games as f32;
                let san = SanPlus::from_move(position.clone(), m.mv).to_string();
                LichessRow {
                    label: figurine(&san, position.turn()),
                    text: text::percent(lang, share * 100.0),
                    share: Some(share),
                }
            })
            .collect(),
    })
}

/// The section of Lichess's cloud evaluation: its best line.
fn cloud_section(lang: Language, position: &Chess, cloud: &CloudEval) -> Option<LichessSection> {
    let best = cloud.pvs.first()?;
    let score = match (best.cp, best.mate) {
        (_, Some(mate)) => Score::Mate(mate),
        (Some(cp), None) => Score::Centipawns(cp),
        (None, None) => return None,
    };
    let moves = uci_moves(position, best.moves.split_whitespace());
    Some(LichessSection {
        title: format!(
            "{} · {}",
            text::lichess_cloud(lang),
            text::depth_value(lang, cloud.depth)
        ),
        rows: vec![LichessRow {
            label: eval_text(Some(score), position.turn()),
            text: line_text(position, &moves, 6),
            share: None,
        }],
    })
}

/// Lichess's section: its players first, else its cloud.
pub(crate) fn lichess_section(
    lang: Language,
    position: &Chess,
    help: &Help,
    elo: u32,
) -> Option<LichessSection> {
    help.explorer
        .as_ref()
        .and_then(|e| players_section(lang, position, e, elo))
        .or_else(|| {
            help.cloud
                .as_ref()
                .and_then(|c| cloud_section(lang, position, c))
        })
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
pub(crate) fn line_text(position: &Chess, moves: &[Move], count: usize) -> String {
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
pub(crate) fn engine_line(lang: Language, analysis: Option<&Analysis>) -> String {
    match analysis {
        Some(a) if tablebase(a).is_some() => match tablebase(a).flatten() {
            Some(dtz) => format!("{} · {} {dtz}", text::SYZYGY, text::DTZ),
            None => text::SYZYGY.to_string(),
        },
        Some(a) if a.depth > 0 => format!("{} · {}", text::GAIA, text::depth_value(lang, a.depth)),
        _ => format!("{} · {}", text::GAIA, text::thinking_short(lang)),
    }
}

/// The best line's distance to zeroing, if the analysis is the tables'.
#[expect(
    clippy::option_option,
    reason = "asked or not, and what for: a type of its own comes with #285"
)]
fn tablebase(analysis: &Analysis) -> Option<Option<u32>> {
    match analysis.lines.first()?.score? {
        Score::Tablebase { dtz, .. } => Some(dtz),
        _ => None,
    }
}

/// The best move of the analysis, in figurines, and its evaluation with the depth:
/// ("♗e7", "+0.32 · depth 22").
pub(crate) fn best(
    lang: Language,
    position: &Chess,
    analysis: &Analysis,
) -> Option<(String, String)> {
    let line = analysis.lines.first()?;
    let &m = line.moves.first()?;
    if !position.is_legal(m) {
        return None;
    }
    let san = figurine(
        &SanPlus::from_move(position.clone(), m).to_string(),
        position.turn(),
    );
    Some((san, kibitz(lang, position, analysis)))
}

/// The evaluation with the depth: "+0.32 · depth 22"; the tables': "1-0 · DTZ 23".
pub(crate) fn kibitz(lang: Language, position: &Chess, analysis: &Analysis) -> String {
    let eval = analysis
        .lines
        .first()
        .map(|l| eval_text(l.score, position.turn()))
        .unwrap_or_default();
    match tablebase(analysis) {
        Some(Some(dtz)) => format!("{eval} · {} {dtz}", text::DTZ),
        Some(None) => format!("{eval} · {}", text::SYZYGY),
        None => format!("{eval} · {}", text::depth_value(lang, analysis.depth)),
    }
}

pub(crate) fn analysis_view(
    lang: Language,
    position: &Chess,
    analysis: Option<&Analysis>,
    lichess: Option<LichessSection>,
    actions: Vec<Action>,
) -> AnalysisView {
    let turn = position.turn();
    AnalysisView {
        eval: analysis
            .and_then(|a| a.lines.first())
            .map(|l| eval_text(l.score, turn))
            .unwrap_or_default(),
        engine: engine_line(lang, analysis),
        to_move: match turn {
            Color::White => text::white_to_move(lang),
            Color::Black => text::black_to_move(lang),
        },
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
        lichess,
        actions,
    }
}

#[cfg(test)]
mod tests;
