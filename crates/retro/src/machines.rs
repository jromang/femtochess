//! Every machine of the crate, by its MAME set: the engine that plays its program.
//!
//! A family of machines is one line of [`FAMILIES`]. Its module holds the rest: its sets
//! (`models!`), its hardware, and how it is played ([`Program`]).

use femtochess_engines::Engine;

use crate::models::Catalogued;
use crate::opponent::{Opponent, Program};
use crate::rom::{self, VerifiedSet};
use crate::{
    arb, avrmax, blitz, boris, brikett, cc1, cexpert, challenger, chess3008, chesscard, chessking,
    chessmate, chessmst, chesster, chesstrv, companion, companion2, compuchess, computachess,
    conchess, conic, cp2000, csc, cyrus, debut, delta1, desdis, diablo, dominator, eag68k,
    elegance, elite, europa, excalibur, exechess, fidelity, ggm, gk2000, h8pressure, hmcs_keypad,
    im01, intchess, intel02, ivan, korchnoi, leonardo, mark5, master, mattel, mephisto,
    mephisto68k, minichess, mm1, mm6, modular, mondial, mondial68k, montec, nmicro, novag,
    novag6301, novagh8, polgar, primo, prodigy, risc, robotadv, roma2, savant, sc2, sc9, sc12, scc,
    scisys, sdiamond, sensory48, senterprise, sexpert, sphinx40, sphinx400, ssapphire, ssystem3,
    stratos, superstar, triomphe, tryom, tschess, turbo16k, vip, y301xl, yeno,
};

/// Builds the engine of a set of a family, with a cartridge in its socket if one is given; `None` if
/// the machine has no socket.
type Build = fn(&VerifiedSet, Option<&VerifiedSet>) -> Option<Box<dyn Engine>>;

/// Machines that share a driver: the sets it plays, and how its engine is built from one of them.
struct MachineFamily {
    sets: &'static [&'static str],
    build: Build,
    /// Whether the machine of a set takes a text as a level.
    #[cfg(test)]
    takes_level: fn(&VerifiedSet, &str) -> bool,
}

/// The machine of `set`, just switched on, by its family's constructor `new` (which may refuse the
/// set).
fn machine<M: Program, N: Into<Option<M>>>(
    new: fn(M::Model, &VerifiedSet) -> N,
    set: &VerifiedSet,
) -> Option<M> {
    new(M::Model::of_set(set.set())?, set).into()
}

fn build<M: Program, N: Into<Option<M>>>(
    new: fn(M::Model, &VerifiedSet) -> N,
    set: &VerifiedSet,
    cartridge: Option<&VerifiedSet>,
) -> Option<Box<dyn Engine>> {
    let mut machine: M = machine(new, set)?;
    if let Some(cartridge) = cartridge
        && !machine.insert(cartridge)
    {
        return None;
    }
    Some(Box::new(Opponent::new(name(set.set())?, machine)))
}

/// A family for each machine type: its sets are its models', its constructor its `new`.
macro_rules! families {
    ($($Machine:ty),+ $(,)?) => {
        &[$(MachineFamily {
            sets: <<$Machine as Program>::Model as Catalogued>::SETS,
            build: |set, cartridge| build::<$Machine, _>(<$Machine>::new, set, cartridge),
            #[cfg(test)]
            takes_level: |set, text| {
                let machine = machine::<$Machine, _>(<$Machine>::new, set);
                machine.is_some_and(|machine| Program::level(&machine, text).is_some())
            },
        }),+]
    };
}

