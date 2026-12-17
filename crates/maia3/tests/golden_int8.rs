//! Golden tests of the int8 network (#155): against the reference PyTorch implementation (f32),
//! on the golden positions of `golden.rs`, within tolerances taken from its measurements; the
//! int8 weights file against the quantization at load, and the results' determinism.
//!
//! Measured (`femtochess-maia3 golden`, every part in int8): Maia-3 5M, 97.9 % of PyTorch's top
//! moves, a mean Kullback–Leibler divergence of 9.5e-4 nats (at most 8.1e-3), a total variation
//! of at most 0.058, the loss/draw/win probabilities within 0.029; Maia-3 23M, 97.3 %, 1.2e-3
//! (1.2e-2), 0.073, 0.025. The tolerances leave about twice that. Without the f32 weights (see
//! `golden.rs`) the tests say so and pass. An int8 file `maia3-5m-int8.safetensors` beside them
//! (`femtochess-maia3 quantize`) is checked too.

use std::io::{BufRead, BufReader};
use std::path::PathBuf;

use femtochess_maia3::encode::{PLANES, SQUARES, encode, move_index};
use femtochess_maia3::model::{Int8, Model};
use shakmaty::fen::Fen;
use shakmaty::uci::UciMove;
use shakmaty::{CastlingMode, Chess, Move, Position};

/// Tolerances: the share of PyTorch's top moves kept, the mean and largest Kullback–Leibler
/// divergence (nats), the largest total variation, the largest difference of a loss, draw or
/// win probability.
struct Tolerance {
    top1: f64,
    kl_mean: f64,
    kl_max: f64,
    tv_max: f64,
    wdl_max: f64,
}

const TOLERANCE: Tolerance = Tolerance {
    top1: 0.96,
    kl_mean: 2e-3,
    kl_max: 0.03,
    tv_max: 0.12,
    wdl_max: 0.06,
};

struct Record {
    window: Vec<Chess>,
    self_elo: f32,
    oppo_elo: f32,
    moves: Vec<Move>,
    logits: Vec<f64>,
    value: [f64; 3],
}

fn dir() -> Option<PathBuf> {
    std::env::var_os("FEMTOCHESS_MAIA3_DIR")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache/femtochess")))
}

fn open(path: &std::path::Path) -> Option<BufReader<std::fs::File>> {
    match std::fs::File::open(path) {
        Ok(file) => Some(BufReader::new(file)),
        Err(_) => {
            eprintln!(
                "skipped: {} missing (convert it with tools/maia3/convert.py)",
                path.display()
            );
            None
        }
    }
}

fn records(name: &str) -> Vec<Record> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join(format!("../../tools/maia3/golden/{name}.jsonl.gz"));
    let file = std::fs::File::open(&path).expect("golden file");
    BufReader::new(flate2::read::GzDecoder::new(file))
        .lines()
        .map(|line| {
            let v: serde_json::Value = serde_json::from_str(&line.expect("line")).expect("json");
            let window: Vec<Chess> = v["fens"]
                .as_array()
                .expect("fens")
                .iter()
                .map(|f| {
                    f.as_str()
                        .expect("fen")
                        .parse::<Fen>()
                        .expect("valid fen")
                        .into_position(CastlingMode::Standard)
                        .expect("legal position")
                })
                .collect();
            let position = window.last().expect("a position");
            let (moves, logits) = v["moves"]
                .as_object()
                .expect("moves")
                .iter()
                .map(|(m, l)| {
                    let m = m
                        .parse::<UciMove>()
                        .expect("uci")
                        .to_move(position)
                        .expect("legal");
                    (m, l.as_f64().expect("logit"))
                })
                .unzip();
            let value = v["value"].as_array().expect("value");
            let f = |x: &serde_json::Value| x.as_f64().expect("number");
            Record {
                self_elo: f(&v["self_elo"]) as f32,
                oppo_elo: f(&v["oppo_elo"]) as f32,
                value: [f(&value[0]), f(&value[1]), f(&value[2])],
                window,
                moves,
                logits,
            }
        })
        .collect()
}

/// The network's raw outputs for a record: its policy logits over the legal moves, its loss,
/// draw and win logits.
fn outputs(model: &Model, records: &[Record]) -> Vec<(Vec<f32>, [f32; 3])> {
    let mut ws = model.workspace();
    let mut tokens = vec![0.0; SQUARES * PLANES * model.config().history];
    records
        .iter()
        .map(|r| {
            let position = r.window.last().expect("a position");
            encode(&r.window, model.config().history, &mut tokens);
            model.forward(&tokens, r.self_elo, r.oppo_elo, &mut ws);
            let logits = r
                .moves
                .iter()
                .map(|&m| ws.policy[move_index(m, position.turn()).expect("an index")])
                .collect();
            (logits, ws.value)
        })
        .collect()
}

