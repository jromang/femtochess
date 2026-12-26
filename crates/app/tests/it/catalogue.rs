//! What every crate answers about each vintage machine, as `catalogue.tsv` recorded it before the
//! tables were generated from one manifest (#282): the tables may move, the answers may not.
//!
//! Each line's first cell is a set. `FEMTOCHESS_BLESS=1` writes the other cells again.

use std::fmt::Write as _;

use femtochess_core::preferences::{VINTAGE, default_vintage_level, vintage_levels};
use femtochess_core::vintage::{PROGRAMS, keys, program};
use femtochess_retro::{cartridge, machines, rom};
use femtochess_ui_model::text;

const PATH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/it/catalogue.tsv");

/// The answers of every table for `set`, a cell for each.
fn answers(set: &str) -> String {
    let place = |found: Option<usize>| found.map_or("-".into(), |i| i.to_string());
    let names: Vec<&str> = rom::set_files(set).map(|chip| chip.name).collect();
    let files: Vec<&str> = rom::set_files(set).map(|chip| chip.file).collect();
    assert!(names.windows(2).all(|pair| pair[0] == pair[1]), "{set}");
    let keys = keys(set);
    let mut levels = String::new();
    for level in vintage_levels(set) {
        write!(levels, "{} = {:?}; ", level.option, level.pace).expect("written");
    }
    [
        set.to_string(),
        place(VINTAGE.iter().position(|&name| name == set)),
        place(PROGRAMS.iter().position(|program| program.set == set)),
        rom::canonical_set(set).to_string(),
        rom::archive_set(set).to_string(),
        text::vintage_name(set).to_string(),
        machines::name(set).unwrap_or("-").to_string(),
        machines::plays(set).to_string(),
        names.first().unwrap_or(&"-").to_string(),
        files.join(" "),
        program(set).map_or("-".into(), |p| {
            format!(
                "{} | {} | {} | {} | {:?}",
                p.family, p.maker, p.author, p.year, p.elo
            )
        }),
        format!("{} {}", keys.move_now, keys.sides),
        default_vintage_level(set).to_string(),
        levels.trim_end().to_string(),
        cartridge::options(set).join(" "),
        cartridge::selected(set, "auto").unwrap_or("-").to_string(),
    ]
    .join("\t")
}

#[test]
fn every_answer_about_a_machine_is_the_recorded_one() {
    let recorded = std::fs::read_to_string(PATH).expect("catalogue.tsv");
    let sets = recorded.lines().map(|line| {
        line.split('\t')
            .next()
            .expect("a line has at least one cell")
    });
    let mut now = String::new();
    for set in sets {
        writeln!(now, "{}", answers(set)).expect("written");
    }
    if std::env::var_os("FEMTOCHESS_BLESS").is_some() {
        std::fs::write(PATH, now).expect("written");
        return;
    }
    for (now, recorded) in now.lines().zip(recorded.lines()) {
        assert_eq!(now, recorded);
    }
}
