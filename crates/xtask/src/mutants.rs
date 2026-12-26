//! Mutation tests: the code is changed in one place at a time, and a test should fail each time.
//! What survives shows what no test looks at (`.cargo/mutants.toml` says what is left alone).

use anyhow::{Context, Result, bail};
use std::io::Write as _;
use std::path::Path;
use std::process::Command;

use crate::Runner;

/// Where the results go, and the copies of the sources that are changed: not in `/tmp`, which may
/// be in memory.
const FOLDER: &str = "target/mutants";
/// How cargo-mutants ends when no test noticed a change, and when some made the tests too long.
const SURVIVORS: i32 = 2;
const TIMEOUTS: i32 = 3;
/// What each test runs in: a changed loop may ask for memory without end, and would take the whole
/// run with it. Two at a time stay inside the limit of a local build.
const WITHIN: &str = "prlimit --data=1500000000 --";
const TOGETHER: &str = "2";
const USAGE: &str = "cargo xtask mutants --since REVISION | -p CRATE…";

/// Which code to change.
#[derive(Debug, PartialEq, Eq)]
enum Asked<'a> {
    /// What has changed since a revision.
    Since(&'a str),
    /// Whole crates.
    Crates(Vec<&'a str>),
}

impl<'a> Asked<'a> {
    fn read(args: &[&'a str]) -> Result<Asked<'a>> {
        match args {
            // A revision that looks like an option would be one for git.
            ["--since", revision] if !revision.starts_with('-') => Ok(Asked::Since(revision)),
            ["-p", ..] => args
                .chunks(2)
                .map(|pair| match pair {
                    ["-p", name] if !name.starts_with('-') => Ok(*name),
                    _ => bail!(USAGE),
                })
                .collect::<Result<_>>()
                .map(Asked::Crates),
            _ => bail!(USAGE),
        }
    }
}

pub(crate) fn run(run: &Runner, args: &[&str]) -> Result<()> {
    let asked = Asked::read(args)?;
    let folder = run.root.join(FOLDER);
    let copies = folder.join("copies");
    std::fs::create_dir_all(&copies).context(FOLDER)?;
    let mut command = vec!["mutants", "--no-shuffle", "--output", FOLDER];
    let diff = format!("{FOLDER}/changes.diff");
    match &asked {
        Asked::Since(revision) => {
            let changes = changes(&run.root, revision)?;
            if changes.is_empty() {
                println!("no Rust source has changed since {revision}");
                return Ok(());
            }
            std::fs::write(run.root.join(&diff), changes).context(diff.clone())?;
            command.extend(["--in-diff", &diff]);
        }
        Asked::Crates(names) => names.iter().for_each(|name| command.extend(["-p", name])),
    }
    let copies = copies
        .to_str()
        .context("the repository's path is not UTF-8")?;
    let runner = format!(
        "CARGO_TARGET_{}_UNKNOWN_LINUX_GNU_RUNNER",
        std::env::consts::ARCH.to_uppercase()
    );
    let within = [
        ("TMPDIR", copies),
        (&runner, WITHIN),
        ("NEXTEST_TEST_THREADS", TOGETHER),
    ];
    let status = run.cargo_status(&command, &within)?;
    // Survivors are to be read. They do not stop the work, as a run without a result does.
    if !matches!(status.code(), Some(0 | SURVIVORS | TIMEOUTS)) {
        bail!("cargo mutants: {status}");
    }
    let missed = folder.join("mutants.out/missed.txt");
    // Without it, none of the changes was one to mutate.
    let missed = std::fs::read_to_string(missed).unwrap_or_default();
    report(&missed)
}

/// The changes of the workspace's sources, as `cargo mutants` reads them.
fn changes(root: &Path, revision: &str) -> Result<Vec<u8>> {
    let range = format!("{revision}...HEAD");
    let output = Command::new("git")
        .args(["diff", &range, "--", "crates/*.rs", "sim/*.rs"])
        .current_dir(root)
        .output()
        .context("git")?;
    if !output.status.success() {
        bail!(
            "git diff {range}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
    Ok(output.stdout)
}

fn report(missed: &str) -> Result<()> {
    let count = missed.lines().count();
    println!("\n{count} changes that no test notices ({FOLDER}/mutants.out):\n{missed}");
    // Where GitHub shows a run's result.
    if let Some(summary) = std::env::var_os("GITHUB_STEP_SUMMARY") {
        let file = std::fs::File::options()
            .append(true)
            .create(true)
            .open(summary);
        let text = format!("### {count} changes that no test notices\n\n```\n{missed}```");
        writeln!(file.context("the run's summary")?, "{text}")?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_command_line() {
        let read = |args: &[&'static str]| Asked::read(args).expect("understood");
        assert_eq!(read(&["--since", "v0.2.9"]), Asked::Since("v0.2.9"));
        let crates = Asked::Crates(vec!["femtochess-otree", "femtochess-bounded"]);
        assert_eq!(
            read(&["-p", "femtochess-otree", "-p", "femtochess-bounded"]),
            crates
        );
        for wrong in [
            &[][..],
            &["--since"],
            &["--since", "--output=x"],
            &["-p"],
            &["-p", "a", "b"],
            &["-p", "--in-place"],
        ] {
            assert!(Asked::read(wrong).is_err(), "{wrong:?}");
        }
    }
}
