//! The tutor (#90): the player's mistakes caught as they are played, PicoTutor's watcher
//! (PicoChess's `picotutor.py`, [`judge`]); what players of the player's rating play here, from
//! Maia's policy or the card's opening tree; the marks and comments written into the saved game.
//!
//! **Levels** ([`TutorLevel`]): off (by default, as PicoChess's); the mistakes, a `?` or `??`
//! stopping the game on the tutor's screen (Take back, Keep it) and said with the voice, a `?!`
//! only said and shown in the game's news; and, after each of the player's moves, the share of
//! players of their rating who play it, in the game's news. Every level but off writes its marks
//! (the six of PicoTutor, `!!`, `!` and `!?` only there) and comments in the saved game.
//!
//! **Where**: against an engine (the player's moves), and in Observe (two players on the board,
//! both sides judged); never online, nor while a phone app uses the board (fair play), nor while
//! Gaia shows its own view (the analysis, kibitz and ponder modes).
//!
//! **The engines** ([`sources`], the one place that decides it): the judge is Gaia, or the
//! computer of the network in its place, as the opponent or beside it; the players' share comes
//! from Maia (the opponent, or one of the tutor's own) or from the opening tree. The PC and the
//! CoreP4X (Maia in int8 there, #155) hold Maia and Gaia together: the whole tutor. A device
//! where they do not fit together (`Capabilities::maia_and_gaia` false) gives no verdict against
//! Maia but a computer's, and the share only from the tree against the others.
//!
//! **The judge's time**: it analyses the position the player moves from while they think
//! ([`judge::LINES`] lines, to [`judge::DEEP_DEPTH`]), as Gaia thinks on the player's time in
//! the Brain mode, and never while the opponent searches: a move among its lines is judged at
//! once; one outside them by the position pair, the score after the move coming from the
//! opponent's own search when it is the judge, else from a short search of the judge's once the
//! opponent has answered (PicoChess's delayed evaluation). The application runs these searches
//! ([`Ui::tutor_work`]), and the stop that ends each.

pub mod judge;

use std::time::Duration;

use femtochess_core::commands::Mode;
use femtochess_core::game::Game;
use femtochess_core::pgn::Annotation;
use femtochess_core::preferences::{ELO_MAX, ELO_MIN, Opponent, TutorLevel};
use femtochess_core::session::{FinishedGame, NOTE_DURATION, Phase, Session};
use femtochess_core::shakmaty::san::SanPlus;
use femtochess_core::shakmaty::{Chess, Color, Move, Position};
use femtochess_engines::{Analysis, Score};
use femtochess_platform::Part;

use crate::{Action, BoardView, Command, Language, Mark as SquareMark, Ui, figurine, text};
use judge::{DEEP_DEPTH, Evidence, LINES, LOW_DEPTH, MIN_DEPTH, Shallow};
pub use judge::{Mark, Reason};

/// Games of the player's rating band the opening tree must hold in a position for its share.
const TREE_GAMES: u64 = 20;
/// The moves of a better line written in the saved game.
const VARIATION_PLIES: usize = 6;

/// What the device has for the tutor, as [`sources`] reads it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Have {
    /// The opponent that plays.
    pub plays: Opponent,
    /// Maia's weights are there: the human-like opponent is Maia (else the provisional engine).
    pub maia: bool,
    /// Gaia's network is on the card.
    pub gaia: bool,
    /// A computer of the network serves an engine in Gaia's place (and the network is there).
    pub computer: bool,
    /// Maia and Gaia fit in memory together (`Capabilities::maia_and_gaia`).
    pub together: bool,
    /// Gaia watches (Observe): its analysis of every position is already there.
    pub watching: bool,
}

/// Who judges the moves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Judge {
    /// The opponent's own engine: Gaia, or the computer of the network in its place.
    Opponent,
    /// Gaia beside the opponent (the computer of the network in its place, if one is chosen).
    Beside,
    /// The computer of the network alone, beside Maia: Gaia does not fit beside it.
    Computer,
    /// The engine watching, whose analysis of each position is already there (Observe).
    Watching,
    /// None, and why.
    Missing(Missing),
}

/// Why there is no verdict.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Missing {
    /// No Gaia's network on the card, and no computer of the network in its place.
    Gaia,
    /// Gaia does not fit beside Maia on this device, and no computer of the network is chosen.
    Room,
}

/// Where the players' share comes from: the opening tree while it knows the position, and Maia.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShareFrom {
    /// Maia, the opponent.
    Opponent,
    /// A Maia of the tutor's own, beside the opponent.
    Beside,
    /// The tree only.
    Tree,
}

/// What the tutor uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sources {
    pub judge: Judge,
    pub share: ShareFrom,
}

/// The engines the tutor may use: decided here only. `together` on the PC and on the CoreP4X,
/// where Maia's int8 weights (5.1 MiB, #155) leave room for Gaia; a device without the room for
/// both gets the rest.
pub fn sources(have: Have) -> Sources {
    let maia_plays = have.plays == Opponent::HumanLike && have.maia;
    let strong = have.gaia || have.computer;
    let judge = if have.watching {
        if strong {
            Judge::Watching
        } else {
            Judge::Missing(Missing::Gaia)
        }
    } else {
        match have.plays {
            Opponent::Strong if strong => Judge::Opponent,
            _ if maia_plays && have.gaia && have.together => Judge::Beside,
            _ if maia_plays && have.computer => Judge::Computer,
            _ if maia_plays && have.gaia => Judge::Missing(Missing::Room),
            _ if strong => Judge::Beside,
            _ => Judge::Missing(Missing::Gaia),
        }
    };
    // Maia stays in memory beside a Gaia only when both fit; a Maia of the tutor's own too.
    let gaia_beside = have.gaia && matches!(judge, Judge::Watching | Judge::Beside);
    let share = if maia_plays && (have.together || !gaia_beside) {
        ShareFrom::Opponent
    } else if have.maia && have.together {
        ShareFrom::Beside
    } else {
        ShareFrom::Tree
    };
    Sources { judge, share }
}

