//! All that the reader does and says with each board, and when: every byte written, every change
//! of the line, every event. Real boards were made to work with these orders and these delays, that
//! no test on a PC can judge: a trace that changes is to be tried on the board.

use femtochess_platform::BoardKind;

use femtochess_eboard_reader::{BoardRequest, protocol_for};

use crate::boards::*;
use crate::desk::{Desk, Device, Shown};

/// Compares with the trace kept in `snapshots/`, whose name does not depend on the module's.
fn kept(name: &str, trace: String) {
    let mut settings = insta::Settings::clone_current();
    settings.set_prepend_module_to_snapshot(false);
    settings.set_omit_expression(true);
    settings.bind(|| insta::assert_snapshot!(name, trace));
}

// The USB e-board and DGT's.

/// Its own IDs: no probe. A move, a piece slid, a capture, a promotion, a take-back, then the
/// cable.
#[test]
fn eboard_plays() {
    let board = eboard("rnbqkbnr/pPpppppp/8/8/8/8/1PPPPPPP/RNBQKBNR");
    let device = board.behind(EBOARD);
    let trace = Desk::with(device.clone())
        .touch(1000, board.put("e2", '-'))
        .touch(1100, board.put("e4", 'P'))
        // Slid from h2 to h4 by h3.
        .touch(2000, board.put("h2", '-'))
        .touch(2050, board.put("h3", 'P'))
        .touch(2200, board.put("h3", '-'))
        .touch(2250, board.put("h4", 'P'))
        // The pawn takes on a8, and is a queen.
        .touch(3000, board.put("a8", '-'))
        .touch(3150, board.put("b7", '-'))
        .touch(3500, board.put("a8", 'Q'))
        // Taken back.
        .touch(4500, board.put("a8", 'r'))
        .touch(4600, board.put("b7", 'P'))
        // It has no lights.
        .lights(5000, &["e7", "e5"])
        .unplugged(5510)
        .plugged(8000, &device)
        .touch(9500, board.put("g1", '-'))
        .run(10_000);
    kept("eboard_plays", trace);
}

/// A piece moved while its cable is out is seen as it is plugged in again; its next loss is said
/// again.
#[test]
fn eboard_moved_while_unplugged() {
    let board = eboard(START);
    let device = board.behind(EBOARD);
    let trace = Desk::with(device.clone())
        .unplugged(1000)
        .touch(1500, board.put("d2", '-'))
        .touch(1600, board.put("d4", 'P'))
        .plugged(1700, &device)
        .unplugged(4000)
        .plugged(4500, &device)
        .run(6000);
    kept("eboard_moved_while_unplugged", trace);
}

#[test]
fn dgt_behind_an_ft232() {
    let board = eboard(START);
    let trace = Desk::with(board.behind(FT232))
        .touch(1000, board.put("e2", '-'))
        .touch(1300, board.put("e4", 'P'))
        .run(2000);
    kept("dgt_behind_an_ft232", trace);
}

#[test]
fn eboard_behind_a_ch340() {
    let board = eboard(START);
    kept(
        "eboard_behind_a_ch340",
        Desk::with(board.behind(CH340)).run(4000),
    );
}

// Converters behind which nothing answers: two rounds of each.

#[test]
fn nobody_behind_an_ft232() {
    let device = Device::usb(FT232, 9600, silent);
    kept("nobody_behind_an_ft232", Desk::with(device).run(30_000));
}

#[test]
fn nobody_behind_an_ft_x() {
    let device = Device::usb(FT_X, 9600, silent);
    kept("nobody_behind_an_ft_x", Desk::with(device).run(28_000));
}

#[test]
fn nobody_behind_a_cp210x() {
    let device = Device::usb(CP210X, 9600, silent);
    kept("nobody_behind_a_cp210x", Desk::with(device).run(20_000));
}

#[test]
fn nobody_behind_a_ch340() {
    let device = Device::usb(CH340, 9600, silent);
    kept("nobody_behind_a_ch340", Desk::with(device).run(10_000));
}

