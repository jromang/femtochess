//! A game played on Lichess: its messages turned into the session's online moves, clocks and end.

use std::time::Duration;

use femtochess_core::clock::TimeControl;
use femtochess_core::game::GameEnd;
use femtochess_core::session::{Effect, Session};
use femtochess_core::shakmaty::fen::Fen;
use femtochess_core::shakmaty::uci::UciMove;
use femtochess_core::shakmaty::{CastlingMode, Chess, Color, Move};
use log::warn;

use crate::board::{GameFull, GameState, GameStatus, Player, Side};
use crate::service::Request;

/// Lichess's kinds of games, by their clock.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    UltraBullet,
    Bullet,
    Blitz,
    Rapid,
    Classical,
}

impl Kind {
    /// From the clock's estimated length: its base and 40 increments.
    pub fn of(tc: TimeControl) -> Kind {
        match tc.base.as_secs() + 40 * tc.increment.as_secs() {
            0..29 => Kind::UltraBullet,
            29..179 => Kind::Bullet,
            179..479 => Kind::Blitz,
            479..1499 => Kind::Rapid,
            _ => Kind::Classical,
        }
    }

    /// As Lichess writes it in a PGN's event: a tag, never translated.
    fn tag(self) -> &'static str {
        match self {
            Kind::UltraBullet => "ultrabullet",
            Kind::Bullet => "bullet",
            Kind::Blitz => "blitz",
            Kind::Rapid => "rapid",
            Kind::Classical => "classical",
        }
    }
}

/// The game followed on Lichess.
#[derive(Clone, Debug)]
pub struct Followed {
    pub id: String,
    pub human: Color,
    pub rated: bool,
    pub control: TimeControl,
    pub white: Player,
    pub black: Player,
    pub opponent_offers_draw: bool,
    pub opponent_gone: bool,
    /// When the win can be claimed (the opponent left).
    pub claim_at: Option<Duration>,
}

fn ms(millis: u64) -> Duration {
    Duration::from_millis(millis)
}

/// The position that a game's FEN describes, if it does.
fn start_of(fen: &str) -> Option<Chess> {
    let fen = fen.parse::<Fen>().ok()?;
    fen.into_position(CastlingMode::Standard).ok()
}

/// The game's moves, up to one that does not read: what follows it would be played elsewhere.
fn moves(state: &GameState) -> Vec<UciMove> {
    let read = |m: &str| {
        m.parse()
            .inspect_err(|e| warn!("Lichess: a move that does not read, {m:?}: {e}"))
            .ok()
    };
    state.moves().map_while(read).collect()
}

/// How Lichess says a game ended.
fn game_end(state: &GameState) -> Option<GameEnd> {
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

impl Followed {
    /// The game of `full`, for the account `user`: the session plays it from there.
    pub fn start(
        full: GameFull,
        user: &str,
        session: &mut Session,
        now: Duration,
    ) -> (Followed, Vec<Effect>) {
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
            fen => start_of(fen).unwrap_or_else(|| {
                warn!("Lichess: the game starts from {fen:?}, which is no position");
                Chess::default()
            }),
        };
        let control = full
            .clock
            .map_or(TimeControl::fischer(15, 10), |c| TimeControl {
                base: ms(c.initial),
                increment: ms(c.increment),
            });
        let mut game = Followed {
            id: full.id,
            human,
            rated: full.rated,
            control,
            white: full.white,
            black: full.black,
            opponent_offers_draw: false,
            opponent_gone: false,
            claim_at: None,
        };
        let mut effects = session.start_remote(start, &moves(&full.state), human, control, now);
        effects.extend(game.follow(&full.state, session, now));
        (game, effects)
    }

    /// The game's latest state, for the session.
    pub fn follow(
        &mut self,
        state: &GameState,
        session: &mut Session,
        now: Duration,
    ) -> Vec<Effect> {
        let mut effects = session.on_remote_moves(&moves(state), now);
        session.on_remote_clock(ms(state.wtime), ms(state.btime), now);
        self.opponent_offers_draw = match self.human {
            Color::White => state.bdraw,
            Color::Black => state.wdraw,
        };
        if let Some(end) = game_end(state) {
            effects.extend(session.on_remote_end(end, now));
        }
        effects
    }

    /// The opponent left, or came back: the win can be claimed in `claim` seconds.
    pub fn opponent_gone(&mut self, gone: bool, claim: Option<u32>, now: Duration) {
        self.opponent_gone = gone;
        self.claim_at = claim
            .filter(|_| gone)
            .map(|s| now + Duration::from_secs(u64::from(s)));
    }

    pub fn player(&self, color: Color) -> &Player {
        match color {
            Color::White => &self.white,
            Color::Black => &self.black,
        }
    }

    /// The player's move, for the server.
    pub fn play(&self, m: Move) -> Request {
        Request::Play {
            game: self.id.clone(),
            uci: UciMove::from_standard(m).to_string(),
        }
    }

    /// The kind of game in Lichess's own words, for a PGN's event: "Casual rapid game".
    pub fn event(&self) -> String {
        let rated = if self.rated { "Rated" } else { "Casual" };
        format!("{rated} {} game", Kind::of(self.control).tag())
    }

    /// The game's page.
    pub fn site(&self) -> String {
        format!("{}/{}", crate::HOST, self.id)
    }

    /// PGN's form of its clock: "600+5".
    pub fn time_control(&self) -> String {
        format!(
            "{}+{}",
            self.control.base.as_secs(),
            self.control.increment.as_secs()
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_the_ends() {
        let end = |status: &str, winner: &str| {
            let extra = if winner.is_empty() {
                String::new()
            } else {
                format!(r#","winner":"{winner}""#)
            };
            let state = format!(
                r#"{{"moves":"","wtime":590000,"btime":600000,"winc":5000,"binc":5000,"status":"{status}"{extra}}}"#
            );
            game_end(&serde_json::from_str(&state).expect("a state"))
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
}