/// A move's share of the players.
#[derive(Clone, Debug, PartialEq)]
pub struct PlayersShare {
    /// From 0 to 1.
    pub share: f32,
    /// Their rating: "1500", or the tree's band "1400–1599".
    pub rating: String,
    /// The player's own rating, which the band holds: the game's news says it, its line short.
    pub near: u32,
    /// From Maia's policy (else from the opening tree).
    pub maia: bool,
}

/// The verdict on a move.
#[derive(Clone, Debug, PartialEq)]
pub struct Verdict {
    pub mark: Option<Mark>,
    /// The best line's score before the move, and the move's own (unknown when only the bound of
    /// the lines is), for the side who played it.
    pub before: Score,
    pub after: Option<Score>,
    /// The best line, from the position before the move; empty when the move is the best.
    pub best: Vec<Move>,
    /// The opponent's best answer to the move, and what follows: the threat first.
    pub reply: Vec<Move>,
    pub reason: Option<Reason>,
    /// The lower depth of the two evaluations.
    pub depth: u32,
    /// The move's own value at depth, for the next move's history (`?!`, `!?`).
    played: Option<i32>,
}

/// What the voice says of a verdict ([`Ui::take_tutor_said`]).
#[derive(Clone, Debug, PartialEq)]
pub struct Said {
    pub mark: Mark,
    /// The opponent's threat, in the position after the move.
    pub threat: Option<(Chess, Move)>,
    /// The better move, in the position before.
    pub better: Option<(Chess, Move)>,
}

/// The tutor's screen (mock-up "Tutor"): the mark, the evaluation before and after, a small board
/// with the threat or the better move, the move and why it is bad, what players of the player's
/// rating play, and Take back or Keep it.
#[derive(Clone, Debug, PartialEq)]
pub struct TutorView {
    /// "??", "?".
    pub mark: String,
    /// "Blunder".
    pub name: String,
    /// "+0.3 → −2.6", from White's side.
    pub eval: String,
    /// After the move with the threat (a coral arrow), else before it with the better move.
    pub board: BoardView,
    pub threat: bool,
    /// The move, in figurines: "♘xe5".
    pub san: String,
    /// "loses a piece".
    pub reason: String,
    /// "Threat …♞xe5", or "Better ♗b5".
    pub line: String,
    /// "6% of players at 1500 play it", or nothing.
    pub players: String,
    /// Take back (the game's takeback), Keep it.
    pub actions: Vec<Action>,
}

/// What the judge should work on now ([`Ui::tutor_work`]).
#[derive(Clone, Debug, PartialEq)]
pub enum JudgeWork {
    /// The best lines of the position the player moves from, the position at `ply` in the game
    /// (the engine's move to play counted), to [`judge::DEEP_DEPTH`] or until stopped.
    Lines {
        ply: usize,
        position: Chess,
        history: Vec<Chess>,
        lines: usize,
        /// Until stopped (Brain: the opponent thinking on the player's time as usual).
        infinite: bool,
        depth: u32,
    },
    /// The score of the position after a player's move (at `ply`), for its delayed verdict: one
    /// line, to [`judge::MIN_DEPTH`].
    After {
        ply: usize,
        position: Chess,
        history: Vec<Chess>,
        depth: u32,
    },
}

/// What Maia should give the tutor now: its policy for the position at `ply`.
#[derive(Clone, Debug, PartialEq)]
pub struct ShareWork {
    pub ply: usize,
    pub position: Chess,
    pub history: Vec<Chess>,
    /// The player's rating, the opponent's.
    pub ratings: (u32, u32),
}

/// The tutor's work now.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TutorWork {
    pub judge: Option<JudgeWork>,
    pub share: Option<ShareWork>,
}

/// How the engines' news came.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lines {
    /// A MultiPV analysis: the judge's lines, or the engine watching.
    Many,
    /// A one-line search: the opponent's own, or the judge's after a move.
    One,
}

/// What the engines saw of a position of the game.
#[derive(Clone, Debug)]
struct Seen {
    position: Chess,
    /// The deepest of the MultiPV analysis's news.
    lines: Option<Analysis>,
    /// The same analysis at first sight (its last news at [`judge::LOW_DEPTH`] or less).
    shallow: Option<Analysis>,
    /// A one-line search's.
    single: Option<Analysis>,
    policy: Option<Vec<(Move, f32)>>,
    /// The judge's one-line search of it is over (its score deep enough, or none came: a
    /// computer that did not answer): it is not asked again.
    searched: bool,
    /// The opening tree's moves there, once read (none: not read yet).
    tree: Option<Vec<femtochess_otree::TreeMove>>,
}

impl Seen {
    fn new(position: Chess) -> Seen {
        Seen {
            position,
            lines: None,
            shallow: None,
            single: None,
            policy: None,
            searched: false,
            tree: None,
        }
    }

