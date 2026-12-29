//! Drive the executable as a GUI would, with each player in its own process.
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use femtochess_engines::uci;
use shakmaty::{Chess, Position};

struct Player {
    child: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
}

impl Player {
    fn new(machine: &str) -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_femtochess-vintage"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("the UCI host starts");
        let input = child.stdin.take().expect("piped input");
        let output = BufReader::new(child.stdout.take().expect("piped output"));
        let mut player = Self {
            child,
            input,
            output,
        };
        player.send("uci");
        let mut machines = Vec::new();
        loop {
            let line = player.line();
            if line == "uciok" {
                break;
            }
            assert!(
                line.starts_with("id ") || line.starts_with("option name "),
                "{line}"
            );
            if line.starts_with("option name Machine ") {
                machines.extend(line.split(" var ").skip(1).map(str::to_owned));
            }
        }
        assert!(machines.iter().any(|name| name == machine));
        player.send(&format!("setoption name Machine value {machine}"));
        player.send("isready");
        assert_eq!(player.line(), "readyok");
        player
    }

    fn send(&mut self, line: &str) {
        writeln!(self.input, "{line}").expect("the process accepts input");
    }

    fn line(&mut self) -> String {
        let mut line = String::new();
        assert!(
            self.output.read_line(&mut line).expect("UCI response") > 0,
            "unexpected EOF"
        );
        line.trim().to_owned()
    }

    fn reply(&mut self) -> String {
        let line = self.line();
        let best = line
            .strip_prefix("bestmove ")
            .unwrap_or_else(|| panic!("{line}"));
        assert_ne!(best, "0000");
        best.to_owned()
    }

    fn rejected(&mut self, command: &str) {
        self.send(command);
        let reply = self.line();
        assert!(reply.starts_with("info string error "), "{reply}");
        if command.starts_with("go") {
            assert_eq!(self.line(), "bestmove 0000");
        }
    }

    fn quit(mut self) {
        self.send("quit");
        assert!(self.child.wait().expect("the process exits").success());
    }
}

#[test]
fn two_independent_processes_play_a_timed_line_and_restart() {
    let mut players = [Player::new("microchess"), Player::new("turochamp")];
    let mut moves = String::new();
    let mut position = Chess::default();
    for ply in 0..10 {
        let player = &mut players[ply % 2];
        player.send(&format!("position startpos moves{moves}"));
        player.send("go wtime 60000 btime 60000 winc 500 binc 500");
        let word = player.reply();
        let m = uci::read_move(&position, &word).expect("a legal reply");
        position.play_unchecked(m);
        moves.push(' ');
        moves.push_str(&word);
    }
    for mut player in players {
        player.send("ucinewgame");
        player.send("go movetime 60000");
        assert!(uci::read_move(&Chess::default(), &player.reply()).is_some());
        player.quit();
    }
}

#[test]
fn stop_finishes_once_and_the_next_search_uses_the_new_board() {
    let mut player = Player::new("microchess");
    player.send("go infinite");
    player.send("isready");
    assert_eq!(player.line(), "readyok");
    player.send("stop");
    let line = player.line();
    if line.starts_with("info string stopped ") {
        assert_eq!(player.line(), "bestmove 0000");
    } else {
        let word = line.strip_prefix("bestmove ").expect("a completed search");
        assert!(uci::read_move(&Chess::default(), word).is_some());
    }
    player.send("stop");
    player.send("ucinewgame");
    player.send("position startpos moves e2e4");
    player.send("go");
    let (position, _) = uci::parse_position(&["startpos", "moves", "e2e4"]).expect("1.e4");
    assert!(uci::read_move(&position, &player.reply()).is_some());
    player.quit();
}

#[test]
fn an_error_never_plays_a_stale_position_or_another_machine() {
    let mut player = Player::new("microchess");
    player.send("go");
    player.reply();
    player.rejected("position startpos moves a2a5");
    player.rejected("go");
    player.send("position fen 7k/8/8/8/8/8/1R6/K7 w - - 0 1");
    player.rejected("go");
    player.rejected("setoption name Machine value missing");
    player.send("setoption name Level value 0");
    player.send("position startpos");
    player.rejected("go");
    player.send("setoption name Machine value turochamp");
    player.send("position fen 7k/8/8/8/8/8/1R6/K7 w - - 0 1");
    player.rejected("go depth 4");
    player.send("go");
    player.reply();
    player.send("position startpos moves f2f3 e7e5 g2g4 d8h4");
    player.send("go");
    assert_eq!(player.line(), "info string game over");
    assert_eq!(player.line(), "bestmove 0000");
    player.quit();
}

#[test]
fn rejected_settings_persist_until_corrected_and_a_wall_deadline_stops_the_machine() {
    let mut player = Player::new("microchess");
    player.rejected("setoption name Speed value unsupported");
    player.send("setoption name Level value 1");
    player.rejected("go");
    player.send("setoption name Speed value real");
    player.send("setoption name Level value 10");
    player.rejected("go");
    player.send("setoption name Level value 3");
    player.send("position startpos moves a2a3");
    player.rejected("go movetime 1");
    player.send("setoption name Speed value fast");
    player.send("ucinewgame");
    player.send("position startpos");
    player.send("go");
    player.reply();
    player.quit();
}

#[test]
fn an_absent_or_damaged_set_is_an_error_not_a_resignation() {
    let dir = tempfile::Builder::new()
        .prefix("ROM folder ")
        .tempdir()
        .expect("temporary folder");
    let mut player = Player::new("mm4");
    player.send(&format!(
        "setoption  name ROMFolder  value  {}",
        dir.path().display()
    ));
    player.rejected("go");
    std::fs::write(dir.path().join("mm4.zip"), b"invalid").expect("a damaged archive");
    player.rejected("go");
    player.quit();
}

#[test]
#[ignore = "needs the mm4, mm5, rebel5 and avcc ROMs in FEMTOCHESS_ROMS"]
fn the_host_replays_the_vintage_golden_games_in_both_colours() {
    let games = include_str!("../../retro/tests/it/golden.tsv");
    for name in ["mm4", "mm5", "rebel5", "avcc"] {
        let mut player = Player::new(name);
        let row = games
            .lines()
            .find(|line| line.split('\t').next() == Some(name))
            .expect("recorded game");
        let fields: Vec<_> = row.split('\t').collect();
        player.send("setoption name Level value 1");
        for (colour, game) in [(1, fields[1]), (0, fields[2])] {
            player.send("ucinewgame");
            let mut moves = String::new();
            for (ply, word) in game.split_whitespace().enumerate() {
                if ply % 2 == colour {
                    player.send(&format!("position startpos moves{moves}"));
                    player.send("go");
                    assert_eq!(player.reply(), word, "{name} after {moves}");
                }
                moves.push(' ');
                moves.push_str(word);
            }
        }
        player.quit();
    }
}
