//! Exercise the whole invitation over HTTP, including the owner-only recovery link.

use super::{StdThreads, code, http, paired_with_card};
use crate::api::{Answer, Command, Phase, Question, Reply, Side, State, WebError};
use crate::{Job, Outcome, ThreadClass, Threads};
use femtochess_storage::FolderFiles;
use serde_json::{Value, json};

const MATCH: u64 = 29;

pub(super) fn snapshot() -> Reply {
    Reply::State(Box::new(State {
        theme: "green",
        id: MATCH,
        ply: 0,
        fen: String::new(),
        clock: [0; 2],
        running: None,
        timed: false,
        phase: Phase::Turn,
        paused: false,
        opening: None,
        last: None,
        opponent: String::new(),
        human: Side::Black,
        online: false,
        guest: true,
        lesson: None,
        keyboard: None,
        invited: Some(true),
        broadcast: None,
        panel: None,
        player: None,
        player_name: None,
        result: "*",
        highlight: None,
        switch_sides: None,
        move_now: None,
        connected: None,
        calibration: None,
        actual: None,
        occupied: None,
        expected: None,
        pending: None,
        lines: None,
        review_ready: None,
        practice_ready: None,
    }))
}

fn answer(job: Job) -> Outcome {
    match job {
        Job::State { spectator: false } => Ok(snapshot()),
        Job::Pgn => Ok(Reply::Pgn("*".into())),
        Job::Ask(Question::IsLegal { .. }) => Ok(Answer::IsLegal(true).into()),
        Job::MayMoveRoms => Err(WebError::GameInProgress),
        Job::Command { command, .. } => match *command {
            Command::Invite { white: true } => Ok(snapshot()),
            Command::Invite { white: false } => Err(WebError::GameInProgress),
            Command::EndInvitation => Ok(Reply::Done),
            _ => panic!("unexpected command"),
        },
        Job::Opponent { game, played } => {
            assert_eq!(game, MATCH);
            if let Some(played) = played {
                assert_eq!(played.game.id, MATCH);
                assert_eq!(played.notation, "e4");
                return Ok(Reply::Done);
            }
            Ok(snapshot())
        }
        _ => panic!("unexpected request"),
    }
}

pub(super) fn body(response: &str) -> Value {
    assert!(response.starts_with("HTTP/1.1 200"));
    serde_json::from_str(response.split_once("\r\n\r\n").expect("response body").1)
        .expect("valid JSON")
}

fn browsers(address: &str, owner: &str) {
    let get = |path: &str, token: &str| {
        http(
            address,
            &format!("GET /api/v1/{path} HTTP/1.1\r\nAuthorization: Bearer {token}"),
            "",
        )
    };
    let post = |path: &str, token: &str, value: Value| {
        http(
            address,
            &format!("POST /api/v1/{path} HTTP/1.1\r\nAuthorization: Bearer {token}"),
            &value.to_string(),
        )
    };
    let game = json!({"id": 7, "ply": 0, "fen": ""});
    let command = |value: Value| post("command", owner, json!({"game": game, "command":value}));
    let refused = command(json!({"invite":{"white":false}}));
    assert_eq!(code(&refused), "gameInProgress");
    assert_eq!(code(&get("invitation", owner)), "accessEnded");

    let issued = body(&command(json!({"invite":{"white":true}})));
    let guest = issued["token"].as_str().expect("invitation key");
    let spectator = body(&get("guest", owner));
    let watcher = spectator["token"].as_str().expect("spectator link");
    assert_ne!(guest, watcher);
    assert_eq!(code(&get("opponent", watcher)), "accessEnded");
    for path in ["state", "guest-qr", "pgn", "settings", "rom?set=mm4"] {
        assert_eq!(code(&get(path, guest)), "accessEnded");
    }
    let qr = body(&get("guest-qr", owner));
    let rows = qr.as_array().expect("QR matrix");
    assert!(!rows.is_empty());
    for row in rows {
        assert_eq!(row.as_array().expect("QR row").len(), rows.len());
    }
    assert_eq!(body(&get("state", owner))["id"], MATCH);
    assert_eq!(body(&get("pgn", owner)), "*");
    let question = json!({"isLegal":{"fen":"8/8/8/8/8/8/r1k5/K7 w - - 0 1"}});
    assert_eq!(code(&post("ask", guest, question.clone())), "accessEnded");
    assert_eq!(body(&post("ask", owner, question)), json!({"isLegal":true}));
    assert_eq!(code(&get("rom?set=mm4", owner)), "gameInProgress");
    assert_eq!(
        code(&post("rom?set=mm4", owner, json!({}))),
        "gameInProgress"
    );
    assert_ne!(guest, owner);
    assert_eq!(body(&get("invitation", owner)), issued);
    assert_eq!(code(&get("invitation", guest)), "accessEnded");
    assert_eq!(code(&get("opponent", owner)), "accessEnded");
    let view = body(&get("opponent", guest));
    assert_eq!(view["id"], MATCH);
    assert!(view.get("player").is_none());
    let played = json!({"game":{"id":MATCH,"ply":0,"fen":""},"notation":"e4"});
    assert_eq!(code(&post("opponent", guest, json!({}))), "notUnderstood");
    assert_eq!(body(&post("opponent", guest, played.clone())), Value::Null);
    assert_eq!(body(&command(json!("endInvitation"))), Value::Null);
    assert_eq!(code(&get("invitation", owner)), "accessEnded");
    assert_eq!(code(&get("opponent", guest)), "accessEnded");
    assert_eq!(code(&post("opponent", guest, played)), "accessEnded");
}

#[test]
fn the_link_follows_the_invited_game_until_the_owner_revokes_it() {
    serve(None, browsers, answer);
}

pub(super) fn serve(
    card: Option<FolderFiles>,
    browsers: fn(&str, &str),
    answer: fn(Job) -> Outcome,
) {
    let (server, address, owner) = paired_with_card(card);
    let client = StdThreads
        .spawn(
            ThreadClass::Web,
            Box::new(move || browsers(&address, &owner)),
        )
        .expect("browser thread");
    while !client.is_finished() {
        if let Some(request) = server.next_request() {
            request.answer(answer);
        } else {
            std::thread::yield_now();
        }
    }
    client.join().expect("browser finished");
}
