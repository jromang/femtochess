//! Three paired computers on loopback. Each connection uses the bridge's real admission
//! handshake. One can fail, or finish a previous search only after it receives stop.
use super::{Device, HANG, Setup, locked, silent_network};
use femtochess_core::shakmaty::{Chess, Position};
use femtochess_engines::{Line, Score, uci};
use femtochess_platform::{Connection, Found, LocalNetwork, Secrets, ThreadClass, Threads};
use femtochess_remote::{LineReader, secret::Token, server, service::token_key};
use femtochess_test_support::StdThreads;
use femtochess_ui_model::Command;
use std::io::{self, Write};
use std::net::{IpAddr, Ipv4Addr, TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const NAMES: [&str; 3] = ["Atlas", "Boreal", "Cedar"];

#[derive(Clone, Copy, Debug, Default)]
pub(crate) enum Behaviour {
    #[default]
    Ready,
    Lost,
    Late,
}

#[derive(Clone, Default)]
pub(crate) struct Bridges {
    second: Behaviour,
    commands: Arc<Mutex<Vec<String>>>,
}

fn token() -> Token {
    Token::from_text(&"ab".repeat(32)).expect("fixture token is 32 bytes")
}

impl Bridges {
    pub(crate) fn with_second(second: Behaviour) -> Self {
        Self {
            second,
            ..Self::default()
        }
    }

    pub(crate) fn play(&self, mut setup: Setup<'_>) -> Device {
        setup.capabilities.wifi = true;
        let mut network = silent_network();
        network.local = Arc::new(self.clone());
        setup.network = Some(network);
        for id in NAMES {
            setup
                .secrets
                .set(&token_key(id), &token().to_text())
                .expect("test secrets accept a pairing");
        }
        let mut device = setup.together(true).play();
        device.touch(Command::FindComputers);
        device.until_told(|d| d.ui().paired_computers().count() == NAMES.len());
        device
    }

    pub(crate) fn commands(&self) -> Vec<String> {
        locked(&self.commands).clone()
    }

    fn serve(&self, mut stream: TcpStream, id: &str) -> io::Result<()> {
        let mut reader = LineReader::default();
        let bridge = server::Bridge { id, name: id };
        let access = server::admit(
            &stream,
            &mut reader,
            bridge,
            &|_| Some(token()),
            &mut |_| server::Answer::NotAccepted,
        )?;
        if !matches!(access, server::Admission::Admitted(_)) {
            return Ok(());
        }
        let mut position = Chess::default();
        let behaviour = if id == NAMES[1] {
            self.second
        } else {
            Behaviour::Ready
        };
        loop {
            let line = reader.wait_line(&mut stream, HANG)?;
            locked(&self.commands).push(line.clone());
            let words: Vec<_> = line.split_ascii_whitespace().collect();
            match words.as_slice() {
                ["uci"] => writeln!(stream, "id name {id}\nuciok")?,
                ["isready"] => writeln!(stream, "readyok")?,
                ["position", rest @ ..] => {
                    position = uci::parse_position(rest)
                        .ok_or(io::ErrorKind::InvalidInput)?
                        .0;
                }
                ["go", ..] if matches!(behaviour, Behaviour::Lost) => return Ok(()),
                ["go", ..] if matches!(behaviour, Behaviour::Late) => {}
                ["go", ..] | ["stop"] => {
                    let mut moves = position.legal_moves();
                    if id == NAMES[0] {
                        moves.reverse();
                    }
                    let score = if id == NAMES[0] { -75 } else { 120 };
                    for (i, &mv) in moves.iter().take(3).enumerate() {
                        let line = Line {
                            score: Some(Score::Centipawns(score)),
                            moves: vec![mv],
                        };
                        writeln!(stream, "{}", uci::info_line(i + 1, 12, &line))?;
                    }
                    writeln!(
                        stream,
                        "{}",
                        uci::bestmove_line(moves.first().copied(), None)
                    )?;
                }
                ["quit"] => return Ok(()),
                _ => {}
            }
        }
    }
}

impl LocalNetwork for Bridges {
    fn local_ip(&self) -> Option<IpAddr> {
        Some(Ipv4Addr::LOCALHOST.into())
    }

    fn connect(
        &self,
        host: &str,
        _port: u16,
        _timeout: Duration,
    ) -> io::Result<Box<dyn Connection>> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        let client = TcpStream::connect(listener.local_addr()?)?;
        let (server, _) = listener.accept()?;
        let bridges = self.clone();
        let id = host.to_owned();
        StdThreads.spawn(
            ThreadClass::Computers,
            Box::new(move || {
                if let Err(error) = bridges.serve(server, &id) {
                    log::debug!("test bridge closed: {error}");
                }
            }),
        )?;
        Ok(Box::new(client))
    }

    fn browse(&self, _service: &str, _wait: Duration) -> Vec<Found> {
        NAMES
            .iter()
            .map(|&name| Found {
                name: name.into(),
                host: name.into(),
                port: femtochess_remote::PORT,
                txt: vec![
                    ("id".into(), name.into()),
                    ("engine".into(), format!("Engine {name}")),
                ],
            })
            .collect()
    }
}
