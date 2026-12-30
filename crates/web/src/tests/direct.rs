use super::{Server, StdThreads, TRIES, code, http, invitation::body};

const DIRECT: &str = "POST /api/v1/pair HTTP/1.1\r\nX-Femto: direct";
const PAIR: &str = "POST /api/v1/pair HTTP/1.1\r\nX-Femto: pair";

fn address(server: &Server) -> &str {
    server
        .address
        .trim_start_matches("http://")
        .trim_end_matches('/')
}

#[test]
fn opening_a_bookmark_does_not_consume_a_pin_or_an_attempt() {
    let server =
        Server::start(&StdThreads, [127, 0, 0, 1].into(), 0, None).expect("a loopback listener");
    let addr = address(&server);
    for _ in 0..=TRIES {
        assert!(body(&http(addr, DIRECT, "")).is_null());
    }
    let pin = server.pairing_code().expect("unspent PIN");
    let response = body(&http(addr, PAIR, pin));
    let token = response["token"].as_str().expect("owner key");
    let command = format!("POST /api/v1/command HTTP/1.1\r\nAuthorization: Bearer {token}");
    let change =
        r#"{"game":{"id":1,"ply":0,"fen":"startpos"},"command":{"setWebAccess":"direct"}}"#;
    assert_eq!(code(&http(addr, &command, change)), "notUnderstood");
    assert!(body(&http(addr, DIRECT, "")).is_null());
}

#[test]
fn direct_access_preserves_origin_and_token_checks_and_ends_with_the_listener() {
    let ip = [127, 0, 0, 1].into();
    let server = Server::start_direct(&StdThreads, ip, 0, None).expect("a loopback listener");
    let addr = address(&server);
    assert!(server.pairing_code().is_none());
    assert_eq!(code(&http(addr, PAIR, "")), "wrongPin");
    assert_eq!(
        code(&http(addr, "POST /api/v1/pair HTTP/1.1", "")),
        "notUnderstood"
    );
    assert_eq!(code(&http(addr, DIRECT, "unexpected")), "notUnderstood");
    let foreign = format!("{DIRECT}\r\nOrigin: https://example.net");
    assert!(http(addr, &foreign, "").starts_with("HTTP/1.1 403"));
    let key = body(&http(addr, DIRECT, ""));
    let token = key["token"].as_str().expect("owner key");
    assert!(body(&http(addr, DIRECT, ""))["token"].is_string());
    let guest = "GET /api/v1/guest HTTP/1.1";
    assert_eq!(code(&http(addr, guest, "")), "accessEnded");
    let request = format!("{guest}\r\nAuthorization: Bearer {token}");
    let spectator = body(&http(addr, &request, ""));
    let spectator = spectator["token"].as_str().expect("spectator key");
    let watch = format!("{guest}\r\nAuthorization: Bearer {spectator}");
    assert_eq!(code(&http(addr, &watch, "")), "accessEnded");
    drop(server);
    let protected = Server::start(&StdThreads, ip, 0, None).expect("a fresh listener");
    assert_eq!(
        code(&http(address(&protected), &request, "")),
        "accessEnded"
    );
    assert!(protected.pairing_code().is_some());
}
