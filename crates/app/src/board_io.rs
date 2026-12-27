//! The e-board, through its reader: what it reports given to the game, the lights and the engine's
//! moves asked of it.

use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Duration;

use femtochess_core::board::{Orientation, board_from_codes};
use femtochess_core::eboard::{BoardEvent, BoardRequest, Lost};
use femtochess_core::movedetect::Correction;
use femtochess_core::session::{Phase, Session};
use femtochess_core::shakmaty::uci::UciMove;
use femtochess_core::shakmaty::{Board, CastlingMode, Chess, Color, Move, Position, Square};
use femtochess_eboard_proto::{Field, PieceCode};
use femtochess_ui_model::{HostEvent, LinkStatus};
use log::{info, warn};

use crate::App;
use crate::journal::placement;

/// How long a browser's test of the lights lasts.
const TEST: Duration = Duration::from_secs(3);

#[derive(Clone, Copy)]
pub(crate) enum Reading {
    Physical,
    Logical,
}

#[derive(Clone, Copy)]
struct Snapshot {
    codes: [PieceCode; 64],
    reading: Reading,
}

/// The link to the e-board's reader, and what the board said last.
pub(crate) struct BoardIo {
    events: Receiver<BoardEvent>,
    /// None on a device without a link, or once the reader is gone.
    requests: Option<Sender<BoardRequest>>,
    /// What the screen says of the link.
    status: LinkStatus,
    /// The last pieces seen.
    pieces: Option<Snapshot>,
    /// The squares taken on a board that knows no more, partial diagrams before any game too.
    occupancy: Option<[bool; Field::COUNT]>,
    /// The fields whose lights were asked for last.
    lit: Vec<Field>,
    /// The engine's move already asked of a board that moves the pieces or shows it.
    asked: Option<AskedMove>,
    /// The board's first snapshot since it answered is to be logged.
    log_pieces: bool,
    /// The end of a browser's test of the lights, which comes even once it is gone.
    test_until: Duration,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct AskedMove {
    game: u64,
    ply: usize,
    m: Move,
}

impl BoardIo {
    /// The reader's two ends. Without `events`, there is no link to an e-board: the board is lost
    /// from the start, as one unplugged.
    pub(crate) fn new(
        events: Option<Receiver<BoardEvent>>,
        requests: Option<Sender<BoardRequest>>,
        status: LinkStatus,
    ) -> BoardIo {
        let linked = events.is_some();
        let events = events.unwrap_or_else(|| {
            let (lost, events) = mpsc::channel();
            if let Err(e) = lost.send(BoardEvent::Disconnected(Lost::NoLink)) {
                warn!("board: {e}");
            }
            events
        });
        BoardIo {
            events,
            requests: requests.filter(|_| linked),
            status,
            pieces: None,
            occupancy: None,
            lit: Vec::new(),
            asked: None,
            log_pieces: true,
            test_until: Duration::ZERO,
        }
    }

    pub(crate) fn status(&self) -> &LinkStatus {
        &self.status
    }

    pub(crate) fn pieces(&self) -> Option<&[PieceCode; 64]> {
        self.pieces.as_ref().map(|sample| &sample.codes)
    }

    pub(crate) fn reading(&self) -> Option<Reading> {
        self.pieces.map(|sample| sample.reading)
    }

    pub(crate) fn occupancy(&self) -> Option<&[bool; Field::COUNT]> {
        self.occupancy.as_ref()
    }

    /// The board's reader listens.
    pub(crate) fn listens(&self) -> bool {
        self.requests.is_some()
    }

    /// The board shows these pieces: whether they changed.
    fn shows(&mut self, codes: &[PieceCode; 64], reading: Reading) -> bool {
        if std::mem::take(&mut self.log_pieces) {
            info!("board: its pieces {}", placement(codes));
        }
        let changed = self.pieces() != Some(codes);
        self.pieces = Some(Snapshot {
            codes: *codes,
            reading,
        });
        changed
    }

    fn connected(&mut self, trademark: String) {
        self.pieces = None;
        info!("board: connected, {trademark:?}");
        self.log_pieces = true;
        self.status = LinkStatus::Connected(trademark);
    }

    /// The link is lost, on a device that has one (`linked`): else the screen says why itself.
    fn lost(&mut self, why: Lost, linked: bool) {
        self.pieces = None;
        self.occupancy = None;
        self.asked = None;
        info!("board lost: {why}");
        self.status = if linked {
            LinkStatus::Lost(why)
        } else {
            LinkStatus::Quiet
        };
    }

    /// Asks the board's reader something: whether it is there.
    pub(crate) fn ask(&mut self, request: BoardRequest) -> bool {
        let sent = self
            .requests
            .as_ref()
            .is_some_and(|requests| requests.send(request).is_ok());
        if !sent {
            self.requests = None;
        }
        sent
    }

    /// Lights the corners for a while.
    pub(crate) fn test_lights(&mut self, now: Duration) {
        self.test_until = now + TEST;
    }

    pub(crate) fn end_test(&mut self) {
        self.test_until = Duration::ZERO;
    }

    fn testing(&self, now: Duration) -> bool {
        self.test_until > now
    }

    /// Lights these fields, and no other, when others were lit.
    fn light(&mut self, fields: Vec<Field>) {
        if fields != self.lit && self.ask(BoardRequest::Lights(fields.clone())) {
            self.lit = fields;
        }
    }