    /// The position's score (the side to move's), its best line and its depth, from the deepest
    /// of what was seen; a table's verdict counts as deep.
    fn score(&self) -> Option<(Score, Vec<Move>, u32)> {
        [self.lines.as_ref(), self.single.as_ref()]
            .into_iter()
            .flatten()
            .filter_map(|a| {
                let (score, moves) = judge::best_line(a)?;
                let depth = match score {
                    Score::Tablebase { .. } => u32::MAX,
                    _ => a.depth,
                };
                Some((score, moves.to_vec(), depth))
            })
            .max_by_key(|(_, _, depth)| *depth)
    }
}

/// Where a judged move stands.
#[derive(Clone, Debug)]
enum State {
    /// Outside the judge's lines: waiting for the score after it. `bound`: how much it loses at
    /// least (the best line's value less the lowest line's), when all the lines were there.
    Pending {
        bound: Option<i32>,
        before: Score,
        best: Vec<Move>,
        depth: u32,
    },
    Done(Verdict),
    /// Not judged: the judge had not seen enough when it was played.
    Unrated,
}

/// A move of the game the tutor judged.
#[derive(Clone, Debug)]
struct Judged {
    m: Move,
    before: Chess,
    state: State,
    share: Option<PlayersShare>,
}

/// The tutor's own state, for the game on the board.
#[derive(Clone, Debug, Default)]
pub(crate) struct Tutor {
    /// The session's game the records are of.
    game: u64,
    /// The game's moves followed so far.
    plies: usize,
    /// What the engines saw of each position, by its place in the game.
    seen: Vec<Option<Seen>>,
    /// Each judged move, by its place.
    moves: Vec<Option<Judged>>,
    /// The move whose verdict the tutor's screen shows.
    screen: Option<usize>,
    /// Verdicts for the voice, until the application takes them.
    said: Vec<Said>,
    /// The verdict missing said once in this game.
    told: bool,
}

impl Tutor {
    fn seen_at(&mut self, ply: usize, position: &Chess) -> &mut Seen {
        if self.seen.len() <= ply {
            self.seen.resize(ply + 1, None);
        }
        let slot = &mut self.seen[ply];
        if slot.as_ref().is_none_or(|s| &s.position != position) {
            *slot = Some(Seen::new(position.clone()));
        }
        slot.get_or_insert_with(|| Seen::new(position.clone()))
    }

    fn seen(&self, ply: usize, position: &Chess) -> Option<&Seen> {
        self.seen
            .get(ply)?
            .as_ref()
            .filter(|s| &s.position == position)
    }

    fn judged(&self, ply: usize) -> Option<&Judged> {
        self.moves.get(ply)?.as_ref()
    }

    /// The value of the same side's previous move judged at depth, for `?!` and `!?`.
    fn history(&self, ply: usize) -> Option<i32> {
        let Some(State::Done(verdict)) = self.judged(ply.checked_sub(2)?).map(|j| &j.state) else {
            return None;
        };
        verdict.played.filter(|_| verdict.depth >= MIN_DEPTH)
    }
}

/// The share of `m` among the moves Maia expects (its probabilities).
fn policy_share(policy: &[(Move, f32)], m: Move) -> Option<f32> {
    policy.iter().find(|(o, _)| *o == m).map(|&(_, p)| p)
}

/// A score from White's side, in pawns with one decimal: "+0.3", "−2.6" (a true minus sign),
/// "#3"; the tables' "1-0", "½-½".
pub fn pawns(score: Score, mover: Color) -> String {
    let text = match score {
        Score::Centipawns(cp) => {
            let cp = if mover == Color::White { cp } else { -cp };
            if cp.abs() >= 10_000 {
                crate::analysis::eval_text(Some(score), mover)
            } else if cp.abs() < 5 {
                "0.0".to_string()
            } else {
                format!("{:+.1}", f64::from(cp) / 100.0)
            }
        }
        other => crate::analysis::eval_text(Some(other), mover),
    };
    text.replace('-', "\u{2212}")
        .replace("1\u{2212}0", "1-0")
        .replace("0\u{2212}1", "0-1")
}

/// The evaluation before and after a move, from White's side: "+0.3 → −2.6".
fn eval_line(verdict: &Verdict, mover: Color) -> String {
    let before = pawns(verdict.before, mover);
    match verdict.after {
        Some(after) => format!("{before} → {}", pawns(after, mover)),
        None => before,
    }
}

/// A share in percent: one decimal under 1%, "<0.1%" under its half (none for none), else
/// none.
fn percent(lang: Language, share: f32) -> String {
    let percent = f64::from(share) * 100.0;
    let written = |value: f64, places: usize| {
        lang.format("percent", &[("percent", text::Arg::Decimal(value, places))])
    };
    if percent > 0.0 && percent < 0.05 {
        format!("<{}", written(0.1, 1))
    } else if percent > 0.0 && percent < 0.95 {
        written(percent, 1)
    } else {
        written(percent, 0)
    }
}

/// "6% of players at 1400–1599 play it": the tutor's screen's, the saved game's.
pub fn players_text(lang: Language, share: &PlayersShare) -> String {
    text::tutor_players(lang, &percent(lang, share.share), &share.rating)
}

/// "6% of players at 1500 play it", at the player's own rating: the game's news, on one line.
pub fn players_news(lang: Language, share: &PlayersShare) -> String {
    text::tutor_players(lang, &percent(lang, share.share), &share.near.to_string())
}

/// The games of a rating band the tree has in a position: of each of its moves, all of them, and
/// the band.
type Band = (Vec<(Move, u64)>, u64, usize);

/// The rating band's text: "1400–1599", "2500+".
fn band_text(low: u16, high: Option<u16>) -> String {
    match high {
        Some(high) => format!("{low}–{high}"),
        None => format!("{low}+"),
    }
}

