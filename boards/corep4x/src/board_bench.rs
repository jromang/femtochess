//! Development-only speed measurements on the physical board. Use the application's
//! core, stack, priority, JIT, LCD and radio. Report both clocks over USB in µs.

use std::{path::Path, sync::mpsc, time::Instant};

use femtochess_core::preferences::VINTAGE;
use femtochess_engines::{Engine, Limits};
use femtochess_gaia::{Gaia, NETWORK};
use femtochess_nn::Packed;
use femtochess_platform::{Files as _, ThreadClass, Threads};
use femtochess_retro as retro;
use femtochess_retro::rom::VerifiedSet;
use femtochess_ui::{BootData, DeviceWindow, slint::ComponentHandle};
use shakmaty::{Chess, Position, uci::UciMove};

use crate::{Error, SD, display::Display, ffi::bench, tasks::AppThreads};

#[path = "../../../crates/bench/examples/chess/workload.rs"]
mod chess;

/// The pinned GaiaChess bench, one FEN per line. No network or ROM is embedded.
const FENS: &str = include_str!(env!("FEMTOCHESS_GAIA_FENS"));

fn gaia() {
    let start = Instant::now();
    let mut engine = match Gaia::new(&Path::new(SD).join(NETWORK)) {
        Ok(engine) => engine,
        Err(e) => {
            println!("BOARDTEST ERROR Gaia {e}");
            return;
        }
    };
    println!("BOARDTEST LOADED Gaia {}", start.elapsed().as_micros());
    let positions: Vec<_> = FENS.lines().collect();
    for (depth, cases) in [(9, positions.as_slice()), (12, &positions[..1])] {
        for (i, fen) in cases.iter().enumerate() {
            let start = Instant::now();
            let result = engine.nodes_to_depth(fen, depth);
            let wall = start.elapsed().as_micros();
            match result {
                Some((best, nodes)) => println!("BOARDTEST GAIA {depth} {i} {best} {nodes} {wall}"),
                None => println!("BOARDTEST ERROR Gaia {depth} {i}"),
            }
        }
    }
}

/// The engine of `set`, with the program `rom` of those that have one on the card.
fn program(set: &str, rom: Option<&VerifiedSet>) -> Option<Box<dyn Engine>> {
    match set {
        "microchess" => Some(Box::new(retro::microchess::MicroChess::default())),
        "turochamp" => Some(Box::new(retro::turochamp::Turochamp::default())),
        _ => retro::machines::engine(rom?),
    }
}

/// Fresh game for each first move, as in tools/vintage/rv32. Load and unpack the archive
/// once, outside the measurements. The original boot, input and reply are timed separately.
fn vintage(set: &str) {
    let rom = match set {
        "microchess" | "turochamp" => None,
        _ => {
            let archive = retro::rom::archive_set(set);
            let card = femtochess_app::FolderFiles::new(SD.into());
            let rom = card
                .open(&format!("engines/retro/{archive}.zip"))
                .map_err(Error::from)
                .and_then(|mut zip| Ok(retro::rom::read_set(&mut zip, set)?));
            match rom {
                Ok(rom) => Some(rom),
                Err(e) => {
                    println!("BOARDTEST ERROR ROM {set}: {e}");
                    return;
                }
            }
        }
    };
    let openings = option_env!("FEMTOCHESS_BENCH_OPENINGS").unwrap_or("b1a3 g2g4");
    for played in openings.split_whitespace() {
        let start = Chess::default();
        let mut pos = start.clone();
        let mv = played
            .parse::<UciMove>()
            .expect("UCI")
            .to_move(&start)
            .expect("first move");
        pos.play_unchecked(mv);
        let history = [start, pos.clone()];
        println!("BOARDTEST BEGIN {set} {played}");
        let Some(mut engine) = program(set, rom.as_ref()) else {
            println!("BOARDTEST ERROR engine {set}");
            return;
        };
        if retro::machines::dos::depth_control() && set == "rex230" {
            engine.set_option("Level", "4");
        }
        let started = Instant::now();
        let reply = engine.go(&pos, &history, &Limits::default());
        let wall = started.elapsed().as_micros();
        match reply {
            Some(reply) if pos.is_legal(reply.best) => {
                let best = UciMove::from_standard(reply.best);
                println!("BOARDTEST END {set} {played} {best} {wall}");
                if option_env!("FEMTOCHESS_BENCH_REPLAY") == Some("1") {
                    // Same engine, same pre-reply snapshot, shared translations.
                    // Reverse the replay order for the second opening.
                    for first in [played == "g2g4", played != "g2g4"] {
                        let mode = if first { "first" } else { "warm" };
                        println!("P4REPLAY BEGIN {set} {played} {mode}");
                        let repeat = retro::rv32::replay(first, || {
                            engine.go(&pos, &history, &Limits::default())
                        });
                        let actual = repeat.map(|r| UciMove::from_standard(r.best));
                        if actual.as_ref() != Some(&best) {
                            println!("BOARDTEST ERROR replay {set} {played} {mode}");
                            return;
                        }
                        println!("P4REPLAY END {set} {played} {mode} {best}");
                    }
                }
            }
            _ => println!("BOARDTEST ERROR reply {set} {played}"),
        }
    }
    // Each comma-separated game names the set and White's moves. Black
    // must supply its own replies for the machine to follow the position.
    let games = option_env!("FEMTOCHESS_BENCH_LINE").unwrap_or_default();
    for line in games.split(',') {
        let mut moves = line.split_whitespace();
        if moves.next() == Some(set)
            && let Some(mut engine) = program(set, rom.as_ref())
        {
            let mut pos = Chess::default();
            let mut history = vec![pos.clone()];
            for (i, played) in moves.enumerate() {
                let Some(mv) = played
                    .parse::<UciMove>()
                    .ok()
                    .and_then(|m| m.to_move(&pos).ok())
                else {
                    println!("BOARDTEST ERROR illegal {set} {played}");
                    break;
                };
                pos.play_unchecked(mv);
                history.push(pos.clone());
                println!("BOARDTEST LINE {set} {} {played}", i + 1);
                let Some(reply) = engine
                    .go(&pos, &history, &Limits::default())
                    .filter(|r| pos.is_legal(r.best))
                else {
                    println!("BOARDTEST ERROR game {set} {played}");
                    break;
                };
                println!("BOARDTEST REPLY {}", UciMove::from_standard(reply.best));
                pos.play_unchecked(reply.best);
                history.push(pos.clone());
            }
        }
    }
}

