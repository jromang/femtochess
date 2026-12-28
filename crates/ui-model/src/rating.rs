//! The player's rating (#137): estimated from their games against Maia and the rated vintage
//! programs, shown as a game ends, on its page in the settings and on New game; Maia's level
//! following it; and the guests, whose games do not count.

use femtochess_core::estimate::{Estimate, MAIA_DEVIATION, VINTAGE_DEVIATION};
use femtochess_core::preferences::Preferences;
use femtochess_core::session::{FinishedGame, Phase, Session};
use femtochess_core::standing::{Known, Over, Rated, Signed, clamp_elo};

pub use femtochess_core::standing::{PlayerRating, RatingSource, lichess_pool};

use crate::command::RatingCommand;
use crate::navigation::{Asked, Touch};
use crate::training::TrainingChoice;
use crate::{Command, Language, Opponent, Ui, text};

/// The names of the player and of a guest in the saved games.
pub(crate) const PLAYER: &str = "Player";
pub(crate) const GUEST: &str = "Guest";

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

fn rated(own: &PlayerRating) -> String {
    let doubtful = own.source == RatingSource::Games { provisional: true };
    shown(own.elo, doubtful)
}

fn of(estimate: &Estimate) -> String {
    estimate
        .elo()
        .map_or_else(String::new, |elo| shown(elo, estimate.provisional()))
}

impl Ui {
    /// To keep on the card.
    pub fn estimate(&self) -> &Estimate {
        &self.rating.estimate
    }

    /// Someone else than the player plays: nothing counts, until told otherwise or the device
    /// starts again.
    pub fn guest(&self) -> bool {
        self.rating.guest()
    }

    /// What the player says of their strength, and Lichess: their rating in the pool of the time
    /// control (then rapid, classical, blitz), not a provisional one.
    fn known(&self) -> Known<'_> {
        let pool = lichess_pool(self.prefs.cadence);
        let rated = [pool, "rapid", "classical", "blitz"]
            .into_iter()
            .find_map(|name| {
                let perf = self.lichess.ratings.get(name)?;
                let rating = perf.rating.filter(|_| perf.games > 0 && !perf.prov)?;
                Some((rating, name))
            });
        Known {
            prefs: &self.prefs,
            lichess: rated.filter(|_| self.signed_in()),
        }
    }

    /// The player's rating, within Maia's range ([`femtochess_core::standing::Standing::rating`]).
    pub fn player_rating(&self) -> PlayerRating {
        self.rating.rating(self.known())
    }

    /// The player's own rating, however doubtful; none for a guest, or before their first game.
    pub(crate) fn own_rating(&self) -> Option<PlayerRating> {
        self.rating.own(self.known())
    }

    /// Maia's level in the next game: the player's, when it follows it.
    pub(crate) fn next_level(&self) -> u32 {
        self.rating.next_level(self.known())
    }

    /// As a game begins, however it does: Maia at the player's level, when it follows it.
    /// Whether the preferences changed.
    pub(crate) fn follow_level(&mut self, session: &Session) -> bool {
        if !self.rating.begins(session) {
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
            (None, Some(own)) => text::you_rated(lang, &rated(&own)),
        }
    }

    /// The settings' row: "1519?", "Lichess Rapid 1720"; before the first game, how to have one.
    pub(crate) fn rating_row(&self) -> String {
        let lang = self.language();
        match self.own_rating() {
            Some(PlayerRating {
                elo,
                source: RatingSource::Lichess(pool),
            }) => text::rating_lichess(lang, &pool, elo),
            Some(own) => rated(&own),
            None if self.rating.guest() => text::guest_plays(lang),
            None => text::rating_none(lang),
        }
    }

    /// The opponent of the preferences, if its strength is known.
    fn rated_opponent(&self) -> Option<Rated> {
        let opponent = self.plays();
        let (rating, deviation) = match opponent {
            Opponent::HumanLike if self.card.maia => (self.prefs.elo, MAIA_DEVIATION),
            Opponent::HumanLike | Opponent::Strong => return None,
            // A cartridge's program is another one than its machine's.
            Opponent::Vintage if self.vintage_module().is_some() => return None,
            Opponent::Vintage => {
                let program = femtochess_core::vintage::program(&self.prefs.vintage)?;
                (u32::from(program.elo?), VINTAGE_DEVIATION)
            }
        };
        Some(Rated {
            name: self.opponent_name(&self.prefs),
            rating,
            deviation,
            vintage: opponent == Opponent::Vintage,
        })
    }

    /// A game is over: it counts, or not. Whether the estimate changed: to keep.
    pub(crate) fn game_over(&mut self, session: &Session, finished: &FinishedGame) -> bool {
        // A game over again, or another one: who played is to be asked anew.
        if let Asked::WhoPlayed(_) = self.asked {
            self.asked = Asked::Nothing;
        }
        if finished.two_players {
            return false;
        }
        let opponent = self.rated_opponent();
        self.rating
            .game_over(finished, opponent, session.watching())
    }

    /// The last game over, while it is the session's.
    fn over(&self, session: &Session) -> Option<&Over> {
        let shown = matches!(session.phase(), Phase::Over(_));
        self.rating
            .over()
            .filter(|over| shown && over.game() == session.game_id())
    }

    /// Whether a guest plays, or played the game just over.
    pub(crate) fn guest_plays(&self, session: &Session) -> bool {
        self.over(session)
            .filter(|over| over.open())
            .map_or(self.rating.guest(), Over::guest)
    }

    /// Who played `game` as its record names them: the player, or a guest; and the player's
    /// rating when they played it, if it is known.
    pub fn signed(&self, game: u64) -> (&str, Option<u32>) {
        match self.rating.signed(game, self.known()) {
            Signed::Guest => (GUEST, None),
            Signed::Player(elo) => (
                self.players
                    .as_ref()
                    .and_then(|p| p.name(p.active))
                    .unwrap_or(PLAYER),
                elo,
            ),
        }
    }

    /// Asks who played the game just over.
    pub(crate) fn ask_who(&mut self) {
        if let Some(over) = self.rating.over().filter(|over| over.open()) {
            self.asked = Asked::WhoPlayed(over.game());
        }
    }

    /// What the end of the game says of the player's rating.
    pub(crate) fn rating_told(&self, session: &Session) -> Option<Told> {
        let lang = self.language();
        let over = self.over(session)?;
        let text = match over.uncounted() {
            Some(why) => text::not_counted(lang, why),
            None => {
                let now = of(&self.rating.estimate);
                match over.before().elo() {
                    Some(_) => format!("{} → {now}", of(over.before())),
                    None => now,
                }
            }
        };
        Some(Told {
            text,
            counted: over.uncounted().is_none(),
            open: over.open(),
        })
    }

    pub(crate) fn who_view(&self, session: &Session) -> Option<WhoView> {
        let lang = self.language();
        let over = self.over(session)?;
        if self.asked != Asked::WhoPlayed(over.game()) {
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
                    let elo = self.own_rating().map_or(self.prefs.elo, |own| own.elo);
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
                self.rating.start_over();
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
        let own = self.own_rating().map(|own| (own.elo, own.source));
        let (headline, detail) = match own {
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
            None if self.rating.guest() => ("–".into(), text::guest_plays(lang)),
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

#[cfg(test)]
mod tests;
