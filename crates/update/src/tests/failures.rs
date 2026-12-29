use super::*;

#[test]
fn a_truncated_or_oversized_manifest_does_not_offer_an_update() {
    let world = World::new(Trusted::ReleaseAndTest);
    let (json, _) = world.publish(&release_0_2_0(), &test_key());
    let url = format!("{BASE}/latest.json");
    let before = world.card.all();
    world.http.serve(&url, Answer::Cut(json, 10));
    assert_eq!(world.check(), State::Failed(Failure::Offline));
    world
        .http
        .serve(&url, Answer::Body(vec![0; femtochess_sdpack::LONGEST + 1]));
    assert_eq!(world.check(), State::Failed(Failure::Manifest));
    world.service.send(Request::Verify { id: "maia".into() });
    assert_eq!(world.settled(), State::Idle);
    assert_eq!(world.card.all(), before);
}

#[test]
fn a_corrupt_inventory_is_reconstructed_from_the_card_without_writing() {
    let card = MemoryCard::with(&[(CARD_RECORD, b"{"), ("voices/en-al.opus", AL)]);
    let world = World::on(card, Trusted::ReleaseAndTest);
    let before = world.card.all();
    world.publish(&release_0_2_0(), &test_key());
    let available = world.available();
    assert!(available.files.is_empty());
    assert!(available.firmware.is_some());
    assert_eq!(world.card.all(), before);
}

#[test]
fn a_second_tsv_without_a_header_cannot_replace_the_opening_names() {
    let world = World::new(Trusted::ReleaseAndTest);
    let mut names = openings();
    names.files[0].sha256 = sha256(b"replacement");
    let release = manifest("0.2.0", None, vec![names]);
    world.publish(&release, &test_key());
    world.http.serve(
        "https://files.test/b.tsv",
        Answer::Body(vec![b'x'; 128 * 1024]),
    );
    let before = world.card.all();
    world.available();
    assert_eq!(
        world.download(&[]),
        State::Failed(Failure::File("books/openings.tsv".into()))
    );
    assert_eq!(world.card.all(), before);
    world.no_parts();
}
