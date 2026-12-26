//! Builds the card's puzzles (`puzzles/lichess.puzzles`) from Lichess's puzzle database
//! (database.lichess.org, CC0):
//!
//!     zstdcat lichess_db_puzzle.csv.zst |
//!         cargo run --release -p femtochess-tools --bin femtochess-puzzles -- [OUT.puzzles]
//!             [--each 1000] [--source TEXT]
//!
//! Of the puzzles well liked (popularity of 85 or more), played (500 times or more) and whose
//! rating is sure (deviation of 90 or less), the `--each` best of every theme in every 100
//! points of rating are kept: the most liked first, then the most played. A puzzle counts in
//! each of its themes.

use std::collections::HashMap;
use std::io::{BufRead, BufWriter};
use std::path::PathBuf;

use femtochess_puzzles::{Builder, PATH, THEMES, themes};

const POPULARITY: i32 = 85;
const PLAYS: u32 = 500;
const DEVIATION: u32 = 90;

/// How good a puzzle is: popularity, plays; and its place among the rows.
type Place = (i32, u32, usize);

struct Row {
    id: String,
    fen: String,
    moves: String,
    rating: u16,
    themes: u64,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut out = PathBuf::from(PATH);
    let mut each = 1000;
    let mut source = "Lichess puzzle database (CC0)".to_string();
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--each" => each = args.next().ok_or("--each N")?.parse()?,
            "--source" => source = args.next().ok_or("--source TEXT")?,
            _ => out = arg.into(),
        }
    }
    let mut lines = std::io::stdin().lock().lines();
    let header = lines.next().ok_or("no input")??;
    let columns: Vec<&str> = header.split(',').collect();
    let column = |name: &str| {
        let place = columns.iter().position(|c| *c == name);
        place.ok_or_else(|| format!("no column {name}"))
    };
    let (id, fen, moves) = (column("PuzzleId")?, column("FEN")?, column("Moves")?);
    let (rating, deviation) = (column("Rating")?, column("RatingDeviation")?);
    let (popularity, plays) = (column("Popularity")?, column("NbPlays")?);
    let names = column("Themes")?;

    let mut rows: Vec<Row> = Vec::new();
    // Each theme's puzzles by 100 points of rating.
    let mut cells: HashMap<(usize, u16), Vec<Place>> = HashMap::new();
    let mut read = 0u64;
    for line in lines {
        let line = line?;
        read += 1;
        let fields: Vec<&str> = line.split(',').collect();
        let field = |i: usize| fields.get(i).copied().unwrap_or_default();
        let (liked, played) = (field(popularity).parse()?, field(plays).parse()?);
        let points: u16 = field(rating).parse()?;
        if liked < POPULARITY || played < PLAYS || field(deviation).parse::<u32>()? > DEVIATION {
            continue;
        }
        let bits = themes(field(names).split(' '));
        for theme in (0..THEMES.len()).filter(|i| bits >> i & 1 == 1) {
            let cell = cells.entry((theme, points / 100)).or_default();
            cell.push((liked, played, rows.len()));
        }
        rows.push(Row {
            id: field(id).into(),
            fen: field(fen).into(),
            moves: field(moves).into(),
            rating: points,
            themes: bits,
        });
    }
    eprintln!("{read} puzzles read, {} good ones", rows.len());
    let mut kept = vec![false; rows.len()];
    for cell in cells.values_mut() {
        cell.sort_unstable_by(|a, b| b.cmp(a));
        for &(_, _, row) in cell.iter().take(each) {
            kept[row] = true;
        }
    }
    let mut builder = Builder::new();
    let mut refused = 0;
    for (row, _) in rows.iter().zip(&kept).filter(|(_, kept)| **kept) {
        let added = builder.add(&row.id, &row.fen, &row.moves, row.rating, row.themes);
        refused += u32::from(added.is_none());
    }
    eprintln!("{} kept, {refused} that do not read back", builder.len());
    if let Some(folder) = out.parent() {
        std::fs::create_dir_all(folder)?;
    }
    builder.write(&source, &mut BufWriter::new(std::fs::File::create(&out)?))?;
    eprintln!(
        "{}: {:.1} MB",
        out.display(),
        std::fs::metadata(&out)?.len() as f64 / 1e6
    );
    Ok(())
}
