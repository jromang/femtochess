//! The golden positions of `tools/maia3/golden/` (made by `tools/maia3/golden.py`), with what the
//! reference PyTorch implementation answers.

use std::io::{BufRead, BufReader};
use std::path::PathBuf;

use femtochess_test_support::position;
use shakmaty::uci::UciMove;
use shakmaty::{Chess, Move};

pub(crate) struct Record {
    /// The position, last, after those before it.
    pub(crate) window: Vec<Chess>,
    pub(crate) self_elo: f32,
    pub(crate) oppo_elo: f32,
    /// The logit of each legal move.
    pub(crate) moves: Vec<(Move, f64)>,
    /// The logits of a loss, a draw and a win.
    pub(crate) value: [f64; 3],
}

impl Record {
    pub(crate) fn position(&self) -> &Chess {
        self.window.last().expect("a position")
    }

    fn read(line: &str) -> Record {
        let v: serde_json::Value = serde_json::from_str(line).expect("json");
        let number = |x: &serde_json::Value| x.as_f64().expect("a number");
        let fens = v["fens"].as_array().expect("fens").iter();
        let mut record = Record {
            window: fens.map(|f| position(f.as_str().expect("a FEN"))).collect(),
            self_elo: number(&v["self_elo"]) as f32,
            oppo_elo: number(&v["oppo_elo"]) as f32,
            moves: Vec::new(),
            value: [0, 1, 2].map(|n| number(&v["value"][n])),
        };
        for (uci, logit) in v["moves"].as_object().expect("moves") {
            let uci: UciMove = uci.parse().expect("uci");
            let m = uci.to_move(record.position()).expect("legal");
            record.moves.push((m, number(logit)));
        }
        record
    }
}

/// The golden file of the network `name`.
pub(crate) fn records(name: &str) -> Vec<Record> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join(format!("../../tools/maia3/golden/{name}.jsonl.gz"));
    let file = std::fs::File::open(&path).expect("golden file");
    BufReader::new(flate2::read::GzDecoder::new(file))
        .lines()
        .map(|line| Record::read(&line.expect("a line")))
        .collect()
}

/// The weights of the network `name`, among the fetched data.
pub(crate) fn weights(name: &str) -> PathBuf {
    femtochess_test_support::data(&format!("engines/maia3/{name}.safetensors"))
}