/// The families, each set in one of them.
static FAMILIES: &[MachineFamily] = families![
    arb::Machine,
    avrmax::Machine,
    blitz::Machine,
    boris::Machine,
    brikett::Machine,
    cc1::Player,
    cexpert::Machine,
    challenger::Machine,
    chess3008::Machine,
    chesscard::Card,
    chessking::Machine,
    chessmate::Machine,
    chessmst::Machine,
    chesster::Machine,
    chesstrv::Machine,
    companion::Machine,
    companion2::Machine,
    compuchess::Machine,
    computachess::Machine,
    conchess::Machine,
    conic::Machine,
    cp2000::Machine,
    csc::Machine,
    cyrus::Machine,
    debut::Machine,
    delta1::Machine,
    desdis::Machine,
    diablo::Machine,
    dominator::Machine,
    eag68k::Machine,
    elegance::Machine,
    elite::Machine,
    europa::Machine,
    excalibur::Machine,
    exechess::Machine,
    fidelity::Machine,
    ggm::Machine,
    gk2000::Machine,
    h8pressure::Machine,
    hmcs_keypad::Machine,
    im01::Machine,
    intchess::Machine,
    intel02::Player,
    ivan::Machine,
    korchnoi::Machine,
    leonardo::Machine,
    mark5::Machine,
    master::Machine,
    mattel::Player,
    mephisto::Machine,
    mephisto68k::Machine,
    minichess::Machine,
    mm1::Machine,
    mm6::Machine,
    modular::Machine,
    mondial::Machine,
    mondial68k::Machine,
    montec::Machine,
    nmicro::Machine,
    novag::Machine,
    novag6301::Machine,
    novagh8::Machine,
    polgar::Machine,
    polgar::risc::Machine,
    primo::Machine,
    prodigy::Machine,
    risc::Machine,
    robotadv::Machine,
    roma2::Machine,
    savant::Player,
    sc2::Machine,
    sc9::Machine,
    sc12::Machine,
    scc::Machine,
    scisys::Machine,
    sdiamond::Machine,
    sensory48::Machine,
    senterprise::Machine,
    sexpert::Machine,
    sphinx40::Machine,
    sphinx400::Machine<sphinx400::Junior>,
    sphinx400::Machine<sphinx400::Royal>,
    ssapphire::Machine,
    ssystem3::Machine,
    stratos::Machine,
    superstar::Machine,
    triomphe::Machine,
    tryom::Machine,
    tschess::Machine,
    turbo16k::Machine,
    vip::Machine,
    y301xl::Machine,
    yeno::Machine,
];

fn family(set: &str) -> Option<&'static MachineFamily> {
    let set = rom::canonical_set(set);
    FAMILIES.iter().find(|family| family.sets.contains(&set))
}

/// A machine of the crate plays the program of MAME's set `set`.
pub fn plays(set: &str) -> bool {
    family(set).is_some()
}

/// The machines shown under another name than their programs' in [`rom::KNOWN`] and
/// [`rom::SHARED_ARCHIVES`].
const NAMES: [(&str, &str); 29] = [
    ("academyga", "Academy (German, 1988) 1989"),
    ("academygb", "Academy (German, first) 1989"),
    ("amsterdg", "Amsterdam (Glasgow) 1985"),
    ("centurion", "Saitek Kasparov Centurion"),
    ("cncchess", "Computer Chess 1979"),
    ("cougar", "Saitek Kasparov Cougar"),
    ("dallas16g", "Dallas (Glasgow) 1986"),
    ("dallas32a", "Dallas 68020 (2) 1986"),
    ("debutm", "Mirage 1994"),
    ("excal", "Mephisto Excalibur 1983"),
    ("excaltm", "Mephisto Excalibur WCCC 1983"),
    ("fcc10", "The Final ChessCard 1.0"),
    ("fcc15", "The Final ChessCard 1.5"),
    ("fcc20", "The Final ChessCard 2.0"),
    ("fcc36", "The Final ChessCard 3.6"),
    ("fexcel12", "Excellence EP12 1985"),
    ("fexcel12a", "Excellence EP12a 1985"),
    ("gk2000", "Saitek Kasparov GK 2000 (1997)"),
    ("gk2000a", "Saitek Kasparov GK 2000 (1992)"),
    ("gk2100", "Saitek Kasparov GK 2100"),
    ("gms30", "Sargon 3.0 GMS 1981"),
    ("gms40", "Sargon 4.0 GMS 1984"),
    ("granits", "Granit S 1986"),
    ("master", "Chess King Master 1983"),
    ("mchess", "Computer Chess 1980"),
    ("mm6", "Mephisto MM VI 1996"),
    ("roma16g", "Roma (Glasgow) 1987"),
    ("tatrain", "Saitek Kasparov Turbo Advanced Trainer (1997)"),
    ("tatraina", "Saitek Kasparov Turbo Advanced Trainer (1992)"),
];

/// The machine's name for the screens.
pub fn name(set: &str) -> Option<&'static str> {
    NAMES
        .iter()
        .find(|(of, _)| *of == set)
        .map(|&(_, name)| name)
        .or_else(|| rom::set_name(set))
}

/// The engine playing the program of `set` ([`rom::load_set`]), at its first level (its `Level`
/// option sets another); `None` if no machine of the crate is this set. To insert a cartridge use
/// [`crate::cartridge::engine`].
///
/// Its `RealTime` option ([`crate::follow::REAL_TIME`]) sets how its machine's time goes with
/// the wall clock's: `off` (as fast as the host allows, the default), `real` or `live`
/// ([`crate::follow::Speed`]); a live machine runs on in the engine's idle time
/// (`Engine::idle`).
pub fn engine(set: &VerifiedSet) -> Option<Box<dyn Engine>> {
    (family(set.set())?.build)(set, None)
}

