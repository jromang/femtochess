//! The identifiers that the code names, against the messages of the English file. `message!`
//! checks its own when it compiles; what is left are the calls of `text` and `format`, and the
//! messages that nothing names.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::{Path, PathBuf};

use femtochess_i18n::Language;

/// Every Rust file of the repository, but the build's.
fn sources() -> Vec<(PathBuf, String)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut found = Vec::new();
    let mut folders = vec![root.join("crates"), root.join("sim"), root.join("boards")];
    while let Some(folder) = folders.pop() {
        let entries = std::fs::read_dir(&folder).expect("a folder of the repository");
        for entry in entries {
            let path = entry.expect("an entry of the folder").path();
            if path.is_dir() {
                // Neither what is built nor the board's tools.
                let name = path.file_name().and_then(|name| name.to_str());
                if name.is_some_and(|name| name != "target" && !name.starts_with('.')) {
                    folders.push(path);
                }
            } else if path.extension().is_some_and(|e| e == "rs") {
                let text = std::fs::read_to_string(&path).expect("a source is UTF-8");
                found.push((path, text));
            }
        }
    }
    assert!(found.len() > 100, "the sources should be there");
    found
}

/// The name in quotes that starts `code` (after spaces), and what follows it.
fn literal(code: &str) -> Option<(&str, &str)> {
    let (name, rest) = code.trim_start().strip_prefix('"')?.split_once('"')?;
    let of_a_name = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
    (!name.is_empty() && name.chars().all(of_a_name)).then_some((name, rest))
}

/// The variables of a call's list, `&[("name", …), …]`; none when it is not written there.
fn variables(code: &str) -> Option<BTreeSet<&str>> {
    let list = code.trim_start().strip_prefix(',')?.trim_start();
    let list = list.strip_prefix("&[")?;
    let mut depth = 1;
    let end = list.find(|c| {
        depth += i32::from(c == '[') - i32::from(c == ']');
        depth == 0
    })?;
    let items = list[..end].split('(').skip(1);
    Some(items.filter_map(|item| Some(literal(item)?.0)).collect())
}

/// The identifiers given as they are to `text` and `format`, and their variables.
#[test]
fn every_identifier_named_is_a_message_with_its_variables() {
    let messages: BTreeMap<_, _> = Language::En.variables().into_iter().collect();
    let mut wrong = Vec::new();
    let mut named = 0;
    for (path, source) in sources() {
        for call in [".text(", ".format("] {
            for (at, _) in source.match_indices(call) {
                let Some((id, rest)) = literal(&source[at + call.len()..]) else {
                    continue;
                };
                named += 1;
                let given = if call == ".text(" {
                    Some(BTreeSet::new())
                } else {
                    variables(rest)
                };
                let path = path.display();
                match (messages.get(id), given) {
                    (None, _) => wrong.push(format!("{path}: no message {id}")),
                    (Some(expected), Some(given)) if *expected != given => {
                        wrong.push(format!("{path}: {id} takes {expected:?}, not {given:?}"));
                    }
                    _ => {}
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
    assert!(named > 20, "the calls should be found, not {named}");
}

/// A message is named in the code, or found by a key after a prefix (`theme-…`, `city-…`): one
/// that is not was left behind, or its name is misspelled where it is used.
#[test]
fn every_message_is_used() {
    let sources = sources();
    let literals: HashSet<&str> = sources
        .iter()
        .flat_map(|(_, source)| source.split('"'))
        .collect();
    let prefixes: HashSet<&str> = literals
        .iter()
        .filter_map(|literal| {
            let written = literal.split_once("-{").map(|(prefix, _)| prefix);
            written.or_else(|| literal.strip_suffix('-'))
        })
        .collect();
    let keyed = |id: &str| {
        id.match_indices('-')
            .any(|(at, _)| prefixes.contains(&id[..at]))
    };
    let mut ids = Language::En.ids();
    ids.retain(|id| !literals.contains(id) && !keyed(id));
    assert!(ids.is_empty(), "{ids:#?}");
}