/// A DGT that is switched on once the first round is over: found at the second.
#[test]
fn dgt_switched_on_late() {
    let board = eboard(START);
    let silent = Device::usb(FT232, 9600, silent);
    let switched_on = board.behind(FT232);
    let hears = silent.hears.clone();
    let trace = Desk::with(silent)
        .touch(12_000, move || {
            let mut on = switched_on.hears.lock().expect("a board");
            let answers = std::mem::replace(&mut *on, Box::new(|_, _| Vec::new()));
            *hears.lock().expect("a board") = answers;
            Vec::new()
        })
        .run(18_000);
    kept("dgt_switched_on_late", trace);
}

/// The converter unplugged between two questions.
#[test]
fn a_converter_unplugged_while_it_is_probed() {
    let device = Device::usb(FT232, 9600, silent);
    let trace = Desk::with(device.clone())
        .unplugged(5000)
        .plugged(6500, &device)
        .run(8500);
    kept("a_converter_unplugged_while_it_is_probed", trace);
}

// Millennium's ChessLink.

/// The board debounces its positions itself: each is said at once.
#[test]
fn chesslink_behind_a_cp210x_plays() {
    let board = chesslink_board(START);
    let device = board.behind(CP210X).shown(Shown::OddParity);
    let trace = Desk::with(device.clone())
        .touch(
            6000,
            board.shows("rnbqkbnr/pppppppp/8/8/8/8/PPPP1PPP/RNBQKBNR"),
        )
        .touch(
            6100,
            board.shows("rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR"),
        )
        .lights(6500, &["e7", "e5"])
        .lights(6505, &["e7", "e5"])
        .touch(
            7000,
            board.shows("rnbqkbnr/pppp1ppp/8/4p3/4P3/8/PPPP1PPP/RNBQKBNR"),
        )
        .lights(7010, &[])
        // A take-back, then a promotion elsewhere.
        .touch(
            8000,
            board.shows("rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR"),
        )
        .touch(9000, board.shows("Q3k3/8/8/8/8/8/8/4K3"))
        .lights(10000, &["a8"])
        .unplugged(10500)
        .lights(10600, &["e1", "e2"])
        .plugged(10700, &device)
        // The CP210x probe takes four seconds. Keep the trace through the new dump.
        .run(17_000);
    kept("chesslink_behind_a_cp210x_plays", trace);
}

#[test]
fn chesslink_behind_an_ft232() {
    let board = chesslink_board(START);
    kept(
        "chesslink_behind_an_ft232",
        Desk::with(board.behind(FT232)).run(4000),
    );
}

#[test]
fn chesslink_behind_an_ft_x() {
    let board = chesslink_board(START);
    let device = board.behind(FT_X).shown(Shown::OddParity);
    kept("chesslink_behind_an_ft_x", Desk::with(device).run(4000));
}

/// It answers the question put to a DGT with a dump cut short, which makes it none.
#[test]
fn a_dump_cut_short_is_no_dgt() {
    let answers = |bytes: &[u8], _| match bytes {
        [0x42] => vec![vec![0x86, 0, 4, 0]],
        [0xD6, ..] => vec![femtochess_eboard_proto::chesslink::encode("v0110")],
        _ => Vec::new(),
    };
    let device = Device {
        baud: None,
        ..Device::usb(FT232, 9600, answers)
    };
    kept("a_dump_cut_short_is_no_dgt", Desk::with(device).run(4000));
}

// Certabo.

/// Heard while the reader listens, taught its pieces on the starting position, then played on: a
/// move that could go on, a promotion to the extra queen, a take-back, the lights and their pace,
/// and the pieces still known after its cable was out.
#[test]
fn certabo_learns_and_plays() {
    let learning = Chips::start_with_queens();
    let start = learning.clone().lift("d3").lift("d6");
    let e3 = start.clone().mv("e2", "e3");
    let e4 = start.clone().mv("e2", "e4");
    let queen = e4.clone().lift("a2").lift("a8").put("d3", "a8");
    let device = Device::usb(CP210X, 38400, silent);
    let trace = Desk::with(device.clone())
        .lights(100, &["a1"])
        .repeats(300, 3000, &learning.report())
        .repeats(3000, 5000, &start.report())
        // e3 on the way to e4: held back, then dropped.
        .repeats(5000, 5500, &start.clone().lift("e2").report())
        .repeats(5500, 5800, &e3.report())
        .repeats(5800, 7000, &e4.report())
        .lights(7000, &["e7", "e5"])
        .repeats(7000, 8000, &queen.report())
        .lights(7100, &["g8"])
        .lights(7200, &["g8", "f6"])
        .lights(7300, &[])
        .repeats(8000, 9000, &e4.report())
        // It stays on e3 for good: said after its wait.
        .repeats(9000, 10_000, &start.report())
        .repeats(10_000, 11_500, &e3.report())
        .lights(11_000, &["b1", "c3"])
        .unplugged(12_000)
        .plugged(12_500, &device)
        // The pawn moved while the cable was out. The learnt identities still apply.
        .repeats(13_000, 16_000, &e4.report())
        .run(17_000);
    kept("certabo_learns_and_plays", trace);
}

