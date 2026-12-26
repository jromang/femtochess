//! The work that `cargo xtask bench` measures, in instructions and not in time: the same program
//! counts the same on a busy computer as on an idle one, so that two releases can be compared.
//!
//! ```sh
//! femtochess-bench list [--data | --full]   # the cases' names
//! femtochess-bench run CASE ROUNDS          # does a case's work ROUNDS times
//! ```
//!
//! What counts them is outside (Valgrind). It runs a case with one round and with two: the
//! difference is a round, without what is done once (the start, the weights read, the caches
//! filled).
//!
//! The figures are those of a PC's instructions. They say that a kernel does more work than it did,
//! not how long the board takes: docs/book/board/campaign.md is for that.

mod cores;
mod engines;
mod kernels;
mod view;

use std::process::ExitCode;

use anyhow::{Context as _, Result, bail};

/// A case's work, once what it needs is ready.
type Round = Box<dyn FnMut() -> Result<()>>;

/// What a case needs from outside the repository, as the tests do.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Needs {
    Nothing,
    /// What `cargo xtask data` fetches.
    Data,
    /// The vintage machines' ROMs.
    Roms,
}

/// A name, `group/what`, and what makes its round.
struct Case {
    name: String,
    needs: Needs,
    prepare: Box<dyn Fn() -> Result<Round>>,
}

impl Case {
    fn new(name: &str, needs: Needs, prepare: impl Fn() -> Result<Round> + 'static) -> Case {
        Case {
            name: name.into(),
            needs,
            prepare: Box::new(prepare),
        }
    }
}

fn cases() -> Vec<Case> {
    let mut cases = kernels::cases();
    cases.extend(engines::cases());
    cases.extend(cores::cases());
    cases.extend(view::cases());
    cases
}

fn list(most: Needs) {
    for case in cases().iter().filter(|case| case.needs <= most) {
        println!("{}", case.name);
    }
}

fn run(name: &str, rounds: &str) -> Result<()> {
    let rounds: u32 = rounds.parse().context("the rounds")?;
    let cases = cases();
    let case = cases.iter().find(|case| case.name == name);
    let mut round = (case.with_context(|| format!("no case {name}"))?.prepare)()?;
    for _ in 0..rounds {
        round()?;
    }
    Ok(())
}

fn command(args: &[&str]) -> Result<()> {
    match args {
        ["list"] => list(Needs::Nothing),
        ["list", "--data"] => list(Needs::Data),
        ["list", "--full"] => list(Needs::Roms),
        ["run", name, rounds] => run(name, rounds)?,
        _ => bail!("usage: femtochess-bench list [--data | --full] | run CASE ROUNDS"),
    }
    Ok(())
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match command(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(problem) => {
            eprintln!("{problem:#}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;

    #[test]
    fn each_case_has_a_name_of_its_own() {
        let cases = cases();
        let names: BTreeSet<&str> = cases.iter().map(|case| case.name.as_str()).collect();
        assert_eq!(names.len(), cases.len());
        // A record is a table with commas between its cells.
        assert!(names.iter().all(|name| !name.contains([',', '\n'])));
    }

    #[test]
    fn the_cases_that_need_nothing_run() -> Result<()> {
        for case in cases() {
            if case.needs == Needs::Nothing {
                (case.prepare)()
                    .and_then(|mut round| round())
                    .with_context(|| case.name.clone())?;
            }
        }
        Ok(())
    }
}
