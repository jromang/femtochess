//! Hegener + Glaser's modular sensor board, as Sandro Ronco's `mame-chessengine` interfaces play
//! the machines on it (BSD-3-Clause): a move is made by lifting and putting pieces on the
//! board's sensors; the machine shows its own move, on the board's LEDs or its display, until
//! it is made on the board. The 6502 and 68000 Mephistos share it.

use shakmaty::{CastlingSide, Chess, Move, Position, Role, Square};

use crate::follow::{Halt, Shown};
use crate::mephisto::Key;

/// How long a hand stays on a square, a finger on a key (seconds of the machine's time).
pub(crate) const HAND: f64 = 0.6;
pub(crate) const FINGER: f64 = 1.0;
/// How often the machine is looked at while it thinks.
pub(crate) const LOOK: f64 = 0.25;
/// A move shown for this many looks is the machine's.
const STEADY: u32 = 3;

/// What a machine on the sensor board offers its player.
pub(crate) trait SensorBoard {
    fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt>;
    fn seconds(&self) -> f64;
    fn press(&mut self, key: Key, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt>;
    /// Lifts the piece on `square` (or puts one there), then waits `seconds`.
    fn set_square(
        &mut self,
        square: Square,
        occupied: bool,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt>;
    fn display_text(&self) -> String;
    /// The display's four digits, left to right, as 7-segment patterns.
    fn display(&self) -> [u8; 4];
    /// The key that tells a promotion's piece.
    fn promotion_key(&self, role: Role) -> Key;
    /// How the machine is asked its own promotion's piece: the keys that open its information
    /// on the move, the key to the next page, the key that closes it; none if it cannot be
    /// asked (a queen, then).
    fn promotion_pages(&self) -> Option<(&'static [Key], Key, Key)>;
    /// The move of the side to move in `position` the machine showed since the last look, if
    /// any.
    fn shown_move(&mut self, position: &Chess) -> Option<Move>;
    /// How long a look at the machine lasts: longer than its LEDs' flashing.
    fn look(&self) -> f64 {
        LOOK
    }
    /// A promotion's piece key is followed by ENT (else the key alone tells the piece).
    fn promotion_entered(&self) -> bool {
        true
    }
    /// How long the machine is left alone once its move is seen, before the move is made on
    /// its board (seconds; some do not read the board while they announce their move).
    fn settle(&self) -> f64 {
        0.0
    }
    /// The piece of the machine's own promotion on `to`, asked once the move is made on its
    /// board, when neither its display nor its LEDs told it; `None` if it cannot be asked.
    fn promotion_after(
        &mut self,
        _to: Square,
        _stop: &dyn Fn() -> bool,
    ) -> Result<Option<Role>, Halt> {
        Ok(None)
    }
    /// What the machine wants once its own promotion's piece, `role`, is put down (nothing, or
    /// the piece's key: some machines wait for it before they go on).
    fn own_promotion(&mut self, _role: Role, _stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        Ok(())
    }
    /// What the machine needs between two looks while it thinks (a piece lifted to see where
    /// it goes).
    fn between_looks(&mut self, _stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        Ok(())
    }
}

/// The squares a hand touches for a move, in order: `false` lifts, `true` puts.
fn touches(position: &Chess, m: Move) -> Vec<(Square, bool)> {
    match m {
        Move::Normal {
            from, to, capture, ..
        } => {
            let mut t = vec![(from, false)];
            if capture.is_some() {
                t.push((to, false));
            }
            t.push((to, true));
            t
        }
        Move::EnPassant { from, to } => vec![
            (from, false),
            (to, true),
            (Square::from_coords(to.file(), from.rank()), false),
        ],
        Move::Castle { king, rook } => {
            let side = CastlingSide::from_queen_side(rook < king);
            let back = position.turn().backrank();
            vec![
                (king, false),
                (Square::from_coords(side.king_to_file(), back), true),
                (rook, false),
                (Square::from_coords(side.rook_to_file(), back), true),
            ]
        }
        Move::Put { .. } => Vec::new(),
    }
}

/// Moves a move's pieces on the machine's board.
fn place<M: SensorBoard>(
    machine: &mut M,
    position: &Chess,
    m: Move,
    stop: &dyn Fn() -> bool,
) -> Result<(), Halt> {
    // A machine showing TIME or A1A1 wants CL first (Ronco's interface for MM IV).
    if matches!(machine.display_text().as_str(), "TI7E" | "A1A1") {
        machine.press(Key::Cl, FINGER, stop)?;
    }
    for (square, put) in touches(position, m) {
        machine.set_square(square, put, HAND, stop)?;
    }
    Ok(())
}

/// How long a finger stays on a key while the machine is asked about its move.
const ASKING: f64 = 0.5;

/// The piece a Mephisto's display names: D(ame), T(urm), L(äufer), S(pringer).
fn promotion_letter(segments: u8) -> Option<Role> {
    match segments & 0x7f {
        0x5e => Some(Role::Queen),
        0x31 => Some(Role::Rook),
        0x38 => Some(Role::Bishop),
        0x6d => Some(Role::Knight),
        _ => None,
    }
}

/// The piece of the machine's own promotion, as Ronco's interfaces ask it: the information on
/// the move, its pages turned until the display reads `Pr` (six at most), the piece in the last
/// digit; `None` if no page tells it.
fn asked_promotion<M: SensorBoard>(
    machine: &mut M,
    stop: &dyn Fn() -> bool,
) -> Result<Option<Role>, Halt> {
    let Some((open, next, close)) = machine.promotion_pages() else {
        return Ok(None);
    };
    for &key in open {
        machine.press(key, ASKING, stop)?;
    }
    let mut piece = None;
    for _ in 0..6 {
        let digits = machine.display();
        if digits[0] & 0x7f == 0x73 && digits[1] & 0x7f == 0x50 {
            piece = promotion_letter(digits[3]);
            break;
        }
        machine.press(next, ASKING, stop)?;
    }
    machine.press(close, ASKING, stop)?;
    Ok(piece)
}

/// Makes a move by hand on the machine's board; a promotion is told with the piece's key, then
/// ENT if the machine wants it.
pub(crate) fn play<M: SensorBoard>(
    machine: &mut M,
    position: &Chess,
    m: Move,
    stop: &dyn Fn() -> bool,
) -> Result<(), Halt> {
    place(machine, position, m, stop)?;
    if let Some(role) = m.promotion() {
        let key = machine.promotion_key(role);
        machine.press(key, FINGER, stop)?;
        if machine.promotion_entered() {
            machine.press(Key::Ent, FINGER, stop)?;
        }
    }
    Ok(())
}

/// Lets the machine think until it shows the same move for a few looks, then makes the move on
/// its board; `None` if it shows none within `longest` seconds of its time, or was stopped.
pub(crate) fn answer<M: SensorBoard>(
    machine: &mut M,
    position: &Chess,
    longest: f64,
    stop: &dyn Fn() -> bool,
) -> Option<Shown> {
    let start = machine.seconds();
    let mut steady = 0;
    let mut last = None;
    let mut since = start;
    machine.shown_move(position);
    while machine.seconds() - start < longest {
        machine.run(machine.look(), stop).ok()?;
        let shown = machine.shown_move(position);
        if shown.is_some() && shown == last {
            steady += 1;
        } else {
            steady = 0;
            since = machine.seconds();
        }
        last = shown;
        if steady >= STEADY {
            let m = shown?;
            let settle = machine.settle();
            if settle > 0.0 {
                machine.run(settle, stop).ok()?;
            }
            if !m.is_promotion() {
                place(machine, position, m, stop).ok()?;
                return Some(Shown { m, at: since });
            }
            // Its own promotion: the piece asked before the move is made, else after (some
            // machines tell it only then), else a queen; the piece put down, then its key if
            // the machine waits for it.
            let mut piece = asked_promotion(machine, stop).ok()?;
            place(machine, position, m, stop).ok()?;
            if piece.is_none() {
                piece = asked_promotion(machine, stop).ok()?;
            }
            if piece.is_none() {
                piece = machine.promotion_after(m.to(), stop).ok()?;
            }
            // A machine that cannot be asked keeps the piece it showed.
            let (from, to) = (m.from()?, m.to());
            let m = crate::follow::move_from_to(position, from, to, piece.or(m.promotion()))?;
            machine.own_promotion(m.promotion()?, stop).ok()?;
            return Some(Shown { m, at: since });
        }
        machine.between_looks(stop).ok()?;
    }
    None
}
