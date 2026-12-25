//! Measures what FemtoChess keeps in memory, against the board's budget (32 MB of PSRAM,
//! 768 KB of internal SRAM). Exact sizes come from the data structures; peaks come from the
//! process (Linux: VmHWM, reset between phases).
//!
//! Usage: `cargo run --release -p femtochess-tools --bin femtochess-memory -- [FILE.safetensors]`
//!
//! Maia in int8 (#155) too: quantized at load from the f32 file, and read from its int8 file
//! (`FILE-int8.safetensors`, `femtochess-maia3 quantize`) when it is beside it.

use std::fs::File;
use std::io::BufReader;
use std::mem::size_of;

use femtochess_core::game::Game;
use femtochess_core::openings::{self, Openings};
use femtochess_core::session::{Session, Settings};
use femtochess_core::shakmaty::{Chess, Move, Position};
use femtochess_maia3::encode::{PLANES, SQUARES, encode};
use femtochess_maia3::model::{Int8, Model, Tensor};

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
    let args: Vec<String> = std::env::args().collect();
    if let [_, flag, name, path] = args.as_slice()
        && flag == "--phase"
    {
        return run_phase(name, path);
    }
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
        "    {:.2} MB of f32 in panels of {} (file {:.2} MB); on the board, panels of 6: {:.2} MB",
        model.weight_bytes() as f64 / MB,
        femtochess_nn::PANEL,
        file_size / MB,
        model.weight_bytes_with_panel(6) as f64 / MB
    );
    println!(
        "  Maia-3 workspace            {:8.1} KB",
        ws.bytes() as f64 / 1024.0
    );
    let int8 = Model::read_quantized(&mut BufReader::new(File::open(&path)?), Int8::ALL)?;
    let (mut weights, mut scales, mut floats) = (0, 0, 0);
    for (name, tensor) in int8.tensors() {
        match tensor {
            Tensor::I8(_, v) => weights += v.len(),
            Tensor::F32(_, v) if name.ends_with("_scale") => scales += 4 * v.len(),
            Tensor::F32(_, v) => floats += 4 * v.len(),
        }
    }
    println!(
        "  Maia-3 in int8: {:.2} MB in memory (panels of 16 outputs): weights {weights} bytes of int8, \
         their scales {scales} bytes, the f32 rest (biases, norms, embeddings) {floats} bytes",
        int8.weight_bytes() as f64 / MB,
    );
    println!(
        "  Maia-3 in int8, workspace   {:8.1} KB",
        int8.workspace().bytes() as f64 / 1024.0
    );
    drop(int8);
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
    let openings_path = openings_path();
    let openings_text = std::fs::read_to_string(&openings_path).ok();
    match &openings_text {
        Some(text) => {
            let (names, _) = Openings::from_tsv(text);
            println!(
                "  opening names ({}): {:6.1} KB here, {:6.1} KB with 32-bit pointers",
                names.len(),
                names.heap_bytes(8) as f64 / 1024.0,
                names.heap_bytes(4) as f64 / 1024.0
            );
        }
        None => println!("  opening names: {openings_path} missing (tools/installer/fill-card.py)"),
    }
    drop((model, ws));

    println!("\nPeaks (each phase in its own process, release build)");
    let exe = std::env::current_exe()?;
    for name in PHASES {
        let out = std::process::Command::new(&exe)
            .args(["--phase", name, &path])
            .output()?;
        print!("{}", String::from_utf8_lossy(&out.stdout));
    }
    Ok(())
}

/// The phases measured, each in a fresh process so that memory freed by an earlier one does
/// not hide its peak.
const PHASES: [&str; 8] = [
    "stream",
    "whole",
    "quantize",
    "stream-int8",
    "openings",
    "forward",
    "forward-int8",
    "session",
];

/// The int8 file beside an f32 one: `maia3-5m-int8.safetensors`.
fn int8_path(path: &str) -> String {
    path.strip_suffix(".safetensors").map_or_else(
        || format!("{path}-int8"),
        |p| format!("{p}-int8.safetensors"),
    )
}

/// Runs one phase and prints its line.
#[expect(clippy::too_many_lines, reason = "to be split by #292")]
fn run_phase(name: &str, path: &str) -> Result<(), Box<dyn std::error::Error>> {
    let history = 8;
    match name {
        "stream" => {
            let (base, _) = rss();
            phase("load 5M, streaming from the file", base, || {
                let model = Model::read_from(&mut BufReader::new(File::open(path).expect("file")))
                    .expect("weights");
                std::hint::black_box(&model);
            });
        }
        "whole" => {
            let (base, _) = rss();
            phase(
                "load 5M, whole file read first (never on the board)",
                base,
                || {
                    let bytes = std::fs::read(path).expect("file");
                    let model = Model::from_safetensors(&bytes).expect("weights");
                    std::hint::black_box(&model);
                },
            );
        }
        "quantize" => {
            let (base, _) = rss();
            phase("load 5M in int8, quantized while read", base, || {
                let model = Model::read_quantized(
                    &mut BufReader::new(File::open(path).expect("file")),
                    Int8::ALL,
                )
                .expect("weights");
                std::hint::black_box(&model);
            });
        }
        "stream-int8" => {
            let int8 = int8_path(path);
            if !std::path::Path::new(&int8).exists() {
                println!("  {int8} missing (femtochess-maia3 quantize)");
                return Ok(());
            }
            let (base, _) = rss();
            phase("load 5M's int8 file, streaming", base, || {
                let model = Model::read_from(&mut BufReader::new(File::open(&int8).expect("file")))
                    .expect("weights");
                std::hint::black_box(&model);
            });
        }
        "forward-int8" => {
            let model = Model::read_quantized(&mut BufReader::new(File::open(path)?), Int8::ALL)?;
            let (loaded, _) = rss();
            phase(
                "one forward pass in int8 (workspace + tokens)",
                loaded,
                || {
                    let mut ws = model.workspace();
                    let mut tokens = vec![0.0; SQUARES * PLANES * history];
                    encode(&[Chess::default()], history, &mut tokens);
                    model.forward(&tokens, 1500.0, 1500.0, &mut ws);
                    std::hint::black_box(&ws);
                },
            );
        }
        "openings" => {
            let text = std::fs::read_to_string(openings_path())?;
            let (base, _) = rss();
            phase("opening names, from the list's text", base, || {
                std::hint::black_box(Openings::from_tsv(&text));
            });
        }
        "forward" => {
            let model = Model::read_from(&mut BufReader::new(File::open(path)?))?;
            let (loaded, _) = rss();
            phase("one forward pass (workspace + tokens)", loaded, || {
                let mut ws = model.workspace();
                let mut tokens = vec![0.0; SQUARES * PLANES * history];
                encode(&[Chess::default()], history, &mut tokens);
                model.forward(&tokens, 1500.0, 1500.0, &mut ws);
                std::hint::black_box(&ws);
            });
        }
        "session" => {
            let (base, _) = rss();
            phase("a session playing 200 plies", base, || {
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
        }
        _ => return Err(format!("unknown phase {name}").into()),
    }
    Ok(())
}

fn openings_path() -> String {
    format!(
        "{}/.local/share/femtochess/sd/{}",
        std::env::var("HOME").unwrap_or_default(),
        openings::PATH
    )
}
