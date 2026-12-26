//! What each vintage program makes of its "play the side to move" key while it thinks ("move
//! now") and on the player's turn (a change of sides), found by playing: one program of each
//! family, on its own ROM.
//!
//!     cargo run --release -p femtochess-retro --features key-survey --example keys -- ROMS [SET…]
//!
//! A line a program, tab-separated: the set, its family, "move now", the change of sides, and
//! what was seen. A game starts with the machine playing Black, a level of about 30 seconds a
//! move. Once it has thought long enough on a move, it is asked for that move again, hurried:
//! `yes` when it then shows one, sooner, and the game goes on. Then it is asked to play White's
//! moves: `yes` when it does, three moves long, and takes Black back.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use std::time::Duration;

use femtochess_core::preferences::{Pace, VINTAGE, vintage_levels};
use femtochess_core::vintage;
use femtochess_engines::provisional::Provisional;
use femtochess_engines::{Engine, Limits, SearchResult, StopFlag};
use femtochess_retro::follow::survey::{self, Press};
use femtochess_retro::machines;
use femtochess_retro::rom::{self, VerifiedSet};
use shakmaty::{Chess, Position};

/// The longest a call may take, on the host's clock.
const PATIENCE: Duration = Duration::from_secs(150);
/// The shortest thought that "move now" can be seen to cut (seconds of the machine's time).
const WORTH: f64 = 4.0;

struct Table {
    machine: Box<dyn Engine>,
    player: Provisional,
    game: Vec<Chess>,
}

impl Table {
    fn now(&self) -> Chess {
        self.game.last().cloned().unwrap_or_default()
    }

    /// The machine's move in the game's position, stopped when it takes too long; `hurried`
    /// from the start.
    fn ask(&mut self, hurried: bool) -> Result<SearchResult, String> {
        let position = self.now();
        let limits = Limits::default();
        let hurry = StopFlag::default();
        if hurried {
            hurry.stop();
        }
        self.machine.hurried_by(&hurry);
        let stop = limits.stop.clone();
        let late = Arc::new(AtomicBool::new(false));
        let (done, waits) = mpsc::channel::<()>();
        let watch = {
            let late = late.clone();
            std::thread::spawn(move || {
                if waits.recv_timeout(PATIENCE) == Err(mpsc::RecvTimeoutError::Timeout) {
                    late.store(true, Ordering::Relaxed);
                    stop.stop();
                }
            })
        };
        let found = self.machine.go(&position, &self.game, &limits);
        drop(done);
        let _ = watch.join();
        match found {
            Some(found) if position.is_legal(found.best) => Ok(found),
            Some(_) => Err("an illegal move".into()),
            None if late.load(Ordering::Relaxed) => Err("too slow here".into()),
            None => Err("no move".into()),
        }
    }

    fn play(&mut self, m: shakmaty::Move) {
        let mut after = self.now();
        after.play_unchecked(m);
        self.game.push(after);
    }

    fn player_moves(&mut self) -> Result<(), String> {
        let position = self.now();
        let found = self
            .player
            .go(&position, &self.game, &Limits::default())
            .ok_or("the game ended")?;
        self.play(found.best);
        Ok(())
    }

    fn machine_moves(&mut self, hurried: bool) -> Result<f64, String> {
        let found = self.ask(hurried)?;
        self.play(found.best);
        Ok(survey::seconds())
    }
}

/// A program's level closest to 30 seconds a move.
fn level(set: &str) -> &'static str {
    let seconds = |pace: Pace| match pace {
        Pace::Move(seconds) => f64::from(seconds),
        Pace::Game(minutes) => f64::from(minutes) * 60.0 / 40.0,
        Pace::Moves(moves, minutes) => f64::from(minutes) * 60.0 / f64::from(moves.max(1)),
        Pace::Depth(depth) => f64::from(depth),
    };
    vintage_levels(set)
        .iter()
        .min_by(|a, b| {
            let far = |pace| (seconds(pace) - 30.0).abs();
            far(a.pace).total_cmp(&far(b.pace))
        })
        .map_or("", |l| l.option)
}

