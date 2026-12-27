//! How much of each crate the tests that need no external data run through, and the floors that it
//! may not fall under.

use anyhow::{Context, Result, bail};
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::io::Write as _;
use std::path::Path;

use serde::Deserialize;

use crate::Runner;

const STORE: &str = "crates/xtask/coverage.txt";
const HEADER: &str = "\
# The least part of each crate's lines, in hundredths, that `cargo xtask coverage` may find run by
# the tests without external data. It may only go up. After raising one:
#   cargo xtask coverage --update
";
const REPORT: &str = "target/coverage.json";
/// Some lines run or not as the threads fall: one in this many, and this many in a small crate. A floor
/// is set so far under the figure, and a figure so little under its floor has not fallen.
const ONE_IN: u64 = 200;
const FEW: u64 = 3;

/// The lines of a crate, and those that the tests run.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
struct Lines {
    count: u64,
    covered: u64,
}

impl Lines {
    fn percent(self) -> f64 {
        if self.count == 0 {
            return 100.0;
        }
        self.covered as f64 * 100.0 / self.count as f64
    }

    /// The lines that another run may count otherwise.
    fn unsure(self) -> u64 {
        (self.count / ONE_IN).max(FEW)
    }

    /// The highest floor for this figure, in whole points.
    fn floor(self) -> u32 {
        let sure = Lines {
            covered: self.covered.saturating_sub(self.unsure()),
            ..self
        };
        sure.percent() as u32
    }

    /// Whether the figure is under `floor`, whatever the threads did.
    fn is_under(self, floor: u32) -> bool {
        let most = Lines {
            covered: self.covered + self.unsure(),
            ..self
        };
        most.percent() < f64::from(floor)
    }
}

type Crates = BTreeMap<String, Lines>;
type Floors = BTreeMap<String, u32>;

/// What is read of llvm-cov's export.
#[derive(Deserialize)]
struct Export {
    data: Vec<Data>,
}

#[derive(Deserialize)]
struct Data {
    files: Vec<File>,
}

#[derive(Deserialize)]
struct File {
    filename: String,
    summary: Summary,
}

#[derive(Deserialize)]
struct Summary {
    lines: Lines,
}

pub(crate) fn run(run: &Runner, update: bool) -> Result<()> {
    run.cargo(&[
        "llvm-cov",
        "nextest",
        "--locked",
        "--workspace",
        "--no-fail-fast",
        "--json",
        "--summary-only",
        "--output-path",
        REPORT,
    ])?;
    let json = std::fs::read(run.root.join(REPORT)).context(REPORT)?;
    let crates = by_crate(&serde_json::from_slice(&json).context(REPORT)?, &run.root);
    let store = run.root.join(STORE);
    let stored = floors(&std::fs::read_to_string(&store).context(STORE)?)?;
    let table = table(&crates, &stored);
    println!("{table}");
    // Where GitHub shows a run's result.
    if let Some(summary) = std::env::var_os("GITHUB_STEP_SUMMARY") {
        let file = std::fs::File::options()
            .append(true)
            .create(true)
            .open(summary);
        writeln!(
            file.context("the run's summary")?,
            "### Coverage\n\n{table}"
        )?;
    }
    let under = under(&crates, &stored);
    if !under.is_empty() {
        bail!("the coverage has fallen:\n  {}", under.join("\n  "));
    }
    if update {
        std::fs::write(&store, written(&raised(&crates, &stored))).context(STORE)?;
    }
    Ok(())
}

/// The lines of each crate's own code: neither its tests nor what a build script wrote.
fn by_crate(export: &Export, root: &Path) -> Crates {
    let mut crates = Crates::new();
    for file in export.data.iter().flat_map(|data| &data.files) {
        let Some(path) = Path::new(&file.filename)
            .strip_prefix(root)
            .ok()
            .and_then(Path::to_str)
        else {
            continue;
        };
        if crate::sources::is_test_file(path) {
            continue;
        }
        let name = match path.split('/').collect::<Vec<_>>().as_slice() {
            ["crates", name, ..] => *name,
            ["sim", ..] => "sim",
            _ => continue,
        };
        let lines = crates.entry(name.to_string()).or_default();
        lines.count += file.summary.lines.count;
        lines.covered += file.summary.lines.covered;
    }
    crates
}

fn total(crates: &Crates) -> Lines {
    crates.values().fold(Lines::default(), |sum, lines| Lines {
        count: sum.count + lines.count,
        covered: sum.covered + lines.covered,
    })
}

