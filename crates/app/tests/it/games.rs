//! The games on the e-board: kept, saved, replayed, rated; a puzzle solved.

use femtochess_core::board::Orientation;
use femtochess_core::eboard::{BoardEvent, BoardRequest, Lost};
use femtochess_core::estimate::{self, Estimate};
use femtochess_core::exercise::{Exercise, Stage};
use femtochess_core::interrupted;
use femtochess_core::repertoire;
use femtochess_core::session::Phase;
use femtochess_core::shakmaty::{Board, Color, Position, Role, Square};
use femtochess_engines::provisional::Provisional;
use femtochess_platform::Store;
use femtochess_ui_model::{Command, View};

use crate::support::{Card, Device, Setup, SharedStore, TestClock};

/// Without a link to an e-board, the board is lost from the start, as one unplugged; the
/// provisional engine plays when the card has no Maia.
#[test]
fn a_device_without_an_eboard_link_starts_with_the_board_lost() {
    let card = Card::new("no-link");
    let mut device = Setup::without_board(&card).start();
    assert!(!device.session().board_lost());
    device.tick();
    assert!(device.session().board_lost());
    assert_eq!(device.opponent(), Provisional::NAME);
}

/// A move on the board keeps the game in the store; switched on again, the application offers
/// it, and saves the game it was playing as PGN on the card when it closes.
#[test]
fn the_game_in_progress_is_kept_and_offered_again() {
    let card = Card::new("kept");
    let store = SharedStore::default();
    let mut first = Setup::on(&card).store(&store).start();
    first.show(&Board::new());
    first.play("e2e4");
    first.until(|device| device.plies() == 1);
    assert!(store.get(interrupted::KEY).is_some(), "kept");
    first.close();
    assert_eq!(card.games().len(), 1);

    let second = Setup::on(&card).store(&store).start();
    let offer = second.session().interrupted_offer().expect("offered");
    assert_eq!(offer.game.ply_count(), 1);
}

/// Plays 1. e4 on a new application, then closes it: its game saved.
fn play_and_close(setup: Setup<'_>) {
    let mut device = setup.start();
    device.show(&Board::new());
    device.play("e2e4");
    device.until(|device| device.plies() == 1);
    device.close();
}

/// The games of two boots: two files, even saved within the same second (#160).
#[test]
fn two_games_never_share_a_file() {
    let card = Card::new("two-games");
    let store = SharedStore::default();
    play_and_close(Setup::on(&card).store(&store));
    play_and_close(Setup::on(&card).store(&store));
    assert_eq!(card.games().len(), 2);
}

/// A game saved by the board is found again in its list, and replayed on the board; closed in the
/// middle, the application saves nothing more, and keeps no game in progress.
#[test]
fn a_saved_game_is_listed_and_replayed() {
    let card = Card::new("replay");
    let mut store = SharedStore::default();
    play_and_close(Setup::on(&card).store(&store));
    // The game played is over for the store: the next application offers none.
    store.remove(interrupted::KEY).expect("forgotten");
    let mut device = Setup::on(&card).store(&store).play();
    device.touch(Command::OpenGames);
    let View::Games(list) = device.view() else {
        panic!("the games")
    };
    assert_eq!(list.items.len(), 1);
    device.touch(Command::PickGame(0));
    device.touch(Command::ReplayOnBoard);
    assert!(device.session().replaying());
    assert_eq!(device.board_lights().len(), 2, "e2 and e4 lit");
    device.play("e2e4");
    device.until(|device| device.session().phase() == Phase::Replayed);
    device.close();
    assert_eq!(card.games().len(), 1, "nothing saved of the replay");
    assert!(store.get(interrupted::KEY).is_none());
}

