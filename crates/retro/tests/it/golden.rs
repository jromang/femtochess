//! A game of each machine, recorded: played again, it must be the same, move for move. The
//! machines are deterministic, so a move that changes means that the emulation has changed.
//!
//! `golden.tsv` holds, for each machine profile, the moves of a game with the machine as Black
//! and of one with it as White, at the quickest of the levels offered to the player. After a change that is meant
//! to change them, record them again with
//!
//! ```sh
//! FEMTOCHESS_BLESS=1 cargo test --release -p femtochess-retro --test it golden::games_ -- --ignored
//! ```
//!
//! Merge the sorted rows from `golden.*.part` into `golden.tsv` and review the diff.
//! `FEMTOCHESS_SET=stratos,conic` selects individual profiles for recording or replay.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::PathBuf;

use femtochess_core::preferences::vintage_levels;
use femtochess_engines::{Engine, Limits};
use femtochess_retro::{machines, rom};
use shakmaty::fen::Fen;
use shakmaty::{Chess, EnPassantMode, Move, Position, Role};

use crate::support::keyed::{game, player_move, uci};
use crate::support::roms;

/// The machine's moves in a game: enough to leave the opening's book of most.
const AS_BLACK: usize = 12;
const AS_WHITE: usize = 9;

/// The sets are shared among this many tests, which run side by side.
const SHARES: usize = 12;

fn path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/it/golden.tsv")
}

/// Two profiles can use identical ROMs and play different moves at different clock rates.
fn sets() -> Vec<&'static str> {
    rom::MACHINES.iter().map(|machine| machine.set).collect()
}

/// The sets to play again: those that `FEMTOCHESS_SET` names, or all of them.
fn chosen() -> Vec<&'static str> {
    let Ok(names) = std::env::var("FEMTOCHESS_SET") else {
        return sets();
    };
    let all = sets();
    names
        .split(',')
        .map(|name| {
            let known = all.iter().find(|&&set| set == name);
            *known.unwrap_or_else(|| panic!("{name}: no such machine"))
        })
        .collect()
}

fn recorded() -> BTreeMap<String, [String; 2]> {
    let text = std::fs::read_to_string(path()).expect("golden.tsv");
    let mut games = BTreeMap::new();
    for line in text.lines().filter(|line| !line.starts_with('#')) {
        let mut cells = line.split('\t');
        let (Some(set), Some(black), Some(white), None) =
            (cells.next(), cells.next(), cells.next(), cells.next())
        else {
            panic!("expected three columns: {line}");
        };
        let old = games.insert(set.to_owned(), [black.to_owned(), white.to_owned()]);
        assert!(old.is_none(), "duplicate profile: {set}");
    }
    games
}

/// The two games of the machine `set`.
fn play(set: &str) -> [String; 2] {
    let roms = roms::load(set);
    [(false, AS_BLACK), (true, AS_WHITE)].map(|(white, plies)| {
        let mut engine: Box<dyn Engine> =
            machines::engine(&roms).unwrap_or_else(|| panic!("{set}: no machine"));
        // A set the player cannot choose stays at the engine's own first level.
        if let Some(level) = vintage_levels(set).first() {
            engine.set_option("Level", level.option);
        }
        let mut find = |position: &_, history: &[_]| {
            let found = engine.go(position, history, &Limits::default());
            let ply = history.len() - 1;
            let found =
                found.unwrap_or_else(|| panic!("{set}: no move at ply {ply}: {position:?}"));
            Some(found.best)
        };
        game(&mut find, white, plies, player_move).1.join(" ")
    })
}

/// Plays the sets of `share` again.
fn replay(share: usize) {
    let mine = chosen().into_iter().skip(share).step_by(SHARES);
    if std::env::var_os("FEMTOCHESS_BLESS").is_some() {
        let mut text = String::new();
        for set in mine {
            let [black, white] = play(set);
            writeln!(text, "{set}\t{black}\t{white}").expect("written");
        }
        std::fs::write(path().with_extension(format!("{share}.part")), text).expect("written");
        return;
    }
    let recorded = recorded();
    let changed: Vec<String> = mine
        .filter_map(|set| {
            let (then, now) = (&recorded[set], play(set));
            (*then != now).then(|| format!("{set}\n  recorded {then:?}\n  played   {now:?}"))
        })
        .collect();
    assert!(changed.is_empty(), "other games:\n{}", changed.join("\n"));
}

#[test]
#[ignore = "a machine to choose: needs FEMTOCHESS_SET"]
fn measure_one_machine() {
    let set = std::env::var("FEMTOCHESS_SET").expect("FEMTOCHESS_SET, a set's name");
    for moves in play(&set) {
        println!("{set}: {moves}");
    }
}

