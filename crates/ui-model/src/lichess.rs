//! What the player does with Lichess: the account, a game looked for, a challenge answered, the
//! game in progress. Its news and its views are in [`crate::online`].

use femtochess_core::preferences::{AI_LEVELS, ColorChoice, ONLINE_TIMES};
use femtochess_core::session::Session;
use femtochess_lichess::Ratings;
use femtochess_lichess::board::{AiChallenge, Challenge, ColorWish, Seek};
use femtochess_lichess::play::Followed;

use crate::command::{LichessCommand, OnlineCommand};
use crate::navigation::{Asked, Touch};
use crate::online::{LichessPage, challenge_clock, lichess_view};
use crate::{Account, Applied, Failure, OnlineRequest, Qr, Ui, View, text};

/// A game asked of Lichess that has not started.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Waiting {
    /// A seek is open: the player can cancel it.
    Seek,
    /// A challenge was sent or accepted: the game is about to start.
    Start,
}

/// The account, the games looked for and the one followed.
#[derive(Clone, Debug)]
pub(crate) struct Lichess {
    /// As [`Lichess::set_account`] left it.
    pub(crate) account: Account,
    /// The code that a phone scans to sign in, while that is waited for: made once, not at each
    /// view.
    code: Option<Qr>,
    /// The signed-in account's ratings, by pool.
    pub(crate) ratings: Ratings,
    pub(crate) waiting: Option<Waiting>,
    /// What is waited for: "15+10 · Casual".
    pub(crate) label: String,
    /// The last thing that went wrong.
    pub(crate) problem: Option<Failure>,
    /// The game followed.
    pub(crate) online: Option<Followed>,
    /// The AI game's clock, among the quick pairings' ones.
    pub(crate) ai_time: usize,
    /// Challenges sent to the account, oldest first.
    pub(crate) challenges: Vec<Challenge>,
    /// The game's connection dropped; reconnecting.
    pub(crate) connection_lost: bool,
}

impl Default for Lichess {
    fn default() -> Lichess {
        Lichess {
            account: Account::default(),
            code: None,
            ratings: Ratings::default(),
            waiting: None,
            label: String::new(),
            problem: None,
            online: None,
            ai_time: 2,
            challenges: Vec::new(),
            connection_lost: false,
        }
    }
}

impl Lichess {
    pub(crate) fn set_account(&mut self, account: Account) {
        self.code = match &account {
            Account::Waiting { qr_text, .. } => Qr::new(qr_text),
            _ => None,
        };
        self.account = account;
    }

    /// Waits for a game to start, described by `label`.
    fn wait(&mut self, waiting: Waiting, label: String) {
        self.waiting = Some(waiting);
        self.problem = None;
        self.label = label;
    }

    /// The end of what was waited for, when it was this.
    pub(crate) fn no_longer(&mut self, waiting: Waiting) {
        if self.waiting == Some(waiting) {
            self.waiting = None;
        }
    }
}

impl Ui {
    /// Opens Lichess: the lobby, or (signed out) a sign-in at once.
    pub(crate) fn open_lichess(&mut self, touch: &mut Touch<'_>) {
        self.lichess.problem = None;
        let online = &mut touch.applied.online;
        self.stack.lichess = Some(match self.lichess.account {
            Account::SignedIn { .. } => {
                online.push(OnlineRequest::Listen(true));
                LichessPage::Lobby
            }
            Account::SignedOut | Account::Failed(_) => {
                online.push(OnlineRequest::SignIn(self.language()));
                LichessPage::Account
            }
            Account::Checking | Account::Waiting { .. } => LichessPage::Account,
        });
    }

    pub(crate) fn lichess_command(&mut self, command: LichessCommand, touch: &mut Touch<'_>) {
        if self.sharing.visible()
            && matches!(
                command,
                LichessCommand::CloseLichess | LichessCommand::LichessAction
            )
        {
            self.share_touch(command == LichessCommand::LichessAction, touch);
            return;
        }
        let session = &*touch.session;
        let applied = &mut touch.applied;
        match command {
            LichessCommand::CloseLichess => match self.stack.lichess {
                Some(LichessPage::Ai) => self.stack.lichess = Some(LichessPage::Lobby),
                Some(LichessPage::Account | LichessPage::Lobby) => {
                    self.leave_lichess(session, applied);
                }
                None => {}
            },
            LichessCommand::LichessAction => match self.lichess.account {
                Account::SignedIn { .. } => applied.online.push(OnlineRequest::SignOut),
                Account::SignedOut | Account::Failed(_) => {
                    applied.online.push(OnlineRequest::SignIn(self.language()));
                }
                Account::Checking | Account::Waiting { .. } => {}
            },
            LichessCommand::Seek(i) => self.seek(i, session, applied),
            LichessCommand::CancelSeek => {
                if self.lichess.waiting == Some(Waiting::Seek) {
                    self.lichess.waiting = None;
                    applied.online.push(OnlineRequest::CancelSeek);
                }
            }
            LichessCommand::ToggleRated => {
                self.prefs.online_rated = !self.prefs.online_rated;
                applied.preferences_changed = true;
            }
            LichessCommand::AiLevel(level) => {
                if AI_LEVELS.contains(&level) {
                    self.prefs.ai_level = level;
                    applied.preferences_changed = true;
                }
            }
            LichessCommand::AiColor(color) => {
                self.prefs.color = color;
                applied.preferences_changed = true;
            }
            LichessCommand::NextAiTime => {
                self.lichess.ai_time = (self.lichess.ai_time + 1) % ONLINE_TIMES.len();
            }
            LichessCommand::StartAi => self.challenge_ai(session, applied),
            LichessCommand::AcceptChallenge => {
                if !self.lichess.challenges.is_empty() && self.online_in_progress(session).is_none()
                {
                    let challenge = self.lichess.challenges.remove(0);
                    let (name, clock) = (&challenge.challenger.name, challenge_clock(&challenge));
                    self.lichess
                        .wait(Waiting::Start, format!("{name} · {clock}"));
                    applied
                        .online
                        .push(OnlineRequest::AcceptChallenge(challenge.id));
                }
            }
            LichessCommand::DeclineChallenge => {
                if !self.lichess.challenges.is_empty() {
                    let challenge = self.lichess.challenges.remove(0);
                    applied
                        .online
                        .push(OnlineRequest::DeclineChallenge(challenge.id));
                }
            }
        }
    }

