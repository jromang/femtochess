//! What the board shows, read as moves, takebacks, results or a wrong board.

use std::time::Duration;

use femtochess_eboard_proto::{Field, PieceCode};
use shakmaty::{Board, Chess, Color, Move, Position};

use super::play::{Kind, Mismatch};
use super::{Announcement, Effect, Link, Note, Phase, Session, facing};
use crate::board::{self, Orientation};
use crate::commands::{self, BoardCommand};
use crate::game::GameEnd;
use crate::movedetect::{self, Correction, Detection};

impl Session {
    pub(super) fn fields_for(&self, facing: Orientation) -> Orientation {
        if self.logical_board {
            Orientation::WhiteBottom
        } else {
            facing
        }
    }

    /// Field numbering for lights and external board clients.
    pub fn field_orientation(&self) -> Orientation {
        self.fields_for(self.orientation)
    }

    /// The changes to make on the board, once it has been wrong long enough to say so.
    pub fn corrections(&self) -> Option<&[Correction]> {
        self.play
            .mismatch
            .as_ref()
            .filter(|m| m.shown)
            .map(|m| m.corrections.as_slice())
    }

    /// A new snapshot in physical sensor order.
    pub fn on_board(&mut self, codes: &[PieceCode; Field::COUNT], now: Duration) -> Vec<Effect> {
        self.logical_board = false;
        self.on_snapshot(codes, now)
    }

    /// A chess computer's position in fixed a8 to h1 order.
    pub fn on_logical_board(
        &mut self,
        codes: &[PieceCode; Field::COUNT],
        now: Duration,
    ) -> Vec<Effect> {
        self.logical_board = true;
        self.on_snapshot(codes, now)
    }

    pub(super) fn on_snapshot(
        &mut self,
        codes: &[PieceCode; Field::COUNT],
        now: Duration,
    ) -> Vec<Effect> {
        let effects = if self.link == Link::Lost {
            self.board_back(codes, now)
        } else {
            self.board_changed(codes, now)
        };
        self.flush(effects)
    }

    /// The link to the board was lost (the board unplugged, its cable or its radio gone). A
    /// local game's clock stops until the board is back; online, the server's clock runs, and
    /// it is only said. An engine that thinks finishes, and its move waits as usual. The board
    /// is back with its next snapshot.
    pub fn on_board_lost(&mut self, now: Duration) -> Vec<Effect> {
        if self.link == Link::Lost {
            return Vec::new();
        }
        self.link = Link::Lost;
        if !self.play.remote()
            && let Some(color) = self.play.clock.running()
        {
            self.play.paused = Some(color);
            self.play.clock.stop(now);
        }
        // The board is read anew when it is back; a stopped clock keeps its side in `paused`.
        self.play.mismatch = None;
        self.announce(Announcement::BoardLost);
        self.flush(Vec::new())
    }

    /// Whether the link to the board is lost.
    pub fn board_lost(&self) -> bool {
        self.link == Link::Lost
    }

    /// The paired keyboard, or the player's voice, supplies a complete position, including the
    /// engine's reply.
    /// Physical setup gestures and automatic takebacks are never inferred from typed moves.
    pub fn keyboard_position(&mut self, played: Option<Move>, now: Duration) -> Vec<Effect> {
        if self.remote()
            || self.browser_opponent()
            || self.suspended
            || self.pending.is_some()
            || self.replaying()
        {
            return Vec::new();
        }
        let board = match played {
            Some(m) => {
                let mut position = self.game().current().clone();
                if self.phase() != Phase::HumanToMove || !position.is_legal(m) {
                    return Vec::new();
                }
                position.play_unchecked(m);
                position.board().clone()
            }
            None => self.expected_board(),
        };
        if self.link == Link::Lost {
            self.link = Link::Live;
            if let Some(color) = self.play.paused.take() {
                self.play.clock.start(color, now);
            }
            self.announce(Announcement::BoardBack);
        }
        self.show(board.clone());
        let effects = self.on_actual(&board, now);
        self.flush(effects)
    }

    /// Takes `board` for what an e-board would show.
    pub(super) fn show(&mut self, board: Board) {
        self.codes = Some(board::codes_from_board(&board, self.field_orientation()));
        self.actual = Some(board);
        self.command = None;
    }

