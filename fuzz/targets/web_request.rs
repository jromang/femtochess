//! The head of a request to FemtoChess Web.
#![no_main]

use femtochess_web::request::{Head, end};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let Some(end) = end(data, 0) else {
        return;
    };
    let Ok(head) = Head::parse(&data[..end]) else {
        return;
    };
    for key in ["host", "origin", "authorization", "x-femto"] {
        head.get(key);
    }
    if let Some(length) = head.body_length() {
        assert!(length == 0 || !head.get("content-length").is_empty());
    }
});
