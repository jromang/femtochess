//! The bridge's side: who may use the computer's engine ([`admit`]), and the engine itself,
//! a UCI program installed on the computer, passed on to the board ([`serve_program`]).

use std::io::{self, BufRead, BufReader, Write};
use std::net::{Shutdown, TcpStream};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use crate::{BOARD_OPTIONS, GREETING, LineReader, VERSION, is_word, proof, random_hex, same_proof};

/// A board answers the greeting within this.
const ANSWER: Duration = Duration::from_secs(10);
/// The engine starts within this.
const STARTING: Duration = Duration::from_secs(30);
/// The bridge's word when its owner did not accept a pairing.
pub const NOT_ACCEPTED: &str = "not accepted";

/// What became of a board's visit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Admission {
    /// A paired board, to be served: its id.
    Admitted(String),
    /// A board just paired, to be kept: its id, its name and its token. It comes back to play.
    Paired {
        board: String,
        name: String,
        token: String,
    },
    Refused,
}

/// A board's name as it can be shown: printable, and not too long.
pub fn printable(name: &str) -> String {
    name.chars().filter(|c| !c.is_control()).take(40).collect()
}

/// Greets the board on `stream` as the bridge `bridge` named `name`, and lets it in if it
/// proves it holds its token (`token_of` its id), or pairs with it if `accept`, given its name
/// and code, says so. What the board sent beyond its request is left in the reader.
pub fn admit(
    stream: &mut TcpStream,
    reader: &mut LineReader,
    bridge: &str,
    name: &str,
    token_of: &dyn Fn(&str) -> Option<String>,
    accept: &mut dyn FnMut(&str, &str) -> bool,
) -> io::Result<Admission> {
    let nonce = random_hex(16)?;
    stream.set_read_timeout(Some(Duration::from_millis(200)))?;
    writeln!(stream, "{GREETING} {VERSION} {bridge} {nonce}")?;
    let line = reader.wait_line(stream, ANSWER)?;
    let words: Vec<&str> = line.splitn(4, ' ').collect();
    match words.as_slice() {
        ["auth", board, given] if is_word(board) => match token_of(board) {
            Some(token) if same_proof(&proof(&token, &nonce, board), given) => {
                writeln!(stream, "ok {name}")?;
                Ok(Admission::Admitted(board.to_string()))
            }
            _ => {
                writeln!(stream, "refused not paired")?;
                Ok(Admission::Refused)
            }
        },
        ["pair", board, code, board_name]
            if is_word(board) && code.len() == 6 && code.bytes().all(|b| b.is_ascii_digit()) =>
        {
            let board_name = printable(board_name);
            if accept(&board_name, code) {
                let token = random_hex(32)?;
                writeln!(stream, "paired {token}")?;
                Ok(Admission::Paired {
                    board: board.to_string(),
                    name: board_name,
                    token,
                })
            } else {
                writeln!(stream, "refused {NOT_ACCEPTED}")?;
                Ok(Admission::Refused)
            }
        }
        _ => {
            writeln!(stream, "refused not understood")?;
            Ok(Admission::Refused)
        }
    }
}

/// The name of a `setoption` line's option.
fn option_name(line: &str) -> Option<String> {
    let words: Vec<&str> = line.split_whitespace().collect();
    let start = words.iter().position(|&w| w == "name")? + 1;
    let end = words
        .iter()
        .position(|&w| w == "value")
        .unwrap_or(words.len());
    (start < end).then(|| words[start..end].join(" "))
}

/// Whether a board's line goes on to the engine: UCI's commands, and only the options a board
/// may set (never one with a file's path, such as a log file).
pub fn allowed(line: &str) -> bool {
    match line.split_whitespace().next() {
        Some("uci" | "isready" | "ucinewgame" | "position" | "go" | "stop" | "ponderhit") => true,
        Some("setoption") => {
            option_name(line).is_some_and(|name| BOARD_OPTIONS.contains(&name.as_str()))
        }
        _ => false,
    }
}

/// A UCI engine of the computer, and the options its owner sets.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Program {
    pub command: String,
    pub args: Vec<String>,
    pub options: Vec<(String, String)>,
}

