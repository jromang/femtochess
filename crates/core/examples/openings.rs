//! Reads an opening list and names a game:
//! `cargo run -p femtochess-core --example openings -- openings.tsv [UCI moves…]`.

use femtochess_core::game::Game;
use femtochess_core::openings::Openings;
use shakmaty::uci::UciMove;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let path = args.next().ok_or("usage: openings FILE.tsv [moves]")?;
    let (openings, problems) = Openings::from_tsv(&std::fs::read_to_string(&path)?);
    println!(
        "{path}: {} openings, {} lines not read",
        openings.len(),
        problems.len()
    );
    for p in problems.iter().take(5) {
        println!("  {p}");
    }
    let mut game = Game::new();
    for uci in args {
        let m = uci.parse::<UciMove>()?.to_move(game.current())?;
        game.play(m);
    }
    match openings.of_game(game.positions()) {
        Some(o) => println!("{} {}", o.eco, o.name),
        None => println!("no name"),
    }
    Ok(())
}
