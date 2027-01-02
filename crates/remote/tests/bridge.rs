//! A board and a bridge on this computer, the bridge serving a fake UCI engine: pairing,
//! playing, analysing, stopping, refusals, and the board's own engine when the computer fails.

use std::collections::HashMap;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use femtochess_engines::provisional::Provisional;
use femtochess_engines::uci::{info_line, parse_position};
use femtochess_engines::{Engine, EngineError, Limits, Line, SearchResult, StopFlag};
use femtochess_platform::{Connection, MemorySecrets, Secrets as _, ThreadClass};
use femtochess_remote::client::{Board, RemoteEngine, RemoteError, RemoteOrLocal, pair};
use femtochess_remote::secret::Token;
use femtochess_remote::server::{self, Admission, Answer, admit, prepare, relay};
use femtochess_remote::{LineReader, Refusal};
use femtochess_test_support::{NoRoomFor, StdThreads, warnings};
use shakmaty::{Chess, Position};

/// What the fake engine was told.
type Heard = Arc<Mutex<Vec<String>>>;

/// A UCI engine that plays the first legal moves: one per line of MultiPV, at once, or on
/// `stop` after `go infinite`.
fn fake_engine(heard: Heard) -> (std::io::PipeWriter, BufReader<std::io::PipeReader>) {
    let (commands, engine_in) = std::io::pipe().expect("a pipe");
    let (engine_out, mut answers) = {
        let (r, w) = std::io::pipe().expect("a pipe");
        (BufReader::new(r), w)
    };
    std::thread::spawn(move || {
        let (mut position, mut lines, mut searching) = (Chess::default(), 1, false);
        let mut answer = |text: String| writeln!(answers, "{text}").is_ok();
        for line in BufReader::new(commands).lines() {
            let Ok(line) = line else { break };
            heard.lock().expect("heard").push(line.clone());
            let words: Vec<&str> = line.split_whitespace().collect();
            let moves = position.legal_moves();
            let best = || {
                format!(
                    "bestmove {}",
                    shakmaty::uci::UciMove::from_standard(moves[0])
                )
            };
            let ok = match words.as_slice() {
                ["uci"] => answer("id name Fake".into()) && answer("uciok".into()),
                ["isready"] => answer("readyok".into()),
                ["setoption", "name", "MultiPV", "value", n] => {
                    lines = n.parse().unwrap_or(1);
                    true
                }
                ["position", rest @ ..] => {
                    position = parse_position(rest).map_or_default(|p| p.0);
                    true
                }
                ["go", rest @ ..] => {
                    for (i, &m) in moves.iter().take(lines).enumerate() {
                        let line = Line {
                            score: Some(femtochess_engines::Score::Centipawns(10 - i as i32)),
                            moves: vec![m],
                        };
                        answer(info_line(i + 1, 5, &line));
                    }
                    searching = rest.contains(&"infinite");
                    searching || answer(best())
                }
                ["stop"] if searching => {
                    searching = false;
                    answer(best())
                }
                ["quit"] => false,
                _ => true,
            };
            if !ok {
                break;
            }
        }
    });
    (engine_in, engine_out)
}

/// A bridge on a port of this computer: its paired boards' tokens, what its engine heard, and
/// whether its owner accepts pairings.
struct Bridge {
    port: u16,
    tokens: Arc<Mutex<HashMap<String, Token>>>,
    heard: Heard,
}

