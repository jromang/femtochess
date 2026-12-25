//! The actions of the game in progress (moves, draws, a resignation…) on their way to Lichess:
//! sent in their order, and again when the network, the server or a limit held them up.

use std::collections::VecDeque;
use std::time::Duration;

use log::{info, warn};

use crate::client::Client;
use crate::pace::{Backoff, Policy};
use crate::{Error, board, luck};

/// What the player does in a game.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Action {
    /// A move, in UCI.
    Play(String),
    Resign,
    Abort,
    /// Offer or accept a draw (`accept`), or decline the opponent's offer.
    Draw {
        accept: bool,
    },
    ClaimVictory,
}

/// An action, until Lichess has it.
#[derive(Debug)]
struct Pending {
    game: String,
    action: Action,
    tries: Backoff,
    /// When to try again; none for an action not tried yet.
    due: Option<Duration>,
    /// A try whose answer was lost may have reached Lichess.
    doubtful: bool,
}

impl Pending {
    fn send(&self, client: &Client, token: &str) -> Result<(), Error> {
        let game = &self.game;
        match &self.action {
            Action::Play(uci) => board::play(client, token, game, uci),
            Action::Resign => board::resign(client, token, game),
            Action::Abort => board::abort(client, token, game),
            Action::Draw { accept } => board::draw(client, token, game, *accept),
            Action::ClaimVictory => board::claim_victory(client, token, game),
        }
    }
}

/// How a try went. `after_failures`: an earlier try of the action had failed.
#[derive(Debug)]
pub(super) enum Sent {
    /// Lichess has the action.
    Through { after_failures: bool },
    /// It will be tried again; `first`: this was its first failure.
    Waits { first: bool },
    /// It is given up.
    Failed { error: Error, after_failures: bool },
}

#[derive(Debug, Default)]
pub(super) struct Outbox {
    pending: VecDeque<Pending>,
}

impl Outbox {
    pub(super) fn is_empty(&self) -> bool {
        self.pending.is_empty()
    }

    pub(super) fn clear(&mut self) {
        self.pending.clear();
    }

    /// Drops the actions of a game that is over.
    pub(super) fn forget(&mut self, game: &str) {
        self.pending.retain(|p| p.game != game);
    }

    pub(super) fn push(&mut self, game: String, action: Action) {
        self.pending.push_back(Pending {
            game,
            action,
            tries: Backoff::new(Policy::ACTION),
            due: None,
            doubtful: false,
        });
    }

    /// Tries the first action, if its time has come: the others wait for it, as a move must
    /// reach Lichess before what follows it.
    pub(super) fn send_first(&mut self, client: &Client, token: &str) -> Option<Sent> {
        let now = client.clock().now();
        let first = self.pending.front_mut()?;
        if first.due.is_some_and(|due| now < due) {
            return None;
        }
        let after_failures = first.due.is_some();
        let sent = match first.send(client, token) {
            Ok(()) => Sent::Through { after_failures },
            // The game's stream tells what Lichess made of it.
            Err(error @ Error::Refused { .. }) if first.doubtful => {
                info!("Lichess: {:?} had reached it: {error}", first.action);
                Sent::Through { after_failures }
            }
            Err(error) => match first.tries.after(&error, luck()) {
                Some(wait) => {
                    warn!(
                        "Lichess: {:?} not sent ({error}), again in {wait:?}",
                        first.action
                    );
                    first.doubtful |= !matches!(error, Error::Limited { .. });
                    first.due = Some(client.clock().now() + wait);
                    return Some(Sent::Waits {
                        first: !after_failures,
                    });
                }
                None => Sent::Failed {
                    error,
                    after_failures,
                },
            },
        };
        self.pending.pop_front();
        Some(sent)
    }
}
