//! A request to one of the device's web servers, cut in two reads: the first byte says where.
#![no_main]

use std::io::Read as _;

use femtochess_http_server::{fields, receive};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let Some((&cut, data)) = data.split_first() else {
        return;
    };
    let (first, mut second) = data.split_at(data.len().min(usize::from(cut)));
    let whole = receive(&mut &data[..]);
    let received = receive(&mut first.chain(&mut second));
    assert_eq!(whole.is_ok(), received.is_ok());
    let Ok(received) = received else {
        return;
    };
    assert!(received.began().is_empty() || data.ends_with(received.began()));
    let Ok(head) = received.head() else {
        return;
    };
    for key in ["host", "origin", "authorization", "accept-language"] {
        head.get(key);
    }
    fields(head.path.as_bytes());
    if let Some(length) = head.body_length() {
        assert!(length == 0 || !head.get("content-length").is_empty());
        if let Ok(body) = received.body(second, length.min(4096)) {
            assert_eq!(body.len(), length.min(4096));
        }
    }
});
