//! FemtoChess game logic, independent of any hardware: testable on the PC.
//!
//! - [`board`]: the chessboard's fields as chess squares, in either orientation.
//! - [`movedetect`]: what a snapshot of the pieces means for the game (move, takeback, error).
//! - [`game`]: the moves and positions of a game.
//! - [`clock`]: a chess clock driven by explicit timestamps.
//! - [`openings`]: opening names (ECO), found by position.
//! - [`pgn`]: games as PGN text.
//! - [`preferences`]: the player's choices, in `config/settings.toml`.
//! - [`session`]: a game against an engine on the physical board.
//! - [`reader`]: the thread that reads the chessboard through a [`femtochess_platform::BoardLink`].

pub mod board;
pub mod clock;
pub mod game;
pub mod movedetect;
pub mod openings;
pub mod pgn;
pub mod preferences;
pub mod reader;
pub mod session;

pub use shakmaty;
