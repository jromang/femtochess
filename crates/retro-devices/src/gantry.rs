//! The X/Y drive under Milton Bradley's Grand Master, Fidelity's Phantoms and
//! Excalibur's Mirage. Geometry, encoder phases and magnet alignment follow
//! MAME's devices/machine/gmboard.cpp at e26608f1 (BSD-3-Clause, hap).

use shakmaty::{Board, Piece, Square};

/// Travel limits include the two files for captured pieces on each side.
#[derive(Clone, Copy, Debug)]
pub enum Layout {
    GrandMaster,
    Phantom,
    Chesster,
    Mirage,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Drive {
    Off,
    Negative,
    Positive,
}

impl Drive {
    /// The motor driver brakes when both pins are high.
    pub fn from_pins(pins: u8) -> Self {
        match pins & 3 {
            1 => Self::Negative,
            2 => Self::Positive,
            _ => Self::Off,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Axis {
    pos: u16,
    limit: u16,
    origin: u16,
    pitch: u16,
    period: u64,
    drive: Drive,
    /// Time left to the next edge when the motor was switched off.
    remaining: u64,
    edge: Option<u64>,
    quad: u8,
    polarity: u8,
}

impl Axis {
    fn new(limit: u16, origin: u16, pitch: u16, square: u16, clock: u32) -> Self {
        // Full travel takes 200 ms per square. Keep fractional turns on a stop.
        let period = u64::from(clock).div_ceil(5 * u64::from(pitch));
        Self {
            pos: origin + square * pitch,
            limit,
            origin,
            pitch,
            period,
            drive: Drive::Off,
            remaining: period / 2,
            edge: None,
            quad: 0,
            polarity: 0,
        }
    }

    pub fn drive(&mut self, now: u64, drive: Drive) {
        if drive == self.drive {
            return;
        }
        if let Some(at) = self.edge.take() {
            self.remaining = at.saturating_sub(now);
        }
        if (self.drive == Drive::Negative) != (drive == Drive::Negative) {
            self.remaining = self.period - self.remaining;
        }
        self.drive = drive;
        if drive != Drive::Off {
            self.edge = Some(now + self.remaining);
        }
    }

    pub fn quad(&self) -> u8 {
        self.quad
    }

    /// At a mechanical stop the drive can stay powered but sends no more pulses.
    pub fn step(&mut self, now: u64) {
        while let Some(at) = self.edge.filter(|&at| at <= now) {
            self.remaining = self.period;
            match self.drive {
                Drive::Positive if self.pos < self.limit => self.pos += 1,
                Drive::Negative if self.pos > 0 => self.pos -= 1,
                _ => {
                    self.edge = None;
                    return;
                }
            }
            self.quad = [0, 1, 3, 2][usize::from(self.pos & 3)] ^ self.polarity;
            self.edge = Some(at + self.period);
        }
    }

    /// Quarter-square coordinates, with the first centre at 2.
    fn quarter(&self) -> u16 {
        (self.pos + self.pitch / 2 + self.pitch / 8).saturating_sub(self.origin) / (self.pitch / 4)
    }

    /// Correct accumulated drift on release without changing the encoder phase.
    fn align(&mut self) {
        let target =
            (self.origin + self.quarter() * (self.pitch / 4)).saturating_sub(self.pitch / 2);
        let step = self.pitch / 32;
        while self.pos.abs_diff(target) > 4 && self.pos > step && self.pos < self.limit - step {
            if self.pos < target {
                self.pos += step;
            } else {
                self.pos -= step;
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Point {
    x: u16,
    y: u16,
}

impl Point {
    fn square(self) -> Option<Square> {
        if self.x % 4 != 2 || self.y % 4 != 2 || !(8..40).contains(&self.x) || self.y >= 32 {
            return None;
        }
        Some(Square::new(u32::from(
            (7 - self.y / 4) * 8 + self.x / 4 - 2,
        )))
    }
}

#[derive(Clone, Debug)]
struct Parked {
    at: Point,
    piece: Piece,
}

#[derive(Clone, Debug)]
enum Magnet {
    Off,
    On(Option<Piece>),
}

/// The pressure switches operated by the player are separate from the pieces
/// seen by the moving pickup. A piece can be left between two squares.
#[derive(Clone, Debug)]
pub struct Gantry {
    pub x: Axis,
    pub y: Axis,
    board: Board,
    parked: Vec<Parked>,
    magnet: Magnet,
}

impl Gantry {
    pub fn new(layout: Layout, clock: u32) -> Self {
        let mirage = matches!(layout, Layout::Mirage);
        let pitch = if mirage { 176 } else { 64 };
        let y = match layout {
            Layout::Chesster => 70,
            Layout::Mirage => 160,
            _ => 75,
        };
        let mut x = Axis::new(
            if mirage { 2019 } else { 749 },
            if mirage { 20 } else { 10 },
            pitch,
            2,
            clock,
        );
        let mut y = Axis::new(if mirage { 1499 } else { 574 }, y, pitch, 7, clock);
        // The Phantom homes against the right stop. The last A edge must
        // leave its interrupt latch clear when the carriage reaches the stop.
        if matches!(layout, Layout::Phantom | Layout::Chesster) {
            for axis in [&mut x, &mut y] {
                axis.polarity = 3;
                axis.quad = axis.polarity;
            }
        }
        Self {
            x,
            y,
            board: Board::default(),
            parked: Vec::new(),
            magnet: Magnet::Off,
        }
    }

    pub fn board(&self) -> &Board {
        &self.board
    }

    pub fn place(&mut self, board: &Board) {
        self.board.clone_from(board);
    }

    pub fn next_edge(&self) -> Option<u64> {
        self.x.edge.into_iter().chain(self.y.edge).min()
    }

    pub fn settled(&self) -> bool {
        self.next_edge().is_none() && matches!(self.magnet, Magnet::Off)
    }

    fn point(&self) -> Point {
        Point {
            x: self.x.quarter().min(48),
            y: self.y.quarter().min(32),
        }
    }

    fn parked_at(&self, point: Point) -> Option<usize> {
        self.parked
            .iter()
            .position(|p| p.at.x.abs_diff(point.x) <= 1 && p.at.y.abs_diff(point.y) <= 1)
    }

    /// The Grand Master's sensor is a quarter square above the magnet.
    pub fn senses_piece(&self) -> bool {
        let mut at = self.point();
        at.y = at.y.saturating_sub(1);
        matches!(self.magnet, Magnet::On(Some(_)))
            || at
                .square()
                .is_some_and(|s| self.board.piece_at(s).is_some())
            || self.parked_at(at).is_some()
    }

    pub fn energise(&mut self, on: bool) {
        match (&self.magnet, on) {
            (Magnet::Off, true) => {
                let at = self.point();
                let piece = at
                    .square()
                    .and_then(|s| self.board.remove_piece_at(s))
                    .or_else(|| self.parked_at(at).map(|i| self.parked.swap_remove(i).piece));
                self.magnet = Magnet::On(piece);
            }
            (Magnet::On(piece), false) => {
                if let Some(piece) = *piece {
                    self.x.align();
                    self.y.align();
                    let at = self.point();
                    if let Some(square) = at.square() {
                        self.board.set_piece_at(square, piece);
                    } else {
                        self.parked.push(Parked { at, piece });
                    }
                }
                self.magnet = Magnet::Off;
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Drive, Gantry, Layout};
    use shakmaty::{Board, Color, Role, Square};

    #[test]
    fn a_reversal_retraces_the_partial_turn() {
        let mut g = Gantry::new(Layout::Phantom, 3200);
        g.x.drive(0, Drive::Positive);
        assert_eq!(g.next_edge(), Some(5));
        g.x.step(7);
        let phase = g.x.quad();
        g.x.drive(7, Drive::Negative);
        assert_eq!(g.next_edge(), Some(9));
        g.x.step(8);
        assert_eq!(g.x.quad(), phase);
        g.x.step(9);
        assert_ne!(g.x.quad(), phase);
        g.x.step(2000);
        assert!(g.settled());
    }

    #[test]
    fn the_pickup_carries_a_piece_through_the_gap_between_squares() {
        for layout in [
            Layout::GrandMaster,
            Layout::Phantom,
            Layout::Chesster,
            Layout::Mirage,
        ] {
            let mut g = Gantry::new(layout, 35_200);
            let mut board = Board::empty();
            let rook = Role::Rook.of(Color::White);
            board.set_piece_at(Square::A1, rook);
            g.place(&board);
            g.energise(true);
            assert_eq!(g.board(), &Board::empty());
            g.x.drive(0, Drive::Positive);
            for now in [3520, 7040] {
                g.x.step(now);
                g.x.drive(now, Drive::Off);
                assert!(!g.settled());
                g.energise(false);
                assert!(g.settled());
                if now == 3520 {
                    assert_eq!(g.board(), &Board::empty());
                    g.energise(true);
                    g.x.drive(now, Drive::Positive);
                }
            }
            assert_eq!(g.board().piece_at(Square::B1), Some(rook));
        }
    }
}
