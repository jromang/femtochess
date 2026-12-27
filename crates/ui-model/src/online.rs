//! Lichess on the screens: the lobby, the AI's choices, a seek, and the news of the account and
//! of the game followed ([`Followed`]).

use std::time::Duration;

use femtochess_core::clock::TimeControl;
use femtochess_core::preferences::{AI_LEVELS, ColorChoice, ONLINE_TIMES};
use femtochess_core::session::{Effect, Phase, Session};
use femtochess_core::shakmaty::{Color, Move};
use femtochess_lichess::board::{
    Challenge, ChallengeClock, ColorWish, GameFull, GameMessage, Player,
};
use femtochess_lichess::play::Followed;
use femtochess_lichess::service::{Account, Event, Request};

use crate::lichess::Waiting;
use crate::navigation::{Asked, Stack};
use crate::{Applied, Choice, Language, Qr, Ui, text};

/// The Lichess screens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LichessPage {
    /// Signing in, or the account.
    Account,
    Lobby,
    /// The Lichess AI's level, colour and clock.
    Ai,
}

/// What a saved online game's PGN says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OnlineTags {
    /// "Casual rapid game" / "Rated classical game".
    pub event: String,
    /// The game's page.
    pub site: String,
    pub white: String,
    pub black: String,
    pub white_elo: Option<u32>,
    pub black_elo: Option<u32>,
    /// PGN form: "600+5".
    pub time_control: String,
}

/// A tile of the lobby.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tile {
    pub label: String,
    pub sub: String,
}

/// The Lichess lobby.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LobbyView {
    pub title: String,
    /// The account, at the top right: to its screen (sign out).
    pub user: String,
    /// The quick pairings, as [`crate::Command::Seek`] numbers them.
    pub times: Vec<Tile>,
    pub ai: Tile,
    /// Casual or rated.
    pub modes: Vec<Choice>,
    /// No engine help, or what went wrong.
    pub note: String,
    pub problem: bool,
}

/// The Lichess AI's choices.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AiView {
    pub title: String,
    pub levels: Vec<Choice>,
    pub colors: Vec<Choice>,
    pub clock_label: String,
    pub time: String,
    pub start: String,
}

/// A challenge from another player.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChallengeView {
    pub title: String,
    pub name: String,
    pub rating: String,
    /// "Casual · Rapid 10+5".
    pub detail: String,
    /// "You play Black".
    pub color: String,
    pub accept: String,
    pub decline: String,
}

/// A challenge's clock: "10+5".
pub(crate) fn challenge_clock(challenge: &Challenge) -> String {
    match challenge.time_control {
        ChallengeClock::Clock { limit, increment } => clock_of(limit, increment).label(),
        ChallengeClock::Other => String::new(),
    }
}

fn clock_of(limit: u64, increment: u64) -> TimeControl {
    TimeControl {
        base: Duration::from_secs(limit),
        increment: Duration::from_secs(increment),
    }
}

/// Waiting for a game.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SeekingView {
    pub title: String,
    pub headline: String,
    pub detail: String,
    /// The way back; none once a challenge is sent.
    pub cancel: Option<String>,
}

fn player_name(lang: Language, player: &Player) -> String {
    match (&player.name, player.ai_level) {
        (Some(name), _) => name.clone(),
        (None, Some(level)) => text::ai_name(lang, level),
        (None, None) => text::anonymous(lang),
    }
}

/// The opponent on the screens (the AI's name is shorter than in the PGN).
pub(crate) fn opponent_name(lang: Language, game: &Followed) -> String {
    let them = game.player(!game.human);
    match them.ai_level {
        Some(level) => text::ai_short(lang, level),
        None => player_name(lang, them),
    }
}

impl Ui {
    /// The online game in progress, if any.
    pub(crate) fn online_in_progress(&self, session: &Session) -> Option<&Followed> {
        self.lichess.online.as_ref().filter(|_| {
            session.remote() && !matches!(session.phase(), Phase::Over(_) | Phase::WaitingForStart)
        })
    }

    /// The followed game, while the session plays it (in progress or just over).
    pub(crate) fn online_game(&self, session: &Session) -> Option<&Followed> {
        self.lichess.online.as_ref().filter(|_| session.remote())
    }

    /// The player's move, for the server (from [`Effect::SendMove`]).
    pub(crate) fn send_move(&self, m: Move) -> Option<Request> {
        self.lichess.online.as_ref().map(|game| game.play(m))
    }

    /// The PGN tags of the online game the session plays, if it does.
    pub fn online_tags(&self, session: &Session) -> Option<OnlineTags> {
        let game = self.online_game(session)?;
        // For the PGN tags, in English.
        let name = |color| player_name(Language::En, game.player(color));
        Some(OnlineTags {
            event: game.event(),
            site: game.site(),
            white: name(Color::White),
            black: name(Color::Black),
            white_elo: game.white.rating,
            black_elo: game.black.rating,
            time_control: game.time_control(),
        })
    }

