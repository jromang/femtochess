//! The benchmarks (`crates/bench`), in instructions counted by Valgrind: the same on any PC of the
//! same architecture, busy or not. A release's figures are kept in `docs/measurements/releases/`.

use anyhow::{Context, Result, bail, ensure};
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::Runner;

const RECORDS: &str = "docs/measurements/releases";
const PROGRAM: &str = "target/release/femtochess-bench";
const HEADER: &str = "case,instructions";
const USAGE: &str = "cargo xtask bench [--data | --full] [--record NAME] | --compare OLD NEW";

/// The C library chooses its copies and its mathematics by the processor: the plainest everywhere.
/// The names it does not know are ignored.
const PLAIN: &str =
    "glibc.cpu.hwcaps=-AVX512F,-AVX512VL,-AVX512BW,-AVX2,-AVX,-FMA,-FMA4,-ERMS,-FSRM";

#[derive(Debug, PartialEq, Eq)]
enum Asked<'a> {
    Count {
        /// `list`'s own option: what the cases may need.
        cases: Option<&'a str>,
        record: Option<&'a str>,
    },
    Compare(&'a str, &'a str),
}

impl<'a> Asked<'a> {
    fn read(args: &[&'a str]) -> Result<Asked<'a>> {
        if let ["--compare", old, new] = args {
            return Ok(Asked::Compare(old, new));
        }
        let (mut cases, mut record) = (None, None);
        let mut args = args.iter();
        while let Some(&arg) = args.next() {
            match arg {
                "--data" | "--full" if cases.is_none() => cases = Some(arg),
                "--record" if record.is_none() => record = Some(*args.next().context(USAGE)?),
                other => bail!("{USAGE}: not {other}"),
            }
        }
        Ok(Asked::Count { cases, record })
    }
}

/// The instructions of a round, by case.
type Counts = BTreeMap<String, u64>;

pub(crate) fn run(run: &Runner, args: &[&str]) -> Result<()> {
    match Asked::read(args)? {
        Asked::Compare(old, new) => {
            let [old, new] = [old, new].map(|name| read(&run.root, name));
            print!("{}", table(&old?, &new?));
            Ok(())
        }
        Asked::Count { cases, record } => count(run, cases, record),
    }
}

fn count(run: &Runner, cases: Option<&str>, name: Option<&str>) -> Result<()> {
    if let Some(name) = name {
        path(&run.root, name)?;
    }
    run.cargo(&["build", "--locked", "--release", "-p", "femtochess-bench"])?;
    let mut list = Command::new(run.root.join(PROGRAM));
    let names = output(list.arg("list").args(cases))?;
    let mut counts = Counts::new();
    for case in names.lines() {
        // What is done once is in both runs.
        let once = instructions(&run.root, case, 1)?;
        let round = instructions(&run.root, case, 2)?.saturating_sub(once);
        println!("{case:32} {:>16}", grouped(round));
        counts.insert(case.to_string(), round);
    }
    let Some(name) = name else {
        return Ok(());
    };
    let path = path(&run.root, name)?;
    std::fs::create_dir_all(run.root.join(RECORDS)).context(RECORDS)?;
    let text = written(&counts, &made_with(run)?);
    std::fs::write(&path, text).with_context(|| path.display().to_string())
}

/// What the figures depend on beside the code.
fn made_with(run: &Runner) -> Result<Vec<String>> {
    let said = |name: &str, args: &[&str]| {
        output(Command::new(name).args(args).current_dir(&run.root))
            .map(|text| text.lines().next().unwrap_or_default().to_string())
    };
    Ok(vec![
        format!(
            "commit {}",
            said("git", &["describe", "--always", "--dirty", "--tags"])?
        ),
        said("rustc", &["--version"])?,
        said("valgrind", &["--version"])?,
        said("ldd", &["--version"])?,
        std::env::consts::ARCH.to_string(),
    ])
}

/// Runs `rounds` rounds of a case, and counts.
fn instructions(root: &Path, case: &str, rounds: u32) -> Result<u64> {
    let out = root.join("target/bench.cachegrind");
    let mut file = std::ffi::OsString::from("--cachegrind-out-file=");
    file.push(&out);
    let mut valgrind = Command::new("valgrind");
    valgrind
        .args(["--quiet", "--tool=cachegrind", "--cache-sim=no"])
        .arg(file)
        .arg(root.join(PROGRAM))
        .args(["run", case, &rounds.to_string()])
        .env("GLIBC_TUNABLES", PLAIN);
    output(&mut valgrind)?;
    let text = std::fs::read_to_string(&out).context("Valgrind's count")?;
    summary(&text).with_context(|| format!("{case}: no summary in Valgrind's file"))
}

/// The total at the end of Cachegrind's file.
fn summary(text: &str) -> Option<u64> {
    let line = text
        .lines()
        .rev()
        .find_map(|l| l.strip_prefix("summary:"))?;
    line.trim().parse().ok()
}

fn output(command: &mut Command) -> Result<String> {
    let line = format!("{command:?}");
    let output = command
        .output()
        .with_context(|| format!("{line}: CONTRIBUTING.md lists the tools to install"))?;
    ensure!(
        output.status.success(),
        "{line}: {}\n{}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).context(line)
}

/// The file of a record, by its name: a release, or a day.
fn path(root: &Path, name: &str) -> Result<PathBuf> {
    let plain = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '-');
    ensure!(
        !name.is_empty() && !name.starts_with(['.', '-']) && name.chars().all(plain),
        "a record is named for its release or its day: not {name:?}"
    );
    Ok(root.join(RECORDS).join(format!("{name}.csv")))
}

fn written(counts: &Counts, made_with: &[String]) -> String {
    let mut text = String::new();
    for line in made_with {
        // Writing to a string cannot fail.
        let _ = writeln!(text, "# {line}");
    }
    let _ = writeln!(text, "{HEADER}");
    for (case, count) in counts {
        let _ = writeln!(text, "{case},{count}");
    }
    text
}

fn read(root: &Path, name: &str) -> Result<Counts> {
    let path = path(root, name)?;
    let text = std::fs::read_to_string(&path).with_context(|| path.display().to_string())?;
    parsed(&text).with_context(|| path.display().to_string())
}

fn parsed(text: &str) -> Result<Counts> {
    let mut lines = text.lines().filter(|line| !line.starts_with('#'));
    ensure!(lines.next() == Some(HEADER), "not a table of {HEADER}");
    lines
        .map(|line| {
            let (case, count) = line.rsplit_once(',').context("two cells a line")?;
            Ok((case.to_string(), count.parse().context("a count")?))
        })
        .collect()
}

/// Both records side by side: the cases that only one has are said to be so.
fn table(old: &Counts, new: &Counts) -> String {
    let mut text = String::new();
    let names: std::collections::BTreeSet<&String> = old.keys().chain(new.keys()).collect();
    for name in names {
        let cell = |counts: &Counts| counts.get(name).map_or("-".into(), |&n| grouped(n));
        let change = match (old.get(name), new.get(name)) {
            (Some(&old), Some(&new)) if old > 0 => {
                format!("{:+.1} %", (new as f64 / old as f64 - 1.0) * 100.0)
            }
            _ => "-".into(),
        };
        // Writing to a string cannot fail.
        let _ = writeln!(
            text,
            "{name:32} {:>16} {:>16} {change:>9}",
            cell(old),
            cell(new)
        );
    }
    text
}

/// A number with its thousands apart.
fn grouped(count: u64) -> String {
    let digits = count.to_string();
    let mut text = String::new();
    for (i, digit) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            text.push(',');
        }
        text.push(digit);
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    fn counts(cases: &[(&str, u64)]) -> Counts {
        cases
            .iter()
            .map(|&(name, n)| (name.to_string(), n))
            .collect()
    }

    #[test]
    fn the_command_line() {
        let read = |args: &[&'static str]| Asked::read(args).expect("understood");
        let count = |cases, record| Asked::Count { cases, record };
        assert_eq!(read(&[]), count(None, None));
        assert_eq!(read(&["--record", "0.3.0"]), count(None, Some("0.3.0")));
        let full = count(Some("--full"), Some("0.3.0"));
        assert_eq!(read(&["--record", "0.3.0", "--full"]), full);
        assert_eq!(read(&["--compare", "a", "b"]), Asked::Compare("a", "b"));
        for wrong in [
            &["--record"][..],
            &["--data", "--full"],
            &["x"],
            &["--compare", "a"],
        ] {
            assert!(Asked::read(wrong).is_err(), "{wrong:?}");
        }
    }

    #[test]
    fn a_record_is_read_as_it_was_written() {
        let made = counts(&[("draw/a second", 12), ("nn/product int8", 1_234_567)]);
        let text = written(&made, &["rustc 1.0".into()]);
        assert_eq!(parsed(&text).expect("read"), made);
        assert!(parsed("case,instructions\nx,y").is_err());
        assert!(parsed("x,1").is_err());
    }

    #[test]
    fn a_record_stays_in_its_folder() {
        assert!(path(Path::new("/r"), "0.3.0").is_ok());
        for wrong in ["", "../x", "a/b", ".x", "--full"] {
            assert!(path(Path::new("/r"), wrong).is_err(), "{wrong}");
        }
    }

    #[test]
    fn two_records_are_compared_case_by_case() {
        let old = counts(&[("a", 1000), ("gone", 5)]);
        let new = counts(&[("a", 1100), ("new", 7)]);
        let table = table(&old, &new);
        let cells: Vec<Vec<&str>> = table
            .lines()
            .map(|l| l.split_whitespace().collect())
            .collect();
        assert_eq!(cells[0], ["a", "1,000", "1,100", "+10.0", "%"]);
        assert_eq!(cells[1], ["gone", "5", "-", "-"]);
        assert_eq!(cells[2], ["new", "-", "7", "-"]);
    }

    #[test]
    fn valgrinds_total() {
        assert_eq!(
            summary("events: Ir\nfn=x\n1 2\nsummary: 1234\n"),
            Some(1234)
        );
        assert_eq!(summary("events: Ir\n"), None);
    }
}
