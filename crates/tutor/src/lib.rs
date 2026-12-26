//! The tutor (#90): the player's mistakes caught as they are played, PicoTutor's watcher
//! (PicoChess's `picotutor.py`, [`judge`]); what players of the player's rating play here, from
//! Maia's policy or the card's opening tree.
//!
//! **Where**: against an engine (the player's moves), and in Observe (two players on the board,
//! both sides judged); never online, nor while a phone app uses the board (fair play), nor while
//! Gaia shows its own view (the analysis, kibitz and ponder modes).
//!
//! **The engines** ([`sources`], the one place that decides it): the judge is Gaia, or the
//! computer of the network in its place, as the opponent or beside it; the players' share comes
//! from Maia (the opponent, or one of the tutor's own) or from the opening tree. The PC and the
//! CoreP4X (Maia in int8 there, #155) hold Maia and Gaia together: the whole tutor. A device
//! where they do not fit together ([`Have::together`] false) gives no verdict against Maia but a
//! computer's, and the share only from the tree against the others.
//!
//! **The judge's time**: it analyses the position the player moves from while they think
//! ([`judge::LINES`] lines, to [`judge::DEEP_DEPTH`]), as Gaia thinks on the player's time in
//! the Brain mode, and never while the opponent searches: a move among its lines is judged at
//! once; one outside them by the position pair, the score after the move coming from the
//! opponent's own search when it is the judge, else from a short search of the judge's once the
//! opponent has answered (PicoChess's delayed evaluation). The host runs these searches
//! ([`Tutor::work`]), and the stop that ends each.
//!
//! The tutor runs nothing and reads nothing: [`Tutor::follow`] follows the session's game,
//! [`Tutor::hear`] takes the engines' news, and what it needs of the opening tree it asks for.

mod engines;
pub mod judge;

use femtochess_core::commands::Mode;
use femtochess_core::preferences::TutorLevel;
use femtochess_core::session::{Phase, Session};
use femtochess_core::shakmaty::{Chess, Move, Position};
use femtochess_engines::{Analysis, Score};
use femtochess_otree::{Header, TreeMove};

pub use engines::{
    Have, Judge, JudgeWork, Missing, ShareFrom, ShareWork, Sources, TutorWork, sources,
};
pub use judge::{Mark, Reason};

use judge::{Evidence, LINES, LOW_DEPTH, MIN_DEPTH, Shallow};

/// Games of the player's rating band the opening tree must hold in a position for its share.
const TREE_GAMES: u64 = 20;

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

/// What the voice says of a verdict ([`Tutor::take_said`]).
#[derive(Clone, Debug, PartialEq)]
pub struct Said {
    pub mark: Mark,
    /// The opponent's threat, in the position after the move.
    pub threat: Option<(Chess, Move)>,
    /// The better move, in the position before.
    pub better: Option<(Chess, Move)>,
}

/// How the engines' news came.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lines {
    /// A MultiPV analysis: the judge's lines, or the engine watching.
    Many,
    /// A one-line search: the opponent's own, or the judge's after a move.
    One,
}

/// What the engines say of a position of the game.
#[derive(Clone, Debug)]
pub struct News {
    /// Its place in the game.
    pub ply: usize,
    pub position: Chess,
    pub heard: Heard,
}

#[derive(Clone, Debug)]
pub enum Heard {
    Lines(Lines, Analysis),
    /// The judge's one-line search is over: not asked again.
    Searched,
    /// Maia's policy.
    Policy(Vec<(Move, f32)>),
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
    tree: InTree,
}

/// What the card's opening tree knows of a position.
#[derive(Clone, Debug)]
enum InTree {
    NotAsked,
    /// The card has not answered yet.
    Asked,
    Read(Vec<TreeMove>),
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
            tree: InTree::NotAsked,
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
pub struct Tutor {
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

