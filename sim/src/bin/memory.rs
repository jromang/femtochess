//! Measures what FemtoChess keeps in memory, against the board's budget (32 MB of PSRAM,
//! 768 KB of internal SRAM). Exact sizes come from the data structures; peaks come from the
//! process (Linux: VmHWM, reset between phases).
//!
//! Usage: `cargo run --release -p femtochess-sim --bin femtochess-memory -- [FILE.safetensors]`

use std::fs::File;
use std::io::BufReader;
use std::mem::size_of;

use femtochess_core::game::Game;
use femtochess_core::session::{Session, Settings};
use femtochess_core::shakmaty::{Chess, Move, Position};
use femtochess_maia3::encode::{PLANES, SQUARES, encode};
use femtochess_maia3::model::Model;

const MB: f64 = 1024.0 * 1024.0;

/// (resident, peak resident) in bytes, from /proc/self/status.
fn rss() -> (f64, f64) {
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    let field = |name: &str| {
        status
            .lines()
            .find(|l| l.starts_with(name))
            .and_then(|l| l.split_whitespace().nth(1))
            .and_then(|kb| kb.parse::<f64>().ok())
            .map_or(0.0, |kb| kb * 1024.0)
    };
    (field("VmRSS:"), field("VmHWM:"))
}

/// Resets the peak, so that the next phase's peak is its own.
fn reset_peak() {
    let _ = std::fs::write("/proc/self/clear_refs", "5");
}

fn phase(name: &str, before: f64, run: impl FnOnce()) {
    reset_peak();
    run();
    let (now, peak) = rss();
    println!(
        "  {name:<44} peak +{:6.2} MB   resident after +{:6.2} MB",
        (peak - before) / MB,
        (now - before) / MB
    );
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path = std::env::args().nth(1).unwrap_or_else(|| {
        let home = std::env::var("HOME").unwrap_or_default();
        format!("{home}/.cache/femtochess/maia3-5m.safetensors")
    });
    let file_size = std::fs::metadata(&path)?.len() as f64;
    println!("Exact sizes");

    let model = Model::read_from(&mut BufReader::new(File::open(&path)?))?;
    let history = model.config().history;
    let ws = model.workspace();
    println!("  Maia-3 weights ({path})");
    println!(
        "    {:.2} MB of f32 (file {:.2} MB)",
        model.weight_bytes() as f64 / MB,
        file_size / MB
    );
    println!(
        "  Maia-3 workspace            {:8.1} KB",
        ws.bytes() as f64 / 1024.0
    );
    println!(
        "  Maia-3 input tokens         {:8.1} KB",
        (SQUARES * PLANES * history * 4) as f64 / 1024.0
    );
    println!(
        "  one position (Chess)        {:8} bytes",
        size_of::<Chess>()
    );
    println!(
        "  one move (Move)             {:8} bytes",
        size_of::<Move>()
    );
    let mut game = Game::new();
    for _ in 0..50 {
        for uci in ["g1f3", "g8f6", "f3g1", "f6g8"] {
            let m = uci
                .parse::<femtochess_core::shakmaty::uci::UciMove>()?
                .to_move(game.current())?;
            game.play(m);
        }
    }
    let game_bytes = std::mem::size_of_val(game.positions()) + std::mem::size_of_val(game.moves());
    println!(
        "  a 200-ply game (positions + moves) {:4.1} KB",
        game_bytes as f64 / 1024.0
    );
    println!(
        "  session (without its game)  {:8} bytes",
        size_of::<Session>()
    );
    drop((model, ws));

    println!("\nPeaks (process, release build)");
    let (base, _) = rss();
    phase("load 5M, streaming from the file", base, || {
        let model = Model::read_from(&mut BufReader::new(File::open(&path).expect("file")))
            .expect("weights");
        std::hint::black_box(&model);
    });
    phase("load 5M, whole file read first (before)", base, || {
        let bytes = std::fs::read(&path).expect("file");
        let model = Model::from_safetensors(&bytes).expect("weights");
        std::hint::black_box(&model);
    });
    let model = Model::read_from(&mut BufReader::new(File::open(&path)?))?;
    let (loaded, _) = rss();
    phase("one forward pass (workspace + tokens)", loaded, || {
        let mut ws = model.workspace();
        let mut tokens = vec![0.0; SQUARES * PLANES * history];
        encode(&[Chess::default()], history, &mut tokens);
        model.forward(&tokens, 1500.0, 1500.0, &mut ws);
        std::hint::black_box(&ws);
    });
    phase("a session playing 200 plies", loaded, || {
        let mut session = Session::new(Settings::default());
        std::hint::black_box(&mut session);
        let mut g = Game::new();
        for _ in 0..50 {
            for uci in ["g1f3", "g8f6", "f3g1", "f6g8"] {
                let m = uci
                    .parse::<femtochess_core::shakmaty::uci::UciMove>()
                    .expect("uci")
                    .to_move(g.current())
                    .expect("legal");
                g.play(m);
            }
        }
        std::hint::black_box((&session, &g, g.current().board()));
    });
    Ok(())
}
