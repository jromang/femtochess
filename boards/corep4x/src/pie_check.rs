//! The `pie-check` feature (#155): the board's int8 kernels ([`crate::pie`]: the panel product on
//! the PIE, a row's quantization and a panel's dequantization on the FPU) checked against
//! `femtochess_nn::int8`'s pure-Rust references on the board, bit for bit, and timed.
//!
//! - **[`kernels`]**, at the start, before the drivers (it needs nothing plugged in):
//!   - the panel product on random and extreme inputs (−128 and 127, all of either), every
//!     remainder of rows, of blocks of 16 inputs and (through `femtochess_nn`'s layers) of 16
//!     outputs, and two products long enough to saturate: every sum compared;
//!   - the quantization of rows of every length remainder, of values small and large, halves
//!     (the ties), zeros, values below 2⁻¹²⁶, infinities and NaNs: every byte and the scale;
//!   - the dequantization of panels of 1 to 16 outputs, of 1 to 64 rows, with extreme sums,
//!     scales and biases (zeros of both signs, values below 2⁻¹²⁶, overflows, NaNs): every
//!     output, and that nothing else is written.
//!
//!   The log says "PIE check: all equal", or the first difference (the case, where, both
//!   values). Then each kernel's cycles against the reference's, at Maia-3 5M's sizes (64 rows;
//!   32 to 512 inputs; each layer's panels) and at 1024 inputs, and the products of one forward
//!   pass from them.
//! - **[`maia`]**, after the bring-up, when the card holds Maia's int8 weights
//!   (`engines/maia3/maia3-5m-int8.safetensors`): whole forward passes, with the pure-Rust
//!   kernels then the board's, every logit compared bit for bit; each pass's time in all and by
//!   part (the segments between the network's products, `Model::forward_until`'s stops), and the
//!   kernels' share of each. If everything was equal, the board's kernels stay installed
//!   (`femtochess_nn::int8::install`): Maia in int8 (`maia3-5m-int8`) then runs them.
//!
//! Both run on a thread of their own on the second core, the engines', which the PIE pins them
//! to (the cycle counter is that core's), and joined: the boot waits for them.

use std::cell::{Cell, RefCell};
use std::fmt::Write as _;
use std::fs::File;
use std::io::BufReader;
use std::path::Path;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Instant;

use esp_idf_svc::hal::cpu::Core;
use femtochess_maia3::encode::{PLANES, SQUARES, encode};
use femtochess_maia3::model::{Model, Workspace};
use femtochess_nn::int8::{
    self, Activations, DequantizeKernel, Kernels, LANES, Lanes, PackedI8, PanelKernel,
    QuantizeKernel, Sums, dequantize_reference, panel_reference, quantize_row_reference,
};
use log::{error, info, warn};
use shakmaty::fen::Fen;
use shakmaty::{CastlingMode, Chess};

use crate::{pie, tasks};

/// Maia's int8 weights on the card.
const WEIGHTS: &str = "engines/maia3/maia3-5m-int8.safetensors";
/// The check's thread's stack (its buffers are on the heap): an engine's.
const STACK: usize = tasks::ENGINE_STACK;
/// The core's clock, for the times from its cycles.
const HZ: f64 = 400e6;

/// Runs `check` on a thread of its own on the second core, and waits for it.
fn on_second_core<T: Send + 'static>(
    name: &'static std::ffi::CStr,
    check: impl FnOnce() -> T + Send + 'static,
) -> Option<T> {
    let (tx, rx) = std::sync::mpsc::channel();
    let spawned = tasks::spawn(
        name,
        Core::Core1,
        1,
        STACK,
        Box::new(move || {
            let _ = tx.send(check());
        }),
    );
    match spawned {
        Ok(thread) => {
            let _ = thread.join();
            rx.recv().ok()
        }
        Err(e) => {
            error!("PIE check: no thread: {e}");
            None
        }
    }
}

/// The kernels' check and timing, before the drivers. Whether everything was equal.
pub fn kernels() -> bool {
    on_second_core(c"pie-check", || {
        let equal = check_kernels();
        time_products();
        time_scaling();
        equal
    })
    .unwrap_or(false)
}

/// Xorshift32: the cases' values, the same at every boot.
struct Random(u32);