    /// What the opening tree knows of a position that was to be read, unless it has left the game
    /// meanwhile.
    pub fn tree_read(&mut self, ply: usize, position: &Chess, moves: Vec<TreeMove>) {
        let seen = self.seen.get_mut(ply).and_then(Option::as_mut);
        if let Some(seen) = seen.filter(|s| &s.position == position) {
            seen.tree = InTree::Read(moves);
        }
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

/// The games of a rating band the tree has in a position: of each of its moves, all of them, and
/// the band.
type Band = (Vec<(Move, u64)>, u64, usize);

/// A move of the player's, for the game's news.
#[derive(Clone, Debug, PartialEq)]
pub struct Played {
    /// Judged at once, a doubtful one: the lesser mistake does not stop the game.
    pub dubious: bool,
    pub share: Option<PlayersShare>,
    /// What the tutor lacks to judge the moves, or to know what players play: said once in a
    /// game.
    pub lacks: Option<Lacks>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lacks {
    /// An engine for its verdict, and why.
    Judge(Missing),
    /// Maia, for the positions out of the tree.
    Maia,
}

/// What [`Tutor::follow`] found.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Followed {
    pub played: Vec<Played>,
    /// The position to read in the opening tree, by its place in the game: the answer goes to
    /// [`Tutor::tree_read`].
    pub to_read: Option<(usize, Chess)>,
}

/// The game, the player and the device, as the tutor needs them.
#[derive(Clone, Copy, Debug)]
pub struct Around<'a> {
    pub session: &'a Session,
    pub level: TutorLevel,
    /// A phone app uses the board: the tutor rests.
    pub phone: bool,
    /// What the card's opening tree holds, when there is one.
    pub tree: Option<&'a Header>,
    pub sources: Sources,
    /// The player's rating, the opponent's.
    pub ratings: (u32, u32),
}

impl Around<'_> {
    /// Whether the tutor works in the session's game: on, against an engine (Normal, Brain) or
    /// in Observe; never online, nor with a phone app, nor while Gaia shows its own view, nor on a
    /// recorded game being replayed.
    pub fn on(&self) -> bool {
        let session = self.session;
        self.level != TutorLevel::Off
            && !session.remote()
            && !self.phone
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
    fn judges(&self, position: &Chess) -> bool {
        self.session.mode() == Mode::Observe || position.turn() == self.session.human()
    }

    fn rating(&self) -> u32 {
        self.ratings.0
    }

    /// Whether the opponent's searches are to tell their lines to the tutor (the opponent
    /// judging: the score after the player's move).
    pub fn hears_opponent(&self) -> bool {
        self.on() && self.sources.judge == Judge::Opponent
    }
}

/// The rating band's text: "1400–1599", "2500+".
fn band_text(low: u16, high: Option<u16>) -> String {
    match high {
        Some(high) => format!("{low}–{high}"),
        None => format!("{low}+"),
    }
}

impl Tutor {
    /// The engines' news.
    pub fn hear(&mut self, news: News) {
        let News {
            ply,
            position,
            heard,
        } = news;
        match heard {
            Heard::Lines(kind, analysis) => self.lines(ply, &position, analysis, kind),
            Heard::Searched => self.seen_at(ply, &position).searched = true,
            Heard::Policy(moves) => self.seen_at(ply, &position).policy = Some(moves),
        }
    }

