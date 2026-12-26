//! How strong the player is, by what is known of it: their own word, their Lichess account, their
//! games ([`crate::estimate`]); what a game over changes of it, who played it being known or not;
//! and Maia's level, which may follow it.

use crate::clock::Cadence;
use crate::estimate::{Estimate, Result, Uncounted, uncounted};
use crate::preferences::{ELO_MAX, ELO_MIN, FARTHEST, Preferences};
use crate::session::{FinishedGame, Phase, Session};

/// The player's rating: as they set it, from their Lichess account, by their games, else
/// Maia's level.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlayerRating {
    pub elo: u32,
    pub source: RatingSource,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RatingSource {
    /// Set in the settings.
    Set,
    /// The Lichess account's, in this pool.
    Lichess(String),
    /// By their games against Maia and the vintage machines; doubtful after a few.
    Games { provisional: bool },
    /// Unknown: Maia's level stands in.
    Maia,
}

/// Lichess's pool for a time control: from base + 40 × increment, as Lichess sorts its games;
/// per move, depth or nodes, rapid; a tournament control, classical.
pub fn lichess_pool(cadence: Cadence) -> &'static str {
    match cadence {
        Cadence::Game(tc) => match tc.base.as_secs() + 40 * tc.increment.as_secs() {
            0..180 => "bullet",
            180..480 => "blitz",
            480..1500 => "rapid",
            _ => "classical",
        },
        Cadence::Tournament { .. } => "classical",
        _ => "rapid",
    }
}

/// Within Maia's range.
pub fn clamp_elo(elo: u32) -> u32 {
    elo.clamp(ELO_MIN, ELO_MAX)
}

/// An opponent whose strength is known.
#[derive(Clone, Debug, PartialEq)]
pub struct Rated {
    pub name: String,
    pub rating: u32,
    pub deviation: f64,
    /// A vintage machine: its games count by their own rule ([`uncounted`]).
    pub vintage: bool,
}

/// The last game over that a rated opponent played.
#[derive(Clone, Debug)]
pub struct Over {
    /// The session's number for it.
    game: u64,
    result: Result,
    /// The estimate without it.
    before: Estimate,
    /// Why it does not count.
    why: Option<Uncounted>,
}

impl Over {
    pub fn game(&self) -> u64 {
        self.game
    }

    /// The estimate without it.
    pub fn before(&self) -> &Estimate {
        &self.before
    }

    /// Why it does not count; none when it does.
    pub fn uncounted(&self) -> Option<Uncounted> {
        self.why
    }

    /// It counts, or would without the guest: who played can be asked.
    pub fn open(&self) -> bool {
        matches!(self.why, None | Some(Uncounted::Guest))
    }

    /// A guest played it.
    pub fn guest(&self) -> bool {
        self.why == Some(Uncounted::Guest)
    }
}

/// The player's rating by their games, and what the game just over did to it.
#[derive(Clone, Debug, Default)]
pub struct Standing {
    pub estimate: Estimate,
    over: Option<Over>,
    /// Someone else plays: nothing counts.
    guest: bool,
    /// The last game whose Maia took the player's level.
    followed: Option<u64>,
}

/// What the player says of their strength, and Lichess: its rating and its pool.
#[derive(Clone, Copy, Debug)]
pub struct Known<'a> {
    pub prefs: &'a Preferences,
    pub lichess: Option<(u32, &'a str)>,
}

impl Known<'_> {
    /// The player's own rating, their games saying `estimate`; none before their first game.
    fn rating(&self, estimate: &Estimate) -> Option<PlayerRating> {
        if let Some(elo) = self.prefs.player_elo {
            let source = RatingSource::Set;
            return Some(PlayerRating { elo, source });
        }
        if let Some((elo, pool)) = self.lichess {
            return Some(PlayerRating {
                elo: clamp_elo(elo),
                source: RatingSource::Lichess(pool.to_string()),
            });
        }
        let provisional = estimate.provisional();
        Some(PlayerRating {
            elo: clamp_elo(estimate.elo()?),
            source: RatingSource::Games { provisional },
        })
    }
}

impl Standing {
    /// Someone else than the player plays, until told otherwise or the device starts again.
    pub fn guest(&self) -> bool {
        self.guest
    }

    pub fn set_guest(&mut self, guest: bool) {
        self.guest = guest;
    }

    /// The player's rating: as set in the settings; else their Lichess rating; else by their
    /// games, once there are enough; else Maia's level, as for a guest.
    pub fn rating(&self, known: Known<'_>) -> PlayerRating {
        let provisional = RatingSource::Games { provisional: true };
        self.own(known)
            .filter(|own| own.source != provisional)
            .unwrap_or(PlayerRating {
                elo: known.prefs.elo,
                source: RatingSource::Maia,
            })
    }

    /// The player's own rating, however doubtful; none for a guest, or before their first game.
    pub fn own(&self, known: Known<'_>) -> Option<PlayerRating> {
        if self.guest {
            return None;
        }
        known.rating(&self.estimate)
    }

