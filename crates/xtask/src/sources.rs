//! The tracked files, and which of their lines are tests.

use anyhow::{Context, Result, bail};
use std::path::Path;
use std::process::Command;

/// The paths git tracks, from the repository's root.
pub(crate) fn tracked(root: &Path) -> Result<Vec<String>> {
    let output = Command::new("git")
        .args(["ls-files", "-z"])
        .current_dir(root)
        .output()
        .context("git did not start")?;
    if !output.status.success() {
        bail!("git ls-files: {}", output.status);
    }
    let text = String::from_utf8(output.stdout).context("a path is not UTF-8")?;
    Ok(text
        .split_terminator('\0')
        .filter(|path| root.join(path).is_file())
        .map(String::from)
        .collect())
}

/// The only sources of the main workspace that may let `unsafe` in: the code Slint generates.
const GENERATED: [&str; 2] = ["crates/ui/src/lib.rs", "crates/ui/src/chooser.rs"];

/// No other file lifts the ban on `unsafe`.
pub(crate) fn check_unsafe(root: &Path, files: &[String]) -> Result<()> {
    for path in files {
        let rust = crate::has_extension(path, "rs")
            && (path.starts_with("crates/") || path.starts_with("sim/"));
        if !rust || GENERATED.contains(&path.as_str()) || path.starts_with("crates/xtask/") {
            continue;
        }
        let text = std::fs::read_to_string(root.join(path)).with_context(|| path.clone())?;
        if text
            .lines()
            .map(code)
            .any(|line| line.contains("unsafe_code") && !line.contains("forbid"))
        {
            bail!("{path}: `unsafe` belongs to boards/corep4x");
        }
    }
    Ok(())
}

/// Whether a whole file holds tests, their support, fuzz targets, examples or benches.
pub(crate) fn is_test_file(path: &str) -> bool {
    path.split('/').any(|part| {
        matches!(
            part,
            "tests"
                | "test-support"
                | "fuzz"
                | "examples"
                | "benches"
                | "tests.rs"
                | "samples.rs"
                | "fakes.rs"
        )
    })
}

/// The lines outside `#[cfg(test)]` items. rustfmt closes an item at the indentation that opened
/// it, which is all this relies on; the formatting is checked first.
pub(crate) fn production_lines(text: &str) -> Vec<&str> {
    let mut kept = Vec::new();
    let mut lines = text.lines();
    while let Some(line) = lines.next() {
        if line.trim_start() != "#[cfg(test)]" {
            kept.push(line);
            continue;
        }
        let indent = &line[..line.len() - line.trim_start().len()];
        let Some(first) = lines.find(|l| !l.trim_start().starts_with(['#', '/'])) else {
            break;
        };
        if first.trim_end().ends_with(['{', '(', '[', '<', '=']) {
            let ends = ["}", "};", ")", ");", "];"].map(|end| format!("{indent}{end}"));
            let _ = lines.find(|line| ends.iter().any(|end| end == line));
        }
    }
    kept
}

/// A line's code, without its comment. A `//` inside a string cuts the line short, which the
/// counts can live with.
pub(crate) fn code(line: &str) -> &str {
    line.split_once("//").map_or(line, |(code, _)| code)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_items_are_left_out() {
        let text = "\
fn a() {}
#[cfg(test)]
mod tests;
fn b() {}
#[cfg(test)]
use std::fs;
fn c() {}
impl X {
    #[cfg(test)]
    fn d(
        x: u8,
    ) {
        x.unwrap();
    }
    fn e() {}
}
#[cfg(test)]
#[path = \"x.rs\"]
mod tests {
    const X: &str = \"
column 0\";

    fn f() {
    }
}
fn g() {}";
        let kept = production_lines(text);
        assert_eq!(
            kept,
            [
                "fn a() {}",
                "fn b() {}",
                "fn c() {}",
                "impl X {",
                "    fn e() {}",
                "}",
                "fn g() {}"
            ]
        );
    }

    #[test]
    fn test_files_are_told_by_their_path() {
        assert!(is_test_file("crates/retro/tests/yeno.rs"));
        assert!(is_test_file("crates/app/src/tests.rs"));
        assert!(!is_test_file("crates/app/src/lib.rs"));
    }
}
