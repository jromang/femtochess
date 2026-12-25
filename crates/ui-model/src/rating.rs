//! The player's rating (#137): estimated from their games against Maia and the rated vintage
//! programs, shown as a game ends, on its page in the settings and on New game; Maia's level
//! following it; and the guests, whose games do not count.

use femtochess_core::estimate::{
    Estimate, MAIA_DEVIATION, Result, Uncounted, VINTAGE_DEVIATION, score, uncounted,
};
use femtochess_core::preferences::{ELO_MAX, ELO_MIN, FARTHEST, Preferences};
use femtochess_core::session::{FinishedGame, Phase, Session};

use crate::settings::SettingsScreen;
use crate::training::TrainingChoice;
use crate::{
    Command, Language, Opponent, PlayerRating, RatingSource, Ui, clamp_elo, lichess_pool, text,
};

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
    /// Who played it is being asked.
    asking: bool,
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

impl Ui {
    /// The player's rating by their games, as it was kept (its text).
    pub fn set_estimate(&mut self, kept: &str) {
        self.estimate = Estimate::from_toml(kept);
    }

    /// To keep on the card.
    pub fn estimate(&self) -> &Estimate {
        &self.estimate
    }

    /// Someone else than the player plays: nothing counts, until told otherwise or the device
    /// starts again.
    pub fn guest(&self) -> bool {
        self.guest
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
        if self.guest {
            return None;
        }
        self.rating_with(&self.estimate)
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
                let perf = self.lichess_ratings.get(name)?;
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
        if std::mem::replace(&mut self.followed, game) == game {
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
            None if self.guest => text::guest_plays(lang),
            None => text::rating_none(lang),
        }
    }

