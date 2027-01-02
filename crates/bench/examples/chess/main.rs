//! The same fixed workloads as the CoreP4X board benchmark.
//!
//! Run `cargo run --locked --release -p femtochess-bench --example chess` on the host.
//! For the board, set `FEMTOCHESS_BENCH_CHESS=1` and `FEMTOCHESS_BENCH_SETS=microchess`
//! when compiling the release with `board-bench`. Set `FEMTOCHESS_GAIA_FENS` to an
//! absolute path as for the vintage benchmarks. Leave `FEMTOCHESS_BENCH_GAIA` unset.
//! Each CHESSBENCH row gives the operation, trial, repetitions and total microseconds.
//! Compare medians on the same target. Each SAN repetition resolves the whole line.

mod workload;

fn main() {
    workload::run();
}