    /// The first snapshot since the link came back: the game goes on from what the board shows.
    /// The game's position: the clock starts again; a move made meanwhile: it is played; anything
    /// else: the corrections are shown at once, and the clock starts once the board is right.
    pub(super) fn board_back(
        &mut self,
        codes: &[PieceCode; Field::COUNT],
        now: Duration,
    ) -> Vec<Effect> {
        self.announce(Announcement::BoardBack);
        // The clock goes on for the reading (a move made meanwhile completes it), and stops
        // again at once if the board is wrong.
        if let Some(color) = self.play.paused.take() {
            self.play.clock.start(color, now);
        }
        self.link = Link::Back;
        let effects = self.board_changed(codes, now);
        self.link = Link::Live;
        if self.play.mismatch.is_some() {
            self.wrong_at_once(now);
        } else {
            self.set_note(Note::BoardBack, now);
        }
        effects
    }

    /// A wrong board shows its corrections at once, and the clock waits until it is right.
    pub(super) fn wrong_at_once(&mut self, now: Duration) {
        if let Some(m) = &mut self.play.mismatch {
            if !m.shown {
                m.shown = true;
                self.announce(Announcement::BoardWrong);
            }
            if !self.play.remote()
                && let Some(color) = self.play.clock.running()
            {
                self.play.paused = Some(color);
                self.play.clock.stop(now);
            }
        }
    }

    pub(super) fn board_changed(
        &mut self,
        codes: &[PieceCode; Field::COUNT],
        now: Duration,
    ) -> Vec<Effect> {
        // A board plugged in, or back: its first snapshot.
        let first = self.codes.is_none() || self.link == Link::Back;
        self.codes = Some(*codes);
        let seen = board::board_from_codes(codes, self.field_orientation());
        if self.suspended {
            self.actual = Some(seen);
            return Vec::new();
        }
        // A game a power cut interrupted: taken up if the board shows it, else the player chooses.
        if let Some(kept) = &self.pending {
            let shown = kept.shown_by(&seen);
            self.actual = Some(seen);
            if !shown {
                return Vec::new();
            }
            let Some(kept) = self.pending.take() else {
                return Vec::new();
            };
            let mut effects = self.take_up(kept, now);
            effects.extend(self.recheck(now));
            return effects;
        }
        let remote_game = self.play.online() || self.browser_opponent() && self.play.playing();
        // A setting asked on the board: passed on once, and the board is not a move meanwhile.
        // Not the switch-off or the restart a board shows when it is plugged in (PicoChess).
        let command = commands::recognize(&seen).filter(|c| {
            let at_plug_in = first && matches!(c, BoardCommand::PowerOff | BoardCommand::Restart);
            !remote_game && !at_plug_in
        });
        match command {
            Some(command) => {
                self.actual = Some(seen);
                if self.command == Some(command) {
                    return Vec::new();
                }
                self.command = Some(command);
                self.announce(Announcement::Command(command));
                return vec![Effect::Command(command)];
            }
            None => self.command = None,
        }
        // The two kings in the centre: the player declares the result of a game against the
        // engine.
        let playing = self.play.playing();
        if playing
            && !self.play.remote()
            && !self.replaying()
            && let Some(winner) = commands::declared_result(&seen)
        {
            self.actual = Some(seen);
            return self.declare(winner, now);
        }
        let start = if remote_game {
            None
        } else if self.logical_board {
            (seen == Board::new()).then_some(self.orientation)
        } else {
            board::start_orientation(codes)
        };
        // A game being replayed from the starting position: the pieces set up are its beginning
        // (from either side), not a new game; nor while its position is still to be set up.
        if self.replaying() && self.play.phase != Phase::Replayed {
            let from_start = self.play.game.positions()[0].board() == &Board::new();
            if let Some(orientation) = start
                && from_start
                && !(self.play.sync && self.play.game.ply_count() > 0)
            {
                self.orientation = orientation;
                self.play.human = facing(orientation);
            }
            let seen = board::board_from_codes(codes, self.field_orientation());
            self.actual = Some(seen.clone());
            return self.on_actual(&seen, now);
        }
        if let Some(orientation) = start {
            let fresh = self.play.phase != Phase::WaitingForStart
                && !matches!(self.play.phase, Phase::Over(_))
                && self.play.game.ply_count() == 0
                && self.play.game.positions()[0].board() == &Board::new()
                && orientation == self.orientation;
            if !fresh {
                self.orientation = orientation;
                self.actual = Some(Board::new());
                return self.start_from(Chess::default(), facing(orientation), now);
            }
        }
        self.actual = Some(seen.clone());
        self.on_actual(&seen, now)
    }