/// A bridge whose owner gives this answer to every board that asks.
fn bridge(answer: impl Fn() -> Answer + Send + Sync + 'static) -> Bridge {
    let answer = Arc::new(answer);
    let listener = TcpListener::bind("127.0.0.1:0").expect("a port");
    let port = listener.local_addr().expect("address").port();
    let tokens: Arc<Mutex<HashMap<String, Token>>> = Arc::default();
    let heard: Heard = Arc::default();
    let (kept, told) = (tokens.clone(), heard.clone());
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(stream) = stream else { break };
            let (tokens, heard, answer) = (kept.clone(), told.clone(), answer.clone());
            std::thread::spawn(move || {
                let mut reader = LineReader::default();
                let token_of = |board: &str| tokens.lock().expect("tokens").get(board).cloned();
                let mut accept = |asking: server::Asking<'_>| {
                    assert!(asking.name.starts_with("FemtoChess-") && asking.code.len() == 6);
                    let answer = answer();
                    if answer == Answer::Accepted {
                        let (board, token) = (asking.board.to_string(), asking.token.clone());
                        tokens.lock().expect("tokens").insert(board, token);
                    }
                    answer
                };
                let bridge = server::Bridge {
                    id: "b1d9e",
                    name: "Test PC",
                };
                let admitted = admit(&stream, &mut reader, bridge, &token_of, &mut accept);
                if let Ok(Admission::Admitted(_)) = admitted {
                    let (mut engine_in, mut engine_out) = fake_engine(heard);
                    prepare(
                        &mut engine_in,
                        &mut engine_out,
                        &[("Threads".into(), "4".into())],
                    )
                    .expect("ready");
                    let _ = relay(&stream, reader, &mut engine_in, engine_out);
                }
            });
        }
    });
    Bridge {
        port,
        tokens,
        heard,
    }
}

fn board() -> Board {
    Board {
        id: "a1b2c3".into(),
        name: "FemtoChess-1A2B".into(),
    }
}

/// A token no bridge gave.
fn guess() -> Token {
    Token::from_text(&"01".repeat(32)).expect("a token")
}

fn connection(port: u16) -> Box<dyn femtochess_platform::Connection> {
    Box::new(TcpStream::connect(("127.0.0.1", port)).expect("the bridge"))
}

#[test]
fn pair_then_play_and_analyse() {
    let bridge = bridge(|| Answer::Accepted);
    let paired = pair(
        connection(bridge.port),
        &board(),
        &mut |code| assert_eq!(code.len(), 6),
        &StopFlag::new(),
    )
    .expect("accepted");
    assert_eq!(paired.bridge, "b1d9e");
    assert_eq!(
        bridge.tokens.lock().expect("tokens").get("a1b2c3"),
        Some(&paired.token)
    );
    let mut engine =
        RemoteEngine::connect(connection(bridge.port), &board(), &paired.token).expect("in");
    assert_eq!((engine.name(), engine.computer()), ("Fake", "Test PC"));
    let start = Chess::default();
    let result = engine
        .go(&start, std::slice::from_ref(&start), &Limits::default())
        .expect("a move");
    assert!(start.is_legal(result.best));
    // Analysis: two lines, then an infinite one stopped.
    let mut seen = Vec::new();
    engine.analyze(
        &start,
        std::slice::from_ref(&start),
        &Limits::default(),
        2,
        &mut |a| seen.push(a),
    );
    assert_eq!(seen.last().expect("an analysis").lines.len(), 2);
    let stop = StopFlag::new();
    let limits = Limits {
        infinite: true,
        stop: stop.clone(),
        ..Limits::default()
    };
    let stopper = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(100));
        stop.stop();
    });
    assert!(
        engine
            .analyze(
                &start,
                std::slice::from_ref(&start),
                &limits,
                1,
                &mut |_| {}
            )
            .is_some()
    );
    stopper.join().expect("stopper");
    // The owner's options reached the engine; a board's options beyond its own did not.
    engine.set_option("Threads", "64");
    engine.set_option("MultiPV", "3");
    engine.go(&start, std::slice::from_ref(&start), &Limits::default());
    let heard = bridge.heard.lock().expect("heard").clone();
    let received = |command: &str| heard.iter().any(|line| line == command);
    assert!(received("setoption name Threads value 4"));
    assert!(!heard.iter().any(|l| l.contains("value 64")));
    assert!(received("setoption name MultiPV value 3"));
}

#[test]
fn strangers_are_refused() {
    let bridge = bridge(|| Answer::NotAccepted);
    let refused = pair(
        connection(bridge.port),
        &board(),
        &mut |code| assert_eq!(code.len(), 6),
        &StopFlag::new(),
    );
    assert!(matches!(
        refused,
        Err(RemoteError::Refused(Refusal::NotAccepted))
    ));
    let unknown = RemoteEngine::connect(connection(bridge.port), &board(), &guess());
    assert!(matches!(
        unknown,
        Err(RemoteError::Refused(Refusal::NotPaired))
    ));
}

