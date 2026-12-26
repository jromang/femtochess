//! The tables of the vintage machines, generated from the manifest `catalogue/*.toml`.
//!
//! They are checked in rather than made by build scripts: three crates, the installer and its page
//! read them, a build stays as short as it was, and a review shows what a change to the manifest
//! does. `cargo xtask policy` compares them.

mod manifest;
mod render;

use anyhow::{Context, Result, bail};
use std::path::Path;

use manifest::Catalogue;

/// A generated file, and what it holds for a manifest.
type Output = (&'static str, fn(&Catalogue) -> Result<String>);

const OUTPUTS: [Output; 3] = [
    ("crates/core/src/vintage/programs.rs", |catalogue| {
        Ok(render::programs(catalogue))
    }),
    ("crates/retro/src/rom/catalogue.rs", |catalogue| {
        Ok(render::roms(catalogue))
    }),
    ("tools/installer/roms.json", render::installer),
];

/// Whether a file is one that `cargo xtask generate` writes.
pub(crate) fn is_generated(path: &str) -> bool {
    OUTPUTS.iter().any(|(output, _)| *output == path)
}

/// Writes the tables.
pub(crate) fn generate(root: &Path) -> Result<()> {
    let catalogue = manifest::read(root)?;
    for (path, render) in OUTPUTS {
        std::fs::write(root.join(path), render(&catalogue)?).context(path)?;
    }
    Ok(())
}

/// The tables are those that the manifest gives.
pub(crate) fn check(root: &Path) -> Result<()> {
    let catalogue = manifest::read(root)?;
    let mut old = Vec::new();
    for (path, render) in OUTPUTS {
        let stored = std::fs::read_to_string(root.join(path)).context(path)?;
        if stored != render(&catalogue)? {
            old.push(path);
        }
    }
    if !old.is_empty() {
        bail!(
            "not what catalogue/ gives (cargo xtask generate writes them):\n  {}",
            old.join("\n  ")
        );
    }
    Ok(())
}