/// It says after the first command that it has RGB lights (`D`), or single ones (`L`).
#[test]
fn certabo_says_which_lights_it_has() {
    let report = Chips::start_with_queens().report();
    for (letter, name) in [("D", "certabo_rgb_lights"), ("L", "certabo_single_lights")] {
        let answer = move |_: &[u8], _| vec![letter.as_bytes().to_vec()];
        let trace = Desk::with(Device::usb(CP210X, 38400, answer))
            .repeats(300, 5000, &report)
            .lights(3500, &["e2", "e4"])
            .lights(4500, &["d2", "d4"])
            .run(6000);
        kept(name, trace);
    }
}

#[test]
fn certabo_behind_an_ft232() {
    let report = Chips::start_with_queens().report();
    let trace = Desk::with(Device::usb(FT232, 38400, silent))
        .repeats(0, 5000, &report)
        .run(5000);
    kept("certabo_behind_an_ft232", trace);
}

// The boards that sense occupancy only.

/// A Sentio's game: a move, a capture lift by lift, castling king first, a take-back; the squares
/// to put right lit with those asked for.
#[test]
fn sentio_is_followed() {
    let device = Device {
        kind: BoardKind::Certabo,
        probe: &[],
        ..Device::usb(CP210X, 38400, silent)
    };
    let steps = [
        START,
        "rnbqkbnr/pppppppp/8/8/8/8/PPPP1PPP/RNBQKBNR",
        "rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR",
        "rnbqkbnr/ppp1pppp/8/3p4/4P3/8/PPPP1PPP/RNBQKBNR",
        // Both pawns up, then the capture.
        "rnbqkbnr/ppp1pppp/8/8/8/8/PPPP1PPP/RNBQKBNR",
        "rnbqkbnr/ppp1pppp/8/3P4/8/8/PPPP1PPP/RNBQKBNR",
        "rnb1kbnr/ppp1pppp/8/3P4/8/8/PPPP1PPP/RNBQKBNR",
        "rnb1kbnr/ppp1pppp/3q4/3P4/8/8/PPPP1PPP/RNBQKBNR",
        "rnb1kbnr/ppp1pppp/3q4/3P4/8/5N2/PPPP1PPP/RNBQKB1R",
        // Taken back.
        "rnb1kbnr/ppp1pppp/3q4/3P4/8/8/PPPP1PPP/RNBQKBNR",
    ];
    let mut desk = Desk::with(device).lights(3600, &["d8", "d6"]);
    for (step, ms) in steps.iter().zip((1000..).step_by(1000)) {
        desk = desk.repeats(ms, ms + 1000, &sentio(step));
    }
    kept("sentio_is_followed", desk.run(12_000));
}

