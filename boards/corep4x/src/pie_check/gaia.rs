//! Gaia's part of the `pie-check` feature (#83): its P4-B kernels on the PIE
//! ([`crate::ffi::pie::GAIA_KERNELS`]) against gaiachess's references
//! (`femtochess_gaia::kernels::reference`), bit for bit, then timed; and, with its network on the
//! card, whole evaluations and searches to a fixed depth with and without them.
//!
//! - **[`check_kernels`], [`check_saturation`] and [`time_kernels`]**, at the start with Maia's,
//!   nothing plugged in:
//!   - the accumulators' rows (`add_sub`, `add_sub2`, `add_row`, `sub_row`) on sums of every
//!     kind within P4-B's reach (anywhere a result stays in the int16 range, what P4-B reaches:
//!     its biases and up to 64 rows of ±128, small ones), and sums whose results land on the
//!     int16 range's very ends, by rows of every kind (any int8, −128 and 127, all −128, all 127,
//!     zeros): every lane compared;
//!   - the pairwise product (`activate`) on sums of every kind (any int16, −32 768 and 32 767,
//!     small ones…), either side to move: every byte;
//!   - the head (`forward`) on the 8 heads of three networks (gaiachess's random one, as sparse as
//!     a trained one, and two with weights over their whole ranges and biases far beyond a trained
//!     network's, so that every clamp is reached), on activations from all 0 to all 127 at every
//!     density; and the hook's `output` (both, from the sums): every output compared;
//!   - then, apart from the verdict, the rows beyond P4-B's reach (sums anywhere in the int16
//!     range): the PIE saturates the results that leave it, where gaiachess's reference wraps; no
//!     P4-B sum goes there (`gaia_rows.S`), but the line tells whether the PIE does as the TRM
//!     says.
//!
//!   The widths are P4-B's, fixed (256 sums, 64 and 16 groups of 4 inputs): there are no
//!   remainders to try. The arrays are 16-byte aligned, as gaiachess's are under `embedded`, so
//!   that the PIE runs (a misaligned one runs the reference: counted, none expected). The log
//!   says "PIE check: Gaia's kernels: all equal", or the first difference. Then each kernel's
//!   cycles against the reference's.
//! - **[`run`]**, after the bring-up, with Gaia's network on the card
//!   (`femtochess_gaia::NETWORK`), on a thread like Gaia's (its stack in PSRAM): Gaia built; the
//!   evaluations of every position within two moves of [`POSITIONS`] (some 10 000), with the
//!   reference's kernels then the board's, every one compared, and their cycles an evaluation;
//!   then searches to depth [`DEPTH`] of four of them, their nodes and best moves compared, and
//!   their cycles a node. The board's kernels stay installed whatever the check says
//!   (`start.rs`).

use std::fmt::Write as _;
use std::path::Path;
use std::sync::atomic::Ordering;
use std::time::Instant;

use femtochess_gaia::kernels::{
    self as gaia, Color, L1_SIZE, NNUEParams, POSITIONS, STACKS, evaluations, reference,
};
use femtochess_gaia::{Gaia, NETWORK};
use femtochess_platform::{ThreadClass, Threads};
use femtochess_random::Xorshift32;
use log::{error, info};

use super::{HZ, Random, Tally, first_difference, log_table};
use crate::ffi::pie;
use crate::tasks;

/// The searches' depth: some thousands of nodes a position.
const DEPTH: u32 = 8;
/// The positions searched: the first four of [`POSITIONS`].
const SEARCHED: usize = 4;

/// Sixteen-byte aligned, as gaiachess's arrays are under `embedded`.
#[derive(Clone, Copy)]
#[repr(C, align(16))]
struct A16<T>(T);

/// Kinds of accumulator sums.
#[derive(Clone, Copy, Debug)]
enum Sums {
    /// Any int16: the pairwise product's inputs; beyond P4-B's reach for the rows.
    Any,
    /// Within ±32 384: no row kernel's result leaves the int16 range (a row moves a sum by 383 at
    /// most).
    Wide,
    /// What P4-B reaches: a bias and up to 64 rows of ±128 (a refresh's sums on the way).
    Reachable,
    /// −32 768 or 32 767: the pairwise product's ends.
    Ends,
    /// 0 to 300: the pairwise product's clamps at 0 and 255.
    Small,
}

