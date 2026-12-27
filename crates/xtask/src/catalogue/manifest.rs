//! The manifest of the vintage machines, `catalogue/*.toml`, read and checked. Its files say what
//! each field means.

use anyhow::{Context, Result, bail};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::Path;

const FOLDER: &str = "catalogue";

/// The files of the manifest, whose references to one another hold.
#[derive(Clone, Debug)]
pub(super) struct Catalogue {
    pub sockets: BTreeMap<String, Vec<String>>,
    pub cartridges: Vec<Cartridge>,
    pub machines: Vec<Machine>,
    pub levels: BTreeMap<String, Vec<Level>>,
    pub roms: Vec<Rom>,
}

/// `machines.toml`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct MachinesFile {
    sockets: BTreeMap<String, Vec<String>>,
    cartridge: Vec<Cartridge>,
    machine: Vec<Machine>,
}

/// `roms.toml`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RomsFile {
    rom: Vec<Rom>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Cartridge {
    pub set: String,
    pub name: String,
    pub short_name: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Machine {
    pub set: String,
    #[serde(skip)]
    pub processor: Option<String>,
    pub name: String,
    pub year: u16,
    #[serde(default = "yes")]
    pub dated: bool,
    #[serde(default)]
    pub maker: String,
    #[serde(default)]
    pub author: String,
    pub elo: Option<u16>,
    pub family: Option<String>,
    pub levels: Option<String>,
    #[serde(default = "first")]
    pub first_level: u8,
    #[serde(default)]
    pub keys: BTreeSet<Key>,
    pub socket: Option<String>,
    pub archive: Option<String>,
    #[serde(default)]
    pub aliases: Vec<String>,
    #[serde(default)]
    pub built_in: bool,
    pub engine_name: Option<String>,
    pub installer_name: Option<String>,
}

fn yes() -> bool {
    true
}

fn first() -> u8 {
    1
}

impl Machine {
    /// The name on the screens: "Rebel 5.0 1986".
    pub(super) fn shown(&self) -> String {
        if self.dated {
            format!("{} {}", self.name, self.year)
        } else {
            self.name.clone()
        }
    }

    pub(super) fn family(&self) -> &str {
        self.family.as_ref().unwrap_or(&self.set)
    }

    pub(super) fn archive(&self) -> &str {
        self.archive.as_ref().unwrap_or(&self.set)
    }
}

/// What the key "play the side to move" does.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "kebab-case")]
pub(super) enum Key {
    MoveNow,
    Sides,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(try_from = "LevelLine")]
pub(super) struct Level {
    pub option: String,
    pub pace: Pace,
}

/// How long a level thinks, as `femtochess_core::preferences::Pace`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Pace {
    Depth(u32),
    Move(u32),
    Game(u32),
    Moves(u32, u32),
}

/// A level as it is written: one of the paces.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct LevelLine {
    option: String,
    depth: Option<u32>,
    r#move: Option<u32>,
    game: Option<u32>,
    moves: Option<(u32, u32)>,
}

/// A level with no pace, or several.
#[derive(Debug)]
struct NotOnePace {
    option: String,
}

impl fmt::Display for NotOnePace {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let option = &self.option;
        write!(
            f,
            "the level {option:?} needs one of depth, move, game and moves"
        )
    }
}

impl TryFrom<LevelLine> for Level {
    type Error = NotOnePace;

    fn try_from(line: LevelLine) -> std::result::Result<Level, NotOnePace> {
        let pace = match (line.depth, line.r#move, line.game, line.moves) {
            (Some(plies), None, None, None) => Pace::Depth(plies),
            (None, Some(seconds), None, None) => Pace::Move(seconds),
            (None, None, Some(minutes), None) => Pace::Game(minutes),
            (None, None, None, Some((moves, minutes))) => Pace::Moves(moves, minutes),
            _ => {
                return Err(NotOnePace {
                    option: line.option,
                });
            }
        };
        Ok(Level {
            option: line.option,
            pace,
        })
    }
}

/// A ROM set and its files.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Rom {
    pub set: String,
    pub files: Vec<RomFile>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct RomFile {
    pub file: String,
    pub size: u32,
    pub crc32: String,
    pub sha1: String,
    pub sha256: String,
}