    /// News from Lichess: the account, a seek, the followed game's messages.
    pub(crate) fn on_lichess(
        &mut self,
        session: &mut Session,
        event: Event,
        now: Duration,
    ) -> Applied {
        let mut applied = Applied::default();
        match event {
            Event::Account(account) => {
                self.sharing.stop_broadcast();
                let signed_in = matches!(account, Account::SignedIn { .. });
                let was_signed_in = matches!(self.lichess.account, Account::SignedIn { .. });
                if signed_in && !was_signed_in && self.stack.lichess == Some(LichessPage::Account) {
                    // Just signed in on that screen: on to the lobby.
                    self.stack.lichess = Some(LichessPage::Lobby);
                    applied.online.push(Request::Listen(true));
                }
                if !signed_in {
                    if self.stack.lichess.is_some() {
                        self.stack.lichess = Some(LichessPage::Account);
                    }
                    self.lichess.waiting = None;
                }
                self.lichess.set_account(account);
            }
            Event::Seeking(false) => self.lichess.no_longer(Waiting::Seek),
            // A game about to start says so.
            Event::Seeking(true) => {
                self.lichess.waiting = self.lichess.waiting.or(Some(Waiting::Seek));
            }
            Event::Connection(up) => self.lichess.connection_lost = !up,
            Event::Challenge(challenge) => {
                if !self.lichess.challenges.iter().any(|c| c.id == challenge.id) {
                    self.lichess.challenges.push(challenge);
                }
            }
            Event::ChallengeGone(id) => self.lichess.challenges.retain(|c| c.id != id),
            Event::Shared { id, result } => self.share_result(id, result),
            Event::Broadcast(response) => self.broadcast_result(session, response),
            Event::Analysis { id, help } => self.on_lichess_help(session, id, help),
            // Maia's opponent rating may change with them.
            Event::Ratings(ratings) => {
                self.on_lichess_ratings(ratings);
                applied.preferences_changed = true;
            }
            Event::Problem(failure) => {
                self.lichess.problem = Some(failure);
                self.lichess.no_longer(Waiting::Start);
            }
            Event::Game { id, message } => match message {
                GameMessage::GameFull(full) => {
                    applied.effects = self.game_full(session, *full, now);
                }
                GameMessage::GameState(state) => {
                    let online = self.lichess.online.as_mut().filter(|game| game.id == id);
                    if let Some(game) = online {
                        applied.effects = game.follow(&state, session, now);
                    }
                }
                GameMessage::OpponentGone {
                    gone,
                    claim_win_in_seconds,
                } => {
                    if let Some(game) = self.lichess.online.as_mut().filter(|g| g.id == id) {
                        game.opponent_gone(gone, claim_win_in_seconds, now);
                    }
                }
                GameMessage::Other => {}
            },
            Event::GameClosed { .. } => {
                let seeking = self.lichess.waiting == Some(Waiting::Seek);
                if self.stack.lichess.is_none() && !seeking {
                    applied.online.push(Request::Listen(false));
                }
            }
        }
        applied
    }

    fn game_full(&mut self, session: &mut Session, full: GameFull, now: Duration) -> Vec<Effect> {
        // Sent again after a reconnection: the same game goes on.
        let online = self
            .lichess
            .online
            .as_mut()
            .filter(|game| game.id == full.id);
        if let Some(game) = online.filter(|_| session.remote()) {
            self.lichess.connection_lost = false;
            return game.follow(&full.state, session, now);
        }
        let user = match &self.lichess.account {
            Account::SignedIn { user } => user.as_str(),
            _ => "",
        };
        let (game, effects) = Followed::start(full, user, session, now);
        self.lichess.online = Some(game);
        self.lichess.connection_lost = false;
        self.lichess.waiting = None;
        self.lichess.problem = None;
        // The game shows; the settings, over it, stay as they are.
        let settings = self.stack.settings.take();
        self.stack = Stack {
            settings,
            ..Stack::default()
        };
        if self.asked == Asked::Resign {
            self.asked = Asked::Nothing;
        }
        effects
    }

    /// Whether the account is signed in.
    pub(crate) fn signed_in(&self) -> bool {
        matches!(self.lichess.account, Account::SignedIn { .. })
    }

    pub(crate) fn lobby_view(&self) -> LobbyView {
        let lang = self.language();
        let user = match &self.lichess.account {
            Account::SignedIn { user } => user.clone(),
            _ => String::new(),
        };
        let (note, problem) = match &self.lichess.problem {
            Some(failure) => (text::failure(lang, failure), true),
            None => (text::no_engine_help(lang), false),
        };
        LobbyView {
            title: text::LICHESS.to_string(),
            user,
            times: ONLINE_TIMES
                .iter()
                .map(|&tc| Tile {
                    label: tc.label(),
                    sub: text::speed(lang, tc),
                })
                .collect(),
            ai: Tile {
                label: text::lichess_ai(lang),
                sub: text::level(lang, self.prefs.ai_level),
            },
            modes: [(false, text::casual(lang)), (true, text::rated(lang))]
                .into_iter()
                .map(|(rated, label)| Choice {
                    label,
                    selected: self.prefs.online_rated == rated,
                    enabled: true,
                })
                .collect(),
            note,
            problem,
        }
    }

