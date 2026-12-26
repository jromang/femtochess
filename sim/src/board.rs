//! The e-board played on, real or emulated, and the thread that reads it.

use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};

use femtochess_eboard_proto::BoardEmulator;
use femtochess_eboard_reader::{BoardEvent, BoardRequest, read_reconnecting};
use femtochess_platform::{BoardLink, LinkError, SystemClock, ThreadClass, Threads as _};
use femtochess_ui::{EboardWindow, platform};
use femtochess_ui_model::LinkStatus;
use slint::ComponentHandle;

use crate::links::{EmulatedLink, PcBoard};
use crate::threads::StdThreads;
use crate::{Args, Error, diagnostics, eboard};

/// The size of the emulated board's picture, without a window manager to give it one.
const EBOARD_SIZE: (u32, u32) = (544, 652);

/// Where the pieces come from.
pub(crate) enum Board {
    Emulated,
    /// A board plugged into the PC, and the link opened to it.
    Real(PcBoard, Box<dyn BoardLink>),
}

impl Board {
    /// The command line's: a real board on its port, else the first one of its kind plugged in;
    /// the emulated one when it names none.
    pub(crate) fn asked(args: &Args) -> Result<Board, Error> {
        if !args.names_a_board() {
            return Ok(Board::Emulated);
        }
        let kind = args.board.map(Into::into);
        let board = match &args.port {
            Some(path) => PcBoard::at(path, kind),
            None => PcBoard::find(kind).ok_or(Error::NoBoard)?,
        };
        let board = match args.baud {
            Some(baud) => board.with_osa_baud(baud),
            None => board,
        };
        let link = board.open()?;
        Ok(Board::Real(board, link))
    }
}

/// The emulated board and its window.
pub(crate) struct Emulated {
    pub(crate) board: Arc<Mutex<BoardEmulator>>,
    pub(crate) window: EboardWindow,
}

/// What the application needs of the board on the desk.
pub(crate) struct Desk {
    pub(crate) events: Receiver<BoardEvent>,
    pub(crate) requests: Sender<BoardRequest>,
    /// What the screen says until the board answers.
    pub(crate) link_status: LinkStatus,
    pub(crate) emulated: Option<Emulated>,
}

impl Desk {
    /// Starts reading `board`. Unplugged, it is looked for again until it is back.
    pub(crate) fn set(board: Board, scripted: bool) -> Result<Desk, Error> {
        let (seen, events) = mpsc::channel();
        let (requests, asked) = mpsc::channel();
        let (link_status, emulated) = match board {
            Board::Real(board, link) => {
                eprintln!("board on {}: {}", board.path, board.how);
                let status = LinkStatus::WaitingOn(board.path.clone());
                read(link, move || board.open(), seen, asked)?;
                (status, None)
            }
            Board::Emulated => {
                diagnostics::event("virtual board");
                let board = Arc::new(Mutex::new(BoardEmulator::new()));
                let again = board.clone();
                read(
                    Box::new(EmulatedLink::new(board.clone())),
                    move || EmulatedLink::open(again.clone()),
                    seen,
                    asked,
                )?;
                let window = eboard::open(board.clone())?;
                if scripted {
                    platform::set_size(window.window(), EBOARD_SIZE.0, EBOARD_SIZE.1);
                }
                (LinkStatus::Quiet, Some(Emulated { board, window }))
            }
        };
        Ok(Desk {
            events,
            requests,
            link_status,
            emulated,
        })
    }
}

/// Starts the thread that reads a board, from `link`, then from what `reopen` finds.
fn read(
    link: Box<dyn BoardLink>,
    reopen: impl FnMut() -> Result<Box<dyn BoardLink>, LinkError> + Send + 'static,
    events: Sender<BoardEvent>,
    requests: Receiver<BoardRequest>,
) -> std::io::Result<()> {
    let clock = SystemClock::new();
    let run = move || read_reconnecting(&clock, link, reopen, &events, &requests);
    StdThreads
        .spawn(ThreadClass::EboardReader, Box::new(run))
        .map(drop)
}
