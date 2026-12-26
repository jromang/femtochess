use super::*;
use crate::fakes::{Answer, FakeLichess, get, header};
use femtochess_test_support::{NoRoomFor, StdThreads};
use std::io::ErrorKind;
use std::net::{IpAddr, Ipv4Addr};
use std::time::Instant;

use femtochess_platform::{Connection, Found, MemorySecrets};

/// What `find` finds, once the threads got there; the real time only bounds a test that fails.
fn until<T>(what: &str, mut find: impl FnMut() -> Option<T>) -> T {
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        if let Some(found) = find() {
            return found;
        }
        assert!(Instant::now() < deadline, "never seen: {what}");
        // The threads want the locks that `find` takes.
        std::thread::park_timeout(Duration::from_millis(1));
    }
}

/// The events up to the first that is `wanted`.
fn wait(service: &Service, mut wanted: impl FnMut(&Event) -> bool) -> Vec<Event> {
    let mut seen = Vec::new();
    until("the event", || {
        let event = service.poll()?;
        let done = wanted(&event);
        seen.push(event);
        done.then_some(())
    });
    seen
}

const START: &str = r#"{"type":"gameStart","game":{"gameId":"g1","color":"black","speed":"rapid","rated":false,"compat":{"bot":false,"board":true}}}"#;
const FULL: &str = r#"{"type":"gameFull","id":"g1","rated":false,"speed":"rapid","white":{"id":"a","name":"A","rating":1500},"black":{"id":"me","name":"Me","rating":1400},"initialFen":"startpos","clock":{"initial":600000,"increment":5000},"state":{"type":"gameState","moves":"","wtime":600000,"btime":600000,"winc":5000,"binc":5000,"status":"started"}}"#;
const STATE: &str = r#"{"type":"gameState","moves":"e2e4","wtime":598000,"btime":600000,"winc":5000,"binc":5000,"status":"started"}"#;
const OVER: &str = r#"{"type":"gameState","moves":"e2e4","wtime":598000,"btime":600000,"winc":5000,"binc":5000,"status":"resign","winner":"white"}"#;
const CHALLENGE: &str = r#"{"type":"challenge","challenge":{"id":"c1","status":"created","challenger":{"id":"friend","name":"Friend","rating":1600},"destUser":{"id":"me","name":"Me"},"variant":{"key":"standard"},"rated":false,"speed":"rapid","timeControl":{"type":"clock","limit":600,"increment":5},"color":"white"}}"#;

const OK: &str = r#"{"ok":true}"#;
const ACCOUNT: &str = "Get https://lichess.org/api/account";
const EVENTS: &str = "Get https://lichess.org/api/stream/event";
const GAME: &str = "Get https://lichess.org/api/board/game/stream/g1";
const MOVE: &str = "Post https://lichess.org/api/board/game/g1/move/e7e5";
const AI: &str = "Post https://lichess.org/api/challenge/ai";

fn is_signed_in(event: &Event) -> bool {
    matches!(event, Event::Account(Account::SignedIn { .. }))
}

fn is_closed(event: &Event) -> bool {
    matches!(event, Event::GameClosed { .. })
}

