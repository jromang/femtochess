//! Run unchanged machine implementations on RV32. Each line on stdout
//! makes one write syscall, timestamped by the QEMU plugin.
use femtochess_retro as retro;
use retro::follow::{Clocked as _, Hands};
use retro::models::Catalogued as _;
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
fn check_game(rom: &retro::rom::VerifiedSet, replies: Option<[&str; 3]>) {
    use shakmaty::{Chess, Position, uci::UciMove};
    let mut engine = retro::machines::engine(rom).unwrap();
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

/// A repeated request for the same position starts at the cached
/// post-input snapshot. Count only polls during that search, cancel
/// halfway through a replay and request the same reply again.
#[cfg(feature = "v11-state")]
fn v11_state(rom: &retro::rom::VerifiedSet) {
    use retro::eag68k::{Machine, Model};
    use retro::follow::LONGEST;
    use retro::opponent::Opponent;
    use shakmaty::{Chess, Position, uci::UciMove};
    use std::cell::Cell;

    // The engine's own stop flag cannot count how often it is looked at.
    let mut machine = Opponent::new("V11", Machine::new(Model::EagV11, rom));
    let mut find = |position: &Chess, history: &[Chess], stop: &dyn Fn() -> bool| {
        machine.find_within(position, history, LONGEST, stop)
    };
    let isolated = option_env!("FEMTOCHESS_BENCH_REPLAY") == Some("1");
    let mut history = vec![Chess::default()];
    for played in ["b1a3", "d2d4", "g1f3"] {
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
        let reply = find(&position, &history, &|| false).unwrap();
        assert!(position.is_legal(reply));
        let reply = if played == "b1a3" {
            assert_eq!(UciMove::from_standard(reply).to_string(), "e7e6");
            println!("initial e7e6");
            let polls = Cell::new(0);
            let count = || {
                polls.set(polls.get() + 1);
                false
            };
            // With a shared hash table the replay can legitimately
            // choose a different reply. Compare the whole sequence
            // against the control mode with the same table policy.
            let again = find(&position, &history, &count).unwrap();
            assert!(position.is_legal(again));
            println!("replay {}", UciMove::from_standard(again));
            let halfway = polls.get() / 2;
            assert!(halfway > 0);
            polls.set(0);
            let stop = || {
                count();
                polls.get() >= halfway
            };
            assert_eq!(find(&position, &history, &stop), None);
            assert!(polls.get() >= halfway);
            println!("cancelled at poll {halfway}");
            let resumed = find(&position, &history, &|| false).unwrap();
            assert!(position.is_legal(resumed));
            println!("resumed {}", UciMove::from_standard(resumed));
            if isolated {
                assert_eq!((again, resumed), (reply, reply));
            }
            resumed
        } else {
            reply
        };
        println!("move {}", UciMove::from_standard(reply));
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
            "pairs" => TraceMode::Pairs,
            "delayed" => TraceMode::Delayed,
            "fused" => TraceMode::Fused,
            "mono" => TraceMode::Mono,
            "multi" => TraceMode::Multi,
            "fanout" => TraceMode::Fanout,
            "split" => TraceMode::Split,
            "islands" => TraceMode::Islands,
            "cluster" => TraceMode::Cluster,
            "sink" => TraceMode::Sink,
            "narrow" => TraceMode::Narrow,
            "live" => TraceMode::Live,
            "scan" => TraceMode::Scan,
            "probe" => TraceMode::Probe,
            "walk" => TraceMode::Walk,
            "extend" => TraceMode::Extend,
            "copies" => TraceMode::Copies,
            "flow" => TraceMode::Flow,
            "counted" => TraceMode::Counted,
            "longbudget" => TraceMode::LongBudget,
            "longcounted" => TraceMode::LongCounted,
            "packed" => TraceMode::Packed,
            "paired" => TraceMode::Paired,
            "vector" => TraceMode::Vector,
            "stream" => TraceMode::Stream,
            "burst" => TraceMode::Burst,
            "compactburst" => TraceMode::CompactBurst,
            "latency" => TraceMode::Latency,
            "stagger" => TraceMode::Stagger,
            "ahead" => TraceMode::Ahead,
            "latebyte" => TraceMode::LateByte,
            "bytetest" => TraceMode::ByteTest,
            "latetest" => TraceMode::LateTest,
            "relboard" => TraceMode::RelBoard,
            "relstack" => TraceMode::RelStack,
            "relset" => TraceMode::RelSet,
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
    #[cfg(feature = "v11-state")]
    if set == "feagv11" {
        return v11_state(&load());
    }
    #[cfg(feature = "v5-state")]
    if set == "feagv5" {
        retro::eag68k::Machine::check_v5_pair(&load());
        eprintln!("V5 serial and parallel state matched through cancellation and resume");
        return;
    }
    #[cfg(feature = "h8-check")]
    if matches!(set.as_str(), "sdiamond" | "ssapphire") && std::env::var_os("H8S_GAME").is_some() {
        return check_game(&load(), Some(["d7d5", "e7e6", "g8f6"]));
    }
    #[cfg(feature = "sparc-check")]
    if matches!(set.as_str(), "osa_sparc" | "osa_sparc512a")
        && std::env::var_os("SPARC_GAME").is_some()
    {
        return check_game(&load(), Some(["e7e5", "f8a3", "e5e4"]));
    }
    #[cfg(feature = "arm")]
    if std::env::var_os("ARM_GAME").is_some() {
        return check_game(&load(), None);
    }
    #[cfg(feature = "h8")]
    if let Ok(played) = std::env::var("FIRST_MOVE") {
        use shakmaty::{Chess, Position, uci::UciMove};
        if !retro::machines::plays(set) {
            std::process::exit(77)
        }
        let mut engine = retro::machines::engine(&load()).unwrap();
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
        ($($module:ident),* $(,)?) => {
            $({
                use retro::$module::{Machine, Model};
                if let Some(model) = Model::of_set(set) {
                    return measure(Machine::new(model, &load()));
                }
            })*
        }
    }
    models!(
        risc, diablo, eag68k, mephisto68k, modular, mondial68k, roma2, sphinx40, desdis, avrmax,
        boris, brikett, chessking, chesstrv, compuchess, cp2000, debut, delta1, exechess, im01,
        minichess, mm1, nmicro, tryom, tschess, arb, cexpert, challenger, chessmst, chesster,
        companion2, conchess, csc, cyrus, dominator, elegance, elite, europa, fidelity, mark5,
        mephisto, mondial, montec, novag, novag6301, polgar, primo, robotadv, sc12, sc2, sc9, scc,
        senterprise, sexpert, ssystem3, stratos, superstar, triomphe, turbo16k, vip, y301xl, yeno,
        sensory48, scisys, ivan, mm6,
    );
    if let Some(model) = retro::leonardo::Model::of_set(set) {
        let host = retro::leonardo::Host::Alone(model);
        return measure(retro::leonardo::Machine::new(host, &load()));
    }
    std::process::exit(77)
}
