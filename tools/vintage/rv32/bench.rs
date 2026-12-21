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
        #[cfg(feature = "jit")]
        if phase == "play" {
            retro::rv32::with_search(|| machine.run(duration, stop)).unwrap();
        } else {
            machine.run(duration, stop).unwrap();
        }
        #[cfg(not(feature = "jit"))]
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

/// Match the board scenario, including the takeback. Time the same
/// answer_within calls as the fast-mode firmware log.
#[cfg(feature = "na3")]
fn v10_game(set: &[u8], na3: bool) {
    use retro::eag68k::{Key, Machine, Model};
    use shakmaty::{Chess, Position, uci::UciMove};
    let stop = &|| false;
    let model = Model::EagV10;
    let mut machine = Machine::new(model, &model.image(set));
    machine.run(1., stop).unwrap();
    machine.press(Key::NewGame, 1., stop).unwrap();
    machine.run(3., stop).unwrap();
    let mut position = Chess::default();
    let mut saved = None;
    let first = if na3 { "b1a3" } else { "e2e4" };
    let last_reply = if na3 { "g8f6" } else { "d7d5" };
    for (played, expected) in [(first, "e7e6"), ("d2d4", "d7d5"), ("g1f3", last_reply)] {
        if played == "g1f3" {
            (machine, position) = saved.take().unwrap();
        }
        let m = played
            .parse::<UciMove>()
            .unwrap()
            .to_move(&position)
            .unwrap();
        machine.play(&position, m, stop).unwrap();
        position.play_unchecked(m);
        let start = machine.seconds();
        println!("start {played}");
        #[cfg(feature = "jit")]
        let reply =
            retro::rv32::with_search(|| machine.answer_within(&position, 10., stop)).unwrap();
        #[cfg(not(feature = "jit"))]
        let reply = machine.answer_within(&position, 10., stop).unwrap();
        println!("end {}", machine.seconds() - start);
        assert_eq!(
            reply.m,
            expected
                .parse::<UciMove>()
                .unwrap()
                .to_move(&position)
                .unwrap()
        );
        position.play_unchecked(reply.m);
        if played == first {
            saved = Some((machine.clone(), position.clone()));
        }
    }
}

/// Run through the normal engine so that the takeback exercises cached
/// CPU snapshots as well as native code and the interpreted peripheral bus.
#[cfg(any(feature = "h8-check", feature = "sparc-check", feature = "arm"))]
fn check_game(set: &str, rom: &[u8], replies: Option<[&str; 3]>) {
    use shakmaty::{Chess, Position, uci::UciMove};
    let mut engine = retro::machines::engine(set, rom).unwrap();
    let mut history = vec![Chess::default()];
    for (index, played) in ["b1a3", "d2d4", "g1f3"].into_iter().enumerate() {
        if played == "g1f3" {
            history.truncate(3);
        }
        let mut position = history.last().unwrap().clone();
        let mv = played
            .parse::<UciMove>()
            .unwrap()
            .to_move(&position)
            .unwrap();
        position.play_unchecked(mv);
        history.push(position.clone());
        let reply = engine
            .go(&position, &history, &Default::default())
            .unwrap()
            .best;
        assert!(position.is_legal(reply));
        if let Some(expected) = replies {
            assert_eq!(UciMove::from_standard(reply).to_string(), expected[index]);
        } else {
            println!("move {}", UciMove::from_standard(reply));
        }
        position.play_unchecked(reply);
        history.push(position);
    }
}

