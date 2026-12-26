//! Maia-3 in int8 (#155): makes the int8 weights file, and measures how far the int8 network is
//! from the f32 one.
//!
//!     femtochess-maia3 quantize F32.safetensors OUT.safetensors [--parts LIST]
//!     femtochess-maia3 golden F32.safetensors GOLDEN.jsonl.gz [--parts LIST]... [--threads 4]
//!     femtochess-maia3 humans F32.safetensors PGN... [--parts LIST]... [--positions 20000]
//!         [--threads 4] [--seed 1]
//!
//! - `quantize`: the int8 weights file (`crates/maia3`'s `Model::write_safetensors`), the parts
//!   in `--parts` in int8 (by default `Int8::ALL`).
//! - `golden`: against the reference PyTorch network (f32), on the golden positions of
//!   `tools/maia3/golden/` (`tools/maia3/golden.py`): the f32 network (the floor), then each
//!   `--parts` variant quantized from the f32 file at load. Top-1 agreement, the policy's
//!   Kullback–Leibler divergence and total variation, the probability of PyTorch's top move,
//!   the value head's loss/draw/win probabilities; in all and by the side to move's Elo.
//! - `humans`: how often the network's most likely move is the move the human played, and the
//!   mean log-probability it gave that move, the f32 network against each int8 variant, by the
//!   mover's rating band; for each variant, the positions where only it (won) or only the f32
//!   network (lost) has the human's move on top. One position per game, from ply 10 on, the game's last eight
//!   positions in, the players' ratings for Elo. The PGN files: rapid and classical games from
//!   Lichess (`tools/otree/parquet_to_pgn.py` makes them).
//!
//! `--parts` names the int8 parts (`blocks,token,gab,attention,policy,policy-products,value`),
//! `all`, or `none` (the f32 network).

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, BufWriter, Write};
use std::ops::ControlFlow;
use std::time::Instant;

use femtochess_maia3::encode::{PLANES, SQUARES, encode, move_index};
use femtochess_maia3::model::{Int8, Model};
use femtochess_random::Xorshift64;
use pgn_reader::shakmaty::fen::Fen;
use pgn_reader::shakmaty::uci::UciMove;
use pgn_reader::shakmaty::{CastlingMode, Chess, Move, Position};
use pgn_reader::{RawTag, Reader, SanPlus, Visitor};

type Error = Box<dyn std::error::Error>;

const USAGE: &str = "usage: femtochess-maia3 quantize F32.safetensors OUT.safetensors [--parts LIST]
       femtochess-maia3 golden F32.safetensors GOLDEN.jsonl.gz [--parts LIST]... [--threads 4]
       femtochess-maia3 humans F32.safetensors PGN... [--parts LIST]... [--positions 20000] [--threads 4] [--seed 1]";

fn parts(list: &str) -> Result<Int8, Error> {
    match list {
        "all" => Ok(Int8::ALL),
        "none" => Ok(Int8::NONE),
        names => Int8::from_names(names).ok_or_else(|| format!("unknown parts `{names}`").into()),
    }
}

fn load(path: &str, int8: Int8) -> Result<Model, Error> {
    let mut file = BufReader::new(std::fs::File::open(path).map_err(|e| format!("{path}: {e}"))?);
    Ok(if int8.any() {
        Model::read_quantized(&mut file, int8)?
    } else {
        Model::read_from(&mut file)?
    })
}

/// The command line: positional arguments, the `--parts` variants, the other options.
struct Args {
    positional: Vec<String>,
    variants: Vec<Int8>,
    options: BTreeMap<String, String>,
}

fn args() -> Result<Args, Error> {
    let mut a = Args {
        positional: Vec::new(),
        variants: Vec::new(),
        options: BTreeMap::new(),
    };
    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        if let Some(name) = arg.strip_prefix("--") {
            let value = it.next().ok_or(USAGE)?;
            if name == "parts" {
                a.variants.push(parts(&value)?);
            } else {
                a.options.insert(name.to_string(), value);
            }
        } else {
            a.positional.push(arg);
        }
    }
    Ok(a)
}

impl Args {
    fn number(&self, name: &str, default: usize) -> Result<usize, Error> {
        self.options
            .get(name)
            .map_or(Ok(default), |v| v.parse().map_err(|_| USAGE.into()))
    }
}

