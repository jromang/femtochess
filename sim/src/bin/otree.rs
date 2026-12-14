//! Builds the card's opening tree (`books/tree/lichess.otree`) from PGN games: what players of
//! each rating band played in the first moves, and how it went for them. The Lichess database
//! (database.lichess.org, CC0) is made for it; its monthly files are Zstandard archives:
//!
//!     zstdcat lichess_db_standard_rated_2026-11.pgn.zst |
//!         cargo run --release -p femtochess-sim --bin femtochess-otree -- -
//!
//!     femtochess-otree PGN... ("-": standard input) [--plies 24] [--min-games 10]
//!         [--speeds rapid,classical] [--max-entries 20000000] [--out FILE | --sd DIR]
//!
//! The games kept: standard chess from the start, both ratings known, a result, neither
//! abandoned nor ended by a rules infraction, at one of the speeds (by base + 40 × increment,
//! as Lichess sorts its games: bullet under 3 minutes, blitz under 8, rapid under 25,
//! classical; correspondence without a clock).

use std::io::{BufWriter, Read};
use std::ops::ControlFlow;
use std::path::PathBuf;
use std::time::Instant;

use femtochess_otree::{Builder, PATH};
use pgn_reader::shakmaty::{Chess, Color, Move, Position};
use pgn_reader::{RawTag, Reader, SanPlus, Visitor};

fn default_card() -> PathBuf {
    std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
        .unwrap_or_default()
        .join("femtochess/sd")
}

/// Lichess's speed of a time control ("600+8", "-").
fn speed(time_control: &str) -> Option<&'static str> {
    if time_control == "-" {
        return Some("correspondence");
    }
    let (base, increment) = time_control.split_once('+')?;
    let estimate = base.parse::<u32>().ok()? + 40 * increment.parse::<u32>().ok()?;
    Some(match estimate {
        0..180 => "bullet",
        180..480 => "blitz",
        480..1500 => "rapid",
        _ => "classical",
    })
}

/// What the tags say of a game.
#[derive(Default)]
struct Tags {
    white: Option<u32>,
    black: Option<u32>,
    /// The result: the winner, none for a draw.
    result: Option<Option<Color>>,
    speed: Option<&'static str>,
    /// Another variant, a set-up position, an abandoned game…
    unwanted: bool,
}

struct Game {
    position: Chess,
    moves: Vec<Move>,
    white: u32,
    black: u32,
    winner: Option<Color>,
}

struct Counter {
    builder: Builder,
    plies: usize,
    speeds: Vec<String>,
    read: u64,
    unreadable: u64,
}

impl Counter {
    fn add(&mut self, game: &Game) {
        if !game.moves.is_empty() {
            self.builder
                .add_game(&game.moves, game.white, game.black, game.winner);
        }
    }
}

impl Visitor for Counter {
    type Tags = Tags;
    type Movetext = Game;
    type Output = ();

    fn begin_tags(&mut self) -> ControlFlow<(), Tags> {
        self.read += 1;
        ControlFlow::Continue(Tags::default())
    }

    fn tag(&mut self, tags: &mut Tags, name: &[u8], value: RawTag<'_>) -> ControlFlow<()> {
        let value = value.decode_utf8_lossy();
        let value = value.trim();
        match name {
            b"WhiteElo" => tags.white = value.parse().ok(),
            b"BlackElo" => tags.black = value.parse().ok(),
            b"Result" => {
                tags.result = match value {
                    "1-0" => Some(Some(Color::White)),
                    "0-1" => Some(Some(Color::Black)),
                    "1/2-1/2" => Some(None),
                    _ => None,
                }
            }
            b"TimeControl" => tags.speed = speed(value),
            b"Variant" => tags.unwanted |= !value.eq_ignore_ascii_case("standard"),
            b"FEN" => tags.unwanted = true,
            b"SetUp" => tags.unwanted |= value == "1",
            b"Termination" => tags.unwanted |= matches!(value, "Abandoned" | "Rules infraction"),
            _ => {}
        }
        ControlFlow::Continue(())
    }

