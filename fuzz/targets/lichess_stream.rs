//! What Lichess sends: its streams, line by line, and its answers.
#![no_main]

use std::io::Cursor;

use femtochess_lichess::Account;
use femtochess_lichess::analysis::{CloudEval, Explorer, TablebaseAnswer};
use femtochess_lichess::board::{Event, GameMessage};
use femtochess_lichess::client::Stream;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let mut stream = Stream::new(Box::new(Cursor::new(data.to_vec())));
    while let Ok(Some(line)) = stream.next_line() {
        match serde_json::from_str(&line) {
            Ok(Event::Challenge { challenge }) => {
                challenge.playable_by("me");
            }
            Ok(Event::GameStart { game }) => {
                game.playable();
            }
            _ => {}
        }
        if let Ok(GameMessage::GameState(state)) = serde_json::from_str(&line) {
            state.moves().count();
            state.ongoing();
        }
        if let Ok(explorer) = serde_json::from_str::<Explorer>(&line) {
            explorer.games();
            explorer.moves.iter().for_each(|m| {
                m.games();
            });
        }
        // Read, and nothing more.
        let _ = serde_json::from_str::<CloudEval>(&line);
        let _ = serde_json::from_str::<TablebaseAnswer>(&line);
        let _ = serde_json::from_str::<Account>(&line);
    }
});
