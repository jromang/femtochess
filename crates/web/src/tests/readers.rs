//! Delegations through real HTTP requests, without reading the server's keys.

use super::{
    code, http,
    invitation::{body, serve, snapshot},
};
use crate::{
    Job, Outcome,
    api::{Answer, Question, Reply, WebError},
};
use femtochess_platform::Files;
use femtochess_storage::FolderFiles;
use serde_json::{Value, json};
use std::{
    io::{Read, Write},
    net::TcpStream,
    time::Duration,
};
use tungstenite::client::IntoClientRequest;

fn answer(job: Job) -> Outcome {
    match job {
        Job::LocalState => Ok(snapshot()),
        Job::LocalFiles { player } if player == "1.7" => Ok(Reply::Directory(None)),
        Job::LocalFiles { .. } => Err(WebError::StalePlayer),
        Job::LocalProgress { player } => {
            assert_eq!(player, "1.7");
            Err(WebError::OnlineGame)
        }
        Job::Ask(Question::Programs { offset: 3 }) => Ok(Answer::Programs(vec![]).into()),
        _ => Err(WebError::NotNow),
    }
}

fn requests(address: &str, owner: &str) {
    let get = |path: &str, token: &str| {
        http(
            address,
            &format!(
                "GET /api/v1/{path} HTTP/1.1\r\nAuthorization: Bearer {token}\r\nX-Femto-Player: 2.8"
            ),
            "",
        )
    };
    let change = |token: &str, player: &str, value: Value| {
        http(
            address,
            &format!(
                "POST /api/v1/readers HTTP/1.1\r\nAuthorization: Bearer {token}\r\nX-Femto-Player: {player}"
            ),
            &value.to_string(),
        )
    };
    let grant = |scope: &str| {
        let response = change(owner, "1.7", json!({"grant":scope}));
        body(&response)["token"]
            .as_str()
            .expect("new key")
            .to_owned()
    };
    assert_eq!(body(&get("readers", owner)), json!([]));
    let live = grant("live");
    assert_eq!(
        body(&get("access", &live)),
        json!({"permission":"live","version":1,"pageSize":null})
    );
    let state = body(&get("state", &live));
    assert_eq!(state["guest"], true);
    assert!(state.get("player").is_none());
    for path in [
        "readers",
        "guest",
        "settings",
        "games?offset=0",
        "file",
        "pgn",
        "personal",
        "rom",
        "progress",
        "programs?offset=0",
    ] {
        assert_eq!(code(&get(path, &live)), "accessEnded");
    }
    assert_eq!(
        code(&change(&live, "1.7", json!({"grant":"library"}))),
        "accessEnded"
    );
    assert_eq!(
        code(&change(owner, "2.8", json!({"grant":"library"}))),
        "stalePlayer"
    );
    let library = grant("library");
    assert_eq!(code(&get("state", &library)), "accessEnded");
    assert_eq!(code(&get("games?offset=0", &library)), "noCard");
    let progress = grant("progress");
    assert_eq!(code(&get("progress", &progress)), "onlineGame");
    let catalogue = grant("catalogue");
    assert_eq!(
        body(&get("programs?offset=3", &catalogue)),
        json!({"programs":[]})
    );
    assert_eq!(
        code(&get("programs?offset=-1", &catalogue)),
        "notUnderstood"
    );
    assert_eq!(
        body(&get("readers", owner)),
        json!(["live", "library", "progress", "catalogue"])
    );
    let replacement = grant("live");
    assert_eq!(code(&get("access", &live)), "accessEnded");
    assert_eq!(body(&get("state", &replacement)), state);
    assert!(body(&change(owner, "1.7", json!({"revoke":"live"}))).is_null());
    assert_eq!(code(&get("state", &replacement)), "accessEnded");
    assert_eq!(body(&get("access", &library))["permission"], "library");
}

#[test]
fn permissions_are_independent_and_replacing_a_key_ends_its_access() {
    serve(None, requests, answer);
}