impl Sums {
    /// Those of the pairwise product.
    const ALL: [Sums; 5] = [
        Sums::Any,
        Sums::Wide,
        Sums::Reachable,
        Sums::Ends,
        Sums::Small,
    ];
    /// Those of the rows, within P4-B's reach.
    const ROWS: [Sums; 3] = [Sums::Wide, Sums::Reachable, Sums::Small];

    fn make(self, random: &mut Random) -> A16<[i16; L1_SIZE]> {
        A16(std::array::from_fn(|_| {
            let r = random.next();
            match self {
                Sums::Any => r as i16,
                Sums::Wide => ((r % 64_769) as i32 - 32_384) as i16,
                Sums::Reachable => ((r % 16_769) as i32 - 8_384) as i16,
                Sums::Ends if r & 1 == 0 => i16::MIN,
                Sums::Ends => i16::MAX,
                Sums::Small => (r % 301) as i16,
            }
        }))
    }
}

/// Sums that a row's move `d` (each lane's) takes to an end of the int16 range: to 32 767 for a
/// move up (or none), to −32 768 for a move down.
fn to_the_ends(d: &[i16; L1_SIZE]) -> A16<[i16; L1_SIZE]> {
    A16(std::array::from_fn(|i| {
        if d[i] >= 0 {
            i16::MAX - d[i]
        } else {
            i16::MIN - d[i]
        }
    }))
}

/// Kinds of rows of the feature transformer.
#[derive(Clone, Copy, Debug)]
enum Rows {
    Random,
    Extremes,
    AllMin,
    AllMax,
    Zeros,
}

impl Rows {
    const ALL: [Rows; 5] = [
        Rows::Random,
        Rows::Extremes,
        Rows::AllMin,
        Rows::AllMax,
        Rows::Zeros,
    ];

    fn make(self, random: &mut Random) -> A16<[i8; L1_SIZE]> {
        A16(std::array::from_fn(|_| match self {
            Rows::Random => random.i8(),
            Rows::Extremes if random.next() & 1 == 0 => -128,
            Rows::Extremes => 127,
            Rows::AllMin => -128,
            Rows::AllMax => 127,
            Rows::Zeros => 0,
        }))
    }
}

/// The lanes of two results compared: where they differ first.
fn lanes<T: PartialEq + Copy + std::fmt::Display>(board: &[T], rust: &[T]) -> Option<String> {
    first_difference(board.iter().copied(), rust.iter().copied())
        .map(|(i, a, b)| format!("lane {i}: PIE {a}, Rust {b}"))
}

/// A network whose head's weights span their whole ranges, its biases far beyond a trained
/// network's (gaiachess's AVX2 test's): every clamp of the head is reached; L1's and L2's sums stay
/// within the int32 range, as a P4-B head's always do (`gaia_head.S`). Its feature transformer is
/// all zeros (unused here).
fn extreme_params(random: &mut Random) -> Box<NNUEParams> {
    let mut p = NNUEParams::zeroed_box();
    let mut wide = |range: u32| (random.next() % (2 * range + 1)) as i32 - range as i32;
    for stack in 0..STACKS {
        p.l1_weights[stack]
            .iter_mut()
            .flatten()
            .for_each(|w| *w = wide(128) as i8);
        p.l2_weights[stack]
            .iter_mut()
            .flatten()
            .for_each(|w| *w = wide(128) as i8);
        p.l3_weights_a[stack]
            .iter_mut()
            .for_each(|w| *w = wide(128) as i8);
        p.l1_biases[stack]
            .iter_mut()
            .for_each(|b| *b = wide(1 << 20));
        p.l2_biases[stack]
            .iter_mut()
            .for_each(|b| *b = wide(1 << 17));
        p.l3_weights_h[stack]
            .iter_mut()
            .for_each(|w| *w = wide(1 << 16));
        p.l3_biases[stack] = wide(1 << 20);
    }
    p
}

