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
use std::path::PathBuf;

use femtochess_core::game::Game;
use femtochess_core::openings::{self, Openings};
use femtochess_core::session::{Session, Settings};
use femtochess_core::shakmaty::uci::UciMove;
use femtochess_core::shakmaty::{Chess, Move, Position};
use femtochess_maia3::encode::{PLANES, SQUARES, encode};
use femtochess_maia3::model::{Int8, Model, Tensor};
use femtochess_tools::default_card;

type Error = Box<dyn std::error::Error>;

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

fn phase(name: &str, before: f64, run: impl FnOnce() -> Result<(), Error>) -> Result<(), Error> {
    reset_peak();
    run()?;
    let (now, peak) = rss();
    println!(
        "  {name:<44} peak +{:6.2} MB   resident after +{:6.2} MB",
        (peak - before) / MB,
        (now - before) / MB
    );
    Ok(())
}

fn main() -> Result<(), Error> {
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
    let game = long_game()?;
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
        None => println!(
            "  opening names: {} missing (tools/installer/fill-card.py)",
            openings_path.display()
        ),
    }
    drop((model, ws));

    println!("\nPeaks (each phase in its own process, release build)");
    let exe = std::env::current_exe()?;
    for (name, _) in PHASES {
        let out = std::process::Command::new(&exe)
            .args(["--phase", name, &path])
            .output()?;
        print!("{}", String::from_utf8_lossy(&out.stdout));
    }
    Ok(())
}

/// The phases measured, each in a fresh process so that memory freed by an earlier one does
/// not hide its peak.
const PHASES: [(&str, Phase); 8] = [
    ("stream", load_streaming),
    ("whole", load_whole),
    ("quantize", load_quantizing),
    ("stream-int8", load_int8),
    ("openings", read_openings),
    ("forward", |path| {
        let what = "one forward pass (workspace + tokens)";
        forward(what, &Model::read_from(&mut reader(path)?)?)
    }),
    ("forward-int8", |path| {
        let what = "one forward pass in int8 (workspace + tokens)";
        forward(what, &Model::read_quantized(&mut reader(path)?, Int8::ALL)?)
    }),
    ("session", play_a_session),
];

/// Measures one phase on the weights at this path, and prints its line.
type Phase = fn(&str) -> Result<(), Error>;

fn run_phase(name: &str, path: &str) -> Result<(), Error> {
    let phase = PHASES.iter().find(|(known, _)| *known == name);
    let (_, measure) = phase.ok_or_else(|| format!("unknown phase {name}"))?;
    measure(path)
}

fn reader(path: &str) -> std::io::Result<BufReader<File>> {
    Ok(BufReader::new(File::open(path)?))
}

fn load_streaming(path: &str) -> Result<(), Error> {
    let (base, _) = rss();
    phase("load 5M, streaming from the file", base, || {
        std::hint::black_box(Model::read_from(&mut reader(path)?)?);
        Ok(())
    })
}

fn load_whole(path: &str) -> Result<(), Error> {
    let (base, _) = rss();
    let what = "load 5M, whole file read first (never on the board)";
    phase(what, base, || {
        let bytes = std::fs::read(path)?;
        std::hint::black_box(Model::from_safetensors(&bytes)?);
        Ok(())
    })
}

fn load_quantizing(path: &str) -> Result<(), Error> {
    let (base, _) = rss();
    phase("load 5M in int8, quantized while read", base, || {
        std::hint::black_box(Model::read_quantized(&mut reader(path)?, Int8::ALL)?);
        Ok(())
    })
}

/// The int8 file beside an f32 one: `maia3-5m-int8.safetensors`.
fn load_int8(path: &str) -> Result<(), Error> {
    let int8 = path.strip_suffix(".safetensors").map_or_else(
        || format!("{path}-int8"),
        |p| format!("{p}-int8.safetensors"),
    );
    if !std::path::Path::new(&int8).exists() {
        println!("  {int8} missing (femtochess-maia3 quantize)");
        return Ok(());
    }
    let (base, _) = rss();
    phase("load 5M's int8 file, streaming", base, || {
        std::hint::black_box(Model::read_from(&mut reader(&int8)?)?);
        Ok(())
    })
}

fn read_openings(_: &str) -> Result<(), Error> {
    let text = std::fs::read_to_string(openings_path())?;
    let (base, _) = rss();
    phase("opening names, from the list's text", base, || {
        std::hint::black_box(Openings::from_tsv(&text));
        Ok(())
    })
}

fn forward(what: &str, model: &Model) -> Result<(), Error> {
    let history = model.config().history;
    let (loaded, _) = rss();
    phase(what, loaded, || {
        let mut ws = model.workspace();
        let mut tokens = vec![0.0; SQUARES * PLANES * history];
        encode(&[Chess::default()], history, &mut tokens);
        model.forward(&tokens, 1500.0, 1500.0, &mut ws);
        std::hint::black_box(&ws);
        Ok(())
    })
}

fn play_a_session(_: &str) -> Result<(), Error> {
    let (base, _) = rss();
    phase("a session playing 200 plies", base, || {
        let mut session = Session::new(Settings::default());
        std::hint::black_box(&mut session);
        let game = long_game()?;
        std::hint::black_box((&session, &game, game.current().board()));
        Ok(())
    })
}

/// 200 plies: the knights out and back.
fn long_game() -> Result<Game, Error> {
    let mut game = Game::new();
    for _ in 0..50 {
        for uci in ["g1f3", "g8f6", "f3g1", "f6g8"] {
            let m = uci.parse::<UciMove>()?.to_move(game.current())?;
            game.play(m);
        }
    }
    Ok(game)
}

fn openings_path() -> PathBuf {
    default_card().join(openings::PATH)
}