fn start(set: &str, program: &VerifiedSet, seed: u64) -> Option<Table> {
    let mut machine = machines::engine(program)?;
    machine.set_option("Level", level(set));
    Some(Table {
        machine,
        player: Provisional::new(seed),
        game: vec![Chess::default()],
    })
}

/// "Move now": `yes` and what was seen, or why not.
fn move_now(set: &str, program: &VerifiedSet) -> Result<String, String> {
    let mut thought = Vec::new();
    for seed in [3, 11] {
        let mut table = start(set, program, seed).ok_or("no engine")?;
        for _ in 0..9 {
            table.player_moves()?;
            let before = table.game.len();
            let seconds = table.machine_moves(false)?;
            thought.push(seconds);
            if seconds < WORTH {
                continue;
            }
            table.game.truncate(before);
            survey::last();
            table.machine_moves(true)?;
            let press = survey::last();
            let (Some((Press::Taken, _)), sooner) = (press, survey::seconds()) else {
                return Err(format!("the key gave nothing ({press:?})"));
            };
            if sooner > seconds * 0.8 {
                return Err(format!("no sooner: {sooner:.1} s of {seconds:.1}"));
            }
            for _ in 0..2 {
                table.player_moves()?;
                table
                    .machine_moves(false)
                    .map_err(|e| format!("then lost: {e}"))?;
            }
            return Ok(format!("{sooner:.1} s in place of {seconds:.1}"));
        }
    }
    let longest = thought.iter().copied().fold(0.0, f64::max);
    Err(format!("never thought {WORTH} s: {longest:.1} at most"))
}

/// The change of sides.
fn sides(set: &str, program: &VerifiedSet) -> Result<String, String> {
    let mut table = start(set, program, 5).ok_or("no engine")?;
    for _ in 0..3 {
        table.player_moves()?;
        table.machine_moves(false)?;
    }
    for turn in 1..=3 {
        table
            .machine_moves(false)
            .map_err(|e| format!("White's move {turn}: {e}"))?;
        table.player_moves()?;
    }
    // Black again, on the player's turn; then on as at first. And with White from the start.
    let back = |table: &mut Table, when: &str| -> Result<(), String> {
        table.machine_moves(false)?;
        for _ in 0..2 {
            table
                .machine_moves(false)
                .map_err(|e| format!("Black again {when}: {e}"))?;
            table.player_moves()?;
        }
        Ok(())
    };
    back(&mut table, "later")?;
    let mut table = start(set, program, 7).ok_or("no engine")?;
    table.machine_moves(false)?;
    table.player_moves()?;
    back(&mut table, "early")?;
    Ok("both ways".into())
}

fn main() {
    let mut args = std::env::args().skip(1);
    let Some(roms) = args.next() else {
        eprintln!("usage: keys ROMS [SET…]");
        std::process::exit(2);
    };
    let asked: Vec<String> = args.collect();
    let mut families: Vec<&str> = Vec::new();
    for set in VINTAGE.iter().skip(2) {
        let family = vintage::program(set).map_or(*set, |p| p.family);
        if asked.is_empty() {
            if families.contains(&family) {
                continue;
            }
        } else if !asked.iter().any(|a| a == set) {
            continue;
        }
        let zip = Path::new(&roms).join(format!("{}.zip", rom::archive_set(set)));
        let Some(program) = std::fs::read(zip)
            .ok()
            .and_then(|z| rom::load_set(&z, set).ok())
        else {
            continue;
        };
        families.push(family);
        let word = |r: &Result<String, String>| if r.is_ok() { "yes" } else { "no" };
        let why = |r: Result<String, String>| r.unwrap_or_else(|e| e);
        let hurry = move_now(set, &program);
        let sides = sides(set, &program);
        println!(
            "{set}\t{family}\t{}\t{}\t{}; {}",
            word(&hurry),
            word(&sides),
            why(hurry),
            why(sides)
        );
    }
}