    /// The board does not show yet the position the game goes on from.
    pub fn to_set_up(&self) -> bool {
        self.play.sync
    }

    /// The pieces last seen. Only physical sensor fields turn with `orientation`.
    pub fn board_seen(&self, orientation: Orientation) -> Option<Board> {
        let fields = self.fields_for(orientation);
        self.codes
            .as_ref()
            .map(|codes| board::board_from_codes(codes, fields))
    }

    /// While the game is suspended: the board is read in the orientation closest to `expected`,
    /// `human`'s side facing them when it is a tie.
    pub fn turn_to(&mut self, expected: &Board, human: Color) {
        if self.suspended {
            self.orientation = self.closest_orientation(expected, human);
            self.actual = self.board_seen(self.orientation);
        }
    }

    /// The orientation in which the board seen is closest to `expected`; the human's side facing
    /// them when it is a tie, or nothing was seen.
    pub(super) fn closest_orientation(&self, expected: &Board, human: Color) -> Orientation {
        let facing = match human {
            Color::White => Orientation::WhiteBottom,
            Color::Black => Orientation::BlackBottom,
        };
        let turned = match facing {
            Orientation::WhiteBottom => Orientation::BlackBottom,
            Orientation::BlackBottom => Orientation::WhiteBottom,
        };
        let errors = |o| {
            self.board_seen(o).map_or(usize::MAX, |seen| {
                movedetect::corrections(expected, &seen).len()
            })
        };
        if errors(turned) < errors(facing) {
            turned
        } else {
            facing
        }
    }

    /// A chess computer ended its game. Only accept its result for the
    /// active local game, once the final position agrees with ours.
    pub fn on_board_draw(&mut self, now: Duration) -> Vec<Effect> {
        if !self.logical_board
            || self.play.remote()
            || self.replaying()
            || self.suspended
            || self.link == Link::Lost
            || self.pending.is_some()
            || self.play.game.ply_count() == 0
            || self.actual.as_ref() != Some(self.play.game.current().board())
            || !self.play.playing()
        {
            return Vec::new();
        }
        let effects = self.declare(None, now);
        self.flush(effects)
    }

    /// The player declared the result on the board: `Some(winner)`, or a draw.
    pub(super) fn declare(&mut self, winner: Option<Color>, now: Duration) -> Vec<Effect> {
        let end = match winner {
            Some(winner) => GameEnd::Resignation { loser: !winner },
            None => GameEnd::Draw,
        };
        self.play.mismatch = None;
        self.game_over(end, now)
    }

    /// Re-reads the last snapshot after the game changed without the board moving.
    pub(super) fn recheck(&mut self, now: Duration) -> Vec<Effect> {
        // The board shows a setting (an extra piece): it is not wrong, and is read again once the
        // piece is taken away. A lost board is read when it is back.
        if self.command.is_some() || self.link == Link::Lost {
            return Vec::new();
        }
        match self.actual.clone() {
            Some(actual) => self.on_actual(&actual, now),
            None => Vec::new(),
        }
    }

