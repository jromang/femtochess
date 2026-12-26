//! Optional cartridges for vintage opponents. A cartridge belongs to its host's
//! address space. The program itself decides when to consult it.

use femtochess_engines::Engine;

use crate::rom::VerifiedSet;
use crate::{machines, mephisto};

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

/// The original machine of `host` with `cartridge` in its socket, both from
/// [`crate::rom::load_set`]; `None` if they do not go together.
pub fn engine(host: &VerifiedSet, cartridge: &VerifiedSet) -> Option<Box<dyn Engine>> {
    if !options(host.set()).contains(&cartridge.set()) {
        return None;
    }
    machines::engine_with(host, cartridge)
}