impl Random {
    fn next(&mut self) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0
    }

    fn i8(&mut self) -> i8 {
        self.next() as i8
    }

    /// Uniform in [−1, 1).
    fn f32(&mut self) -> f32 {
        (self.next() >> 8) as f32 / (1 << 23) as f32 - 1.0
    }

    /// A scale or a bias: mostly ordinary, now and then an extreme one.
    fn scale(&mut self) -> f32 {
        match self.next() % 16 {
            0 => 0.0,
            1 => -0.0,
            2 => f32::from_bits(self.next() & 0x807f_ffff), // below 2⁻¹²⁶
            3 => 3e38 * self.f32(),                         // products overflow
            4 => f32::NAN,
            5 => f32::INFINITY,
            _ => self.f32() * 2.0,
        }
    }

    /// A sum: any `i32`, the extremes often.
    fn sum(&mut self) -> i32 {
        match self.next() % 8 {
            0 => i32::MIN,
            1 => i32::MAX,
            2 => 0,
            3 => (self.next() % 2001) as i32 - 1000,
            _ => self.next() as i32,
        }
    }
}

/// The values of a panel product's operands.
#[derive(Clone, Copy, Debug)]
enum Values {
    /// Any int8, −128 included.
    Random,
    /// −128 or 127, at random.
    Extremes,
    /// −128 everywhere: the largest positive products (2¹⁴).
    AllMin,
    /// 127 in the inputs, −128 in the weights: the largest negative products.
    MaxByMin,
}

impl Values {
    const ALL: [Values; 4] = [
        Values::Random,
        Values::Extremes,
        Values::AllMin,
        Values::MaxByMin,
    ];

    /// `n` blocks of values, the inputs' (`weights` false) or the weights'.
    fn lanes(self, n: usize, weights: bool, random: &mut Random) -> Vec<Lanes> {
        (0..n)
            .map(|_| {
                Lanes(std::array::from_fn(|_| match self {
                    Values::Random => random.i8(),
                    Values::Extremes => {
                        if random.next() & 1 == 0 {
                            -128
                        } else {
                            127
                        }
                    }
                    Values::AllMin => -128,
                    Values::MaxByMin if weights => -128,
                    Values::MaxByMin => 127,
                }))
            })
            .collect()
    }
}

/// The first index where two sequences differ, with both values.
fn first_difference<T: PartialEq + Copy>(
    board: impl IntoIterator<Item = T>,
    rust: impl IntoIterator<Item = T>,
) -> Option<(usize, T, T)> {
    board
        .into_iter()
        .zip(rust)
        .enumerate()
        .find(|(_, (a, b))| a != b)
        .map(|(i, (a, b))| (i, a, b))
}

/// The comparisons so far, and the first difference.
#[derive(Default)]
struct Tally {
    cases: usize,
    values: usize,
    first: Option<String>,
}

impl Tally {
    /// A case of `values` values compared, and where it differed if it did.
    fn record(&mut self, values: usize, case: impl FnOnce() -> String, difference: Option<String>) {
        self.cases += 1;
        self.values += values;
        if self.first.is_none()
            && let Some(difference) = difference
        {
            self.first = Some(format!("{}: {difference}", case()));
        }
    }

    /// `rows` rows of `x` by `panel`, on the PIE and in Rust, every sum compared.
    fn panel(&mut self, case: impl FnOnce() -> String, x: &[Lanes], panel: &[Lanes], rows: usize) {
        // Different values in both before: a sum the kernel does not write differs.
        let mut board = vec![Sums([0x5a5a_5a5a; LANES]); rows];
        let mut rust = vec![Sums([-0x5a5a_5a5b; LANES]); rows];
        pie::panel(x, panel, &mut board);
        panel_reference(x, panel, &mut rust);
        let difference = first_difference(
            board.iter().flat_map(|s| s.0),
            rust.iter().flat_map(|s| s.0),
        )
        .map(|(i, a, b)| format!("row {}, lane {}: PIE {a}, Rust {b}", i / LANES, i % LANES));
        self.record(rows * LANES, case, difference);
    }

    /// A row quantized by the board and in Rust: the scale and every byte (those after the
    /// values too, which neither may write).
    fn quantization(&mut self, case: impl FnOnce() -> String, x: &[f32]) {
        let lanes = x.len().div_ceil(LANES) + 1;
        let mut board = vec![Lanes([0x55; LANES]); lanes];
        let mut rust = board.clone();
        let board_scale = pie::quantize(x, &mut board);
        let rust_scale = quantize_row_reference(x, &mut rust);
        let difference = first_difference(
            board.iter().flat_map(|l| l.0),
            rust.iter().flat_map(|l| l.0),
        )
        .map(|(i, a, b)| {
            format!(
                "value {i} ({}): board {a}, Rust {b}",
                x.get(i).map_or(f32::NAN, |&v| v)
            )
        })
        .or_else(|| {
            (board_scale.to_bits() != rust_scale.to_bits())
                .then(|| format!("the scale: board {board_scale:e}, Rust {rust_scale:e}"))
        });
        self.record(x.len() + 1, case, difference);
    }