/// The computer off: the board's own engine plays, and says why.
#[test]
fn the_boards_engine_takes_over() {
    let closed = TcpListener::bind("127.0.0.1:0").expect("a port");
    let port = closed.local_addr().expect("address").port();
    drop(closed);
    let connect = Box::new(move || {
        let conn = TcpStream::connect(("127.0.0.1", port)).map_err(RemoteError::Io)?;
        RemoteEngine::connect(Box::new(conn), &board(), &guess())
    });
    let mut engine = RemoteOrLocal::new(connect, Some(Box::new(Provisional::new(7))));
    let start = Chess::default();
    let result = engine
        .go(&start, std::slice::from_ref(&start), &Limits::default())
        .expect("the board's move");
    assert!(start.is_legal(result.best));
    assert!(!engine.is_remote());
    assert!(engine.trouble().is_some());
}

/// The computer off, and no engine on the board: a failure, which is no resignation. It is
/// logged once, however often the computer is asked.
#[test]
fn a_computer_out_of_reach_is_a_failure() {
    let connect = Box::new(|| {
        Err(RemoteError::Io(
            std::io::ErrorKind::ConnectionRefused.into(),
        ))
    });
    let mut engine = RemoteOrLocal::new(connect, None);
    let start = Chess::default();
    let (result, logged) = warnings(|| {
        engine.new_game();
        engine.go(&start, std::slice::from_ref(&start), &Limits::default())
    });
    assert!(result.is_none());
    assert_eq!(logged.len(), 1, "{logged:?}");
    let Some(EngineError::Unreachable(cause)) = engine.failure() else {
        panic!("out of reach")
    };
    assert!(matches!(
        cause.downcast_ref(),
        Some(RemoteError::Io(e)) if e.kind() == std::io::ErrorKind::ConnectionRefused
    ));
}

/// An engine that never can search.
struct Broken;

impl Engine for Broken {
    fn name(&self) -> &'static str {
        "Broken"
    }

    fn go(&mut self, _: &Chess, _: &[Chess], _: &Limits) -> Option<SearchResult> {
        None
    }

    fn failure(&self) -> Option<EngineError> {
        Some(EngineError::no_search("no thread"))
    }
}

/// The computer off, and the board's own engine failing: its failure, which is no resignation.
#[test]
fn the_boards_engine_failing_is_a_failure() {
    let connect = Box::new(|| {
        Err(RemoteError::Io(
            std::io::ErrorKind::ConnectionRefused.into(),
        ))
    });
    let mut engine = RemoteOrLocal::new(connect, Some(Box::new(Broken)));
    let start = Chess::default();
    let result = engine.go(&start, std::slice::from_ref(&start), &Limits::default());
    assert!(result.is_none());
    assert!(matches!(engine.failure(), Some(EngineError::NoSearch(_))));
}

/// A connection that the test can cut while the engine holds it.
struct Shared(Arc<TcpStream>);

impl Read for Shared {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.0.as_ref().read(buf)
    }
}

impl Write for Shared {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0.as_ref().write(buf)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.0.as_ref().flush()
    }
}

impl Connection for Shared {
    fn set_read_timeout(&self, timeout: Option<Duration>) -> io::Result<()> {
        self.0.set_read_timeout(timeout)
    }
}

/// The connection cut during a search: the engine says why it has no move.
#[test]
fn a_connection_cut_during_a_search_is_a_failure() {
    let bridge = bridge(|| Answer::Accepted);
    let paired = pair(
        connection(bridge.port),
        &board(),
        &mut |code| assert_eq!(code.len(), 6),
        &StopFlag::new(),
    )
    .expect("accepted");
    let conn = TcpStream::connect(("127.0.0.1", bridge.port)).expect("connected");
    let cut = Arc::new(conn);
    let conn = Box::new(Shared(Arc::clone(&cut)));
    let mut engine = RemoteEngine::connect(conn, &board(), &paired.token).expect("admitted");
    assert!(engine.failure().is_none());
    cut.shutdown(std::net::Shutdown::Both).expect("cut");
    let start = Chess::default();
    let result = engine.go(&start, std::slice::from_ref(&start), &Limits::default());
    assert!(result.is_none());
    assert!(engine.failure().is_some());
}