fn main() -> Result<(), Error> {
    let a = args()?;
    match a.positional.first().map(String::as_str) {
        Some("quantize") => quantize(&a),
        Some("golden") => golden(&a),
        Some("humans") => humans(&a),
        _ => Err(USAGE.into()),
    }
}

fn quantize(a: &Args) -> Result<(), Error> {
    let [_, input, output] = a.positional.as_slice() else {
        return Err(USAGE.into());
    };
    let int8 = a.variants.first().copied().unwrap_or(Int8::ALL);
    let model = load(input, int8)?;
    let mut out = BufWriter::new(std::fs::File::create(output)?);
    model.write_safetensors(&mut out)?;
    out.flush()?;
    // Read back: the file gives the same network.
    let again = Model::read_from(&mut BufReader::new(std::fs::File::open(output)?))?;
    if again.tensors() != model.tensors() {
        return Err("the file read back differs".into());
    }
    println!(
        "{output}: {} bytes, int8 parts {}, weights in memory {} bytes",
        std::fs::metadata(output)?.len(),
        model.int8().to_names(),
        model.weight_bytes()
    );
    Ok(())
}

/// Probabilities from logits (f64 softmax).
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

/// Kullback–Leibler divergence of `q` from `p`, in nats.
fn kl(p: &[f64], q: &[f64]) -> f64 {
    p.iter()
        .zip(q)
        .filter(|(p, _)| **p > 0.0)
        .map(|(p, q)| p * (p / q.max(1e-300)).ln())
        .sum()
}

fn tv(p: &[f64], q: &[f64]) -> f64 {
    0.5 * p.iter().zip(q).map(|(p, q)| (p - q).abs()).sum::<f64>()
}

/// A network's policy over the legal moves (logits, in `moves`' order) and its loss, draw and
/// win logits.
fn evaluate(
    model: &Model,
    ws: &mut femtochess_maia3::Workspace,
    tokens: &mut [f32],
    window: &[Chess],
    self_elo: f32,
    oppo_elo: f32,
    moves: &[Move],
) -> (Vec<f64>, [f64; 3]) {
    let position = window
        .last()
        .expect("a window should hold the position to play");
    encode(window, model.config().history, tokens);
    model.forward(tokens, self_elo, oppo_elo, ws);
    let logits = moves
        .iter()
        .map(|&m| {
            f64::from(
                ws.policy[move_index(m, position.turn())
                    .expect("a legal move should have an index in the policy")],
            )
        })
        .collect();
    (logits, ws.value.map(f64::from))
}

/// Statistics against a reference policy and value.
#[derive(Clone, Default)]
struct Against {
    n: usize,
    top1: usize,
    kl: f64,
    kl_max: f64,
    tv: f64,
    tv_max: f64,
    /// The reference's top move: its probability by the reference, by the network.
    p_ref_top: f64,
    p_top: f64,
    p_top_err_max: f64,
    /// The loss/draw/win probabilities' largest difference.
    wdl_err: f64,
    wdl_err_max: f64,
    /// The largest difference of a policy logit.
    logit_err_max: f64,
}

impl Against {
    fn add(&mut self, reference: (&[f64], [f64; 3]), ours: (&[f64], [f64; 3])) {
        let (p_ref, p) = (softmax(reference.0), softmax(ours.0));
        let top_ref = argmax(&p_ref);
        self.n += 1;
        self.top1 += usize::from(argmax(&p) == top_ref);
        let d = kl(&p_ref, &p);
        self.kl += d;
        self.kl_max = self.kl_max.max(d);
        let t = tv(&p_ref, &p);
        self.tv += t;
        self.tv_max = self.tv_max.max(t);
        self.p_ref_top += p_ref[top_ref];
        self.p_top += p[top_ref];
        self.p_top_err_max = self.p_top_err_max.max((p_ref[top_ref] - p[top_ref]).abs());
        let (w_ref, w) = (softmax(&reference.1), softmax(&ours.1));
        let e = w_ref
            .iter()
            .zip(&w)
            .map(|(a, b)| (a - b).abs())
            .fold(0.0, f64::max);
        self.wdl_err += e;
        self.wdl_err_max = self.wdl_err_max.max(e);
        for (a, b) in reference.0.iter().zip(ours.0) {
            self.logit_err_max = self.logit_err_max.max((a - b).abs());
        }
    }