#[test]
#[ignore = "needs the ROMs"]
fn snapshots_survive_a_takeback_and_a_new_game() {
    for set in [
        "mm2", "mm4", "mondial", "smondial", "fexcel12", "fexcelp", "strong", "prschess",
    ] {
        let roms = roms::load(set);
        let mut engine = machines::engine(&roms).expect("a registered machine");
        if let Some(level) = vintage_levels(set).first() {
            engine.set_option("Level", level.option);
        }
        let mut first = None;
        crate::support::keyed::takeback(&mut |position, history| {
            let reply = engine.go(position, history, &Limits::default())?;
            first.get_or_insert(reply.best);
            Some(reply.best)
        });
        engine.new_game();
        let position = Chess::default();
        let mut after = position.clone();
        after.play_unchecked(player_move(&position, 0));
        let reply = engine.go(&after, &[position, after.clone()], &Limits::default());
        assert_eq!(reply.map(|r| r.best), first, "{set}");
    }
}

/// A restored position must resume at the appropriate input loop even
/// on cartridges that alternate between display and search.
#[test]
#[ignore = "needs the ROMs"]
fn cartridges_resume_after_takeback() {
    for set in [
        "comchess", "videochs", "segachss", "msxchess", "spechess", "m5chess",
    ] {
        let roms = roms::load(set);
        let mut engine = machines::engine(&roms).expect("a cartridge engine");
        crate::support::keyed::takeback(&mut |position, history| {
            let reply = engine.go(position, history, &Limits::default());
            Some(
                reply
                    .unwrap_or_else(|| panic!("{set} at {position:?}"))
                    .best,
            )
        });
    }
}

/// The machines whose level is set by many presses of a key: every level offered to the player is
/// set, and the machine opens the game at it.
#[test]
#[ignore = "needs the ROMs"]
fn every_level_offered_is_played() {
    for set in [
        "slegend", "kchal", "kchala", "regency", "prisma", "chessac", "spechess", "m5chess",
        "msxchess",
    ] {
        let roms = roms::load(set);
        for level in vintage_levels(set) {
            let mut engine = machines::engine(&roms).expect("a machine");
            engine.set_option("Level", level.option);
            let start = Chess::default();
            let found = engine.go(&start, std::slice::from_ref(&start), &Limits::default());
            assert!(found.is_some(), "{set} at {}: no move", level.option);
        }
    }
}

/// Games long enough for pieces to be promoted, against a player who gives his away: these machines
/// missed the player's moves now and then, and waited for ever after a promotion of theirs.
#[test]
#[ignore = "needs the ROMs"]
fn the_legends_go_on_to_the_end() {
    for set in ["slegend", "kchal", "kchala", "regency"] {
        let roms = roms::load(set);
        for (white, shift) in [(true, 14), (true, 28), (false, 7)] {
            let mut engine = machines::engine(&roms).expect("a machine");
            let mut position = Chess::default();
            let mut history = vec![position.clone()];
            for ply in 0..60 {
                if position.is_game_over() {
                    break;
                }
                let m = if (ply % 2 == 0) == white {
                    let found = engine.go(&position, &history, &Limits::default());
                    let fen = || Fen::from_position(&position, EnPassantMode::Legal);
                    found
                        .unwrap_or_else(|| panic!("{set}: no move in {}", fen()))
                        .best
                } else {
                    let mut moves: Vec<Move> = position.legal_moves().into_iter().collect();
                    moves.sort_by_key(|m| uci(*m));
                    let gives = |m: &&Move| m.is_capture() || m.role() == Role::Pawn;
                    let giving: Vec<Move> = moves.iter().filter(gives).copied().collect();
                    let among = if giving.is_empty() { moves } else { giving };
                    among[(ply * 5 + shift) % among.len()]
                };
                position.play_unchecked(m);
                history.push(position.clone());
            }
        }
    }
}

/// No machine without its recorded game.
#[test]
fn every_set_has_a_game() {
    let recorded = recorded();
    for set in sets() {
        assert!(recorded.contains_key(set), "missing games for {set}");
    }
    assert_eq!(recorded.len(), rom::MACHINES.len());
    for (set, games) in &recorded {
        for (moves, plies) in games.iter().zip([AS_BLACK, AS_WHITE]) {
            assert_eq!(moves.split_whitespace().count(), plies, "{set}: {moves}");
        }
    }
}

macro_rules! shares {
    ($($name:ident = $share:literal),* $(,)?) => {
        $(
            #[test]
            #[ignore = "needs the ROMs"]
            fn $name() {
                replay($share);
            }
        )*

        /// Every share has its test.
        #[test]
        fn the_shares_are_all_played() {
            assert_eq!([$($share),*], std::array::from_fn::<usize, SHARES, _>(|n| n));
        }
    };
}

shares! {
    games_0 = 0,
    games_1 = 1,
    games_2 = 2,
    games_3 = 3,
    games_4 = 4,
    games_5 = 5,
    games_6 = 6,
    games_7 = 7,
    games_8 = 8,
    games_9 = 9,
    games_10 = 10,
    games_11 = 11,
}