fn main() {
    #[cfg(feature = "h8")]
    if let Ok(mode) = std::env::var("V11_TRACES") {
        use retro::jit68k::TraceMode;
        match mode.as_str() {
            "baseline" => TraceMode::Baseline,
            "layout" => TraceMode::Layout,
            "inline" => TraceMode::Inline,
            "grouped" => TraceMode::Grouped,
            "inplace" => TraceMode::InPlace,
            "linear" => TraceMode::Linear,
            "strict" => TraceMode::Strict,
            "chains" => TraceMode::Chains,
            "dense" => TraceMode::Dense,
            "combined" => TraceMode::Combined,
            "budget" => TraceMode::Budget,
            "reuse" => TraceMode::Reuse,
            "wide-budget" => TraceMode::WideBudget,
            _ => panic!("unknown V11_TRACES setting {mode}"),
        }
        .select();
    }
    #[cfg(feature = "jit")]
    retro::jit68k::install(jit::execute);
    #[cfg(feature = "jit")]
    if std::env::var_os("V5_PARALLEL").is_some() {
        retro::eag68k::install_v5_worker(|job| std::thread::Builder::new().spawn(job));
    }
    #[cfg(feature = "jit")]
    if std::env::var_os("INTERPRET").is_none() {
        retro::rv32::install_regions(jit::region);
    }
    #[cfg(feature = "jit-check")]
    let _report = std::env::var_os("INTERPRET")
        .is_none()
        .then_some(())
        .map(|_| jit::Report);
    #[cfg(feature = "arm-check")]
    if std::env::var_os("ARM_BLOCKS").is_some() {
        eprintln!("{} ARM block cases", retro::cpu::check_arm_blocks());
        return;
    }
    #[cfg(feature = "sparc-check")]
    if std::env::var_os("SPARC_OPCODES").is_some() {
        eprintln!(
            "{} SPARClite arithmetic cases",
            retro::cpu::check_sparc_arithmetic()
        );
        return;
    }
    #[cfg(feature = "jit-check")]
    if std::env::var_os("JIT_OPCODES").is_some() {
        let classic = retro::jit68k::check_classic();
        eprintln!("{classic} native MC68000 opcode forms");
        assert!(classic > 0);
        let count = retro::jit68k::check_regions();
        eprintln!("{count} native opcode forms");
        assert!(count > 0);
        return;
    }
    #[cfg(feature = "avr-check")]
    if std::env::var_os("AVR_OPCODES").is_some() {
        let n = retro::cpu::avr8::check_opcodes();
        eprintln!("{n} native AVR opcode forms");
        return;
    }
    #[cfg(feature = "h8-check")]
    if std::env::var_os("H8S_OPCODES").is_some() {
        let n = retro::cpu::h8s::check_opcodes();
        eprintln!("{n} native H8S opcode forms");
        assert!(n > 40_000);
        return;
    }
    #[cfg(feature = "h8-check")]
    if std::env::var_os("H8_OPCODES").is_some() {
        let n = retro::cpu::h8::check_opcodes();
        eprintln!("{n} native H8 opcode forms");
        return;
    }
    let set = &std::env::args().nth(1).unwrap();
    let mut buf = Vec::new();
    std::io::stdin().read_to_end(&mut buf).unwrap();
    let load = || retro::rom::load_set(&buf, set).unwrap();
    #[cfg(feature = "v5-state")]
    if set == "feagv5" {
        retro::eag68k::Machine::check_v5_pair(&load());
        eprintln!("V5 serial and parallel state matched through cancellation and resume");
        return;
    }
    #[cfg(feature = "h8-check")]
    if set == "sdiamond" && std::env::var_os("H8S_GAME").is_some() {
        return check_game(set, &load(), Some(["d7d5", "e7e6", "g8f6"]));
    }
    #[cfg(feature = "sparc-check")]
    if set == "osa_sparc" && std::env::var_os("SPARC_GAME").is_some() {
        return check_game(set, &load(), Some(["e7e5", "f8a3", "e5e4"]));
    }
    #[cfg(feature = "arm")]
    if std::env::var_os("ARM_GAME").is_some() {
        return check_game(set, &load(), None);
    }
    #[cfg(feature = "h8")]
    if let Ok(played) = std::env::var("FIRST_MOVE") {
        use shakmaty::{Chess, Position, uci::UciMove};
        if !retro::machines::plays(set) {
            std::process::exit(77)
        }
        let mut engine = retro::machines::engine(set, &load()).unwrap();
        let start = Chess::default();
        let mut position = start.clone();
        position.play_unchecked(played.parse::<UciMove>().unwrap().to_move(&start).unwrap());
        let history = [start, position.clone()];
        let reply = engine
            .go(&position, &history, &Default::default())
            .expect("reply")
            .best;
        assert!(position.is_legal(reply));
        println!("move {}", UciMove::from_standard(reply));
        if option_env!("FEMTOCHESS_BENCH_REPLAY") == Some("1") {
            let again = engine
                .go(&position, &history, &Default::default())
                .expect("replay");
            assert_eq!(again.best, reply);
            println!("replay {}", UciMove::from_standard(again.best));
        }
        return;
    }
    #[cfg(feature = "na3")]
    if set == "feagv10"
        && let Ok(first) = std::env::var("V10_GAME")
    {
        return v10_game(&load(), first == "na3");
    }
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
        risc, diablo image, eag68k image, mephisto68k image, modular image, mondial68k image,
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