fn start(lichess: &FakeLichess) -> Service {
    lichess.answer(
        ACCOUNT,
        [Answer::text(200, r#"{"id":"me","username":"Me"}"#)],
    );
    let mut secrets = MemorySecrets::default();
    secrets.set(TOKEN_KEY, "lio_saved").expect("set");
    let http = Arc::new(lichess.clone());
    let service = Service::start_on(
        Arc::new(StdThreads),
        http.clone(),
        http,
        Box::new(secrets),
        0,
        None,
    )
    .expect("a thread");
    wait(&service, is_signed_in);
    service
}

/// Signed in, with the game g1 going on: Black to play, on the screen.
fn in_a_game(lichess: &FakeLichess) -> Service {
    lichess.answer(EVENTS, [Answer::Silent(format!("{START}\n"))]);
    lichess.answer(GAME, [Answer::Silent(format!("{FULL}\n{STATE}\n"))]);
    let service = start(lichess);
    service.send(Request::Listen(true));
    wait(&service, |e| matches!(e, Event::Game { .. }));
    service
}

fn play() -> Request {
    Request::Play {
        game: "g1".into(),
        uci: "e7e5".into(),
    }
}

/// The failures the screen is told until the account is signed out, asked for here.
fn problems_until_signed_out(service: &Service) -> Vec<Failure> {
    service.send(Request::SignOut);
    let seen = wait(service, |e| *e == Event::Account(Account::SignedOut));
    let problems = seen.into_iter().filter_map(|e| match e {
        Event::Problem(failure) => Some(failure),
        _ => None,
    });
    problems.collect()
}

#[test]
fn reconnects_a_game_whose_stream_dropped() {
    // The stream ends while the game goes on: it is opened again.
    let lichess = FakeLichess::default();
    lichess.answer(EVENTS, [Answer::text(200, &format!("{START}\n"))]);
    lichess.answer(GAME, [Answer::text(200, &format!("{FULL}\n"))]);
    let service = start(&lichess);
    service.send(Request::Listen(true));
    wait(&service, |e| *e == Event::Connection(false));
    let seen = wait(&service, |e| *e == Event::Connection(true));
    assert!(!seen.iter().any(is_closed));
    service.send(Request::SignOut);
    wait(&service, is_closed);
    let opened = lichess.times("/game/stream/g1").len();
    assert!(opened >= 2, "opened {opened} times");
}

/// The connection is dead, though nothing says so: the silence does.
#[test]
fn reconnects_a_game_whose_connection_died() {
    let lichess = FakeLichess::default();
    let service = in_a_game(&lichess);
    wait(&service, |e| *e == Event::Connection(false));
    wait(&service, |e| *e == Event::Connection(true));
    let opened = lichess.times("/game/stream/g1");
    assert!(opened[1] >= opened[0] + board::IDLE, "{opened:?}");
}

/// While Lichess fails, its streams are asked for less and less often.
#[test]
fn a_stream_that_cannot_open_is_tried_less_and_less_often() {
    let lichess = FakeLichess::default();
    lichess.answer(EVENTS, [Answer::text(503, "")]);
    let service = start(&lichess);
    service.send(Request::Listen(true));
    let times = until("seven tries", || {
        Some(lichess.times("/api/stream/event")).filter(|t| t.len() >= 7)
    });
    for (pair, least) in times.windows(2).zip([1, 2, 4, 8, 16, 30]) {
        assert!(pair[1] >= pair[0] + Duration::from_secs(least), "{times:?}");
    }
}

#[test]
fn a_stream_lichess_refuses_is_not_asked_for_again() {
    let lichess = FakeLichess::default();
    lichess.answer(EVENTS, [Answer::text(403, r#"{"error":"Missing scope"}"#)]);
    let service = start(&lichess);
    service.send(Request::Listen(true));
    let refused = Event::Problem(Failure::Refused("Missing scope".into()));
    wait(&service, |e| *e == refused);
    drop(service);
    until("the end of the threads", || {
        lichess.is_left_alone().then_some(())
    });
    assert_eq!(lichess.times("/api/stream/event").len(), 1);
}

#[test]
fn a_message_that_cannot_be_read_is_skipped() {
    let lichess = FakeLichess::default();
    lichess.answer(
        EVENTS,
        [Answer::Silent(format!("<html>\n{{\"type\":\n{START}\n"))],
    );
    lichess.answer(
        GAME,
        [Answer::Silent(format!(
            "{FULL}\n{{\"type\":\"gameState\",\"moves\":7}}\n{STATE}\n{OVER}\n"
        ))],
    );
    let service = start(&lichess);
    service.send(Request::Listen(true));
    let seen = wait(&service, is_closed);
    let messages = seen.iter().filter(|e| matches!(e, Event::Game { .. }));
    assert_eq!(messages.count(), 3);
}

/// After a 429, the move waits as long as Lichess asks, and nothing else is sent meanwhile: the
/// game's stream, silent in between, is not opened again either.
#[test]
fn a_move_waits_out_the_limit_lichess_sets() {
    let lichess = FakeLichess::default();
    lichess.answer(MOVE, [Answer::limited(Some("120")), Answer::text(200, OK)]);
    let service = in_a_game(&lichess);
    service.send(play());
    let sent = until("the move again", || {
        Some(lichess.times("/move/e7e5")).filter(|t| t.len() == 2)
    });
    let limit = Duration::from_secs(120);
    assert!(sent[1] >= sent[0] + limit, "{sent:?}");
    let meanwhile = lichess
        .asked()
        .into_iter()
        .filter(|a| a.at > sent[0] && a.at < sent[0] + limit)
        .count();
    assert_eq!(meanwhile, 0);
    assert_eq!(problems_until_signed_out(&service), []);
}

#[test]
fn a_move_the_network_lost_is_sent_again() {
    let lichess = FakeLichess::default();
    lichess.answer(
        MOVE,
        [
            Answer::Fails(ErrorKind::ConnectionReset),
            Answer::Fails(ErrorKind::TimedOut),
            Answer::text(502, "<html>"),
            // The first try had reached Lichess after all: no news for the player.
            Answer::text(400, r#"{"error":"Not your turn, or game already over"}"#),
        ],
    );
    let service = in_a_game(&lichess);
    service.send(play());
    let sent = until("the fourth try", || {
        Some(lichess.times("/move/e7e5")).filter(|t| t.len() == 4)
    });
    for (pair, least) in sent.windows(2).zip([1, 2, 4]) {
        assert!(pair[1] >= pair[0] + Duration::from_secs(least), "{sent:?}");
    }
    assert_eq!(problems_until_signed_out(&service), []);
}

#[test]
fn a_move_is_given_up_after_the_last_try() {
    let lichess = FakeLichess::default();
    lichess.answer(MOVE, [Answer::Fails(ErrorKind::ConnectionReset)]);
    let service = in_a_game(&lichess);
    service.send(play());
    wait(&service, |e| *e == Event::Problem(Failure::Unreachable));
    assert_eq!(lichess.times("/move/e7e5").len(), 6);
}

#[test]
fn a_move_lichess_refuses_is_not_sent_again() {
    let lichess = FakeLichess::default();
    lichess.answer(MOVE, [Answer::text(400, r#"{"error":"Not your turn"}"#)]);
    let service = in_a_game(&lichess);
    service.send(play());
    let refused = Event::Problem(Failure::Refused("Not your turn".into()));
    wait(&service, |e| *e == refused);
    assert_eq!(lichess.times("/move/e7e5").len(), 1);
}

/// What the player did after the move waits for it.
#[test]
fn a_resignation_does_not_overtake_a_move() {
    let lichess = FakeLichess::default();
    lichess.answer(MOVE, [Answer::limited(None), Answer::text(200, OK)]);
    lichess.answer(
        "Post https://lichess.org/api/board/game/g1/resign",
        [Answer::text(200, OK)],
    );
    let service = in_a_game(&lichess);
    service.send(play());
    service.send(Request::Resign("g1".into()));
    let resigned = until("the resignation", || {
        lichess.times("/resign").first().copied()
    });
    let sent = lichess.times("/move/e7e5");
    assert!(
        sent.len() == 2 && sent[1] <= resigned,
        "{sent:?} {resigned:?}"
    );
}

/// The player asked for a game: told at once why there is none, and for how long.
#[test]
fn a_limit_in_the_lobby_is_told_and_not_retried() {
    let lichess = FakeLichess::default();
    lichess.answer(AI, [Answer::limited(Some("300"))]);
    lichess.answer(EVENTS, [Answer::Silent(String::new())]);
    let service = start(&lichess);
    service.send(Request::ChallengeAi(AiChallenge {
        level: 1,
        minutes: 10,
        increment: 0,
        color: board::ColorWish::White,
    }));
    let limited = Failure::Limited(Duration::from_secs(300));
    wait(&service, |e| *e == Event::Problem(limited.clone()));
    assert!(limited.text(Language::En).contains('5'), "in minutes");
    drop(service);
    until("the end of the threads", || {
        lichess.is_left_alone().then_some(())
    });
    assert_eq!(lichess.times("/api/challenge/ai").len(), 1);
}

/// The streams are open and silent when the screen's side goes: every thread ends.
#[test]
fn no_thread_is_left_behind() {
    let lichess = FakeLichess::default();
    lichess.answer(
        "Post https://lichess.org/api/board/seek",
        [Answer::Silent(String::new())],
    );
    lichess.answer(EVENTS, [Answer::Silent(String::new())]);
    let service = start(&lichess);
    service.send(Request::Seek(Seek {
        minutes: 10,
        increment: 0,
        rated: false,
    }));
    wait(&service, |e| *e == Event::Seeking(true));
    drop(service);
    until("the end of the threads", || {
        lichess.is_left_alone().then_some(())
    });
}

#[test]
fn shows_and_accepts_a_challenge_from_a_friend() {
    let lichess = FakeLichess::default();
    lichess.answer(EVENTS, [Answer::Silent(format!("{CHALLENGE}\n"))]);
    lichess.answer(
        "Post https://lichess.org/api/challenge/c1/accept",
        [Answer::text(200, OK)],
    );
    let service = start(&lichess);
    service.send(Request::Listen(true));
    let seen = wait(&service, |e| matches!(e, Event::Challenge(_)));
    let Some(Event::Challenge(challenge)) = seen.last() else {
        panic!("challenge")
    };
    assert_eq!(challenge.challenger.name, "Friend");
    service.send(Request::AcceptChallenge("c1".into()));
    wait(&service, |e| *e == Event::ChallengeGone("c1".into()));
    assert_eq!(lichess.times("/api/challenge/c1/accept").len(), 1);
}

#[test]
fn follows_a_game_from_the_event_stream_and_plays() {
    let lichess = FakeLichess::default();
    lichess.answer(EVENTS, [Answer::Silent(format!("\n{START}\n"))]);
    lichess.answer(
        GAME,
        [Answer::Silent(format!("{FULL}\n\n{STATE}\n{OVER}\n"))],
    );
    lichess.answer(MOVE, [Answer::text(200, OK)]);
    lichess.answer(
        "Post https://lichess.org/api/board/game/g1/resign",
        [Answer::text(401, r#"{"error":"No such token"}"#)],
    );
    let service = start(&lichess);
    service.send(Request::Listen(true));
    let seen = wait(&service, is_closed);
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

    service.send(play());
    // A refused token signs out.
    service.send(Request::Resign("g1".into()));
    wait(&service, |e| *e == Event::Account(Account::SignedOut));
    let authorized = ("Authorization".into(), "Bearer lio_saved".into());
    assert!(
        lichess
            .asked()
            .iter()
            .any(|a| a.url.ends_with("/move/e7e5") && a.headers.contains(&authorized))
    );
}

/// The sign-in's network: this computer.
struct Here;

impl LocalNetwork for Here {
    fn local_ip(&self) -> Option<IpAddr> {
        Some(Ipv4Addr::LOCALHOST.into())
    }

    fn connect(&self, _: &str, _: u16, _: Duration) -> std::io::Result<Box<dyn Connection>> {
        Err(ErrorKind::NotConnected.into())
    }

    fn browse(&self, _: &str, _: Duration) -> Vec<Found> {
        Vec::new()
    }
}

/// Secrets that keep nothing.
struct Full;

impl Secrets for Full {
    fn get(&self, _: &str) -> Option<String> {
        None
    }
    fn set(&mut self, _: &str, _: &str) -> std::io::Result<()> {
        Err(ErrorKind::StorageFull.into())
    }
    fn remove(&mut self, _: &str) -> std::io::Result<()> {
        Ok(())
    }
}

/// Lichess grants the token, which the device cannot keep: the player is not signed in, and is
/// told so.
#[test]
fn a_sign_in_that_cannot_be_kept_is_told() {
    let lichess = FakeLichess::new(&[
        (
            "Post https://lichess.org/api/token",
            200,
            r#"{"token_type":"Bearer","access_token":"lio_new","expires_in":31536000}"#,
        ),
        (ACCOUNT, 200, r#"{"id":"me","username":"Me"}"#),
    ]);
    let http = Arc::new(lichess.clone());
    let service = Service::start_on(
        Arc::new(StdThreads),
        http.clone(),
        http,
        Box::new(Full),
        0,
        Some(Arc::new(Here)),
    )
    .expect("a thread");
    service.send(Request::SignIn(Language::En));
    let seen = wait(&service, |e| {
        matches!(e, Event::Account(Account::Waiting { .. }))
    });
    let Some(Event::Account(Account::Waiting { address, .. })) = seen.last() else {
        panic!("the page's address")
    };
    let page = address.strip_prefix("http://").expect("a page");
    let (to, code) = page.split_once('/').expect("a code");
    let to = to.parse().expect("an address");
    let answer = get(to, &format!("/{code}"));
    let location = header(&answer, "Location").expect("Lichess's page");
    let state = location.split('&').find_map(|p| p.strip_prefix("state="));
    let state = state.expect("a state");
    get(to, &format!("/callback?code=granted&state={state}"));
    wait(&service, |e| {
        matches!(e, Event::Account(Account::Failed(Failure::NotKept(_))))
    });
}

#[test]
fn a_failed_seek_says_why() {
    let lichess = FakeLichess::default();
    lichess.answer(EVENTS, [Answer::Silent(String::new())]);
    lichess.answer(
        "Post https://lichess.org/api/board/seek",
        [Answer::text(400, r#"{"error":"Invalid time control"}"#)],
    );
    let service = start(&lichess);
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

/// Without room for its thread, the service is none, and an analysis is answered with nothing: the
/// screen does not wait for it.
#[test]
fn without_room_for_its_thread_nothing_is_waited_for() {
    let lichess = FakeLichess::new(&[]);
    let start = |full: &'static [ThreadClass]| {
        let http = Arc::new(lichess.clone());
        let secrets = Box::new(MemorySecrets::default());
        Service::start_on(
            Arc::new(NoRoomFor(full)),
            http.clone(),
            http,
            secrets,
            0,
            None,
        )
    };
    assert!(start(&[ThreadClass::Lichess]).is_err());
    let service = start(&[ThreadClass::LichessAnalysis]).expect("its own thread");
    let ask = crate::analysis::Ask {
        fen: "8/8/8/8/8/4k3/8/4K2R w K - 0 1".into(),
        tablebase: true,
        explorer: None,
    };
    service.send(Request::Analyse { id: 7, ask });
    let seen = wait(&service, |e| matches!(e, Event::Analysis { .. }));
    let nothing = crate::analysis::Help::default();
    assert!(
        matches!(seen.last(), Some(Event::Analysis { id: 7, help }) if *help == nothing),
        "{seen:?}"
    );
}