    /// A panel's sums dequantized by the board and in Rust, every output's bits, and the
    /// outputs between the rows (which neither may write).
    fn dequantization(
        &mut self,
        case: impl FnOnce() -> String,
        sums: &[Sums],
        scales: &[f32],
        row_scales: &[f32],
        bias: &[f32],
        stride: usize,
    ) {
        let len = (sums.len() - 1) * stride + scales.len() + LANES;
        let marker = f32::from_bits(0x7fc0_1234);
        let mut board = vec![marker; len];
        let mut rust = board.clone();
        pie::dequantize(sums, scales, row_scales, bias, &mut board, stride);
        dequantize_reference(sums, scales, row_scales, bias, &mut rust, stride);
        let difference = first_difference(
            board.iter().map(|v| v.to_bits()),
            rust.iter().map(|v| v.to_bits()),
        )
        .map(|(i, a, b)| {
            format!(
                "row {}, output {}: board {:e}, Rust {:e}",
                i / stride,
                i % stride,
                f32::from_bits(a),
                f32::from_bits(b)
            )
        });
        self.record(len, case, difference);
    }
}

/// Every case, bit for bit. Whether all were equal.
fn check_kernels() -> bool {
    let start = Instant::now();
    let mut tally = Tally::default();
    let mut random = Random(0x9e37_79b9);

    // The panel product as the kernel takes it: every remainder of rows (by 1, 4, 16, 64) and of
    // blocks (by 2, the hardware loop's pairs), each kind of values.
    for values in Values::ALL {
        for rows in [1, 2, 3, 4, 5, 7, 8, 16, 17, 63, 64, 65] {
            for blocks in [1, 2, 3, 4, 5, 6, 7, 16, 17, 32, 33, 64, 65] {
                let x = values.lanes(rows * blocks, false, &mut random);
                let panel = values.lanes(blocks * LANES, true, &mut random);
                tally.panel(
                    || format!("{values:?}, {rows} rows × {blocks} blocks of 16 inputs"),
                    &x,
                    &panel,
                    rows,
                );
            }
        }
    }

    // Through the network's layers: inputs and outputs padded to 16 (the padding's inputs and
    // outputs are zeros), every panel.
    for rows in [1, 3, 64] {
        for inputs in [1, 5, 15, 16, 17, 31, 33, 96, 352] {
            for out in [1, 15, 17, 47] {
                let x: Vec<i8> = (0..rows * inputs).map(|_| random.i8()).collect();
                let w: Vec<i8> = (0..out * inputs).map(|_| random.i8()).collect();
                let a = Activations::from_quantized(&x, rows, inputs, &vec![1.0; rows]);
                let layer = PackedI8::from_quantized(
                    out,
                    inputs,
                    |o, k| w[o * inputs + k],
                    vec![1.0; out],
                    None,
                );
                for p in 0..layer.panels() {
                    tally.panel(
                        || format!("a layer of {rows} rows × {inputs} inputs → {out}, panel {p}"),
                        a.lanes(),
                        layer.panel(p),
                        rows,
                    );
                }
            }
        }
    }

    // Saturation: 140 016 inputs (8751 blocks), beyond the 131 072 below which no sum can leave
    // the int32 range. Lane 0 goes down to −2³¹ then back up, lane 1 up to 2³¹ − 1 then down, the
    // other lanes at random: a sum that wrapped instead of saturating, or saturated only at the
    // end, would differ.
    for rows in [1, 2] {
        let blocks = 8751;
        let inputs = blocks * LANES;
        let up = 1000;
        let x: Vec<Lanes> = (0..rows * blocks).map(|_| Lanes([-128; LANES])).collect();
        let panel: Vec<Lanes> = (0..inputs)
            .map(|k| {
                let early = k < inputs - up;
                Lanes(std::array::from_fn(|c| match (c, early) {
                    (0, true) => 127,   // −16 256 a step: to −2³¹
                    (0, false) => -127, // then +16 256 a step
                    (1, true) => -128,  // +16 384 a step: to 2³¹ − 1
                    (1, false) => 1,    // then −128 a step
                    _ => random.i8(),
                }))
            })
            .collect();
        tally.panel(
            || format!("saturation, {rows} rows × {inputs} inputs"),
            &x,
            &panel,
            rows,
        );
    }

    // A row's quantization: every remainder of 4 (the kernel's groups) and of 16, each kind of
    // values.
    for n in [
        1, 2, 3, 4, 5, 7, 15, 16, 17, 31, 32, 33, 64, 96, 255, 256, 512, 1024,
    ] {
        let mut rows: Vec<(&str, Vec<f32>)> = [1e-3, 1.0, 37.5, 1e30]
            .into_iter()
            .map(|scale| ("uniform", (0..n).map(|_| random.f32() * scale).collect()))
            .collect();
        // 127 first: the inverse is exactly 1, and every half from −127 to 127 a tie.
        rows.push((
            "halves",
            (0..n)
                .map(|i| match i {
                    0 => 127.0,
                    _ => ((i % 509) as f32 - 254.0) * 0.5,
                })
                .collect(),
        ));
        rows.push((
            "zeros of both signs",
            (0..n)
                .map(|i| if i % 2 == 0 { 0.0 } else { -0.0 })
                .collect(),
        ));
        rows.push((
            "below 2⁻¹²⁶",
            (0..n)
                .map(|_| f32::from_bits(random.next() & 0x807f_ffff))
                .collect(),
        ));
        rows.push((
            "NaNs and infinities among others",
            (0..n)
                .map(|i| match i % 7 {
                    0 => f32::NAN,
                    3 => f32::INFINITY,
                    5 => f32::NEG_INFINITY,
                    _ => random.f32(),
                })
                .collect(),
        ));
        rows.push((
            "a NaN among others",
            (0..n)
                .map(|i| {
                    if i == n / 2 {
                        f32::NAN
                    } else {
                        random.f32() * 9.0
                    }
                })
                .collect(),
        ));
        rows.push((
            "near the largest f32",
            (0..n).map(|_| f32::MAX * random.f32()).collect(),
        ));
        for (kind, x) in rows {
            tally.quantization(|| format!("quantization of {n} values, {kind}"), &x);
        }
    }

    // A panel's dequantization: every width, rows back to back or apart.
    for width in 1..=LANES {
        for rows in [1, 2, 3, 64] {
            for stride in [width, width + 21] {
                let sums: Vec<Sums> = (0..rows)
                    .map(|_| Sums(std::array::from_fn(|_| random.sum())))
                    .collect();
                let scales: Vec<f32> = (0..width).map(|_| random.scale()).collect();
                let row_scales: Vec<f32> = (0..rows).map(|_| random.scale()).collect();
                let bias: Vec<f32> = (0..width).map(|_| random.scale()).collect();
                tally.dequantization(
                    || format!("dequantization of {rows} rows × {width} outputs, every {stride}"),
                    &sums,
                    &scales,
                    &row_scales,
                    &bias,
                    stride,
                );
            }
        }
    }

    let took = start.elapsed();
    match tally.first {
        None => {
            info!(
                "PIE check: all equal ({} cases, {} values, in {took:.1?})",
                tally.cases, tally.values
            );
            true
        }
        Some(first) => {
            error!(
                "PIE check: DIFFERENT, first in {first} ({} cases, {} values compared)",
                tally.cases, tally.values
            );
            false
        }
    }
}

