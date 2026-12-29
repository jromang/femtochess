//! The crates' layers (ARCHITECTURE.md): a crate depends on crates of lower layers only.

use anyhow::{Result, bail};
use std::path::Path;

use toml::Table;

/// From the bottom up.
const LAYERS: [&[&str]; 8] = [
    &[
        "bounded",
        "http-server",
        "polyglot",
        "random",
        "retro-devices",
    ],
    &[
        "eboard-proto",
        "engines",
        "i18n",
        "m68k",
        "nn",
        "platform",
        "romset",
        "rv32",
        "sdpack",
    ],
    &[
        "board-logic",
        "core",
        "gaia",
        "maia3",
        "otree",
        "remote",
        "retro-cpu",
        "storage",
        "tablebase",
        "update",
        "wifi",
    ],
    &[
        "eboard-reader",
        "lichess",
        "puzzles",
        "retro",
        "tutor",
        "voice-commands",
    ],
    &[
        "audio",
        "bridge",
        "release-tool",
        "tools",
        "ui-model",
        "vintage-uci",
        "web",
    ],
    &["ui", "voice-recorder"],
    &["app"],
    &["sim"],
];

/// Only the tests, or nothing, depend on these: an optional dependency is one of a feature that
/// the tests alone turn on.
const ASIDE: [&str; 4] = ["bench", "rv32-sim", "test-support", "xtask"];

/// The crates that hold no drawing code.
const WITHOUT_SLINT: [&str; 2] = ["core", "ui-model"];

fn layer(name: &str) -> Option<usize> {
    LAYERS.iter().position(|layer| layer.contains(&name))
}

pub(crate) fn check(root: &Path, files: &[String]) -> Result<()> {
    let mut problems = Vec::new();
    for path in files {
        let folder = match path.strip_suffix("/Cargo.toml") {
            Some("sim") => "sim",
            Some(folder) => match folder.strip_prefix("crates/") {
                Some(name) => name,
                None => continue,
            },
            None => continue,
        };
        let manifest = crate::manifests::read(root, path)?;
        problems.extend(problems_of(folder, &manifest));
    }
    if problems.is_empty() {
        Ok(())
    } else {
        bail!(
            "the crates' layers (crates/xtask/src/layers.rs, ARCHITECTURE.md):\n  {}",
            problems.join("\n  ")
        )
    }
}

fn problems_of(name: &str, manifest: &Table) -> Vec<String> {
    if ASIDE.contains(&name) {
        return Vec::new();
    }
    let Some(own) = layer(name) else {
        return vec![format!("{name} has no layer")];
    };
    let dependencies = manifest
        .get("dependencies")
        .and_then(toml::Value::as_table)
        .into_iter()
        .flatten();
    let mut problems = Vec::new();
    for (dependency, how) in dependencies {
        if dependency == "slint" && WITHOUT_SLINT.contains(&name) {
            problems.push(format!("{name} does not draw, and depends on slint"));
        }
        let short = dependency.strip_prefix("femtochess-").unwrap_or(dependency);
        let is_optional = how.get("optional").and_then(toml::Value::as_bool) == Some(true);
        if ASIDE.contains(&short) {
            if !is_optional {
                problems.push(format!("{name} depends on {short} outside its tests"));
            }
        } else if layer(short).is_some_and(|other| other >= own) {
            problems.push(format!("{name} depends on {short}, which is not below it"));
        }
    }
    problems
}

#[cfg(test)]
mod tests {
    use super::*;

    fn problems(name: &str, manifest: &str) -> Vec<String> {
        problems_of(name, &manifest.parse().expect("TOML"))
    }

    #[test]
    fn dependencies_go_down() {
        let down = "[dependencies]\nfemtochess-core.workspace = true\nm68k.workspace = true";
        assert!(problems("ui-model", down).is_empty());
        let up = "[dependencies]\nfemtochess-app.workspace = true";
        assert_eq!(problems("core", up).len(), 1);
        let same = "[dependencies]\nfemtochess-gaia.workspace = true";
        assert_eq!(problems("core", same).len(), 1);
    }

    #[test]
    fn the_tests_support_is_for_tests() {
        let normal = "[dependencies]\nfemtochess-test-support.workspace = true";
        assert_eq!(problems("core", normal).len(), 1);
        let dev = "[dev-dependencies]\nfemtochess-test-support.workspace = true";
        assert!(problems("core", dev).is_empty());
        let optional =
            "[dependencies]\nfemtochess-rv32-sim = { workspace = true, optional = true }";
        assert!(problems("retro-cpu", optional).is_empty());
    }

    #[test]
    fn the_model_does_not_draw_and_a_new_crate_needs_a_layer() {
        let slint = "[dependencies]\nslint.workspace = true";
        assert_eq!(problems("ui-model", slint).len(), 1);
        assert!(problems("ui", slint).is_empty());
        assert_eq!(problems("novelty", "").len(), 1);
    }
}
