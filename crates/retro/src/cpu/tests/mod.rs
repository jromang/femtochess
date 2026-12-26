//! What checks the cores against oracles that were not written with them: single instructions,
//! each with the whole state before and after.
//!
//! - **Public suites**, which `cargo xtask data` fetches: SingleStepTests ([`json`], [`moo`]) and
//!   the programs that exercise a processor by themselves ([`programs`]).
//! - **Vectors recorded from MAME** (`tests/vectors/`, made by `tools/vintage/conformance`), for
//!   the processors that have no public suite. They need nothing from outside the repository.
//!
//! | Core | Oracle |
//! |---|---|
//! | `m65` | SingleStepTests 65x02 (four parts); Klaus Dormann's programs; the `mos6502` crate |
//! | `z80` | SingleStepTests z80; ZEXDOC and ZEXALL |
//! | `i8080` | SingleStepTests 8080 (from a gate-level model); four CP/M exercisers |
//! | `cosmac` | SingleStepTests cdp1802 (checked on a real one); MAME for four of the CDP1806's additions |
//! | `i86` | SingleStepTests 8086 and v20, recorded from real ones |
//! | `hd6301`, `mcs48`, `f8`, `avr8`, `z8`, `hmcs40`, `hmcs400`, `t11`, `h8`, `h8s`, `arm`, `sparclite` | MAME 0.289 |
//!
//! MAME is a weaker oracle for the cores that follow it (`crates/retro/UPSTREAM.md`): it finds what
//! was carried over wrongly, not what MAME itself has wrong. Interrupts, timers, ports and the other
//! peripherals are left to the cores' own tests. The 68000 family is in `crates/m68k/tests`.
//!
//! A core takes part with a [`Processor`]: its registers by name and one step. What differs from
//! the oracle and is meant to is a [`Known`], with its reason; it must still differ, so that the
//! list stays true. Run them all with
//! `cargo nextest run -p femtochess-retro --run-ignored all conformance`, after
//! `cargo xtask data`.

use super::Cpu;
use std::collections::{BTreeMap, HashMap};

pub(super) mod json;
pub(super) mod moo;
pub(super) mod programs;

/// Prints how many instructions of the program `cpu` runs on `board` this PC runs in a second: in
/// release, with `--run-ignored all --no-capture`.
pub(super) fn measure<B>(name: &str, cpu: &mut impl Cpu<B>, board: &mut B) {
    const STEPS: u32 = 50_000_000;
    let mut cycles = 0;
    let start = std::time::Instant::now();
    for _ in 0..STEPS {
        cycles += u64::from(cpu.step(board).expect("an instruction of the core's"));
    }
    let seconds = start.elapsed().as_secs_f64();
    println!(
        "{name}: {:.1} M instructions/s, {:.0} MHz of clock",
        f64::from(STEPS) / seconds / 1e6,
        cycles as f64 / seconds / 1e6
    );
}

/// A core under test.
pub(super) trait Processor {
    /// Sets a register, by the suite's name; false if the core has none of that name.
    fn set(&mut self, register: &str, value: u32) -> bool;

    fn get(&self, register: &str) -> Option<u32>;

    /// Runs one instruction and returns the cycles it took, in the suite's unit; `None` if the core
    /// stops the machine there.
    fn step(&mut self, board: &mut Board) -> Option<u32>;
}

/// The memory all suites call `ram`: the main one.
pub(super) const RAM: &str = "ram";

/// One access of the processor to the main memory.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Access {
    pub(super) address: u32,
    pub(super) value: u8,
    pub(super) write: bool,
}

/// A port's transfer: its number, the value and whether the processor writes it.
pub(super) type Transfer = (u32, u32, bool);

/// What surrounds the processor: memories that hold what the case says and nothing else, and
/// ports that answer what it says.
#[derive(Debug, Default)]
pub(super) struct Board {
    memories: BTreeMap<String, HashMap<u32, u32>>,
    /// The accesses to the main memory.
    pub(super) log: Vec<Access>,
    /// The places read that the case does not give.
    strays: Vec<(String, u32)>,
    written: Vec<(String, u32)>,
    inputs: Vec<Transfer>,
    pub(super) transfers: Vec<Transfer>,
}