/// A diagram to follow: what its setting up looks like is no move. Castling, king first, then a
/// pawn that becomes a queen.
#[test]
fn sentio_follows_a_diagram() {
    let device = Device {
        kind: BoardKind::Certabo,
        probe: &[],
        ..Device::usb(CP210X, 38400, silent)
    };
    let follow = |fen: &str| BoardRequest::Follow(Box::new(femtochess_test_support::position(fen)));
    let trace = Desk::with(device.clone())
        .repeats(500, 1500, &sentio(START))
        .asks(1500, follow("4k3/1P6/8/8/8/8/8/4K2R w K - 0 1"))
        .repeats(2000, 2500, &sentio("4k3/8/1P6/8/8/8/8/4K2R"))
        .repeats(2500, 3000, &sentio("4k3/1P6/8/8/8/8/8/4K2R"))
        .repeats(3000, 3500, &sentio("4k3/1P6/8/8/8/8/8/6KR"))
        .repeats(3500, 4000, &sentio("4k3/1P6/8/8/8/8/8/5RK1"))
        .repeats(4000, 4500, &sentio("8/1P1k4/8/8/8/8/8/5RK1"))
        .repeats(4500, 5000, &sentio("1Q6/3k4/8/8/8/8/8/5RK1"))
        // Another piece on the same squares.
        .asks(5500, follow("1N6/3k4/8/8/8/8/8/5RK1 b - - 0 1"))
        .unplugged(6000)
        // Asked of a board that is not there.
        .asks(6100, follow("4k3/8/8/8/8/8/4P3/4K3 w - - 0 1"))
        .plugged(6500, &device)
        .repeats(7100, 8000, &sentio("1N6/3k4/8/8/8/8/8/5RK1"))
        .run(9000);
    kept("sentio_follows_a_diagram", trace);
}

/// Chosen by its port, whose IDs any ESP32 has: heard at either speed with DTR on, and nothing
/// sent to it before.
fn bauerino_device(baud: u32) -> Device {
    Device {
        kind: BoardKind::Bauerino,
        probe: &[BoardKind::Bauerino],
        line: Some((38400, true)),
        baud: Some(baud),
        ..Device::new(BoardKind::Bauerino, silent)
    }
}

#[test]
fn bauerino_is_heard_at_either_speed() {
    for (baud, name) in [(38400, "bauerino_at_38400"), (9600, "bauerino_at_9600")] {
        // The colon and the masks come apart in the Windows traces.
        let mut desk = Desk::with(bauerino_device(baud)).lights(6000, &["e7", "e6"]);
        for (placement, from) in [
            (START, 500),
            ("rnbqkbnr/pppppppp/8/8/8/8/PPPP1PPP/RNBQKBNR", 4500),
            ("rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR", 5000),
        ] {
            let report = bauerino(placement);
            let until = if from == 500 { 4500 } else { from + 500 };
            for ms in (from..until).step_by(250) {
                desk = desk.says(ms, &report[..1]).says(ms + 16, &report[1..]);
            }
        }
        kept(name, desk.run(7000));
    }
}

/// Another device on such a port hears nothing, whatever it says.
#[test]
fn an_esp32_console_is_left_alone() {
    let trace = Desk::with(bauerino_device(38400))
        .says(100, "ESP-ROM:esp32s3-20210327\r\nBuild:Mar 27 2021\r\n")
        .run(9000);
    kept("an_esp32_console_is_left_alone", trace);
}

// Chessnut.

/// An Air over USB: no question that its descriptor does not declare, 200 ms between two writes,
/// the battery every 3 s.
#[test]
fn chessnut_air_over_usb() {
    let answers = |bytes: &[u8]| match bytes[0] {
        0x21 => vec![chessnut(START, 0x3D)],
        0x29 => vec![vec![0x2A, 0x02, 0x52, 0x00]],
        _ => Vec::new(),
    };
    let device = chessnut_usb(&[0x21, 0x0A, 0x29, 0x31], answers);
    let trace = Desk::with(device.clone())
        .says(
            1000,
            chessnut("rnbqkbnr/pppppppp/8/8/8/8/PPPP1PPP/RNBQKBNR", 0x3D),
        )
        // e3, which could have gone to e4, then e4.
        .says(
            1300,
            chessnut("rnbqkbnr/pppppppp/8/8/8/4P3/PPPP1PPP/RNBQKBNR", 0x3D),
        )
        .says(
            1500,
            chessnut("rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR", 0x3D),
        )
        .lights(2000, &["e7", "e5"])
        .lights(2050, &["d7", "d5"])
        .lights(2100, &["c7", "c5"])
        // The clear and the next move's, while the first waits.
        .lights(2950, &[])
        .lights(3010, &["b8", "c6"])
        // A take-back, then a promotion.
        .says(4000, chessnut(START, 0x3D))
        .says(4500, chessnut("Q3k3/8/8/8/8/8/8/4K3", 0x3D))
        .unplugged(5000)
        .plugged(5500, &device)
        .run(10_000);
    kept("chessnut_air_over_usb", trace);
}

