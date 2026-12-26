//! What a board tells its application of the start before this one, when that one crashed.

/// The card's file of the crashes, the latest last: what a player sends with a report.
pub const CRASH_REPORT: &str = "logs/crash.txt";

/// The start before this one crashed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Recovery {
    pub cause: Cause,
    /// Whether [`CRASH_REPORT`] tells it.
    pub reported: bool,
    pub content: Content,
}

/// What stopped a start.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Cause {
    /// An error, in its programmer's words: technical, the same in every language.
    Error(String),
    /// Nothing answered any more: a watchdog restarted the board.
    Frozen,
    /// It left nothing.
    Unknown,
}

/// What a start does with the card's content.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Content {
    Read,
    /// Left out, the starts that read it having crashed: the application runs as without a card.
    LeftOut,
}
