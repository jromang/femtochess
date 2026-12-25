//! The lint policy reaches every crate: Cargo inherits nothing by itself.

use anyhow::{Context, Result, bail};
use std::path::Path;

use toml::Table;

/// The four workspaces: the host's, the board's, the emulator's parts and the fuzz targets.
pub(crate) const WORKSPACES: [&str; 4] = [".", "boards/corep4x", "tools/esp-emu/parts", "fuzz"];

/// Every package takes its workspace's lints, and the workspaces' tables agree.
pub(crate) fn check(root: &Path, files: &[String]) -> Result<()> {
    let mut problems = Vec::new();
    let policy = lints(&read(root, "Cargo.toml")?);
    for path in files.iter().filter(|p| p.ends_with("Cargo.toml")) {
        let manifest = read(root, path)?;
        let inherits = manifest
            .get("lints")
            .and_then(|l| l.get("workspace"))
            .and_then(toml::Value::as_bool)
            == Some(true);
        if manifest.contains_key("package") && !inherits {
            problems.push(format!("{path}: no `[lints] workspace = true`"));
        }
        if manifest.contains_key("workspace") && path != "Cargo.toml" {
            let own = lints(&manifest);
            for (lint, level) in &policy {
                // The board's drivers, the emulator's parts and the fuzzer's are where `unsafe` lives.
                if lint != "rust.unsafe_code" && !own.contains(&(lint.clone(), level.clone())) {
                    problems.push(format!("{path}: the root manifest has {lint} = {level}"));
                }
            }
        }
    }
    if problems.is_empty() {
        Ok(())
    } else {
        bail!(
            "the lint policy is not the same everywhere:\n  {}",
            problems.join("\n  ")
        )
    }
}

pub(crate) fn read(root: &Path, path: &str) -> Result<Table> {
    std::fs::read_to_string(root.join(path))
        .with_context(|| path.to_string())?
        .parse()
        .with_context(|| path.to_string())
}

/// A workspace's lints as `tool.lint` and their level.
fn lints(manifest: &Table) -> Vec<(String, String)> {
    let Some(tools) = manifest
        .get("workspace")
        .and_then(|w| w.get("lints"))
        .and_then(toml::Value::as_table)
    else {
        return Vec::new();
    };
    tools
        .iter()
        .filter_map(|(tool, lints)| Some((tool, lints.as_table()?)))
        .flat_map(|(tool, lints)| {
            lints
                .iter()
                .map(move |(lint, level)| (format!("{tool}.{lint}"), level.to_string()))
        })
        .collect()
}
