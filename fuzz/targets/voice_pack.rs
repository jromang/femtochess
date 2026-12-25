//! A voice: the length of its index, the index, and its sound.
#![no_main]

use std::io::Cursor;

use femtochess_audio::voice::{About, Pack};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let Some((length, rest)) = data.split_first_chunk() else {
        return;
    };
    let Some((index, sound)) = rest.split_at_checked(u16::from_le_bytes(*length).into()) else {
        return;
    };
    let index = String::from_utf8_lossy(index);
    let _ = About::read(&index);
    let Ok(mut pack) = Pack::open(Cursor::new(sound), &index) else {
        return;
    };
    let mut ids: Vec<String> = pack.index().clips.keys().cloned().collect();
    ids.sort();
    ids.truncate(4);
    for id in ids {
        for rate in [24_000, 44_100] {
            let _ = pack.sentence(std::slice::from_ref(&id), rate);
        }
    }
});