    fn begin_movetext(&mut self, tags: Tags) -> ControlFlow<(), Game> {
        let wanted_speed = tags
            .speed
            .is_some_and(|s| self.speeds.iter().any(|w| w == s));
        match (tags.white, tags.black, tags.result) {
            (Some(white), Some(black), Some(winner)) if wanted_speed && !tags.unwanted => {
                ControlFlow::Continue(Game {
                    position: Chess::default(),
                    moves: Vec::with_capacity(self.plies),
                    white,
                    black,
                    winner,
                })
            }
            _ => ControlFlow::Break(()),
        }
    }

    fn san(&mut self, game: &mut Game, san_plus: SanPlus) -> ControlFlow<()> {
        let Ok(m) = san_plus.san.to_move(&game.position) else {
            self.unreadable += 1;
            return ControlFlow::Break(());
        };
        game.position.play_unchecked(m);
        game.moves.push(m);
        // Deep enough: the rest of the game is skipped.
        if game.moves.len() >= self.plies {
            self.add(game);
            return ControlFlow::Break(());
        }
        ControlFlow::Continue(())
    }

    fn end_game(&mut self, game: Game) {
        self.add(&game);
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let usage = "usage: femtochess-otree PGN... (\"-\": standard input) [--plies 24] \
                 [--min-games 10] [--speeds rapid,classical] [--max-entries 20000000] \
                 [--out FILE | --sd DIR]";
    let (mut plies, mut min_games, mut max_entries) = (24u16, 10u32, 20_000_000usize);
    let mut speeds = "rapid,classical".to_string();
    let mut card = default_card();
    let mut out = None;
    let mut inputs = Vec::new();
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        let mut value = || args.next().ok_or(usage);
        match arg.as_str() {
            "--plies" => plies = value()?.parse()?,
            "--min-games" => min_games = value()?.parse()?,
            "--max-entries" => max_entries = value()?.parse()?,
            "--speeds" => speeds = value()?,
            "--out" => out = Some(PathBuf::from(value()?)),
            "--sd" => card = PathBuf::from(value()?),
            "-h" | "--help" => {
                println!("{usage}");
                return Ok(());
            }
            _ => inputs.push(arg),
        }
    }
    if inputs.is_empty() {
        return Err(usage.into());
    }
    let out = out.unwrap_or_else(|| card.join(PATH));
    let mut counter = Counter {
        builder: Builder::new(plies, max_entries),
        plies: usize::from(plies),
        speeds: speeds.split(',').map(|s| s.trim().to_string()).collect(),
        read: 0,
        unreadable: 0,
    };
    let started = Instant::now();
    for input in &inputs {
        let source: Box<dyn Read> = if input == "-" {
            Box::new(std::io::stdin().lock())
        } else {
            Box::new(std::fs::File::open(input).map_err(|e| format!("{input}: {e}"))?)
        };
        let mut reader = Reader::new(source);
        while reader.read_game(&mut counter)?.is_some() {
            if counter.read.is_multiple_of(1_000_000) {
                eprintln!(
                    "{} M games read, {} counted ({:.0} s)",
                    counter.read / 1_000_000,
                    counter.builder.games(),
                    started.elapsed().as_secs_f32()
                );
            }
        }
    }
    let names: Vec<String> = inputs
        .iter()
        .map(|i| match i.as_str() {
            "-" => "standard input".to_string(),
            path => std::path::Path::new(path)
                .file_name()
                .map_or(path.to_string(), |n| n.to_string_lossy().into_owned()),
        })
        .collect();
    let source = format!(
        "{}; {speeds}; {plies} plies; {min_games} games or more",
        names.join(", ")
    );
    let (games, dropped) = (counter.builder.games(), counter.builder.dropped());
    if let Some(dir) = out.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut file = BufWriter::new(std::fs::File::create(&out)?);
    let written = counter.builder.write(&mut file, min_games, &source)?;
    std::io::Write::flush(&mut file)?;
    println!(
        "{}: {} games read, {games} counted ({} with an unreadable move), {} positions, \
         {} moves, {:.1} MB in {:.0} s",
        out.display(),
        counter.read,
        counter.unreadable,
        written.positions,
        written.moves,
        written.bytes as f64 / 1e6,
        started.elapsed().as_secs_f32()
    );
    if dropped > 0 {
        println!(
            "room was short: moves played {dropped} times or fewer may be counted short \
             (--max-entries)"
        );
    }
    Ok(())
}
