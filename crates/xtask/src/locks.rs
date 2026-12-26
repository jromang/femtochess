//! The host's and the board's lock files: what the shared crates bring is the same on both, so that
//! the simulator's tests hold for the firmware.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use anyhow::{Context, Result, bail};
use toml::Table;

const HOST: &str = "Cargo.lock";
const BOARD: &str = "boards/corep4x/Cargo.lock";

pub(crate) fn check(root: &Path) -> Result<()> {
    let host = Lock::parse(&crate::manifests::read(root, HOST)?).context(HOST)?;
    let board = Lock::parse(&crate::manifests::read(root, BOARD)?).context(BOARD)?;
    let differences = differences(&host, &board);
    if differences.is_empty() {
        return Ok(());
    }
    bail!(
        "{HOST} and {BOARD} differ on what the shared crates use:\n  {}",
        differences.join("\n  ")
    )
}

/// A package's name and version.
type Package = (String, String);

/// What a lock file says of a package.
#[derive(Debug)]
struct Locked {
    /// A crate of the repository's.
    ours: bool,
    /// As the lock file writes them: a name, with its version where it has several.
    dependencies: Vec<String>,
}

#[derive(Debug)]
struct Lock(BTreeMap<Package, Locked>);

impl Lock {
    fn parse(file: &Table) -> Result<Lock> {
        let packages = file.get("package").and_then(toml::Value::as_array);
        let mut lock = BTreeMap::new();
        for package in packages.context("no packages")? {
            let text = |key: &str| package.get(key).and_then(toml::Value::as_str);
            let name = text("name").context("a package without a name")?;
            let version = text("version").context("a package without a version")?;
            let dependencies = package.get("dependencies").and_then(toml::Value::as_array);
            let dependencies = dependencies.into_iter().flatten();
            let locked = Locked {
                ours: text("source").is_none(),
                dependencies: dependencies
                    .filter_map(toml::Value::as_str)
                    .map(String::from)
                    .collect(),
            };
            lock.insert((name.into(), version.into()), locked);
        }
        Ok(Lock(lock))
    }

    fn versions(&self, name: &str) -> impl Iterator<Item = &str> {
        let named = self.0.keys().filter(move |(own, _)| own == name);
        named.map(|(_, version)| version.as_str())
    }

    /// The package that a dependency names.
    fn find(&self, dependency: &str) -> Option<&Package> {
        let mut words = dependency.split(' ');
        let (name, version) = (words.next()?, words.next());
        let fits = |own: &str| version.is_none_or(|version| version == own);
        self.0.keys().find(|(own, v)| own == name && fits(v))
    }

    /// The packages that `from` need, themselves among them.
    fn reached<'a>(&'a self, mut from: Vec<&'a Package>) -> BTreeSet<Package> {
        let mut reached = BTreeSet::new();
        while let Some(package) = from.pop() {
            if !reached.insert(package.clone()) {
                continue;
            }
            let dependencies = self.0.get(package).into_iter();
            let dependencies = dependencies.flat_map(|locked| &locked.dependencies);
            from.extend(dependencies.filter_map(|name| self.find(name)));
        }
        reached
    }
}

/// The packages that the crates of both workspaces use on the board, of which the host has another
/// version where Cargo would hold one only.
fn differences(host: &Lock, board: &Lock) -> Vec<String> {
    let ours = |package: &&Package| {
        let crate_of = |lock: &Lock| lock.0.get(*package).is_some_and(|locked| locked.ours);
        crate_of(board) && crate_of(host)
    };
    let shared = board.0.keys().filter(ours).collect();
    let mut differences = Vec::new();
    for (name, version) in board.reached(shared) {
        let same = |other: &&str| compatible(other) == compatible(&version);
        if let Some(other) = host.versions(&name).find(same)
            && other != version
        {
            differences.push(format!(
                "{name}: {other} for the host, {version} on the board"
            ));
        }
    }
    differences
}

/// The part of a version that its compatible ones share.
fn compatible(version: &str) -> &str {
    let mut end = 0;
    for number in version.split('.') {
        end += number.len();
        if number != "0" {
            break;
        }
        end += 1;
    }
    &version[..end.min(version.len())]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A lock file of packages: a name, a version, whether it is ours, its dependencies.
    fn lock(packages: &[(&str, &str, bool, &[&str])]) -> Lock {
        let package = |(name, version, ours, dependencies): &(&str, &str, bool, &[&str])| {
            let source = if *ours { "" } else { "source = 'registry'" };
            format!(
                "[[package]]\nname = '{name}'\nversion = '{version}'\n{source}\n\
                 dependencies = {dependencies:?}\n"
            )
        };
        let text: String = packages.iter().map(package).collect();
        Lock::parse(&text.parse().expect("TOML")).expect("a lock file")
    }

    #[test]
    fn what_a_shared_crate_brings_is_the_same() {
        let board = lock(&[
            ("core", "0.1.0", true, &["chess"]),
            ("chess", "0.3.1", false, &["bits"]),
            ("bits", "2.4.0", false, &[]),
            ("firmware", "0.1.0", true, &["idf"]),
            ("idf", "1.0.0", false, &[]),
        ]);
        assert!(differences(&board, &board).is_empty());
        let host = lock(&[
            ("core", "0.1.0", true, &["chess"]),
            ("chess", "0.3.1", false, &["bits"]),
            ("bits", "2.5.0", false, &[]),
            ("idf", "1.2.0", false, &[]),
        ]);
        let found = differences(&host, &board);
        assert_eq!(found, ["bits: 2.5.0 for the host, 2.4.0 on the board"]);
    }

    #[test]
    fn versions_that_live_together_are_not_compared() {
        let board = lock(&[
            ("core", "0.1.0", true, &["bits 0.4.1"]),
            ("bits", "0.4.1", false, &[]),
            ("bits", "0.5.0", false, &[]),
        ]);
        let host = lock(&[
            ("core", "0.1.0", true, &["bits"]),
            ("bits", "0.5.9", false, &[]),
        ]);
        assert!(differences(&host, &board).is_empty());
    }

    #[test]
    fn a_version_is_compatible_up_to_its_first_number() {
        for (version, part) in [
            ("1.4.2", "1"),
            ("0.4.2", "0.4"),
            ("0.0.7", "0.0.7"),
            ("10.0.0", "10"),
            ("0.0.0", "0.0.0"),
        ] {
            assert_eq!(compatible(version), part);
        }
    }
}