/// A product of Maia-3 5M's: its rows, inputs and outputs, and how many a forward pass runs.
struct Shape {
    name: &'static str,
    rows: usize,
    inputs: usize,
    outputs: usize,
    per_pass: usize,
}

impl Shape {
    const fn new(
        name: &'static str,
        rows: usize,
        inputs: usize,
        outputs: usize,
        per_pass: usize,
    ) -> Shape {
        Shape {
            name,
            rows,
            inputs,
            outputs,
            per_pass,
        }
    }
}

/// Maia-3 5M's int8 products (8 blocks of 8 heads; `crates/maia3`), and one of 1024 inputs.
const SHAPES: &[Shape] = &[
    Shape::new("token projection: squares", 64, 96, 256, 1),
    Shape::new("token projection: Elo; value hidden", 1, 256, 256, 2),
    Shape::new("q, k, v, out; from, to", 64, 256, 256, 8 * 4 + 2),
    Shape::new("feed-forward 1", 64, 256, 512, 8),
    Shape::new("feed-forward 2", 64, 512, 256, 8),
    Shape::new("attention scores (a head)", 64, 32, 64, 8 * 8),
    Shape::new("attention values (a head)", 64, 64, 32, 8 * 8),
    Shape::new("attention bias: mean", 1, 256, 64, 8),
    Shape::new("attention bias: generator", 1, 64, 512, 8),
    Shape::new("attention bias: shared", 8, 64, 4096, 8),
    Shape::new("policy: from × to", 64, 256, 64, 1),
    Shape::new("value", 1, 256, 3, 1),
    Shape::new("1024 inputs (not in 5M)", 64, 1024, 256, 0),
];

