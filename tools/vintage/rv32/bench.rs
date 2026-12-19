//! Run unchanged machine implementations on RV32. Each line on stdout
//! makes one write syscall, timestamped by the QEMU plugin.
use femtochess_retro as retro;
use retro::follow::Hands;
use std::io::Read;

fn measure(mut machine: impl Hands) {
    let stop = &|| false;
    let na3 = std::env::var("NA3_MS")
        .map(|ms| f64::from(ms.parse::<u32>().unwrap()) / 1000.0)
        .unwrap_or(2.0);
    for phase in ["boot", "poll", "play"] {
        if phase == "play" {
            #[cfg(not(feature = "na3"))]
            machine.go(stop).unwrap();
            #[cfg(feature = "na3")]
            {
                use shakmaty::{Chess, Move, Role, Square};
                let knight = Move::Normal {
                    role: Role::Knight,
                    from: Square::B1,
                    to: Square::A3,
                    capture: None,
                    promotion: None,
                };
                machine.play(&Chess::default(), knight, stop).unwrap();
            }
        }
        let start = machine.seconds();
        println!("start {phase}");
        let duration = if cfg!(feature = "na3") && phase == "play" {
            na3
        } else {
            0.125
        };
        machine.run(duration, stop).unwrap();
        std::hint::black_box(&machine);
        println!("end {}", machine.seconds() - start);
        if phase == "boot" {
            machine.run(0.875, stop).unwrap();
        }
    }
}

#[cfg(feature = "jit")]
mod jit;

fn main() {
    #[cfg(feature = "jit")]
    retro::jit68k::install(jit::execute);
    #[cfg(feature = "jit-check")]
    let _report = jit::Report;
    let set = &std::env::args().nth(1).unwrap();
    let mut buf = Vec::new();
    std::io::stdin().read_to_end(&mut buf).unwrap();
    let load = || retro::rom::load_set(&buf, set).unwrap();
    #[cfg(feature = "jit-check")]
    if set == "gen32" && std::env::var_os("JIT_GAME").is_some() {
        return jit::game(&load());
    }
    macro_rules! models {
        ($($module:ident $($transform:ident)?),* $(,)?) => {
            $({
                use retro::$module::{Machine, Model};
                if let Some(model) = Model::of_set(set) {
                    let bytes = &load();
                    $(let bytes = &model.$transform(bytes);)?
                    return measure(Machine::new(model, bytes));
                }
            })*
        }
    }
    models!(
        diablo image, eag68k image, mephisto68k image, modular image, mondial68k image,
        roma2 image, sphinx40 image, desdis image, avrmax, boris, brikett, chessking,
        chesstrv, compuchess, cp2000, debut, delta1, exechess, im01, minichess, mm1,
        nmicro, tryom, tschess, arb, cexpert, challenger, chessmst, chesster, companion2,
        conchess, csc, cyrus, dominator, elegance, elite, europa, fidelity, leonardo,
        mark5, mephisto, mondial, montec, novag, novag6301, polgar, primo, robotadv,
        sc12, sc2, sc9, scc, senterprise, sexpert, ssystem3, stratos, superstar, triomphe,
        turbo16k, vip, y301xl, yeno, sensory48, scisys, ivan,
    );
    if set == "mm6" {
        return measure(retro::mm6::Machine::new(&load()));
    }
    std::process::exit(77)
}