impl Ui {
    /// The tutor's level.
    pub fn tutor_level(&self) -> TutorLevel {
        self.prefs.tutor
    }

    /// Whether Maia's weights are there: the human-like opponent is Maia (set by the
    /// application, which reads the card).
    pub fn set_maia(&mut self, there: bool) {
        self.maia = there;
    }

    /// What the device has for the tutor, for the opponent `plays` in `mode`.
    pub(crate) fn have(&self, plays: Opponent, mode: Mode) -> Have {
        Have {
            plays,
            maia: self.maia,
            gaia: self.available.contains(&Opponent::Strong),
            computer: self.prefs.computer.is_some() && self.missing(Part::Wifi).is_none(),
            together: self.capabilities.maia_and_gaia,
            watching: mode == Mode::Observe,
        }
    }

    /// The engines the tutor uses in the session's game.
    pub fn tutor_sources(&self, session: &Session) -> Sources {
        sources(self.have(self.plays(), session.mode()))
    }

    /// Whether the tutor works in the session's game: on, against an engine (Normal, Brain) or
    /// in Observe; never online, nor with a phone app, nor while Gaia shows its own view, nor on a
    /// recorded game being replayed.
    pub fn tutor_on(&self, session: &Session) -> bool {
        self.prefs.tutor != TutorLevel::Off
            && !session.remote()
            && self.online_in_progress(session).is_none()
            && !self.phone_mode()
            && matches!(session.mode(), Mode::Normal | Mode::Brain | Mode::Observe)
            && !session.suspended()
            && !session.replaying()
            && session.interrupted_offer().is_none()
            && matches!(
                session.phase(),
                Phase::HumanToMove | Phase::EngineThinking | Phase::EngineMoveToPlay(_)
            )
    }

    /// Whether the tutor judges the moves of the side to move in `position`.
    fn judges(session: &Session, position: &Chess) -> bool {
        session.mode() == Mode::Observe || position.turn() == session.human()
    }

    /// The player's rating and the opponent's, for Maia's policy: the opponent's is Maia's level,
    /// a vintage program's catalogue rating, the top of Maia's range for Gaia, else the
    /// player's own.
    fn tutor_ratings(&self, session: &Session) -> (u32, u32) {
        let player = self.player_rating().elo;
        if session.mode() == Mode::Observe {
            return (player, player);
        }
        let opponent = match self.plays() {
            Opponent::HumanLike if self.maia => self.prefs.elo,
            Opponent::Strong => ELO_MAX,
            Opponent::Vintage => femtochess_core::vintage::PROGRAMS
                .iter()
                .find(|p| p.set == self.prefs.vintage)
                .and_then(|p| p.elo)
                .map_or(player, |elo| u32::from(elo).clamp(ELO_MIN, ELO_MAX)),
            Opponent::HumanLike => player,
        };
        (player, opponent)
    }

    /// The position the player moves from next, and its place in the game: the current one on
    /// their turn, the one after the engine's move while it is to be played.
    fn next_position(session: &Session) -> Option<(usize, Chess, Vec<Chess>)> {
        let game = session.game();
        let mut history = game.positions().to_vec();
        let (ply, position) = match session.phase() {
            Phase::HumanToMove => (game.ply_count(), game.current().clone()),
            Phase::EngineMoveToPlay(m) => {
                let mut after = game.current().clone();
                after.play_unchecked(m);
                history.push(after.clone());
                (game.ply_count() + 1, after)
            }
            _ => return None,
        };
        Ui::judges(session, &position).then_some((ply, position, history))
    }

    /// What the tutor's engines should work on now: the judge, the position the player moves
    /// from (or, before it, the position after a move waiting for its verdict); Maia, its
    /// policy there. The application runs it (never while the opponent searches) and stops it.
    pub fn tutor_work(&self, session: &Session) -> TutorWork {
        if !self.tutor_on(session) || self.tutor.game != session.game_id() {
            return TutorWork::default();
        }
        let sources = self.tutor_sources(session);
        let game = session.game();
        let mut work = TutorWork::default();
        if matches!(sources.judge, Judge::Beside | Judge::Computer) {
            // The latest move waiting for the score after it.
            let waiting = (0..game.ply_count()).rev().find(|&i| {
                matches!(
                    self.tutor.judged(i),
                    Some(Judged {
                        state: State::Pending { .. },
                        ..
                    })
                )
            });
            if let Some(i) = waiting {
                let after = &game.positions()[i + 1];
                let seen = self.tutor.seen(i + 1, after);
                let scored = seen
                    .and_then(Seen::score)
                    .is_some_and(|(_, _, depth)| depth >= MIN_DEPTH);
                if !scored && !seen.is_some_and(|s| s.searched) {
                    work.judge = Some(JudgeWork::After {
                        ply: i + 1,
                        position: after.clone(),
                        history: game.positions()[..=i + 1].to_vec(),
                        depth: MIN_DEPTH,
                    });
                }
            }
        }
        let Some((ply, position, history)) = Ui::next_position(session) else {
            return work;
        };
        let seen = self.tutor.seen(ply, &position);
        let brain = session.mode() == Mode::Brain;
        let done = seen
            .and_then(|s| s.lines.as_ref())
            .is_some_and(|a| a.depth >= DEEP_DEPTH);
        if work.judge.is_none()
            && matches!(
                sources.judge,
                Judge::Opponent | Judge::Beside | Judge::Computer
            )
            && (!done || brain)
        {
            work.judge = Some(JudgeWork::Lines {
                ply,
                position: position.clone(),
                history: history.clone(),
                lines: LINES,
                infinite: brain && sources.judge == Judge::Opponent,
                depth: DEEP_DEPTH,
            });
        }
        // Maia's policy even where the tree knows the position: the tree leaves the rare moves out.
        let known = seen.is_some_and(|s| s.policy.is_some());
        if !known && sources.share != ShareFrom::Tree {
            work.share = Some(ShareWork {
                ply,
                position,
                history,
                ratings: self.tutor_ratings(session),
            });
        }
        work
    }

