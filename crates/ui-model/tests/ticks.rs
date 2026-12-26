//! What a view costs. The host asks for one twenty times a second, whether anything changed or
//! not, on the processor that the engines play on: a screen makes its texts again, nothing more.
//! What takes work (the codes a phone scans) is kept with the state it is made of.

use allocation_counter::measure;
use femtochess_ui_model::Language;
use femtochess_ui_model::samples::{self, Table};

/// The most allocations and bytes of a screen's view.
const LIMITS: (u64, u64) = (130, 7_000);

/// The lists that are longer than a screen, and the screens with a code: their own limits.
const OTHERS: &[(&str, (u64, u64))] = &[
    ("time-zones", (500, 20_000)),
    ("vintage-makers", (300, 20_000)),
    ("puzzles-themes", (400, 27_000)),
    ("wifi-setup", (35, 2_500)),
    ("lichess-sign-in", (35, 2_500)),
    ("web", (35, 2_500)),
];

#[test]
fn a_view_costs_little() {
    let mut over = Vec::new();
    for name in samples::names() {
        let table = Table::sample(name, Language::En).expect("a sample");
        // The language's file is read at its first use.
        table.view();
        let cost = measure(|| drop(table.view()));
        let own = OTHERS.iter().find(|(other, _)| *other == name);
        let (allocations, bytes) = own.map_or(LIMITS, |(_, limits)| *limits);
        if cost.count_total > allocations || cost.bytes_total > bytes {
            over.push(format!(
                "{name}: {} allocations of {allocations}, {} bytes of {bytes}",
                cost.count_total, cost.bytes_total
            ));
        }
    }
    assert!(
        over.is_empty(),
        "views over their limits:\n  {}",
        over.join("\n  ")
    );
}