    /// The opponent of the preferences, if its strength is known.
    fn rated_opponent(&self) -> Option<(u32, f64)> {
        match self.plays() {
            Opponent::HumanLike => self.maia.then_some((self.prefs.elo, MAIA_DEVIATION)),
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
        // Gone on with after its end, then over again: only the last end counts.
        let again = self
            .over
            .take()
            .filter(|over| over.game == finished.id && finished.end.is_some());
        let revised = again.as_ref().is_some_and(|over| over.why.is_none());
        if let Some(over) = again {
            self.estimate = over.before;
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
        let why = uncounted(finished, vintage).or(self.guest.then_some(Uncounted::Guest));
        let over = Over {
            game: finished.id,
            result: Result {
                opponent: self.opponent_name(&self.prefs),
                rating,
                deviation,
                score: score(end.winner(), finished.human),
            },
            before: self.estimate.clone(),
            why,
            asking: false,
        };
        if why.is_none() {
            self.estimate.count(&over.result);
        }
        self.over = Some(over);
        why.is_none()
    }

    /// The last game over, while it is the session's.
    fn over(&self, session: &Session) -> Option<&Over> {
        let shown = matches!(session.phase(), Phase::Over(_));
        self.over
            .as_ref()
            .filter(|over| shown && over.game == session.game_id())
    }

    /// Whether a guest plays, or played the game just over.
    pub(crate) fn guest_plays(&self, session: &Session) -> bool {
        self.over(session)
            .filter(|over| over.open())
            .map_or(self.guest, |over| over.why.is_some())
    }

    /// Who played `game` as its record names them: the player, or a guest; and the player's
    /// rating when they played it, if it is known.
    pub fn signed(&self, game: u64) -> (&'static str, Option<u32>) {
        let over = self
            .over
            .as_ref()
            .filter(|over| over.game == game && over.open());
        if over.map_or(self.guest, |over| over.why.is_some()) {
            return (GUEST, None);
        }
        let estimate = over.map_or(&self.estimate, |over| &over.before);
        let elo = self
            .rating_with(estimate)
            .filter(|(_, source)| *source != RatingSource::Games { provisional: true })
            .map(|own| own.0);
        (PLAYER, elo)
    }

    /// Asks who played the game just over.
    pub(crate) fn ask_who(&mut self, asking: bool) {
        if let Some(over) = self.over.as_mut().filter(|over| over.open()) {
            over.asking = asking;
        }
    }

    /// The game just over was a guest's, or the player's after all. Whether the estimate
    /// changed.
    pub(crate) fn who_played(&mut self, guest: bool) -> bool {
        let Some(over) = self.over.as_mut().filter(|over| over.open()) else {
            return false;
        };
        over.asking = false;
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

    /// What the end of the game says of the player's rating.
    pub(crate) fn rating_told(&self, session: &Session) -> Option<Told> {
        let lang = self.language();
        let over = self.over(session)?;
        let text = match over.why {
            Some(why) => text::not_counted(lang, why),
            None => {
                let now = of(&self.estimate);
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
        self.over(session).filter(|over| over.asking)?;
        Some(WhoView {
            title: text::who_played(lang),
            detail: text::who_played_detail(lang),
            me: text::who_me(lang),
            guest: text::who_guest(lang),
        })
    }

    /// A command of the rating's page, `sure` when Start over was tapped just before: whether
    /// the preferences changed, and the estimate.
    pub(crate) fn rating_command(&mut self, command: Command, sure: bool) -> (bool, bool) {
        let before = self.prefs.clone();
        match command {
            Command::OpenRating => self.settings = Some(SettingsScreen::Rating),
            Command::RatingByHand(true) if self.prefs.player_elo.is_none() => {
                let elo = self.own_rating().map_or(self.prefs.elo, |own| own.0);
                self.prefs.player_elo = Some(clamp_elo((elo + 25) / 50 * 50));
            }
            Command::RatingByHand(false) => self.prefs.player_elo = None,
            Command::RatingDown | Command::RatingUp => {
                let up = command == Command::RatingUp;
                self.prefs.player_elo = self
                    .prefs
                    .player_elo
                    .map(|elo| clamp_elo(if up { elo + 50 } else { elo.saturating_sub(50) }));
            }
            Command::MaiaFollows(follows) => {
                if follows != self.prefs.maia_follows.is_some() {
                    self.prefs.maia_follows = follows.then_some(0);
                }
            }
            Command::StartRatingOver if self.estimate.games > 0 => {
                if sure {
                    self.estimate = Estimate::default();
                    self.over = None;
                    return (false, true);
                }
                self.sure = true;
            }
            _ => {}
        }
        (self.prefs != before, false)
    }

    pub(crate) fn rating_view(&self) -> RatingView {
        let lang = self.language();
        let by_hand = self.prefs.player_elo.is_some();
        let games = self.estimate.games;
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
                text::rating_beside(lang, &of(&self.estimate)),
            ),
            Some((elo, _)) => (elo.to_string(), text::rating_set(lang)),
            None if self.guest => ("–".into(), text::guest_plays(lang)),
            None => ("–".into(), text::rating_none(lang)),
        };
        let follows = self.prefs.maia_follows.is_some();
        RatingView {
            title: text::your_rating(lang),
            start_over: match (games, self.sure) {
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
mod tests {
    use super::*;
    use crate::{View, view};
    use femtochess_core::game::{Game, GameEnd};
    use femtochess_core::session::{Aids, Effect, Settings};
    use femtochess_core::shakmaty::uci::UciMove;
    use femtochess_core::shakmaty::{Color, Position};
    use std::time::Duration;

    const T: Duration = Duration::from_secs(1);
    const EN: Language = Language::En;

    fn ui(prefs: Preferences) -> Ui {
        let available = vec![Opponent::HumanLike, Opponent::Strong, Opponent::Vintage];
        let mut ui = Ui::new(prefs, available, 1);
        ui.set_maia(true);
        ui
    }

    /// A game over, that `winner` won, the player White.
    fn over(id: u64, winner: Color) -> FinishedGame {
        let mut game = Game::new();
        for _ in 0..12 {
            let m = game.current().legal_moves()[0];
            game.play(m);
        }
        FinishedGame {
            id,
            game,
            human: Color::White,
            switches: Vec::new(),
            aids: Aids::default(),
            recorded: false,
            end: Some(GameEnd::Resignation { loser: !winner }),
            online: false,
        }
    }

    fn page(s: &Session, ui: &Ui) -> RatingView {
        let View::Rating(v) = view(s, ui, "Maia 1500", T) else {
            panic!("the rating's page")
        };
        v
    }

    fn new_game(s: &Session, ui: &Ui) -> crate::NewGameView {
        let View::NewGame(v) = view(s, ui, "Maia 1500", T) else {
            panic!("New game")
        };
        v
    }

    #[test]
    fn games_against_maia_move_it() {
        let s = Session::new(Settings::default());
        let mut ui = ui(Preferences::default());
        assert_eq!(ui.rating_row(), text::rating_none(EN));
        assert!(ui.game_over(&s, &over(1, Color::White)));
        let first = ui.estimate().elo().expect("a rating");
        assert!(first > 1600, "{first}");
        assert_eq!(ui.rating_row(), format!("{first}?"));
        // Too doubtful for the rest: Maia's level stands in.
        assert_eq!(ui.player_rating().source, RatingSource::Maia);
        // The same game over again, taken back since: its first end no longer counts.
        let mut again = over(1, Color::White);
        again.aids.taken_back = true;
        assert!(ui.game_over(&s, &again));
        assert_eq!(ui.estimate().games, 0);
        // Not Gaia's, nor an online one's, nor an unfinished one.
        let mut online = over(2, Color::White);
        online.online = true;
        let mut left = over(3, Color::White);
        left.end = None;
        for game in [online, left] {
            assert!(!ui.game_over(&s, &game));
        }
        ui.prefs.opponent = Opponent::Strong;
        assert!(!ui.game_over(&s, &over(4, Color::White)));
        assert_eq!(ui.estimate().games, 0);
    }

    #[test]
    fn a_guests_games_do_not_count() {
        let mut s = Session::new(Settings::default());
        let mut ui = ui(Preferences::default());
        ui.apply(&mut s, Command::ToggleGuest, T);
        assert!(!ui.game_over(&s, &over(1, Color::Black)));
        assert_eq!(ui.signed(1), (GUEST, None));
        // It was the player after all, then not.
        let applied = ui.apply(&mut s, Command::WhoPlayed(false), T);
        assert!(applied.estimate_changed && applied.save_again);
        assert_eq!(ui.estimate().games, 1);
        assert_eq!(ui.signed(1), (PLAYER, None));
        assert_eq!(ui.signed(2).0, GUEST, "the next one");
        let applied = ui.apply(&mut s, Command::WhoPlayed(true), T);
        assert!(applied.estimate_changed);
        assert_eq!(ui.estimate().games, 0);
        assert!(!ui.apply(&mut s, Command::WhoPlayed(true), T).save_again);
        // A game with a hint does not count, whoever played it.
        ui.apply(&mut s, Command::ToggleGuest, T);
        let mut hinted = over(2, Color::White);
        hinted.aids.hint = true;
        ui.game_over(&s, &hinted);
        assert!(!ui.apply(&mut s, Command::WhoPlayed(false), T).save_again);
        assert_eq!(ui.estimate().games, 0);
    }

    /// A vintage program the catalogue rates counts, unless it was hurried.
    #[test]
    fn games_against_the_vintage_machines() {
        let s = Session::new(Settings::default());
        let program = femtochess_core::vintage::PROGRAMS
            .iter()
            .find(|p| p.elo.is_some())
            .expect("one with a rating");
        let mut ui = ui(Preferences {
            opponent: Opponent::Vintage,
            vintage: program.set.into(),
            ..Preferences::default()
        });
        ui.set_vintages(vec![program.set.to_string()]);
        let mut hurried = over(1, Color::White);
        hurried.aids.moved_now = true;
        assert!(!ui.game_over(&s, &hurried));
        assert!(ui.game_over(&s, &over(2, Color::White)));
        assert!(ui.estimate().elo() > program.elo.map(u32::from));
        ui.prefs.vintage = "turochamp".into();
        assert!(!ui.game_over(&s, &over(3, Color::White)), "no rating");
    }

    /// The end of a game on the board: the rating before and after, then who played.
    #[test]
    fn the_end_of_a_game_tells_it() {
        let mut s = Session::new(Settings::default());
        let mut ui = ui(Preferences::default());
        ui.prefs.color = crate::ColorChoice::White;
        ui.apply(&mut s, Command::OpenNewGame, T);
        ui.apply(&mut s, Command::Start, T);
        let start = femtochess_core::board::codes_from_board(
            &femtochess_core::shakmaty::Board::new(),
            femtochess_core::board::Orientation::WhiteBottom,
        );
        s.on_board(&start, T);
        let moves = [
            "e2e4", "e7e5", "f1c4", "b8c6", "d1h5", "a7a6", "a2a3", "a6a5", "b2b3", "a5a4", "h5f7",
        ];
        let mut ended = None;
        let mut effects = Vec::new();
        for (i, uci) in moves.iter().enumerate() {
            let uci: UciMove = uci.parse().expect("a move");
            let m = uci.to_move(s.game().current()).expect("legal");
            if i % 2 == 1 {
                let id = effects
                    .iter()
                    .find_map(|e| match e {
                        Effect::Search { id, .. } => Some(*id),
                        _ => None,
                    })
                    .expect("a search");
                s.on_engine_move(id, m, T);
            }
            let mut after = s.game().current().clone();
            after.play_unchecked(m);
            let codes = femtochess_core::board::codes_from_board(
                after.board(),
                femtochess_core::board::Orientation::WhiteBottom,
            );
            let at = Duration::from_secs(10 * (i as u64 + 1));
            effects = s.on_board(&codes, at);
            effects.extend(s.on_tick(at + Duration::from_secs(3)));
            for effect in &effects {
                if let Effect::GameFinished(finished) = effect {
                    ended = Some(finished.clone());
                }
            }
        }
        let ended = ended.expect("checkmate");
        assert!(ui.game_over(&s, &ended));
        let shown = |s: &Session, ui: &Ui| {
            let View::Game(g) = view(s, ui, "Maia 1500", Duration::from_secs(200)) else {
                panic!("the game")
            };
            g
        };
        let g = shown(&s, &ui);
        let told = g.rating.expect("told");
        assert!(told.counted && told.open);
        assert_eq!(told.text, ui.rating_row());
        ui.apply(&mut s, Command::AskWho, T);
        assert!(shown(&s, &ui).who.is_some());
        ui.apply(&mut s, Command::WhoPlayed(true), T);
        let g = shown(&s, &ui);
        assert_eq!(g.who, None);
        assert_eq!(g.you.name, text::guest(EN));
        assert_eq!(
            g.rating.expect("told").text,
            text::not_counted(EN, Uncounted::Guest)
        );
    }

    #[test]
    fn maia_follows_the_player() {
        let mut s = Session::new(Settings::default());
        let mut ui = ui(Preferences::default());
        ui.apply(&mut s, Command::OpenRating, T);
        ui.apply(&mut s, Command::MaiaFollows(true), T);
        ui.apply(&mut s, Command::CloseSettings, T);
        ui.apply(&mut s, Command::CloseSettings, T);
        // No rating yet: Maia as it was set.
        ui.apply(&mut s, Command::OpenNewGame, T);
        assert_eq!(new_game(&s, &ui).elo, "1500");
        assert_eq!(new_game(&s, &ui).player, "");
        ui.apply(&mut s, Command::CloseNewGame, T);
        ui.game_over(&s, &over(1, Color::White));
        let elo = ui.estimate().elo().expect("a rating");
        let level = (elo + 50) / 100 * 100;
        ui.apply(&mut s, Command::OpenNewGame, T);
        assert_eq!(new_game(&s, &ui).elo, level.to_string());
        assert_eq!(new_game(&s, &ui).player, text::your_level(EN));
        // − and +: how far from it, within bounds.
        for _ in 0..3 {
            ui.apply(&mut s, Command::Weaker, T);
        }
        let v = new_game(&s, &ui);
        assert_eq!(v.player, text::you_rated(EN, "−200"));
        assert!(v.elo.parse::<u32>().expect("a number") < level);
        ui.apply(&mut s, Command::Start, T);
        assert_eq!(ui.preferences().maia_follows, Some(-200));
        assert_eq!(ui.preferences().elo.to_string(), v.elo);
        assert!(!ui.follow_level(&s), "as New game showed it");
        // For a guest, as it was.
        ui.apply(&mut s, Command::ToggleGuest, T);
        assert_eq!(ui.next_level(), ui.preferences().elo);
    }

    #[test]
    fn its_page() {
        let mut s = Session::new(Settings::default());
        let mut ui = ui(Preferences::default());
        ui.apply(&mut s, Command::OpenRating, T);
        let v = page(&s, &ui);
        assert_eq!((v.headline.as_str(), v.start_over.as_str()), ("–", ""));
        for (id, winner) in [(1, Color::White), (2, Color::Black)] {
            ui.game_over(&s, &over(id, winner));
        }
        let v = page(&s, &ui);
        assert_eq!(v.headline, ui.rating_row());
        assert_eq!(v.detail, text::rating_settling(EN, 2));
        assert_eq!(v.games.len(), 2);
        assert_eq!(
            (v.games[0].0.as_str(), &v.games[0].1),
            ("Maia 1500", &text::result_lost(EN))
        );
        assert!(v.games[0].2.starts_with('−') && v.games[1].2.starts_with('+'));
        // By hand, the games still count underneath.
        assert!(
            ui.apply(&mut s, Command::RatingByHand(true), T)
                .preferences_changed
        );
        assert!(page(&s, &ui).by_hand);
        let games = ui.estimate().elo().expect("a rating");
        assert!(page(&s, &ui).detail.contains(&games.to_string()));
        // Start over, asked for twice; another touch forgets the first.
        ui.apply(&mut s, Command::StartRatingOver, T);
        ui.apply(&mut s, Command::RatingByHand(false), T);
        assert!(
            !ui.apply(&mut s, Command::StartRatingOver, T)
                .estimate_changed
        );
        assert_eq!(page(&s, &ui).start_over, text::rating_sure(EN));
        assert!(
            ui.apply(&mut s, Command::StartRatingOver, T)
                .estimate_changed
        );
        assert_eq!(ui.estimate(), &Estimate::default());
    }
}
