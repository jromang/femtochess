//! Every machine of the crate, by its MAME set: the engine that plays its program.

use femtochess_engines::Engine;

/// The sets of the modules that play one machine.
const ONE_MACHINE: [&str; 7] = [
    "compan",
    "intchess",
    "prodigy",
    crate::conic::SET,
    crate::conic::MODIFIED_SET,
    "cncchess3",
    "chmate",
];

/// A machine of the crate plays the program of MAME's set `set`.
#[expect(
    clippy::too_many_lines,
    reason = "to be replaced by the registry of #296"
)]
pub fn plays(set: &str) -> bool {
    use crate::{
        arb, avrmax, boris, brikett, cc1, cexpert, challenger, chesscard, chessking, chessmst,
        chesster, chesstrv, companion2, compuchess, computachess, conchess, cp2000, csc, cyrus,
        debut, delta1, desdis, diablo, dominator, eag68k, elegance, elite, europa, excalibur,
        exechess, fidelity, ggm, gk2000, hmcs_keypad, im01, intel02, ivan, leonardo, mark5, mattel,
        mephisto, mephisto68k, minichess, mm1, modular, mondial, mondial68k, montec, nmicro, novag,
        novag6301, novagh8, polgar, primo, risc, robotadv, roma2, savant, sc2, sc9, sc12, scc,
        scisys, sdiamond, sensory48, senterprise, sexpert, sphinx40, sphinx400, ssapphire,
        ssystem3, stratos, superstar, triomphe, tryom, tschess, turbo16k, vip, y301xl, yeno,
    };
    polgar::risc::plays(set)
        || risc::Model::of_set(set).is_some()
        || arb::Model::of_set(set).is_some()
        || novag::Model::of_set(set).is_some()
        || fidelity::Model::of_set(set).is_some()
        || mephisto68k::Model::of_set(set).is_some()
        || mephisto::Model::of_set(set).is_some()
        || polgar::Model::of_set(set).is_some()
        || mondial::Model::of_set(set).is_some()
        || montec::Model::of_set(set).is_some()
        || modular::Model::of_set(set).is_some()
        || roma2::Model::of_set(set).is_some()
        || mondial68k::Model::of_set(set).is_some()
        || eag68k::Model::of_set(set).is_some()
        || chesscard::model(set).is_some()
        || desdis::Model::of_set(set).is_some()
        || diablo::Model::of_set(set).is_some()
        || sphinx40::Model::of_set(set).is_some()
        || stratos::Model::of_set(set).is_some()
        || superstar::Model::of_set(set).is_some()
        || scisys::Model::of_set(set).is_some()
        || mark5::Model::of_set(set).is_some()
        || ssystem3::Model::of_set(set).is_some()
        || conchess::Model::of_set(set).is_some()
        || elite::Model::of_set(set).is_some()
        || csc::Model::of_set(set).is_some()
        || sc9::Model::of_set(set).is_some()
        || sc12::Model::of_set(set).is_some()
        || elegance::Model::of_set(set).is_some()
        || chesster::Model::of_set(set).is_some()
        || leonardo::Model::of_set(set).is_some()
        || leonardo::Module::of_set(set).is_some()
        || turbo16k::Model::of_set(set).is_some()
        || companion2::Model::of_set(set).is_some()
        || europa::Model::of_set(set).is_some()
        || senterprise::Model::of_set(set).is_some()
        || y301xl::Model::of_set(set).is_some()
        || primo::Model::of_set(set).is_some()
        || vip::Model::of_set(set).is_some()
        || novag6301::Model::of_set(set).is_some()
        || triomphe::Model::of_set(set).is_some()
        || boris::Model::of_set(set).is_some()
        || compuchess::Model::of_set(set).is_some()
        || chesstrv::Model::of_set(set).is_some()
        || delta1::Model::of_set(set).is_some()
        || tryom::Model::of_set(set).is_some()
        || cp2000::Model::of_set(set).is_some()
        || nmicro::Model::of_set(set).is_some()
        || exechess::Model::of_set(set).is_some()
        || brikett::Model::of_set(set).is_some()
        || mm1::Model::of_set(set).is_some()
        || sensory48::Model::of_set(set).is_some()
        || mattel::Model::of_set(set).is_some()
        || im01::Model::of_set(set).is_some()
        || debut::Model::of_set(set).is_some()
        || chessking::Model::of_set(set).is_some()
        || challenger::Model::of_set(set).is_some()
        || cc1::Model::of_set(set).is_some()
        || scc::Model::of_set(set).is_some()
        || sc2::Model::of_set(set).is_some()
        || chessmst::Model::of_set(set).is_some()
        || cyrus::Model::of_set(set).is_some()
        || savant::Model::of_set(set).is_some()
        || robotadv::Model::of_set(set).is_some()
        || avrmax::Model::of_set(set).is_some()
        || computachess::Model::of_set(set).is_some()
        || set == "master"
        || intel02::Model::of_set(set).is_some()
        || ggm::Model::of_set(set).is_some()
        || excalibur::Model::of_set(set).is_some()
        || set == "ch3008"
        || gk2000::Model::of_set(set).is_some()
        || matches!(
            set,
            "prisma" | "chessac" | "schachak" | "slegend" | "kchal" | "kchala" | "regency"
        )
        || novagh8::Model::of_set(set).is_some()
        || set == sdiamond::SET
        || set == ssapphire::SET
        || matches!(set, "kblitz" | "kblitza" | "kblitzx" | "kblitzxa")
        || ivan::Model::of_set(set).is_some()
        || set == "mm6"
        || sphinx400::Model::of_set(set).is_some()
        || hmcs_keypad::Model::of_set(set).is_some()
        || minichess::Model::of_set(set).is_some()
        || tschess::Model::of_set(set).is_some()
        || ONE_MACHINE.contains(&set)
        || sexpert::Model::of_set(set).is_some()
        || cexpert::Model::of_set(set).is_some()
        || dominator::Model::of_set(set).is_some()
        || yeno::Model::of_set(set).is_some()
}