/// In Markdown, for the run's page as for a terminal.
fn table(crates: &Crates, floors: &Floors) -> String {
    let mut text =
        String::from("| Crate | Lines | Run by the tests | Floor |\n|---|--:|--:|--:|\n");
    let mut row = |name: &str, lines: Lines| {
        let floor = floors
            .get(name)
            .map_or("-".into(), |floor| format!("{floor} %"));
        // Writing to a string cannot fail.
        let _ = writeln!(
            text,
            "| {name} | {} | {:.1} % | {floor} |",
            lines.count,
            lines.percent()
        );
    };
    for (name, &lines) in crates {
        row(name, lines);
    }
    row("total", total(crates));
    text
}

fn floors(stored: &str) -> Result<Floors> {
    stored
        .lines()
        .filter(|line| !line.starts_with('#'))
        .map(|line| {
            let (name, floor) = line.split_once(' ').context(STORE)?;
            Ok((name.to_string(), floor.parse().context(STORE)?))
        })
        .collect()
}

/// The figures under their floors. A crate without one has just been added.
fn under(crates: &Crates, floors: &Floors) -> Vec<String> {
    let all = crates.iter().map(|(name, &lines)| (name.as_str(), lines));
    all.chain([("total", total(crates))])
        .filter_map(|(name, lines)| {
            let floor = *floors.get(name)?;
            lines
                .is_under(floor)
                .then(|| format!("{name}: {:.1} %, under {floor} %", lines.percent()))
        })
        .collect()
}

/// The floors after this run: none lower than it was, and none for a crate that is gone.
fn raised(crates: &Crates, floors: &Floors) -> Floors {
    let all = crates.iter().map(|(name, &lines)| (name.clone(), lines));
    all.chain([("total".to_string(), total(crates))])
        .map(|(name, lines)| {
            let floor = floors.get(&name).copied().unwrap_or_default();
            (name, floor.max(lines.floor()))
        })
        .collect()
}

fn written(floors: &Floors) -> String {
    let mut text = String::from(HEADER);
    for (name, floor) in floors {
        // Writing to a string cannot fail.
        let _ = writeln!(text, "{name} {floor}");
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    const EXPORT: &str = r#"{ "data": [ { "files": [
        { "filename": "/r/crates/a/src/lib.rs", "summary": { "lines": { "count": 100, "covered": 90 } } },
        { "filename": "/r/crates/a/src/x.rs", "summary": { "lines": { "count": 100, "covered": 61 } } },
        { "filename": "/r/crates/a/src/tests.rs", "summary": { "lines": { "count": 100, "covered": 100 } } },
        { "filename": "/r/sim/src/main.rs", "summary": { "lines": { "count": 50, "covered": 0 } } },
        { "filename": "/r/target/debug/build/a/out/made.rs", "summary": { "lines": { "count": 9, "covered": 0 } } },
        { "filename": "/elsewhere/lib.rs", "summary": { "lines": { "count": 9, "covered": 0 } } }
    ] } ] }"#;

    fn crates() -> Crates {
        by_crate(
            &serde_json::from_str(EXPORT).expect("an export"),
            Path::new("/r"),
        )
    }

    #[test]
    fn a_crates_own_lines_are_counted() {
        let lines = |count, covered| Lines { count, covered };
        let crates = crates();
        assert_eq!(crates["a"], lines(200, 151));
        assert_eq!(crates["sim"], lines(50, 0));
        assert_eq!(crates.len(), 2);
        assert_eq!(total(&crates), lines(250, 151));
    }

    #[test]
    fn a_floor_stays_a_little_under_the_figure_and_never_goes_down() {
        // 75.5 %, 0 %, and 60.4 % in all; three lines less, 74, 0 and 59.2 %.
        let first = raised(&crates(), &Floors::new());
        let floors_are = |floors: &Floors, wanted: [(&str, u32); 3]| {
            assert_eq!(
                *floors,
                wanted.map(|(name, floor)| (name.to_string(), floor)).into()
            );
        };
        floors_are(&first, [("a", 74), ("sim", 0), ("total", 59)]);
        let before = floors("a 80\ngone 90\ntotal 10").expect("read");
        floors_are(
            &raised(&crates(), &before),
            [("a", 80), ("sim", 0), ("total", 59)],
        );
        assert_eq!(floors(&written(&first)).expect("read"), first);
    }

    #[test]
    fn a_figure_under_its_floor_is_reported() {
        let floors = |text: &str| floors(text).expect("read");
        // 75.5 % and 60.4 %; three lines more, 77 and 61.6 %.
        assert!(under(&crates(), &floors("a 77\ntotal 61")).is_empty());
        assert_eq!(under(&crates(), &floors("a 78\ntotal 62")).len(), 2);
    }
}
