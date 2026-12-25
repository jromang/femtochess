//! A bridge visited by boards, over this computer's own network.

use std::io::{BufRead, BufReader, Write};
use std::net::{Shutdown, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::mpsc::Receiver;

use femtochess_engines::StopFlag;
use femtochess_remote::client::{Board, Paired, RemoteEngine, RemoteError, pair};
use femtochess_remote::secret::Token;
use femtochess_remote::server::NOT_PAIRED;

use super::*;
use crate::config::load;

/// Long enough for a slow computer: nothing waits for it when all goes well.
const PATIENCE: Duration = Duration::from_secs(20);

/// A bridge whose engine is a script that knows the start of UCI.
struct Stage {
    bridge: Arc<Bridge>,
    folder: PathBuf,
    /// A word at each change of what the window shows.
    changes: Receiver<()>,
}

impl Drop for Stage {
    fn drop(&mut self) {
        // A folder left behind in the temporary one harms nobody.
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

const ENGINE: &str = r#"
while read -r line; do
  case "$line" in
    uci) echo "id name Script"; echo uciok ;;
    isready) echo readyok ;;
    quit) exit ;;
  esac
done
"#;

impl Stage {
    fn new(name: &str, boards: &[(&str, PairedBoard)]) -> Stage {
        let folder =
            std::env::temp_dir().join(format!("femtochess-stage-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&folder).expect("a folder");
        let config = Config {
            name: "Study PC".into(),
            port: Some(0),
            engine: Some(EngineConfig {
                command: "sh".into(),
                args: vec!["-c".into(), ENGINE.into()],
                ..EngineConfig::default()
            }),
            boards: boards
                .iter()
                .map(|(id, board)| ((*id).to_string(), board.clone()))
                .collect(),
            ..Config::default()
        };
        let path = folder.join("bridge.toml");
        let bridge = Bridge::start(config, path, Owner::Window, Reach::Here).expect("started");
        let (change, changes) = mpsc::channel();
        bridge.on_change(Box::new(move || {
            let _ = change.send(());
        }));
        Stage {
            bridge,
            folder,
            changes,
        }
    }

    fn path(&self) -> PathBuf {
        self.folder.join("bridge.toml")
    }

    fn visit(&self) -> TcpStream {
        let port = self.bridge.state().port;
        TcpStream::connect(("127.0.0.1", port)).expect("the bridge")
    }

    /// Waits until the bridge's state is as `wanted`.
    fn until<T>(&self, mut wanted: impl FnMut(&Bridge) -> Option<T>) -> T {
        loop {
            if let Some(found) = wanted(&self.bridge) {
                return found;
            }
            self.changes.recv_timeout(PATIENCE).expect("a change");
        }
    }

    /// The questions on the owner's screen: their numbers and codes.
    fn questions(&self, count: usize) -> Vec<(u64, String)> {
        self.until(|bridge| {
            let state = bridge.state();
            (state.asking.len() == count).then(|| {
                state
                    .asking
                    .iter()
                    .map(|a| (a.id, a.code.clone()))
                    .collect()
            })
        })
    }

    /// `board` pairs on a thread of its own; the code it shows, then what became of it.
    fn asks(
        &self,
        board: Board,
    ) -> (
        Receiver<String>,
        std::thread::JoinHandle<Result<Paired, RemoteError>>,
    ) {
        let stream = self.visit();
        let (show, shown) = mpsc::channel();
        let pairing = std::thread::spawn(move || {
            pair(
                Box::new(stream),
                &board,
                &mut |code| {
                    let _ = show.send(code.to_string());
                },
                &StopFlag::new(),
            )
        });
        (shown, pairing)
    }
}

fn board(id: &str) -> Board {
    Board {
        id: id.into(),
        name: format!("FemtoChess-{id}"),
    }
}

fn token() -> Token {
    Token::from_text(&"5a".repeat(32)).expect("a token")
}

fn kept(path: &Path, id: &str) -> Option<Token> {
    load(path)
        .expect("the configuration")
        .boards
        .get(id)?
        .token()
}

/// The whole story: the same code on both screens, the owner accepts, both keep the same token,
/// and the board comes back to the engine.
#[test]
fn a_board_pairs_and_comes_back() {
    let stage = Stage::new("pairs", &[]);
    let (shown, pairing) = stage.asks(board("a1"));
    let (id, code) = stage.questions(1).remove(0);
    assert_eq!(shown.recv_timeout(PATIENCE).expect("a code"), code);
    stage.bridge.answer(id, true);
    let paired = pairing.join().expect("ended").expect("accepted");
    assert_eq!(kept(&stage.path(), "a1").as_ref(), Some(&paired.token));

    let engine = RemoteEngine::connect(Box::new(stage.visit()), &board("a1"), &paired.token)
        .expect("admitted");
    assert_eq!(engine.computer(), "Study PC");
    assert!(stage.bridge.visitors.boards().contains("a1"));
}

#[test]
fn the_owner_refuses_one_board_and_accepts_another() {
    let stage = Stage::new("refuses", &[]);
    let (_, first) = stage.asks(board("a1"));
    let refused = stage.questions(1).remove(0).0;
    let (_, second) = stage.asks(board("a2"));
    let accepted = stage.questions(2).remove(1).0;
    stage.bridge.answer(accepted, true);
    stage.bridge.answer(refused, false);
    assert!(matches!(
        first.join().expect("ended"),
        Err(RemoteError::Refused(why)) if why == server::NOT_ACCEPTED
    ));
    second.join().expect("ended").expect("accepted");
    assert_eq!(kept(&stage.path(), "a1"), None);
    assert!(kept(&stage.path(), "a2").is_some());
}

/// Strangers fill neither the owner's screen nor the bridge.
#[test]
fn one_question_too_many_is_refused() {
    let stage = Stage::new("questions", &[]);
    let waiting: Vec<_> = (0..QUESTIONS)
        .map(|n| {
            let asks = stage.asks(board(&format!("a{n}")));
            stage.questions(n + 1);
            asks
        })
        .collect();
    let (_, extra) = stage.asks(board("extra"));
    assert!(matches!(
        extra.join().expect("ended"),
        Err(RemoteError::Refused(why)) if why == BUSY
    ));
    for (id, _) in stage.questions(QUESTIONS) {
        stage.bridge.answer(id, false);
    }
    for (_, pairing) in waiting {
        assert!(pairing.join().expect("ended").is_err());
    }
}

/// Beyond the cap a connection is refused, and a paired board finds its place all the same once
/// one is free.
#[test]
fn connections_beyond_the_cap_are_refused() {
    let stage = Stage::new("cap", &[("a1", PairedBoard::new("Mine", &token()))]);
    // Strangers who say nothing. The greeting tells that each has its place.
    let mut silent = Vec::new();
    let refused = loop {
        let stream = stage.visit();
        let mut line = String::new();
        let mut reader = BufReader::new(stream);
        reader.read_line(&mut line).expect("a word");
        if line.starts_with("refused") {
            break line;
        }
        silent.push(reader);
        assert!(silent.len() < 32, "no cap");
    };
    assert_eq!(refused.trim(), "refused busy");
    let full = RemoteEngine::connect(Box::new(stage.visit()), &board("a1"), &token());
    assert!(matches!(full, Err(RemoteError::Refused(why)) if why == BUSY));
    let leaving = silent.pop().expect("a stranger").into_inner();
    leaving.shutdown(Shutdown::Both).expect("gone");
    let engine = stage.until(|_| {
        match RemoteEngine::connect(Box::new(stage.visit()), &board("a1"), &token()) {
            Err(RemoteError::Refused(why)) if why == BUSY => None,
            other => Some(other),
        }
    });
    engine.expect("admitted");
}

#[test]
fn a_board_without_the_token_is_refused() {
    let stage = Stage::new("token", &[("a1", PairedBoard::new("Mine", &token()))]);
    let other = Token::from_text(&"00".repeat(32)).expect("a token");
    for (id, token) in [("a1", &other), ("a2", &token())] {
        let visit = RemoteEngine::connect(Box::new(stage.visit()), &board(id), token);
        assert!(matches!(visit, Err(RemoteError::Refused(why)) if why == NOT_PAIRED));
    }
}

/// Another computer that answers in the bridge's place, with its id: it heard everything the real
/// one says, but does not hold the token.
#[test]
fn a_bridge_that_does_not_know_the_token_is_refused_by_the_board() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("a port");
    let address = listener.local_addr().expect("an address");
    let impostor = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("a board");
        writeln!(stream, "femtochess-bridge {VERSION} b1 {}", "0".repeat(32)).expect("sent");
        let mut line = String::new();
        let mut reader = BufReader::new(stream.try_clone().expect("the same"));
        reader.read_line(&mut line).expect("a proof");
        // The board's own proof, sent back to it.
        let proof = line.trim().rsplit(' ').next().expect("a proof").to_string();
        writeln!(stream, "ok {proof} Study PC").expect("sent");
        line.clear();
        reader.read_line(&mut line).expect("closed");
        line
    });
    let stream = TcpStream::connect(address).expect("connected");
    let visit = RemoteEngine::connect(Box::new(stream), &board("a1"), &token());
    assert!(matches!(visit, Err(RemoteError::Impostor)));
    assert_eq!(
        impostor.join().expect("ended"),
        "",
        "nothing more was said to it"
    );
}