/// Activations for the head: from all 0 to all 127, `round` choosing the density and the top.
fn activations(round: usize, random: &mut Random) -> A16<[u8; L1_SIZE]> {
    match round {
        0 => A16([0; L1_SIZE]),
        1 => A16([127; L1_SIZE]),
        _ => {
            let every = [1, 2, 5, 20, 100][round % 5];
            let top = [1, 8, 40, 127][round / 5 % 4];
            A16(std::array::from_fn(|_| {
                if random.next().is_multiple_of(every) {
                    (random.next() % (top + 1)) as u8
                } else {
                    0
                }
            }))
        }
    }
}

fn check_rows(tally: &mut Tally, random: &mut Random) {
    // The rows: every kind of sums by every kind of rows, a few times each.
    for sums in Sums::ROWS {
        for rows in Rows::ALL {
            for round in 0..4 {
                let src = sums.make(random);
                let (a, s0, s1) = (
                    rows.make(random),
                    Rows::ALL[round % 5].make(random),
                    rows.make(random),
                );
                let case = |kernel: &'static str| {
                    move || format!("{kernel}, {sums:?} sums, {rows:?} rows")
                };
                let (mut board, mut rust) = (A16([0x5a5a; L1_SIZE]), A16([-0x5a5b; L1_SIZE]));
                pie::gaia_add_sub(&mut board.0, &src.0, &a.0, &s0.0);
                reference::add_sub(&mut rust.0, &src.0, &a.0, &s0.0);
                tally.record(L1_SIZE, case("add_sub"), lanes(&board.0, &rust.0));
                pie::gaia_add_sub2(&mut board.0, &src.0, &a.0, &s0.0, &s1.0);
                reference::add_sub2(&mut rust.0, &src.0, &a.0, &s0.0, &s1.0);
                tally.record(L1_SIZE, case("add_sub2"), lanes(&board.0, &rust.0));
                let (mut board, mut rust) = (src, src);
                pie::gaia_add_row(&mut board.0, &a.0);
                reference::add_row(&mut rust.0, &a.0);
                tally.record(L1_SIZE, case("add_row"), lanes(&board.0, &rust.0));
                pie::gaia_sub_row(&mut board.0, &s0.0);
                reference::sub_row(&mut rust.0, &s0.0);
                tally.record(L1_SIZE, case("sub_row"), lanes(&board.0, &rust.0));
            }
        }
    }

    // The rows to the very ends of the int16 range: each lane's result 32 767 or −32 768.
    for rows in Rows::ALL {
        for round in 0..4 {
            let (a, s0, s1) = (
                rows.make(random),
                Rows::ALL[(round + 1) % 5].make(random),
                rows.make(random),
            );
            let case =
                |kernel: &'static str| move || format!("{kernel} to the ends, {rows:?} rows");
            let mut board = A16([0x5a5a; L1_SIZE]);
            let mut rust = A16([-0x5a5b; L1_SIZE]);
            let src = to_the_ends(&std::array::from_fn(|i| {
                i16::from(a.0[i]) - i16::from(s0.0[i])
            }));
            pie::gaia_add_sub(&mut board.0, &src.0, &a.0, &s0.0);
            reference::add_sub(&mut rust.0, &src.0, &a.0, &s0.0);
            tally.record(L1_SIZE, case("add_sub"), lanes(&board.0, &rust.0));
            let src = to_the_ends(&std::array::from_fn(|i| {
                i16::from(a.0[i]) - i16::from(s0.0[i]) - i16::from(s1.0[i])
            }));
            pie::gaia_add_sub2(&mut board.0, &src.0, &a.0, &s0.0, &s1.0);
            reference::add_sub2(&mut rust.0, &src.0, &a.0, &s0.0, &s1.0);
            tally.record(L1_SIZE, case("add_sub2"), lanes(&board.0, &rust.0));
            let (mut board, mut rust) = (to_the_ends(&a.0.map(i16::from)), A16([0; L1_SIZE]));
            rust.0 = board.0;
            pie::gaia_add_row(&mut board.0, &a.0);
            reference::add_row(&mut rust.0, &a.0);
            tally.record(L1_SIZE, case("add_row"), lanes(&board.0, &rust.0));
            let (mut board, mut rust) =
                (to_the_ends(&s0.0.map(|x| -i16::from(x))), A16([0; L1_SIZE]));
            rust.0 = board.0;
            pie::gaia_sub_row(&mut board.0, &s0.0);
            reference::sub_row(&mut rust.0, &s0.0);
            tally.record(L1_SIZE, case("sub_row"), lanes(&board.0, &rust.0));
        }
    }
}