/// The computer on: its engine plays; when it goes, the board's takes over at once.
#[test]
fn the_computer_plays_while_it_is_there() {
    let bridge = bridge(|| Answer::Accepted);
    let paired = pair(
        connection(bridge.port),
        &board(),
        &mut |code| assert_eq!(code.len(), 6),
        &StopFlag::new(),
    )
    .expect("accepted");
    let port = bridge.port;
    let connect = Box::new(move || {
        let conn = TcpStream::connect(("127.0.0.1", port)).map_err(RemoteError::Io)?;
        RemoteEngine::connect(Box::new(conn), &board(), &paired.token)
    });
    let mut engine = RemoteOrLocal::new(connect, Some(Box::new(Provisional::new(7))));
    let start = Chess::default();
    assert!(
        engine
            .go(&start, std::slice::from_ref(&start), &Limits::default())
            .is_some()
    );
    assert!(engine.is_remote());
    assert_eq!(engine.name(), "Fake");
}

/// The network of the tests: the bridge on this computer, heard as a computer of the network.
struct Here(u16);

impl femtochess_platform::LocalNetwork for Here {
    fn connect(
        &self,
        host: &str,
        port: u16,
        _timeout: Duration,
    ) -> std::io::Result<Box<dyn femtochess_platform::Connection>> {
        Ok(Box::new(TcpStream::connect((host, port))?))
    }

    fn browse(&self, _service: &str, _wait: Duration) -> Vec<femtochess_platform::Found> {
        vec![femtochess_platform::Found {
            name: "Test PC".into(),
            host: "127.0.0.1".into(),
            port: self.0,
            txt: vec![
                ("id".into(), "b1d9e".into()),
                ("engine".into(), "Fake".into()),
            ],
        }]
    }
}

/// The board's errands: the computer found, paired with (its token kept), then its engine
/// reached by the connector.
#[test]
fn the_boards_errands() {
    use femtochess_remote::service::{Event, Pairing, Request, Service, connector, token_key};
    let bridge = bridge(|| Answer::Accepted);
    let network = Arc::new(Here(bridge.port));
    let kept = MemorySecrets::default();
    let service = Service::start(
        Arc::new(StdThreads),
        network.clone(),
        Box::new(kept.clone()),
    )
    .expect("a thread");
    let next = || loop {
        if let Some(event) = service.poll() {
            return event;
        }
        std::thread::sleep(Duration::from_millis(5));
    };
    service.send(Request::Find);
    let Event::Found(found) = next() else {
        panic!("the computers")
    };
    assert_eq!(
        (
            found[0].name.as_str(),
            found[0].engine.as_str(),
            found[0].pairing
        ),
        ("Test PC", "Fake", Pairing::None)
    );
    service.send(Request::Pair("b1d9e".into()));
    assert!(matches!(next(), Event::Code { code, .. } if code.len() == 6));
    assert_eq!(next(), Event::Paired("b1d9e".into()));
    let token = kept.get(&token_key("b1d9e")).expect("the token kept");
    let board = femtochess_remote::service::board(&mut kept.clone()).expect("the board");
    let mut engine = RemoteOrLocal::new(connector(network, board, "b1d9e".into(), token), None);
    let start = Chess::default();
    assert!(
        engine
            .go(&start, std::slice::from_ref(&start), &Limits::default())
            .is_some()
    );
    assert!(engine.is_remote());
    // Forgotten: no token any more.
    service.send(Request::Forget("b1d9e".into()));
    assert!(matches!(next(), Event::Found(f) if f[0].pairing == Pairing::None));
    assert!(kept.get(&token_key("b1d9e")).is_none());
}

/// Without room for its thread, a service is none, and a pairing says that it failed.
#[test]
fn without_room_for_its_thread_nothing_is_waited_for() {
    use femtochess_remote::service::{Event, NotPaired, Request, Service};
    let bridge = bridge(|| Answer::Accepted);
    let start = |full: &'static [ThreadClass]| {
        let network = Arc::new(Here(bridge.port));
        Service::start(
            Arc::new(NoRoomFor(full)),
            network,
            Box::new(MemorySecrets::default()),
        )
    };
    assert!(start(&[ThreadClass::Computers]).is_err());
    let service = start(&[ThreadClass::Pairing]).expect("its own thread");
    let next = || loop {
        if let Some(event) = service.poll() {
            return event;
        }
        std::thread::yield_now();
    };
    service.send(Request::Find);
    assert!(matches!(next(), Event::Found(_)));
    service.send(Request::Pair("b1d9e".into()));
    let failed = next();
    assert!(
        matches!(&failed, Event::NotPaired { id, why: NotPaired::NoAnswer } if id == "b1d9e"),
        "{failed:?}"
    );
}

