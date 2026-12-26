//! FemtoChess game logic, independent of any hardware: testable on the PC.
//!
//! - [`board`]: the chessboard's fields as chess squares, in either orientation.
//! - [`books`]: the engines' opening books on the card, as `books.ini` lists them.
//! - [`commands`]: settings chosen on the board, as in PicoChess.
//! - [`movedetect`]: what a snapshot of the pieces means for the game (move, takeback, error).
//! - [`game`]: the moves and positions of a game.
//! - [`clock`]: a chess clock driven by explicit timestamps.
//! - [`openings`]: opening names (ECO), found by position.
//! - [`pgn`]: games as PGN text.
//! - [`personal`]: the player's files, records in TOML with a version, read leniently.
//! - [`preferences`]: the player's choices, in `config/settings.toml`.
//! - [`estimate`]: the player's rating, by their games.
//! - [`exercise`]: moves to find on the board, whatever says which are right.
//! - [`puzzle`]: a puzzle solved on the board, and the player's progress.
//! - [`rating`]: a rating and its uncertainty (Glicko-2).
//! - [`session`]: a game against an engine on the physical board.
//! - [`reader`]: the thread that reads the chessboard through a [`femtochess_platform::BoardLink`],
//!   whichever board it is.
//! - [`record`]: games read back from PGN files, one at a time.
//! - [`repertoire`]: the player's openings, read from PGN files or a book, and what they know.
//! - [`debounce`]: when the reader reports a position (PicoChess's move debouncer).
//! - [`sentio`]: the game of a board that senses occupancy only, followed from its fields.
//! - [`zones`]: the time zones offered, and the local time from UTC by their POSIX rules.

pub mod board;
pub mod books;
pub mod clock;
pub mod commands;
pub mod debounce;
pub mod estimate;
pub mod exercise;
pub mod game;
pub mod interrupted;
pub mod movedetect;
pub mod openings;
pub mod personal;
pub mod pgn;
pub mod preferences;
pub mod puzzle;
pub mod rating;
pub mod reader;
pub mod record;
pub mod repertoire;
pub mod sentio;
pub mod session;
pub mod standing;
pub mod vintage;
pub mod zones;

pub use shakmaty;
