//! Every machine of the crate, by its MAME set: the engine that plays its program.
//!
//! A family of machines is one line of [`FAMILIES`]. Its module holds the rest: its sets
//! (`models!`), its hardware, and how it is played ([`Program`]).

use femtochess_engines::Engine;

use crate::models::Catalogued;
use crate::opponent::{Opponent, Program};
use crate::rom::{self, VerifiedSet};

pub mod applied_concepts;
pub mod cxg;
pub mod dos;
pub mod fidelity;
pub mod gdr;
pub mod mephisto;
pub mod motorised;
pub mod novag;
pub mod other;
pub mod saitek;
pub mod soviet;
pub mod tasc;
pub mod yeno;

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
    applied_concepts::boris::Machine,
    applied_concepts::ggm::Machine,
    applied_concepts::prodigy::Machine,
    cxg::chess3008::Machine,
    cxg::computachess::Machine,
    cxg::dominator::Machine,
    cxg::senterprise::Machine,
    cxg::sphinx400::Machine<cxg::sphinx400::Junior>,
    cxg::sphinx400::Machine<cxg::sphinx400::Royal>,
    cxg::sphinx40::Machine,
    dos::Machine,
    fidelity::cc1::Player,
    fidelity::challenger::Machine,
    fidelity::chesster::Machine,
    fidelity::csc::Machine,
    fidelity::desdis::Machine,
    fidelity::eag68k::Machine,
    fidelity::elegance::Machine,
    fidelity::elite::Machine,
    fidelity::excellence::Machine,
    fidelity::sc12::Machine,
    fidelity::sc9::Machine,
    fidelity::scc::Machine,
    fidelity::sensory48::Machine,
    gdr::chessmst::Machine,
    gdr::sc2::Machine,
    mephisto::brikett::Machine,
    mephisto::europa::Machine,
    mephisto::excalibur::Machine,
    mephisto::mephisto68k::Machine,
    mephisto::mm1::Machine,
    mephisto::mm2::Machine,
    mephisto::mm6::Machine,
    mephisto::modular::Machine,
    mephisto::mondial68k::Machine,
    motorised::Machine,
    mephisto::mondial::Machine,
    mephisto::montec::Machine,
    mephisto::polgar::Machine,
    mephisto::polgar::risc::Machine,
    mephisto::roma2::Machine,
    novag::cexpert::Machine,
    novag::constellation::Machine,
    novag::diablo::Machine,
    novag::nmicro::Machine,
    novag::novag6301::Machine,
    novag::novagh8::Machine,
    novag::primo::Machine,
    novag::robotadv::Machine,
    novag::savant::Player,
    novag::sdiamond::Machine,
    novag::sexpert::Machine,
    novag::ssapphire::Machine,
    novag::vip::Machine,
    other::arb::Machine,
    other::avrmax::Machine,
    other::chessking::Machine,
    other::chessmate::Machine,
    other::compuchess::Machine,
    other::conchess::Machine,
    other::conic::Machine,
    other::cyrus::Machine,
    other::hmcs_keypad::Machine,
    other::ivan::Machine,
    other::korchnoi::Machine,
    other::master::Machine,
    other::mattel::Player,
    other::videopac::Machine,
    other::home::Machine,
    other::keyboard::Machine,
    other::sega::Machine,
    other::vcs::Machine,
    other::atari::Machine,
    other::aquarius::Machine,
    other::channel::Machine,
    other::zx81::Machine,
    other::superchess::Machine,
    other::triomphe::Machine,
    other::tryom::Machine,
    saitek::blitz::Machine,
    saitek::chesstrv::Machine,
    saitek::companion2::Machine,
    saitek::companion::Machine,
    saitek::cp2000::Machine,
    saitek::delta1::Machine,
    saitek::exechess::Machine,
    saitek::gk2000::Machine,
    saitek::h8pressure::Machine,
    saitek::intchess::Machine,
    saitek::leonardo::Machine,
    saitek::mark5::Machine,
    saitek::minichess::Machine,
    saitek::scisys::Machine,
    saitek::ssystem3::Machine,
    saitek::stratos::Machine,
    saitek::superstar::Machine,
    saitek::tschess::Machine,
    saitek::turbo16k::Machine,
    soviet::debut::Machine,
    soviet::im01::Machine,
    soviet::intel02::Player,
    tasc::chesscard::Card,
    tasc::chessmachine::Machine,
    tasc::risc::Machine,
    yeno::y301xl::Machine,
    yeno::y532xl::Machine,
];

fn family(set: &str) -> Option<&'static MachineFamily> {
    let set = rom::canonical_set(set);
    FAMILIES.iter().find(|family| family.sets.contains(&set))
}

/// A machine of the crate plays the program of MAME's set `set`.
pub fn plays(set: &str) -> bool {
    family(set).is_some()
}

/// The name of a machine during a game and in its record; or a cartridge's.
pub fn name(set: &str) -> Option<&'static str> {
    rom::machine(set)
        .map(|machine| machine.name)
        .or_else(|| rom::set_files(set).next().map(|chip| chip.name))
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

/// As [`engine`], with a card for slow DOS programs' initial states.
pub fn engine_on_card(
    set: &VerifiedSet,
    card: impl femtochess_platform::Files + 'static,
) -> Option<Box<dyn Engine>> {
    if let Some(model) = dos::Model::of_set(set.set()) {
        let machine = dos::Machine::new(model, set)?.with_card(card);
        Some(Box::new(Opponent::new(name(set.set())?, machine)))
    } else {
        engine(set)
    }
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
    use crate::rom::MACHINES;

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

    /// Every machine of the catalogue has its driver, and every driver's machine is there.
    #[test]
    fn the_catalogue_and_the_families_agree() {
        let catalogue: BTreeSet<&str> = MACHINES.iter().map(|machine| machine.set).collect();
        assert_eq!(sets().collect::<BTreeSet<&str>>(), catalogue);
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
            saitek::scisys::Model::Strong,
            saitek::scisys::Model::Classical,
            saitek::scisys::Model::HyperModern,
        ] {
            check(
                &mut saitek::scisys::Machine::new(model, &VerifiedSet::blank(model.set())),
                &position,
            );
        }
        for model in [
            fidelity::sensory48::Model::Advanced,
            fidelity::sensory48::Model::AdvancedZ8,
            fidelity::sensory48::Model::Sc6,
        ] {
            check(
                &mut fidelity::sensory48::Machine::new(model, &VerifiedSet::blank(model.set())),
                &position,
            );
        }
    }
}