    pub(crate) fn ai_view(&self) -> AiView {
        let lang = self.language();
        let colors = [
            (ColorChoice::White, text::white(lang)),
            (ColorChoice::Random, text::random(lang)),
            (ColorChoice::Black, text::black(lang)),
        ];
        AiView {
            title: text::lichess_ai(lang),
            levels: AI_LEVELS
                .map(|level| Choice {
                    label: level.to_string(),
                    selected: self.prefs.ai_level == level,
                    enabled: true,
                })
                .collect(),
            colors: colors
                .into_iter()
                .map(|(c, label)| Choice {
                    label,
                    selected: self.prefs.color == c,
                    enabled: true,
                })
                .collect(),
            clock_label: text::clock(lang),
            time: self.ai_time().label(),
            start: text::start(lang),
        }
    }

    pub(crate) fn seeking_view(&self) -> SeekingView {
        let lang = self.language();
        let starting = self.lichess.waiting == Some(Waiting::Start);
        SeekingView {
            title: text::LICHESS.to_string(),
            headline: if starting {
                text::starting(lang)
            } else {
                text::looking(lang)
            },
            detail: self.lichess.label.clone(),
            cancel: (!starting).then(|| text::cancel(lang)),
        }
    }

    pub(crate) fn challenge_view(&self, challenge: &Challenge) -> ChallengeView {
        let lang = self.language();
        let rated = if challenge.rated {
            text::rated(lang)
        } else {
            text::casual(lang)
        };
        let detail = match challenge.time_control {
            ChallengeClock::Clock { limit, increment } => {
                let tc = clock_of(limit, increment);
                format!("{rated} · {} {}", text::speed(lang, tc), tc.label())
            }
            ChallengeClock::Other => rated,
        };
        ChallengeView {
            title: text::challenge(lang),
            name: challenge.challenger.name.clone(),
            rating: challenge
                .challenger
                .rating
                .map(|r| r.to_string())
                .unwrap_or_default(),
            detail,
            color: match challenge.color {
                ColorWish::White => text::you_play_black(lang),
                ColorWish::Black => text::you_play_white(lang),
                ColorWish::Random => text::random_colours(lang),
            },
            accept: text::accept(lang),
            decline: text::decline(lang),
        }
    }

    /// The clock chosen for a game against the AI.
    pub(crate) fn ai_time(&self) -> TimeControl {
        ONLINE_TIMES[self.lichess.ai_time % ONLINE_TIMES.len()]
    }
}

/// The Lichess screen: signing in by QR code, then the account.
#[derive(Clone, Debug, PartialEq)]
pub struct LichessView {
    pub title: String,
    /// At the top right: "Signed in", or nothing.
    pub status: String,
    pub qr: Option<Qr>,
    pub headline: String,
    pub text: String,
    /// The sign-in page's address, for a computer.
    pub address: String,
    /// The button: "Sign out", "Try again"; none while waiting.
    pub action: Option<String>,
}

/// `code`: what a phone scans to sign in.
pub(crate) fn lichess_view(lang: Language, status: &Account, code: Option<&Qr>) -> LichessView {
    let mut view = LichessView {
        title: text::LICHESS.to_string(),
        status: String::new(),
        qr: None,
        headline: String::new(),
        text: String::new(),
        address: String::new(),
        action: None,
    };
    match status {
        Account::Checking => view.headline = text::checking(lang),
        Account::SignedOut => {
            view.headline = text::not_signed_in(lang);
            view.action = Some(text::sign_in(lang));
        }
        Account::Waiting { address, .. } => {
            view.qr = code.cloned();
            view.headline = text::scan(lang);
            view.text = text::scan_hint(lang);
            view.address = text::or_open(lang, address);
        }
        Account::SignedIn { user } => {
            view.status = text::signed_in(lang);
            view.headline.clone_from(user);
            view.text = text::ready_online(lang);
            view.action = Some(text::sign_out(lang));
        }
        Account::Failed(why) => {
            view.headline = text::cannot_sign_in(lang);
            view.text = text::failure(lang, why);
            view.action = Some(text::try_again(lang));
        }
    }
    view
}

impl Ui {
    /// The account's ratings, once signed in.
    pub(crate) fn on_lichess_ratings(&mut self, ratings: femtochess_lichess::Ratings) {
        self.lichess.ratings = ratings;
    }

    pub fn lichess(&self) -> &Account {
        &self.lichess.account
    }
}

#[cfg(test)]
mod tests;