    /// Whether the opponent's search of the position at `ply` should tell its line to the tutor
    /// (the opponent judging: the score after the player's move).
    pub fn tutor_hears_opponent(&self, session: &Session) -> bool {
        self.tutor_on(session) && self.tutor_sources(session).judge == Judge::Opponent
    }

    /// News of the engines for the position at `ply` (its lines, as `kind`).
    pub fn on_tutor_lines(
        &mut self,
        ply: usize,
        position: &Chess,
        analysis: Analysis,
        kind: Lines,
    ) {
        let seen = self.tutor.seen_at(ply, position);
        match kind {
            Lines::Many => {
                if analysis.depth <= LOW_DEPTH {
                    seen.shallow = Some(analysis.clone());
                }
                if seen
                    .lines
                    .as_ref()
                    .is_none_or(|a| analysis.depth >= a.depth)
                {
                    seen.lines = Some(analysis);
                }
            }
            Lines::One => {
                if seen
                    .single
                    .as_ref()
                    .is_none_or(|a| analysis.depth >= a.depth)
                {
                    seen.single = Some(analysis);
                }
            }
        }
    }

    /// Maia's policy for the position at `ply`.
    /// The judge's one-line search of the position at `ply` is over: not asked again.
    pub fn on_tutor_searched(&mut self, ply: usize, position: &Chess) {
        self.tutor.seen_at(ply, position).searched = true;
    }

    pub fn on_tutor_policy(&mut self, ply: usize, position: &Chess, moves: Vec<(Move, f32)>) {
        self.tutor.seen_at(ply, position).policy = Some(moves);
    }

    /// The players' share of `m` in `before`, at the player's rating: the opening tree's band
    /// while it has enough games there, and the move (the tree leaves out the moves played less
    /// than its minimum); else Maia's policy; else the tree's none.
    fn players_share(&self, ply: usize, before: &Chess, m: Move) -> Option<PlayersShare> {
        let rating = self.player_rating().elo;
        let tree = self.tree_share(ply, before, m, rating);
        if let Some((share, low, high, true)) = tree {
            return Some(PlayersShare {
                share,
                rating: band_text(low, high),
                near: rating,
                maia: false,
            });
        }
        if let Some(policy) = self
            .tutor
            .seen(ply, before)
            .and_then(|s| s.policy.as_deref())
        {
            return Some(PlayersShare {
                share: policy_share(policy, m).unwrap_or(0.0),
                rating: rating.to_string(),
                near: rating,
                maia: true,
            });
        }
        tree.map(|(share, low, high, _)| PlayersShare {
            share,
            rating: band_text(low, high),
            near: rating,
            maia: false,
        })
    }

    /// Reads the opening tree's moves in the position at `ply` once: the card is read once a
    /// position, not at every tick.
    fn read_tree(&mut self, ply: usize, position: &Chess) {
        let Some((tree, _)) = self.tree.as_ref() else {
            return;
        };
        if self
            .tutor
            .seen(ply, position)
            .is_some_and(|s| s.tree.is_some())
        {
            return;
        }
        let moves = tree
            .lock()
            .ok()
            .and_then(|mut t| t.moves(position).ok())
            .unwrap_or_default();
        self.tutor.seen_at(ply, position).tree = Some(moves);
    }

    /// The games of `rating`'s band the tree has of each of its moves in the position at `ply`
    /// (read before), with the band; none when they are too few.
    fn tree_band(&self, ply: usize, position: &Chess, rating: u32) -> Option<Band> {
        let (_, header) = self.tree.as_ref()?;
        let moves = self.tutor.seen(ply, position)?.tree.as_ref()?;
        let band = header.band(rating);
        let games: Vec<(Move, u64)> = moves
            .iter()
            .map(|t| {
                (
                    t.mv,
                    t.bands
                        .get(band)
                        .map_or(0, femtochess_otree::Results::games),
                )
            })
            .collect();
        let total = games.iter().map(|g| g.1).sum();
        (total >= TREE_GAMES).then_some((games, total, band))
    }

    /// The tree's share of `m` among the games of `rating`'s band in the position at `ply`, with
    /// the band's ratings, and whether the tree has the move at all.
    fn tree_share(
        &self,
        ply: usize,
        position: &Chess,
        m: Move,
        rating: u32,
    ) -> Option<(f32, u16, Option<u16>, bool)> {
        let (games, total, band) = self.tree_band(ply, position, rating)?;
        let played = games.iter().find(|g| g.0 == m);
        let (low, high) = self.tree.as_ref()?.1.band_range(band);
        let share = played.map_or(0, |g| g.1) as f32 / total as f32;
        Some((share, low, high, played.is_some()))
    }

