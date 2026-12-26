//! How fast the emulated KIM-1 runs MicroChess: 6502 cycles a move at each level, and the
//! emulation's speed on this machine (a 1 MHz KIM-1 takes cycles / 1e6 seconds).
//!
//!     cargo run --release -p femtochess-retro --example microchess_speed

use std::time::Instant;

use femtochess_engines::StopFlag;
use femtochess_retro::microchess::{KEY_C, KEY_PC, Kim1, Level, MicroChess};
use shakmaty::{Chess, Position};

fn main() {
    // The program alone: cycles of its first move at the Normal level, as loaded.
    let mut kim = Kim1::new();
    kim.press(&[KEY_C]);
    kim.run(&StopFlag::new()).expect("waits");
    let (before, start) = (kim.cycles(), Instant::now());
    kim.press(&[KEY_PC]);
    kim.run(&StopFlag::new()).expect("a move");
    let (cycles, took) = (kim.cycles() - before, start.elapsed());
    println!("display {:02X?}, {cycles} cycles", kim.display());
    println!(
        "first move, Normal: {:.1} M cycles ({:.0} s on a 1 MHz KIM-1), {:.2} s here: {:.0} times real time",
        cycles as f64 / 1e6,
        cycles as f64 / 1e6,
        took.as_secs_f64(),
        cycles as f64 / 1e6 / took.as_secs_f64()
    );
    // A game against itself at each level: the moves' average and longest time here.
    for level in [Level::SuperBlitz, Level::Blitz, Level::Normal] {
        let mut micro = MicroChess::new(level);
        let mut position = Chess::default();
        let mut history = vec![position.clone()];
        let (mut total, mut longest, mut moves) = (0.0f64, 0.0f64, 0);
        while moves < 40 && !position.is_game_over() {
            let start = Instant::now();
            let Ok(Some(m)) = micro.find(&position, &history, &StopFlag::new()) else {
                break;
            };
            let took = start.elapsed().as_secs_f64();
            total += took;
            longest = longest.max(took);
            moves += 1;
            position.play_unchecked(m);
            history.push(position.clone());
        }
        println!(
            "{level:?}: {moves} moves, {:.3} s a move on average, {:.3} s at most",
            total / f64::from(moves.max(1)),
            longest
        );
    }
}
