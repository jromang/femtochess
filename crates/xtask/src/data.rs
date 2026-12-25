//! The external data that some tests need: fetched from pinned addresses, checked, and kept in
//! `target/test-data/`, where `femtochess-test-support` finds it.

use anyhow::{Context, Result, bail};
use std::path::Path;
use std::process::Command;

use sha2::{Digest, Sha256};
use toml::{Table, Value};

const FOLDER: &str = "target/test-data";
const MANIFEST: &str = "crates/xtask/test-data.toml";
const PACK: &str = "tools/installer/sd-pack.json";

struct File {
    path: String,
    url: String,
    sha256: String,
}

pub(crate) fn fetch(root: &Path) -> Result<()> {
    let manifest: Table = read(root, MANIFEST)?.parse().context(MANIFEST)?;
    let folder = root.join(FOLDER);
    let mut files = pack_files(root, &manifest)?;
    for entry in entries(&manifest, "file") {
        files.push(File {
            path: field(entry, "path")?,
            url: field(entry, "url")?,
            sha256: field(entry, "sha256")?,
        });
    }
    for file in &files {
        download(&folder, file)?;
    }
    for entry in entries(&manifest, "git") {
        checkout(
            &folder.join(field(entry, "path")?),
            &field(entry, "url")?,
            &field(entry, "commit")?,
        )?;
    }
    println!("the tests' data is in {FOLDER}");
    Ok(())
}

fn read(root: &Path, path: &str) -> Result<String> {
    std::fs::read_to_string(root.join(path)).with_context(|| path.to_string())
}

fn entries<'a>(manifest: &'a Table, kind: &str) -> impl Iterator<Item = &'a Value> {
    manifest
        .get(kind)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
}

fn field(entry: &Value, name: &str) -> Result<String> {
    entry
        .get(name)
        .and_then(Value::as_str)
        .map(String::from)
        .with_context(|| format!("{MANIFEST}: an entry has no `{name}`"))
}

/// The files of the named items of the card's pack.
fn pack_files(root: &Path, manifest: &Table) -> Result<Vec<File>> {
    let pack: serde_json::Value = serde_json::from_str(&read(root, PACK)?).context(PACK)?;
    let mut files = Vec::new();
    for id in entries(manifest, "pack").filter_map(Value::as_str) {
        let item = pack["items"]
            .as_array()
            .and_then(|items| items.iter().find(|item| item["id"] == id))
            .with_context(|| format!("{PACK}: no item `{id}`"))?;
        for file in item["files"].as_array().into_iter().flatten() {
            let text = |name: &str| {
                file[name]
                    .as_str()
                    .map(String::from)
                    .with_context(|| format!("{PACK}: a file of `{id}` has no `{name}`"))
            };
            files.push(File {
                path: text("path")?,
                url: text("url")?,
                sha256: text("sha256")?,
            });
        }
    }
    Ok(files)
}

fn hash(path: &Path) -> Option<String> {
    let bytes = std::fs::read(path).ok()?;
    let digest = Sha256::digest(&bytes);
    Some(digest.iter().map(|byte| format!("{byte:02x}")).collect())
}

fn download(folder: &Path, file: &File) -> Result<()> {
    let path = folder.join(&file.path);
    if hash(&path).as_ref() == Some(&file.sha256) {
        return Ok(());
    }
    println!("{}", file.url);
    let parent = path.parent().unwrap_or(folder);
    std::fs::create_dir_all(parent).with_context(|| parent.display().to_string())?;
    let part = path.with_extension("part");
    run(Command::new("curl")
        .args(["-fsSL", "--retry", "3", "-A", "FemtoChess", "-o"])
        .arg(&part)
        .arg(&file.url))?;
    if hash(&part).as_ref() != Some(&file.sha256) {
        bail!("{}: not the pinned file", file.url);
    }
    std::fs::rename(&part, &path).with_context(|| path.display().to_string())
}

/// One commit, without its history. Its hash vouches for the content.
fn checkout(folder: &Path, url: &str, commit: &str) -> Result<()> {
    let git = |args: &[&str]| run(Command::new("git").arg("-C").arg(folder).args(args));
    let head = Command::new("git")
        .arg("-C")
        .arg(folder)
        .args(["rev-parse", "--verify", "--quiet", "refs/heads/pinned"])
        .output();
    if folder.join(".git").exists()
        && head.is_ok_and(|o| String::from_utf8_lossy(&o.stdout).trim() == commit)
    {
        return Ok(());
    }
    println!("{url} at {commit}");
    std::fs::create_dir_all(folder).with_context(|| folder.display().to_string())?;
    git(&["init", "--quiet"])?;
    git(&["fetch", "--quiet", "--depth", "1", url, commit])?;
    git(&["checkout", "--quiet", "-B", "pinned", "FETCH_HEAD"])
}

fn run(command: &mut Command) -> Result<()> {
    let name = command.get_program().to_string_lossy().into_owned();
    match command.status() {
        Ok(status) if status.success() => Ok(()),
        Ok(status) => bail!("{name}: {status}"),
        Err(e) => bail!("{name} did not start: {e}"),
    }
}