    /// Follows the session's game: its new moves judged (at once among the judge's lines, else
    /// waiting for the score after them), the waiting ones given their verdict, the moves taken
    /// back forgotten; the tutor's screen, its news and its voice.
    pub fn tutor_follow(&mut self, session: &Session, now: Duration) {
        let game = session.game();
        if self.tutor.game != session.game_id() {
            // A new game: what the engines saw of its positions stays (each kept with its
            // position: the analysis of a position does not change with the game).
            let seen = std::mem::take(&mut self.tutor.seen);
            self.tutor = Tutor {
                game: session.game_id(),
                // A recorded game's moves are not the player's.
                plies: session.recorded_plies(),
                seen,
                ..Tutor::default()
            };
        }
        let plies = game.ply_count();
        if plies < self.tutor.plies {
            // Taken back: what was judged of the moves gone is forgotten.
            self.tutor.moves.truncate(plies);
            self.tutor.seen.truncate(plies + 2);
            if self.tutor.screen.is_some_and(|i| i >= plies) {
                self.tutor.screen = None;
            }
            self.tutor.plies = plies;
        }
        let on = self.tutor_on(session) || matches!(session.phase(), Phase::Over(_));
        let level = self.prefs.tutor;
        if level == TutorLevel::Off || session.remote() || self.phone_mode() {
            self.tutor.plies = plies;
            self.tutor.screen = None;
            return;
        }
        for i in self.tutor.plies..plies {
            let (before, m) = (game.positions()[i].clone(), game.moves()[i]);
            if !on || !Ui::judges(session, &before) {
                continue;
            }
            self.judge_move(session, i, before, m, now);
        }
        self.tutor.plies = plies;
        // The waiting moves: their verdict once the score after them is there; else, once a
        // later move of the same side is played or the game is over, the bound's.
        let over = matches!(session.phase(), Phase::Over(_));
        for i in 0..plies {
            if !matches!(
                self.tutor.judged(i).map(|j| &j.state),
                Some(State::Pending { .. })
            ) {
                continue;
            }
            let later = (i + 1..plies).any(|j| self.tutor.judged(j).is_some());
            self.resolve(session, i, later || over);
        }
        // The tree read once for the position the player moves from next.
        if self.tutor_on(session)
            && let Some((ply, position, _)) = Ui::next_position(session)
        {
            self.read_tree(ply, &position);
        }
        // The screen only for the latest move judged.
        if let Some(shown) = self.tutor.screen {
            let latest = (shown + 1..plies).any(|j| self.tutor.judged(j).is_some());
            if latest || shown >= plies {
                self.tutor.screen = None;
            }
        }
    }

    /// The player's move `m`, the `ply`th of the game, from `before`.
    fn judge_move(&mut self, session: &Session, ply: usize, before: Chess, m: Move, now: Duration) {
        self.read_tree(ply, &before);
        let share = self.players_share(ply, &before, m);
        let legal = before.legal_moves().len();
        let history = self.tutor.history(ply);
        let lines = self
            .tutor
            .seen(ply, &before)
            .and_then(|s| s.lines.clone().map(|lines| (lines, s.shallow.clone())));
        let state = match lines {
            Some((lines, shallow)) if lines.depth >= MIN_DEPTH => {
                judge_among(&before, m, &lines, shallow.as_ref(), history, legal)
            }
            _ => State::Unrated,
        };
        let lang = self.language();
        let mark = match &state {
            State::Done(verdict) => verdict.mark,
            _ => None,
        };
        // The game's news, on one line: a `?!` with its name; at the players' level, the share,
        // after the `?!` alone.
        let dubious = mark == Some(Mark::Dubious);
        let players = share
            .as_ref()
            .filter(|_| self.prefs.tutor == TutorLevel::Players)
            .map(|share| players_news(lang, share));
        let mut news = match (dubious, players) {
            (true, Some(players)) => vec![format!("{} · {players}", Mark::Dubious.symbol())],
            (true, None) => vec![format!(
                "{} {}",
                Mark::Dubious.symbol(),
                text::tutor_dubious(lang)
            )],
            (false, Some(players)) => vec![players],
            (false, None) => Vec::new(),
        };
        // What the tutor lacks (an engine for its verdict; at the players' level, Maia for the
        // positions out of the tree): said once in the game, alone (the news has one line).
        let sources = self.tutor_sources(session);
        let lacks = match sources.judge {
            Judge::Missing(why) => Some(Some(why)),
            _ if self.prefs.tutor == TutorLevel::Players && sources.share == ShareFrom::Tree => {
                Some(None)
            }
            _ => None,
        };
        if !self.tutor.told
            && let Some(why) = lacks
        {
            self.tutor.told = true;
            news = vec![text::tutor_missing_notice(lang, why)];
        }
        if !news.is_empty() {
            self.notice = Some((news.join(" · "), now + NOTE_DURATION));
        }
        if self.tutor.moves.len() <= ply {
            self.tutor.moves.resize(ply + 1, None);
        }
        self.tutor.moves[ply] = Some(Judged {
            m,
            before,
            state,
            share,
        });
        self.announce(ply);
    }