    /// Asks the board for the engine's move, once: a hint, a correction or a phone's light is
    /// never a move. It waits until the board agrees with the position the move was chosen for.
    fn ask_move(&mut self, session: &Session) {
        if !self.listens() {
            return;
        }
        let Phase::EngineMoveToPlay(m) = session.phase() else {
            self.asked = None;
            return;
        };
        if session.board_lost() {
            self.asked = None;
            return;
        }
        let game = session.game();
        let this = AskedMove {
            game: session.game_id(),
            ply: game.ply_count(),
            m,
        };
        if self.asked == Some(this)
            || session.suspended()
            || session.actual_board() != Some(game.current().board())
        {
            return;
        }
        if let Some(before) = self.pieces().copied() {
            self.ask(BoardRequest::EngineMove {
                mv: m,
                before: Box::new(before),
                flip_opening: session.logical_board()
                    && session.facing() == Color::Black
                    && game.ply_count() == 0
                    && game.current() == &Chess::default(),
            });
            self.asked = Some(this);
        }
    }
}

impl App {
    /// Gives the game what the e-board reported since the last tick.
    pub(super) fn follow_board(&mut self) {
        while let Ok(event) = self.board.events.try_recv() {
            match event {
                BoardEvent::Occupancy(fields) => self.board.occupancy = Some(fields),
                BoardEvent::Pieces(codes) => self.follow_pieces(&codes, Reading::Physical),
                BoardEvent::LogicalPieces(codes) => {
                    self.follow_pieces(&codes, Reading::Logical);
                }
                BoardEvent::Connected { trademark } => {
                    self.board.connected(trademark);
                    self.tell(HostEvent::BoardLink(true));
                }
                BoardEvent::Draw => {
                    if self.without_board() {
                        continue;
                    }
                    info!("board: draw declared");
                    let effects = self.session.on_board_draw(self.now());
                    self.run(effects);
                }
                BoardEvent::Note(note) => info!("board: {note}"),
                BoardEvent::Disconnected(why) => {
                    self.board.lost(why, self.capabilities.eboard);
                    self.tell(HostEvent::BoardLink(false));
                    if self.without_board() {
                        continue;
                    }
                    let effects = self.session.on_board_lost(self.now());
                    self.run(effects);
                }
            }
        }
    }

    /// The pieces on the board, read as the session does with `read`.
    fn follow_pieces(&mut self, codes: &[PieceCode; 64], reading: Reading) {
        // A piece moved wakes the clock at rest.
        if self.board.shows(codes, reading) {
            self.tell(HostEvent::Activity);
        }
        if self.keyboard_active() {
            return;
        }
        // The pieces take the game up from the player's voice once they stand as it is.
        if self.ui.led_by_voice(&self.session) {
            let seen = self.seen(codes, reading);
            if &seen != self.session.game().current().board() {
                return;
            }
            self.tell(HostEvent::BoardAgrees);
        }
        if self.ui.phone_mode()
            && let Some(phone) = self.phone.as_mut()
        {
            phone.board.set_pieces(codes);
        }
        let now = self.now();
        let effects = match reading {
            Reading::Physical => self.session.on_board(codes, now),
            Reading::Logical => self.session.on_logical_board(codes, now),
        };
        self.tell(HostEvent::BoardRead);
        self.run(effects);
    }

    /// The pieces, as the game's sides face them.
    pub(crate) fn seen(&self, codes: &[PieceCode; 64], reading: Reading) -> Board {
        let orientation = match reading {
            Reading::Physical => self.session.orientation(),
            Reading::Logical => Orientation::WhiteBottom,
        };
        board_from_codes(codes, orientation)
    }

    /// The game goes on without the e-board: a browser's keyboard, or the player's voice, leads it.
    fn without_board(&self) -> bool {
        self.keyboard_active() || self.ui.led_by_voice(&self.session)
    }

    /// The fields the board's lights should show, in the board's numbering, as PicoChess lights
    /// them: what a phone app asks (the Pegasus emulation's lights); else the squares to correct
    /// on a board shown wrong; else the engine's move to play; else the hint; a puzzle's, or an
    /// opening's line's, while one is on the board. None otherwise.
    pub fn board_lights(&self) -> Vec<Field> {
        if self.without_board() {
            return Vec::new();
        }
        let squares: Vec<Square> = if let Some(phone) = self.ui.lit_by_phone() {
            phone.to_vec()
        } else if self.session.board_lost() {
            Vec::new()
        } else if self.board.testing(self.now())
            && !self.session.remote()
            && !self.ui.game_in_progress(&self.session)
        {
            vec![Square::A1, Square::A8, Square::H1, Square::H8]
        } else if let Some(squares) = self.ui.puzzle_lights().or_else(|| self.ui.opening_lights()) {
            squares
        } else if let Some(fixes) = self.session.corrections().filter(|f| !f.is_empty()) {
            fixes
                .iter()
                .map(|fix| match *fix {
                    Correction::Put { square, .. } | Correction::Clear { square } => square,
                })
                .collect()
        } else if let Phase::EngineMoveToPlay(m) = self.session.phase() {
            move_squares(m)
        } else if let Some(m) = self.ui.hint_move(&self.session) {
            move_squares(m)
        } else {
            Vec::new()
        };
        let orientation = self.session.field_orientation();
        squares.into_iter().map(|s| orientation.field(s)).collect()
    }

    /// The board's lights, and the engine's move on a board that is told of it.
    pub(super) fn light_board(&mut self) {
        if !self.board.listens() {
            return;
        }
        self.board.light(self.board_lights());
        if !self.without_board() {
            self.board.ask_move(&self.session);
        }
    }
}

/// A move's squares, from then to (the king's for castling, as UCI writes it).
fn move_squares(m: Move) -> Vec<Square> {
    match m.to_uci(CastlingMode::Standard) {
        UciMove::Normal { from, to, .. } => vec![from, to],
        _ => Vec::new(),
    }
}
