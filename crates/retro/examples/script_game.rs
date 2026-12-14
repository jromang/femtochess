//! Plays a machine as Black against the player's moves given (UCI), printing its replies.
//!
//!     cargo run --release -p femtochess-retro --example script_game -- chesster "h2h4 h1h3"

use femtochess_retro::rom;
use shakmaty::uci::UciMove;
use shakmaty::{Chess, Position};

const NEVER: fn() -> bool = || false;

macro_rules! play {
    ($module:ident, $engine:ident, $set:expr, $level:expr, $moves:expr) => {{
        use femtochess_retro::$module::{Model, $engine};
        if let Some(model) = Model::of_set($set) {
            let dir = std::path::PathBuf::from(std::env::var("HOME").expect("HOME"))
                .join(".local/share/femtochess/sd/engines/retro");
            let zip = std::fs::read(dir.join(format!("{}.zip", $set))).expect("the set");
            let bytes = rom::load_set(&zip, $set).expect("the ROMs");
            let mut machine = $engine::new(model, &bytes, $level);
            let mut position = Chess::default();
            let mut history = vec![position.clone()];
            for text in $moves.split_whitespace() {
                let m = UciMove::from_ascii(text.as_bytes())
                    .expect("UCI")
                    .to_move(&position)
                    .expect("legal");
                position.play_unchecked(m);
                history.push(position.clone());
                let reply = machine.find(&position, &history, &NEVER);
                let reply = reply.map(|r| UciMove::from_standard(r).to_string());
                println!("{text} → {reply:?}");
                let Some(reply) = reply else { return };
                let r = UciMove::from_ascii(reply.as_bytes())
                    .expect("UCI")
                    .to_move(&position)
                    .expect("legal");
                position.play_unchecked(r);
                history.push(position.clone());
            }
            return;
        }
    }};
}

fn main() {
    let set = std::env::args().nth(1).unwrap_or_else(|| "chesster".into());
    let moves = std::env::args().nth(2).unwrap_or_default();
    let set = set.as_str();
    play!(chesster, Chesster, set, "a1", moves);
    play!(sc9, Sensory9, set, "1", moves);
    play!(sc12, Sensory12, set, "1", moves);
    play!(csc, Csc, set, "1", moves);
    play!(elegance, Elegance, set, "1", moves);
    play!(elite, Elite, set, "a1", moves);
    println!("{set}: not a set of these families");
}
