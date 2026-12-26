//! Lists a Polyglot book's moves for a position:
//! `cargo run -p femtochess-engines --example book -- FILE.bin [UCI moves from the start…]`.

use std::fs::File;
use std::io::BufReader;

use femtochess_engines::polyglot::Book;
use femtochess_polyglot::key;
use shakmaty::san::San;
use shakmaty::uci::UciMove;
use shakmaty::{Chess, Position};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let path = args.next().ok_or("usage: book FILE.bin [moves]")?;
    let mut book = Book::new(BufReader::new(File::open(&path)?))?;
    let mut position = Chess::default();
    for uci in args {
        let m = uci.parse::<UciMove>()?.to_move(&position)?;
        position.play_unchecked(m);
    }
    println!(
        "{path}: {} entries; key {:016x}",
        book.len(),
        key(&position)
    );
    let mut moves = book.moves(&position)?;
    moves.sort_by_key(|&(_, w)| std::cmp::Reverse(w));
    let total: u32 = moves.iter().map(|&(_, w)| u32::from(w)).sum();
    for (m, w) in moves {
        let share = f64::from(w) * 100.0 / f64::from(total.max(1));
        println!(
            "  {:<6} weight {w:5}  {share:5.1} %",
            San::from_move(&position, m).to_string()
        );
    }
    Ok(())
}