/// The cycles of `kernel` over every panel of `layer` by `x`.
fn layer_cycles(kernel: PanelKernel, x: &Activations, layer: &PackedI8, sums: &mut [Sums]) -> u32 {
    let start = pie::cycles();
    for p in 0..layer.panels() {
        kernel(x.lanes(), layer.panel(p), &mut sums[..x.rows()]);
    }
    pie::cycles().wrapping_sub(start)
}

/// Logs a table, line by line.
fn log_table(table: &str) {
    for line in table.lines() {
        info!("{line}");
    }
}

/// Each shape's products timed, the PIE's (its first run, then the fastest of three) against
/// Rust's (one run): the cycle table, and the products of a pass.
fn time_products() {
    let mut random = Random(0x1234_5678);
    let mut table = String::from(
        "PIE check: cycles of each product (all its panels), at 400 MHz\n\
         | product | rows × inputs → outputs | panels | PIE first | PIE | MAC/cycle | Rust | MAC/cycle | speed-up |\n\
         |---|---|---|---|---|---|---|---|---|",
    );
    let (mut pie_pass, mut rust_pass) = (0.0, 0.0);
    for shape in SHAPES {
        let x: Vec<i8> = (0..shape.rows * shape.inputs)
            .map(|_| random.i8())
            .collect();
        let w: Vec<i8> = (0..shape.outputs * shape.inputs)
            .map(|_| random.i8())
            .collect();
        let x = Activations::from_quantized(&x, shape.rows, shape.inputs, &vec![1.0; shape.rows]);
        let layer = PackedI8::from_quantized(
            shape.outputs,
            shape.inputs,
            |o, k| w[o * shape.inputs + k],
            vec![1.0; shape.outputs],
            None,
        );
        let mut sums = vec![Sums::default(); shape.rows];
        let first = layer_cycles(pie::panel, &x, &layer, &mut sums);
        let pie_cycles = (0..3)
            .map(|_| layer_cycles(pie::panel, &x, &layer, &mut sums))
            .min()
            .unwrap_or(first);
        let rust_cycles = layer_cycles(panel_reference, &x, &layer, &mut sums);
        let macs = (shape.rows * shape.inputs * shape.outputs) as f64;
        let _ = write!(
            table,
            "\n| {} | {} × {} → {} | {} | {first} | {pie_cycles} | {:.2} | {rust_cycles} | {:.3} | {:.1}× |",
            shape.name,
            shape.rows,
            shape.inputs,
            shape.outputs,
            layer.panels(),
            macs / f64::from(pie_cycles),
            macs / f64::from(rust_cycles),
            f64::from(rust_cycles) / f64::from(pie_cycles),
        );
        pie_pass += shape.per_pass as f64 * f64::from(first);
        rust_pass += shape.per_pass as f64 * f64::from(rust_cycles);
    }
    let _ = write!(
        table,
        "\nThe products of a pass of Maia-3 5M from these (the PIE's first runs): PIE {:.1} ms, \
         Rust {:.0} ms, {:.0}×",
        pie_pass / HZ * 1e3,
        rust_pass / HZ * 1e3,
        rust_pass / pie_pass,
    );
    log_table(&table);
}