/// Readies an engine: `uci`, the owner's options, `isready`. Its name.
pub fn prepare(
    engine_in: &mut impl Write,
    engine_out: &mut impl BufRead,
    options: &[(String, String)],
) -> io::Result<String> {
    let started = Instant::now();
    let next_line = |engine_out: &mut dyn BufRead| -> io::Result<String> {
        if started.elapsed() > STARTING {
            return Err(io::ErrorKind::TimedOut.into());
        }
        let mut line = String::new();
        if engine_out.read_line(&mut line)? == 0 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        Ok(line.trim().to_string())
    };
    writeln!(engine_in, "uci")?;
    engine_in.flush()?;
    let mut name = String::from("Engine");
    loop {
        let line = next_line(engine_out)?;
        if let Some(given) = line.strip_prefix("id name ") {
            name = given.trim().to_string();
        }
        if line == "uciok" {
            break;
        }
    }
    for (option, value) in options {
        writeln!(engine_in, "setoption name {option} value {value}")?;
    }
    writeln!(engine_in, "isready")?;
    engine_in.flush()?;
    while next_line(engine_out)? != "readyok" {}
    Ok(name)
}

/// Passes the board's lines on to the engine, filtered, and the engine's back to the board, as
/// they come, until either side leaves.
pub fn relay(
    stream: TcpStream,
    mut reader: LineReader,
    engine_in: &mut impl Write,
    engine_out: impl BufRead + Send,
) -> io::Result<()> {
    let mut to_board = stream.try_clone()?;
    let closer = stream.try_clone()?;
    let mut from_board = stream;
    from_board.set_read_timeout(None)?;
    std::thread::scope(|scope| {
        scope.spawn(move || {
            for line in engine_out.lines() {
                let Ok(line) = line else { break };
                if writeln!(to_board, "{line}").is_err() {
                    break;
                }
            }
            // The engine is gone: the board's side ends too.
            let _ = closer.shutdown(Shutdown::Both);
        });
        loop {
            let line = match reader.read_line(&mut from_board) {
                Ok(Some(line)) => line,
                Ok(None) => continue,
                Err(_) => break,
            };
            if line.trim() == "quit" {
                break;
            }
            if allowed(&line)
                && writeln!(engine_in, "{line}")
                    .and_then(|()| engine_in.flush())
                    .is_err()
            {
                break;
            }
        }
        // The board is gone: the engine stops and leaves, which ends the other side.
        let _ = writeln!(engine_in, "stop");
        let _ = writeln!(engine_in, "quit");
        let _ = engine_in.flush();
        let _ = from_board.shutdown(Shutdown::Both);
    });
    Ok(())
}

/// Serves `program` to the admitted board on `stream`: a process of its own, readied with its
/// owner's options, stopped when the board leaves.
pub fn serve_program(program: &Program, stream: TcpStream, reader: LineReader) -> io::Result<()> {
    let mut child = Command::new(&program.command)
        .args(&program.args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let (Some(mut engine_in), Some(engine_out)) = (child.stdin.take(), child.stdout.take()) else {
        let _ = child.kill();
        return Err(io::Error::other("the engine's pipes"));
    };
    let mut engine_out = BufReader::new(engine_out);
    let served = prepare(&mut engine_in, &mut engine_out, &program.options)
        .and_then(|_| relay(stream, reader, &mut engine_in, engine_out));
    drop(engine_in);
    // It had a moment to quit; then it is made to.
    let deadline = Instant::now() + Duration::from_secs(2);
    while Instant::now() < deadline {
        if child.try_wait()?.is_some() {
            return served;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let _ = child.kill();
    let _ = child.wait();
    served
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_boards_options_pass() {
        assert!(allowed("go infinite"));
        assert!(allowed("position startpos moves e2e4"));
        assert!(allowed("setoption name MultiPV value 3"));
        assert!(!allowed(
            "setoption name Debug Log File value /home/me/.bashrc"
        ));
        assert!(!allowed("setoption name SyzygyPath value /"));
        assert!(!allowed("setoption name Threads value 64"));
        assert!(!allowed("debug on"));
        assert!(!allowed("register later"));
        assert_eq!(
            option_name("setoption name Skill Level value 3").as_deref(),
            Some("Skill Level")
        );
    }

    #[test]
    fn names_are_printable() {
        assert_eq!(printable("Board\u{1b}[2J one"), "Board[2J one");
        assert_eq!(printable(&"x".repeat(100)).len(), 40);
    }
}