/// Reads the manifest under the repository's root; fails with everything that is wrong in it.
pub(super) fn read(root: &Path) -> Result<Catalogue> {
    let mut machines: MachinesFile = parse(root, "machines.toml")?;
    let processors: Processors = parse(root, "processors.toml")?;
    processors.assign(&mut machines.machine)?;
    let roms: RomsFile = parse(root, "roms.toml")?;
    let catalogue = Catalogue {
        sockets: machines.sockets,
        cartridges: machines.cartridge,
        machines: machines.machine,
        levels: parse(root, "levels.toml")?,
        roms: roms.rom,
    };
    let problems = catalogue.problems();
    if !problems.is_empty() {
        bail!("in {FOLDER}/:\n  {}", problems.join("\n  "));
    }
    Ok(catalogue)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Processors {
    native: Vec<String>,
    family: BTreeMap<String, Vec<String>>,
}

impl Processors {
    fn assign(self, machines: &mut [Machine]) -> Result<()> {
        let mut left: BTreeMap<_, _> = machines
            .iter_mut()
            .map(|machine| (machine.set.as_str(), &mut machine.processor))
            .collect();
        let families = self.family.into_iter().map(|(cpu, sets)| (Some(cpu), sets));
        for (cpu, sets) in families.chain([(None, self.native)]) {
            if cpu.as_ref().is_some_and(|name| name.trim().is_empty()) {
                bail!("empty processor family");
            }
            for set in sets {
                let slot = left
                    .remove(set.as_str())
                    .with_context(|| format!("unknown or repeated processor entry for {set}"))?;
                slot.clone_from(&cpu);
            }
        }
        if let Some(set) = left.keys().next() {
            bail!("missing processor entry for {set}");
        }
        Ok(())
    }
}

fn parse<T: for<'de> Deserialize<'de>>(root: &Path, name: &str) -> Result<T> {
    let path = format!("{FOLDER}/{name}");
    let text = std::fs::read_to_string(root.join(&path)).with_context(|| path.clone())?;
    toml::from_str(&text).with_context(|| path)
}

impl Catalogue {
    /// The machines that need a ROM.
    pub(super) fn on_roms(&self) -> impl Iterator<Item = &Machine> {
        self.machines.iter().filter(|machine| !machine.built_in)
    }

    /// The cartridges a machine takes.
    pub(super) fn cartridges_of(&self, machine: &Machine) -> &[String] {
        machine
            .socket
            .as_ref()
            .and_then(|socket| self.sockets.get(socket))
            .map_or(&[], Vec::as_slice)
    }

    /// What does not hold together, a line each.
    fn problems(&self) -> Vec<String> {
        let mut problems = Vec::new();
        self.check_names(&mut problems);
        for machine in &self.machines {
            self.check_machine(machine, &mut problems);
        }
        self.check_use(&mut problems);
        for rom in &self.roms {
            check_files(rom, &mut problems);
        }
        problems
    }

    /// A name says one thing.
    fn check_names(&self, problems: &mut Vec<String>) {
        let machines = self.machines.iter().map(|machine| &machine.set);
        let aliases = self.machines.iter().flat_map(|machine| &machine.aliases);
        let cartridges = self.cartridges.iter().map(|cartridge| &cartridge.set);
        let all = machines.chain(aliases).chain(cartridges);
        problems.extend(twice(all).map(|name| format!("{name}: two machines or cartridges")));
        let roms = self.roms.iter().map(|rom| &rom.set);
        problems.extend(twice(roms).map(|name| format!("{name}: twice in roms.toml")));
        // The firmware takes the first programs for those it holds.
        if !self.machines.is_sorted_by_key(|machine| !machine.built_in) {
            problems.push("a built_in program after one that needs a ROM".into());
        }
    }

    /// What a machine names is there.
    fn check_machine(&self, machine: &Machine, problems: &mut Vec<String>) {
        let mut wrong = |what: String| problems.push(format!("{}: {what}", machine.set));
        let family = machine.family();
        let parent = self.machines.iter().find(|parent| parent.set == family);
        if parent.is_none_or(|parent| parent.family() != family) {
            wrong(format!("{family} is not the parent of a family"));
        }
        let first = usize::from(machine.first_level);
        match &machine.levels {
            None if first == 1 => {}
            None => wrong("a first level, and no levels".into()),
            Some(name) => match self.levels.get(name) {
                None => wrong(format!("no list {name} in levels.toml")),
                Some(list) if (1..=list.len()).contains(&first) => {}
                Some(_) => wrong(format!("its first level is not in the list {name}")),
            },
        }
        if let Some(socket) = &machine.socket
            && !self.sockets.contains_key(socket)
        {
            wrong(format!("no socket {socket}"));
        }
        let has = |set: &str| self.roms.iter().any(|rom| rom.set == set);
        if machine.built_in == has(machine.archive()) {
            wrong("a machine needs its files in roms.toml, or built_in = true".into());
        }
        if machine.archive.is_some() && has(&machine.set) {
            wrong("it has files of its own, and another's archive".into());
        }
    }

    /// Nothing is left over.
    fn check_use(&self, problems: &mut Vec<String>) {
        for name in self.levels.keys() {
            if !self
                .machines
                .iter()
                .any(|m| m.levels.as_ref() == Some(name))
            {
                problems.push(format!("{name}: no machine has this list of levels.toml"));
            }
        }
        for name in self.sockets.keys() {
            if !self
                .machines
                .iter()
                .any(|m| m.socket.as_ref() == Some(name))
            {
                problems.push(format!("{name}: no machine has this socket"));
            }
        }
        let known: BTreeSet<&String> = self.cartridges.iter().map(|c| &c.set).collect();
        let taken: BTreeSet<&String> = self.sockets.values().flatten().collect();
        for name in known.symmetric_difference(&taken) {
            problems.push(format!("{name}: a cartridge has its name and a socket"));
        }
        let mut needed: BTreeSet<&str> = known.iter().map(|name| name.as_str()).collect();
        needed.extend(self.on_roms().map(Machine::archive));
        for rom in &self.roms {
            if !needed.remove(rom.set.as_str()) {
                problems.push(format!("{}: no machine or cartridge reads it", rom.set));
            }
        }
        for name in needed
            .iter()
            .filter(|name| known.contains(&(**name).to_string()))
        {
            problems.push(format!("{name}: a cartridge without files in roms.toml"));
        }
    }
}

/// The hashes are hashes, in the lower case that the installer compares.
fn check_files(rom: &Rom, problems: &mut Vec<String>) {
    let hash = |text: &str, bytes: usize| {
        hex::decode(text).is_ok_and(|hash| hash.len() == bytes) && text == text.to_lowercase()
    };
    if rom.files.is_empty() {
        problems.push(format!("{}: no files", rom.set));
    }
    for file in &rom.files {
        let hashes = hash(&file.crc32, 4) && hash(&file.sha1, 20) && hash(&file.sha256, 32);
        if !hashes || file.size == 0 {
            problems.push(format!(
                "{}: {} has a wrong size or hash",
                rom.set, file.file
            ));
        }
    }
    for name in twice(rom.files.iter().map(|file| &file.file)) {
        problems.push(format!("{}: {name} twice", rom.set));
    }
}

/// The names given more than once.
fn twice<'a>(names: impl Iterator<Item = &'a String>) -> impl Iterator<Item = &'a String> {
    let mut seen = BTreeSet::new();
    names.filter(move |name| !seen.insert(*name))
}