    /// A waiting move's verdict, from the position pair once the score after it is deep enough;
    /// `last`: none will come any more, the bound's (`??` or `?` when it is sure of one).
    fn resolve(&mut self, session: &Session, ply: usize, last: bool) {
        let game = session.game();
        let Some(Judged {
            m,
            before,
            state:
                State::Pending {
                    bound,
                    before: score,
                    best,
                    depth,
                },
            ..
        }) = self.tutor.judged(ply).cloned()
        else {
            return;
        };
        let Some(after_position) = game.positions().get(ply + 1) else {
            return;
        };
        let after = self
            .tutor
            .seen(ply + 1, after_position)
            .and_then(Seen::score)
            .filter(|(_, _, d)| *d >= MIN_DEPTH);
        let verdict = match after {
            Some((theirs, reply, after_depth)) => {
                let played = judge::flip(theirs);
                let evidence = Evidence {
                    best: judge::value(score),
                    played: judge::value(played),
                    shallow: Shallow::Unknown,
                    history: None,
                    legal: before.legal_moves().len(),
                    pair: true,
                };
                let mark = judge::mark(&evidence);
                Verdict {
                    mark,
                    before: score,
                    after: Some(played),
                    reason: mark
                        .filter(|m| m.bad())
                        .map(|_| judge::reason(&before, m, &best, &reply, (score, played))),
                    best,
                    reply,
                    depth: depth.min(after_depth),
                    played: Some(judge::value(played)),
                }
            }
            None if last => {
                let mark = match bound {
                    Some(b) if b > judge::VERY_BAD_MOVE => Some(Mark::Blunder),
                    Some(b) if b > judge::BAD_MOVE => Some(Mark::Mistake),
                    _ => None,
                };
                Verdict {
                    mark,
                    before: score,
                    after: None,
                    reason: mark.map(|_| Reason::BetterMove),
                    best,
                    reply: Vec::new(),
                    depth,
                    played: None,
                }
            }
            None => return,
        };
        if let Some(Some(judged)) = self.tutor.moves.get_mut(ply) {
            judged.state = State::Done(verdict);
        }
        self.announce(ply);
    }

    /// A verdict given: the screen for a `?` or `??` of the latest move judged, and the voice for
    /// a bad mark.
    fn announce(&mut self, ply: usize) {
        let Some(Judged {
            m,
            before,
            state: State::Done(verdict),
            ..
        }) = self.tutor.judged(ply)
        else {
            return;
        };
        let Some(mark) = verdict.mark.filter(|m| m.bad()) else {
            return;
        };
        let latest = (ply + 1..self.tutor.moves.len()).all(|j| self.tutor.judged(j).is_none());
        if !latest {
            return;
        }
        let mut after = before.clone();
        after.play_unchecked(*m);
        let threat = verdict
            .reply
            .first()
            .filter(|&&t| after.is_legal(t))
            .map(|&t| (after.clone(), t));
        let better = verdict
            .best
            .first()
            .filter(|&&b| b != *m && before.is_legal(b))
            .map(|&b| (before.clone(), b));
        self.tutor.said.push(Said {
            mark,
            threat,
            better,
        });
        if mark.stops() {
            self.tutor.screen = Some(ply);
        }
    }

    /// What the voice is to say of the verdicts given since last asked.
    pub fn take_tutor_said(&mut self) -> Vec<Said> {
        std::mem::take(&mut self.tutor.said)
    }

    /// The verdict on the move at `ply`, once given.
    pub fn tutor_verdict(&self, ply: usize) -> Option<&Verdict> {
        match &self.tutor.judged(ply)?.state {
            State::Done(verdict) => Some(verdict),
            _ => None,
        }
    }

    /// Whether the move at `ply` is judged, or waits for its verdict.
    pub fn tutor_judging(&self, ply: usize) -> bool {
        self.tutor.judged(ply).is_some()
    }

    /// The players' share of the move at `ply`, if known.
    pub fn tutor_share(&self, ply: usize) -> Option<&PlayersShare> {
        self.tutor.judged(ply)?.share.as_ref()
    }

    /// Keep it: the tutor's screen goes, the move stays.
    pub(crate) fn keep_move(&mut self) {
        self.tutor.screen = None;
    }

    /// The tutor's screen, while it shows a verdict on a move still in the game.
    pub(crate) fn tutor_view(&self, session: &Session) -> Option<TutorView> {
        let ply = self.tutor.screen?;
        let game = session.game();
        if self.tutor.game != session.game_id()
            || game.moves().get(ply) != self.tutor.judged(ply).map(|j| &j.m)
        {
            return None;
        }
        let judged = self.tutor.judged(ply)?;
        let State::Done(verdict) = &judged.state else {
            return None;
        };
        let mark = verdict.mark?;
        let lang = self.language();
        let (m, before) = (judged.m, &judged.before);
        let mover = before.turn();
        let mut after = before.clone();
        after.play_unchecked(m);
        let side = if session.mode() == Mode::Observe {
            mover
        } else {
            session.human()
        };
        let threat = verdict
            .reply
            .first()
            .copied()
            .filter(|&t| after.is_legal(t));
        let better = verdict
            .best
            .first()
            .copied()
            .filter(|&b| b != m && before.is_legal(b));
        let squares = |mv: Move| mv.from().zip(Some(mv.to()));
        let (board, line, is_threat) = match (threat, better) {
            (Some(t), _) => {
                let marks: Vec<_> = squares(m)
                    .map(|(f, t)| vec![(f, SquareMark::Last), (t, SquareMark::Last)])
                    .unwrap_or_default();
                let san = SanPlus::from_move(after.clone(), t).to_string();
                (
                    crate::board_view(after.board(), side, &marks, &[], squares(t)),
                    text::tutor_threat(lang, &figurine_after(&san, !mover)),
                    true,
                )
            }
            (None, Some(b)) => {
                let san = SanPlus::from_move(before.clone(), b).to_string();
                (
                    crate::board_view(before.board(), side, &[], &[], squares(b)),
                    text::tutor_better(lang, &figurine(&san, mover)),
                    false,
                )
            }
            (None, None) => (
                crate::board_view(after.board(), side, &[], &[], None),
                String::new(),
                false,
            ),
        };
        let san = SanPlus::from_move(before.clone(), m).to_string();
        Some(TutorView {
            mark: mark.symbol().to_string(),
            name: text::tutor_mark(lang, mark),
            eval: eval_line(verdict, mover),
            board,
            threat: is_threat,
            san: figurine(&san, mover),
            reason: verdict
                .reason
                .map(|r| text::tutor_reason(lang, r))
                .unwrap_or_default(),
            line,
            players: judged
                .share
                .as_ref()
                .map(|s| players_text(lang, s))
                .unwrap_or_default(),
            actions: vec![
                Action::new(text::tutor_take_back(lang), Command::Undo),
                Action::new(text::tutor_keep(lang), Command::KeepMove),
            ],
        })
    }