impl Board {
    /// A place of a memory. One that the case does not give reads 0, and fails the case.
    pub(super) fn cell(&mut self, memory: &str, address: u32) -> u32 {
        let cell = self
            .memories
            .get(memory)
            .and_then(|cells| cells.get(&address));
        if let Some(value) = cell {
            return *value;
        }
        self.strays.push((memory.to_string(), address));
        0
    }

    pub(super) fn set_cell(&mut self, memory: &str, address: u32, value: u32) {
        self.memories
            .entry(memory.to_string())
            .or_default()
            .insert(address, value);
        self.written.push((memory.to_string(), address));
    }

    /// Reads the main memory.
    pub(super) fn read(&mut self, address: u32) -> u8 {
        let value = self.cell(RAM, address) as u8;
        self.log.push(Access {
            address,
            value,
            write: false,
        });
        value
    }

    pub(super) fn write(&mut self, address: u32, value: u8) {
        self.set_cell(RAM, address, value.into());
        self.log.push(Access {
            address,
            value,
            write: true,
        });
    }

    /// What the case has the port answer; 0xff if it says nothing.
    pub(super) fn input(&mut self, port: u32) -> u8 {
        let answer = self.inputs.iter().position(|input| input.0 == port);
        let value = answer.map_or(0xff, |at| self.inputs.remove(at).1);
        self.transfers.push((port, value, false));
        value as u8
    }

    pub(super) fn output(&mut self, port: u32, value: u8) {
        self.transfers.push((port, value.into(), true));
    }

    /// The cells the case gives of a memory, for a core that holds it itself.
    pub(super) fn cells(&self, memory: &str) -> Vec<(u32, u32)> {
        let cells = self.memories.get(memory);
        let cells = cells.into_iter().flatten();
        cells.map(|(address, value)| (*address, *value)).collect()
    }

    /// What such a core's memory holds after the step, from its first address on. A place that the
    /// case does not give was 0.
    pub(super) fn found(&mut self, memory: &str, start: u32, held: &[u8]) {
        let given: HashMap<u32, u32> = self.cells(memory).into_iter().collect();
        let mut changed = Vec::new();
        for (address, value) in (start..).zip(held) {
            // Most places are 0 and are not given: looked at once.
            if *value != 0 && !given.contains_key(&address) {
                changed.push((address, u32::from(*value)));
            }
        }
        for (address, before) in given {
            let at = address
                .checked_sub(start)
                .and_then(|at| held.get(at as usize));
            if let Some(value) = at.map(|value| u32::from(*value)).filter(|v| *v != before) {
                changed.push((address, value));
            }
        }
        for (address, value) in changed {
            self.set_cell(memory, address, value);
        }
    }
}

/// The registers and the memories, before or after.
#[derive(Clone, Debug, Default)]
pub(super) struct State {
    pub(super) registers: BTreeMap<String, u32>,
    pub(super) memories: BTreeMap<String, BTreeMap<u32, u32>>,
}

/// An instruction (or `steps` of them) and what it must do.
#[derive(Clone, Debug, Default)]
pub(super) struct Case {
    pub(super) name: String,
    pub(super) initial: State,
    pub(super) expected: State,
    pub(super) cycles: Option<u32>,
    pub(super) steps: u32,
    /// The ports' transfers, where the suite gives them.
    pub(super) transfers: Option<Vec<Transfer>>,
    /// The accesses to the main memory in their order, where the suite gives them.
    pub(super) accesses: Vec<Access>,
}

/// A difference from the oracle that is meant to be.
#[derive(Clone, Copy, Debug)]
pub(super) struct Known {
    /// The kinds of case, separated by commas; `?` stands for any character, a final `*` for any
    /// end.
    pub(super) kinds: &'static str,
    /// The register, or `memory`, `cycles`, `ports`, `stray` (a place read that the
    /// case does not give), `accesses` or `stopped`.
    pub(super) field: &'static str,
    /// Of a register, the bits that may differ.
    pub(super) bits: u32,
    pub(super) why: &'static str,
}

