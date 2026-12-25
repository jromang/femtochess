//! The player's rating (#137): estimated from their games against Maia and the rated vintage
//! programs, shown as a game ends, on its page in the settings and on New game; Maia's level
//! following it; and the guests, whose games do not count.

use femtochess_core::estimate::{
    Estimate, MAIA_DEVIATION, Result, Uncounted, VINTAGE_DEVIATION, score, uncounted,
};
use femtochess_core::preferences::{ELO_MAX, ELO_MIN, FARTHEST, Preferences};
use femtochess_core::session::{FinishedGame, Phase, Session};

use crate::command::RatingCommand;
use crate::navigation::{Asked, Touch};
use crate::training::TrainingChoice;
use crate::{Command, Language, Opponent, Ui, text};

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
pub fn lichess_pool(cadence: femtochess_core::clock::Cadence) -> &'static str {
    use femtochess_core::clock::Cadence;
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

pub(crate) fn clamp_elo(elo: u32) -> u32 {
    elo.clamp(ELO_MIN, ELO_MAX)
}

/// The names of the player and of a guest in the saved games.
pub(crate) const PLAYER: &str = "Player";
pub(crate) const GUEST: &str = "Guest";

/// The last game over that a rated opponent played.
#[derive(Clone, Debug)]
pub(crate) struct Over {
    /// The session's number for it.
    game: u64,
    result: Result,
    /// The estimate without it.
    before: Estimate,
    /// Why it does not count.
    why: Option<Uncounted>,
}

impl Over {
    /// It counts, or would without the guest: who played can be asked.
    fn open(&self) -> bool {
        matches!(self.why, None | Some(Uncounted::Guest))
    }
}

/// Who played the game just over, being asked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WhoView {
    pub title: String,
    pub detail: String,
    pub me: String,
    pub guest: String,
}

/// What the end of a game says of the player's rating.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Told {
    /// "1480? → 1519?", or why it does not count.
    pub text: String,
    pub counted: bool,
    /// A touch asks who played.
    pub open: bool,
}

/// The rating's page, from the settings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RatingView {
    pub title: String,
    /// Forgets the estimate: asked for twice. Empty when there is none.
    pub start_over: String,
    /// "1519?".
    pub headline: String,
    pub detail: String,
    /// Automatic or by hand; Maia's level as set, or following the player.
    pub choices: [TrainingChoice; 2],
    /// The rating is set with − and +.
    pub by_hand: bool,
    /// The last games counted: against whom, the result, the points.
    pub games: Vec<(String, String, String)>,
}

fn shown(elo: u32, provisional: bool) -> String {
    format!("{elo}{}", if provisional { "?" } else { "" })
}

fn rated(elo: u32, source: &RatingSource) -> String {
    shown(elo, *source == RatingSource::Games { provisional: true })
}

fn of(estimate: &Estimate) -> String {
    estimate
        .elo()
        .map_or_else(String::new, |elo| shown(elo, estimate.provisional()))
}

/// The player's rating by their games, and what the game just over did to it.
#[derive(Clone, Debug, Default)]
pub(crate) struct Rating {
    pub(crate) estimate: Estimate,
    pub(crate) over: Option<Over>,
    /// Someone else plays.
    pub(crate) guest: bool,
    /// The last game whose Maia took the player's level.
    pub(crate) followed: Option<u64>,
}

impl Ui {
    /// The player's rating by their games, as it was kept (its text).
    pub fn set_estimate(&mut self, kept: &str) {
        self.rating.estimate = Estimate::from_toml(kept);
    }

    /// To keep on the card.
    pub fn estimate(&self) -> &Estimate {
        &self.rating.estimate
    }

    /// Someone else than the player plays: nothing counts, until told otherwise or the device
    /// starts again.
    pub fn guest(&self) -> bool {
        self.rating.guest
    }

    /// The player's rating: as set in the settings; else their Lichess rating in the pool of the
    /// time control (then rapid, classical, blitz), not a provisional one; else by their games,
    /// once there are enough; else Maia's level, as for a guest. Within Maia's range.
    pub fn player_rating(&self) -> PlayerRating {
        match self.own_rating() {
            Some((elo, source)) if source != RatingSource::Games { provisional: true } => {
                PlayerRating { elo, source }
            }
            _ => PlayerRating {
                elo: self.prefs.elo,
                source: RatingSource::Maia,
            },
        }
    }

    /// The player's own rating, however doubtful; none for a guest, or before their first game.
    pub(crate) fn own_rating(&self) -> Option<(u32, RatingSource)> {
        if self.rating.guest {
            return None;
        }
        self.rating_with(&self.rating.estimate)
    }