    fn merge(&mut self, o: &Against) {
        self.n += o.n;
        self.top1 += o.top1;
        self.kl += o.kl;
        self.kl_max = self.kl_max.max(o.kl_max);
        self.tv += o.tv;
        self.tv_max = self.tv_max.max(o.tv_max);
        self.p_ref_top += o.p_ref_top;
        self.p_top += o.p_top;
        self.p_top_err_max = self.p_top_err_max.max(o.p_top_err_max);
        self.wdl_err += o.wdl_err;
        self.wdl_err_max = self.wdl_err_max.max(o.wdl_err_max);
        self.logit_err_max = self.logit_err_max.max(o.logit_err_max);
    }

    fn row(&self, name: &str) -> String {
        let n = self.n.max(1) as f64;
        format!(
            "| {name} | {} | {:.1} % | {:.2e} | {:.2e} | {:.4} | {:.4} | {:.4} → {:.4} | {:.4} | {:.4} | {:.4} | {:.3} |",
            self.n,
            100.0 * self.top1 as f64 / n,
            self.kl / n,
            self.kl_max,
            self.tv / n,
            self.tv_max,
            self.p_ref_top / n,
            self.p_top / n,
            self.p_top_err_max,
            self.wdl_err / n,
            self.wdl_err_max,
            self.logit_err_max,
        )
    }
}

const AGAINST_HEADER: &str = "| | positions | top-1 | KL mean | KL max | TV mean | TV max | P(top) ref → ours | P(top) max diff | WDL diff mean | WDL diff max | logit diff max |\n|---|---|---|---|---|---|---|---|---|---|---|---|";

/// A golden position: the window, the ratings, the legal moves and PyTorch's logits.
struct Golden {
    window: Vec<Chess>,
    self_elo: f32,
    oppo_elo: f32,
    moves: Vec<Move>,
    logits: Vec<f64>,
    value: [f64; 3],
}

fn read_golden(path: &str) -> Result<Vec<Golden>, Error> {
    let file = std::fs::File::open(path).map_err(|e| format!("{path}: {e}"))?;
    let mut out = Vec::new();
    for line in BufReader::new(flate2::read::GzDecoder::new(file)).lines() {
        let v: serde_json::Value = serde_json::from_str(&line?)?;
        let window: Vec<Chess> = v["fens"]
            .as_array()
            .ok_or("fens")?
            .iter()
            .map(|f| {
                Ok(f.as_str()
                    .ok_or("fen")?
                    .parse::<Fen>()?
                    .into_position(CastlingMode::Standard)?)
            })
            .collect::<Result<_, Error>>()?;
        let position = window.last().ok_or("a position")?;
        let (mut moves, mut logits) = (Vec::new(), Vec::new());
        for (uci, logit) in v["moves"].as_object().ok_or("moves")? {
            moves.push(uci.parse::<UciMove>()?.to_move(position)?);
            logits.push(logit.as_f64().ok_or("logit")?);
        }
        let value = v["value"].as_array().ok_or("value")?;
        let num = |x: &serde_json::Value| x.as_f64().ok_or("number");
        out.push(Golden {
            self_elo: num(&v["self_elo"])? as f32,
            oppo_elo: num(&v["oppo_elo"])? as f32,
            value: [num(&value[0])?, num(&value[1])?, num(&value[2])?],
            window,
            moves,
            logits,
        });
    }
    Ok(out)
}

