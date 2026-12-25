//! A release's manifest, the card's record, and what they change.
#![no_main]

use femtochess_sdpack::{CardRecord, Manifest, Running, Trusted, Version, changes};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    if let Some((signature, json)) = data.split_at_checked(64) {
        assert!(Manifest::verified(json, signature, Trusted::Release).is_err());
    }
    let Ok(card) = CardRecord::parse(data) else {
        return;
    };
    assert_eq!(CardRecord::parse(&card.to_json()).as_ref(), Ok(&card));
    let Ok(new) = Manifest::parse(data) else {
        return;
    };
    let version = Version::parse("0.2.0").expect("a version");
    let running = Running {
        board: "corep4x",
        version: &version,
    };
    let accepted: Vec<&str> = new.items.iter().map(|item| item.id.as_str()).collect();
    for card in [None, Some(&card)] {
        let changes = changes(card, &new, &accepted, running).expect("items of the manifest");
        changes.record();
    }
});
