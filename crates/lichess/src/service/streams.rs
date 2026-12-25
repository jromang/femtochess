//! Lichess's streams, each on its own thread: the account's events, a seek, a game. A thread ends
//! when its stream is no longer wanted, at the next line or the end of the silence its stream
//! allows ([`board::IDLE`], [`board::SEEK_IDLE`]): a dead connection does not keep it.

use std::io;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::time::Duration;

use log::{debug, info, warn};
use serde::de::DeserializeOwned;

use super::{Event, Failure, Input, STEP};
use crate::board::{self, GameMessage, Seek};
use crate::client::{Client, Stream};
use crate::pace::{Backoff, Policy};
use crate::{Error, luck};

/// Asks a stream's thread to stop. Two are equal when they are the same thread's.
#[derive(Clone, Debug, Default)]
pub(super) struct Stop(Arc<AtomicBool>);

impl Stop {
    pub(super) fn raise(&self) {
        self.0.store(true, Ordering::Relaxed);
    }

    fn is_raised(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

impl PartialEq for Stop {
    fn eq(&self, other: &Stop) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

/// What a stream's thread holds.
pub(super) struct Link {
    pub client: Arc<Client>,
    pub stop: Stop,
    /// To the worker.
    pub inbox: Sender<Input>,
    /// To the screen.
    pub out: Sender<Event>,
}

/// A stream that held this long was a good one: its next failure is a first one. Longer than
/// the 7 s between two keep-alives.
const STEADY: Duration = Duration::from_secs(10);

/// Whether a game message says the game is over.
fn ends(message: &GameMessage) -> bool {
    match message {
        GameMessage::GameFull(full) => !full.state.ongoing(),
        GameMessage::GameState(state) => !state.ongoing(),
        GameMessage::OpponentGone { .. } | GameMessage::Other => false,
    }
}

impl Link {
    fn tell_worker(&self, input: Input) {
        if self.inbox.send(input).is_err() {
            debug!("Lichess: the worker is gone");
        }
    }

    fn tell_screen(&self, event: Event) {
        if self.out.send(event).is_err() {
            debug!("Lichess: the screen's side is gone");
        }
    }

    /// Waits, or less if the stream is no longer wanted; whether it still is.
    fn pause(&self, wait: Duration) -> bool {
        let clock = self.client.clock();
        let until = clock.now() + wait;
        while !self.stop.is_raised() {
            let left = until.saturating_sub(clock.now());
            if left.is_zero() {
                return true;
            }
            clock.sleep(left.min(STEP));
        }
        false
    }

    /// Hands over the messages of a stream until it ends or is no longer wanted: why it ended.
    /// A line that cannot be read is skipped.
    fn read<T: DeserializeOwned>(&self, stream: &mut Stream, mut each: impl FnMut(T)) -> Error {
        while !self.stop.is_raised() {
            match stream.next_line() {
                Ok(Some(line)) if line.is_empty() => {}
                Ok(Some(line)) => match serde_json::from_str(&line) {
                    Ok(message) => each(message),
                    Err(e) => warn!("Lichess: unreadable message: {e}"),
                },
                Ok(None) => break,
                Err(e) => return e.into(),
            }
        }
        io::Error::new(io::ErrorKind::UnexpectedEof, "the stream was closed").into()
    }

    /// Opens a stream and hands over its messages: why it ended.
    fn follow<T: DeserializeOwned>(
        &self,
        tries: &mut Backoff,
        open: impl FnOnce() -> Result<Stream, Error>,
        opened: impl FnOnce(),
        each: impl FnMut(T),
    ) -> Error {
        let mut stream = match open() {
            Ok(stream) => stream,
            Err(e) => return e,
        };
        opened();
        let since = self.client.clock().now();
        let end = self.read(&mut stream, each);
        if self.client.clock().now() >= since + STEADY {
            tries.reset();
        }
        end
    }
}

/// The account's events, for the worker: opened again while they are wanted.
pub(super) fn follow_events(link: &Link, token: &str) {
    let mut tries = Backoff::new(Policy::STREAM);
    while !link.stop.is_raised() {
        let end = link.follow(
            &mut tries,
            || board::stream_events(&link.client, token),
            || {},
            |event| link.tell_worker(Input::Event(Box::new(event))),
        );
        if link.stop.is_raised() {
            break;
        }
        if let Error::Unauthorized = end {
            link.tell_worker(Input::Unauthorized);
            break;
        }
        warn!("Lichess: event stream lost: {end}");
        let Some(wait) = tries.after(&end, luck()) else {
            link.tell_screen(Event::Problem(Failure::from(&end)));
            break;
        };
        if !link.pause(wait) {
            break;
        }
    }
    link.tell_worker(Input::EventsEnded(link.stop.clone()));
}

/// A seek, open until the board is paired (the server then closes it) or it is no longer wanted:
/// dropping its stream cancels it. Never opened again by itself: the player asks.
pub(super) fn hold_seek(link: &Link, token: &str, seek: Seek) {
    let ended = board::seek(&link.client, token, seek).and_then(|mut stream| {
        while !link.stop.is_raised() && stream.next_line()?.is_some() {}
        Ok(())
    });
    match ended {
        Ok(()) => {}
        Err(e) if link.stop.is_raised() => debug!("Lichess: cancelled seek: {e}"),
        Err(Error::Unauthorized) => link.tell_worker(Input::Unauthorized),
        Err(e) => {
            warn!("Lichess: seek ended: {e}");
            link.tell_screen(Event::Problem(Failure::from(&e)));
        }
    }
    link.tell_worker(Input::SeekEnded(link.stop.clone()));
}

/// A game's messages, for the screen. Its stream is opened again until the game is over: the
/// full game sent again resynchronises it.
pub(super) fn follow_game(link: &Link, token: &str, game: String) {
    let mut tries = Backoff::new(Policy::STREAM);
    let (mut over, mut lost) = (false, false);
    while !link.stop.is_raised() {
        let was_lost = std::mem::take(&mut lost);
        let mut reopened = false;
        let end = link.follow(
            &mut tries,
            || board::stream_game(&link.client, token, &game),
            || {
                reopened = true;
                if was_lost {
                    link.tell_screen(Event::Connection(true));
                }
            },
            |message| {
                over |= ends(&message);
                link.tell_screen(Event::Game {
                    id: game.clone(),
                    message,
                });
            },
        );
        if over || link.stop.is_raised() {
            break;
        }
        match end {
            Error::Unauthorized => {
                link.tell_worker(Input::Unauthorized);
                break;
            }
            Error::Refused { status: 404, .. } => {
                info!("Lichess: no game {game}");
                break;
            }
            _ => {}
        }
        warn!("Lichess: game stream lost: {end}");
        let Some(wait) = tries.after(&end, luck()) else {
            link.tell_screen(Event::Problem(Failure::from(&end)));
            break;
        };
        lost = true;
        if reopened || !was_lost {
            link.tell_screen(Event::Connection(false));
        }
        if !link.pause(wait) {
            break;
        }
    }
    link.tell_worker(Input::GameEnded(game));
}