impl Known {
    fn covers(&self, kind: &str, difference: &Difference) -> bool {
        self.field == difference.field
            && difference.bits & !self.bits == 0
            && self.kinds.split(',').any(|pattern| matches(pattern, kind))
    }
}

fn matches(pattern: &str, kind: &str) -> bool {
    let (pattern, open) = match pattern.strip_suffix('*') {
        Some(start) => (start, true),
        None => (pattern, false),
    };
    (kind.len() == pattern.len() || open && kind.len() > pattern.len())
        && pattern
            .bytes()
            .zip(kind.bytes())
            .all(|(p, k)| p == b'?' || p == k)
}

#[derive(Debug)]
struct Difference {
    field: String,
    bits: u32,
    /// The place touched that the case does not give.
    place: Option<u32>,
    text: String,
}

/// Tells a case from its kind, its description and the places the core touched that it does not
/// give.
pub(super) type Unlike = fn(&str, &Case, &[u32]) -> bool;

/// How a suite is checked.
#[derive(Debug, Default)]
pub(super) struct Rules<'a> {
    /// The suite's registers that the core does not have, and why that is right.
    pub(super) absent: &'a [(&'static str, &'static str)],
    pub(super) known: &'a [Known],
    /// Cases that the core runs otherwise altogether, by what tells them, and why.
    pub(super) unlike: &'a [(Unlike, &'static str)],
    /// Whether the order of the accesses to memory is compared.
    pub(super) accesses: bool,
}

impl Difference {
    fn new(field: &str, text: String) -> Self {
        Self {
            field: field.to_string(),
            bits: 0,
            place: None,
            text,
        }
    }
}

impl Board {
    fn new(case: &Case) -> Self {
        let memories = case.initial.memories.iter().map(|(name, cells)| {
            let cells = cells.iter().map(|(address, value)| (*address, *value));
            (name.clone(), cells.collect())
        });
        let inputs = case.transfers.iter().flatten();
        Self {
            memories: memories.collect(),
            inputs: inputs.filter(|(_, _, write)| !write).copied().collect(),
            ..Self::default()
        }
    }

    /// What the memories hold that they should not, and the places touched that the case does not
    /// give.
    fn differences(&self, case: &Case) -> Vec<Difference> {
        let mut found = Vec::new();
        for (memory, cells) in &case.expected.memories {
            for (address, want) in cells {
                let held = self.memories.get(memory);
                let got = held.and_then(|cells| cells.get(address));
                if got != Some(want) {
                    let text = format!("{memory}[{address:#x}] is {got:x?}, not {want:#x}");
                    found.push(Difference::new("memory", text));
                }
            }
        }
        for (memory, address) in &self.written {
            let cells = case.expected.memories.get(memory);
            if cells.is_none_or(|cells| !cells.contains_key(address)) {
                let text = format!("{memory}[{address:#x}] is written");
                let place = Some(*address);
                found.push(Difference {
                    place,
                    ..Difference::new("memory", text)
                });
            }
        }
        if let Some((memory, address)) = self.strays.first() {
            let text = format!("{memory}[{address:#x}] is read");
            let place = Some(*address);
            found.push(Difference {
                place,
                ..Difference::new("stray", text)
            });
        }
        found
    }
}

