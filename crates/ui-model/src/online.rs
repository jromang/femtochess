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

use crate::{Applied, Choice, Language, Ui, text};

/// The Lichess screens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LichessScreen {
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
        self.online.as_ref().filter(|_| {
            session.remote() && !matches!(session.phase(), Phase::Over(_) | Phase::WaitingForStart)
        })
    }

    /// The followed game, while the session plays it (in progress or just over).
    pub(crate) fn online_game(&self, session: &Session) -> Option<&OnlineGame> {
        self.online.as_ref().filter(|_| session.remote())
    }

    /// The player's move, for the server (from [`Effect::SendMove`]).
    pub fn send_move(&self, m: Move) -> Option<Request> {
        self.online.as_ref().map(|game| Request::Play {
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
    pub fn on_lichess(&mut self, session: &mut Session, event: Event, now: Duration) -> Applied {
        let mut applied = Applied::default();
        match event {
            Event::Account(account) => {
                let signed_in = matches!(account, Account::SignedIn { .. });
                let was_signed_in = matches!(self.lichess, Account::SignedIn { .. });
                if signed_in
                    && !was_signed_in
                    && self.lichess_screen == Some(LichessScreen::Account)
                {
                    // Just signed in on that screen: on to the lobby.
                    self.lichess_screen = Some(LichessScreen::Lobby);
                    applied.online.push(Request::Listen(true));
                }
                if !signed_in {
                    if self.lichess_screen.is_some() {
                        self.lichess_screen = Some(LichessScreen::Account);
                    }
                    self.seeking = false;
                    self.starting = false;
                }
                self.lichess = account;
            }
            Event::Seeking(on) => self.seeking = on,
            Event::Connection(up) => self.connection_lost = !up,
            Event::Challenge(challenge) => {
                if !self.challenges.iter().any(|c| c.id == challenge.id) {
                    self.challenges.push(challenge);
                }
            }
            Event::ChallengeGone(id) => self.challenges.retain(|c| c.id != id),
            Event::Analysis { id, help } => self.on_lichess_help(session, id, help),
            // Maia's opponent rating may change with them.
            Event::Ratings(ratings) => {
                self.on_lichess_ratings(ratings);
                applied.preferences_changed = true;
            }
            Event::Problem(failure) => {
                self.problem = Some(failure);
                self.starting = false;
            }
            Event::Game { id, message } => match message {
                GameMessage::GameFull(full) => {
                    applied.effects = self.game_full(session, *full, now);
                }
                GameMessage::GameState(state)
                    if self.online.as_ref().is_some_and(|g| g.id == id) =>
                {
                    applied.effects = self.game_state(session, &state, now);
                }
                GameMessage::OpponentGone {
                    gone,
                    claim_win_in_seconds,
                } => {
                    if let Some(game) = self.online.as_mut().filter(|g| g.id == id) {
                        game.opponent_gone = gone;
                        game.claim_at = claim_win_in_seconds
                            .filter(|_| gone)
                            .map(|s| now + Duration::from_secs(u64::from(s)));
                    }
                }
                _ => {}
            },
            Event::GameClosed { .. } => {
                if self.lichess_screen.is_none() && !self.seeking {
                    applied.online.push(Request::Listen(false));
                }
            }
        }
        applied
    }

    fn game_full(&mut self, session: &mut Session, full: GameFull, now: Duration) -> Vec<Effect> {
        let lang = self.language();
        // Sent again after a reconnection: the same game goes on.
        if session.remote() && self.online.as_ref().is_some_and(|g| g.id == full.id) {
            self.connection_lost = false;
            return self.game_state(session, &full.state, now);
        }
        let user = match &self.lichess {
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
        self.online = Some(OnlineGame {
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
        self.connection_lost = false;
        self.lichess_screen = None;
        self.draft = None;
        self.setup = None;
        self.games = None;
        self.room = None;
        self.study = None;
        self.seeking = false;
        self.starting = false;
        self.problem = None;
        self.confirm_resign = false;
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
        let Some(game) = self.online.as_mut() else {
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
        matches!(self.lichess, Account::SignedIn { .. })
    }

    pub(crate) fn lobby_view(&self) -> LobbyView {
        let lang = self.language();
        let user = match &self.lichess {
            Account::SignedIn { user } => user.clone(),
            _ => String::new(),
        };
        let (note, problem) = match &self.problem {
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
        SeekingView {
            title: text::LICHESS.to_string(),
            headline: if self.starting {
                text::starting(lang)
            } else {
                text::looking(lang)
            },
            detail: self.seek_label.clone(),
            cancel: (!self.starting).then(|| text::cancel(lang)),
        }
    }

    pub(crate) fn challenge_view(&self) -> ChallengeView {
        let lang = self.language();
        let challenge = &self.challenges[0];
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
        ONLINE_TIMES[self.ai_time % ONLINE_TIMES.len()]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Command, View, view};
    use femtochess_core::board::Orientation;
    use femtochess_core::board::codes_from_board;
    use femtochess_core::preferences::{Opponent, Preferences};
    use femtochess_core::session::Settings;
    use femtochess_core::shakmaty::{Board, Square};
    use femtochess_lichess::board::{AiChallenge, Seek};

    const EN: Language = Language::En;

    const FULL: &str = r#"{"type":"gameFull","id":"g1","rated":false,"speed":"rapid","white":{"aiLevel":2},"black":{"id":"jromang","name":"jromang","rating":1700},"initialFen":"startpos","clock":{"initial":600000,"increment":5000},"state":{"type":"gameState","moves":"","wtime":600000,"btime":600000,"winc":5000,"binc":5000,"status":"started"}}"#;

    fn state(moves: &str, status: &str, extra: &str) -> GameMessage {
        serde_json::from_str(&format!(
            r#"{{"type":"gameState","moves":"{moves}","wtime":590000,"btime":600000,"winc":5000,"binc":5000,"status":"{status}"{extra}}}"#
        ))
        .expect("gameState")
    }

    fn game(message: GameMessage) -> Event {
        Event::Game {
            id: "g1".into(),
            message,
        }
    }

    #[test]
    fn maps_the_ends() {
        let end = |status: &str, winner: &str| {
            let extra = if winner.is_empty() {
                String::new()
            } else {
                format!(r#","winner":"{winner}""#)
            };
            let GameMessage::GameState(s) = state("", status, &extra) else {
                panic!()
            };
            game_end(&s)
        };
        assert_eq!(end("started", ""), None);
        assert_eq!(
            end("mate", "white"),
            Some(GameEnd::Checkmate {
                winner: Color::White
            })
        );
        assert_eq!(
            end("resign", "white"),
            Some(GameEnd::Resignation {
                loser: Color::Black
            })
        );
        assert_eq!(
            end("outoftime", "black"),
            Some(GameEnd::Timeout {
                loser: Color::White
            })
        );
        assert_eq!(end("outoftime", ""), Some(GameEnd::Draw));
        assert_eq!(end("draw", ""), Some(GameEnd::Draw));
        assert_eq!(end("aborted", ""), Some(GameEnd::Aborted));
        assert_eq!(
            end("timeout", "black"),
            Some(GameEnd::Abandoned {
                loser: Color::White
            })
        );
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "one scenario, told from start to end"
    )]
    fn plays_the_lichess_ai_from_the_lobby() {
        let mut s = Session::new(Settings::default());
        let mut ui = Ui::new(Preferences::default(), vec![Opponent::HumanLike], 1);
        let t = Duration::from_millis;
        s.on_board(
            &codes_from_board(&Board::new(), Orientation::WhiteBottom),
            t(0),
        );
        ui.on_lichess(
            &mut s,
            Event::Account(Account::SignedIn {
                user: "jromang".into(),
            }),
            t(0),
        );

        // The lobby opens the event stream; casual by default.
        let applied = ui.apply(&mut s, Command::OpenLichess, t(10));
        assert_eq!(applied.online, [Request::Listen(true)]);
        let View::Lobby(lobby) = view(&s, &ui, "Maia", t(10)) else {
            panic!("lobby")
        };
        assert_eq!(lobby.user, "jromang");
        assert_eq!(lobby.times.len(), 5);
        assert_eq!(lobby.times[2].label, "15+10");
        assert!(lobby.modes[0].selected, "casual");

        // A seek, cancelled.
        let applied = ui.apply(&mut s, Command::Seek(1), t(20));
        assert_eq!(
            applied.online,
            [Request::Seek(Seek {
                minutes: 10,
                increment: 5,
                rated: false
            })]
        );
        assert!(matches!(view(&s, &ui, "Maia", t(20)), View::Seeking(_)));
        assert_eq!(
            ui.apply(&mut s, Command::CancelSeek, t(30)).online,
            [Request::CancelSeek]
        );

        // The AI, level 2, as Black.
        ui.apply(&mut s, Command::OpenAi, t(40));
        assert!(matches!(view(&s, &ui, "Maia", t(40)), View::Ai(_)));
        assert!(
            ui.apply(&mut s, Command::AiLevel(2), t(41))
                .preferences_changed
        );
        ui.apply(&mut s, Command::AiColor(ColorChoice::Black), t(42));
        let applied = ui.apply(&mut s, Command::StartAi, t(43));
        assert_eq!(
            applied.online,
            [Request::ChallengeAi(AiChallenge {
                level: 2,
                minutes: 15,
                increment: 10,
                color: ColorWish::Black
            })]
        );
        let View::Seeking(seeking) = view(&s, &ui, "Maia", t(43)) else {
            panic!("seeking")
        };
        assert_eq!(seeking.cancel, None);

        // The game starts: White (the AI) to move, no engine of ours.
        let full: GameMessage = serde_json::from_str(FULL).expect("gameFull");
        let applied = ui.on_lichess(&mut s, game(full), t(100));
        assert!(
            applied
                .effects
                .iter()
                .all(|e| !matches!(e, Effect::Search { .. }))
        );
        assert_eq!((s.remote(), s.human()), (true, Color::Black));
        let View::Game(g) = view(&s, &ui, "Maia", t(100)) else {
            panic!("game")
        };
        assert_eq!(g.opponent.name, text::ai_short(EN, 2));
        assert_eq!(g.you.detail, "1700");
        let commands: Vec<Command> = g.actions.iter().map(|a| a.command).collect();
        assert_eq!(
            commands,
            [Command::OfferDraw, Command::Resign, Command::Abort]
        );

        // The AI's move, played on the board; ours goes to the server.
        ui.on_lichess(&mut s, game(state("e2e4", "started", "")), t(200));
        let View::EngineMove(e) = view(&s, &ui, "Maia", t(200)) else {
            panic!("the opponent's move")
        };
        assert_eq!(e.undo, None, "no takeback online");
        let mut board = Board::new();
        for (from, to) in [(Square::E2, Square::E4), (Square::C7, Square::C5)] {
            let piece = board.remove_piece_at(from).expect("pawn");
            board.set_piece_at(to, piece);
            let effects = s.on_board(&codes_from_board(&board, Orientation::WhiteBottom), t(300));
            if let Some(Effect::SendMove(m)) =
                effects.iter().find(|e| matches!(e, Effect::SendMove(_)))
            {
                assert_eq!(
                    ui.send_move(*m),
                    Some(Request::Play {
                        game: "g1".into(),
                        uci: "c7c5".into()
                    })
                );
            }
        }
        assert_eq!(s.game().ply_count(), 2);

        // The opponent offers a draw; resigning takes two taps.
        ui.on_lichess(
            &mut s,
            game(state("e2e4 c7c5", "started", r#","wdraw":true"#)),
            t(400),
        );
        let View::Game(g) = view(&s, &ui, "Maia", t(400)) else {
            panic!("game")
        };
        assert_eq!(g.actions[0].label, text::accept_draw(EN));
        assert_eq!(g.actions.len(), 2, "no abort after both sides moved");
        assert!(ui.apply(&mut s, Command::Resign, t(500)).online.is_empty());
        assert_eq!(
            ui.apply(&mut s, Command::Resign, t(600)).online,
            [Request::Resign("g1".into())]
        );

        // The server ends it; the PGN tags name the players.
        let applied = ui.on_lichess(
            &mut s,
            game(state("e2e4 c7c5", "resign", r#","winner":"white""#)),
            t(700),
        );
        assert!(applied
            .effects
            .iter()
            .any(|e| matches!(e, Effect::GameFinished(f) if f.end == Some(GameEnd::Resignation { loser: Color::Black }))));
        let tags = ui.online_tags(&s).expect("tags");
        assert_eq!(
            (tags.white, tags.black.as_str(), tags.site.as_str()),
            (text::ai_name(EN, 2), "jromang", "https://lichess.org/g1")
        );
        assert_eq!(tags.event, "Casual rapid game");
        let View::Game(g) = view(&s, &ui, "Maia", t(700)) else {
            panic!("game")
        };
        assert!(g.game_over);
        let commands: Vec<Command> = g.actions.iter().map(|a| a.command).collect();
        assert_eq!(
            commands,
            [Command::Home, Command::OpenLichess, Command::OpenNewGame]
        );
    }

    const CHALLENGE: &str = r#"{"id":"c1","challenger":{"id":"friend","name":"Friend","rating":1600},"destUser":{"id":"jromang","name":"jromang"},"variant":{"key":"standard"},"rated":false,"speed":"rapid","timeControl":{"type":"clock","limit":600,"increment":5},"color":"white"}"#;

    fn signed_in_lobby() -> (Session, Ui) {
        let mut s = Session::new(Settings::default());
        let mut ui = Ui::new(Preferences::default(), vec![Opponent::HumanLike], 1);
        s.on_board(
            &codes_from_board(&Board::new(), Orientation::WhiteBottom),
            Duration::ZERO,
        );
        ui.on_lichess(
            &mut s,
            Event::Account(Account::SignedIn {
                user: "jromang".into(),
            }),
            Duration::ZERO,
        );
        ui.apply(&mut s, Command::OpenLichess, Duration::ZERO);
        (s, ui)
    }

    #[test]
    fn answers_a_friends_challenge() {
        let (mut s, mut ui) = signed_in_lobby();
        let t = Duration::from_millis;
        let challenge: Challenge = serde_json::from_str(CHALLENGE).expect("challenge");
        ui.on_lichess(&mut s, Event::Challenge(challenge.clone()), t(10));
        let View::Challenge(c) = view(&s, &ui, "Maia", t(10)) else {
            panic!("challenge")
        };
        assert_eq!(
            (
                c.name.as_str(),
                c.rating.as_str(),
                c.detail.as_str(),
                c.color.as_str()
            ),
            (
                "Friend",
                "1600",
                text::online_caption(EN, false, TimeControl::fischer(10, 5)).as_str(),
                text::you_play_black(EN).as_str()
            )
        );
        // Declined: back to the lobby.
        assert_eq!(
            ui.apply(&mut s, Command::DeclineChallenge, t(20)).online,
            [Request::DeclineChallenge("c1".into())]
        );
        assert!(matches!(view(&s, &ui, "Maia", t(20)), View::Lobby(_)));
        // Another one, accepted: the game is awaited.
        ui.on_lichess(&mut s, Event::Challenge(challenge), t(30));
        assert_eq!(
            ui.apply(&mut s, Command::AcceptChallenge, t(40)).online,
            [Request::AcceptChallenge("c1".into())]
        );
        let View::Seeking(w) = view(&s, &ui, "Maia", t(40)) else {
            panic!("waiting")
        };
        assert_eq!(w.detail, "Friend · 10+5");
        // A cancelled challenge disappears.
        ui.on_lichess(&mut s, Event::ChallengeGone("c1".into()), t(50));
        assert!(ui.challenges.is_empty());
    }

    #[test]
    fn survives_the_network_and_claims_a_win() {
        let (mut s, mut ui) = signed_in_lobby();
        let t = Duration::from_millis;
        let full: GameMessage = serde_json::from_str(FULL).expect("gameFull");
        ui.on_lichess(&mut s, game(full.clone()), t(0));
        ui.on_lichess(&mut s, game(state("e2e4", "started", "")), t(100));
        let mut board = Board::new();
        let pawn = board.remove_piece_at(Square::E2).expect("pawn");
        board.set_piece_at(Square::E4, pawn);
        s.on_board(&codes_from_board(&board, Orientation::WhiteBottom), t(200));
        assert_eq!(s.game().ply_count(), 1);

        // The connection drops and comes back: the full game sent again changes nothing.
        ui.on_lichess(&mut s, Event::Connection(false), t(300));
        let View::Game(g) = view(&s, &ui, "Maia", t(300)) else {
            panic!("game")
        };
        assert_eq!(g.detail, text::reconnecting(EN));
        let GameMessage::GameFull(mut again) = full else {
            panic!()
        };
        again.state.moves = "e2e4".into();
        let applied = ui.on_lichess(&mut s, game(GameMessage::GameFull(again)), t(400));
        assert!(
            applied
                .effects
                .iter()
                .all(|e| !matches!(e, Effect::GameFinished(_)))
        );
        assert_eq!(s.game().ply_count(), 1, "the same game goes on");
        assert!(!ui.connection_lost);

        // The opponent leaves; the win can be claimed after the delay.
        let gone = GameMessage::OpponentGone {
            gone: true,
            claim_win_in_seconds: Some(30),
        };
        ui.on_lichess(&mut s, game(gone), t(1000));
        let View::Game(g) = view(&s, &ui, "Maia", t(2000)) else {
            panic!("game")
        };
        assert!(g.actions.iter().all(|a| a.command != Command::ClaimVictory));
        let View::Game(g) = view(&s, &ui, "Maia", t(31_000)) else {
            panic!("game")
        };
        assert_eq!(g.actions[0].command, Command::ClaimVictory);
        assert_eq!(
            ui.apply(&mut s, Command::ClaimVictory, t(31_000)).online,
            [Request::ClaimVictory("g1".into())]
        );
    }
}
