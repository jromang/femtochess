use super::*;
use crate::tests::FakeHttp;
use std::collections::HashMap;

#[derive(Debug, Default)]
struct MemorySecrets(HashMap<String, String>);

impl Secrets for MemorySecrets {
    fn get(&self, key: &str) -> Option<String> {
        self.0.get(key).cloned()
    }
    fn set(&mut self, key: &str, value: &str) -> std::io::Result<()> {
        self.0.insert(key.into(), value.into());
        Ok(())
    }
    fn remove(&mut self, key: &str) -> std::io::Result<()> {
        self.0.remove(key);
        Ok(())
    }
}

fn wait(service: &Service, mut wanted: impl FnMut(&Event) -> bool) -> Vec<Event> {
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut seen = Vec::new();
    while Instant::now() < deadline {
        match service.poll() {
            Some(event) => {
                let done = wanted(&event);
                seen.push(event);
                if done {
                    return seen;
                }
            }
            None => std::thread::sleep(Duration::from_millis(5)),
        }
    }
    panic!("not seen; saw {seen:?}")
}

const START: &str = r#"{"type":"gameStart","game":{"gameId":"g1","color":"black","speed":"rapid","rated":false,"compat":{"bot":false,"board":true}}}"#;
const FULL: &str = r#"{"type":"gameFull","id":"g1","rated":false,"speed":"rapid","white":{"id":"a","name":"A","rating":1500},"black":{"id":"me","name":"Me","rating":1400},"initialFen":"startpos","clock":{"initial":600000,"increment":5000},"state":{"type":"gameState","moves":"","wtime":600000,"btime":600000,"winc":5000,"binc":5000,"status":"started"}}"#;
const STATE: &str = r#"{"type":"gameState","moves":"e2e4","wtime":598000,"btime":600000,"winc":5000,"binc":5000,"status":"started"}"#;
const OVER: &str = r#"{"type":"gameState","moves":"e2e4","wtime":598000,"btime":600000,"winc":5000,"binc":5000,"status":"resign","winner":"white"}"#;
const CHALLENGE: &str = r#"{"type":"challenge","challenge":{"id":"c1","status":"created","challenger":{"id":"friend","name":"Friend","rating":1600},"destUser":{"id":"me","name":"Me"},"variant":{"key":"standard"},"rated":false,"speed":"rapid","timeControl":{"type":"clock","limit":600,"increment":5},"color":"white"}}"#;

fn signed_in(answers: &[(&str, u16, &str)]) -> (Arc<FakeHttp>, Service) {
    let mut all = vec![(
        "Get https://lichess.org/api/account",
        200,
        r#"{"id":"me","username":"Me"}"#,
    )];
    all.extend_from_slice(answers);
    let http = Arc::new(FakeHttp::new(&all));
    let mut secrets = MemorySecrets::default();
    secrets.set(TOKEN_KEY, "t").expect("set");
    let service = Service::start(http.clone(), Box::new(secrets), 0);
    wait(&service, |e| {
        matches!(e, Event::Account(Account::SignedIn { .. }))
    });
    (http, service)
}

#[test]
fn reconnects_a_game_whose_stream_dropped() {
    // The stream ends while the game goes on: it is opened again.
    let game = format!("{FULL}\n");
    let (http, service) = signed_in(&[
        (
            "Get https://lichess.org/api/stream/event",
            200,
            &format!("{START}\n"),
        ),
        (
            "Get https://lichess.org/api/board/game/stream/g1",
            200,
            &game,
        ),
    ]);
    service.send(Request::Listen(true));
    wait(&service, |e| *e == Event::Connection(false));
    let seen = wait(&service, |e| *e == Event::Connection(true));
    assert!(!seen.iter().any(|e| matches!(e, Event::GameClosed { .. })));
    service.send(Request::SignOut);
    wait(&service, |e| matches!(e, Event::GameClosed { .. }));
    let opened = http
        .asked
        .lock()
        .expect("lock")
        .iter()
        .filter(|(_, url, _, _)| url.ends_with("/game/stream/g1"))
        .count();
    assert!(opened >= 2, "opened {opened} times");
}