    /// The player's own rating, their games saying `estimate`.
    fn rating_with(&self, estimate: &Estimate) -> Option<(u32, RatingSource)> {
        if let Some(elo) = self.prefs.player_elo {
            return Some((elo, RatingSource::Set));
        }
        let pool = lichess_pool(self.prefs.cadence);
        let rated = [pool, "rapid", "classical", "blitz"]
            .into_iter()
            .find_map(|name| {
                let perf = self.lichess.ratings.get(name)?;
                let rating = perf.rating.filter(|_| perf.games > 0 && !perf.prov)?;
                Some((name, rating))
            });
        if let Some((name, rating)) = rated.filter(|_| self.signed_in()) {
            let elo = rating.clamp(ELO_MIN, ELO_MAX);
            return Some((elo, RatingSource::Lichess(name.to_string())));
        }
        let provisional = estimate.provisional();
        let elo = estimate.elo()?.clamp(ELO_MIN, ELO_MAX);
        Some((elo, RatingSource::Games { provisional }))
    }

    /// Maia's level `over` the player's: to the nearest hundred.
    pub(crate) fn followed(&self, over: i32) -> Option<u32> {
        let (elo, _) = self.own_rating()?;
        Some(clamp_elo(
            (elo.saturating_add_signed(over) + 50) / 100 * 100,
        ))
    }

    /// Maia's level in the next game: the player's, when it follows it.
    pub(crate) fn next_level(&self) -> u32 {
        let follows = self.prefs.maia_follows;
        follows
            .and_then(|over| self.followed(over))
            .unwrap_or(self.prefs.elo)
    }

    /// As a game begins, however it does: Maia at the player's level, when it follows it.
    /// Whether the preferences changed.
    pub fn follow_level(&mut self, session: &Session) -> bool {
        let ready = !matches!(session.phase(), Phase::WaitingForStart | Phase::Over(_));
        if !ready || session.remote() || session.game().ply_count() > 0 {
            return false;
        }
        let game = Some(session.game_id());
        if std::mem::replace(&mut self.rating.followed, game) == game {
            return false;
        }
        let level = self.next_level();
        std::mem::replace(&mut self.prefs.elo, level) != level
    }

    /// Under Maia's level on New game: "you 1519?", or how it follows the player.
    pub(crate) fn beside_maia(&self, lang: Language, draft: &Preferences) -> String {
        match (draft.maia_follows, self.own_rating()) {
            (_, None) => String::new(),
            (Some(0), _) => text::your_level(lang),
            (Some(over), _) => {
                let sign = if over < 0 { '−' } else { '+' };
                text::you_rated(lang, &format!("{sign}{}", over.unsigned_abs()))
            }
            (None, Some((elo, source))) => text::you_rated(lang, &rated(elo, &source)),
        }
    }

    /// The settings' row: "1519?", "Lichess Rapid 1720"; before the first game, how to have one.
    pub(crate) fn rating_row(&self) -> String {
        let lang = self.language();
        match self.own_rating() {
            Some((elo, RatingSource::Lichess(pool))) => text::rating_lichess(lang, &pool, elo),
            Some((elo, source)) => rated(elo, &source),
            None if self.rating.guest => text::guest_plays(lang),
            None => text::rating_none(lang),
        }
    }

    /// The opponent of the preferences, if its strength is known.
    fn rated_opponent(&self) -> Option<(u32, f64)> {
        match self.plays() {
            Opponent::HumanLike => self.card.maia.then_some((self.prefs.elo, MAIA_DEVIATION)),
            Opponent::Strong => None,
            // A cartridge's program is another one than its machine's.
            Opponent::Vintage if self.vintage_module().is_some() => None,
            Opponent::Vintage => {
                let program = femtochess_core::vintage::program(&self.prefs.vintage)?;
                Some((u32::from(program.elo?), VINTAGE_DEVIATION))
            }
        }
    }

    /// A game is over: it counts, or not. Whether the estimate changed: to keep.
    pub fn game_over(&mut self, session: &Session, finished: &FinishedGame) -> bool {
        // A game over again, or another one: who played is to be asked anew.
        if let Asked::WhoPlayed(_) = self.asked {
            self.asked = Asked::Nothing;
        }
        // Gone on with after its end, then over again: only the last end counts.
        let again = self
            .rating
            .over
            .take()
            .filter(|over| over.game == finished.id && finished.end.is_some());
        let revised = again.as_ref().is_some_and(|over| over.why.is_none());
        if let Some(over) = again {
            self.rating.estimate = over.before;
        }
        self.count_game(session, finished) || revised
    }