/// [`engine`], with a cartridge in the machine's socket; `None` if it has no socket.
pub(crate) fn engine_with(set: &VerifiedSet, cartridge: &VerifiedSet) -> Option<Box<dyn Engine>> {
    (family(set.set())?.build)(set, Some(cartridge))
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use femtochess_core::preferences::vintage_levels;
    use shakmaty::uci::UciMove;
    use shakmaty::{Chess, Position};

    use super::*;
    use crate::cartridge;
    use crate::follow::Hands;
    use crate::rom::{KNOWN, SHARED_ARCHIVES};

    fn sets() -> impl Iterator<Item = &'static str> {
        FAMILIES.iter().flat_map(|family| family.sets).copied()
    }

    #[test]
    fn each_set_is_in_one_family() {
        let mut seen = BTreeSet::new();
        for set in sets() {
            assert!(seen.insert(set), "{set} twice");
        }
    }

    /// Every program of the catalogue is a machine's or a cartridge's, and every machine has its
    /// program there.
    #[test]
    fn the_catalogue_and_the_families_agree() {
        let catalogue: BTreeSet<&str> = KNOWN
            .iter()
            .map(|file| file.set)
            .chain(SHARED_ARCHIVES.map(|row| row.0))
            .collect();
        let machines: BTreeSet<&str> = sets().collect();
        let cartridges: BTreeSet<&str> = sets()
            .flat_map(cartridge::options)
            .copied()
            .filter(|set| !plays(set))
            .collect();
        assert_eq!(&machines | &cartridges, catalogue);
    }

    #[test]
    fn each_set_builds_its_machine_under_its_name() {
        for set in sets() {
            let engine = engine(&VerifiedSet::blank(set)).unwrap_or_else(|| panic!("{set}"));
            assert_eq!(Some(engine.name()), name(set));
        }
    }

    #[test]
    fn each_host_has_a_socket_for_its_cartridges() {
        for host in sets() {
            for cartridge in cartridge::options(host) {
                let [host_set, inserted] = [host, cartridge].map(VerifiedSet::blank);
                assert!(
                    engine_with(&host_set, &inserted).is_some(),
                    "{cartridge} in {host}"
                );
            }
        }
        assert!(engine_with(&VerifiedSet::blank("nvip"), &VerifiedSet::blank("cb9")).is_none());
    }

    /// A level offered to the player and not taken by the machine would be played at another.
    #[test]
    fn the_machines_take_the_levels_offered() {
        let mut refused = Vec::new();
        for family in FAMILIES {
            for set in family.sets {
                let blank = VerifiedSet::blank(set);
                let offered = vintage_levels(set).iter().map(|level| level.option);
                refused.extend(
                    offered
                        .filter(|text| !(family.takes_level)(&blank, text))
                        .map(|text| (set, text)),
                );
            }
        }
        assert!(refused.is_empty(), "{refused:?}");
    }

    /// A queen-only adapter must stop before it enters the wrong piece, even
    /// when that queen and the requested rook or bishop could make the same move.
    #[test]
    fn unsupported_underpromotions_do_not_change_the_board() {
        let race = "a2a4 h7h5 a4a5 h5h4 a5a6 h4h3 a6b7 h3g2";
        let position = race
            .split_whitespace()
            .fold(Chess::default(), |mut p, token| {
                let mv = UciMove::from_ascii(token.as_bytes())
                    .expect("UCI")
                    .to_move(&p)
                    .expect(token);
                p.play_unchecked(mv);
                p
            });
        fn check(board: &mut impl Hands, position: &Chess) {
            let before = board.seconds();
            for token in ["b7a8r", "b7a8b", "b7a8n"] {
                let mv = UciMove::from_ascii(token.as_bytes())
                    .expect("UCI")
                    .to_move(position)
                    .expect(token);
                assert!(board.play(position, mv, &|| false).is_err());
                assert_eq!(board.seconds(), before);
            }
        }
        for model in [
            scisys::Model::Strong,
            scisys::Model::Classical,
            scisys::Model::HyperModern,
        ] {
            check(
                &mut scisys::Machine::new(model, &VerifiedSet::blank(model.set())),
                &position,
            );
        }
        for model in [
            sensory48::Model::Advanced,
            sensory48::Model::AdvancedZ8,
            sensory48::Model::Sc6,
        ] {
            check(
                &mut sensory48::Machine::new(model, &VerifiedSet::blank(model.set())),
                &position,
            );
        }
    }
}
