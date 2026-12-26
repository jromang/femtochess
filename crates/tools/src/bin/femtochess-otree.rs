//! Builds the card's opening tree (`books/tree/lichess.otree`) from PGN games: what players of
//! each rating band played in the first moves, and how it went for them. The Lichess database
//! (database.lichess.org, CC0) is made for it; its monthly files are Zstandard archives:
//!
//!     zstdcat lichess_db_standard_rated_2026-11.pgn.zst |
//!         cargo run --release -p femtochess-tools --bin femtochess-otree -- -
//!
//!     femtochess-otree PGN... ("-": standard input) [--plies 24] [--min-games 10]
//!         [--speeds rapid,classical] [--sketch-mb 2048] [--max-entries 20000000]
//!         [--source TEXT] [--out FILE | --sd DIR]
//!
//! Files (`.pgn`, or `.zst` through `zstd`) are read twice, and the counts are exact: the first
//! pass sketches how often each move was played in fixed room (`--sketch-mb`), the second counts
//! in full the moves that may reach `--min-games`. The standard input is read once, in bounded
//! room (`--max-entries`): past it, the rarest moves are dropped and may be counted short.
//! `tools/otree/parquet_to_pgn.py` turns Lichess's parquet files on Hugging Face into such PGN.
//!
//! The games kept: standard chess from the start, both ratings known, a result, neither
//! abandoned nor ended by a rules infraction, at one of the speeds (by base + 40 × increment,
//! as Lichess sorts its games: bullet under 3 minutes, blitz under 8, rapid under 25,
//! classical; correspondence without a clock).

use std::io::{BufWriter, Read};
use std::ops::ControlFlow;
use std::path::PathBuf;
use std::time::Instant;

use femtochess_otree::{Builder, PATH, Sketch};
use femtochess_tools::default_card;
use pgn_reader::shakmaty::{Chess, Color, Move, Position};
use pgn_reader::{RawTag, Reader, SanPlus, Visitor};

type Error = Box<dyn std::error::Error>;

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
    #[expect(
        clippy::option_option,
        reason = "asked or not, and what for: a type of its own comes with #285"
    )]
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

/// The first pass of two, or the count.
enum Pass {
    Sketch(Sketch),
    Count(Builder),
}

struct Counter {
    pass: Pass,
    plies: usize,
    speeds: Vec<String>,
    read: u64,
    kept: u64,
    unreadable: u64,
}

impl Counter {
    fn add(&mut self, game: &Game) {
        if game.moves.is_empty() {
            return;
        }
        self.kept += 1;
        match &mut self.pass {
            Pass::Sketch(sketch) => sketch.add_game(&game.moves),
            Pass::Count(builder) => {
                builder.add_game(&game.moves, game.white, game.black, game.winner);
            }
        }
    }