fn manage(address: &str, owner: &str, change: Value) -> Value {
    body(&http(
        address,
        &format!(
            "POST /api/v1/readers HTTP/1.1\r\nAuthorization: Bearer {owner}\r\nX-Femto-Player: 1.7"
        ),
        &change.to_string(),
    ))
}

fn delegated(address: &str, owner: &str, scope: &str) -> String {
    manage(address, owner, json!({"grant":scope}))["token"]
        .as_str()
        .expect("granted key")
        .to_owned()
}

fn stream(address: &str, owner: &str) {
    let token = delegated(address, owner, "live");
    let connect = || {
        let mut request = format!("ws://{address}/api/v1/live")
            .into_client_request()
            .expect("socket address");
        let headers = request.headers_mut();
        headers.insert(
            "origin",
            format!("http://{address}").parse().expect("origin"),
        );
        headers.insert("sec-websocket-protocol", token.parse().expect("protocol"));
        let tcp = TcpStream::connect(address).expect("connect");
        tcp.set_read_timeout(Some(Duration::from_secs(3)))
            .expect("timeout");
        tungstenite::client(request, tcp).map_err(Box::new)
    };
    let (mut socket, _) = connect().expect("authorised");
    let frame = socket.read().expect("spectator snapshot");
    let state: Value = serde_json::from_slice(&frame.into_data()).expect("state");
    assert_eq!(state["guest"], true);
    assert!(connect().is_err());
    manage(address, owner, json!({"revoke":"live"}));
    let disconnected = (0..4).any(|_| {
        matches!(
            socket.read(),
            Err(tungstenite::Error::ConnectionClosed
                | tungstenite::Error::Protocol(
                    tungstenite::error::ProtocolError::ResetWithoutClosingHandshake
                ))
        )
    });
    assert!(disconnected);
    assert!(connect().is_err());
}

#[test]
fn revocation_disconnects_an_active_stream() {
    serve(None, stream, answer);
}

fn download(address: &str, owner: &str) {
    let token = delegated(address, owner, "library");
    let request =
        |path: &str| format!("GET /api/v1/{path} HTTP/1.1\r\nAuthorization: Bearer {token}");
    let get = |path: &str| http(address, &request(path), "");
    let files = body(&get("games?offset=0"));
    assert_eq!(files.as_array().expect("games list").len(), 2);
    assert_eq!(
        code(&get("file?folder=repertoires&name=a.pgn")),
        "accessEnded"
    );
    assert_eq!(
        code(&get("file?folder=games&name=..%2Fa.pgn")),
        "invalidFileName"
    );
    let small = "file?folder=games&name=a.pgn";
    let game = get(small);
    assert!(game.ends_with("\r\n\r\n1. e4 *"));
    let mut slow = TcpStream::connect(address).expect("slow client");
    let first = request("file?folder=games&name=large.pgn");
    write!(slow, "{first}\r\nHost: {address}\r\n\r\n").expect("request");
    let mut status = [0; 12];
    slow.read_exact(&mut status).expect("start of transfer");
    assert_eq!(&status, b"HTTP/1.1 200");
    assert_eq!(code(&get(small)), "boardBusy");
    manage(address, owner, json!({"revoke":"library"}));
    assert_eq!(code(&get(small)), "accessEnded");
    let received = std::io::copy(&mut slow, &mut std::io::sink()).expect("cancelled stream");
    assert!(received < crate::library::MAX_FILE as u64);
}

#[test]
fn the_owner_can_revoke_a_download_behind_a_slow_reader() {
    let root = tempfile::tempdir().expect("temporary card");
    let mut card = FolderFiles::new(root.path().to_owned());
    card.write("games/a.pgn", b"1. e4 *").expect("game");
    let mut large = card.create("games/large.pgn").expect("large game");
    let block = [b' '; 4096];
    for _ in 0..crate::library::MAX_FILE / block.len() {
        large.write_all(&block).expect("block");
    }
    drop(large);
    serve(Some(card), download, answer);
}