/// The quantization of `rows` rows of `cols` values and the dequantization of a layer of
/// `rows` × `outputs` timed, the board's kernels (the fastest of three) against Rust's.
fn time_scaling() {
    let mut random = Random(0x0bad_cafe);
    let mut table = String::from(
        "PIE check: cycles of the quantization and the dequantization, at 400 MHz\n\
         | work | values | board | a value | Rust | a value | speed-up |\n\
         |---|---|---|---|---|---|---|",
    );
    let best = |run: &mut dyn FnMut() -> u32| (0..3).map(|_| run()).min().unwrap_or(0);
    for (rows, cols) in [(64usize, 32usize), (64, 64), (64, 96), (64, 256), (64, 512)] {
        let x: Vec<f32> = (0..rows * cols).map(|_| random.f32() * 4.0).collect();
        let mut out = vec![Lanes::default(); cols.div_ceil(LANES)];
        let mut time = |kernel: QuantizeKernel| {
            best(&mut || {
                let start = pie::cycles();
                for row in x.chunks_exact(cols) {
                    kernel(row, &mut out);
                }
                pie::cycles().wrapping_sub(start)
            })
        };
        let (board, rust) = (time(pie::quantize), time(quantize_row_reference));
        let values = (rows * cols) as f64;
        let _ = write!(
            table,
            "\n| quantization, {rows} rows of {cols} | {} | {board} | {:.1} | {rust} | {:.1} | {:.1}× |",
            rows * cols,
            f64::from(board) / values,
            f64::from(rust) / values,
            f64::from(rust) / f64::from(board),
        );
    }
    for (rows, outputs) in [(64usize, 256usize), (64, 512), (8, 4096), (1, 256), (1, 3)] {
        let sums: Vec<Sums> = (0..rows)
            .map(|_| {
                Sums(std::array::from_fn(|_| {
                    (random.next() % 200_001) as i32 - 100_000
                }))
            })
            .collect();
        let scales: Vec<f32> = (0..outputs).map(|_| random.f32() * 1e-3).collect();
        let bias: Vec<f32> = (0..outputs).map(|_| random.f32()).collect();
        let row_scales: Vec<f32> = (0..rows).map(|_| random.f32() * 1e-2).collect();
        let mut y = vec![0.0; rows * outputs];
        let mut time = |kernel: DequantizeKernel| {
            best(&mut || {
                let start = pie::cycles();
                // A layer's panels, each with the same sums (as `PackedI8::apply` goes).
                for first in (0..outputs).step_by(LANES) {
                    let width = LANES.min(outputs - first);
                    kernel(
                        &sums,
                        &scales[first..first + width],
                        &row_scales,
                        &bias[first..first + width],
                        &mut y[first..],
                        outputs,
                    );
                }
                pie::cycles().wrapping_sub(start)
            })
        };
        let (board, rust) = (time(pie::dequantize), time(dequantize_reference));
        let values = (rows * outputs) as f64;
        let _ = write!(
            table,
            "\n| dequantization, {rows} rows × {outputs} outputs | {} | {board} | {:.1} | {rust} | {:.1} | {:.1}× |",
            rows * outputs,
            f64::from(board) / values,
            f64::from(rust) / values,
            f64::from(rust) / f64::from(board),
        );
    }
    log_table(&table);
}

/// What the timed kernels count.
#[derive(Clone, Copy)]
enum Work {
    Products,
    Quantization,
    Dequantization,
}

/// The cycles spent in the timed kernels, by [`Work`], wrapping (a segment of a pass is far
/// shorter than 2³² cycles: its count is the wrapping difference).
static IN_KERNELS: [AtomicU32; 3] = [AtomicU32::new(0), AtomicU32::new(0), AtomicU32::new(0)];

/// Adds the cycles since `start` to `work`'s.
fn count(work: Work, start: u32) {
    let took = pie::cycles().wrapping_sub(start);
    IN_KERNELS[work as usize].fetch_add(took, Ordering::Relaxed);
}

/// The board's kernels, or Rust's (`BOARD`), timed.
fn timed_panel<const BOARD: bool>(x: &[Lanes], panel: &[Lanes], sums: &mut [Sums]) {
    let start = pie::cycles();
    if BOARD {
        pie::panel(x, panel, sums);
    } else {
        panel_reference(x, panel, sums);
    }
    count(Work::Products, start);
}

fn timed_quantize<const BOARD: bool>(x: &[f32], row: &mut [Lanes]) -> f32 {
    let start = pie::cycles();
    let scale = if BOARD {
        pie::quantize(x, row)
    } else {
        quantize_row_reference(x, row)
    };
    count(Work::Quantization, start);
    scale
}

fn timed_dequantize<const BOARD: bool>(
    sums: &[Sums],
    scales: &[f32],
    row_scales: &[f32],
    bias: &[f32],
    y: &mut [f32],
    stride: usize,
) {
    let start = pie::cycles();
    if BOARD {
        pie::dequantize(sums, scales, row_scales, bias, y, stride);
    } else {
        dequantize_reference(sums, scales, row_scales, bias, y, stride);
    }
    count(Work::Dequantization, start);
}

/// The kernels of a timed pass: Rust's, or the board's.
const fn timed_kernels<const BOARD: bool>() -> Kernels {
    Kernels {
        panel: timed_panel::<BOARD>,
        quantize: timed_quantize::<BOARD>,
        dequantize: timed_dequantize::<BOARD>,
    }
}

