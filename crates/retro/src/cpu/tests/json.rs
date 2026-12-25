//! SingleStepTests' JSON, and the vectors recorded from MAME, which follow it: a list of cases,
//! each with its state before and after. In the recorded ones a register that is not given is 0,
//! and the state after gives only what changed.

use std::collections::BTreeSet;
use std::io::Read as _;
use std::path::{Path, PathBuf};

use flate2::read::GzDecoder;
use serde_json::{Deserializer, Value};

use super::{Access, Case, RAM, State};

fn number(value: &Value) -> Option<u32> {
    value.as_u64().and_then(|value| u32::try_from(value).ok())
}

impl State {
    /// Adds what an object of the suite gives: numbers are registers, `r` the numbered ones, lists
    /// of pairs a memory, and an object holds more of the same.
    fn add(&mut self, object: &Value) {
        for (name, value) in object.as_object().into_iter().flatten() {
            if let Some(value) = number(value) {
                self.registers.insert(name.clone(), value);
            } else if value.is_object() {
                self.add(value);
            } else if let Some(items) = value.as_array() {
                for (at, item) in items.iter().enumerate() {
                    if let Some(value) = number(item) {
                        self.registers.insert(format!("{name}{at}"), value);
                    } else if let (Some(address), Some(value)) =
                        (number(&item[0]), number(&item[1]))
                    {
                        let memory = self.memories.entry(name.clone()).or_default();
                        memory.insert(address, value);
                    }
                }
            }
        }
    }
}

impl Case {
    fn read(value: &Value) -> Self {
        let mut initial = State::default();
        initial.add(&value["initial"]);
        let mut expected = initial.clone();
        expected.add(&value["final"]);
        let transfers = value["ports"].as_array().map(|ports| {
            let transfer = |port: &Value| {
                let write = port[2].as_str()? == "w";
                Some((number(&port[0])?, number(&port[1])?, write))
            };
            ports.iter().filter_map(transfer).collect()
        });
        let bus = value["cycles"].as_array().into_iter().flatten();
        let accesses = bus.filter_map(|cycle| {
            Some(Access {
                address: number(&cycle[0])?,
                value: number(&cycle[1])? as u8,
                write: cycle[2].as_str()? == "write",
            })
        });
        let cycles = match &value["cycles"] {
            Value::Array(cycles) => u32::try_from(cycles.len()).ok(),
            cycles => number(cycles),
        };
        Self {
            name: value["name"].as_str().unwrap_or_default().to_string(),
            initial,
            expected,
            cycles,
            steps: number(&value["steps"]).unwrap_or(1),
            transfers,
            accesses: accesses.collect(),
        }
    }
}

/// The cases of a list whose end may be missing.
fn list(text: &[u8], from: &str) -> Vec<Case> {
    let mut rest = text;
    let mut cases = Vec::new();
    loop {
        let start = rest
            .iter()
            .position(|byte| !(byte.is_ascii_whitespace() || matches!(byte, b'[' | b',')));
        rest = &rest[start.unwrap_or(rest.len())..];
        if rest.is_empty() || rest[0] == b']' {
            return cases;
        }
        let mut values = Deserializer::from_slice(rest).into_iter::<Value>();
        match values.next() {
            Some(Ok(value)) => cases.push(Case::read(&value)),
            Some(Err(e)) if e.is_eof() => return cases,
            other => panic!("{from}: {other:?}"),
        }
        rest = &rest[values.byte_offset()..];
    }
}

/// The start of a file, unpacked if it is a `.gz` whose end may be missing.
pub(super) fn head(path: &Path) -> Vec<u8> {
    let bytes = std::fs::read(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    if path.extension().is_none_or(|extension| extension != "gz") {
        return bytes;
    }
    let mut unpacked = Vec::new();
    let mut from = GzDecoder::new(bytes.as_slice());
    match from.read_to_end(&mut unpacked) {
        Ok(_) => {}
        Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => {}
        Err(e) => panic!("{}: {e}", path.display()),
    }
    unpacked
}

/// A suite's files in the fetched data, with the kind of case each holds: its name without its
/// extensions.
pub(super) fn files(folder: &str) -> Vec<(String, PathBuf)> {
    let folder = femtochess_test_support::data(&format!("singlestep/{folder}"));
    let entries = std::fs::read_dir(&folder).unwrap_or_else(|e| panic!("{folder:?}: {e}"));
    let mut files: Vec<(String, PathBuf)> = entries
        .map(|entry| entry.expect("the folder should be readable").path())
        .filter_map(|path| {
            let name = path.file_name()?.to_str()?.to_string();
            let kind = [".json", ".json.gz", ".MOO.gz"]
                .iter()
                .find_map(|end| name.strip_suffix(end))?;
            (kind != "metadata").then(|| (kind.to_string(), path.clone()))
        })
        .collect();
    files.sort();
    files
}

/// The cases of a fetched suite, by opcode.
pub(in crate::cpu) fn fetched(folder: &str) -> impl Iterator<Item = (String, Vec<Case>)> {
    files(folder).into_iter().map(|(kind, path)| {
        let cases = list(&head(&path), &kind);
        (kind, cases)
    })
}

/// The cases recorded from MAME for a processor, by kind.
pub(in crate::cpu) fn recorded(processor: &str) -> Vec<(String, Vec<Case>)> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/vectors")
        .join(format!("{processor}.json.gz"));
    let text: Value = serde_json::from_slice(&head(&path)).expect("the vectors should be JSON");
    let mut kinds: Vec<(String, Vec<Case>)> = Vec::new();
    for value in text["cases"].as_array().into_iter().flatten() {
        let case = Case::read(value);
        match kinds.last_mut() {
            Some((kind, cases)) if *kind == case.name => cases.push(case),
            _ => kinds.push((case.name.clone(), vec![case])),
        }
    }
    // A register that is not given is 0.
    let cases = || kinds.iter().flat_map(|(_, cases)| cases);
    let names: BTreeSet<String> = cases()
        .flat_map(|case| case.expected.registers.keys().cloned())
        .collect();
    for case in kinds.iter_mut().flat_map(|(_, cases)| cases) {
        for name in &names {
            for state in [&mut case.initial, &mut case.expected] {
                state.registers.entry(name.clone()).or_insert(0);
            }
        }
    }
    kinds
}

#[test]
fn a_list_cut_short_gives_its_whole_cases() {
    let text = br#"[ {"name": "a", "initial": {"pc": 1, "ram": [[2, 3]]}, "final": {"pc": 4}},
        {"name": "b", "initial": {"pc"#;
    let cases = list(text, "a test");
    assert_eq!(cases.len(), 1);
    assert_eq!(cases[0].expected.registers["pc"], 4);
    assert_eq!(cases[0].expected.memories[RAM][&2], 3);
}