/// Every case, bit for bit. Whether all were equal.
pub(super) fn check_kernels() -> bool {
    let start = Instant::now();
    let fell_back = pie::GAIA_FALLBACKS.load(Ordering::Relaxed);
    let mut tally = Tally::default();
    let mut random = Random(Xorshift32::after(0x6a1a_5eed));
    check_rows(&mut tally, &mut random);

    // The pairwise product: every kind of sums for each perspective, either side to move.
    for first in Sums::ALL {
        for second in Sums::ALL {
            let values = A16([first.make(&mut random).0, second.make(&mut random).0]);
            for stm in [Color::White, Color::Black] {
                let board = pie::gaia_activate(&values.0, stm);
                let rust = reference::activate(&values.0, stm);
                tally.record(
                    L1_SIZE,
                    || format!("activate, {first:?} and {second:?} sums, {stm:?} to move"),
                    lanes(&board, &rust),
                );
            }
        }
    }

    // The head and the hook's output, on three networks.
    let networks = [
        ("gaiachess's random network", NNUEParams::random(0x5eed)),
        ("extreme weights", extreme_params(&mut random)),
        ("extreme weights again", extreme_params(&mut random)),
    ];
    for (name, params) in &networks {
        for stack in 0..STACKS {
            for round in 0..40 {
                let ft = activations(round, &mut random);
                let board = pie::gaia_forward(params, &ft.0, stack);
                let rust = reference::forward(params, &ft.0, stack);
                tally.record(
                    1,
                    || format!("forward, {name}, head {stack}, activations {round}"),
                    (board != rust).then(|| format!("PIE {board}, Rust {rust}")),
                );
            }
            for round in 0..10 {
                let kinds = (Sums::ALL[round % 5], Sums::ALL[(round + stack) % 5]);
                let values = A16([kinds.0.make(&mut random).0, kinds.1.make(&mut random).0]);
                let stm = if round % 2 == 0 {
                    Color::White
                } else {
                    Color::Black
                };
                let board = pie::gaia_output(params, &values.0, stm, stack);
                let rust = reference::forward(params, &reference::activate(&values.0, stm), stack);
                tally.record(
                    1,
                    || format!("output, {name}, head {stack}, {kinds:?} sums, {stm:?} to move"),
                    (board != rust).then(|| format!("PIE {board}, Rust {rust}")),
                );
            }
        }
    }
    drop(networks);

    let took = start.elapsed();
    let fell_back = pie::GAIA_FALLBACKS.load(Ordering::Relaxed) - fell_back;
    match tally.first {
        None if fell_back == 0 => {
            info!(
                "PIE check: Gaia's kernels: all equal ({} cases, {} values, in {took:.1?})",
                tally.cases, tally.values
            );
            true
        }
        None => {
            error!(
                "PIE check: Gaia's kernels: DIFFERENT paths: {fell_back} calls ran Rust's kernels \
                 ({} cases, all equal)",
                tally.cases
            );
            false
        }
        Some(first) => {
            error!(
                "PIE check: Gaia's kernels: DIFFERENT, first in {first} ({} cases, {} values \
                 compared)",
                tally.cases, tally.values
            );
            false
        }
    }
}