#[test]
fn chessnut_air_reconnects_after_an_offline_move() {
    let air = |placement: &'static str| {
        chessnut_usb(&[0x21, 0x0A, 0x29], move |bytes| match bytes.first() {
            Some(0x21) => vec![chessnut(placement, 0x3D)],
            _ => Vec::new(),
        })
    };
    let after = air("rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR");
    let trace = Desk::with(air(START))
        .lights(500, &["e2", "e4"])
        .unplugged(1000)
        .lights(1200, &["e7", "e5"])
        .plugged(1500, &after)
        .lights(3000, &["c7", "c5"])
        .run(4500);
    kept("chessnut_air_reconnects_after_an_offline_move", trace);
}

/// A Move over USB takes its own lights and battery reports. A device without a descriptor is taken
/// for a regular board.
#[test]
fn chessnut_move_over_usb() {
    let answers = |bytes: &[u8]| match bytes {
        [0x21, ..] => vec![chessnut(START, 0x24)],
        [0x41, 0x01, 0x0C] => vec![vec![0x41, 0x03, 0x0C, 0x01, 0x40]],
        _ => Vec::new(),
    };
    let trace = Desk::with(chessnut_usb(&[0x21, 0x41, 0x43], answers))
        .lights(1000, &["e2", "e4"])
        .run(4000);
    kept("chessnut_move_over_usb", trace);
    let trace = Desk::with(chessnut_usb(&[0x21, 0x31], answers))
        .lights(1000, &["e2", "e4"])
        .run(4000);
    kept("chessnut_without_lights_over_usb", trace);
}

/// A Move, then an Air on the same port: the next board is asked in its own way, and shows the
/// lights asked for.
#[test]
fn chessnut_move_then_air_over_usb() {
    let answers = |_: &[u8]| vec![chessnut(START, 0x24)];
    let trace = Desk::with(chessnut_usb(&[0x21, 0x41, 0x43], answers))
        .lights(500, &["e4"])
        .unplugged(1000)
        .plugged(1500, &chessnut_usb(&[0x21, 0x0A, 0x29, 0x31], answers))
        .run(3000);
    kept("chessnut_move_then_air_over_usb", trace);
}

/// Over Bluetooth its model is asked for, and its lights wait for the answer. The next board on the
/// same radio or on a cable is asked again, and keeps the lights.
#[test]
fn chessnut_over_bluetooth_then_usb() {
    let answers = |bytes: &[u8]| match bytes {
        [0x21, 0x01, 0x00] => vec![chessnut(START, 0x24)],
        [0x41, 0x01, 0x15, 0x31, 0x01, 0x00] => vec![vec![0x32, 0x01, 0x00]],
        [0x29, 0x01, 0x00] => vec![vec![0x2A, 0x02, 0x64, 0x01]],
        _ => Vec::new(),
    };
    let radio = chessnut_bluetooth(answers);
    let cable = chessnut_usb(&[0x21, 0x41, 0x43], answers);
    let trace = Desk::with(radio.clone())
        .lights(1000, &["e2", "e4"])
        .lights(4000, &["g1", "f3"])
        .unplugged(7000)
        .plugged(7100, &radio)
        .unplugged(12_000)
        .plugged(12_100, &cable)
        .run(17_000);
    kept("chessnut_over_bluetooth_then_usb", trace);
}

// Saitek OSA.

const E4: &str = "rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR";
const E4_E5: &str = "rnbqkbnr/pppp1ppp/8/4p3/4P3/8/PPPP1PPP/RNBQKBNR";

/// Found last behind an FT232, at its own speed: the question put to a DGT at the same speed is
/// the beginning of its first line, which it refuses.
#[test]
fn osa_behind_an_ft232_refuses_first() {
    let device = osa(E4, 9600).behind(FT232);
    kept(
        "osa_behind_an_ft232_refuses_first",
        Desk::with(device).run(13_000),
    );
}

#[test]
fn osa_behind_an_ft_x_at_2400() {
    let device = osa(E4, 2400).behind(FT_X);
    kept("osa_behind_an_ft_x_at_2400", Desk::with(device).run(15_000));
}