    /// News of the engines for the position at `ply` (its lines, as `kind`).
    fn lines(&mut self, ply: usize, position: &Chess, analysis: Analysis, kind: Lines) {
        let seen = self.seen_at(ply, position);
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

    /// The players' share of `m` in `before`, at the player's rating: the opening tree's band
    /// while it has enough games there, and the move (the tree leaves out the moves played less
    /// than its minimum); else Maia's policy; else the tree's none.
    fn players_share(
        &self,
        around: &Around<'_>,
        ply: usize,
        before: &Chess,
        m: Move,
    ) -> Option<PlayersShare> {
        let rating = around.rating();
        let tree = around
            .tree
            .and_then(|header| self.tree_share(header, ply, before, m, rating));
        if let Some((share, low, high, true)) = tree {
            return Some(PlayersShare {
                share,
                rating: band_text(low, high),
                near: rating,
                maia: false,
            });
        }
        if let Some(policy) = self.seen(ply, before).and_then(|s| s.policy.as_deref()) {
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

    /// Whether what the opening tree knows of the position at `ply` is there, or there is no tree.
    fn tree_known(&self, around: &Around<'_>, ply: usize, position: &Chess) -> bool {
        let seen = self.seen(ply, position);
        around.tree.is_none() || seen.is_some_and(|seen| matches!(seen.tree, InTree::Read(_)))
    }

    /// Asks for it, once a position.
    fn ask_tree(&mut self, ply: usize, position: &Chess) -> Option<(usize, Chess)> {
        let tree = &mut self.seen_at(ply, position).tree;
        match tree {
            InTree::Read(_) | InTree::Asked => None,
            InTree::NotAsked => {
                *tree = InTree::Asked;
                Some((ply, position.clone()))
            }
        }
    }

    /// The games of `rating`'s band the tree has of each of its moves in the position at `ply`
    /// (read before), with the band; none when they are too few.
    fn tree_band(
        &self,
        header: &Header,
        ply: usize,
        position: &Chess,
        rating: u32,
    ) -> Option<Band> {
        let InTree::Read(moves) = &self.seen(ply, position)?.tree else {
            return None;
        };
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
        header: &Header,
        ply: usize,
        position: &Chess,
        m: Move,
        rating: u32,
    ) -> Option<(f32, u16, Option<u16>, bool)> {
        let (games, total, band) = self.tree_band(header, ply, position, rating)?;
        let played = games.iter().find(|g| g.0 == m);
        let (low, high) = header.band_range(band);
        let share = played.map_or(0, |g| g.1) as f32 / total as f32;
        Some((share, low, high, played.is_some()))
    }

    /// Follows the session's game: its new moves judged (at once among the judge's lines, else
    /// waiting for the score after them), the waiting ones given their verdict, the moves taken
    /// back forgotten; the tutor's screen, its news and its voice. A move is judged once the
    /// opening tree's answer for its position is there: it is asked for as the player's turn
    /// comes.
    pub fn follow(&mut self, around: &Around<'_>) -> Followed {
        let session = around.session;
        let game = session.game();
        let mut followed = Followed::default();
        if self.game != session.game_id() {
            // A new game: what the engines saw of its positions stays (each kept with its
            // position: the analysis of a position does not change with the game).
            let seen = std::mem::take(&mut self.seen);
            *self = Tutor {
                game: session.game_id(),
                // A recorded game's moves are not the player's.
                plies: session.recorded_plies(),
                seen,
                ..Tutor::default()
            };
        }
        let plies = game.ply_count();
        if plies < self.plies {
            // Taken back: what was judged of the moves gone is forgotten.
            self.moves.truncate(plies);
            self.seen.truncate(plies + 2);
            if self.screen.is_some_and(|i| i >= plies) {
                self.screen = None;
            }
            self.plies = plies;
        }
        let on = around.on() || matches!(session.phase(), Phase::Over(_));
        if around.level == TutorLevel::Off || session.remote() || around.phone {
            self.plies = plies;
            self.screen = None;
            return followed;
        }
        for i in self.plies..plies {
            let (before, m) = (game.positions()[i].clone(), game.moves()[i]);
            if on && around.judges(&before) {
                if !self.tree_known(around, i, &before) {
                    followed.to_read = self.ask_tree(i, &before);
                    return followed;
                }
                followed.played.push(self.judge_move(around, i, before, m));
            }
            self.plies = i + 1;
        }
        // The waiting moves: their verdict once the score after them is there; else, once a
        // later move of the same side is played or the game is over, the bound's.
        let over = matches!(session.phase(), Phase::Over(_));
        for i in 0..plies {
            if !matches!(
                self.judged(i).map(|j| &j.state),
                Some(State::Pending { .. })
            ) {
                continue;
            }
            let later = (i + 1..plies).any(|j| self.judged(j).is_some());
            self.resolve(session, i, later || over);
        }
        // The tree asked once about the position the player moves from next.
        if let Some((ply, position, _)) = around.next_position().filter(|_| around.on())
            && !self.tree_known(around, ply, &position)
        {
            followed.to_read = self.ask_tree(ply, &position);
        }
        // The screen only for the latest move judged.
        if let Some(shown) = self.screen {
            let latest = (shown + 1..plies).any(|j| self.judged(j).is_some());
            if latest || shown >= plies {
                self.screen = None;
            }
        }
        followed
    }

    /// The player's move `m`, the `ply`th of the game, from `before`.
    fn judge_move(&mut self, around: &Around<'_>, ply: usize, before: Chess, m: Move) -> Played {
        let share = self.players_share(around, ply, &before, m);
        let legal = before.legal_moves().len();
        let history = self.history(ply);
        let lines = self
            .seen(ply, &before)
            .and_then(|s| s.lines.clone().map(|lines| (lines, s.shallow.clone())));
        let state = match lines {
            Some((lines, shallow)) if lines.depth >= MIN_DEPTH => {
                judge_among(&before, m, &lines, shallow.as_ref(), history, legal)
            }
            _ => State::Unrated,
        };
        let mark = match &state {
            State::Done(verdict) => verdict.mark,
            _ => None,
        };
        let lacks = match around.sources.judge {
            Judge::Missing(why) => Some(Lacks::Judge(why)),
            _ if around.level == TutorLevel::Players && around.sources.share == ShareFrom::Tree => {
                Some(Lacks::Maia)
            }
            _ => None,
        }
        .filter(|_| !self.told);
        self.told |= lacks.is_some();
        let played = Played {
            dubious: mark == Some(Mark::Dubious),
            share: share.clone(),
            lacks,
        };
        if self.moves.len() <= ply {
            self.moves.resize(ply + 1, None);
        }
        self.moves[ply] = Some(Judged {
            m,
            before,
            state,
            share,
        });
        self.announce(ply);
        played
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
        }) = self.judged(ply).cloned()
        else {
            return;
        };
        let Some(after_position) = game.positions().get(ply + 1) else {
            return;
        };
        let after = self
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
            None if last => bounds_verdict(bound, score, best, depth),
            None => return,
        };
        if let Some(Some(judged)) = self.moves.get_mut(ply) {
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
        }) = self.judged(ply)
        else {
            return;
        };
        let Some(mark) = verdict.mark.filter(|m| m.bad()) else {
            return;
        };
        let latest = (ply + 1..self.moves.len()).all(|j| self.judged(j).is_none());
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
        self.said.push(Said {
            mark,
            threat,
            better,
        });
        if mark.stops() {
            self.screen = Some(ply);
        }
    }