#[test]
fn shows_and_accepts_a_challenge_from_a_friend() {
    let (http, service) = signed_in(&[
        (
            "Get https://lichess.org/api/stream/event",
            200,
            &format!("{CHALLENGE}\n"),
        ),
        (
            "Post https://lichess.org/api/challenge/c1/accept",
            200,
            r#"{"ok":true}"#,
        ),
    ]);
    service.send(Request::Listen(true));
    let seen = wait(&service, |e| matches!(e, Event::Challenge(_)));
    let Some(Event::Challenge(challenge)) = seen.last() else {
        panic!("challenge")
    };
    assert_eq!(challenge.challenger.name, "Friend");
    service.send(Request::AcceptChallenge("c1".into()));
    wait(&service, |e| *e == Event::ChallengeGone("c1".into()));
    assert!(
        http.asked
            .lock()
            .expect("lock")
            .iter()
            .any(|(_, url, _, _)| url.ends_with("/api/challenge/c1/accept"))
    );
    service.send(Request::SignOut);
}

#[test]
fn follows_a_game_from_the_event_stream_and_plays() {
    let http = Arc::new(FakeHttp::new(&[
        (
            "Get https://lichess.org/api/account",
            200,
            r#"{"id":"me","username":"Me"}"#,
        ),
        (
            "Get https://lichess.org/api/stream/event",
            200,
            &format!("\n{START}\n"),
        ),
        (
            "Get https://lichess.org/api/board/game/stream/g1",
            200,
            &format!("{FULL}\n\n{STATE}\n{OVER}\n"),
        ),
        (
            "Post https://lichess.org/api/board/game/g1/move/e7e5",
            200,
            r#"{"ok":true}"#,
        ),
        (
            "Post https://lichess.org/api/board/game/g1/resign",
            401,
            r#"{"error":"No such token"}"#,
        ),
    ]));
    let mut secrets = MemorySecrets::default();
    secrets.set(TOKEN_KEY, "lio_saved").expect("set");
    let service = Service::start(http.clone(), Box::new(secrets), 0);

    wait(&service, |e| {
        *e == Event::Account(Account::SignedIn { user: "Me".into() })
    });
    service.send(Request::Listen(true));
    let seen = wait(&service, |e| matches!(e, Event::GameClosed { .. }));
    let messages: Vec<&GameMessage> = seen
        .iter()
        .filter_map(|e| match e {
            Event::Game { id, message } if id == "g1" => Some(message),
            _ => None,
        })
        .collect();
    assert!(matches!(
        messages[..],
        [
            GameMessage::GameFull(_),
            GameMessage::GameState(_),
            GameMessage::GameState(_)
        ]
    ));

    service.send(Request::Play {
        game: "g1".into(),
        uci: "e7e5".into(),
    });
    // A refused token signs out.
    service.send(Request::Resign("g1".into()));
    wait(&service, |e| *e == Event::Account(Account::SignedOut));
    let asked = http.asked.lock().expect("lock");
    assert!(
        asked
            .iter()
            .any(|(_, url, headers, _)| url.ends_with("/move/e7e5")
                && headers.contains(&("Authorization".into(), "Bearer lio_saved".into())))
    );
}

#[test]
fn a_failed_seek_says_why() {
    let http = Arc::new(FakeHttp::new(&[
        (
            "Get https://lichess.org/api/account",
            200,
            r#"{"id":"me","username":"Me"}"#,
        ),
        ("Get https://lichess.org/api/stream/event", 200, ""),
        (
            "Post https://lichess.org/api/board/seek",
            400,
            r#"{"error":"Invalid time control"}"#,
        ),
    ]));
    let mut secrets = MemorySecrets::default();
    secrets.set(TOKEN_KEY, "t").expect("set");
    let service = Service::start(http, Box::new(secrets), 0);
    wait(&service, |e| {
        matches!(e, Event::Account(Account::SignedIn { .. }))
    });
    service.send(Request::Seek(Seek {
        minutes: 0,
        increment: 0,
        rated: false,
    }));
    let seen = wait(&service, |e| *e == Event::Seeking(false));
    assert!(seen.contains(&Event::Seeking(true)));
    assert!(seen.contains(&Event::Problem(Failure::Refused(
        "Invalid time control".into()
    ))));
}
