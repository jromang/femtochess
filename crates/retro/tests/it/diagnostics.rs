//! Short hardware diagnostics independent of the chess programs.
use femtochess_retro::follow::{Clocked, Halt};
use femtochess_retro::machines::{fidelity::eag68k, gdr::chessmst, saitek::leonardo};
use femtochess_retro::rom::VerifiedSet;
use shakmaty::{Bitboard, Square};

fn diagnostic(set: &str, code: &[u8], reset: Option<[u8; 2]>) -> VerifiedSet {
    let mut image = VerifiedSet::blank(set).into_bytes();
    image[..code.len()].copy_from_slice(code);
    if let Some(vector) = reset {
        image
            .last_chunk_mut::<2>()
            .expect("a reset vector")
            .copy_from_slice(&vector);
    }
    VerifiedSet::made_of(set, image)
}

#[test]
fn the_intellect_clock_runs_while_the_processor_waits_for_an_interrupt() {
    use femtochess_retro::machines::soviet::intel02::{Machine, Model};
    for model in Model::ALL {
        let program = diagnostic(
            model.set(),
            &[
                0x3e, 0x90, 0xd3, 0xf7, // 8255 port A input, B and C output
                0xdb, 0xf4, 0xd3, 0xf5, // display the key lines
                0x3e, 1, 0xd3, 0xf6, 0x76, // select one digit and halt
            ],
            None,
        );
        let mut machine = Machine::new(model, &program);
        machine.run(0.01, &|| false).expect("run until HALT");
        let mut copy = machine.clone();
        machine.run(1.0, &|| false).expect("idle");
        assert!((machine.seconds() - 1.01).abs() < 0.00001);
        assert_eq!(copy.run(1.0, &|| true), Err(Halt::Stopped));
        assert!((0.01..machine.seconds()).contains(&copy.seconds()));
        copy.run(machine.seconds() - copy.seconds(), &|| false)
            .expect("resume");
        assert!((machine.seconds() - copy.seconds()).abs() < 0.00001);
    }
}

#[test]
fn a_damaged_dos_program_cannot_leave_a_partly_booted_machine() {
    use femtochess_retro::machines::dos::{Machine, Model};
    use femtochess_retro::opponent::Program;
    for model in Model::ALL {
        let set = VerifiedSet::blank(model.set());
        let mut machine = Machine::new(model, &set).expect("catalogued DOS file sizes");
        // A COM file has no header. Cancel before executing the first instruction.
        let result = machine.wake(&|| true);
        assert!(result.is_err(), "{model:?}");
        assert_eq!(machine.seconds(), 0.0);
        assert_eq!(machine.wake(&|| true), result);
        let mut short = set.into_bytes();
        short.truncate(short.len() - 1);
        assert!(Machine::new(model, &VerifiedSet::made_of(model.set(), short)).is_none());
    }
}

#[test]
fn the_osa_link_preserves_queued_bytes_across_a_snapshot_in_mid_frame() {
    use leonardo::{Host, Key, Machine, Model};
    for model in [Model::Renaissance, Model::Leonardo] {
        // Echo each received byte through the HD6303's serial interface.
        let program = diagnostic(
            model.set(),
            &[
                0x86, 6, 0x97, 0x10, // internal clock divided by 1024
                0x86, 0x0a, 0x97, 0x11, // receiver and transmitter
                0x96, 0x11, 0x2a, 0xfc, // wait for RDRF
                0x96, 0x12, 0x97, 0x13, 0x20, 0xf6,
            ],
            Some(0x8000_u16.to_be_bytes()),
        );
        let mut machine = Machine::new(Host::Alone(model), &program);
        assert_eq!(machine.osa_baud(), None);
        machine.osa_send(b"o\r");
        machine.run(0.002, &|| false).expect("a partial frame");
        assert_eq!(
            machine.osa_baud(),
            Some((model.crystal() / 4 / 1024) as u32)
        );
        assert!(machine.osa_received().is_empty());
        let mut copy = machine.clone();
        for (board, key, last) in [
            (&mut machine, Key::King, 0x17),
            (&mut copy, Key::Queen, 0x80),
        ] {
            board.osa_send(&[last]);
            board.press(key, 0.02, &|| false).expect("key press");
            board
                .set_square(Square::E2, false, 0.01, &|| false)
                .expect("lift");
            board
                .set_square(Square::E4, true, 0.04, &|| false)
                .expect("place");
            assert_eq!(board.osa_received(), [b'o', b'\r', last]);
            assert!(board.osa_received().is_empty());
            assert_eq!(board.osa_errors(), 0);
            assert_eq!(board.module_requests(), 0);
        }
    }
}

