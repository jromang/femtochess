//! Host latency and heap probe for two resident engines taking turns. Use the same binary
//! under Valgrind Massif for memory, and on its own for timings.
use std::time::Instant;

use femtochess_core::game::Game;
use femtochess_core::shakmaty::{Color, Position, uci::UciMove};
use femtochess_engines::{Engine, EngineError, Limits};
use femtochess_retro::microchess::{Level, MicroChess};
use femtochess_retro::turochamp::Turochamp;

const PLIES: usize = 24;

fn run(micro_side: Color) -> Result<(), EngineError> {
    let mut game = Game::new();
    let mut micro = MicroChess::new(Level::SuperBlitz);
    let mut turing = Turochamp::default();
    while game.ply_count() < PLIES && game.end().is_none() {
        let engine: &mut dyn Engine = if game.current().turn() == micro_side {
            &mut micro
        } else {
            &mut turing
        };
        let started = Instant::now();
        let reply = engine.go(game.current(), game.positions(), &Limits::default());
        let micros = started.elapsed().as_micros();
        let Some(reply) = reply else {
            if let Some(error) = engine.failure() {
                return Err(error);
            }
            println!(
                "{micro_side},{},{},-,{micros}",
                game.ply_count() + 1,
                engine.name()
            );
            break;
        };
        if !game.play(reply.best) {
            return Err(EngineError::no_search(format!(
                "illegal move from {}",
                engine.name()
            )));
        }
        println!(
            "{micro_side},{},{},{},{micros}",
            game.ply_count(),
            engine.name(),
            UciMove::from_standard(reply.best)
        );
    }
    Ok(())
}

pub(crate) fn main() -> Result<(), EngineError> {
    println!("micro_side,ply,engine,move,microseconds");
    run(Color::White)?;
    run(Color::Black)
}