/// A prompt alone, at every speed, is no OSA.
#[test]
fn a_prompt_without_a_greeting_is_no_osa() {
    let answers = |bytes: &[u8], _| match bytes {
        b"o\r" => vec![b">\x17".to_vec()],
        _ => Vec::new(),
    };
    let device = Device {
        baud: None,
        ..Device::usb(FT_X, 9600, answers)
    };
    kept(
        "a_prompt_without_a_greeting_is_no_osa",
        Desk::with(device).run(14_000),
    );
}

/// An Analyst D at 9600 baud: White plays 54.Ke3, which repeats the position after 50.a4 and
/// 52.Ke3; the result comes before the prompt of MOVE, and is said after the move.
#[test]
fn osa_draws() {
    let before = "8/8/1p6/p1p1k2p/P1P4P/1P3K2/8/8";
    let board = osa(before, 9600);
    let mut device = board.chosen();
    let hears = device.hears.clone();
    device = Device {
        hears: std::sync::Arc::new(std::sync::Mutex::new(Box::new(move |bytes, line| {
            let mut answer = hears.lock().expect("a board")(bytes, line);
            if bytes.starts_with(b"MOVE") {
                answer.insert(1, b"       .5-".to_vec());
                answer.insert(2, b".5\r\n".to_vec());
            }
            answer
        }))),
        ..device
    };
    let fen = format!("{before} w - - 0 54");
    let trace = Desk::with(device)
        .asks(1000, engine_move(&fen, "f3e3", false))
        // The lights that go with a move do not undo it.
        .lights(1000, &["f3", "e3"])
        .run(3000);
    kept("osa_draws", trace);
}

/// A game on it: the player's move, the engine's, a promotion, a take-back, the diagram asked for
/// every 15 s; its lights are its own.
#[test]
fn osa_plays() {
    let board = osa(START, 9600);
    let after = "rnbqkbnr/pppp1ppp/8/4p3/4P3/8/PPPP1PPP/RNBQKBNR w KQkq - 0 2";
    let pawn = "4k3/P7/8/8/8/8/8/4K3";
    let trace = Desk::with(board.chosen())
        .touch(2000, board.play("e2-e4"))
        // The Renaissance says a move twice.
        .says(2064, "  1. e2-e4   00:02  \r\n")
        .lights(2500, &["e7", "e5"])
        .asks(
            3000,
            engine_move(
                "rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq - 0 1",
                "e7e5",
                false,
            ),
        )
        .touch(6000, board.turns_to(E4, "  Takeback\r\n"))
        // Too late: the board no longer shows that position.
        .asks(7000, engine_move(after, "g1f3", false))
        .touch(8000, board.turns_to(pawn, "  Takeback\r\n"))
        .touch(10_000, board.play("a7-a8/q"))
        .run(27_000);
    kept("osa_plays", trace);
}

/// On reconnect the diagram alone does not say which king is to castle.
#[test]
fn osa_castles_after_reconnecting() {
    let before = "r3k2r/8/8/8/8/8/8/R3K2R";
    let board = osa(before, 9600);
    let trace = Desk::with(board.chosen())
        .asks(
            1000,
            engine_move(&format!("{before} b KQkq - 0 12"), "e8c8", false),
        )
        .touch(
            3000,
            board.turns_to("2kr3r/8/8/8/8/8/8/R3K2R", " O-O-O   00:01\r\n"),
        )
        .touch(3300, board.play("a1-a2"))
        .run(20_000);
    kept("osa_castles_after_reconnecting", trace);
}

/// The player has Black: the board is turned before the engine's first move, and back once it is
/// taken back.
#[test]
fn osa_turns_for_black() {
    let board = osa(START, 9600);
    let opening = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";
    let trace = Desk::with(board.chosen())
        .asks(2000, engine_move(opening, "e2e4", true))
        .touch(4000, board.play("e7-e5"))
        .touch(5000, board.turns_to(START, "  Takeback\r\n"))
        .run(7000);
    kept("osa_turns_for_black", trace);
}

