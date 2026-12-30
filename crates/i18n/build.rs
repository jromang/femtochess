//! Lists the messages of the English file, the reference, with their variables: `message!`
//! checks every use against the list when it is compiled.

use std::collections::BTreeMap;
use std::error::Error;
use std::fmt::Write as _;
use std::path::PathBuf;

use fluent_syntax::ast;

#[path = "src/variables.rs"]
mod variables;

const ENGLISH: &str = "locales/en.ftl";

fn main() -> Result<(), Box<dyn Error>> {
    // Match the board's linker. Host build dependencies (including the font
    // generator) still need the original sources even when cross-compiling.
    println!("cargo:rustc-check-cfg=cfg(packed_assets)");
    if std::env::var("CARGO_CFG_TARGET_OS")? == "espidf" && std::env::var("PROFILE")? == "release" {
        println!("cargo:rustc-cfg=packed_assets");
    }
    println!("cargo:rerun-if-changed={ENGLISH}");
    println!("cargo:rerun-if-changed=src/variables.rs");
    let mut source = std::fs::read_to_string(ENGLISH)?;
    for path in [
        "locales/battery/en.ftl",
        "locales/books/en.ftl",
        "locales/clock/en.ftl",
    ] {
        println!("cargo:rerun-if-changed={path}");
        source.push('\n');
        source.push_str(&std::fs::read_to_string(path)?);
    }
    #[cfg(feature = "desktop")]
    let source = {
        let desktop = "locales/desktop/en.ftl";
        println!("cargo:rerun-if-changed={desktop}");
        format!("{source}\n{}", std::fs::read_to_string(desktop)?)
    };
    let resource = fluent_syntax::parser::parse(source.as_str())
        .map_err(|(_, errors)| format!("{ENGLISH}: {errors:?}"))?;
    // In the order of their names: they are looked up by halves.
    let messages: BTreeMap<&str, _> = resource
        .body
        .iter()
        .filter_map(|entry| match entry {
            ast::Entry::Message(m) => Some((m.id.name, variables::of(m.value.as_ref()?))),
            _ => None,
        })
        .collect();
    let mut out = String::from("&[\n");
    for (id, variables) in messages {
        writeln!(out, "    ({id:?}, &{:?}),", Vec::from_iter(variables))?;
    }
    out.push(']');
    let path = PathBuf::from(std::env::var_os("OUT_DIR").ok_or("no OUT_DIR")?);
    std::fs::write(path.join("messages.rs"), out)?;
    Ok(())
}