impl Rules<'_> {
    fn differences<P: Processor>(&self, mut core: P, case: &Case) -> Vec<Difference> {
        let mut board = Board::new(case);
        let absent = |name: &str| self.absent.iter().any(|(absent, _)| *absent == name);
        for (name, value) in &case.initial.registers {
            assert!(
                core.set(name, *value) || absent(name),
                "the core has no register `{name}`"
            );
        }
        let cycles: Option<u32> = (0..case.steps).map(|_| core.step(&mut board)).sum();
        let Some(cycles) = cycles else {
            return vec![Difference::new("stopped", "the core stops".to_string())];
        };

        let mut found = Vec::new();
        for (name, want) in &case.expected.registers {
            if absent(name) {
                continue;
            }
            let got = core.get(name);
            let got = got.unwrap_or_else(|| panic!("the core has no register `{name}`"));
            if got != *want {
                let text = format!("{name} is {got:#x}, not {want:#x}");
                found.push(Difference {
                    bits: got ^ want,
                    ..Difference::new(name, text)
                });
            }
        }
        found.extend(board.differences(case));
        if let Some(want) = case.cycles.filter(|want| *want != cycles) {
            let text = format!("{cycles} cycles, not {want}");
            found.push(Difference::new("cycles", text));
        }
        if let Some(want) = &case.transfers
            && board.transfers != *want
        {
            let text = format!("ports {:x?}, not {want:x?}", board.transfers);
            found.push(Difference::new("ports", text));
        }
        if self.accesses && board.log != case.accesses {
            let text = format!("bus {:x?}, not {:x?}", board.log, case.accesses);
            found.push(Difference::new("accesses", text));
        }
        found
    }

    /// Runs the cases, by kind, each on a new core.
    ///
    /// # Panics
    ///
    /// When a difference is not a known one, or when a known one no longer shows.
    pub(super) fn check<P: Processor>(
        &self,
        kinds: impl IntoIterator<Item = (String, Vec<Case>)>,
        mut core: impl FnMut() -> P,
    ) {
        let mut seen = vec![0u32; self.known.len()];
        let mut unlike = vec![0u32; self.unlike.len()];
        let mut failures: BTreeMap<(String, String), (u32, String)> = BTreeMap::new();
        let (mut total, mut all_kinds) = (0u32, 0u32);
        for (kind, cases) in kinds {
            assert!(!cases.is_empty(), "{kind}: no case");
            all_kinds += 1;
            for case in cases {
                total += 1;
                let differences = self.differences(core(), &case);
                if differences.is_empty() {
                    continue;
                }
                let elsewhere: Vec<u32> = differences.iter().filter_map(|d| d.place).collect();
                let reason = self
                    .unlike
                    .iter()
                    .position(|(is, _)| is(&kind, &case, &elsewhere));
                if let Some(at) = reason {
                    unlike[at] += 1;
                    continue;
                }
                for difference in differences {
                    let known = self
                        .known
                        .iter()
                        .position(|known| known.covers(&kind, &difference));
                    if let Some(at) = known {
                        seen[at] += 1;
                        continue;
                    }
                    let failure = failures
                        .entry((kind.clone(), difference.field))
                        .or_insert_with(|| {
                            let text = format!("{}: {}", case.name, difference.text);
                            (0, format!("{text}\n    before {:x?}", case.initial))
                        });
                    failure.0 += 1;
                }
            }
        }
        println!("{total} cases of {all_kinds} kinds");
        for (known, count) in self.known.iter().zip(&seen) {
            println!("  {count:6} {} {}: {}", known.kinds, known.field, known.why);
        }
        for ((_, why), count) in self.unlike.iter().zip(&unlike) {
            println!("  {count:6} cases: {why}");
        }
        let shown: Vec<String> = failures
            .iter()
            .map(|((kind, field), (count, example))| format!("{kind} {field}: {count}, {example}"))
            .collect();
        assert!(
            shown.is_empty(),
            "{} kinds of difference in {total} cases:\n{}",
            shown.len(),
            shown.join("\n")
        );
        assert!(total > 0, "no case");
        for (known, count) in self.known.iter().zip(&seen) {
            assert!(*count > 0, "no longer differs: {known:?}");
        }
        for ((_, why), count) in self.unlike.iter().zip(&unlike) {
            assert!(*count > 0, "no longer differs: {why}");
        }
    }
}

#[test]
fn kinds_match_by_character_and_by_start() {
    assert!(matches("ed b?", "ed b0") && !matches("ed b?", "ed a0"));
    assert!(matches("ldm*", "ldm pc ^") && matches("ldm*", "ldm"));
    assert!(!matches("ldm", "ldm pc") && !matches("ldm*", "ld"));
}