    /// Back from Lichess's screens: what they were waiting for is given up.
    fn leave_lichess(&mut self, session: &Session, applied: &mut Applied) {
        if self.lichess.waiting == Some(Waiting::Seek) {
            self.lichess.waiting = None;
            applied.online.push(OnlineRequest::CancelSeek);
        }
        if let Account::Waiting { .. } = self.lichess.account {
            applied.online.push(OnlineRequest::CancelSignIn);
        }
        if self.online_in_progress(session).is_none() {
            applied.online.push(OnlineRequest::Listen(false));
        }
        self.stack.lichess = None;
    }

    /// A quick pairing, by its number: a seek.
    fn seek(&mut self, i: usize, session: &Session, applied: &mut Applied) {
        let Some(&tc) = ONLINE_TIMES.get(i) else {
            return;
        };
        if !self.signed_in()
            || self.lichess.waiting.is_some()
            || self.online_in_progress(session).is_some()
        {
            return;
        }
        let rated = self.prefs.online_rated;
        applied.online.push(OnlineRequest::Seek(Seek {
            minutes: (tc.base.as_secs() / 60) as u32,
            increment: tc.increment.as_secs() as u32,
            rated,
        }));
        let label = text::online_caption(self.language(), rated, tc);
        self.lichess.wait(Waiting::Seek, label);
    }

    /// A game against Lichess's AI, as its screen sets it.
    fn challenge_ai(&mut self, session: &Session, applied: &mut Applied) {
        if !self.signed_in()
            || self.lichess.waiting == Some(Waiting::Start)
            || self.online_in_progress(session).is_some()
        {
            return;
        }
        let tc = self.ai_time();
        applied.online.push(OnlineRequest::ChallengeAi(AiChallenge {
            level: self.prefs.ai_level,
            minutes: (tc.base.as_secs() / 60) as u32,
            increment: tc.increment.as_secs() as u32,
            color: match self.prefs.color {
                ColorChoice::White => ColorWish::White,
                ColorChoice::Black => ColorWish::Black,
                ColorChoice::Random => ColorWish::Random,
            },
        }));
        let name = text::ai_name(self.language(), self.prefs.ai_level);
        self.lichess
            .wait(Waiting::Start, format!("{name} · {}", tc.label()));
        self.stack.lichess = Some(LichessPage::Lobby);
    }

    /// A command to the online game in progress; without one, there is none to give it to.
    pub(crate) fn online_command(&mut self, command: OnlineCommand, touch: &mut Touch<'_>) {
        let Some(game) = self.online_in_progress(touch.session) else {
            return;
        };
        let game = game.id.clone();
        let request = match command {
            OnlineCommand::OfferDraw => OnlineRequest::Draw { game, accept: true },
            OnlineCommand::Resign if touch.asked == Asked::Resign => OnlineRequest::Resign(game),
            OnlineCommand::Resign => {
                self.asked = Asked::Resign;
                return;
            }
            OnlineCommand::Abort => OnlineRequest::Abort(game),
            OnlineCommand::ClaimVictory => OnlineRequest::ClaimVictory(game),
        };
        touch.applied.online.push(request);
    }

    /// Lichess's screen on this page; over the lobby, what is waited for or a challenge.
    pub(crate) fn lichess_screen(&self, page: LichessPage) -> View {
        match page {
            LichessPage::Account => View::Lichess(lichess_view(
                self.language(),
                &self.lichess.account,
                self.lichess.code.as_ref(),
            )),
            LichessPage::Lobby if self.lichess.waiting.is_some() => {
                View::Seeking(self.seeking_view())
            }
            LichessPage::Lobby => match self.lichess.challenges.first() {
                Some(challenge) => View::Challenge(self.challenge_view(challenge)),
                None => View::Lobby(self.lobby_view()),
            },
            LichessPage::Ai => View::Ai(self.ai_view()),
        }
    }
}