    fn count_game(&mut self, session: &Session, finished: &FinishedGame) -> bool {
        // Gaia watching: the player played both sides.
        if session.watching() {
            return false;
        }
        let (Some(end), Some((rating, deviation))) = (finished.end, self.rated_opponent()) else {
            return false;
        };
        if finished.online || end == femtochess_core::game::GameEnd::Aborted {
            return false;
        }
        let vintage = self.plays() == Opponent::Vintage;
        let why = uncounted(finished, vintage).or(self.rating.guest.then_some(Uncounted::Guest));
        let over = Over {
            game: finished.id,
            result: Result {
                opponent: self.opponent_name(&self.prefs),
                rating,
                deviation,
                score: score(end.winner(), finished.human),
            },
            before: self.rating.estimate.clone(),
            why,
        };
        if why.is_none() {
            self.rating.estimate.count(&over.result);
        }
        self.rating.over = Some(over);
        why.is_none()
    }

    /// The last game over, while it is the session's.
    fn over(&self, session: &Session) -> Option<&Over> {
        let shown = matches!(session.phase(), Phase::Over(_));
        self.rating
            .over
            .as_ref()
            .filter(|over| shown && over.game == session.game_id())
    }

    /// Whether a guest plays, or played the game just over.
    pub(crate) fn guest_plays(&self, session: &Session) -> bool {
        self.over(session)
            .filter(|over| over.open())
            .map_or(self.rating.guest, |over| over.why.is_some())
    }

    /// Who played `game` as its record names them: the player, or a guest; and the player's
    /// rating when they played it, if it is known.
    pub fn signed(&self, game: u64) -> (&'static str, Option<u32>) {
        let over = self
            .rating
            .over
            .as_ref()
            .filter(|over| over.game == game && over.open());
        if over.map_or(self.rating.guest, |over| over.why.is_some()) {
            return (GUEST, None);
        }
        let estimate = over.map_or(&self.rating.estimate, |over| &over.before);
        let elo = self
            .rating_with(estimate)
            .filter(|(_, source)| *source != RatingSource::Games { provisional: true })
            .map(|own| own.0);
        (PLAYER, elo)
    }

    /// Asks who played the game just over.
    pub(crate) fn ask_who(&mut self) {
        if let Some(over) = self.rating.over.as_ref().filter(|over| over.open()) {
            self.asked = Asked::WhoPlayed(over.game);
        }
    }

    /// The game just over was a guest's, or the player's after all. Whether the estimate
    /// changed.
    pub(crate) fn who_played(&mut self, guest: bool) -> bool {
        let Some(over) = self.rating.over.as_mut().filter(|over| over.open()) else {
            return false;
        };
        let why = guest.then_some(Uncounted::Guest);
        if std::mem::replace(&mut over.why, why) == why {
            return false;
        }
        self.rating.estimate = over.before.clone();
        if !guest {
            self.rating.estimate.count(&over.result);
        }
        true
    }

    /// What the end of the game says of the player's rating.
    pub(crate) fn rating_told(&self, session: &Session) -> Option<Told> {
        let lang = self.language();
        let over = self.over(session)?;
        let text = match over.why {
            Some(why) => text::not_counted(lang, why),
            None => {
                let now = of(&self.rating.estimate);
                match over.before.elo() {
                    Some(_) => format!("{} → {now}", of(&over.before)),
                    None => now,
                }
            }
        };
        Some(Told {
            text,
            counted: over.why.is_none(),
            open: over.open(),
        })
    }

    pub(crate) fn who_view(&self, session: &Session) -> Option<WhoView> {
        let lang = self.language();
        let over = self.over(session)?;
        if self.asked != Asked::WhoPlayed(over.game) {
            return None;
        }
        Some(WhoView {
            title: text::who_played(lang),
            detail: text::who_played_detail(lang),
            me: text::who_me(lang),
            guest: text::who_guest(lang),
        })
    }

    /// Changes the player's rating, or what Maia's level takes from it.
    pub(crate) fn rating_command(&mut self, command: RatingCommand, touch: &mut Touch<'_>) {
        let before = self.prefs.clone();
        match command {
            RatingCommand::RatingByHand(true) => {
                if self.prefs.player_elo.is_none() {
                    let elo = self.own_rating().map_or(self.prefs.elo, |own| own.0);
                    self.prefs.player_elo = Some(clamp_elo((elo + 25) / 50 * 50));
                }
            }
            RatingCommand::RatingByHand(false) => self.prefs.player_elo = None,
            RatingCommand::RatingDown => self.step_rating(|elo| elo.saturating_sub(50)),
            RatingCommand::RatingUp => self.step_rating(|elo| elo + 50),
            RatingCommand::MaiaFollows(follows) => {
                if follows != self.prefs.maia_follows.is_some() {
                    self.prefs.maia_follows = follows.then_some(0);
                }
            }
            // Asked for twice.
            RatingCommand::StartRatingOver if self.rating.estimate.games == 0 => {}
            RatingCommand::StartRatingOver if touch.asked == Asked::ForgetRating => {
                self.rating.estimate = Estimate::default();
                self.rating.over = None;
                touch.applied.estimate_changed = true;
            }
            RatingCommand::StartRatingOver => self.asked = Asked::ForgetRating,
        }
        touch.applied.preferences_changed = self.prefs != before;
    }