#[cfg(test)]
mod tests {
    use super::*;

    const LEVELS: &str = r#"
        quick = [{ option = "a1", move = 5 }, { option = "b2", moves = [40, 120] }]
    "#;

    fn machine(lines: &str) -> Machine {
        toml::from_str(&format!("name = \"Test\"\nyear = 1980\n{lines}")).expect("a machine")
    }

    fn rom(set: &str) -> Rom {
        let file = RomFile {
            file: "a.bin".into(),
            size: 1,
            crc32: "00".repeat(4),
            sha1: "00".repeat(20),
            sha256: "00".repeat(32),
        };
        Rom {
            set: set.into(),
            files: vec![file],
        }
    }

    /// A machine, its version and a cartridge.
    fn sound() -> Catalogue {
        Catalogue {
            sockets: BTreeMap::from([("books".into(), vec!["book".into()])]),
            cartridges: vec![Cartridge {
                set: "book".into(),
                name: "Book".into(),
                short_name: None,
            }],
            machines: vec![
                machine("set = \"old\"\nlevels = \"quick\"\nsocket = \"books\""),
                machine("set = \"new\"\nfamily = \"old\"\narchive = \"old\""),
            ],
            levels: toml::from_str(LEVELS).expect("levels"),
            roms: vec![rom("old"), rom("book")],
        }
    }

    #[test]
    fn a_sound_manifest_has_no_problem() {
        assert_eq!(sound().problems(), Vec::<String>::new());
    }

    /// Each reference to nothing, each name given twice and each entry left over is reported, and
    /// named.
    #[test]
    fn what_does_not_hold_together_is_reported() {
        type Change = fn(&mut Catalogue);
        let changes: [(&str, Change); 11] = [
            ("new", |c| c.machines[1].levels = Some("none".into())),
            ("new", |c| c.machines[1].family = Some("older".into())),
            ("new", |c| c.machines[1].archive = Some("older".into())),
            ("new", |c| c.machines[1].socket = Some("none".into())),
            ("old", |c| c.machines[0].first_level = 3),
            ("old", |c| c.machines[1].set = "old".into()),
            ("old", |c| c.roms[0].files[0].sha256 = "00".into()),
            ("old", |c| c.roms[0].files[0].crc32 = "ABCDEF00".into()),
            ("book", |c| c.roms.truncate(1)),
            ("book", |c| c.cartridges.clear()),
            ("other", |c| c.roms.push(rom("other"))),
        ];
        for (at, (name, change)) in changes.into_iter().enumerate() {
            let mut catalogue = sound();
            change(&mut catalogue);
            let problems = catalogue.problems();
            assert!(
                problems.iter().any(|problem| problem.starts_with(name)),
                "change {at}: {problems:?}"
            );
        }
    }

    #[test]
    fn a_level_has_one_pace() {
        let level = |text: &str| toml::from_str::<Level>(text);
        let sound = level("option = \"c1\"\ngame = 15").expect("a level");
        assert_eq!(sound.pace, Pace::Game(15));
        for wrong in ["", "game = 15\nmove = 5", "gmae = 15"] {
            assert!(level(&format!("option = \"c1\"\n{wrong}")).is_err());
        }
    }
}
