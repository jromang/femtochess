use femtochess_retro::{machines, rom};
use shakmaty::{Chess, Position, uci::UciMove};

const SETS: [&str; 14] = [
    "risc2500",
    "risc2500a",
    "montreux",
    "tascr30",
    "tascr30a",
    "tascr30b",
    "tascr30g",
    "tascr40",
    "tascr40a",
    "tascr40b",
    "tascr40g",
    "mrisc",
    "mrisca",
    "mrisc2",
];

#[test]
fn arm_sets_reject_truncated_images() {
    for set in SETS {
        assert!(machines::plays(set), "{set}");
        assert!(machines::engine(set, &[0; 128]).is_none(), "{set}");
    }
}

#[test]
fn tasc_images_are_shared_but_engine_names_are_distinct() {
    for (set, archive, name) in rom::SHARED_ARCHIVES {
        assert_eq!(rom::canonical_set(set), set);
        assert_eq!(rom::archive_set(set), archive);
        let chips: Vec<_> = rom::set_files(set).collect();
        assert_eq!(chips.len(), 2);
        assert!(chips.iter().all(|chip| chip.set == archive));
        let image = vec![0; chips.iter().map(|chip| chip.size).sum()];
        let engine = machines::engine(set, &image).expect(set);
        assert_eq!(engine.name(), name);
        assert_ne!(name, chips[0].name);
    }
}

#[test]
#[ignore = "requires local ROM sets"]
fn arm_replies_and_takeback() {
    let root = std::env::var("FEMTOCHESS_ROMS").expect("FEMTOCHESS_ROMS");
    for set in SETS {
        let archive = rom::archive_set(set);
        let rom = rom::load_set(
            &std::fs::read(format!("{root}/{archive}.zip")).expect(archive),
            set,
        )
        .expect(set);
        let mut engine = machines::engine(set, &rom).expect(set);
        let start = Chess::default();
        let reply = engine
            .go(&start, std::slice::from_ref(&start), &Default::default())
            .unwrap_or_else(|| panic!("{set} opening as white"))
            .best;
        assert!(start.is_legal(reply), "{set} white");
        let mut engine = machines::engine(set, &rom).expect(set);
        let mut history = vec![start];
        for input in ["e2e4", "g1f3", "d2d4"] {
            if input == "d2d4" {
                history.truncate(3);
            }
            let mut p = history.last().expect("position").clone();
            p.play_unchecked(
                input
                    .parse::<UciMove>()
                    .expect("UCI")
                    .to_move(&p)
                    .expect("legal input"),
            );
            history.push(p.clone());
            let reply = engine
                .go(&p, &history, &Default::default())
                .unwrap_or_else(|| panic!("{set} {input}"))
                .best;
            assert!(p.is_legal(reply), "{set} {input}");
            eprintln!("{set} {input} {}", UciMove::from_standard(reply));
            p.play_unchecked(reply);
            history.push(p);
        }
    }
}