    /// Reads every game of `inputs`, saying how it goes.
    fn read_all(&mut self, inputs: &[String], what: &str) -> Result<(), Error> {
        let started = Instant::now();
        (self.read, self.kept, self.unreadable) = (0, 0, 0);
        for input in inputs {
            let (source, mut child): (Box<dyn Read>, _) = if input == "-" {
                (Box::new(std::io::stdin().lock()), None)
            } else if std::path::Path::new(input)
                .extension()
                .is_some_and(|e| e == "zst")
            {
                let mut child = std::process::Command::new("zstd")
                    .args(["-dcq", input])
                    .stdout(std::process::Stdio::piped())
                    .spawn()
                    .map_err(|e| format!("zstd for {input}: {e}"))?;
                let out = child.stdout.take().ok_or("zstd's output")?;
                (Box::new(out), Some(child))
            } else {
                let file = std::fs::File::open(input).map_err(|e| format!("{input}: {e}"))?;
                (Box::new(file), None)
            };
            let mut reader = Reader::new(source);
            while reader.read_game(self)?.is_some() {
                if self.read.is_multiple_of(1_000_000) {
                    eprintln!(
                        "{what}: {} M games read, {} kept ({:.0} s)",
                        self.read / 1_000_000,
                        self.kept,
                        started.elapsed().as_secs_f32()
                    );
                }
            }
            if let Some(child) = child.as_mut() {
                child.wait()?;
            }
        }
        Ok(())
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

const USAGE: &str = "usage: femtochess-otree PGN... (\"-\": standard input) [--plies 24] \
                     [--min-games 10] [--speeds rapid,classical] [--sketch-mb 2048] \
                     [--max-entries 20000000] [--source TEXT] [--out FILE | --sd DIR]";

/// The command line.
struct Options {
    plies: u16,
    min_games: u32,
    max_entries: usize,
    sketch_mb: usize,
    speeds: String,
    source: Option<String>,
    out: Option<PathBuf>,
    card: PathBuf,
    inputs: Vec<String>,
}

impl Options {
    /// None when the help is asked for.
    fn read(mut args: impl Iterator<Item = String>) -> Result<Option<Options>, Error> {
        let mut options = Options {
            plies: 24,
            min_games: 10,
            max_entries: 20_000_000,
            sketch_mb: 2048,
            speeds: "rapid,classical".into(),
            source: None,
            out: None,
            card: default_card(),
            inputs: Vec::new(),
        };
        while let Some(arg) = args.next() {
            let mut value = || args.next().ok_or(USAGE);
            match arg.as_str() {
                "--plies" => options.plies = value()?.parse()?,
                "--min-games" => options.min_games = value()?.parse()?,
                "--max-entries" => options.max_entries = value()?.parse()?,
                "--sketch-mb" => options.sketch_mb = value()?.parse()?,
                "--source" => options.source = Some(value()?),
                "--speeds" => options.speeds = value()?,
                "--out" => options.out = Some(value()?.into()),
                "--sd" => options.card = value()?.into(),
                "-h" | "--help" => return Ok(None),
                _ => options.inputs.push(arg),
            }
        }
        if options.inputs.is_empty() {
            return Err(USAGE.into());
        }
        Ok(Some(options))
    }

    /// What the tree says it was made from.
    fn source(&self) -> String {
        let name = |input: &String| match input.as_str() {
            "-" => "standard input".to_string(),
            path => std::path::Path::new(path)
                .file_name()
                .map_or(path.to_string(), |n| n.to_string_lossy().into_owned()),
        };
        let names: Vec<String> = self.inputs.iter().map(name).collect();
        let games = self.source.clone().unwrap_or_else(|| match &names[..] {
            [first, .., last] if names.len() > 3 => {
                format!("{first} … {last} ({} files)", names.len())
            }
            _ => names.join(", "),
        });
        format!(
            "{games}; {}; {} plies; {} games or more",
            self.speeds, self.plies, self.min_games
        )
    }
}

/// Counts the games of the inputs: in two passes, but for the standard input, read once.
fn count(options: &Options) -> Result<(Counter, Builder), Error> {
    let speeds = options.speeds.split(',').map(|s| s.trim().to_string());
    let counter = |pass| Counter {
        pass,
        plies: usize::from(options.plies),
        speeds: speeds.clone().collect(),
        read: 0,
        kept: 0,
        unreadable: 0,
    };
    let (builder, what) = if options.inputs.iter().any(|i| i == "-") {
        (Builder::new(options.plies, options.max_entries), "one pass")
    } else {
        let sketch = Sketch::new(options.plies, options.sketch_mb << 20);
        let mut first = counter(Pass::Sketch(sketch));
        first.read_all(&options.inputs, "first pass")?;
        let Pass::Sketch(sketch) = first.pass else {
            unreachable!("the first pass sketches")
        };
        (Builder::exact(sketch, options.min_games), "second pass")
    };
    let mut last = counter(Pass::Count(builder));
    last.read_all(&options.inputs, what)?;
    let unread = Pass::Count(Builder::new(options.plies, 0));
    let Pass::Count(builder) = std::mem::replace(&mut last.pass, unread) else {
        unreachable!("the last pass counts")
    };
    Ok((last, builder))
}

fn main() -> Result<(), Error> {
    let Some(options) = Options::read(std::env::args().skip(1))? else {
        println!("{USAGE}");
        return Ok(());
    };
    let started = Instant::now();
    let (counter, builder) = count(&options)?;
    let (games, dropped) = (builder.games(), builder.dropped());
    let out = match &options.out {
        Some(out) => out.clone(),
        None => options.card.join(PATH),
    };
    if let Some(dir) = out.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut file = BufWriter::new(std::fs::File::create(&out)?);
    let written = builder.write(&mut file, options.min_games, &options.source())?;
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
