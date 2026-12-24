use flate2::{Compression, write::GzEncoder};
use std::{env, fs, io::Write, path::PathBuf};
fn main() {
    println!("cargo:rerun-if-changed=assets");
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR"));
    for name in ["roms.js", "roms.json", "sources.js", "webtorrent.js"] {
        let path = format!("../../tools/installer/{name}");
        println!("cargo:rerun-if-changed={path}");
        let mut gz = GzEncoder::new(Vec::new(), Compression::best());
        gz.write_all(&fs::read(path).expect("read ROM catalogue"))
            .expect("gzip");
        fs::write(out.join(name), gz.finish().expect("finish")).expect("asset");
    }
    for file in fs::read_dir("assets").expect("assets") {
        let file = file.expect("asset");
        let mut gz = GzEncoder::new(Vec::new(), Compression::best());
        gz.write_all(&fs::read(file.path()).expect("read asset"))
            .expect("gzip");
        fs::write(out.join(file.file_name()), gz.finish().expect("finish")).expect("asset");
    }
}
