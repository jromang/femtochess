//! The tutor on the screens (#90): [`femtochess_tutor`] judges the moves; here, its levels, its
//! news of the game, its screen, and what it writes in the saved game.
//!
//! **Levels** ([`TutorLevel`]): off (by default, as PicoChess's); the mistakes, a `?` or `??`
//! stopping the game on the tutor's screen (Take back, Keep it) and said with the voice, a `?!`
//! only said and shown in the game's news; and, after each of the player's moves, the share of
//! players of their rating who play it, in the game's news. Every level but off writes its marks
//! (the six of PicoTutor, `!!`, `!` and `!?` only there) and comments in the saved game.

mod shown;

use std::time::Duration;

use femtochess_core::commands::Mode;
use femtochess_core::preferences::{ELO_MAX, ELO_MIN, Opponent, TutorLevel};
use femtochess_core::session::{NOTE_DURATION, Session};
use femtochess_platform::Part;
use femtochess_tutor::{Around, Lacks, Played};

pub use femtochess_tutor::{
    Have, Heard, Judge, JudgeWork, Lines, Mark, Missing, News, PlayersShare, Reason, Said,
    ShareFrom, ShareWork, Sources, Tutor, TutorWork, Verdict, judge, sources,
};
pub use shown::{TutorView, pawns, players_news, players_text};

use crate::{TreeFor, TreeRequest, Ui, text};

impl Ui {
    /// What the device has for the tutor, for the opponent `plays` in `mode`.
    pub(crate) fn tutor_for(&self, mode: Mode) -> Sources {
        let plays = self.plays();
        let have = Have {
            plays,
            maia: self.card.maia,
            gaia: self.card.available.contains(&Opponent::Strong),
            computer: self.prefs.computer.is_some() && self.missing(Part::Wifi).is_none(),
            together: self.capabilities.maia_and_gaia,
            watching: mode == Mode::Observe,
        };
        if plays == Opponent::Vintage
            && !femtochess_core::vintage::local_analysis_fits(
                &self.prefs.vintage,
                self.capabilities.engine_memory,
            )
        {
            return Sources {
                judge: if have.computer {
                    Judge::Computer
                } else {
                    Judge::Missing(Missing::Room)
                },
                share: ShareFrom::Tree,
            };
        }
        sources(have)
    }

    /// The engines the tutor uses in the session's game.
    pub fn tutor_sources(&self, session: &Session) -> Sources {
        self.tutor_for(session.mode())
    }

    /// The game, the player and the device, as the tutor needs them.
    fn around<'a>(&'a self, session: &'a Session) -> Around<'a> {
        Around {
            session,
            level: if session.two_players() {
                TutorLevel::Off
            } else {
                self.prefs.tutor
            },
            phone: self.phone_mode(),
            tree: self.card.tree.as_ref(),
            sources: self.tutor_sources(session),
            ratings: self.tutor_ratings(session),
        }
    }

    /// Whether the tutor works in the session's game.
    pub(crate) fn tutor_on(&self, session: &Session) -> bool {
        self.around(session).on()
    }

    /// The player's rating and the opponent's, for Maia's policy: the opponent's is Maia's level,
    /// a vintage program's catalogue rating, the top of Maia's range for Gaia, else the
    /// player's own.
    fn tutor_ratings(&self, session: &Session) -> (u32, u32) {
        let player = self.player_rating().elo;
        if session.mode() == Mode::Observe {
            return (player, player);
        }
        let opponent = match self.plays() {
            Opponent::HumanLike if self.card.maia => self.prefs.elo,
            Opponent::Strong => ELO_MAX,
            Opponent::Vintage => femtochess_core::vintage::PROGRAMS
                .iter()
                .find(|p| p.set == self.prefs.vintage)
                .and_then(|p| p.elo)
                .map_or(player, |elo| u32::from(elo).clamp(ELO_MIN, ELO_MAX)),
            Opponent::HumanLike => player,
        };
        (player, opponent)
    }

    /// The tutor follows the session's game: what it says of the moves played, in the game's
    /// news; and what it needs of the card's opening tree.
    pub(crate) fn tutor_follow(&mut self, session: &Session, now: Duration) -> Option<TreeRequest> {
        // Out of the screens' state while it reads it.
        let mut tutor = std::mem::take(&mut self.tutor);
        let followed = tutor.follow(&self.around(session));
        self.tutor = tutor;
        for played in &followed.played {
            let news = self.tutor_news(played);
            if !news.is_empty() {
                self.notice = Some((news, now + NOTE_DURATION));
            }
        }
        followed.to_read.map(|(ply, position)| TreeRequest {
            asked_for: TreeFor::Tutor { ply },
            position,
        })
    }

    /// The game's news of a move, on one line: a `?!` with its name; at the players' level, the
    /// share, after the `?!` alone. What the tutor lacks is said alone.
    fn tutor_news(&self, played: &Played) -> String {
        let lang = self.language();
        if let Some(lacks) = played.lacks {
            let why = match lacks {
                Lacks::Judge(why) => Some(why),
                Lacks::Maia => None,
            };
            return text::tutor_missing_notice(lang, why);
        }
        let share = played
            .share
            .as_ref()
            .filter(|_| self.prefs.tutor == TutorLevel::Players);
        let players = share.map(|share| players_news(lang, share));
        let dubious = Mark::Dubious.symbol();
        match (played.dubious, players) {
            (true, Some(players)) => format!("{dubious} · {players}"),
            (true, None) => format!("{dubious} {}", text::tutor_dubious(lang)),
            (false, players) => players.unwrap_or_default(),
        }
    }

    /// What the tutor's engines should work on now.
    pub fn tutor_work(&self, session: &Session) -> TutorWork {
        self.tutor.work(&self.around(session))
    }

    /// Whether the opponent's searches are to tell their lines to the tutor.
    pub fn tutor_hears_opponent(&self, session: &Session) -> bool {
        self.around(session).hears_opponent()
    }

    /// The verdict on the move at `ply`, once given.
    pub fn tutor_verdict(&self, ply: usize) -> Option<&Verdict> {
        self.tutor.verdict(ply)
    }

    /// The players' share of the move at `ply`, if known.
    pub fn tutor_share(&self, ply: usize) -> Option<&PlayersShare> {
        self.tutor.share(ply)
    }
}

#[cfg(test)]
mod tests;
