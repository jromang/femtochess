//! Development-only speed measurements on the physical board. Use the application's
//! core, stack, priority, JIT, LCD and radio. Report both clocks over USB in µs.

use std::{path::Path, sync::mpsc, time::Instant};

use femtochess_core::preferences::VINTAGE;
use femtochess_engines::Engine;
use femtochess_gaia::{Gaia, NETWORK};
use femtochess_nn::Packed;
use femtochess_platform::{ENGINE_THREAD, GAIA_THREAD, Threads};
use femtochess_retro as retro;
use femtochess_retro::rom::VerifiedSet;
use femtochess_ui::{BootData, DeviceWindow, slint::ComponentHandle};
use shakmaty::{Chess, Position, uci::UciMove};

use crate::{Error, SD, display::Display, ffi::bench, tasks::AppThreads};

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
            let path = Path::new(SD).join(format!("engines/retro/{archive}.zip"));
            let Some(rom) = std::fs::read(path)
                .ok()
                .and_then(|b| retro::rom::load_set(&b, set))
            else {
                println!("BOARDTEST ERROR ROM {set}");
                return;
            };
            Some(rom)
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
        let started = Instant::now();
        let reply = engine.go(&pos, &history, &Default::default());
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
                            engine.go(&pos, &history, &Default::default())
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
    // Keep an optional game separate from the two fresh-game timings.
    // Supply the set followed by White's moves. Black must always play
    // its own replies for the vintage machine to follow the position.
    if let Some(line) = option_env!("FEMTOCHESS_BENCH_LINE") {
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
                    .go(&pos, &history, &Default::default())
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
            .spawn(GAIA_THREAD, Box::new(gaia))?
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
        ENGINE_THREAD,
        Box::new(move || {
            for (index, set) in sets.into_iter().enumerate() {
                let _ = tx.send((index, set));
                crate::tasks::report("benchmark");
                use retro::jit68k::TraceMode::*;
                let modes = match option_env!("FEMTOCHESS_BENCH_TRACES") {
                    Some("1") => Some([Baseline, Layout, Inline, Grouped]),
                    Some("2") => Some([Baseline, Strict, Linear, InPlace]),
                    Some("3") => Some([Baseline, Chains, Dense, Combined]),
                    Some("4") => Some([Combined, Budget, Reuse, WideBudget]),
                    Some("5") => Some([Reuse, Pairs, Delayed, Fused]),
                    Some("6") => Some([Pairs, Mono, Multi, Fanout]),
                    Some("7") => Some([Multi, Split, Islands, Cluster]),
                    Some("8") => Some([Cluster, Sink, Narrow, Live]),
                    Some("9") => Some([Sink, Scan, Probe, Walk]),
                    Some("10") => Some([Walk, Extend, Copies, Flow]),
                    Some("11") => Some([Flow, Counted, LongBudget, LongCounted]),
                    Some("12") => Some([LongCounted, Packed, Paired, Vector]),
                    Some("13") => Some([LongCounted, Stream, Burst, CompactBurst]),
                    Some("14") => Some([Stream, Latency, Stagger, Ahead]),
                    Some("15") => Some([Latency, LateByte, ByteTest, LateTest]),
                    Some("16") => Some([Latency, RelBoard, RelStack, RelSet]),
                    _ => None,
                };
                if let Some(modes) = modes
                    && set == "feagv11"
                {
                    if modes.contains(&Vector)
                        || modes.contains(&Stream)
                        || modes.contains(&Latency)
                    {
                        for mode in &modes[1..] {
                            mode.select();
                            retro::jit68k::check_copy();
                        }
                        println!("P4COPY verified");
                    }
                    for mode in modes {
                        println!("BOARDTEST TRACE {mode:?}");
                        mode.select();
                        vintage(set);
                    }
                    retro::jit68k::TraceMode::DEFAULT.select();
                } else {
                    vintage(set);
                }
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