    /// The tutor's marks and comments for a game to save: each marked move's NAG, its evaluation
    /// before and after with the better move, the players' share; the better line as a
    /// variation for a bad move. In the screens' language. None for another game than the
    /// tutor's.
    pub fn tutor_annotations(&self, finished: &FinishedGame) -> Vec<Option<Annotation>> {
        if finished.id != self.tutor.game || finished.online {
            return Vec::new();
        }
        let lang = self.language();
        let game: &Game = &finished.game;
        game.moves()
            .iter()
            .enumerate()
            .map(|(i, &m)| {
                let judged = self.tutor.judged(i).filter(|j| j.m == m)?;
                let verdict = match &judged.state {
                    State::Done(verdict) => verdict.clone(),
                    // Waiting still: the bound's verdict, as at the end of the game.
                    State::Pending {
                        bound,
                        before,
                        best,
                        depth,
                    } => Verdict {
                        mark: match bound {
                            Some(b) if *b > judge::VERY_BAD_MOVE => Some(Mark::Blunder),
                            Some(b) if *b > judge::BAD_MOVE => Some(Mark::Mistake),
                            _ => None,
                        },
                        before: *before,
                        after: None,
                        best: best.clone(),
                        reply: Vec::new(),
                        reason: None,
                        depth: *depth,
                        played: None,
                    },
                    State::Unrated => return None,
                };
                let mark = verdict.mark?;
                Some(annotation(
                    lang,
                    &judged.before,
                    m,
                    mark,
                    &verdict,
                    judged.share.as_ref(),
                ))
            })
            .collect()
    }
}

/// A move's annotation in the saved game.
fn annotation(
    lang: Language,
    before: &Chess,
    m: Move,
    mark: Mark,
    verdict: &Verdict,
    share: Option<&PlayersShare>,
) -> Annotation {
    let mover = before.turn();
    let mut parts = Vec::new();
    let better = verdict
        .best
        .first()
        .copied()
        .filter(|&b| b != m && before.is_legal(b));
    if mark.bad() {
        parts.push(eval_line(verdict, mover));
        if let Some(b) = better {
            let san = SanPlus::from_move(before.clone(), b).to_string();
            parts.push(text::tutor_pgn_better(
                lang,
                &san,
                &pawns(verdict.before, mover),
            ));
        }
    }
    if let Some(share) = share {
        parts.push(players_text(lang, share));
    }
    let comment = (!parts.is_empty()).then(|| format!("{}.", parts.join(". ")));
    Annotation {
        nag: Some(mark.nag()),
        comment,
        variation: if mark.bad() && better.is_some() {
            verdict.best.iter().copied().take(VARIATION_PLIES).collect()
        } else {
            Vec::new()
        },
    }
}

/// SAN in figurines for the opponent's move, with the ellipsis of a Black move: "…♞xe5".
fn figurine_after(san: &str, mover: Color) -> String {
    let figures = figurine(san, mover);
    match mover {
        Color::Black => format!("…{figures}"),
        Color::White => figures,
    }
}

/// The verdict on `m` from `before`, with the judge's lines there (deep enough): at once when the
/// move is among them, else waiting for the score after it.
fn judge_among(
    before: &Chess,
    m: Move,
    lines: &Analysis,
    shallow: Option<&Analysis>,
    history: Option<i32>,
    legal: usize,
) -> State {
    let Some((best_score, best_moves)) = judge::best_line(lines) else {
        return State::Unrated;
    };
    let best_is_m = best_moves.first() == Some(&m);
    // A line other than the best may be one depth behind it: one more is asked of the analysis.
    let own = judge::line_of(lines, m).filter(|_| best_is_m || lines.depth > MIN_DEPTH);
    let complete = lines.lines.len() >= LINES.min(legal);
    let best = if best_is_m {
        Vec::new()
    } else {
        best_moves.to_vec()
    };
    let Some((score, line)) = own else {
        let bound = complete
            .then(|| judge::worst_value(lines))
            .flatten()
            .map(|worst| judge::value(best_score) - worst);
        return State::Pending {
            bound,
            before: best_score,
            best,
            depth: lines.depth,
        };
    };
    let shallow = match shallow {
        Some(low) => match judge::line_of(low, m) {
            Some((s, _)) => Shallow::Exact(judge::value(s)),
            None if low.lines.len() >= LINES.min(legal) => {
                judge::worst_value(low).map_or(Shallow::Unknown, Shallow::AtMost)
            }
            None => Shallow::Unknown,
        },
        None => Shallow::Unknown,
    };
    let evidence = Evidence {
        best: judge::value(best_score),
        played: judge::value(score),
        shallow,
        history,
        legal,
        pair: false,
    };
    let mark = judge::mark(&evidence);
    let reply = line.get(1..).unwrap_or_default().to_vec();
    State::Done(Verdict {
        mark,
        before: best_score,
        after: Some(score),
        reason: mark
            .filter(|k| k.bad())
            .map(|_| judge::reason(before, m, &best, &reply, (best_score, score))),
        best,
        reply,
        depth: lines.depth,
        played: Some(judge::value(score)),
    })
}

#[cfg(test)]
mod tests;
