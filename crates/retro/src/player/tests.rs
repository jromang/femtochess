use std::collections::VecDeque;

use shakmaty::{Bitboard, CastlingMode, Chess, Position, Role, Square, fen::Fen};

use super::{pressure, sensory};
use crate::follow::{Clocked, FollowError, Halt};

#[derive(Debug, PartialEq)]
enum Action {
    Lift(Square),
    Put(Square),
    Press(Square),
    Promote(Role),
}

use Action::{Lift, Press, Promote, Put};

#[derive(Default)]
enum Promotion {
    Before,
    #[default]
    After,
    QueenOnly,
}

#[derive(Default)]
struct Panel {
    time: f64,
    lamps: VecDeque<Bitboard>,
    actions: Vec<Action>,
    pawn_first: bool,
    promotion: Promotion,
}

impl Clocked for Panel {
    fn seconds(&self) -> f64 {
        self.time
    }

    fn run(&mut self, seconds: f64, stop: &dyn Fn() -> bool) -> Result<(), Halt> {
        if stop() {
            return Err(Halt::Stopped);
        }
        self.time += seconds;
        Ok(())
    }
}

impl sensory::Sensory for Panel {
    fn magnets(&self) -> bool {
        true
    }

    fn look(&mut self) -> Bitboard {
        self.lamps.pop_front().unwrap_or(Bitboard::EMPTY)
    }

    fn look_time(&self) -> f64 {
        0.125
    }

    fn takes_pawn_first(&self) -> bool {
        self.pawn_first
    }

    fn press_square(&mut self, _: Square, _: f64, _: &dyn Fn() -> bool) -> Result<(), Halt> {
        Err(Halt::Refused)
    }

    fn set_square(
        &mut self,
        s: Square,
        occupied: bool,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        self.actions.push(if occupied { Put(s) } else { Lift(s) });
        self.run(seconds, stop)
    }

    fn press_promotion(&mut self, _: Role, _: &dyn Fn() -> bool) -> Result<(), Halt> {
        Err(Halt::Refused)
    }

    fn promotion(&mut self, _: Square) -> Result<Option<Role>, Halt> {
        Ok(None)
    }
}

impl pressure::PressureBoard for Panel {
    fn look(&mut self) -> (Option<Square>, Option<Role>) {
        (sensory::Sensory::look(self).single_square(), None)
    }

    fn press_square(
        &mut self,
        s: Square,
        seconds: f64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), Halt> {
        self.actions.push(Press(s));
        self.run(seconds, stop)
    }

    fn promotion_before_target(&self) -> bool {
        matches!(self.promotion, Promotion::Before)
    }

    fn press_promotion(&mut self, role: Role, _: &dyn Fn() -> bool) -> Result<(), Halt> {
        if matches!(self.promotion, Promotion::QueenOnly) && role != Role::Queen {
            return Err(Halt::Refused);
        }
        self.actions.push(Promote(role));
        Ok(())
    }

    fn promotion_after(&mut self, _: Square, _: &dyn Fn() -> bool) -> Result<Option<Role>, Halt> {
        assert_eq!(self.actions.last(), Some(&Press(Square::A8)));
        Ok(Some(Role::Knight))
    }
}

fn position(fen: &str) -> Chess {
    fen.parse::<Fen>()
        .expect("a FEN")
        .into_position(CastlingMode::Standard)
        .expect("a legal position")
}

#[test]
fn flicker_and_two_candidates_reset_the_time_of_the_first_light() {
    use Square::{D2, E2, E4};
    let e2 = Bitboard::from_square(E2);
    let mut panel = Panel::default();
    panel
        .lamps
        .extend([e2, e2, Bitboard::EMPTY, e2, e2.with(D2)]);
    panel.lamps.extend([e2; 4]);
    panel.lamps.extend([Bitboard::from_square(E4); 5]);
    let shown = sensory::answer(&mut panel, &Chess::default(), 2.0, &|| false).expect("e4");
    assert_eq!(shown.at, 0.625);
    assert_eq!(panel.actions, [Lift(E2), Put(E4)]);
    assert_eq!(
        sensory::answer(&mut panel, &Chess::default(), 1.0, &|| false),
        Err(FollowError::Silent)
    );
    assert_eq!(
        sensory::answer(&mut panel, &Chess::default(), 1.0, &|| true),
        Err(Halt::Stopped.into())
    );
}

#[test]
fn en_passant_preserves_the_order_each_board_expects() {
    use Square::{D5, D6, E5};
    let pos = position("4k3/8/8/3pP3/8/8/8/4K3 w - d6 0 2");
    for (pawn_first, actions) in [
        (true, [Lift(D5), Lift(E5), Put(D6)]),
        (false, [Lift(E5), Put(D6), Lift(D5)]),
    ] {
        let mut panel = Panel {
            pawn_first,
            ..Panel::default()
        };
        panel.lamps.extend([Bitboard::from_square(E5).with(D6); 10]);
        let shown = sensory::answer(&mut panel, &pos, 2.0, &|| false).expect("en passant");
        assert!(shown.m.is_en_passant());
        assert_eq!(panel.actions, actions);
    }
}

#[test]
fn the_kings_target_selects_the_right_rook() {
    use Square::{A1, C1, D1, E1, F1, G1, H1};
    let pos = position("4k3/8/8/8/8/8/8/R3K2R w KQ - 0 1");
    for (to, rook, dest) in [(C1, A1, D1), (G1, H1, F1)] {
        let mut panel = Panel::default();
        panel.lamps.extend([Bitboard::from_square(E1).with(to); 10]);
        let shown = sensory::answer(&mut panel, &pos, 2.0, &|| false).expect("castling");
        assert!(shown.m.is_castle());
        assert_eq!(panel.actions, [Lift(E1), Put(to), Lift(rook), Put(dest)]);
    }
}

#[test]
fn promotion_keys_and_late_evidence_follow_the_target_press() {
    use Square::{A7, A8};
    let pos = position("4k3/P7/8/8/8/8/8/4K3 w - - 0 1");
    let knight = pos
        .legal_moves()
        .into_iter()
        .find(|m| m.promotion() == Some(Role::Knight))
        .expect("a knight promotion");
    for (promotion, actions) in [
        (
            Promotion::Before,
            [Press(A7), Promote(Role::Knight), Press(A8)],
        ),
        (
            Promotion::After,
            [Press(A7), Press(A8), Promote(Role::Knight)],
        ),
    ] {
        let mut panel = Panel {
            promotion,
            ..Panel::default()
        };
        pressure::play(&mut panel, &pos, knight, &|| false).expect("underpromotion");
        assert_eq!(panel.actions, actions);
    }
    let mut panel = Panel {
        promotion: Promotion::QueenOnly,
        ..Panel::default()
    };
    assert_eq!(
        pressure::play(&mut panel, &pos, knight, &|| false),
        Err(Halt::Refused)
    );
    let mut panel = Panel::default();
    panel.lamps.extend([Bitboard::from_square(A7); 5]);
    panel.lamps.extend([Bitboard::from_square(A8); 5]);
    let shown = pressure::answer(&mut panel, &pos, 2.0, &|| false).expect("late evidence");
    assert_eq!(shown.m, knight);
}
