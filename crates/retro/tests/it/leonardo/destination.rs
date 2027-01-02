use super::*;

// Both castles are legal for both sides. A lift alone cannot reveal which
// destination the engine has chosen.
const OPENING: [&str; 15] = [
    "d2d4", "d7d5", "b1c3", "b8c6", "c1f4", "c8f5", "d1d2", "d8d7", "g1f3", "g8f6", "e2e3", "e7e6",
    "f1e2", "f8e7", "a2a3",
];

#[test]
#[ignore = "needs Renaissance and Analyst D ROMs"]
fn only_the_destination_lights_while_holding_the_king() {
    let booted = renaissance_with_analyst_d(Model::Renaissance);
    for baud in [Some(Key::King), None, Some(Key::Rook), Some(Key::Queen)] {
        let mut board = booted.clone();
        if let Some(key) = baud {
            set_baud(&mut board, key);
        }
        for side in [Color::Black, Color::White] {
            held_castle(board.clone(), side, File::H, 6400);
            held_castle(board.clone(), side, File::A, 6400);
        }
    }
}

#[test]
#[ignore = "needs Renaissance and Analyst D ROMs"]
fn setting_the_king_down_during_confirmation_restores_the_rook_lights() {
    let mut board = renaissance_with_analyst_d(Model::Renaissance);
    set_baud(&mut board, Key::King);
    // At 9600 baud, the second read spans the drop at 2400 ms.
    held_castle(board, Color::Black, File::H, 2400);
}

fn held_castle(mut board: Machine, side: Color, rook_file: File, drop_ms: usize) {
    let mut osa = Osa::default();
    let opening = if side == Color::Black {
        &OPENING[..]
    } else {
        &OPENING[..14]
    };
    let castle = shakmaty::CastlingSide::from_queen_side(rook_file == File::A);
    let logical = |file| Square::from_coords(file, side.backrank());
    let physical = |file| {
        let square = logical(file);
        if side == Color::White {
            square.rotate_180()
        } else {
            square
        }
    };
    let notation = format!("{}{}", logical(File::E), logical(castle.king_to_file()));
    let king = physical(File::E);
    let to = physical(castle.king_to_file());
    let rook = physical(rook_file);
    let rook_to = physical(castle.rook_to_file());
    let before = play_osa_game(&mut board, &mut osa, side, opening);
    osa.engine_move(&notation, &before, false);
    board.leds();
    let mut restored = false;
    let mut saw_rook = false;
    let mut saw_rook_to = false;
    for ms in (0..9200).step_by(8) {
        if let Some((square, occupied)) = match ms {
            1400 => Some((king, false)),
            _ if ms == drop_ms => Some((to, true)),
            7200 => Some((rook, false)),
            8000 => Some((rook_to, true)),
            _ => None,
        } {
            board
                .set_square(square, occupied, 0., &NEVER)
                .expect("copy");
        }
        if let Some(codes) = poll_with(&mut board, &mut osa, |cmd| restored |= cmd == b"ANALYSIS\r")
        {
            assert!(ms >= 8000);
            assert_eq!(restored, drop_ms == 2400);
            assert!(saw_rook && saw_rook_to);
            let mut moves = opening.to_vec();
            moves.push(&notation);
            assert_position(&codes, &moves);
            return;
        }
        board.run(0.008, &NEVER).expect("sample");
        let lamps = board.leds();
        match ms {
            5400.. if ms < drop_ms => assert_eq!(
                move_lamp(&lamps, king, to),
                Some(to),
                "{notation} at {ms} ms"
            ),
            5400..7200 if ms >= drop_ms + 400 => saw_rook |= square_lit(&lamps, rook),
            7600..8000 => saw_rook_to |= square_lit(&lamps, rook_to),
            _ => (),
        }
    }
    panic!("{notation} not confirmed");
}
