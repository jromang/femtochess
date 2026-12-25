//! The fuzz targets of `fuzz/`, built with the board's nightly and run one after the other.

use anyhow::{Context, Result, bail, ensure};
use std::path::Path;

use crate::{Runner, manifests};

const FOLDER: &str = "fuzz";
const SECONDS: u32 = 60;
/// The tables' format has no writer here: their target starts from those of `cargo xtask data`.
const TABLES: &str = "target/test-data/tablebases/syzygy";

/// What the command line asks for.
#[derive(Debug, PartialEq, Eq)]
struct Asked<'a> {
    /// None: every target.
    target: Option<&'a str>,
    seconds: u32,
}

impl<'a> Asked<'a> {
    fn read(args: &[&'a str]) -> Result<Asked<'a>> {
        let mut asked = Asked {
            target: None,
            seconds: SECONDS,
        };
        let mut args = args.iter();
        while let Some(&arg) = args.next() {
            match arg {
                "--seconds" => {
                    let seconds = args.next().context("--seconds takes a number")?;
                    asked.seconds = seconds.parse().context("--seconds takes a number")?;
                }
                target if asked.target.is_none() && !target.starts_with('-') => {
                    asked.target = Some(target);
                }
                other => bail!("cargo xtask fuzz [TARGET] [--seconds N]: not {other}"),
            }
        }
        Ok(asked)
    }
}

/// The targets, by name: a file each.
fn targets(root: &Path) -> Result<Vec<String>> {
    let folder = root.join(FOLDER).join("targets");
    let mut targets = Vec::new();
    for entry in std::fs::read_dir(&folder).with_context(|| folder.display().to_string())? {
        let path = entry?.path();
        if let Some(name) = path.file_stem().and_then(|name| name.to_str()) {
            targets.push(name.to_string());
        }
    }
    targets.sort();
    Ok(targets)
}

/// The board's toolchain: a nightly, which the instrumentation needs.
fn toolchain(root: &Path) -> Result<String> {
    let path = "boards/corep4x/rust-toolchain.toml";
    manifests::read(root, path)?
        .get("toolchain")
        .and_then(|toolchain| toolchain.get("channel")?.as_str())
        .map(|channel| format!("+{channel}"))
        .with_context(|| format!("{path}: no channel"))
}

/// Runs a target, or all of them, for some seconds each. The corpus grows in `fuzz/corpus/`, and
/// an input that fails stays in `fuzz/artifacts/`.
pub(crate) fn run(run: &Runner, args: &[&str]) -> Result<()> {
    let asked = Asked::read(args)?;
    let mut targets = targets(&run.root)?;
    if let Some(one) = asked.target {
        targets.retain(|target| target == one);
        ensure!(!targets.is_empty(), "no target {one} in fuzz/targets/");
    }
    let toolchain = toolchain(&run.root)?;
    // The prebuilt cargo-fuzz builds for its own system, musl, whose static library the address
    // sanitizer refuses.
    let system = format!("{}-unknown-linux-gnu", std::env::consts::ARCH);
    let mut build = vec![toolchain.as_str(), "fuzz", "build", "--target", &system];
    build.extend(asked.target);
    run.cargo_args_in(".", &build)?;
    let seconds = format!("-max_total_time={}", asked.seconds);
    for target in &targets {
        let corpus = format!("{FOLDER}/corpus/{target}");
        std::fs::create_dir_all(run.root.join(&corpus)).context(corpus.clone())?;
        let seeds = format!("{FOLDER}/seeds/{target}");
        let mut command = vec![toolchain.as_str(), "fuzz", "run", "--target", &system];
        command.extend([target.as_str(), &corpus]);
        // The corpus is written; what follows it is only read.
        for folder in [seeds.as_str(), TABLES] {
            if (folder != TABLES || target == "tablebases") && run.root.join(folder).is_dir() {
                command.push(folder);
            }
        }
        command.extend(["--", &seconds]);
        // One allocation of 80 MB, or 10 seconds on an input, is a fault: the board has 32 MB.
        command.extend(["-max_len=65536", "-timeout=10", "-rss_limit_mb=2048"]);
        command.extend(["-malloc_limit_mb=80", "-print_final_stats=1"]);
        run.cargo_args_in(".", &command)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_target_and_a_time_in_any_order() {
        let asked = |target, seconds| Asked { target, seconds };
        let read = |args: &[&'static str]| Asked::read(args).expect("understood");
        assert_eq!(read(&[]), asked(None, SECONDS));
        assert_eq!(read(&["pgn"]), asked(Some("pgn"), SECONDS));
        assert_eq!(read(&["--seconds", "5", "pgn"]), asked(Some("pgn"), 5));
        assert_eq!(read(&["pgn", "--seconds", "5"]), asked(Some("pgn"), 5));
        for wrong in [
            &["--seconds"][..],
            &["--seconds", "x"],
            &["a", "b"],
            &["-x"],
        ] {
            assert!(Asked::read(wrong).is_err(), "{wrong:?}");
        }
    }

    #[test]
    fn every_target_is_declared_and_has_seeds() {
        let root = crate::root().expect("the repository");
        let manifest = manifests::read(&root, "fuzz/Cargo.toml").expect("the manifest");
        let mut declared: Vec<&str> = manifest["bin"]
            .as_array()
            .expect("targets")
            .iter()
            .filter_map(|bin| bin["name"].as_str())
            .collect();
        declared.sort_unstable();
        let targets = targets(&root).expect("the folder");
        assert_eq!(declared, targets);
        for target in targets.iter().filter(|&target| target != "tablebases") {
            assert!(root.join("fuzz/seeds").join(target).is_dir(), "{target}");
        }
        assert!(toolchain(&root).is_ok_and(|name| name.starts_with("+nightly-")));
    }
}