/// A game won against Maia counts in the player's rating, kept on the card; said to be a guest's
/// afterwards, it no longer does, and its file names them. The rating is read again at the next
/// start.
#[test]
fn the_players_rating_is_kept_and_a_guests_game_renamed() {
    let card = Card::new("rating");
    card.add_engines();
    let mut first = Setup::on(&card).play();
    while first.plies() < 10 {
        let mut after = first.session().game().current().clone();
        let m = match first.session().phase() {
            Phase::EngineMoveToPlay(m) => m,
            _ => after.legal_moves()[0],
        };
        after.play_unchecked(m);
        let plies = first.plies();
        first.show(after.board());
        first.until(|device| {
            device.plies() > plies && device.session().phase() != Phase::EngineThinking
        });
    }
    // White wins: the kings alone in the centre.
    let mut kings = Board::empty();
    kings.set_piece_at(Square::E4, Role::King.of(Color::White));
    kings.set_piece_at(Square::D5, Role::King.of(Color::Black));
    first.show(&kings);
    first.until(|device| matches!(device.session().phase(), Phase::Over(_)));
    let kept = || Estimate::from_toml(&card.text(estimate::PATH)).0;
    assert_eq!(kept().games, 1);
    assert!(card.game().contains("[White \"Player\"]"));
    first.touch(Command::WhoPlayed(true));
    assert_eq!(kept().games, 0);
    let game = card.game();
    assert!(game.contains("[White \"Guest\"]"), "{game}");
    assert!(game.contains("[BlackType \"program\"]"), "{game}");
    assert!(game.contains("[FemtoAids \"none\"]"), "{game}");
    first.touch(Command::WhoPlayed(false));
    assert!(card.game().contains("[White \"Player\"]"));
    let rating = kept();
    assert_eq!(rating.games, 1);
    drop(first);
    let second = Setup::on(&card).start();
    assert_eq!(second.ui().estimate(), &rating);
}

/// A puzzle of the card solved on the board: its lights, the progress kept on the card and read
/// again by the next application; no game saved.
#[test]
fn a_puzzle_is_solved_and_the_progress_kept() {
    let card = Card::new("puzzle");
    card.add_puzzle();
    let store = SharedStore::default();
    let mut first = Setup::on(&card).store(&store).play();
    first.touch(Command::OpenPuzzles);
    first.touch(Command::NextPuzzle);
    let solver = first.ui().puzzle().expect("a puzzle").clone();
    assert!(first.board_lights().len() > 4, "the squares to set up");
    first.show(&solver.expected());
    first.until(|device| device.ui().puzzle().is_some_and(|p| p.answer().is_some()));
    assert!(first.board_lights().is_empty());
    let mut after = solver.game().current().clone();
    let answer = first.ui().puzzle().and_then(Exercise::answer);
    after.play_unchecked(answer.expect("an answer"));
    first.show(after.board());
    first.until(|device| device.ui().puzzle_progress().is_some_and(|p| p.solved == 1));
    first.close();
    assert!(card.games().is_empty(), "no game");

    let second = Setup::on(&card).store(&store).start();
    assert_eq!(
        second.ui().puzzle_progress(),
        first.ui().puzzle_progress(),
        "kept"
    );
}

/// A line of the card's repertoire learnt on the board: the moves found, the replies played as
/// asked; known, it is kept on the card for the next application, and the game goes on from its
/// end.
#[test]
fn a_line_of_the_repertoire_is_learnt_and_played_on() {
    const FILE: &str = "Short.pgn";
    const KNOWN: Option<(Color, u32, u32)> = Some((Color::White, 1, 1));
    let card = Card::new("repertoire");
    card.add_engines();
    card.write(&format!("{}/{FILE}", repertoire::DIR), "1. e4 e5 2. Nf3 *");
    let mut device = Setup::on(&card).play();
    device.touch(Command::OpenOpenings);
    device.touch(Command::NextLine);
    device.until(|device| device.ui().opening_line().is_some());
    let place = |device: &Device| {
        let line = device.ui().opening_line().expect("a line");
        (line.game().ply_count(), line.stage())
    };
    while place(&device).1 != Stage::Solved {
        let line = device.ui().opening_line().expect("a line");
        let board = match line.answer() {
            Some(found) => {
                let mut after = line.game().current().clone();
                after.play_unchecked(found);
                after.board().clone()
            }
            None => line.expected(),
        };
        let before = place(&device);
        device.show(&board);
        device.until(|device| place(device) != before);
    }
    assert_eq!(device.ui().repertoires().of_file(FILE), KNOWN);
    device.touch(Command::PlayOn);
    assert!(device.ui().opening_line().is_none());
    assert_eq!(device.plies(), 3, "the line's moves");
    device.until(Device::engine_moved);

    let next = Setup::on(&card).start();
    assert_eq!(next.ui().repertoires().of_file(FILE), KNOWN);
}

