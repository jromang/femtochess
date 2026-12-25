//! Compresses the page's files and writes the table that `src/assets.rs` serves: every file of
//! `assets/`, and those of the installer that the page shares.

use flate2::{Compression, write::GzEncoder};
use std::fmt::Write as _;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::{env, fs};

const INSTALLER: &str = "../../tools/installer";
const SHARED: [&str; 3] = ["roms.js", "roms.json", "sources.js"];

fn main() {
    println!("cargo:rerun-if-changed=assets");
    let mut files: Vec<(String, PathBuf)> = SHARED
        .iter()
        .map(|name| ((*name).to_owned(), Path::new(INSTALLER).join(name)))
        .collect();
    for (_, path) in &files {
        println!("cargo:rerun-if-changed={}", path.display());
    }
    walk(Path::new("assets"), "", &mut files);
    for (name, _) in &mut files {
        *name = match name.as_str() {
            "index.html" => "/".to_owned(),
            other => format!("/{other}"),
        };
    }
    files.sort();

    let out = PathBuf::from(env::var_os("OUT_DIR").expect("cargo should set OUT_DIR"));
    let mut table = String::from("[\n");
    for (i, (name, path)) in files.iter().enumerate() {
        let source = fs::read(path).expect("an asset should be readable");
        let mut gz = GzEncoder::new(Vec::new(), Compression::best());
        gz.write_all(&source).expect("a Vec should take the bytes");
        let body = gz.finish().expect("a Vec should take the bytes");
        fs::write(out.join(format!("{i}.gz")), &body).expect("OUT_DIR should be writable");
        let mut hash = DefaultHasher::new();
        body.hash(&mut hash);
        writeln!(
            table,
            "Asset {{ path: {name:?}, mime: {:?}, etag: {:?}, body: include_bytes!(concat!(env!(\"OUT_DIR\"), \"/{i}.gz\")) }},",
            mime(path),
            format!("\"{:016x}\"", hash.finish()),
        )
        .expect("a String should take the text");
    }
    table.push(']');
    fs::write(out.join("assets.rs"), table).expect("OUT_DIR should be writable");
}

/// Adds the files of `folder` under their path from `assets/`.
fn walk(folder: &Path, prefix: &str, files: &mut Vec<(String, PathBuf)>) {
    for entry in fs::read_dir(folder).expect("the assets' folder should be readable") {
        let path = entry.expect("an asset should be readable").path();
        let name = path.file_name().and_then(|name| name.to_str());
        let name = format!("{prefix}{}", name.expect("an asset's name should be UTF-8"));
        if path.is_dir() {
            walk(&path, &format!("{name}/"), files);
        } else if !name.ends_with(".d.ts") {
            // What is left out are the types, for the checker alone.
            files.push((name, path));
        }
    }
}

fn mime(path: &Path) -> &'static str {
    match path.extension().and_then(|extension| extension.to_str()) {
        Some("html") => "text/html; charset=utf-8",
        Some("js") => "text/javascript",
        Some("css") => "text/css",
        Some("json") => "application/json",
        Some("svg") => "image/svg+xml",
        Some("LICENSE") => "text/plain",
        _ => panic!("{} has no known type", path.display()),
    }
}