/// The engine playing the program of MAME's set `set`, from the set's ROMs in order
/// ([`crate::rom::load_set`]), at its first level (its `Level` option sets another); `None` if
/// no machine of the crate is this set. To insert a cartridge use [`crate::cartridge::engine`].
///
/// Its `RealTime` option ([`crate::follow::REAL_TIME`]) sets how its machine's time goes with
/// the wall clock's: `off` (as fast as the host allows, the default), `real` or `live`
/// ([`crate::follow::Speed`]); a live machine runs on in the engine's idle time
/// (`Engine::idle`).
#[expect(
    clippy::too_many_lines,
    reason = "to be replaced by the registry of #296"
)]
pub fn engine(set: &str, rom: &[u8]) -> Option<Box<dyn Engine>> {
    use crate::{
        arb, avrmax, blitz, boris, brikett, cc1, cexpert, challenger, chess3008, chesscard,
        chessking, chessmate, chessmst, chesster, chesstrv, companion, companion2, compuchess,
        computachess, conchess, conic, cp2000, csc, cyrus, debut, delta1, desdis, diablo,
        dominator, eag68k, elegance, elite, europa, excalibur, exechess, fidelity, ggm, gk2000,
        h8pressure, hmcs_keypad, im01, intchess, intel02, ivan, korchnoi, leonardo, mark5, master,
        mattel, mephisto, mephisto68k, minichess, mm1, mm6, modular, mondial, mondial68k, montec,
        nmicro, novag, novag6301, novagh8, opponent, polgar, primo, prodigy, risc, robotadv, roma2,
        savant, sc2, sc9, sc12, scc, scisys, sdiamond, sensory48, senterprise, sexpert, sphinx40,
        sphinx400, ssapphire, ssystem3, stratos, superstar, triomphe, tryom, tschess, turbo16k,
        vip, y301xl, yeno,
    };
    if polgar::risc::plays(set) {
        return opponent::engine(set, polgar::risc::Machine::new(rom)?);
    }
    if let Some(model) = risc::Model::of_set(set) {
        return (rom.len() == model.size())
            .then(|| opponent::engine(set, risc::Machine::new(model, rom)))?;
    }
    if let Some(model) = arb::Model::of_set(set) {
        return Some(Box::new(arb::Sargon::new(model, rom, 0)));
    }
    if let Some(model) = novag::Model::of_set(set) {
        return Some(Box::new(novag::Novag::new(model, rom, 1)));
    }
    if let Some(model) = fidelity::Model::of_set(set) {
        return Some(Box::new(fidelity::Fidelity::new(model, rom, 6)));
    }
    if let Some(model) = mephisto68k::Model::of_set(set) {
        return Some(Box::new(mephisto68k::Mephisto68k::new(
            model,
            rom,
            model.first_level(),
        )));
    }
    if let Some(model) = mephisto::Model::of_set(set) {
        return Some(Box::new(mephisto::Mephisto::new(
            model,
            rom,
            mephisto::Level::default(),
        )));
    }
    if let Some(model) = polgar::Model::of_set(set) {
        return Some(Box::new(polgar::Polgar::new(model, rom, "")));
    }
    if let Some(model) = mondial::Model::of_set(set) {
        return Some(Box::new(mondial::Mondial::new(model, rom, "")));
    }
    if let Some(model) = montec::Model::of_set(set) {
        return Some(Box::new(montec::MonteCarlo::new(model, rom, "")));
    }
    if let Some(model) = modular::Model::of_set(set) {
        return Some(Box::new(modular::Modular::new(model, rom, "")));
    }
    if let Some(model) = roma2::Model::of_set(set) {
        return Some(Box::new(roma2::Roma2::new(model, rom, "")));
    }
    if let Some(model) = mondial68k::Model::of_set(set) {
        return Some(Box::new(mondial68k::Mondial68k::new(model, rom, "")));
    }
    if let Some(model) = chesscard::model(set) {
        return chesscard::engine(model, rom);
    }
    if let Some(model) = eag68k::Model::of_set(set) {
        return Some(Box::new(eag68k::Fidelity68k::new(model, rom, "")));
    }
    if let Some(model) = desdis::Model::of_set(set) {
        return Some(Box::new(desdis::Designer::new(model, rom, "")));
    }
    if let Some(model) = diablo::Model::of_set(set) {
        return Some(Box::new(diablo::Diablo::new(model, rom, "")));
    }
    if let Some(model) = sphinx40::Model::of_set(set) {
        return Some(Box::new(sphinx40::Sphinx40::new(model, rom, "")));
    }
    if let Some(model) = stratos::Model::of_set(set) {
        return Some(Box::new(stratos::Stratos::new(model, rom, "")));
    }
    if let Some(model) = superstar::Model::of_set(set) {
        return Some(Box::new(superstar::Superstar::new(model, rom, "")));
    }
    if let Some(model) = scisys::Model::of_set(set) {
        return Some(Box::new(scisys::SciSys::new(model, rom, "")));
    }
    if let Some(model) = mark5::Model::of_set(set) {
        return Some(Box::new(mark5::Mark5::new(model, rom, "")));
    }
    if let Some(model) = ssystem3::Model::of_set(set) {
        return Some(Box::new(ssystem3::SuperSystem::new(model, rom, "")));
    }
    if let Some(model) = conchess::Model::of_set(set) {
        return Some(Box::new(conchess::Conchess::new(model, rom, "")));
    }
    if let Some(model) = sexpert::Model::of_set(set) {
        return Some(Box::new(sexpert::SuperExpert::new(model, rom, "")));
    }
    if let Some(model) = cexpert::Model::of_set(set) {
        return Some(Box::new(cexpert::Constellation::new(model, rom, "")));
    }
    if let Some(model) = dominator::Model::of_set(set) {
        return Some(Box::new(dominator::Sphinx::new(model, rom, "")));
    }
    if let Some(model) = yeno::Model::of_set(set) {
        return Some(Box::new(yeno::Yeno::new(model, rom, "")));
    }
    if let Some(model) = elite::Model::of_set(set) {
        return Some(Box::new(elite::Elite::new(model, rom, "")));
    }
    if let Some(model) = csc::Model::of_set(set) {
        return Some(Box::new(csc::Csc::new(model, rom, "")));
    }
    if let Some(model) = sc9::Model::of_set(set) {
        return Some(Box::new(sc9::Sensory9::new(model, rom, "")));
    }
    if let Some(model) = sc12::Model::of_set(set) {
        return Some(Box::new(sc12::Sensory12::new(model, rom, "")));
    }
    if let Some(model) = elegance::Model::of_set(set) {
        return Some(Box::new(elegance::Elegance::new(model, rom, "")));
    }
    if let Some(model) = chesster::Model::of_set(set) {
        return Some(Box::new(chesster::Chesster::new(model, rom, "")));
    }
    if let Some(module) = leonardo::Module::of_set(set) {
        return leonardo::module_engine(module, set, rom, None);
    }
    if let Some(model) = leonardo::Model::of_set(set) {
        return Some(Box::new(leonardo::Leonardo::new(model, rom, "")));
    }
    if let Some(model) = turbo16k::Model::of_set(set) {
        return Some(Box::new(turbo16k::Turbo16k::new(model, rom, "")));
    }
    if let Some(model) = companion2::Model::of_set(set) {
        return Some(Box::new(companion2::Companion2::new(model, rom, "")));
    }
    if let Some(model) = europa::Model::of_set(set) {
        return Some(Box::new(europa::Morsch::new(model, rom, "")));
    }
    if let Some(model) = senterprise::Model::of_set(set) {
        return Some(Box::new(senterprise::SuperEnterprise::new(model, rom, "")));
    }
    if let Some(model) = y301xl::Model::of_set(set) {
        return Some(Box::new(y301xl::Yeno301::new(model, rom, "")));
    }
    if let Some(model) = primo::Model::of_set(set) {
        return Some(Box::new(primo::Primo::new(model, rom, "")));
    }
    if let Some(model) = vip::Model::of_set(set) {
        return Some(Box::new(vip::Vip::new(model, rom, "")));
    }
    if let Some(model) = novag6301::Model::of_set(set) {
        return Some(Box::new(novag6301::Novag6301::new(model, rom, "")));
    }
    if let Some(model) = triomphe::Model::of_set(set) {
        return Some(Box::new(triomphe::Triomphe::new(model, rom, "")));
    }
    if let Some(model) = boris::Model::of_set(set) {
        return Some(Box::new(boris::Boris::new(model, rom, "")));
    }
    if let Some(model) = compuchess::Model::of_set(set) {
        return Some(Box::new(compuchess::CompuChess::new(model, rom, "")));
    }
    if let Some(model) = chesstrv::Model::of_set(set) {
        return Some(Box::new(chesstrv::ChessTraveler::new(model, rom, "")));
    }
    if let Some(model) = delta1::Model::of_set(set) {
        return Some(Box::new(delta1::Delta1::new(model, rom, "")));
    }
    if let Some(model) = tryom::Model::of_set(set) {
        return Some(Box::new(tryom::Tryom::new(model, rom, "")));
    }
    if let Some(model) = cp2000::Model::of_set(set) {
        return Some(Box::new(cp2000::ChessPartner::new(model, rom, "")));
    }
    if let Some(model) = nmicro::Model::of_set(set) {
        return Some(Box::new(nmicro::MicroChess::new(model, rom, "")));
    }
    if let Some(model) = exechess::Model::of_set(set) {
        return Some(Box::new(exechess::ExecutiveChess::new(model, rom, "")));
    }
    if let Some(model) = brikett::Model::of_set(set) {
        return Some(Box::new(brikett::Brikett::new(model, rom, "")));
    }
    if let Some(model) = mm1::Model::of_set(set) {
        return Some(Box::new(mm1::Mm1::new(model, rom, "")));
    }
    if let Some(model) = sensory48::Model::of_set(set) {
        return Some(Box::new(sensory48::Sensory48::new(
            model,
            rom,
            if set == "nmicro2" { "2" } else { "" },
        )));
    }
    if let Some(model) = mattel::Model::of_set(set) {
        return Some(Box::new(mattel::Mattel::new(model, rom, "")));
    }
    if let Some(model) = im01::Model::of_set(set) {
        return Some(Box::new(im01::Im01::new(model, rom, "1")));
    }
    if let Some(model) = debut::Model::of_set(set) {
        return Some(Box::new(debut::Debut::new(model, rom, "0")));
    }
    if let Some(model) = chessking::Model::of_set(set) {
        return Some(Box::new(chessking::ChessKing::new(model, rom, "2")));
    }
    if let Some(model) = challenger::Model::of_set(set) {
        return Some(Box::new(challenger::Challenger::new(model, rom, "")));
    }
    if let Some(model) = cc1::Model::of_set(set) {
        return Some(Box::new(cc1::FirstChallenger::new(model, rom, "")));
    }
    if let Some(model) = scc::Model::of_set(set) {
        return Some(Box::new(scc::SensoryChallenger::new(model, rom, "")));
    }
    if let Some(model) = sc2::Model::of_set(set) {
        return Some(Box::new(sc2::Sc2::new(model, rom, "")));
    }
    if let Some(model) = chessmst::Model::of_set(set) {
        return Some(Box::new(chessmst::ChessMaster::new(model, rom, "")));
    }
    if let Some(model) = cyrus::Model::of_set(set) {
        return Some(Box::new(cyrus::Cyrus::new(model, rom, "")));
    }
    if let Some(model) = savant::Model::of_set(set) {
        return Some(Box::new(savant::Savant::new(model, rom, "")));
    }
    if let Some(model) = robotadv::Model::of_set(set) {
        return Some(Box::new(robotadv::RobotAdversary::new(model, rom, "")));
    }
    if let Some(model) = avrmax::Model::of_set(set) {
        return Some(Box::new(avrmax::AvrMax::new(model, rom, "")));
    }
    if let Some(model) = computachess::Model::of_set(set) {
        return computachess::engine(model, set, rom);
    }
    if set == "master" {
        return Some(Box::new(master::Master::new(rom, "2")));
    }
    if let Some(model) = intel02::Model::of_set(set) {
        return Some(Box::new(intel02::Intellect::new(model, rom, "")));
    }
    if let Some(model) = ggm::Model::of_set(set) {
        return Some(Box::new(ggm::Ggm::new(model, rom, "")));
    }
    if let Some(model) = excalibur::Model::of_set(set) {
        return Some(Box::new(excalibur::Excalibur::new(model, rom, "0")));
    }
    if set == "ch3008" {
        return chess3008::engine(set, rom);
    }
    if let Some(model) = gk2000::Model::of_set(set) {
        return Some(Box::new(gk2000::Gk2000::new(model, rom, "")));
    }
    if matches!(
        set,
        "prisma" | "chessac" | "schachak" | "slegend" | "kchal" | "kchala" | "regency"
    ) {
        return h8pressure::engine(set, rom);
    }
    if set == ssapphire::SET {
        return ssapphire::engine(rom);
    }
    if set == sdiamond::SET {
        return sdiamond::engine(rom);
    }
    if let Some(model) = novagh8::Model::of_set(set) {
        return Some(Box::new(novagh8::Novag::new(model, rom, "")));
    }
    if matches!(set, "kblitz" | "kblitza" | "kblitzx" | "kblitzxa") {
        return blitz::engine(set, rom);
    }
    if let Some(model) = ivan::Model::of_set(set) {
        return Some(Box::new(ivan::Ivan::new(model, rom, "")));
    }
    if set == "mm6" {
        return Some(Box::new(mm6::Mm6::new(rom, "a4")));
    }
    if let Some(model) = sphinx400::Model::of_set(set) {
        return sphinx400::engine(model, set, rom);
    }
    if let Some(model) = hmcs_keypad::Model::of_set(set) {
        return hmcs_keypad::engine(model, set, rom);
    }
    if let Some(model) = minichess::Model::of_set(set) {
        return Some(Box::new(minichess::MiniChess::new(model, rom, "")));
    }
    if let Some(model) = tschess::Model::of_set(set) {
        return Some(Box::new(tschess::TravelSensor::new(model, rom, "")));
    }
    match set {
        "compan" => Some(Box::new(companion::Companion::new(rom, ""))),
        "intchess" => Some(Box::new(intchess::IntelligentChess::new(rom, ""))),
        "prodigy" => Some(Box::new(prodigy::Prodigy::new(rom, ""))),
        "cncchess3" => Some(Box::new(korchnoi::Korchnoi::new(rom))),
        conic::SET => Some(Box::new(conic::Conic::new(rom, ""))),
        conic::MODIFIED_SET => Some(Box::new(conic::Conic::modified(rom, ""))),
        "chmate" => Some(Box::new(chessmate::Chessmate::new(rom, ""))),
        _ => None,
    }
}
