//! The external data that some tests need: fetched from pinned addresses, checked, and kept in
//! `target/test-data/`, where `femtochess-test-support` finds it.

use anyhow::{Context, Result, bail};
use std::io::Write as _;
use std::path::Path;
use std::process::{Command, Stdio};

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
    for entry in entries(&manifest, "heads") {
        heads(&folder, &Heads::read(entry)?)?;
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
    Some(hex(&Sha256::digest(&bytes)))
}

fn hex(digest: &[u8]) -> String {
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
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

/// The first `bytes` bytes of each file of a folder of a GitHub repository: a sample of a suite
/// whose files are long lists of cases, too big to fetch whole.
#[derive(Debug)]
struct Heads {
    path: String,
    /// `owner/name`.
    repository: String,
    commit: String,
    folder: String,
    bytes: u64,
    /// The empty files, which have no first byte to ask for.
    skip: Vec<String>,
    /// Of every file's name, length and head, in the order of the names.
    sha256: String,
}

impl Heads {
    fn read(entry: &Value) -> Result<Self> {
        Ok(Self {
            path: field(entry, "path")?,
            repository: field(entry, "repository")?,
            commit: field(entry, "commit")?,
            folder: field(entry, "folder")?,
            bytes: entry
                .get("bytes")
                .and_then(Value::as_integer)
                .and_then(|bytes| u64::try_from(bytes).ok())
                .filter(|bytes| *bytes > 0)
                .with_context(|| format!("{MANIFEST}: an entry has no `bytes`"))?,
            skip: entry
                .get("skip")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .map(String::from)
                .collect(),
            sha256: field(entry, "sha256")?,
        })
    }

    /// What the folder holds, written beside it once its content has been checked.
    fn stamp(&self) -> String {
        let Self {
            repository,
            commit,
            folder,
            bytes,
            sha256,
            ..
        } = self;
        format!("{repository} {commit} {folder} {bytes} {sha256}\n")
    }

    /// The files' names, from the commit's tree: git checks it against the commit's hash.
    fn names(&self, scratch: &Path) -> Result<Vec<String>> {
        let git = |args: &[&str]| {
            let mut command = Command::new("git");
            command.arg("-C").arg(scratch).args(args);
            command
        };
        let url = format!("https://github.com/{}.git", self.repository);
        run(&mut git(&["init", "--quiet"]))?;
        run(&mut git(&[
            "fetch",
            "--quiet",
            "--depth=1",
            "--filter=blob:none",
            &url,
            &self.commit,
        ]))?;
        let tree = format!("{}:{}", self.commit, self.folder);
        let output = git(&["ls-tree", "-z", &tree])
            .output()
            .context("git did not start")?;
        if !output.status.success() {
            bail!("git ls-tree {tree}: {}", output.status);
        }
        let text = String::from_utf8(output.stdout).context("a file's name")?;
        // `mode type hash<TAB>name`
        let mut names: Vec<String> = text
            .split_terminator('\0')
            .filter_map(|line| line.split_once('\t'))
            .filter(|(kind, _)| kind.contains(" blob "))
            .map(|(_, name)| name.to_string())
            .filter(|name| !name.starts_with('.') && !self.skip.contains(name))
            .collect();
        names.sort();
        Ok(names)
    }

    /// One transfer for each file, as curl reads them from its standard input.
    fn transfers(&self, names: &[String], into: &Path) -> String {
        let base = format!(
            "https://raw.githubusercontent.com/{}/{}/{}",
            self.repository, self.commit, self.folder
        );
        names
            .iter()
            .map(|name| {
                let output = into.join(name);
                format!(
                    "url = \"{base}/{}\"\noutput = \"{}\"\n",
                    name.replace(' ', "%20"),
                    output.display()
                )
            })
            .collect()
    }
}

fn heads(folder: &Path, heads: &Heads) -> Result<()> {
    let path = folder.join(&heads.path);
    let stamp = path.with_extension("pinned");
    if path.is_dir() && std::fs::read_to_string(&stamp).is_ok_and(|text| text == heads.stamp()) {
        return Ok(());
    }
    println!(
        "https://github.com/{} at {}: the first {} KB of each file of {}",
        heads.repository,
        heads.commit,
        heads.bytes / 1024,
        heads.folder
    );
    let part = path.with_extension("part");
    let tree = path.with_extension("tree");
    for scratch in [&part, &tree] {
        remove(scratch)?;
        std::fs::create_dir_all(scratch).with_context(|| scratch.display().to_string())?;
    }
    let names = heads.names(&tree)?;
    remove(&tree)?;
    let mut curl = Command::new("curl")
        .args(["-fsSL", "--retry", "5", "-A", "FemtoChess"])
        .args(["--parallel", "--parallel-max", "16", "--config", "-"])
        .args(["--range", &format!("0-{}", heads.bytes - 1)])
        .stdin(Stdio::piped())
        .spawn()
        .context("curl did not start")?;
    if let Some(mut input) = curl.stdin.take() {
        input
            .write_all(heads.transfers(&names, &part).as_bytes())
            .context("curl's list of files")?;
    }
    let status = curl.wait().context("curl")?;
    if !status.success() {
        bail!("curl: {status}");
    }
    let mut digest = Sha256::new();
    for name in &names {
        let head = std::fs::read(part.join(name)).with_context(|| name.clone())?;
        digest.update(format!("{name} {}\n", head.len()));
        digest.update(&head);
    }
    let found = hex(&digest.finalize());
    if found != heads.sha256 {
        bail!("{}: not the pinned files, but {found}", heads.path);
    }
    remove(&path)?;
    std::fs::rename(&part, &path).with_context(|| path.display().to_string())?;
    std::fs::write(&stamp, heads.stamp()).with_context(|| stamp.display().to_string())
}

/// A folder of the downloaded data, if it is there.
fn remove(folder: &Path) -> Result<()> {
    if folder.exists() {
        std::fs::remove_dir_all(folder).with_context(|| folder.display().to_string())?;
    }
    Ok(())
}

fn run(command: &mut Command) -> Result<()> {
    let name = command.get_program().to_string_lossy().into_owned();
    match command.status() {
        Ok(status) if status.success() => Ok(()),
        Ok(status) => bail!("{name}: {status}"),
        Err(e) => bail!("{name} did not start: {e}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sample_asks_for_each_file_and_its_stamp_changes_with_what_is_pinned() {
        let heads = Heads {
            path: "suite".into(),
            repository: "owner/name".into(),
            commit: "c0".into(),
            folder: "v1".into(),
            bytes: 10,
            skip: Vec::new(),
            sha256: "ab".into(),
        };
        let names = ["cb 00.json".to_string()];
        assert_eq!(
            heads.transfers(&names, Path::new("/data")),
            "url = \"https://raw.githubusercontent.com/owner/name/c0/v1/cb%2000.json\"\n\
             output = \"/data/cb 00.json\"\n"
        );
        let stamp = heads.stamp();
        let longer = Heads { bytes: 11, ..heads };
        assert_ne!(stamp, longer.stamp());
    }
}