/// [`outputs`] on `threads` threads.
fn outputs_on(model: &Model, records: &[Record], threads: usize) -> Vec<(Vec<f32>, [f32; 3])> {
    let chunk = records.len().div_ceil(threads);
    std::thread::scope(|s| {
        let handles: Vec<_> = records
            .chunks(chunk)
            .map(|part| s.spawn(|| outputs(model, part)))
            .collect();
        handles
            .into_iter()
            .flat_map(|h| h.join().expect("thread"))
            .collect()
    })
}

fn softmax(logits: &[f64]) -> Vec<f64> {
    let max = logits.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let exp: Vec<f64> = logits.iter().map(|l| (l - max).exp()).collect();
    let sum: f64 = exp.iter().sum();
    exp.iter().map(|e| e / sum).collect()
}

fn argmax(v: &[f64]) -> usize {
    (0..v.len())
        .max_by(|&a, &b| v[a].total_cmp(&v[b]))
        .unwrap_or(0)
}

fn golden(name: &str, min_positions: usize) {
    let Some(dir) = dir() else { return };
    let Some(mut file) = open(&dir.join(format!("{name}.safetensors"))) else {
        return;
    };
    let model = Model::read_quantized(&mut file, Int8::ALL).expect("valid weights");
    let records = records(name);
    assert!(records.len() >= min_positions);
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get().min(8));
    let ours = outputs_on(&model, &records, threads);

    let (mut top1, mut kl_sum, mut kl_max, mut tv_max, mut wdl_max) =
        (0, 0.0, 0.0f64, 0.0f64, 0.0f64);
    for (r, (logits, value)) in records.iter().zip(&ours) {
        let p_ref = softmax(&r.logits);
        let p = softmax(&logits.iter().map(|&l| f64::from(l)).collect::<Vec<_>>());
        top1 += usize::from(argmax(&p) == argmax(&p_ref));
        let kl: f64 = p_ref
            .iter()
            .zip(&p)
            .filter(|(a, _)| **a > 0.0)
            .map(|(a, b)| a * (a / b).ln())
            .sum();
        kl_sum += kl;
        kl_max = kl_max.max(kl);
        let tv = 0.5
            * p_ref
                .iter()
                .zip(&p)
                .map(|(a, b)| (a - b).abs())
                .sum::<f64>();
        tv_max = tv_max.max(tv);
        let (w_ref, w) = (softmax(&r.value), softmax(&value.map(f64::from)));
        for (a, b) in w_ref.iter().zip(&w) {
            wdl_max = wdl_max.max((a - b).abs());
        }
    }
    let n = records.len() as f64;
    let (top1, kl_mean) = (top1 as f64 / n, kl_sum / n);
    eprintln!(
        "{name} in int8: {} positions, top-1 {:.1} %, KL mean {kl_mean:.2e} max {kl_max:.2e}, TV max {tv_max:.4}, WDL max {wdl_max:.4}",
        records.len(),
        100.0 * top1
    );
    let t = TOLERANCE;
    assert!(top1 >= t.top1, "top-1 {top1}");
    assert!(kl_mean <= t.kl_mean, "mean KL {kl_mean}");
    assert!(kl_max <= t.kl_max, "largest KL {kl_max}");
    assert!(tv_max <= t.tv_max, "largest total variation {tv_max}");
    assert!(wdl_max <= t.wdl_max, "largest WDL difference {wdl_max}");

    // The same bit for bit on one thread, position after position in one workspace.
    let some = &records[..100];
    assert!(
        outputs(&model, some) == ours[..100],
        "the results depend on the threads"
    );

    // The int8 file made of it gives the same network, bit for bit.
    let mut file = Vec::new();
    model.write_safetensors(&mut file).expect("written");
    let again = Model::from_safetensors(&file).expect("read back");
    assert_eq!(again.int8(), Int8::ALL);
    assert!(again.tensors() == model.tensors());
    assert!(outputs(&again, &records[..20]) == ours[..20]);
    eprintln!("{name}: an int8 file of {} bytes", file.len());
    // So does the int8 file beside the weights, if there is one.
    if let Ok(on_disk) = std::fs::read(dir.join(format!("{name}-int8.safetensors"))) {
        let from_disk = Model::from_safetensors(&on_disk).expect("the int8 file");
        assert!(from_disk.tensors() == model.tensors());
        assert!(outputs(&from_disk, &records[..20]) == ours[..20]);
        eprintln!("{name}-int8.safetensors: the same network");
    }
}

#[test]
fn maia3_5m_in_int8_stays_close_to_pytorch() {
    golden("maia3-5m", 1000);
}

#[test]
fn maia3_23m_in_int8_stays_close_to_pytorch() {
    golden("maia3-23m", 300);
}
