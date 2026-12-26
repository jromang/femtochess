//! Lichess on the screens: the lobby, the AI's choices, a seek, and a game's messages turned
//! into the session's online moves, clocks and end.

use std::time::Duration;

use femtochess_core::clock::TimeControl;
use femtochess_core::game::GameEnd;
use femtochess_core::preferences::{AI_LEVELS, ColorChoice, ONLINE_TIMES};
use femtochess_core::session::{Effect, Phase, Session};
use femtochess_core::shakmaty::fen::Fen;
use femtochess_core::shakmaty::uci::UciMove;
use femtochess_core::shakmaty::{CastlingMode, Chess, Color, Move};
use femtochess_lichess::board::{
    Challenge, ChallengeClock, ColorWish, GameFull, GameMessage, GameState, GameStatus, Player,
    Side,
};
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

/// The game followed on Lichess.
#[derive(Clone, Debug)]
pub(crate) struct OnlineGame {
    pub id: String,
    pub human: Color,
    pub rated: bool,
    pub control: TimeControl,
    pub white: String,
    pub black: String,
    pub white_rating: Option<u32>,
    pub black_rating: Option<u32>,
    /// The opponent on the screens (shorter than in the PGN for the AI).
    pub opponent: String,
    pub opponent_offers_draw: bool,
    pub opponent_gone: bool,
    /// When the win can be claimed (the opponent left).
    pub claim_at: Option<Duration>,
}

impl OnlineGame {
    pub(crate) fn opponent(&self) -> &str {
        &self.opponent
    }

    pub(crate) fn rating(&self, color: Color) -> Option<u32> {
        match color {
            Color::White => self.white_rating,
            Color::Black => self.black_rating,
        }
    }
}

/// Lichess's kinds of games, by their clock.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Speed {
    UltraBullet,
    Bullet,
    Blitz,
    Rapid,
    Classical,
}

impl Speed {
    /// From the clock's estimated length: its base and 40 increments.
    pub(crate) fn of(tc: TimeControl) -> Speed {
        match tc.base.as_secs() + 40 * tc.increment.as_secs() {
            0..29 => Speed::UltraBullet,
            29..179 => Speed::Bullet,
            179..479 => Speed::Blitz,
            479..1499 => Speed::Rapid,
            _ => Speed::Classical,
        }
    }

    /// As Lichess writes it in a PGN's event: a tag, never translated.
    fn tag(self) -> &'static str {
        match self {
            Speed::UltraBullet => "ultrabullet",
            Speed::Bullet => "bullet",
            Speed::Blitz => "blitz",
            Speed::Rapid => "rapid",
            Speed::Classical => "classical",
        }
    }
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

fn ms(millis: u64) -> Duration {
    Duration::from_millis(millis)
}

fn player_name(lang: Language, player: &Player) -> String {
    match (&player.name, player.ai_level) {
        (Some(name), _) => name.clone(),
        (None, Some(level)) => text::ai_name(lang, level),
        (None, None) => text::anonymous(lang),
    }
}

/// How Lichess says a game ended.
pub(crate) fn game_end(state: &GameState) -> Option<GameEnd> {
    let winner = state.winner.map(|side| match side {
        Side::White => Color::White,
        Side::Black => Color::Black,
    });
    let lost = |make: fn(Color) -> GameEnd| winner.map_or(GameEnd::Draw, |w| make(!w));
    Some(match state.status {
        GameStatus::Created | GameStatus::Started => return None,
        GameStatus::Mate => winner.map_or(GameEnd::Draw, |winner| GameEnd::Checkmate { winner }),
        GameStatus::Resign => lost(|loser| GameEnd::Resignation { loser }),
        GameStatus::Stalemate => GameEnd::Stalemate,
        GameStatus::OutOfTime => lost(|loser| GameEnd::Timeout { loser }),
        GameStatus::Draw => GameEnd::Draw,
        GameStatus::InsufficientMaterialClaim => GameEnd::InsufficientMaterial,
        GameStatus::Aborted | GameStatus::NoStart => GameEnd::Aborted,
        GameStatus::Timeout
        | GameStatus::Cheat
        | GameStatus::UnknownFinish
        | GameStatus::VariantEnd
        | GameStatus::Other(_) => lost(|loser| GameEnd::Abandoned { loser }),
    })
}

fn moves(state: &GameState) -> Vec<UciMove> {
    state.moves().filter_map(|m| m.parse().ok()).collect()
}

impl Ui {
    /// The online game in progress, if any.
    pub(crate) fn online_in_progress(&self, session: &Session) -> Option<&OnlineGame> {
        self.lichess.online.as_ref().filter(|_| {
            session.remote() && !matches!(session.phase(), Phase::Over(_) | Phase::WaitingForStart)
        })
    }

