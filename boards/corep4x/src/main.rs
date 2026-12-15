//! FemtoChess on the M5Stack CoreP4X: the first firmware (phase 0).
//!
//! No driver of the board yet (screen, e-board, SD card, sound, Wi-Fi: issues #46–#52); it runs
//! the logic crates as the device will, so that the image's size is the real one, draws the
//! start screen into memory and times it, and times the blocked matrix product for when the
//! board is there (#52). Files are looked for where the SD card will be mounted; without a card,
//! their loading fails and says so.

mod display;

use std::fs::File;
use std::io::BufReader;
use std::time::{Duration, Instant};

use femtochess_audio::voice::{self, Pack};
use femtochess_core::board::{Orientation, codes_from_board};
use femtochess_core::openings::{self, Openings};
use femtochess_core::pgn;
use femtochess_core::preferences::{Opponent, Preferences};
use femtochess_core::session::{Effect, Session, Settings};
use femtochess_core::shakmaty::Board;
use femtochess_eboard_proto::codec::Decoder;
use femtochess_engines::polyglot::Book;
use femtochess_engines::{Engine, Limits};
use femtochess_maia3::{Maia3, Model};
use femtochess_nn::Packed;
use femtochess_ui_model::{self as ui_model, Ui};
use log::{info, warn};

/// Where the SD card will be mounted.
const SD: &str = "/sdcard";

fn main() {
    esp_idf_svc::sys::link_patches();
    esp_idf_svc::log::EspLogger::initialize_default();
    info!("FemtoChess {} on the CoreP4X", env!("CARGO_PKG_VERSION"));

    if let Err(e) = display::show_start_screen() {
        warn!("the screen: {e}");
    }
    time_matrix_product();
    let effects = play_a_move();
    info!("a move on the board: {} effects", effects.len());
    load_from_card();
    info!("done");
}

/// The blocked product of the network's layers: 64 tokens × 256 inputs × 256 outputs.
fn time_matrix_product() {
    let (rows, inputs, out) = (64, 256, 256);
    let weights: Vec<f32> = (0..out * inputs).map(|i| (i % 7) as f32 * 0.01).collect();
    let layer = Packed::new(&weights, out, None);
    let x: Vec<f32> = (0..rows * inputs).map(|i| (i % 5) as f32 * 0.1).collect();
    let mut y = vec![0.0; rows * out];
    let start = Instant::now();
    let runs = 10;
    for _ in 0..runs {
        layer.apply(&x, &mut y);
    }
    let each = start.elapsed() / runs;
    let macs = (rows * inputs * out) as f64;
    info!(
        "GEMM {rows}×{inputs}×{out}: {each:?} ({:.2} multiply-adds per cycle at 400 MHz)",
        macs / (each.as_secs_f64() * 400e6)
    );
}

/// The session and the screens, as a game starts and the player moves.
fn play_a_move() -> Vec<Effect> {
    let mut session = Session::new(Settings::default());
    let ui = Ui::new(Preferences::default(), vec![Opponent::HumanLike], 1);
    let mut board = Board::new();
    session.on_board(
        &codes_from_board(&board, Orientation::WhiteBottom),
        Duration::ZERO,
    );
    if let Some(pawn) = board.remove_piece_at(femtochess_core::shakmaty::Square::E2) {
        board.set_piece_at(femtochess_core::shakmaty::Square::E4, pawn);
    }
    let effects = session.on_board(
        &codes_from_board(&board, Orientation::WhiteBottom),
        Duration::from_secs(1),
    );
    let view = ui_model::view(&session, &ui, "Maia", Duration::from_secs(1));
    info!("screen: {view:?}");
    let mut decoder = Decoder::new();
    info!("e-board messages: {:?}", decoder.feed(&[0x86, 0, 3]));
    info!(
        "{}",
        pgn::write(session.game(), &pgn::Tags::default(), None)
    );
    effects
}

/// Maia, Gaia, a voice, the opening names and a book, from the card.
fn load_from_card() {
    match File::open(format!("{SD}/engines/maia3/maia3-5m.safetensors")) {
        Ok(file) => match Model::read_from(&mut BufReader::new(file)) {
            Ok(model) => {
                info!("Maia-3: {} MB of weights", model.weight_bytes() / 1_000_000);
                let mut maia = Maia3::new(model, 1);
                maia.set_human_time(false);
                let start = Instant::now();
                let position = femtochess_core::shakmaty::Chess::default();
                let result = maia.go(
                    &position,
                    std::slice::from_ref(&position),
                    &Limits::default(),
                );
                info!("Maia-3 move: {result:?} in {:?}", start.elapsed());
            }
            Err(e) => warn!("Maia-3: {e}"),
        },
        Err(e) => warn!("no Maia-3 weights on the card: {e}"),
    }
    // Gaia, never in memory with Maia: its network from the card (the board's own, #82).
    let network = format!("{SD}/{}", femtochess_gaia::NETWORK);
    match femtochess_gaia::Gaia::new(std::path::Path::new(&network)) {
        Ok(mut gaia) => {
            let start = Instant::now();
            let position = femtochess_core::shakmaty::Chess::default();
            let limits = Limits {
                depth: Some(6),
                ..Limits::default()
            };
            let result = gaia.go(&position, std::slice::from_ref(&position), &limits);
            info!("Gaia move: {result:?} in {:?}", start.elapsed());
        }
        Err(e) => warn!("Gaia: {e}"),
    }
    let (sound, index) = voice::paths("en-m");
    match (
        File::open(format!("{SD}/{sound}")),
        std::fs::read_to_string(format!("{SD}/{index}")),
    ) {
        (Ok(file), Ok(index)) => match Pack::open(BufReader::new(file), &index) {
            Ok(mut pack) => {
                let start = Instant::now();
                let said = pack.sentence(&voice::sample(), 24_000);
                info!(
                    "a sentence: {:?} in {:?}",
                    said.map(|s| s.map(|s| s.len())),
                    start.elapsed()
                );
            }
            Err(e) => warn!("voice: {e}"),
        },
        _ => warn!("no voice on the card"),
    }
    match std::fs::read_to_string(format!("{SD}/{}", openings::PATH)) {
        Ok(text) => info!("opening names: {}", Openings::from_tsv(&text).0.len()),
        Err(e) => warn!("no opening names on the card: {e}"),
    }
    match File::open(format!("{SD}/books/engine/h-varied.bin")).map(Book::new) {
        Ok(Ok(mut book)) => {
            let position = femtochess_core::shakmaty::Chess::default();
            info!("book moves: {:?}", book.moves(&position).map(|m| m.len()));
        }
        _ => warn!("no book on the card"),
    }
    match femtochess_lichess::signin::Pkce::random() {
        Ok(pkce) => info!(
            "Lichess sign-in ready ({} characters)",
            pkce.challenge.len()
        ),
        Err(e) => warn!("no randomness: {e}"),
    }
}
