//! Counts of what the code still has to lose. Each may only go down: a change that raises one
//! fails, and one that lowers it stores the new number.

use anyhow::{Context, Result, bail};
use std::fmt::Write as _;
use std::path::Path;

use crate::sources::{code, is_test_file, production_lines};

const STORE: &str = "crates/xtask/ratchet.txt";
const HEADER: &str = "\
# Counts that may only go down (cargo xtask policy). After lowering one:
#   cargo xtask policy --update
";

/// What is counted, in the store's order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Counts {
    files_over_1000_lines: usize,
    files_over_2000_lines: usize,
    string_errors: usize,
    unwraps: usize,
    expects: usize,
    panics: usize,
    dropped_errors: usize,
    expected_lints: usize,
}

impl Counts {
    fn named(&self) -> [(&'static str, usize); 8] {
        [
            ("files_over_1000_lines", self.files_over_1000_lines),
            ("files_over_2000_lines", self.files_over_2000_lines),
            ("string_errors", self.string_errors),
            ("unwraps", self.unwraps),
            ("expects", self.expects),
            ("panics", self.panics),
            ("dropped_errors", self.dropped_errors),
            ("expected_lints", self.expected_lints),
        ]
    }

    fn add(&mut self, path: &str, text: &str) {
        let lines = text.lines().count();
        self.files_over_1000_lines += usize::from(lines > 1000);
        self.files_over_2000_lines += usize::from(lines > 2000);
        for line in text.lines().map(code) {
            self.expected_lints += line.matches("[expect(").count();
        }
        if is_test_file(path) {
            return;
        }
        for line in production_lines(text).into_iter().map(code) {
            self.string_errors +=
                usize::from(line.contains("Result<") && line.contains(", String>"));
            self.unwraps += line.matches(".unwrap()").count();
            self.expects += line.matches(".expect(").count();
            self.panics += ["panic!(", "unreachable!(", "todo!(", "unimplemented!("]
                .iter()
                .map(|call| line.matches(call).count())
                .sum::<usize>();
            self.dropped_errors += line.matches(".ok()?").count();
        }
    }
}

pub(crate) fn check(root: &Path, files: &[String], update: bool) -> Result<()> {
    let mut counts = Counts::default();
    let by_hand =
        |path: &&String| crate::has_extension(path, "rs") && !crate::catalogue::is_generated(path);
    for path in files.iter().filter(by_hand) {
        let text = std::fs::read_to_string(root.join(path)).with_context(|| path.clone())?;
        counts.add(path, &text);
    }
    let store = root.join(STORE);
    let stored = std::fs::read_to_string(&store).context(STORE)?;
    if update {
        let raised = raised(&counts, &stored);
        if !raised.is_empty() {
            bail!("a count may only go down:\n  {}", raised.join("\n  "));
        }
        let mut text = String::from(HEADER);
        for (name, count) in counts.named() {
            // Writing to a string cannot fail.
            let _ = writeln!(text, "{name} {count}");
        }
        return std::fs::write(&store, text).context(STORE);
    }
    compare(&counts, &stored)
}

/// What the store says of `name`.
fn limit(stored: &str, name: &str) -> Option<usize> {
    stored
        .lines()
        .find_map(|line| line.strip_prefix(name)?.trim().parse::<usize>().ok())
}

/// The counts over their limits.
fn raised(counts: &Counts, stored: &str) -> Vec<String> {
    let over = |(name, count): (&str, usize)| {
        let limit = limit(stored, name).filter(|limit| count > *limit)?;
        Some(format!("{name}: {count}, over the limit of {limit}"))
    };
    counts.named().into_iter().filter_map(over).collect()
}

fn compare(counts: &Counts, stored: &str) -> Result<()> {
    let mut problems = raised(counts, stored);
    for (name, count) in counts.named() {
        match limit(stored, name) {
            None => problems.push(format!("{name}: not in {STORE}")),
            Some(limit) if count < limit => problems.push(format!(
                "{name}: {count}, under the stored {limit}: run `cargo xtask policy --update`"
            )),
            Some(_) => {}
        }
    }
    if problems.is_empty() {
        Ok(())
    } else {
        bail!("the counts have moved:\n  {}", problems.join("\n  "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CODE: &str = "\
fn a() -> Result<u8, String> {
    b().unwrap(); // .unwrap()
    c().ok()?
}
#[cfg(test)]
mod tests {
    fn d() {
        e().unwrap();
    }
}
";

    #[test]
    fn only_production_code_is_counted() {
        let mut counts = Counts::default();
        counts.add("crates/x/src/lib.rs", CODE);
        counts.add("crates/x/tests/x.rs", CODE);
        assert_eq!(counts.string_errors, 1);
        assert_eq!(counts.unwraps, 1);
        assert_eq!(counts.dropped_errors, 1);
    }

    #[test]
    fn a_count_that_moves_either_way_is_reported() {
        let counts = Counts {
            unwraps: 2,
            ..Counts::default()
        };
        let stored = |unwraps: usize| {
            counts
                .named()
                .map(|(name, count)| {
                    let count = if name == "unwraps" { unwraps } else { count };
                    format!("{name} {count}\n")
                })
                .concat()
        };
        assert!(compare(&counts, &stored(2)).is_ok());
        assert!(
            compare(&counts, &stored(1)).is_err_and(|e| e.to_string().contains("over the limit"))
        );
        assert!(compare(&counts, &stored(3)).is_err_and(|e| e.to_string().contains("--update")));
        // What `--update` refuses to write.
        assert_eq!(raised(&counts, &stored(1)).len(), 1);
        assert!(raised(&counts, &stored(3)).is_empty());
    }
}