/// A game is named and dated by the local time of the player's zone (Paris by default: 00:30 on
/// the 16th for 23:30 UTC on the 15th), with UTC's date and time as PGN's `UTCDate` and
/// `UTCTime`; without a time, numbered, its date unknown and no UTC tags.
#[test]
fn games_are_dated_in_the_local_time() {
    let card = Card::new("local-date");
    play_and_close(Setup::on(&card));
    let pgn = card.text("games/2026-12-16-003005.pgn");
    assert!(pgn.contains("[Date \"2026.12.16\"]"), "{pgn}");
    assert!(
        pgn.contains("[UTCDate \"2026.12.15\"]\n[UTCTime \"23:30:05\"]"),
        "{pgn}"
    );

    let mut unset = Setup::on(&card);
    unset.clock = TestClock::at(None);
    play_and_close(unset);
    let pgn = card.text("games/game-0001.pgn");
    assert!(pgn.contains("[Date \"????.??.??\"]"), "{pgn}");
    assert!(
        !pgn.contains("UTCDate") && !pgn.contains("UTCTime"),
        "{pgn}"
    );
}

/// Without a card, nothing is written where it would be.
#[test]
fn without_a_card_nothing_is_saved() {
    let card = Card::new("no-card");
    let mut without = Setup::on(&card);
    without.capabilities.card = false;
    play_and_close(without);
    assert!(card.files().is_empty(), "{:?}", card.files().keys());
}

/// The engine's move to play is lit on the board, from then to, in the board's numbering (here
/// the board turned round: the player has Black, the engine opens); once it stands on the board,
/// the lights go out (PicoChess's `light_squares_on_revelation` and `clear_light_on_revelation`).
#[test]
fn the_engines_move_is_lit_on_the_board() {
    let card = Card::new("lights");
    card.add_engines();
    let mut device = Setup::on(&card).start();
    let turned = Orientation::BlackBottom;
    device.show_from(&Board::new(), turned);
    device.until(Device::engine_moved);
    let Phase::EngineMoveToPlay(m) = device.session().phase() else {
        panic!("the engine's move to play");
    };
    let from = m.from().expect("no piece is dropped");
    let fields = vec![turned.field(from), turned.field(m.to())];
    assert_eq!(
        device.requests.try_iter().collect::<Vec<_>>(),
        [
            BoardRequest::Lights(fields.clone()),
            BoardRequest::EngineMove {
                mv: m,
                before: Box::new(femtochess_core::board::codes_from_board(
                    &Board::new(),
                    turned
                )),
                flip_opening: false,
            }
        ]
    );
    device.tick();
    assert_eq!(device.requests.try_iter().count(), 0, "asked once");
    assert_eq!(device.board_lights(), fields);
    // Played on the board: off.
    device.show_from(&device.session().expected_board(), turned);
    device.until(Device::players_turn);
    assert_eq!(
        device.requests.try_iter().collect::<Vec<_>>(),
        [BoardRequest::Lights(Vec::new())]
    );
}

/// The board's link comes back while the engine's move waits to be played: the board is asked
/// for its lights and for the move again, which it lost with the link.
#[test]
fn the_engines_move_is_asked_of_a_board_that_comes_back() {
    let card = Card::new("back");
    card.add_engines();
    let mut device = Setup::on(&card).play();
    device.play("e2e4");
    device.until(Device::engine_moved);
    let asked = |device: &Device| {
        let requests = device.requests.try_iter();
        requests
            .filter(|request| matches!(request, BoardRequest::EngineMove { .. }))
            .count()
    };
    assert_eq!(asked(&device), 1);
    device.send(BoardEvent::Disconnected(Lost::NoLink));
    device.tick();
    assert!(device.board_lights().is_empty());
    assert_eq!(asked(&device), 0);
    device.send(BoardEvent::Connected {
        trademark: "again".into(),
    });
    device.show(device.session().game().current().board());
    device.tick();
    assert_eq!(device.board_lights().len(), 2);
    assert_eq!(asked(&device), 1);
}