/// The rows beyond P4-B's reach, sums anywhere in the int16 range: where a result leaves it, the
/// PIE saturates it (ESP32-P4 TRM, `esp.vadd.s16` and `esp.vsub.s16`) where Rust's wraps; every
/// lane compared with the exact sum saturated. Not the check's verdict (no P4-B sum goes there:
/// `gaia_rows.S`), but whether the PIE does as the TRM says.
pub(super) fn check_saturation() {
    let mut random = Random(Xorshift32::after(0x5a7e_0001));
    let (mut lanes_compared, mut saturated, mut wrapped) = (0usize, 0usize, 0usize);
    let mut first = None;
    let mut compare = |kernel: &str, board: &[i16; L1_SIZE], exact: &dyn Fn(usize) -> i32| {
        for (i, &b) in board.iter().enumerate() {
            let exact = exact(i);
            let expected = exact.clamp(i16::MIN.into(), i16::MAX.into()) as i16;
            lanes_compared += 1;
            if i32::from(expected) != exact {
                saturated += 1;
                wrapped += usize::from(b == exact as i16);
            }
            if b != expected && first.is_none() {
                first = Some(format!(
                    "{kernel}, lane {i}: PIE {b}, the sum {exact} saturated {expected}"
                ));
            }
        }
    };
    for round in 0..16 {
        let src = Sums::Any.make(&mut random);
        let kind = if round % 2 == 0 {
            Rows::Random
        } else {
            Rows::Extremes
        };
        let (a, s0, s1) = (
            kind.make(&mut random),
            kind.make(&mut random),
            kind.make(&mut random),
        );
        let (src, a, s0, s1) = (&src.0, &a.0, &s0.0, &s1.0);
        let wide = |x: i8| i32::from(x);
        let mut board = A16([0i16; L1_SIZE]);
        pie::gaia_add_sub(&mut board.0, src, a, s0);
        compare("add_sub", &board.0, &|i| {
            i32::from(src[i]) + wide(a[i]) - wide(s0[i])
        });
        pie::gaia_add_sub2(&mut board.0, src, a, s0, s1);
        compare("add_sub2", &board.0, &|i| {
            i32::from(src[i]) + wide(a[i]) - wide(s0[i]) - wide(s1[i])
        });
        let mut board = A16(*src);
        pie::gaia_add_row(&mut board.0, a);
        compare("add_row", &board.0, &|i| i32::from(src[i]) + wide(a[i]));
        let mut board = A16(*src);
        pie::gaia_sub_row(&mut board.0, s0);
        compare("sub_row", &board.0, &|i| i32::from(src[i]) - wide(s0[i]));
    }
    match first {
        None => info!(
            "PIE check: Gaia's rows beyond P4-B's reach: {saturated} of {lanes_compared} sums leave \
             the int16 range, the PIE saturates them, as the TRM says (Rust's wrap: not a P4-B \
             sum); the others equal"
        ),
        Some(first) => error!(
            "PIE check: Gaia's rows beyond P4-B's reach: NOT as the TRM says, first {first} \
             ({saturated} of {lanes_compared} sums out of range, {wrapped} of them wrapped); Gaia's \
             sums never go there"
        ),
    }
}

/// The fewest cycles of three runs of `run`.
fn best(run: &mut dyn FnMut()) -> u32 {
    (0..3)
        .map(|_| {
            let start = pie::cycles();
            run();
            pie::cycles().wrapping_sub(start)
        })
        .min()
        .unwrap_or(0)
}

