//! Lists the messages of the English file, the reference, with their variables: `message!`
//! checks every use against the list when it is compiled.

use std::collections::BTreeMap;
use std::error::Error;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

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
    opening_names(&path)
}

// These catalogues are plain names. Keeping them in flash avoids parsing another Fluent
// bundle or loading English into the board's two-language cache on each fallback.
fn opening_names(out: &Path) -> Result<(), Box<dyn Error>> {
    let folder = Path::new("locales/openings");
    println!("cargo:rerun-if-changed={}", folder.display());
    let english = names(&folder.join("en.ftl"))?;
    let mut families = BTreeMap::new();
    for (id, name) in &english {
        if families.insert(name, id).is_some() {
            return Err(format!("duplicate opening name {name}").into());
        }
    }
    let mut paths = std::fs::read_dir(folder)?
        .map(|entry| entry.map(|file| file.path()))
        .collect::<Result<Vec<_>, _>>()?;
    paths.sort();
    let mut data = String::from("// Generated from locales/openings/*.ftl by build.rs.\n&[\n");
    for path in paths {
        if path.extension().is_none_or(|ext| ext != "ftl") {
            continue;
        }
        let code = path
            .file_stem()
            .and_then(|s| s.to_str())
            .ok_or("invalid locale")?;
        let translated = names(&path)?;
        if let Some(id) = translated.keys().find(|id| !english.contains_key(*id)) {
            return Err(format!("{code}: unknown opening {id}").into());
        }
        writeln!(data, "Catalogue {{ code: {code:?}, names: &[")?;
        for (name, id) in &families {
            let local = translated.get(*id).unwrap_or(name);
            writeln!(data, "{local:?},")?;
        }
        writeln!(data, "] }},")?;
    }
    data.push(']');
    std::fs::write(out.join("openings.rs"), data)?;
    Ok(())
}

/// Fluent identifier to localised opening family.
type OpeningNames = BTreeMap<String, String>;

fn names(path: &Path) -> Result<OpeningNames, Box<dyn Error>> {
    let source = std::fs::read_to_string(path)?;
    let resource = fluent_syntax::parser::parse_runtime(source.as_str())
        .map_err(|(_, errors)| format!("{}: {errors:?}", path.display()))?;
    let mut names = OpeningNames::new();
    for entry in resource.body {
        let ast::Entry::Message(message) = entry else {
            return Err(format!("{}: expected an opening name", path.display()).into());
        };
        let id = message.id.name;
        let Some([ast::PatternElement::TextElement { value }]) = message
            .value
            .as_ref()
            .map(|pattern| pattern.elements.as_slice())
        else {
            return Err(format!("{}: {id} must be plain text", path.display()).into());
        };
        if !message.attributes.is_empty()
            || names.insert(id.to_owned(), (*value).to_owned()).is_some()
        {
            return Err(format!("{}: expected one name for {id}", path.display()).into());
        }
    }
    Ok(names)
}