    /// Maia's level in the next game: the player's, when it follows it, to the nearest hundred.
    pub fn next_level(&self, known: Known<'_>) -> u32 {
        let own = self.own(known).map(|own| own.elo);
        match (known.prefs.maia_follows, own) {
            (Some(over), Some(own)) => nearest_hundred(own, over),
            _ => known.prefs.elo,
        }
    }

    /// Maia took its level for this game of the session's.
    pub fn begun(&mut self, game: u64) {
        self.followed = Some(game);
    }

    /// Whether a game begins, however it does, that Maia is to play at the level that follows the
    /// player's: once a game.
    pub fn begins(&mut self, session: &Session) -> bool {
        let ready = !matches!(session.phase(), Phase::WaitingForStart | Phase::Over(_));
        if !ready || session.remote() || session.game().ply_count() > 0 {
            return false;
        }
        let game = Some(session.game_id());
        std::mem::replace(&mut self.followed, game) != game
    }

    /// A game is over, against `opponent` if its strength is known: it counts, or not. Whether
    /// the estimate changed. `watching`: Gaia watched, the player played both sides.
    pub fn game_over(
        &mut self,
        finished: &FinishedGame,
        opponent: Option<Rated>,
        watching: bool,
    ) -> bool {
        // Gone on with after its end, then over again: only the last end counts.
        let again = self
            .over
            .take()
            .filter(|over| over.game == finished.id && finished.end.is_some());
        let revised = again.as_ref().is_some_and(|over| over.why.is_none());
        if let Some(over) = again {
            self.estimate = over.before;
        }
        let counted = !watching && opponent.is_some_and(|opponent| self.count(finished, opponent));
        counted || revised
    }

    fn count(&mut self, finished: &FinishedGame, opponent: Rated) -> bool {
        let Some(end) = finished.end else {
            return false;
        };
        if finished.online || end == crate::game::GameEnd::Aborted {
            return false;
        }
        let why = uncounted(finished, opponent.vintage).or(self.guest.then_some(Uncounted::Guest));
        let over = Over {
            game: finished.id,
            result: Result {
                opponent: opponent.name,
                rating: opponent.rating,
                deviation: opponent.deviation,
                score: crate::estimate::score(end.winner(), finished.human),
            },
            before: self.estimate.clone(),
            why,
        };
        if why.is_none() {
            self.estimate.count(&over.result);
        }
        self.over = Some(over);
        why.is_none()
    }

    /// The last game over that a rated opponent played.
    pub fn over(&self) -> Option<&Over> {
        self.over.as_ref()
    }

    /// The game just over was a guest's, or the player's after all. Whether the estimate
    /// changed.
    pub fn who_played(&mut self, guest: bool) -> bool {
        let Some(over) = self.over.as_mut().filter(|over| over.open()) else {
            return false;
        };
        let why = guest.then_some(Uncounted::Guest);
        if std::mem::replace(&mut over.why, why) == why {
            return false;
        }
        self.estimate = over.before.clone();
        if !guest {
            self.estimate.count(&over.result);
        }
        true
    }

    /// Who played `game`, as its record says: a guest, or the player, with their rating when they
    /// played it, if it is known.
    pub fn signed(&self, game: u64, known: Known<'_>) -> Signed {
        let over = self
            .over
            .as_ref()
            .filter(|over| over.game == game && over.open());
        if over.map_or(self.guest, Over::guest) {
            return Signed::Guest;
        }
        let estimate = over.map_or(&self.estimate, Over::before);
        let provisional = RatingSource::Games { provisional: true };
        let own = known.rating(estimate);
        Signed::Player(
            own.filter(|own| own.source != provisional)
                .map(|own| own.elo),
        )
    }

    /// Forgets the player's games.
    pub fn start_over(&mut self) {
        self.estimate = Estimate::default();
        self.over = None;
    }
}

/// Who signs a game's record.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Signed {
    /// The player, and their rating if it is known.
    Player(Option<u32>),
    Guest,
}

/// `over` the player's rating `own`, to the nearest hundred.
fn nearest_hundred(own: u32, over: i32) -> u32 {
    clamp_elo((own.saturating_add_signed(over) + 50) / 100 * 100)
}

/// Maia's level a step weaker or stronger: the distance to the player's rating, `own`, when it
/// follows it.
pub fn step(prefs: &mut Preferences, own: Option<u32>, up: bool) {
    let by = if up { 100 } else { -100 };
    match (prefs.maia_follows, own) {
        (Some(over), Some(own)) => follow(prefs, own, over + by),
        _ => prefs.elo = clamp_elo(prefs.elo.saturating_add_signed(by)),
    }
}

/// Maia's level set to `elo`.
pub fn slide(prefs: &mut Preferences, own: Option<u32>, elo: u32) {
    match (prefs.maia_follows, own) {
        (Some(_), Some(own)) => {
            let over = (f64::from(elo) - f64::from(own)) / 100.0;
            follow(prefs, own, over.round() as i32 * 100);
        }
        _ => prefs.elo = clamp_elo((elo + 25) / 50 * 50),
    }
}

/// `over` the player's rating, within bounds.
fn follow(prefs: &mut Preferences, own: u32, over: i32) {
    let over = over.clamp(-FARTHEST, FARTHEST);
    prefs.maia_follows = Some(over);
    prefs.elo = nearest_hundred(own, over);
}
