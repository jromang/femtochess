//! Optional cartridges for vintage opponents. A cartridge belongs to its host's
//! address space. The program itself decides when to consult it.

use femtochess_engines::Engine;

use crate::{
    chessmst, conchess, elite, mephisto, mm1, mondial, rom, sc9, sc12, stratos, superstar,
};

/// Compatible archive names in picker order. The two EGR I aliases in older
/// collections resolve to `egr` and `egra` by digest at installation.
pub fn options(host: &str) -> &'static [&'static str] {
    match host {
        "miniscc" => &["cbo"],
        "osa_maestroa" | "osa_maestroa2" => &["kso", "ksoa"],
        "osa_maestrob1" | "osa_maestrob2" | "osa_maestrob3" | "osa_analystb" => &["egr", "egra"],
        "osa_maestro" | "osa_maestroc1" | "osa_maestroc2" | "osa_maestroc3" | "osa_maestrod2"
        | "osa_maestrodp" | "osa_maestrodpp" | "osa_analystc1" | "osa_analystc2"
        | "osa_analystc3" | "osa_analystd1" | "osa_analyst" | "osa_analystdp"
        | "osa_analystdpp" => &["egr2", "egr2a"],
        "mm1" | "mm1a" => &["hg170"],
        "mm2" | "mm2a" | "mm2b" | "mm2c" | "mm2d" | "mm2e" | "mm2f" => &["hg240"],
        "mm4" | "mm4a" | "mm4b" | "mm4tk" => &["hg440"],
        "mm5" | "mm5a" => &["hg550"],
        "conc" | "conca" => &["l"],
        "concams" | "concams5" | "concams8" => &["l16"],
        "tstar432" | "tstar432a" | "tstar432b" => &["kso", "ksoa"],
        "stratos" | "stratosa" | "tking" | "tkinga" | "tkingb" | "tkingx" => {
            &["egr", "egra", "egr2", "egr2a"]
        }
        "corona" | "coronaa" | "coronab" | "coronax" | "simultano" | "simultanoa" => {
            &["egr2", "egr2a"]
        }
        "chessmstdm" => &["pm10", "pm11"],
        "smondial2" => &["college"],
        "fscc9" | "fscc9b" | "fscc9c" | "fscc9ps" | "fscc12" | "fscc12a" => &[
            "cb9", "cb16", "cb16a", "dvc", "eoa", "eob", "eoc", "eod", "eoe",
        ],
        // Several Encyclopedia volumes stop answering after 1.e4 Nf6 2.Nf3
        // on the Elite family. Keep these books on the Sensory machines.
        "feas" | "feasbu" | "feasbua" | "feasgla" | "feasglaa" | "feasglab" | "feasx" | "feag"
        | "feagpriv" | "feag2100" | "feag2100a" | "fpres" | "fpresa" | "fpresb" | "fpresc"
        | "fpresd" | "fprese" | "fpresbu" | "fpresgla" => &["cb9", "cb16", "cb16a", "dvc"],
        _ => &[],
    }
}

/// Preserve automatic HG 440/550 loading for existing preferences.
pub fn selected(host: &str, choice: &str) -> Option<&'static str> {
    if choice == "auto" {
        return mephisto::Model::of_set(host)?.module();
    }
    options(host).iter().copied().find(|&set| set == choice)
}

/// Build the original machine with one verified module. Both images come from
/// [`rom::load_set`]. Reject incompatible pairings and incomplete cartridges.
pub fn engine(host: &str, program: &[u8], set: &str, data: &[u8]) -> Option<Box<dyn Engine>> {
    if !options(host).contains(&set)
        || program.len() != rom::set_files(host).map(|f| f.size).sum::<usize>()
        || data.len() != rom::set_files(set).map(|f| f.size).sum::<usize>()
    {
        return None;
    }
    if host == "miniscc" {
        // EA disables internal program memory. A12 selects the MCS-48 half.
        return Some(Box::new(crate::sensory48::Sensory48::new(
            crate::sensory48::Model::MiniSensory,
            &data[0x1000..],
            "",
        )));
    }
    if let Some(module) = crate::leonardo::Module::of_set(host) {
        return crate::leonardo::module_engine(module, host, program, Some(data));
    }
    if let Some(model) = mephisto::Model::of_set(host) {
        return Some(Box::new(
            mephisto::Mephisto::new(model, program, mephisto::Level::default()).with_module(data),
        ));
    }
    if let Some(model) = mm1::Model::of_set(host) {
        return Some(Box::new(
            mm1::Mm1::new(model, program, "").with_module(data),
        ));
    }
    if let Some(model) = conchess::Model::of_set(host) {
        return Some(Box::new(
            conchess::Conchess::new(model, program, "").with_module(data),
        ));
    }
    if let Some(model) = superstar::Model::of_set(host) {
        return Some(Box::new(
            superstar::Superstar::new(model, program, "").with_module(data),
        ));
    }
    if let Some(model) = stratos::Model::of_set(host) {
        return Some(Box::new(
            stratos::Stratos::new(model, program, "").with_module(data),
        ));
    }
    if let Some(model) = chessmst::Model::of_set(host) {
        return Some(Box::new(
            chessmst::ChessMaster::new(model, program, "").with_module(data),
        ));
    }
    if let Some(model) = mondial::Model::of_set(host) {
        // The College dump has 16 KiB of padding before the mapped half.
        return Some(Box::new(
            mondial::Mondial::new(model, program, "").with_module(&data[0x4000..]),
        ));
    }
    if let Some(model) = sc9::Model::of_set(host) {
        return Some(Box::new(
            sc9::Sensory9::new(model, program, "").with_module(data),
        ));
    }
    if let Some(model) = sc12::Model::of_set(host) {
        return Some(Box::new(
            sc12::Sensory12::new(model, program, "").with_module(data),
        ));
    }
    if let Some(model) = elite::Model::of_set(host) {
        return Some(Box::new(
            elite::Elite::new(model, program, "").with_module(data),
        ));
    }
    None
}
