//! The lines of an engine on another computer, and those the computer reads.
#![no_main]

use femtochess_engines::uci::{InfoReader, info_line, parse_go, parse_position, position_command};
use femtochess_remote::LineReader;
use libfuzzer_sys::fuzz_target;
use shakmaty::Chess;

fuzz_target!(|data: &[u8]| {
    let start = Chess::default();
    let mut source = data;
    let mut lines = LineReader::default();
    let mut info = InfoReader::default();
    while let Ok(Some(text)) = lines.read_line(&mut source) {
        if let Some(analysis) = info.read(&text, &start) {
            for (place, line) in analysis.lines.iter().enumerate() {
                info_line(place + 1, analysis.depth, line);
            }
        }
        let words: Vec<&str> = text.split_whitespace().collect();
        parse_go(&words);
        if let Some((position, history)) = parse_position(&words) {
            position_command(&position, &history);
        }
    }
});