/// NEW GAME pressed on a Renaissance, which says it twice, 48 ms apart, and drops what it hears
/// meanwhile: 1.5 s after the last, the board is set up again.
#[test]
fn osa_reset_by_hand() {
    let board = osa(E4_E5, 9600);
    let trace = Desk::with(board.chosen())
        .touch(3000, board.turns_to(START, "               New Game\r\n"))
        .says(3016, "             ")
        .says(3032, "            New G")
        .says(3048, "ame\r\n")
        .says(3240, "\r\n")
        .touch(6000, board.play("e2-e4"))
        .run(7000);
    kept("osa_reset_by_hand", trace);
}

/// Its cable out of the converter: found out at the next question, 5 s without an answer. The
/// converter is let go, then opened again until the computer answers.
#[test]
fn osa_cable_unplugged() {
    let board = osa(E4, 9600);
    let (out, back) = (board.clone(), board.clone());
    let trace = Desk::with(board.chosen())
        .touch(3000, move || {
            out.lock().unplugged = true;
            Vec::new()
        })
        .touch(25_000, move || {
            back.lock().unplugged = false;
            Vec::new()
        })
        .run(30_000);
    kept("osa_cable_unplugged", trace);
}

/// It asks the host to wait (XOFF), then no longer; then for longer than 5 s.
#[test]
fn osa_holds_the_line() {
    let board = osa(E4, 9600);
    let trace = Desk::with(board.chosen())
        .says(2000, [0x13])
        .asks(
            2500,
            engine_move(
                "rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq - 0 1",
                "e7e5",
                false,
            ),
        )
        .says(4000, [0x11])
        .says(6000, [0x13])
        .run(12_000);
    kept("osa_holds_the_line", trace);
}

// Whatever the board.

/// A kind that is not spoken: said once, never written to, held until it goes.
#[test]
fn a_board_not_supported_is_held() {
    let board = eboard(START);
    let trace = Desk::with(Device::new(BoardKind::Unidentified, silent))
        .says(500, "L:0")
        .lights(600, &["e2"])
        .unplugged(2000)
        .plugged(2500, &board.behind(EBOARD))
        .run(4000);
    kept("a_board_not_supported_is_held", trace);
}

/// A converter whose line cannot be set.
#[test]
fn a_line_that_cannot_be_set() {
    let device = Device {
        line: None,
        ..Device::usb(FT232, 9600, silent)
    };
    kept("a_line_that_cannot_be_set", Desk::with(device).run(5000));
}

/// One board after another on the same port: what was learnt of a kind serves that kind, the
/// lights asked for go to them all, and an engine's move to none but the one it was asked of.
#[test]
fn one_board_after_another() {
    let link = chesslink_board(START);
    let computer = osa(E4, 9600);
    let e5 = "rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq - 0 1";
    let chesslink = Device {
        kind: BoardKind::ChessLink,
        probe: &[],
        ..link.behind(CP210X)
    };
    let sentio_device = Device {
        kind: BoardKind::Certabo,
        probe: &[],
        ..Device::usb(CP210X, 38400, silent)
    };
    let trace = Desk::with(chesslink.shown(Shown::OddParity))
        .lights(500, &["e2", "e4"])
        .unplugged(1000)
        .asks(1100, engine_move(e5, "e7e5", false))
        .plugged(1200, &computer.chosen())
        .unplugged(4000)
        .plugged(4100, &sentio_device)
        .repeats(5000, 6000, &sentio(START))
        .unplugged(6500)
        .plugged(6600, &sentio_device)
        .repeats(7500, 8000, &sentio(E4))
        .run(9000);
    kept("one_board_after_another", trace);
}

#[test]
fn every_supported_kind_has_a_protocol() {
    for (kind, name) in [
        (BoardKind::EBoard, "e-board"),
        (BoardKind::Certabo, "Certabo board"),
        (BoardKind::Bauerino, "Tabutronic Bauerino"),
        (BoardKind::ChessLink, "Millennium ChessLink"),
        (BoardKind::SaitekOsa, "Saitek OSA"),
        (BoardKind::Chessnut, "Chessnut board"),
    ] {
        let protocol = protocol_for(kind).expect("a protocol");
        assert_eq!(protocol.name(), name);
        assert!(kind.supported());
    }
    assert!(protocol_for(BoardKind::Unidentified).is_none());
}
