//! Plays a machine of the Elite family against a simple player and prints how long each of its
//! moves took, in its time and on this computer.
//!
//!     cargo run --release -p femtochess-retro --example elite_game -- feag [level]

use femtochess_retro::follow::{Clocked, Hands};
use femtochess_retro::machines::fidelity::elite::{Machine, Model};
use femtochess_retro::rom;
use shakmaty::uci::UciMove;
use shakmaty::{Chess, Color, Move, Position};

fn main() {
    let set = std::env::args().nth(1).unwrap_or_else(|| "feag".into());
    let level = std::env::args().nth(2);
    let model = Model::of_set(&set).expect("a set of the family");
    let dir = std::path::PathBuf::from(std::env::var("HOME").expect("HOME"))
        .join(".local/share/femtochess/sd/engines/retro");
    let zip = std::fs::read(dir.join(format!("{set}.zip"))).expect("the set");
    let bytes = rom::load_set(&zip, &set).expect("the ROMs");
    let never = || false;
    let mut m = Machine::new(model, &bytes);
    m.new_game(&never).expect("runs");
    if let Some(level) = level {
        m.set_level(&level, &never).expect("runs");
    }
    let mut position = Chess::default();
    for ply in 0..24 {
        let m_move: Move = if position.turn() == Color::Black {
            if std::env::var_os("TRACE").is_some_and(|t| t.to_string_lossy() == ply.to_string()) {
                let mut t = m.clone();
                for _ in 0..240 {
                    t.leds();
                    t.run(0.25, &never).expect("runs");
                    let glow = t.leds();
                    let rows: Vec<String> = (0..9)
                        .map(|r| {
                            format!(
                                "{:02x}/{:02x}",
                                glow.row(r, 0.02) & 0x7f,
                                glow.wide_row(r, 0.02) >> 8
                            )
                        })
                        .collect();
                    println!(
                        "{:7.2} {} {:016x}",
                        t.seconds(),
                        rows.join(" "),
                        t.squares(&glow).0
                    );
                }
            }
            let start = (m.seconds(), std::time::Instant::now());
            let mv = m.answer(&position, &never).expect("a move");
            println!(
                "{:3} {:6}  {:6.1} s  {:.2?}",
                ply,
                UciMove::from_standard(mv).to_string(),
                m.seconds() - start.0,
                start.1.elapsed()
            );
            mv
        } else {
            let mut moves: Vec<Move> = position.legal_moves().into_iter().collect();
            moves.sort_by_key(|mv| UciMove::from_standard(*mv).to_string());
            let mv = moves[(ply * 5) % moves.len()];
            m.play(&position, mv, &never).expect("runs");
            mv
        };
        position.play_unchecked(m_move);
        if position.is_game_over() {
            break;
        }
    }
}