/// Paired in the protocol's first version, or a bridge of that version: said as such.
#[test]
fn the_first_version_must_pair_again() {
    let old = PairedBoard {
        name: "Mine".into(),
        secret: None,
    };
    let stage = Stage::new("old", &[("a1", old)]);
    assert_eq!(stage.bridge.outdated(), [("a1".into(), "Mine".into())]);
    let visit = RemoteEngine::connect(Box::new(stage.visit()), &board("a1"), &token());
    assert!(matches!(visit, Err(RemoteError::Refused(why)) if why == NOT_PAIRED));

    let listener = TcpListener::bind("127.0.0.1:0").expect("a port");
    let address = listener.local_addr().expect("an address");
    let first = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("a board");
        writeln!(stream, "femtochess-bridge 1 b1 00").expect("sent");
    });
    let stream = TcpStream::connect(address).expect("connected");
    let visit = pair(
        Box::new(stream),
        &board("a1"),
        &mut |_| {},
        &StopFlag::new(),
    );
    assert!(matches!(visit, Err(RemoteError::Version(1))));
    first.join().expect("ended");
}

/// Forgotten while it plays: its connection ends.
#[test]
fn a_board_forgotten_leaves() {
    let stage = Stage::new("forgets", &[("a1", PairedBoard::new("Mine", &token()))]);
    let _engine =
        RemoteEngine::connect(Box::new(stage.visit()), &board("a1"), &token()).expect("admitted");
    stage.bridge.forget("a1");
    stage.until(|bridge| bridge.visitors.boards().is_empty().then_some(()));
    assert_eq!(kept(&stage.path(), "a1"), None);
}