/// Each kernel's cycles (the fewest of three runs), the PIE's against Rust's.
pub(super) fn time_kernels() {
    let mut random = Random(Xorshift32::after(0x7157_0000));
    let src = Sums::Reachable.make(&mut random);
    let rows = [
        Rows::Random.make(&mut random),
        Rows::Random.make(&mut random),
        Rows::Random.make(&mut random),
    ];
    let values = A16([
        Sums::Reachable.make(&mut random).0,
        Sums::Reachable.make(&mut random).0,
    ]);
    let params = NNUEParams::random(0x5eed);
    // Trained-like activations: about 60% of the groups of four not zero.
    let ft = activations(3, &mut random);
    let mut table = String::from(
        "PIE check: Gaia's kernels, cycles of a call, at 400 MHz\n\
         | kernel | PIE | Rust | speed-up |\n\
         |---|---|---|---|",
    );
    let mut row = |name: &str, board: u32, rust: u32| {
        let _ = write!(
            table,
            "\n| {name} | {board} | {rust} | {:.1}× |",
            f64::from(rust) / f64::from(board.max(1))
        );
    };
    let mut dst = A16([0i16; L1_SIZE]);
    let (s, a, b, c) = (&src.0, &rows[0].0, &rows[1].0, &rows[2].0);
    row(
        "add_sub",
        best(&mut || pie::gaia_add_sub(&mut dst.0, s, a, b)),
        best(&mut || reference::add_sub(&mut dst.0, s, a, b)),
    );
    row(
        "add_sub2",
        best(&mut || pie::gaia_add_sub2(&mut dst.0, s, a, b, c)),
        best(&mut || reference::add_sub2(&mut dst.0, s, a, b, c)),
    );
    row(
        "add_row",
        best(&mut || pie::gaia_add_row(&mut dst.0, a)),
        best(&mut || reference::add_row(&mut dst.0, a)),
    );
    row(
        "sub_row",
        best(&mut || pie::gaia_sub_row(&mut dst.0, a)),
        best(&mut || reference::sub_row(&mut dst.0, a)),
    );
    let mut out = [0u8; L1_SIZE];
    row(
        "activate",
        best(&mut || out = pie::gaia_activate(&values.0, Color::White)),
        best(&mut || out = reference::activate(&values.0, Color::White)),
    );
    let mut sum = 0;
    // The kernel alone, its wrapper's checks left out (they read the 256 activations).
    let kernel = (0..3)
        .filter_map(|_| pie::gaia_forward_cycles(&params, &ft.0, 4))
        .map(|(_, cycles)| cycles)
        .min()
        .unwrap_or(0);
    row(
        "forward (60% of the groups)",
        kernel,
        best(&mut || sum = reference::forward(&params, &ft.0, 4)),
    );
    row(
        "output: activate and forward",
        best(&mut || sum = pie::gaia_output(&params, &values.0, Color::White, 4)),
        best(&mut || {
            sum = reference::forward(&params, &reference::activate(&values.0, Color::White), 4);
        }),
    );
    std::hint::black_box((out, sum, dst.0[0]));
    log_table(&table);
}

/// Runs `check` on a thread like Gaia's (the second core, its stack in PSRAM, as its helpers'),
/// and waits for it.
fn on_gaia_thread<T: Send + 'static>(check: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    let (tx, rx) = std::sync::mpsc::channel();
    let spawned = tasks::AppThreads.spawn(
        ThreadClass::Gaia,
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
            error!("PIE check: no thread for Gaia: {e}");
            None
        }
    }
}

/// Gaia's evaluations and searches, Rust's kernels then the board's, after the bring-up (the
/// card mounted), and the check's verdict with [`check_kernels`]'s (`kernels_equal`). The
/// board's kernels stay installed either way (`start.rs`).
pub(super) fn run(card: &Path, kernels_equal: bool) {
    let path = card.join(NETWORK);
    let equal = if path.exists() {
        on_gaia_thread(move || check_gaia(&path)).unwrap_or(false)
    } else {
        info!(
            "PIE check: no {} on the card: no evaluations nor searches of Gaia",
            path.display()
        );
        true
    };
    let installed = if gaia::installed().is_some() {
        "installed"
    } else {
        "NOT installed"
    };
    if kernels_equal && equal {
        info!("PIE check: passed: Gaia's P4-B runs the board's kernels ({installed})");
    } else {
        error!(
            "PIE check: FAILED (the difference above): Gaia's P4-B runs the board's kernels all \
             the same ({installed}); report it in #83"
        );
    }
}

/// The cycles of `work` for each item of `items`, summed (each item's well under the counter's
/// 10.7 s at 400 MHz).
fn cycles_of<I, T>(items: I, mut work: impl FnMut(I::Item) -> T) -> (Vec<T>, u64)
where
    I: IntoIterator,
{
    let mut total = 0u64;
    let out = items
        .into_iter()
        .map(|item| {
            let start = pie::cycles();
            let out = work(item);
            total += u64::from(pie::cycles().wrapping_sub(start));
            out
        })
        .collect();
    (out, total)
}

/// With `kernels` installed (the board's or none), the result of `work`; what was installed
/// before put back after.
fn with_kernels<T>(kernels: Option<&'static gaia::Kernels>, work: impl FnOnce() -> T) -> T {
    let before = gaia::installed();
    gaia::install(kernels);
    let out = work();
    gaia::install(before);
    out
}