pub(crate) fn run(display: &mut Display, window: &DeviceWindow) -> Result<(), Error> {
    let mut show = |label: String, fraction: f32| {
        window.set_boot(BootData {
            stage: 0,
            progress: fraction,
            label: label.into(),
        });
        display.refresh(window.window());
    };
    #[cfg(feature = "bench-waits")]
    retro::follow::install_clock(bench::cycles);
    println!("P4L2 {}", bench::l2_bytes());
    println!("P4V5PSRAM {}", cfg!(esp_idf_cache_l2_cache_256kb));
    println!("P4ENGINEPSRAM {}", cfg!(esp_idf_cache_l2_cache_256kb));
    retro::follow::install_counters(bench::cache_sample);
    let filter = option_env!("FEMTOCHESS_BENCH_SETS");
    if filter.is_none() || option_env!("FEMTOCHESS_BENCH_GAIA") == Some("1") {
        show("Benchmark · GaiaChess".into(), 0.0);
        AppThreads
            .spawn(ThreadClass::Gaia, Box::new(gaia))?
            .join()
            .map_err(|_| "Gaia failed")?;
    }
    let sets: Vec<_> = VINTAGE
        .iter()
        .copied()
        .filter(|s| filter.is_none_or(|f| f.split_whitespace().any(|name| name == *s)))
        .collect();
    let count = sets.len();
    let (tx, rx) = mpsc::channel();
    let thread = AppThreads.spawn(
        ThreadClass::Engine,
        Box::new(move || {
            if option_env!("FEMTOCHESS_BENCH_CHESS") == Some("1") {
                chess::run();
            }
            for (index, set) in sets.into_iter().enumerate() {
                if let Err(error) = tx.send((index, set)) {
                    println!("BOARDTEST ERROR progress {set}: {error}");
                    return;
                }
                crate::tasks::report("benchmark");
                if set == "feagv11" {
                    retro::jit68k::check_copy();
                    println!("P4COPY verified");
                }
                vintage(set);
            }
        }),
    )?;
    for (index, set) in rx {
        show(
            format!("Benchmark · {set} · {}/{count}", index + 1),
            index as f32 / count as f32,
        );
    }
    thread.join().map_err(|_| "vintage failed")?;
    println!("BOARDTEST FINISHED {count}");
    Ok(())
}

/// The blocked product of the network's layers: 64 tokens × 256 inputs × 256 outputs (#52).
/// It takes 1.3 s: not at a normal start.
pub(crate) fn time_matrix_product() {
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
    log::info!(
        "GEMM {rows}×{inputs}×{out}: {each:?} ({:.2} multiply-adds per cycle at 400 MHz)",
        macs / (each.as_secs_f64() * 400e6)
    );
}