    /// The followed game, while the session plays it (in progress or just over).
    pub(crate) fn online_game(&self, session: &Session) -> Option<&OnlineGame> {
        self.lichess.online.as_ref().filter(|_| session.remote())
    }

    /// The player's move, for the server (from [`Effect::SendMove`]).
    pub(crate) fn send_move(&self, m: Move) -> Option<Request> {
        self.lichess.online.as_ref().map(|game| Request::Play {
            game: game.id.clone(),
            uci: UciMove::from_standard(m).to_string(),
        })
    }

    /// The PGN tags of the online game the session plays, if it does.
    pub fn online_tags(&self, session: &Session) -> Option<OnlineTags> {
        let game = self.online_game(session)?;
        let rated = if game.rated { "Rated" } else { "Casual" };
        Some(OnlineTags {
            // Lichess's own words, in English: PGN tags are not translated.
            event: format!("{rated} {} game", Speed::of(game.control).tag()),
            site: format!("https://lichess.org/{}", game.id),
            white: game.white.clone(),
            black: game.black.clone(),
            white_elo: game.white_rating,
            black_elo: game.black_rating,
            time_control: format!(
                "{}+{}",
                game.control.base.as_secs(),
                game.control.increment.as_secs()
            ),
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
                self.lichess.account = account;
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
                GameMessage::GameState(state)
                    if self.lichess.online.as_ref().is_some_and(|g| g.id == id) =>
                {
                    applied.effects = self.game_state(session, &state, now);
                }
                GameMessage::OpponentGone {
                    gone,
                    claim_win_in_seconds,
                } => {
                    if let Some(game) = self.lichess.online.as_mut().filter(|g| g.id == id) {
                        game.opponent_gone = gone;
                        game.claim_at = claim_win_in_seconds
                            .filter(|_| gone)
                            .map(|s| now + Duration::from_secs(u64::from(s)));
                    }
                }
                _ => {}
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
        let lang = self.language();
        // Sent again after a reconnection: the same game goes on.
        if session.remote()
            && self
                .lichess
                .online
                .as_ref()
                .is_some_and(|g| g.id == full.id)
        {
            self.lichess.connection_lost = false;
            return self.game_state(session, &full.state, now);
        }
        let user = match &self.lichess.account {
            Account::SignedIn { user } => user.as_str(),
            _ => "",
        };
        let is_me = |p: &Player| {
            p.id.as_deref()
                .is_some_and(|id| id.eq_ignore_ascii_case(user))
                || p.name.as_deref() == Some(user)
        };
        let human = if !is_me(&full.white) && is_me(&full.black) {
            Color::Black
        } else {
            Color::White
        };
        let start = match full.initial_fen.as_str() {
            "" | "startpos" => Chess::default(),
            fen => fen
                .parse::<Fen>()
                .ok()
                .and_then(|f| f.into_position(CastlingMode::Standard).ok())
                .unwrap_or_default(),
        };
        let control = full
            .clock
            .map_or(TimeControl::fischer(15, 10), |c| TimeControl {
                base: ms(c.initial),
                increment: ms(c.increment),
            });
        let them = match human {
            Color::White => &full.black,
            Color::Black => &full.white,
        };
        let opponent = match them.ai_level {
            Some(level) => text::ai_short(lang, level),
            None => player_name(lang, them),
        };
        self.lichess.online = Some(OnlineGame {
            id: full.id.clone(),
            opponent,
            human,
            rated: full.rated,
            control,
            // For the PGN tags, in English.
            white: player_name(Language::En, &full.white),
            black: player_name(Language::En, &full.black),
            white_rating: full.white.rating,
            black_rating: full.black.rating,
            opponent_offers_draw: false,
            opponent_gone: false,
            claim_at: None,
        });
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
        let mut effects = session.start_remote(start, &moves(&full.state), human, control, now);
        effects.extend(self.game_state(session, &full.state, now));
        effects
    }

    fn game_state(
        &mut self,
        session: &mut Session,
        state: &GameState,
        now: Duration,
    ) -> Vec<Effect> {
        let Some(game) = self.lichess.online.as_mut() else {
            return Vec::new();
        };
        let mut effects = session.on_remote_moves(&moves(state), now);
        session.on_remote_clock(ms(state.wtime), ms(state.btime), now);
        game.opponent_offers_draw = match game.human {
            Color::White => state.bdraw,
            Color::Black => state.wdraw,
        };
        if let Some(end) = game_end(state) {
            effects.extend(session.on_remote_end(end, now));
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

pub(crate) fn lichess_view(lang: Language, status: &Account) -> LichessView {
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
        Account::Waiting { qr_text, address } => {
            view.qr = Qr::new(qr_text);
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