/// Runs `work` over `items` on `threads` threads, each with its own state from `start`, and
/// returns the states.
fn parallel<T: Sync, S: Send>(
    items: &[T],
    threads: usize,
    start: impl Fn() -> S + Sync,
    work: impl Fn(&mut S, &T) + Sync,
) -> Vec<S> {
    let chunk = items.len().div_ceil(threads.max(1)).max(1);
    std::thread::scope(|s| {
        let handles: Vec<_> = items
            .chunks(chunk)
            .map(|part| {
                let (start, work) = (&start, &work);
                s.spawn(move || {
                    let mut state = start();
                    for item in part {
                        work(&mut state, item);
                    }
                    state
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|h| h.join().expect("no thread should panic"))
            .collect()
    })
}

fn golden(a: &Args) -> Result<(), Error> {
    let [_, weights, golden_file] = a.positional.as_slice() else {
        return Err(USAGE.into());
    };
    let threads = a.number("threads", 4)?;
    let records = read_golden(golden_file)?;
    let mut variants = vec![Int8::NONE];
    variants.extend(a.variants.iter().copied().filter(Int8::any));
    println!("{golden_file}: {} positions\n", records.len());
    let mut by_elo_all: Vec<BTreeMap<u32, Against>> = Vec::new();
    for &int8 in &variants {
        let started = Instant::now();
        let model = load(weights, int8)?;
        let history = model.config().history;
        let states = parallel(
            &records,
            threads,
            || {
                (
                    model.workspace(),
                    vec![0.0; SQUARES * PLANES * history],
                    BTreeMap::<u32, Against>::new(),
                )
            },
            |(ws, tokens, by_elo), r| {
                let ours = evaluate(
                    &model, ws, tokens, &r.window, r.self_elo, r.oppo_elo, &r.moves,
                );
                by_elo
                    .entry(r.self_elo as u32)
                    .or_default()
                    .add((&r.logits, r.value), (&ours.0, ours.1));
            },
        );
        let mut by_elo = BTreeMap::<u32, Against>::new();
        for (_, _, part) in &states {
            for (elo, s) in part {
                by_elo.entry(*elo).or_default().merge(s);
            }
        }
        eprintln!(
            "{}: {:.1} s",
            name_of(int8),
            started.elapsed().as_secs_f32()
        );
        by_elo_all.push(by_elo);
    }
    println!("All positions, against PyTorch (f32)\n\n{AGAINST_HEADER}");
    for (int8, by_elo) in variants.iter().zip(&by_elo_all) {
        let mut all = Against::default();
        for s in by_elo.values() {
            all.merge(s);
        }
        println!("{}", all.row(&name_of(*int8)));
    }
    for (int8, by_elo) in variants.iter().zip(&by_elo_all) {
        println!(
            "\nBy the side to move's Elo: {}\n\n{AGAINST_HEADER}",
            name_of(*int8)
        );
        for (elo, s) in by_elo {
            println!("{}", s.row(&elo.to_string()));
        }
    }
    Ok(())
}

fn name_of(int8: Int8) -> String {
    if int8.any() {
        format!("int8 [{}]", int8.to_names())
    } else {
        "f32".to_string()
    }
}

/// A human's move: the game's last positions (the current one last), the ratings, the move.
struct Sample {
    window: Vec<Chess>,
    self_elo: u32,
    oppo_elo: u32,
    played: Move,
}

/// The rating bands, by the mover's rating: their lower bounds.
const BANDS: [u32; 9] = [0, 1000, 1200, 1400, 1600, 1800, 2000, 2200, 2400];

fn band(elo: u32) -> usize {
    BANDS.iter().rposition(|&low| elo >= low).unwrap_or(0)
}

fn band_name(i: usize) -> String {
    match (i, BANDS.get(i + 1)) {
        (0, Some(high)) => format!("< {high}"),
        (_, Some(high)) => format!("{}–{}", BANDS[i], high - 1),
        _ => format!("≥ {}", BANDS[i]),
    }
}

/// Picks one position per game, by rating band, until every band has its share.
struct Picker {
    quota: usize,
    taken: [usize; BANDS.len()],
    samples: Vec<Sample>,
    random: Xorshift64,
    games: usize,
}

impl Picker {
    fn full(&self) -> bool {
        self.taken.iter().all(|&t| t >= self.quota)
    }
}

#[derive(Default)]
struct Tags {
    white: Option<u32>,
    black: Option<u32>,
}

struct Game {
    white: u32,
    black: u32,
    positions: Vec<Chess>,
    moves: Vec<Move>,
}

/// From ply 10 on: the first moves are the openings', the same at every level.
const FIRST_PLY: usize = 10;

impl Visitor for Picker {
    type Tags = Tags;
    type Movetext = Game;
    type Output = ();

    fn begin_tags(&mut self) -> ControlFlow<(), Tags> {
        self.games += 1;
        ControlFlow::Continue(Tags::default())
    }

    fn tag(&mut self, tags: &mut Tags, name: &[u8], value: RawTag<'_>) -> ControlFlow<()> {
        let value = value.decode_utf8_lossy();
        match name {
            b"WhiteElo" => tags.white = value.trim().parse().ok(),
            b"BlackElo" => tags.black = value.trim().parse().ok(),
            b"FEN" | b"SetUp" | b"Variant" => tags.white = None,
            _ => {}
        }
        ControlFlow::Continue(())
    }

    fn begin_movetext(&mut self, tags: Tags) -> ControlFlow<(), Game> {
        match (tags.white, tags.black) {
            (Some(white), Some(black)) => ControlFlow::Continue(Game {
                white,
                black,
                positions: vec![Chess::default()],
                moves: Vec::new(),
            }),
            _ => ControlFlow::Break(()),
        }
    }

    fn san(&mut self, game: &mut Game, san_plus: SanPlus) -> ControlFlow<()> {
        let Some(position) = game.positions.last() else {
            return ControlFlow::Break(());
        };
        let Ok(m) = san_plus.san.to_move(position) else {
            return ControlFlow::Break(());
        };
        let mut next = position.clone();
        next.play_unchecked(m);
        game.moves.push(m);
        game.positions.push(next);
        ControlFlow::Continue(())
    }

    fn end_game(&mut self, game: Game) {
        if game.moves.len() <= FIRST_PLY || self.full() {
            return;
        }
        let ply = FIRST_PLY + (self.random.draw() % (game.moves.len() - FIRST_PLY) as u64) as usize;
        let white_moves = ply.is_multiple_of(2);
        let (mover, other) = if white_moves {
            (game.white, game.black)
        } else {
            (game.black, game.white)
        };
        let b = band(mover);
        if self.taken[b] >= self.quota {
            return;
        }
        self.taken[b] += 1;
        self.samples.push(Sample {
            window: game.positions[(ply + 1).saturating_sub(8)..=ply].to_vec(),
            self_elo: mover,
            oppo_elo: other,
            played: game.moves[ply],
        });
    }
}

/// Human move matching of one network in one band.
#[derive(Clone, Default)]
struct Matching {
    n: usize,
    top1: usize,
    log_p: f64,
    /// Against the f32 network: the same top move, the divergence; the human's move the top move
    /// of this network only (won), of the f32 one only (lost).
    agree: usize,
    kl: f64,
    kl_max: f64,
    won: usize,
    lost: usize,
}

impl Matching {
    /// A position where the network gives the moves these probabilities, `reference` being the
    /// f32 network's, and the human played the move number `played`.
    fn add(&mut self, p: &[f64], played: usize, reference: Option<&[f64]>) {
        let top = argmax(p);
        self.n += 1;
        self.top1 += usize::from(top == played);
        self.log_p += p[played].max(1e-300).ln();
        if let Some(reference) = reference {
            let f32_top = argmax(reference);
            self.agree += usize::from(f32_top == top);
            self.won += usize::from(top == played && f32_top != played);
            self.lost += usize::from(top != played && f32_top == played);
            let d = kl(reference, p);
            self.kl += d;
            self.kl_max = self.kl_max.max(d);
        }
    }

    fn merge(&mut self, o: &Matching) {
        self.n += o.n;
        self.top1 += o.top1;
        self.log_p += o.log_p;
        self.agree += o.agree;
        self.kl += o.kl;
        self.kl_max = self.kl_max.max(o.kl_max);
        self.won += o.won;
        self.lost += o.lost;
    }
}

/// The positions of the games of `pgns`, as many of each rating band.
fn pick(pgns: &[String], positions: usize, seed: u64) -> Result<Vec<Sample>, Error> {
    let mut picker = Picker {
        quota: positions.div_ceil(BANDS.len()),
        taken: [0; BANDS.len()],
        samples: Vec::new(),
        random: Xorshift64::after(seed),
        games: 0,
    };
    for pgn in pgns {
        let file = std::fs::File::open(pgn).map_err(|e| format!("{pgn}: {e}"))?;
        let mut reader = Reader::new(BufReader::new(file));
        while !picker.full() && reader.read_game(&mut picker)?.is_some() {}
        if picker.full() {
            break;
        }
    }
    eprintln!(
        "{} positions from {} games ({:?} by band)",
        picker.samples.len(),
        picker.games,
        picker.taken
    );
    Ok(picker.samples)
}

fn humans(a: &Args) -> Result<(), Error> {
    let [_, weights, pgns @ ..] = a.positional.as_slice() else {
        return Err(USAGE.into());
    };
    if pgns.is_empty() {
        return Err(USAGE.into());
    }
    let positions = a.number("positions", 20_000)?;
    let threads = a.number("threads", 4)?;
    let samples = pick(pgns, positions, a.number("seed", 1)? as u64 | 1)?;
    let mut variants = vec![Int8::NONE];
    variants.extend(a.variants.iter().copied().filter(Int8::any));
    let models: Vec<Model> = variants
        .iter()
        .map(|&int8| load(weights, int8))
        .collect::<Result<_, _>>()?;
    let history = models[0].config().history;
    let started = Instant::now();
    let states = parallel(
        &samples,
        threads,
        || {
            (
                models.iter().map(Model::workspace).collect::<Vec<_>>(),
                vec![0.0; SQUARES * PLANES * history],
                vec![vec![Matching::default(); BANDS.len()]; models.len()],
            )
        },
        |(workspaces, tokens, stats), s| {
            let position = s
                .window
                .last()
                .expect("a window should hold the position to play");
            let moves: Vec<Move> = position.legal_moves().into_iter().collect();
            let played = moves
                .iter()
                .position(|&m| m == s.played)
                .expect("the move played should be legal");
            let b = band(s.self_elo);
            let mut reference: Option<Vec<f64>> = None;
            for ((model, ws), stat) in models
                .iter()
                .zip(workspaces.iter_mut())
                .zip(stats.iter_mut())
            {
                let (logits, _) = evaluate(
                    model,
                    ws,
                    tokens,
                    &s.window,
                    s.self_elo as f32,
                    s.oppo_elo as f32,
                    &moves,
                );
                let p = softmax(&logits);
                stat[b].add(&p, played, reference.as_deref());
                reference.get_or_insert(p);
            }
        },
    );
    eprintln!("evaluated in {:.0} s", started.elapsed().as_secs_f32());
    let mut totals = vec![vec![Matching::default(); BANDS.len()]; models.len()];
    for (_, _, stats) in &states {
        for (t, s) in totals.iter_mut().zip(stats) {
            for (tb, sb) in t.iter_mut().zip(s) {
                tb.merge(sb);
            }
        }
    }
    let names: Vec<String> = variants.iter().map(|v| name_of(*v)).collect();
    print_matching(&names, &totals);
    Ok(())
}

/// The results' table, by the mover's rating: a column for each network of `names`, the f32 one
/// first.
fn print_matching(names: &[String], totals: &[Vec<Matching>]) {
    println!(
        "Human move matching: the human's move is the network's most likely move (top-1), its mean log-probability (log p)\n"
    );
    print!("| Mover's rating | positions |");
    for name in names {
        print!(" {name} top-1 | {name} log p |");
    }
    for name in &names[1..] {
        print!(
            " {name} same top as f32 | {name} KL from f32 mean | max | {name} top-1 won / lost |"
        );
    }
    println!();
    println!(
        "|---|---|{}{}",
        "---|---|".repeat(names.len()),
        "---|---|---|---|".repeat(names.len() - 1)
    );
    let mut all = vec![Matching::default(); names.len()];
    for b in 0..=BANDS.len() {
        let (label, rows): (String, Vec<Matching>) = if b < BANDS.len() {
            for (a, t) in all.iter_mut().zip(totals) {
                a.merge(&t[b]);
            }
            (band_name(b), totals.iter().map(|t| t[b].clone()).collect())
        } else {
            ("all".to_string(), all.clone())
        };
        let n = rows[0].n.max(1) as f64;
        print!("| {label} | {} |", rows[0].n);
        for m in &rows {
            print!(" {:.2} % | {:.4} |", 100.0 * m.top1 as f64 / n, m.log_p / n);
        }
        for m in &rows[1..] {
            print!(
                " {:.2} % | {:.2e} | {:.3} | {} / {} |",
                100.0 * m.agree as f64 / n,
                m.kl / n,
                m.kl_max,
                m.won,
                m.lost
            );
        }
        println!();
    }
}
