//! A broadcast is bound to the local player, account and game that the owner confirmed.
use super::{Dialog, Sharing};
use crate::{Applied, Language, OnlineRequest, Qr, Ui};
use femtochess_core::{
    commands::Mode,
    session::{Phase, Session},
    shakmaty::Move,
};
use femtochess_lichess::{
    broadcast::{Operation, Response, Round, Submission},
    share::RequestId,
};

#[derive(Clone, Debug)]
pub(super) struct Plan {
    identity: Identity,
    title: String,
    round: String,
    delay_seconds: u16,
}

impl Plan {
    pub(super) fn summary(&self, lang: Language) -> String {
        format!(
            "{} · {}\n{} → @{} · {} s\n{}",
            self.title,
            self.round,
            self.identity.player,
            self.identity.account,
            self.delay_seconds,
            lang.text("broadcast-warning")
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Identity {
    player: String,
    account: String,
    game: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Position {
    ply: usize,
    last: Option<Move>,
    finished: bool,
}

impl Position {
    fn of(session: &Session) -> Self {
        Self {
            ply: session.game().ply_count(),
            last: session.game().moves().last().copied(),
            finished: matches!(session.phase(), Phase::Over(_)),
        }
    }
}

#[derive(Clone, Debug, Default)]
pub(super) enum Stage {
    #[default]
    Off,
    Creating {
        id: RequestId,
        owner: Identity,
    },
    Ready {
        owner: Identity,
        round: Round,
        sent: Option<Position>,
    },
    Publishing {
        id: RequestId,
        owner: Identity,
        round: Round,
        position: Position,
    },
    Failed,
}

#[derive(Debug, PartialEq, Eq)]
pub enum BroadcastStatus {
    Available,
    Confirm,
    Starting,
    Live(String),
    Failed,
}

impl Sharing {
    pub(crate) fn stop_broadcast(&mut self) {
        self.live = Stage::Off;
        if matches!(
            self.dialog,
            Dialog::Broadcast(_) | Dialog::BroadcastLink { .. } | Dialog::Authorise
        ) {
            self.dialog = Dialog::Closed;
        }
    }

    fn send_live(
        &mut self,
        applied: &mut Applied,
        owner: &Identity,
        operation: Operation,
    ) -> RequestId {
        let id = self.next;
        self.next = RequestId(id.0.wrapping_add(1));
        applied.online.push(OnlineRequest::Broadcast(Submission {
            id,
            account: owner.account.clone(),
            operation,
        }));
        id
    }
}

impl Ui {
    pub(crate) fn authorise_broadcast(&mut self) {
        if self.share_identity().is_some() {
            self.sharing.dialog = Dialog::Authorise;
        }
    }

    pub(crate) fn show_broadcast(&mut self, session: &Session) {
        if let Some(BroadcastStatus::Live(address)) = self.broadcast_status(session) {
            self.sharing.dialog = Dialog::BroadcastLink {
                qr: Qr::new(&address),
                address,
            };
        }
    }

    pub(crate) fn expire_broadcast(&mut self, session: &Session) {
        let cancelled = match &self.sharing.live {
            Stage::Ready { owner, .. }
            | Stage::Publishing { owner, .. }
            | Stage::Creating { owner, .. } => !self.matches_broadcast(session, owner),
            Stage::Off | Stage::Failed => match &self.sharing.dialog {
                Dialog::Broadcast(plan) => {
                    !self.matches_broadcast(session, &plan.identity)
                        || session.game().ply_count() != 0
                }
                Dialog::Authorise => self.game_in_progress(session),
                _ => false,
            },
        };
        if cancelled {
            self.sharing.stop_broadcast();
        }
    }

    fn matches_broadcast(&self, session: &Session, owner: &Identity) -> bool {
        session.game_id() == owner.game
            && !session.browser_opponent()
            && !session.remote()
            && !session.replaying()
            && matches!(session.mode(), Mode::Normal | Mode::Brain)
            && !self.phone_mode()
            && !self.guest_plays(session)
            && self.puzzle().is_none()
            && self.opening_line().is_none()
            && self.share_identity() == Some((owner.player.as_str(), owner.account.as_str()))
    }

    pub fn broadcast_status(&self, session: &Session) -> Option<BroadcastStatus> {
        match &self.sharing.live {
            Stage::Ready { owner, round, .. } | Stage::Publishing { owner, round, .. } => self
                .matches_broadcast(session, owner)
                .then(|| BroadcastStatus::Live(round.url().into())),
            Stage::Creating { owner, .. } => self
                .matches_broadcast(session, owner)
                .then_some(BroadcastStatus::Starting),
            Stage::Failed => Some(BroadcastStatus::Failed),
            Stage::Off
                if matches!(
                    self.sharing.dialog,
                    Dialog::Broadcast(_) | Dialog::Authorise
                ) =>
            {
                Some(BroadcastStatus::Confirm)
            }
            Stage::Off
                if session.phase() == Phase::HumanToMove
                    && matches!(session.mode(), Mode::Normal | Mode::Brain)
                    && session.game().ply_count() == 0
                    && !session.suspended()
                    && !session.remote()
                    && !session.browser_opponent()
                    && !session.replaying()
                    && !session.watching()
                    && !self.guest_plays(session)
                    && !self.phone_mode()
                    && self.puzzle().is_none()
                    && self.opening_line().is_none()
                    && self.share_identity().is_some()
                    && !self.sharing.visible() =>
            {
                Some(BroadcastStatus::Available)
            }
            Stage::Off => None,
        }
    }

    pub(crate) fn offer_broadcast(
        &mut self,
        session: &Session,
        title: String,
        round: String,
        delay_seconds: u16,
    ) {
        if self.broadcast_status(session) != Some(BroadcastStatus::Available) {
            return;
        }
        let Some((player, account)) = self.share_identity() else {
            return;
        };
        let identity = Identity {
            player: player.into(),
            account: account.into(),
            game: session.game_id(),
        };
        self.sharing.dialog = Dialog::Broadcast(Plan {
            identity,
            title,
            round,
            delay_seconds,
        });
    }

    pub(super) fn start_broadcast(&mut self, plan: Plan, session: &Session, applied: &mut Applied) {
        if !self.matches_broadcast(session, &plan.identity)
            || self.broadcast_status(session) != Some(BroadcastStatus::Available)
        {
            return;
        }
        let owner = plan.identity;
        let operation = Operation::Create {
            tournament: plan.title,
            round: plan.round,
            delay_seconds: plan.delay_seconds,
        };
        let id = self.sharing.send_live(applied, &owner, operation);
        self.sharing.live = Stage::Creating { id, owner };
    }

    /// Keep a single update in flight. Any intervening moves join the next complete score.
    pub fn needs_broadcast(&self, session: &Session) -> bool {
        let Stage::Ready { owner, sent, .. } = &self.sharing.live else {
            return false;
        };
        (sent.is_some() || session.game().ply_count() > 0)
            && self.matches_broadcast(session, owner)
            && sent.as_ref() != Some(&Position::of(session))
    }

    pub(super) fn publish(&mut self, session: &Session, pgn: String, applied: &mut Applied) {
        if !self.needs_broadcast(session) {
            return;
        }
        let Stage::Ready { owner, round, .. } = std::mem::take(&mut self.sharing.live) else {
            return;
        };
        let id = self.sharing.send_live(
            applied,
            &owner,
            Operation::Publish {
                round: round.clone(),
                pgn,
            },
        );
        self.sharing.live = Stage::Publishing {
            id,
            owner,
            round,
            position: Position::of(session),
        };
    }

    pub(crate) fn broadcast_result(&mut self, session: &Session, response: Response) {
        let (owner, sent) = match &self.sharing.live {
            Stage::Creating { id, owner } if *id == response.id => (owner.clone(), None),
            Stage::Publishing {
                id,
                owner,
                position,
                ..
            } if *id == response.id => (owner.clone(), Some(position.clone())),
            _ => return,
        };
        if !self.matches_broadcast(session, &owner) {
            self.sharing.stop_broadcast();
            return;
        }
        self.sharing.live = match response.result {
            Ok(round) => {
                if sent.is_none() && !self.game_in_progress(session) {
                    let address = round.url().to_owned();
                    self.sharing.dialog = Dialog::BroadcastLink {
                        qr: Qr::new(&address),
                        address,
                    };
                }
                Stage::Ready { owner, round, sent }
            }
            Err(failure) => {
                self.sharing.dialog = Dialog::Failed(failure);
                Stage::Failed
            }
        };
    }
}