    pub(super) fn on_actual(&mut self, actual: &Board, now: Duration) -> Vec<Effect> {
        if self.play.phase == Phase::WaitingForStart {
            return Vec::new();
        }
        if self.play.sync {
            if self.book_replies().is_some()
                && matches!(self.phase(), Phase::EngineMoveToPlay(_))
                && actual == self.play.game.current().board()
            {
                self.play.sync = false;
                self.clear_mismatch(now);
                return Vec::new();
            }
            // In a replay, the position its next move is made from.
            let expected = if self.replaying() {
                self.play.game.current().board().clone()
            } else {
                self.expected_board()
            };
            if &expected == actual {
                self.play.sync = false;
                if self.play.kind == Kind::OffBoard {
                    self.play.kind = Kind::Local;
                }
                self.clear_mismatch(now);
                self.announce_replayed();
            } else if self.play.kind == Kind::OffBoard {
                return Vec::new();
            } else {
                self.track_mismatch(movedetect::corrections(&expected, actual), now);
                self.wrong_at_once(now);
                return Vec::new();
            }
        }
        match self.play.phase {
            Phase::WaitingForStart => Vec::new(),
            Phase::EngineMoveToPlay(m) => self.on_engine_move_board(m, actual, now),
            Phase::HumanToMove | Phase::EngineThinking => {
                match movedetect::detect(self.play.game.positions(), actual) {
                    Detection::Unchanged | Detection::InProgress => {
                        self.clear_mismatch(now);
                        Vec::new()
                    }
                    Detection::Move(m) if self.play.phase == Phase::HumanToMove => {
                        self.clear_mismatch(now);
                        self.note = None;
                        let played = self.describe(m, false);
                        self.announce(Announcement::Moved(played));
                        self.play.game.play(m);
                        let mut effects = if self.play.remote() {
                            vec![Effect::SendMove(m)]
                        } else {
                            Vec::new()
                        };
                        effects.extend(self.after_move(now));
                        effects
                    }
                    Detection::Takeback(_) if self.play.remote() || self.browser_opponent() => {
                        let fixes =
                            movedetect::corrections(self.play.game.current().board(), actual);
                        self.track_mismatch(fixes, now);
                        Vec::new()
                    }
                    Detection::Takeback(plies) => {
                        self.clear_mismatch(now);
                        self.take_back(plies, now)
                    }
                    Detection::Move(_) => {
                        let fixes =
                            movedetect::corrections(self.play.game.current().board(), actual);
                        self.track_mismatch(fixes, now);
                        Vec::new()
                    }
                    Detection::Mismatch(fixes) => {
                        self.track_mismatch(fixes, now);
                        Vec::new()
                    }
                }
            }
            Phase::Replayed => {
                match movedetect::detect(self.play.game.positions(), actual) {
                    Detection::Unchanged | Detection::InProgress => self.clear_mismatch(now),
                    Detection::Takeback(plies) => {
                        self.clear_mismatch(now);
                        return self.take_back(plies, now);
                    }
                    // The pieces are put away, or set up for a new game.
                    Detection::Move(_) | Detection::Mismatch(_) => {}
                }
                Vec::new()
            }
            Phase::Over(_) => match movedetect::detect(self.play.game.positions(), actual) {
                Detection::Takeback(plies) if !self.play.remote() && !self.browser_opponent() => {
                    self.take_back(plies, now)
                }
                _ => Vec::new(),
            },
        }
    }

    pub(super) fn on_engine_move_board(
        &mut self,
        m: Move,
        actual: &Board,
        now: Duration,
    ) -> Vec<Effect> {
        let target = self.expected_board();
        if &target == actual {
            self.clear_mismatch(now);
            self.note = None;
            let played = self.describe(m, true);
            self.announce(Announcement::Moved(played));
            let share = self.book_share();
            let book = std::mem::take(&mut self.play.book);
            self.play.game.play_reply(m, share);
            let effects = self.after_move(now);
            self.play.book = book;
            return effects;
        }
        match movedetect::detect(self.play.game.positions(), actual) {
            Detection::Unchanged | Detection::InProgress => {
                self.clear_mismatch(now);
                Vec::new()
            }
            Detection::Move(other)
                if self.settings.accept_other_engine_move
                    && !self.play.remote()
                    && !self.browser_opponent()
                    && !self.replaying() =>
            {
                self.clear_mismatch(now);
                self.play.book = super::book::BookTurn::None;
                let played = self.describe(other, true);
                self.announce(Announcement::Moved(played));
                self.play.game.play(other);
                self.set_note(Note::OtherMoveAccepted, now);
                self.after_move(now)
            }
            Detection::Takeback(plies) if !self.play.remote() && !self.browser_opponent() => {
                self.clear_mismatch(now);
                self.take_back(plies, now)
            }
            Detection::Takeback(_) | Detection::Move(_) | Detection::Mismatch(_) => {
                self.track_mismatch(movedetect::corrections(&target, actual), now);
                Vec::new()
            }
        }
    }

    pub(super) fn track_mismatch(&mut self, corrections: Vec<Correction>, now: Duration) {
        match &mut self.play.mismatch {
            Some(m) => m.corrections = corrections,
            None => {
                self.play.mismatch = Some(Mismatch {
                    since: now,
                    corrections,
                    shown: false,
                });
            }
        }
    }

    pub(super) fn clear_mismatch(&mut self, now: Duration) {
        if let Some(m) = self.play.mismatch.take()
            && m.shown
        {
            if let Some(color) = self.play.paused.take() {
                self.play.clock.start(color, now);
            }
            self.set_note(Note::BoardFixed, now);
            self.announce(Announcement::BoardFixed);
        }
    }
}
