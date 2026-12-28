//! Compresses the page's files and writes the table that `src/assets.rs` serves: every file of
//! `assets/`, and those of the installer that the page shares.

use flate2::read::GzDecoder;
use std::fmt::Write as _;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{Error, Read as _, Result};
use std::path::{Path, PathBuf};
use std::{env, fs};

const INSTALLER: &str = "../../tools/installer";
const SHARED: [&str; 4] = ["roms.js", "roms.json", "chessmachine.js", "sources.js"];

fn main() -> Result<()> {
    println!("cargo:rerun-if-changed=assets");
    let mut files = Vec::new();
    for name in SHARED {
        let path = Path::new(INSTALLER).join(name);
        println!("cargo:rerun-if-changed={}", path.display());
        files.push((format!("/{name}"), path));
    }
    walk(Path::new("assets"), "/", &mut files)?;
    // The server looks a path up by dichotomy.
    files.sort();

    let out = PathBuf::from(env::var_os("OUT_DIR").ok_or_else(|| Error::other("no OUT_DIR"))?);
    let mut table = String::from("[\n");
    for (i, (served, path)) in files.iter().enumerate() {
        let source = fs::read(path)?;
        let mut body = Vec::new();
        zopfli::compress(
            zopfli::Options::default(),
            zopfli::Format::Gzip,
            &source[..],
            &mut body,
        )?;
        // The firmware serves these bytes straight from flash.
        let mut decoded = Vec::with_capacity(source.len());
        GzDecoder::new(&body[..]).read_to_end(&mut decoded)?;
        if decoded != source {
            return Err(Error::other(format!(
                "gzip mismatch for {}",
                path.display()
            )));
        }
        fs::write(out.join(format!("{i}.gz")), &body)?;
        let mut hash = DefaultHasher::new();
        body.hash(&mut hash);
        let (mime, etag) = (mime(path)?, format!("\"{:016x}\"", hash.finish()));
        writeln!(
            table,
            "Asset {{ path: {served:?}, mime: {mime:?}, etag: {etag:?}, \
             body: include_bytes!(concat!(env!(\"OUT_DIR\"), \"/{i}.gz\")) }},",
        )
        .map_err(Error::other)?;
    }
    table.push(']');
    fs::write(out.join("assets.rs"), table)
}

/// Adds the files of `folder`, each under the path it is served at.
fn walk(folder: &Path, prefix: &str, files: &mut Vec<(String, PathBuf)>) -> Result<()> {
    for entry in fs::read_dir(folder)? {
        let path = entry?.path();
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        if path.is_dir() {
            walk(&path, &format!("{prefix}{name}/"), files)?;
        } else if path == Path::new("assets/index.html") {
            files.push(("/".to_owned(), path));
        } else if !name.ends_with(".d.ts") && !name.starts_with('.') {
            // Neither the scripts' types, for their checker alone, nor what an editor hides there.
            files.push((format!("{prefix}{name}"), path));
        }
    }
    Ok(())
}

fn mime(path: &Path) -> Result<&'static str> {
    match path.extension().and_then(|extension| extension.to_str()) {
        Some("html") => Ok("text/html; charset=utf-8"),
        Some("js") => Ok("text/javascript"),
        Some("css") => Ok("text/css"),
        Some("json") => Ok("application/json"),
        Some("svg") => Ok("image/svg+xml"),
        Some("LICENSE") => Ok("text/plain"),
        _ => Err(Error::other(format!(
            "{} has no known type",
            path.display()
        ))),
    }
}
