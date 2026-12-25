//! What a request to FemtoChess Web says: its address, then its body on the next line.
#![no_main]

use femtochess_web::api::{
    CommandRequest, Page, Personal, Question, Read, Record, Rom, Training, Upload, read, read_query,
};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let end = data.iter().position(|&byte| byte == b'\n');
    let (address, body) = data.split_at(end.map_or(0, |end| end + 1));
    if let Ok(query) = std::str::from_utf8(address) {
        let _ = read_query::<Page>(query);
        let _ = read_query::<Read>(query);
        let _ = read_query::<Upload>(query);
        let _ = read_query::<Personal>(query);
        let _ = read_query::<Record>(query);
        let _ = read_query::<Rom>(query);
    }
    let _ = read::<Question>(body);
    let _ = read::<CommandRequest>(body);
    let _ = read::<Training>(body);
});