/// A pairing that fails says why: the owner refuses, or answers too late; the board gives up; what
/// answers is not a bridge; the computer is off.
#[test]
fn a_pairing_that_fails_says_why() {
    use femtochess_remote::service::{Event, NotPaired, Request, Service};
    let next = |service: &Service| loop {
        if let Some(event) = service.poll() {
            return event;
        }
        std::thread::yield_now();
    };
    // Pairs with the computer at `port`, and gives up once the code shows if `cancel`.
    let why = |port: u16, cancel: bool| {
        let service = Service::start(
            Arc::new(StdThreads),
            Arc::new(Here(port)),
            Box::new(MemorySecrets::default()),
        )
        .expect("a thread");
        service.send(Request::Find);
        assert!(matches!(next(&service), Event::Found(_)));
        service.send(Request::Pair("b1d9e".into()));
        loop {
            match next(&service) {
                Event::Code { .. } if cancel => service.send(Request::CancelPairing),
                Event::Code { .. } => {}
                Event::NotPaired { why, .. } => return why,
                other => panic!("{other:?}"),
            }
        }
    };
    let refuses = bridge(|| Answer::NotAccepted);
    assert_eq!(why(refuses.port, false), NotPaired::Refused);
    let late = bridge(|| Answer::NotInTime);
    assert_eq!(why(late.port, false), NotPaired::NotInTime);
    let (hold, held) = std::sync::mpsc::channel::<()>();
    let held = Mutex::new(held);
    let waits = bridge(move || {
        let held = held.lock().expect("one board asks");
        held.recv().expect_err("nothing is sent");
        Answer::NotAccepted
    });
    assert_eq!(why(waits.port, true), NotPaired::Cancelled);
    drop(hold);

    let other = TcpListener::bind("127.0.0.1:0").expect("a port");
    let port = other.local_addr().expect("address").port();
    let server = std::thread::spawn(move || {
        let (mut board, _) = other.accept().expect("the board");
        board
            .write_all(b"HTTP/1.1 400 Bad Request\r\n")
            .expect("sent");
    });
    assert_eq!(why(port, false), NotPaired::NotABridge);
    server.join().expect("the server");
    // Its port is closed since.
    assert_eq!(why(port, false), NotPaired::NoAnswer);
    let busy = bridge(|| Answer::Busy);
    assert_eq!(why(busy.port, false), NotPaired::Busy);
}

/// Secrets that cannot be written, as on a board whose NVS is full.
struct ReadOnly;

impl femtochess_platform::Secrets for ReadOnly {
    fn get(&self, _key: &str) -> Option<String> {
        None
    }

    fn set(&mut self, _key: &str, _value: &str) -> std::io::Result<()> {
        Err(std::io::ErrorKind::StorageFull.into())
    }

    fn remove(&mut self, _key: &str) -> std::io::Result<()> {
        Ok(())
    }
}

/// Without its id, which it cannot keep, the board pairs with nobody: the player is told why.
#[test]
fn a_board_that_keeps_no_secret_does_not_pair() {
    use femtochess_remote::service::{Event, NotPaired, Request, Service};
    let bridge = bridge(|| Answer::Accepted);
    let network = Arc::new(Here(bridge.port));
    let service =
        Service::start(Arc::new(StdThreads), network, Box::new(ReadOnly)).expect("the service");
    service.send(Request::Pair("b1d9e".into()));
    let event = loop {
        if let Some(event) = service.poll() {
            break event;
        }
        std::thread::yield_now();
    };
    let why = NotPaired::NotKept;
    assert_eq!(
        event,
        Event::NotPaired {
            id: "b1d9e".into(),
            why
        }
    );
}