    /// What the voice is to say of the verdicts given since last asked.
    pub fn take_said(&mut self) -> Vec<Said> {
        std::mem::take(&mut self.said)
    }

    /// The session's game the moves judged are of.
    pub fn game(&self) -> u64 {
        self.game
    }

    /// The move whose verdict stops the game, by its place, until it is kept or taken back.
    pub fn stopped_at(&self) -> Option<usize> {
        self.screen
    }

    /// The player keeps the move.
    pub fn keep(&mut self) {
        self.screen = None;
    }

    /// The move judged at `ply`, or waiting for its verdict, and the position before it.
    pub fn moved(&self, ply: usize) -> Option<(Move, &Chess)> {
        self.judged(ply).map(|judged| (judged.m, &judged.before))
    }

    /// The verdict on the move at `ply`, once given.
    pub fn verdict(&self, ply: usize) -> Option<&Verdict> {
        match &self.judged(ply)?.state {
            State::Done(verdict) => Some(verdict),
            _ => None,
        }
    }

    /// The verdict on the move at `ply` as the game ends there: the bound's for one that waits.
    pub fn last_verdict(&self, ply: usize) -> Option<Verdict> {
        match &self.judged(ply)?.state {
            State::Done(verdict) => Some(verdict.clone()),
            State::Pending {
                bound,
                before,
                best,
                depth,
            } => Some(bounds_verdict(*bound, *before, best.clone(), *depth)),
            State::Unrated => None,
        }
    }

    /// The players' share of the move at `ply`, if known.
    pub fn share(&self, ply: usize) -> Option<&PlayersShare> {
        self.judged(ply)?.share.as_ref()
    }
}

/// The verdict on a move of which only the least it loses is known.
fn bounds_verdict(bound: Option<i32>, before: Score, best: Vec<Move>, depth: u32) -> Verdict {
    let mark = match bound {
        Some(b) if b > judge::VERY_BAD_MOVE => Some(Mark::Blunder),
        Some(b) if b > judge::BAD_MOVE => Some(Mark::Mistake),
        _ => None,
    };
    Verdict {
        mark,
        before,
        after: None,
        reason: mark.map(|_| Reason::BetterMove),
        best,
        reply: Vec::new(),
        depth,
        played: None,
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
