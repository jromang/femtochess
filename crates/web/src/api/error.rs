//! Why a request is refused.

use serde::Serialize;

/// Why a request is refused. The page has a message for each (`assets/errors.js`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, thiserror::Error)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum WebError {
    // ---- The connection ----
    #[error("the key is not one that the server gave")]
    AccessEnded,
    #[error("the PIN is wrong, used or too old")]
    WrongPin,
    /// The page is another version's, or it is not our page.
    #[error("the request is not one of the API's")]
    NotUnderstood,
    #[error("the application did not answer in time")]
    NoAnswer,

    // ---- What goes on with the board ----
    #[error("an online game is played")]
    OnlineGame,
    #[error("the broadcast name, round name or delay is invalid")]
    InvalidBroadcast,
    #[error("a phone app uses the board")]
    PhoneInUse,
    #[error("the device asks whether to go on with an interrupted game")]
    InterruptedGame,
    /// It has gone on, or was paused or resumed, since the page was drawn.
    #[error("the request is for the game as it was")]
    StaleGame,
    #[error("the game is paused")]
    GamePaused,
    #[error("a game is in progress")]
    GameInProgress,
    #[error("the game does not allow it now")]
    NotNow,
    #[error("the board is busy with something else")]
    BoardBusy,
    #[error("no electronic board is connected")]
    BoardDisconnected,
    #[error("the physical position does not match the game")]
    BoardMismatch,
    #[error("the move is not legal in this position")]
    IllegalMove,

    // ---- The device ----
    #[error("the device has no such part")]
    NotAvailable,
    #[error("the value is not one of those offered")]
    NotOffered,
    #[error("an engine, a voice or a book is missing")]
    MissingPart,
    #[error("there is no engine to analyse with")]
    NoEngine,
    #[error("the update has changed since the page was drawn")]
    StaleUpdate,

    // ---- Positions and trials ----
    #[error("the position is not legal")]
    InvalidPosition,
    #[error("the moves cannot be replayed")]
    InvalidMoves,
    #[error("a diagram mark is not a square or an arrow")]
    InvalidMark,
    #[error("the game is over in the position")]
    GameOver,
    #[error("the trial has ended, or another took its place")]
    StaleTrial,
    #[error("vintage search failed")]
    VintageFailure,

    // ---- Profiles ----
    #[error("the profiles have changed since the page was drawn")]
    StaleProfiles,
    #[error("the local player has changed")]
    StalePlayer,
    #[error("the player's name cannot be used")]
    InvalidPlayerName,
    #[error("the device cannot keep more local players")]
    TooManyPlayers,
    #[error("a temporary guest has no library")]
    TemporaryGuest,
    #[error("the profile's name cannot be used")]
    InvalidProfileName,
    #[error("another profile has this name")]
    NameTaken,
    #[error("there are as many profiles as the device keeps")]
    TooManyProfiles,

    // ---- The card ----
    #[error("there is no card")]
    NoCard,
    #[error("the card could not be read or written")]
    CardFailed,
    #[error("the transfer was interrupted")]
    TransferFailed,
    #[error("there is no such file")]
    FileNotFound,
    #[error("there is a file of this name")]
    FileExists,
    #[error("the file has changed since it was read")]
    FileChanged,
    #[error("the file is empty or too large")]
    FileTooLarge,
    #[error("the file's name cannot be used")]
    InvalidFileName,
    #[error("the file holds something else than whole games")]
    InvalidGames,
    #[error("the file is not a repertoire that can be used whole")]
    InvalidRepertoire,
    #[error("the settings or results cannot be read")]
    InvalidRecord,
    #[error("the bytes are not this ROM's")]
    InvalidRom,
    #[error("the archive address is not an HTTPS link")]
    InvalidRomLink,
    #[error("the archive could not be downloaded")]
    DownloadFailed,
}

/// The body of a refusal.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct ErrorBody {
    pub code: WebError,
}

impl WebError {
    /// The HTTP status. The page reads the code: this is for whoever looks at the exchange.
    pub(crate) fn status(self) -> &'static str {
        match self {
            WebError::AccessEnded | WebError::WrongPin => "403 Forbidden",
            WebError::NotUnderstood
            | WebError::InvalidPosition
            | WebError::InvalidBroadcast
            | WebError::InvalidMoves
            | WebError::InvalidMark
            | WebError::InvalidProfileName
            | WebError::InvalidPlayerName
            | WebError::InvalidFileName
            | WebError::InvalidGames
            | WebError::InvalidRepertoire
            | WebError::InvalidRecord
            | WebError::InvalidRomLink
            | WebError::InvalidRom => "400 Bad Request",
            WebError::FileNotFound => "404 Not Found",
            WebError::TransferFailed => "408 Request Timeout",
            WebError::FileTooLarge => "413 Content Too Large",
            WebError::CardFailed => "500 Internal Server Error",
            WebError::NoAnswer => "503 Service Unavailable",
            _ => "409 Conflict",
        }
    }
}

/// Of the card: a request's own bytes are read apart.
impl From<std::io::Error> for WebError {
    fn from(error: std::io::Error) -> WebError {
        log::warn!("web: the card: {error}");
        WebError::CardFailed
    }
}
