//! Plays a machine as Black against the player's moves given (UCI), printing its replies.
//!
//!     cargo run --release -p femtochess-retro --example script_game -- chesster "h2h4 h1h3" [LEVEL]

use femtochess_engines::{Engine, Limits};
use femtochess_retro::{machines, rom};
use shakmaty::uci::UciMove;
use shakmaty::{Chess, Position};

fn main() {
    #[cfg(all(feature = "jit-check", feature = "board-bench"))]
    if femtochess_retro_cpu::i86::pc::wide::recording_profile() {
        femtochess_retro_cpu::rv32::host::install();
    }
    let mut args = std::env::args().skip(1);
    let set = args.next().unwrap_or_else(|| "chesster".into());
    let moves = args.next().unwrap_or_default();
    let dir = std::path::PathBuf::from(std::env::var("HOME").expect("HOME"))
        .join(".local/share/femtochess/sd/engines/retro");
    let archive = format!("{}.zip", rom::archive_set(&set));
    let zip = std::fs::read(dir.join(archive)).expect("the set");
    let files = rom::load_set(&zip, &set).expect("the ROMs");
    let mut machine = machines::engine(&files).expect("a machine's set");
    if let Some(level) = args.next() {
        machine.set_option("Level", &level);
    }
    let mut position = Chess::default();
    let mut history = vec![position.clone()];
    for text in moves.split_whitespace() {
        let m = UciMove::from_ascii(text.as_bytes())
            .expect("UCI")
            .to_move(&position)
            .expect("legal");
        position.play_unchecked(m);
        history.push(position.clone());
        let Some(reply) = machine.go(&position, &history, &Limits::default()) else {
            println!("{text} → no move");
            return;
        };
        println!("{text} → {}", UciMove::from_standard(reply.best));
        position.play_unchecked(reply.best);
        history.push(position.clone());
    }
}