/// The parts of a pass: the segments between `Model::forward_until`'s stops (one before each
/// block's attention bias, query, key, value, attention and feed-forward products), summed over
/// the blocks; the last, after the last stop.
const PARTS: [&str; 9] = [
    "token projection, Elo",
    "attention bias",
    "query",
    "key",
    "value",
    "attention (scores, softmax, values), output, norm",
    "feed-forward 1, GELU",
    "feed-forward 2, norm (7 blocks)",
    "last feed-forward 2, final norm, policy and value heads",
];

/// A pass's cycles, per part: in all, then in the kernels by [`Work`].
#[derive(Default)]
struct Timing {
    parts: [[u64; 4]; PARTS.len()],
}

impl Timing {
    /// The cycles of every part, in all (`column` 0) or in a kernel's work (1 to 3).
    fn total(&self, column: usize) -> u64 {
        self.parts.iter().map(|p| p[column]).sum()
    }
}

/// A forward pass of `model` on `tokens` with `kernels` installed, timed by part.
fn timed_pass(model: &Model, tokens: &[f32], ws: &mut Workspace, kernels: Kernels) -> Timing {
    int8::install(Some(kernels));
    let stops = Cell::new(0usize);
    let timing = RefCell::new(Timing::default());
    let in_kernels = || IN_KERNELS.each_ref().map(|c| c.load(Ordering::Relaxed));
    let last = Cell::new((pie::cycles(), in_kernels()));
    // Ends the segment that ran since the last stop, into part `part`.
    let segment = |part: usize| {
        let (now, kernels_now) = (pie::cycles(), in_kernels());
        let (then, kernels_then) = last.replace((now, kernels_now));
        let mut t = timing.borrow_mut();
        t.parts[part][0] += u64::from(now.wrapping_sub(then));
        for work in 0..3 {
            t.parts[part][1 + work] +=
                u64::from(kernels_now[work].wrapping_sub(kernels_then[work]));
        }
    };
    let stop = || {
        let n = stops.replace(stops.get() + 1);
        // Stop 0 ends the token projection; then, for block b, stops 7b + 1 … 7b + 6 end its
        // attention bias … feed-forward 1, and 7b + 7 (the next block's first stop) its
        // feed-forward 2.
        segment(if n == 0 { 0 } else { 1 + (n - 1) % 7 });
        false
    };
    model.forward_until(tokens, 1500.0, 1500.0, ws, &stop);
    segment(PARTS.len() - 1);
    int8::install(None);
    timing.into_inner()
}

/// Maia's forward passes, Rust's then the board's, after the bring-up (the card mounted).
/// Installs the board's kernels if they and the passes were equal (`kernels_equal`: [`kernels`]'s
/// verdict).
pub fn maia(card: &Path, kernels_equal: bool) {
    let path = card.join(WEIGHTS);
    let equal = if path.exists() {
        on_second_core(c"pie-check", move || check_maia(&path)).unwrap_or(false)
    } else {
        info!(
            "PIE check: no {} on the card: no pass of Maia",
            path.display()
        );
        true
    };
    if kernels_equal && equal {
        int8::install(Some(pie::KERNELS));
        info!("PIE check: the board's kernels installed: Maia in int8 (maia3-5m-int8) runs them");
    } else {
        warn!("PIE check: the board's kernels not installed: Maia in int8 runs the Rust ones");
    }
}

/// Runs `f` with every allocation in the PSRAM first, whatever its size, then puts ESP-IDF's
/// limit back (`CONFIG_SPIRAM_MALLOC_ALWAYSINTERNAL`, 1 KB: below it, `malloc` takes internal
/// RAM first).
///
/// Reading Maia's int8 file makes many small allocations: its header's tensors, then each
/// layer's scales, biases and norms. On the PC, at most 308 KB of blocks of 1 KB or less at once
/// while it is read, 93 KB of them kept with the network (201 KB and 42 KB for the f32 file). In
/// internal RAM, they took its last free blocks in esp-emu (232 KB was the largest before the
/// reading), and the SD card's SPI driver, which needs internal RAM for its DMA, failed to get
/// some: ESP-IDF v6.1's `spi_master` then copies from a null pointer (`uninstall_priv_desc`,
/// after `spicommon_dma_setup_priv_buffer` failed) and the core faults. In the PSRAM they cost
/// the internal RAM nothing.
fn in_psram<T>(f: impl FnOnce() -> T) -> T {
    // SAFETY: sets the size below which ESP-IDF's `malloc` tries the internal RAM first (a
    // global integer it reads at each allocation); every size is valid, and allocations still
    // fall back on the internal RAM when the PSRAM has no room.
    unsafe { esp_idf_svc::sys::heap_caps_malloc_extmem_enable(0) };
    let result = f();
    // SAFETY: as above, back to the configured limit.
    unsafe {
        esp_idf_svc::sys::heap_caps_malloc_extmem_enable(
            esp_idf_svc::sys::CONFIG_SPIRAM_MALLOC_ALWAYSINTERNAL as usize,
        );
    }
    result
}

