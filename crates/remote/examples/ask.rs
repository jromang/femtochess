//! Asks a bridge's engine about a position, as a board would: a check of a bridge.
//!
//!     cargo run -p femtochess-remote --example ask -- HOST PORT BOARD_ID SECRET [SECONDS] [FEN]
//!
//! `SECRET` is a paired board's, in the bridge's configuration.

use std::net::TcpStream;
use std::time::Duration;

use femtochess_engines::{Engine, Limits};
use femtochess_remote::client::{Board, RemoteEngine};
use femtochess_remote::secret::Token;
use shakmaty::fen::Fen;
use shakmaty::{CastlingMode, Chess};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [host, port, id, token, rest @ ..] = args.as_slice() else {
        return Err("usage: ask HOST PORT BOARD_ID SECRET [SECONDS] [FEN]".into());
    };
    let seconds: u64 = rest.first().map_or(Ok(2), |s| s.parse())?;
    let position: Chess = match rest.get(1) {
        Some(fen) => fen.parse::<Fen>()?.into_position(CastlingMode::Standard)?,
        None => Chess::default(),
    };
    let token = Token::from_text(token).ok_or("a secret is 64 hexadecimal digits")?;
    let conn = TcpStream::connect((host.as_str(), port.parse::<u16>()?))?;
    let board = Board {
        id: id.clone(),
        name: "ask".into(),
    };
    let mut engine = RemoteEngine::connect(Box::new(conn), &board, &token)?;
    println!("{} on {}", engine.name(), engine.computer());
    let limits = Limits {
        movetime: Some(Duration::from_secs(seconds)),
        ..Limits::default()
    };
    let mut last = None;
    let result = engine.analyze(
        &position,
        std::slice::from_ref(&position),
        &limits,
        3,
        &mut |a| last = Some(a),
    );
    if let Some(analysis) = last {
        for line in &analysis.lines {
            let moves: Vec<String> = line
                .moves
                .iter()
                .take(8)
                .map(|&m| shakmaty::uci::UciMove::from_standard(m).to_string())
                .collect();
            println!(
                "depth {} {:?} {}",
                analysis.depth,
                line.score,
                moves.join(" ")
            );
        }
    }
    println!("best: {:?}", result.map(|r| r.best));
    Ok(())
}