    fn step_rating(&mut self, step: fn(u32) -> u32) {
        self.prefs.player_elo = self.prefs.player_elo.map(|elo| clamp_elo(step(elo)));
    }

    pub(crate) fn rating_view(&self) -> RatingView {
        let lang = self.language();
        let by_hand = self.prefs.player_elo.is_some();
        let games = self.rating.estimate.games;
        let (headline, detail) = match self.own_rating() {
            Some((elo, RatingSource::Lichess(pool))) => {
                (elo.to_string(), text::rating_from_lichess(lang, &pool))
            }
            Some((elo, RatingSource::Games { provisional })) => (
                shown(elo, provisional),
                if provisional {
                    text::rating_settling(lang, games)
                } else {
                    text::rating_games(lang, games)
                },
            ),
            Some((elo, _)) if games > 0 => (
                elo.to_string(),
                text::rating_beside(lang, &of(&self.rating.estimate)),
            ),
            Some((elo, _)) => (elo.to_string(), text::rating_set(lang)),
            None if self.rating.guest => ("–".into(), text::guest_plays(lang)),
            None => ("–".into(), text::rating_none(lang)),
        };
        let follows = self.prefs.maia_follows.is_some();
        RatingView {
            title: text::your_rating(lang),
            start_over: match (games, self.asked == Asked::ForgetRating) {
                (0, _) => String::new(),
                (_, false) => text::rating_start_over(lang),
                (_, true) => text::rating_sure(lang),
            },
            headline,
            detail,
            choices: [
                TrainingChoice::new(
                    text::rating_from(lang),
                    [
                        (
                            text::rating_automatic(lang),
                            !by_hand,
                            Command::RatingByHand(false),
                        ),
                        (
                            text::rating_by_hand(lang),
                            by_hand,
                            Command::RatingByHand(true),
                        ),
                    ],
                ),
                TrainingChoice::new(
                    text::rating_maia(lang),
                    [
                        (
                            text::maia_as_set(lang),
                            !follows,
                            Command::MaiaFollows(false),
                        ),
                        (
                            text::maia_follows(lang),
                            follows,
                            Command::MaiaFollows(true),
                        ),
                    ],
                ),
            ],
            by_hand,
            games: self
                .rating
                .estimate
                .last
                .iter()
                .take(3)
                .map(|game| {
                    let result = if game.score > 0.75 {
                        text::result_won(lang)
                    } else if game.score < 0.25 {
                        text::result_lost(lang)
                    } else {
                        text::result_drawn(lang)
                    };
                    let sign = if game.change < 0 { '−' } else { '+' };
                    let points = format!("{sign}{}", game.change.unsigned_abs());
                    (game.opponent.clone(), result, points)
                })
                .collect(),
        }
    }
}

/// Maia's level a step weaker or stronger, on New game: the distance to the player's when it
/// follows it.
pub(crate) fn step(draft: &mut Preferences, own: Option<u32>, up: bool) {
    let by = if up { 100 } else { -100 };
    match (draft.maia_follows, own) {
        (Some(over), Some(own)) => follow(draft, own, over + by),
        _ => draft.elo = clamp_elo(draft.elo.saturating_add_signed(by)),
    }
}

/// Maia's level set on the slider.
pub(crate) fn slide(draft: &mut Preferences, own: Option<u32>, elo: u32) {
    match (draft.maia_follows, own) {
        (Some(_), Some(own)) => {
            let over = (f64::from(elo) - f64::from(own)) / 100.0;
            follow(draft, own, over.round() as i32 * 100);
        }
        _ => draft.elo = clamp_elo((elo + 25) / 50 * 50),
    }
}

/// `over` the player's rating, within bounds.
fn follow(draft: &mut Preferences, own: u32, over: i32) {
    let over = over.clamp(-FARTHEST, FARTHEST);
    draft.maia_follows = Some(over);
    draft.elo = clamp_elo((own.saturating_add_signed(over) + 50) / 100 * 100);
}

#[cfg(test)]
mod tests;
