//! The engines the tutor uses, by what the device has, and what they should work on now.

use femtochess_core::commands::Mode;
use femtochess_core::preferences::Opponent;
use femtochess_core::session::Phase;
use femtochess_core::shakmaty::{Chess, Position};

use crate::judge::{DEEP_DEPTH, LINES, MIN_DEPTH};
use crate::{Around, Judged, Seen, State, Tutor};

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
    /// Maia and Gaia fit in memory together .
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

/// What the judge should work on now ([`Tutor::work`]).
#[derive(Clone, Debug, PartialEq)]
pub enum JudgeWork {
    /// The best lines of the position the player moves from, the position at `ply` in the game
    /// (the engine's move to play counted), to [`crate::judge::DEEP_DEPTH`] or until stopped.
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
    /// line, to [`crate::judge::MIN_DEPTH`].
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

impl Around<'_> {
    /// The position the player moves from next, and its place in the game: the current one on
    /// their turn, the one after the engine's move while it is to be played.
    pub(super) fn next_position(&self) -> Option<(usize, Chess, Vec<Chess>)> {
        let session = self.session;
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
        self.judges(&position).then_some((ply, position, history))
    }
}

impl Tutor {
    /// What the tutor's engines should work on now: the judge, the position the player moves
    /// from (or, before it, the position after a move waiting for its verdict); Maia, its
    /// policy there. The application runs it (never while the opponent searches) and stops it.
    pub fn work(&self, around: &Around<'_>) -> TutorWork {
        let session = around.session;
        if !around.on() || self.game != session.game_id() {
            return TutorWork::default();
        }
        let sources = around.sources;
        let game = session.game();
        let mut work = TutorWork::default();
        if matches!(sources.judge, Judge::Beside | Judge::Computer) {
            // The latest move waiting for the score after it.
            let waiting = (0..game.ply_count()).rev().find(|&i| {
                matches!(
                    self.judged(i),
                    Some(Judged {
                        state: State::Pending { .. },
                        ..
                    })
                )
            });
            if let Some(i) = waiting {
                let after = &game.positions()[i + 1];
                let seen = self.seen(i + 1, after);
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
        let Some((ply, position, history)) = around.next_position() else {
            return work;
        };
        let seen = self.seen(ply, &position);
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
                ratings: around.ratings,
            });
        }
        work
    }
}