#[test]
fn chess_master_lamps_follow_a_lifted_pawn_and_survive_a_pause() {
    use chessmst::{Key, Machine, Model};
    for model in Model::ALL {
        // Drive file E on PIO 2B, mirror the inverted ranks on PIO 1A.
        let program = diagnostic(
            model.set(),
            &[
                0x3e, 0x0f, 0xd3, 6, 0xd3, 11, // mode 0, outputs
                0x3e, 0x4f, 0xd3, 10, // mode 1, input
                0x3e, 0x10, 0xd3, 9, // select E
                0xdb, 8, 0xd3, 4, 0x18, 0xfa,
            ],
            None,
        );
        let mut board = Machine::new(model, &program);
        board.run(0.02, &|| false).expect("start the scan");
        let initial = Bitboard::from(Square::E1) | Square::E2 | Square::E7 | Square::E8;
        assert_eq!(board.leds(), initial, "{model:?}");
        let mut copy = board.clone();
        board
            .set_square(Square::E2, false, 0.02, &|| false)
            .expect("lift");
        assert_eq!(board.leds(), initial ^ Square::E2);
        board
            .set_square(Square::E4, true, 0.02, &|| false)
            .expect("place");
        assert_eq!(board.leds(), initial ^ Square::E2 ^ Square::E4);
        assert_eq!(copy.run(1.0, &|| true), Err(Halt::Stopped));
        copy.press(Key::NewGame, 0.02, &|| false).expect("resume");
        assert_eq!(copy.leds(), initial);
    }
}

#[test]
fn elite_magnets_and_lamps_share_the_selected_rank() {
    use eag68k::{Machine, Model};
    let program = [
        0, 0x10, 0x10, 0, 0, 0, 0, 8, // reset vectors
        0x13, 0xfc, 0, 1, 0, 0x40, 0, 1, // select rank two
        0x10, 0x39, 0, 0x30, 0, 7, // MOVE.B E2 sensor,D0
        0xe3, 0x18, // ROL.B #1,D0 moves the active-low bit into bit zero
        0x13, 0xc0, 0, 0x30, 0, 7, // MOVE.B D0,E2 lamp
        0x60, 0xf0,
    ];
    for model in [Model::EagV2, Model::EagV6] {
        let mut chips = VerifiedSet::blank(model.set()).into_bytes();
        let half = chips.len() / 2;
        for (index, byte) in program.into_iter().enumerate() {
            chips[index / 2 + half * (index % 2)] = byte;
        }
        let mut board = Machine::new(model, &VerifiedSet::made_of(model.set(), chips));
        board.run(0.01, &|| false).expect("start the sensor loop");
        assert_eq!(board.leds().squares(), Bitboard::EMPTY);
        board
            .set_square(Square::E2, false, 0.06, &|| false)
            .expect("lift");
        assert_eq!(
            board.leds().squares(),
            Bitboard::from(Square::E2),
            "{model:?}"
        );
        let mut copy = board.clone();
        board
            .set_square(Square::E2, true, 0.06, &|| false)
            .expect("replace");
        copy.set_square(Square::D2, true, 0.06, &|| false)
            .expect("adjacent file");
        assert_eq!(board.leds().squares(), Bitboard::EMPTY);
        assert_eq!(copy.leds().squares(), Bitboard::from(Square::E2));
    }
}
