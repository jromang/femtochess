//! Whose request an engine works on: the session, the tutor and a browser's trial each number
//! their own.

use femtochess_engines::worker;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RequestId {
    /// The session's: a search of the opponent's, an analysis, a hint.
    Session(u64),
    /// A job of the tutor's.
    Tutor(u64),
    /// A browser's trial, by its number.
    Trial(u32),
}

pub(crate) type EngineWorker = worker::EngineWorker<RequestId>;
pub(crate) type Info = worker::Info<RequestId>;
pub(crate) type Policy = worker::Policy<RequestId>;
pub(crate) type Reply = worker::Reply<RequestId>;