/// The passes on two positions. Whether every logit was equal.
fn check_maia(path: &Path) -> bool {
    tasks::report("PIE check: before Maia");
    let loaded = Instant::now();
    let read = in_psram(|| {
        let model = File::open(path)
            .map_err(|e| e.to_string())
            .and_then(|f| Model::read_from(&mut BufReader::new(f)).map_err(|e| e.to_string()))?;
        let ws = model.workspace();
        Ok::<_, String>((model, ws))
    });
    let (model, mut ws) = match read {
        Ok(read) => read,
        Err(e) => {
            error!("PIE check: {}: {e}", path.display());
            return false;
        }
    };
    info!(
        "PIE check: Maia read in {:.1?}, int8 parts: {}",
        loaded.elapsed(),
        model.int8().to_names()
    );
    tasks::report("PIE check: Maia read, its workspace made");
    let history = model.config().history;
    let mut tokens = vec![0.0; SQUARES * PLANES * history];
    let positions = [
        "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1",
        "r1bqkb1r/pppp1ppp/2n2n2/4p3/2B1P3/5N2/PPPP1PPP/RNBQK2R w KQkq - 4 4",
    ];
    let mut all_equal = true;
    for fen in positions {
        let position: Chess = match fen.parse::<Fen>().map_err(|e| e.to_string()).and_then(|f| {
            f.into_position(CastlingMode::Standard)
                .map_err(|e| e.to_string())
        }) {
            Ok(position) => position,
            Err(e) => {
                error!("PIE check: {fen}: {e}");
                return false;
            }
        };
        encode(&[position], history, &mut tokens);
        let rust = timed_pass(&model, &tokens, &mut ws, timed_kernels::<false>());
        let (policy, value) = (ws.policy.clone(), ws.value);
        let board = timed_pass(&model, &tokens, &mut ws, timed_kernels::<true>());
        let difference = first_difference(
            ws.policy.iter().chain(&ws.value).map(|v| v.to_bits()),
            policy.iter().chain(&value).map(|v| v.to_bits()),
        );
        let ms = |cycles: u64| cycles as f64 / HZ * 1e3;
        match difference {
            None => info!(
                "PIE check: Maia on {fen}: all {} logits equal; Rust {:.0} ms, board {:.0} ms \
                 ({:.1}×)",
                policy.len() + 3,
                ms(rust.total(0)),
                ms(board.total(0)),
                rust.total(0) as f64 / board.total(0) as f64
            ),
            Some((i, a, b)) => {
                all_equal = false;
                let which = if i < policy.len() {
                    format!("policy logit {i}")
                } else {
                    format!("value logit {}", i - policy.len())
                };
                error!(
                    "PIE check: Maia on {fen}: DIFFERENT, first {which}: board {:e}, Rust {:e}",
                    f32::from_bits(a),
                    f32::from_bits(b)
                );
            }
        }
        let mut table = String::from(
            "| part, ms | Rust | products | quantization | dequantization | board | products | quantization | dequantization |\n\
             |---|---|---|---|---|---|---|---|---|",
        );
        let row = |t: &[u64; 4]| {
            format!(
                "{:.1} | {:.1} | {:.1} | {:.1}",
                ms(t[0]),
                ms(t[1]),
                ms(t[2]),
                ms(t[3])
            )
        };
        for (i, name) in PARTS.iter().enumerate() {
            let _ = write!(
                table,
                "\n| {name} | {} | {} |",
                row(&rust.parts[i]),
                row(&board.parts[i])
            );
        }
        let totals = |t: &Timing| [t.total(0), t.total(1), t.total(2), t.total(3)];
        let _ = write!(
            table,
            "\n| in all | {} | {} |",
            row(&totals(&rust)),
            row(&totals(&board))
        );
        log_table(&table);
    }
    all_equal
}