/// Gaia built, its evaluations and searches compared. Whether all were equal.
fn check_gaia(path: &Path) -> bool {
    tasks::report("PIE check: before Gaia");
    let built = Instant::now();
    let mut engine = match Gaia::new(path) {
        Ok(engine) => engine,
        Err(e) => {
            error!("PIE check: Gaia: {e}");
            return false;
        }
    };
    info!("PIE check: Gaia built in {:.1?}", built.elapsed());
    tasks::report("PIE check: Gaia built");
    let fell_back = pie::GAIA_FALLBACKS.load(Ordering::Relaxed);
    let mut all_equal = true;

    // Evaluations: every position within two moves of each, position by position.
    let walk = |fen: &&str| evaluations(&[*fen], 2);
    let (rust, rust_cycles) = with_kernels(None, || cycles_of(POSITIONS.iter(), walk));
    let (board, board_cycles) = with_kernels(Some(&pie::GAIA_KERNELS), || {
        cycles_of(POSITIONS.iter(), walk)
    });
    let (rust, board): (Vec<i32>, Vec<i32>) = (rust.concat(), board.concat());
    let per = |cycles: u64| cycles as f64 / rust.len().max(1) as f64;
    match first_difference(board.iter().copied(), rust.iter().copied()) {
        None if board.len() == rust.len() => info!(
            "PIE check: Gaia's evaluations: all {} equal (within two moves of {} positions); \
             cycles an evaluation (its moves' updates and the walk's moves too): Rust {:.0}, \
             board {:.0} ({:.1}×)",
            rust.len(),
            POSITIONS.len(),
            per(rust_cycles),
            per(board_cycles),
            rust_cycles as f64 / board_cycles.max(1) as f64
        ),
        difference => {
            all_equal = false;
            error!(
                "PIE check: Gaia's evaluations: DIFFERENT: {} and {} evaluations, first \
                 difference {difference:?} (index, board, Rust)",
                board.len(),
                rust.len()
            );
        }
    }

    // Searches to a fixed depth, the table and histories cleared before each.
    let search = |fen: &&str| engine.nodes_to_depth(fen, DEPTH);
    let (rust, rust_cycles) =
        with_kernels(None, || cycles_of(POSITIONS[..SEARCHED].iter(), search));
    let search = |fen: &&str| engine.nodes_to_depth(fen, DEPTH);
    let (board, board_cycles) = with_kernels(Some(&pie::GAIA_KERNELS), || {
        cycles_of(POSITIONS[..SEARCHED].iter(), search)
    });
    let nodes: u64 = rust.iter().flatten().map(|(_, n)| n).sum();
    for (fen, (rust, board)) in POSITIONS.iter().zip(rust.iter().zip(&board)) {
        match (rust, board) {
            (Some((best, nodes)), Some(on_board))
                if (best, nodes) == (&on_board.0, &on_board.1) =>
            {
                info!("PIE check: Gaia to depth {DEPTH} on {fen}: {best}, {nodes} nodes, both");
            }
            _ => {
                all_equal = false;
                error!(
                    "PIE check: Gaia to depth {DEPTH} on {fen}: DIFFERENT: Rust {rust:?}, board \
                     {board:?}"
                );
            }
        }
    }
    let per_node = |cycles: u64| cycles as f64 / nodes.max(1) as f64;
    info!(
        "PIE check: Gaia's searches: {nodes} nodes; cycles a node: Rust {:.0}, board {:.0} \
         ({:.1}×); Rust {:.0} ms, board {:.0} ms at 400 MHz",
        per_node(rust_cycles),
        per_node(board_cycles),
        rust_cycles as f64 / board_cycles.max(1) as f64,
        rust_cycles as f64 / HZ * 1e3,
        board_cycles as f64 / HZ * 1e3
    );

    let fell_back = pie::GAIA_FALLBACKS.load(Ordering::Relaxed) - fell_back;
    if fell_back > 0 {
        all_equal = false;
        error!(
            "PIE check: Gaia: {fell_back} calls of the board's kernels ran Rust's (arrays not \
             16-byte aligned)"
        );
    }
    drop(engine);
    tasks::report("PIE check: Gaia put away");
    all_equal
}
