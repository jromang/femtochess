//! What the application and the electronic chessboard say to each other, whichever board it is and
//! whoever reads it (`femtochess_eboard_reader`).

use femtochess_eboard_proto::{Field, PieceCode};
use femtochess_platform::{BoardKind, LinkError};
use shakmaty::Move;

/// What the reader reports.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BoardEvent {
    /// The board said who it is (the e-board its trademark, a ChessLink its version); a board
    /// that does not say is named by its protocol as its first position comes. It may come
    /// again, changed (a Certabo calibrates first, and says so).
    Connected { trademark: String },
    /// Raw fields of an occupancy-only board, distinct from inferred pieces.
    Occupancy([bool; Field::COUNT]),
    /// A stable snapshot in physical sensor order.
    Pieces([PieceCode; Field::COUNT]),
    /// A chess computer's diagram, always a8 to h1 regardless of the player's side.
    LogicalPieces([PieceCode; Field::COUNT]),
    /// A chess computer ended the game after the preceding position.
    Draw,
    /// Something about the board worth the log: its battery, a calibration done, a probe's
    /// answer.
    Note(String),
    /// The link failed, and why. The reader opens it again, and the board's first snapshot then is
    /// a full one.
    Disconnected(Lost),
}

/// Why the link to the board is lost: the screens say it in the player's language, the log as
/// [`Lost`] displays it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Lost {
    /// The board was unplugged, or its link closed.
    Unplugged,
    /// No board answers yet, as any of these.
    Unanswered(Vec<BoardKind>),
    /// A board whose protocol FemtoChess does not speak yet.
    NotSupported(BoardKind),
    /// The device has no link to an e-board.
    NoLink,
    /// Another failure of the link, in the system's words.
    Failed(String),
}

impl std::fmt::Display for Lost {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Lost::Unplugged => write!(f, "board disconnected"),
            Lost::Unanswered(kinds) => {
                let names: Vec<String> = kinds.iter().map(ToString::to_string).collect();
                write!(f, "no answer as {} yet", names.join(" or "))
            }
            Lost::NotSupported(kind) => write!(f, "{kind}: not supported yet"),
            Lost::NoLink => write!(f, "no link to an e-board on this device"),
            Lost::Failed(why) => write!(f, "board link: {why}"),
        }
    }
}

impl From<LinkError> for Lost {
    fn from(e: LinkError) -> Lost {
        match e {
            LinkError::Disconnected => Lost::Unplugged,
            LinkError::Io(e) => Lost::Failed(e.to_string()),
        }
    }
}

/// What the application asks of the board.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BoardRequest {
    /// Light these fields, in the board's numbering (from, then to, for a move); none switches
    /// the lights off. Kept across the link's losses; a board without lights ignores it.
    Lights(Vec<Field>),
    /// Start tracking this diagram on an occupancy-only board.
    Follow(Box<shakmaty::Chess>),
    /// Play once, only if the board still shows this position.
    EngineMove {
        mv: Move,
        before: Box<[PieceCode; Field::COUNT]>,
        /// Start a standard game with Black facing the player on a chess computer.
        flip_opening: bool,
    },
}
