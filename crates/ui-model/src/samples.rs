//! Every screen, reached as a player and the services reach it: by commands, moves on the board
//! and news. What the model shows there is compared with a snapshot (`tests/snapshots.rs`), and
//! how it is drawn with a picture (`crates/ui/tests/screens.rs`). For the tests alone.

use std::io::Cursor;
use std::net::{IpAddr, Ipv4Addr};
use std::sync::Arc;
use std::time::Duration;

use femtochess_core::board::{Orientation, codes_from_board};
use femtochess_core::books::Books;
use femtochess_core::commands::Mode;
use femtochess_core::openings::Openings;
use femtochess_core::preferences::{ColorChoice, Opponent, Preferences, TutorLevel};
use femtochess_core::puzzle::Progress;
use femtochess_core::record::Record;
use femtochess_core::repertoire::{Source, Tree};
use femtochess_core::session::{Effect, Failure, Session, Settings};
use femtochess_core::shakmaty::uci::UciMove;
use femtochess_core::shakmaty::{Board, Chess, Color, Move, Position, Square};
use femtochess_engines::{Analysis, Line, Score};
use femtochess_i18n::Language;
use femtochess_lichess::analysis::Help;
use femtochess_lichess::service::{Account, Event};
use femtochess_platform::{Capabilities, Cause, Content, Recovery, TimeSource};
use femtochess_puzzles::{Builder, Puzzles};
use femtochess_remote::service::{Computer, Event as ComputerEvent, Pairing};
use femtochess_update::{Available, NewFile, NewFirmware, Offer, State as UpdateState, Version};
use femtochess_wifi::service::{Setup, State as WifiState};

use crate::games::{Entry, GamesNews, GamesRequest};
use crate::repertoire::{Opened, RepertoireNews, RepertoireRequest};
use crate::tutor::{Heard, Lines, News};
mod panels;
mod spoken;

use crate::{Command, Found, HostEffect, HostEvent, Ui, View, VintageTab, view};

/// 25 December 2026, 09:30 UTC.
const CHRISTMAS: u64 = 1_798_191_000;
/// The Ruy Lopez, up to White's fifth move.
const RUY_LOPEZ: &str = "e2e4 e7e5 g1f3 b8c6 f1b5 a7a6 b5a4 g8f6";

const GAME: &str = "[White \"Player\"]\n[Black \"Maia 1500\"]\n[Date \"2026.12.23\"]\n\
    [Opening \"Italian Game: Two Knights Defense\"]\n[Result \"0-1\"]\n\n\
    { A lesson. } 1. e4 e5 2. Nf3 Nc6 3. Bc4 $6 { Better: Bb5. } Nf6 0-1";

const ITALIAN: &str = "1. e4 e5 2. Nf3 Nc6 3. Bc4 Nf6 ( 3... Bc5 4. c3 ) \
    4. Ng5 { Attacks f7 a second time. } d5 5. exd5 Na5 6. Bb5+ *";

/// A device, its e-board and its player.
#[derive(Clone, Debug)]
pub struct Table {
    pub session: Session,
    pub ui: Ui,
    /// The time since the start: each step takes a second.
    pub now: Duration,
    opponent: &'static str,
    /// The engine's last search: its id and position.
    search: Option<(u64, Chess)>,
}

impl Table {
    /// The sample of this name, in `language`.
    pub fn sample(name: &str, language: Language) -> Option<Table> {
        let (_, scene) = all().find(|(sample, _)| *sample == name)?;
        Some(scene(language))
    }

    /// A device with everything, its card full, in `language`; nothing on the board yet.
    fn new(language: Language) -> Table {
        let prefs = Preferences {
            language: language.code().into(),
            time_zone: "Europe/Paris".into(),
            vintage: "supercon".into(),
            vintage_recent: vec!["supercon".into(), "rebel5".into()],
            vintage_favourites: vec!["amsterd".into()],
            ..Preferences::default()
        };
        let available = vec![Opponent::HumanLike, Opponent::Strong, Opponent::Vintage];
        let mut ui = Ui::new(prefs, available, 1);
        ui.found(Found::Vintages(
            [
                "amsterd",
                "mm4",
                "rebel5",
                "supercon",
                "turochamp",
                "microchess",
            ]
            .map(String::from)
            .to_vec(),
        ));
        ui.found(Found::Books(Books::from_ini(
            "[a-nobook.bin]\nlarge = No_book\n[c-semiopen.bin]\nlarge = Semi-open\n\
             [h-varied.bin]\nlarge = Varied\n",
        )));
        let names = "C20\tKing's Pawn Game\t1. e4 e5\n\
                     C50\tItalian Game\t1. e4 e5 2. Nf3 Nc6 3. Bc4\n\
                     C70\tRuy Lopez: Morphy Defense\t1. e4 e5 2. Nf3 Nc6 3. Bb5 a6 4. Ba4\n";
        ui.found(Found::Openings(Openings::from_tsv(names).0));
        ui.found(Found::Puzzles(Progress::new(ui.first_guess())));
        ui.found(Found::Maia(true));
        ui.set_time(Some(CHRISTMAS), Some(TimeSource::Network));
        ui.found(Found::Firmware("0.2.8".into()));
        ui.on_wifi(WifiState::Connected {
            ssid: "Home".into(),
            ip: IpAddr::V4(Ipv4Addr::new(192, 168, 1, 20)),
        });
        Table {
            session: Session::new(Settings::default()),
            ui,
            now: Duration::ZERO,
            opponent: "Maia 1500",
            search: None,
        }
    }

    /// As [`Table::new`], the pieces on their squares, the player White.
    fn set(language: Language) -> Table {
        let mut table = Table::new(language);
        table.show(&Board::new());
        table
    }

    fn step(&mut self) {
        self.now += Duration::from_secs(1);
    }

    /// The board shows `board` long enough to be believed.
    pub fn show(&mut self, board: &Board) -> Vec<Effect> {
        self.step();
        let codes = codes_from_board(board, Orientation::WhiteBottom);
        let mut effects = self.session.on_board(&codes, self.now);
        self.ui.on_board(&self.session);
        effects.extend(self.ui.puzzle_follow(&mut self.session, self.now).0);
        effects.extend(self.ui.opening_follow(&mut self.session, self.now).effects);
        self.ui.tutor_follow(&self.session, self.now);
        self.ask(&effects);
        effects
    }

    /// The engine's part of what was asked: the search it works on.
    fn ask(&mut self, effects: &[Effect]) {
        for effect in effects {
            match effect {
                Effect::Search { id, position, .. } => {
                    self.search = Some((*id, position.clone()));
                }
                // Most engines need no more than the position they search.
                Effect::TakeUp { id, .. } => {
                    let effects = self.session.on_game_taken_up(*id, self.now);
                    self.ask(&effects);
                }
                _ => {}
            }
        }
    }

    /// A game goes on after another machine took the opponent's place, and has to go through it:
    /// the request's id.
    fn another_machine(&mut self) -> u64 {
        self.moves("e2e4 e7e5");
        self.session.on_engine_replaced();
        self.step();
        let after = after(self.session.game().current(), "g1f3");
        let codes = codes_from_board(after.board(), Orientation::WhiteBottom);
        let effects = self.session.on_board(&codes, self.now);
        let id = effects.iter().find_map(|effect| match effect {
            Effect::TakeUp { id, .. } => Some(*id),
            _ => None,
        });
        id.expect("a game to take up")
    }

    /// The engine answers its last search with the `n`th legal move, modulo how many there are.
    pub fn answer_anything(&mut self, n: usize) {
        let Some((id, position)) = self.search.take() else {
            return;
        };
        let moves = position.legal_moves();
        if let Some(&reply) = moves.get(n % moves.len().max(1)) {
            self.step();
            self.session.on_engine_move(id, reply, self.now);
        }
    }

    /// The board shows the game's position after `uci`.
    fn play(&mut self, uci: &str) -> Vec<Effect> {
        let after = after(self.session.game().current(), uci);
        self.show(after.board())
    }

    /// The engine answers `uci`; its move is not on the board yet.
    fn answer(&mut self, effects: &[Effect], uci: &str) {
        let id = effects.iter().find_map(|effect| match effect {
            Effect::Search { id, .. } => Some(*id),
            _ => None,
        });
        let reply = legal(self.session.game().current(), uci);
        self.step();
        self.session
            .on_engine_move(id.expect("a search"), reply, self.now);
    }

    /// The player's moves and the engine's, each put on the board.
    fn moves(&mut self, line: &str) {
        let mut searching = Vec::new();
        for uci in line.split_whitespace() {
            if self.session.game().current().turn() == Color::White {
                searching = self.play(uci);
            } else {
                self.answer(&searching, uci);
                self.play(uci);
            }
        }
    }

    /// A command touched, the card answering: what is asked of the host, the session's part once
    /// the card has answered too.
    pub fn run(&mut self, command: Command) -> Vec<HostEffect> {
        self.step();
        let mut effects = self.tell(HostEvent::Command(command));
        let mut answers: Vec<HostEvent> = effects.iter().filter_map(card_answer).collect();
        while let Some(answer) = answers.pop() {
            for effect in self.tell(answer) {
                answers.extend(card_answer(&effect));
                if let HostEffect::Session(_) = effect {
                    effects.push(effect);
                }
            }
        }
        for effect in &effects {
            if let HostEffect::Session(effect) = effect {
                self.ask(std::slice::from_ref(effect));
            }
        }
        effects
    }

    /// The host tells the screens what happened.
    pub fn tell(&mut self, event: HostEvent) -> Vec<HostEffect> {
        self.ui.on(&mut self.session, event, self.now)
    }

    fn touch(&mut self, commands: impl IntoIterator<Item = Command>) {
        for command in commands {
            self.run(command);
        }
    }

    pub fn lichess(&mut self, event: Event) {
        self.step();
        self.ui.on_lichess(&mut self.session, event, self.now);
    }

    pub fn view(&self) -> View {
        view(&self.session, &self.ui, self.opponent, self.now)
    }
}

fn legal(position: &Chess, uci: &str) -> Move {
    let uci: UciMove = uci.parse().expect("UCI");
    uci.to_move(position).expect("legal")
}

fn after(position: &Chess, uci: &str) -> Chess {
    let mut after = position.clone();
    after.play_unchecked(legal(position, uci));
    after
}

/// Lines from `position`, each with its score for the side to move.
fn analysis(position: &Chess, depth: u32, lines: &[(i32, &str)]) -> Analysis {
    let lines = lines
        .iter()
        .map(|(score, moves)| {
            let mut position = position.clone();
            let moves = moves.split_whitespace().map(|uci| {
                let m = legal(&position, uci);
                position.play_unchecked(m);
                m
            });
            Line {
                moves: moves.collect(),
                score: Some(Score::Centipawns(*score)),
            }
        })
        .collect();
    Analysis { depth, lines }
}

/// Two of Lichess's puzzles.
fn puzzles() -> Puzzles<Cursor<Vec<u8>>> {
    let mut builder = Builder::new();
    for (id, fen, moves, rating, themes) in [
        (
            "01243",
            "r7/pp1Qp1B1/8/3kb3/4q3/8/PP3PP1/5K2 b - - 4 34",
            "e5d6 d7b7 d5e6 b7e4",
            1556,
            "deflection endgame fork skewer",
        ),
        (
            "0000H",
            "r4rk1/pp3ppp/8/2bqp2b/3N4/P2Bn2P/1PPN1P2/R1BQ1RK1 w - - 1 15",
            "d1h5 d5g2",
            916,
            "mateIn1 middlegame",
        ),
    ] {
        let themes = femtochess_puzzles::themes(themes.split(' '));
        builder.add(id, fen, moves, rating, themes).expect("added");
    }
    let mut bytes = Vec::new();
    builder.write("samples", &mut bytes).expect("written");
    Puzzles::open(Cursor::new(bytes)).expect("opened")
}

/// The card's answer, when this asks for one.
fn card_answer(effect: &HostEffect) -> Option<HostEvent> {
    Some(match effect.clone() {
        HostEffect::Games(request) => HostEvent::Games(card_games(request)),
        HostEffect::Repertoire(request) => HostEvent::Repertoire(card_repertoire(request)),
        HostEffect::PickPuzzle(request) => {
            HostEvent::Puzzle(puzzles().answer(request).expect("read"))
        }
        _ => return None,
    })
}

fn card_games(request: GamesRequest) -> GamesNews {
    let entry = |file: &str, several| Entry {
        file: file.into(),
        record: Record::read(GAME.as_bytes()).map(Arc::new),
        several,
    };
    match request {
        GamesRequest::Share(_) => GamesNews::Share(Ok(GAME.into())),
        GamesRequest::Files => GamesNews::Files {
            played: (0..7).map(|i| format!("games/{i}.pgn")).collect(),
            others: vec!["games/club.pgn".into()],
        },
        GamesRequest::Firsts(files) => GamesNews::Firsts(
            files
                .iter()
                .map(|file| entry(file, file.contains("club")))
                .collect(),
        ),
        GamesRequest::Of { file, count, .. } => GamesNews::Of {
            entries: (0..count).map(|_| entry(&file, false)).collect(),
            next: None,
        },
    }
}

fn card_repertoire(request: RepertoireRequest) -> RepertoireNews {
    match request {
        RepertoireRequest::Files => {
            RepertoireNews::Files(vec!["Italian Game.pgn".into(), "Najdorf [B90].pgn".into()])
        }
        RepertoireRequest::Open(source @ Source::File(_)) => {
            let tree = Tree::read(ITALIAN.as_bytes()).expect("a repertoire");
            RepertoireNews::Opened(source, Opened::File(Arc::new(tree)))
        }
        RepertoireRequest::Open(source) => RepertoireNews::Opened(source, Opened::Unreadable),
    }
}

fn release() -> Available {
    let version = |text: &str| Version::parse(text).expect("a version");
    let file = |item: &str, path: &str, size| NewFile {
        item: item.into(),
        path: path.into(),
        size,
    };
    Available {
        release: version("0.3.0"),
        firmware: Some(NewFirmware {
            sha256: "1".repeat(64),
            version: version("0.3.0"),
            size: 10_885_488,
        }),
        files: vec![
            file(
                "Maia-3 5M",
                "engines/maia3/maia3-5m-int8.safetensors",
                5_363_496,
            ),
            file("English voices", "voices/en-al.opus", 812_000),
        ],
        bytes: 17_060_984,
        removed: 1,
        offered: vec![Offer {
            id: "voice-nl".into(),
            title: "Dutch voices".into(),
            detail: "Christina, Dirk-Jan, Henri".into(),
            size: 2_400_000,
        }],
    }
}

/// Lichess's side of a game against its AI, the player Black.
pub fn lichess_game(moves: &str, status: &str, more: &str) -> Event {
    let state = format!(
        r#"{{"type":"gameState","moves":"{moves}","wtime":590000,"btime":600000,"winc":5000,"binc":5000,"status":"{status}"{more}}}"#
    );
    let message = if moves.is_empty() {
        format!(
            r#"{{"type":"gameFull","id":"g1","rated":false,"speed":"rapid","white":{{"aiLevel":2}},"black":{{"id":"tester","name":"Tester","rating":1700}},"initialFen":"startpos","clock":{{"initial":600000,"increment":5000}},"state":{state}}}"#
        )
    } else {
        state
    };
    Event::Game {
        id: "g1".into(),
        message: serde_json::from_str(&message).expect("a game's message"),
    }
}

fn signed_in(language: Language) -> Table {
    let mut table = Table::set(language);
    let user = "Tester".into();
    table.lichess(Event::Account(Account::SignedIn { user }));
    table.touch([Command::OpenLichess]);
    table
}

fn wifi_setup(phone: bool) -> WifiState {
    WifiState::SettingUp(Box::new(Setup {
        network: "FemtoChess-A1B2".into(),
        password: "48213977".into(),
        qr_text: "WIFI:T:WPA;S:FemtoChess-A1B2;P:48213977;;".into(),
        address: "http://192.168.4.1/".into(),
        phone,
        joining: None,
        failed: phone.then(|| {
            let why = femtochess_platform::WifiFailure::WrongPassword;
            ("Home".into(), why)
        }),
    }))
}

/// A sample's name and how to get there.
type Sample = (&'static str, fn(Language) -> Table);

fn at(language: Language, commands: impl IntoIterator<Item = Command>) -> Table {
    let mut table = Table::set(language);
    table.touch(commands);
    table
}

/// Home after a crash, `after` so many seconds.
fn crashed(language: Language, cause: Cause, content: Content, after: u64) -> Table {
    let mut table = Table::new(language);
    if content == Content::LeftOut {
        table.ui.set_capabilities(Capabilities {
            card: false,
            ..crate::device::everything()
        });
    }
    let recovery = Recovery {
        cause,
        reported: true,
        content,
    };
    table.tell(HostEvent::Recovered(Box::new(recovery)));
    table.now += Duration::from_secs(after);
    table
}

/// Gaia's analysis of the starting position, with what Lichess says of it.
fn analysing(language: Language, help: Help) -> Table {
    let mut t = at(language, [Command::Analyse]);
    t.show(&Board::new());
    let id = t.session.analysis_id().expect("an analysis");
    let start = t.session.game().current().clone();
    let seen = analysis(
        &start,
        18,
        &[
            (32, "e2e4 e7e5 g1f3 b8c6 f1b5"),
            (28, "d2d4 g8f6 c2c4 e7e6"),
            (15, "c2c4 e7e5 b1c3"),
        ],
    );
    t.ui.on_analysis(&t.session, id, seen);
    t.ui.on_lichess_help(&t.session, id, help);
    t
}

const HOME: [Sample; 11] = [
    ("home", Table::new),
    ("home-notice", |l| {
        let mut t = Table::new(l);
        t.ui.on_update(UpdateState::Available(Box::new(release())), t.now);
        t
    }),
    // The longest names, together: one file alone is the usual case.
    ("home-damaged", |l| {
        let mut t = Table::new(l);
        t.ui.kept_aside(&["config/settings.toml.bad".into()], t.now);
        t
    }),
    ("home-damaged-two", |l| {
        let mut t = Table::new(l);
        let copies = ["config/repertoires.toml.bad", "config/puzzles.toml.bad"];
        t.ui.kept_aside(&copies.map(String::from), t.now);
        t
    }),
    ("home-crash", |l| {
        let message = "index out of bounds: the len is 3 but the index is 7".into();
        crashed(l, Cause::Error(message), Content::Read, 0)
    }),
    ("home-crash-report", |l| {
        crashed(l, Cause::Unknown, Content::Read, 10)
    }),
    ("home-frozen", |l| {
        crashed(l, Cause::Frozen, Content::Read, 0)
    }),
    ("home-without-content", |l| {
        crashed(l, Cause::Unknown, Content::LeftOut, 0)
    }),
    ("set-up", |l| {
        let mut t = Table::new(l);
        t.touch([Command::SetUpPieces]);
        t
    }),
    ("rest", |l| {
        let mut t = Table::new(l);
        t.ui.found(Found::RestAfter(Some(Duration::from_secs(1))));
        t.now = Duration::from_mins(5);
        t.ui.rest(&t.session, t.now);
        t
    }),
    ("interrupted", |l| {
        let mut before = Table::set(l);
        before.moves("e2e4 e7e5 g1f3 b8c6");
        let kept = before.session.interrupted().expect("a game in progress");
        let mut t = Table::new(l);
        t.session.offer_interrupted(kept);
        t.show(&Board::new());
        t
    }),
];

const PLAY: [Sample; 18] = [
    ("new-game", |l| at(l, [Command::OpenNewGame])),
    ("new-game-pair", |l| {
        at(l, [Command::OpenNewGame, Command::TwoPlayers])
    }),
    ("new-game-gaia", |l| {
        at(
            l,
            [
                Command::OpenNewGame,
                Command::Opponent(Opponent::Strong),
                Command::Color(ColorChoice::Black),
            ],
        )
    }),
    ("new-game-vintage", |l| {
        at(
            l,
            [Command::OpenNewGame, Command::Opponent(Opponent::Vintage)],
        )
    }),
    ("vintage-picker", |l| {
        at(
            l,
            [
                Command::OpenNewGame,
                Command::Opponent(Opponent::Vintage),
                Command::OpenVintagePicker,
            ],
        )
    }),
    ("vintage-makers", |l| {
        at(
            l,
            [
                Command::OpenNewGame,
                Command::Opponent(Opponent::Vintage),
                Command::OpenVintagePicker,
                Command::VintageTab(VintageTab::Maker),
            ],
        )
    }),
    ("clock", |l| {
        at(l, [Command::OpenNewGame, Command::OpenClock])
    }),
    ("clock-custom", |l| {
        at(
            l,
            [
                Command::OpenNewGame,
                Command::OpenClock,
                Command::OpenCustom,
            ],
        )
    }),
    ("game-start", |l| {
        let mut t = Table::new(l);
        t.show(&Board::empty());
        t.touch([Command::SetUpPieces]);
        t.show(&Board::new());
        t
    }),
    ("game", |l| {
        let mut t = Table::set(l);
        t.moves(RUY_LOPEZ);
        t
    }),
    ("game-thinking", |l| {
        let mut t = Table::set(l);
        t.play("e2e4");
        t
    }),
    ("game-engine-lost", |l| {
        let mut t = Table::set(l);
        let effects = t.play("e2e4");
        let id = effects.iter().find_map(|effect| match effect {
            Effect::Search { id, .. } => Some(*id),
            _ => None,
        });
        let id = id.expect("a search");
        t.session.on_engine_failed(id, Failure::NoAnswer, t.now);
        t
    }),
    ("game-taking-up", |l| {
        let mut t = Table::set(l);
        let _ = t.another_machine();
        t
    }),
    ("game-not-taken-up", |l| {
        let mut t = Table::set(l);
        let id = t.another_machine();
        t.session.on_engine_failed(id, Failure::OtherGame, t.now);
        t
    }),
    ("engine-move", |l| {
        let mut t = Table::set(l);
        let effects = t.play("e2e4");
        t.answer(&effects, "c7c5");
        t
    }),
    ("fix-board", |l| {
        let mut t = Table::set(l);
        t.moves("e2e4 e7e5");
        let mut board = t.session.game().current().board().clone();
        let knight = board.remove_piece_at(Square::G1).expect("a knight");
        board.set_piece_at(Square::H4, knight);
        board.discard_piece_at(Square::A7);
        t.show(&board);
        t.now += Duration::from_secs(10);
        t.session.on_tick(t.now);
        t
    }),
    ("game-over", |l| {
        let mut t = Table::set(l);
        t.moves("f2f3 e7e5 g2g4 d8h4");
        t
    }),
    ("board-lost", |l| {
        let mut t = Table::set(l);
        t.moves("e2e4 e7e5");
        t.session.on_board_lost(t.now);
        t
    }),
];

const STUDY: [Sample; 17] = [
    ("tutor-verdict", |l| {
        let mut t = Table::new(l);
        t.touch([Command::SetTutor(TutorLevel::Players)]);
        t.show(&Board::new());
        t.moves(RUY_LOPEZ);
        let ply = t.session.game().ply_count();
        let ruy = t.session.game().current().clone();
        let judged = analysis(
            &ruy,
            12,
            &[
                (30, "e1g1 f8e7 f1e1"),
                (20, "b1c3 f8b4"),
                (-140, "a4c6 d7c6 f3e5"),
            ],
        );
        t.ui.tutor.hear(News {
            ply,
            position: ruy.clone(),
            heard: Heard::Lines(Lines::Many, judged),
        });
        t.play("a4c6");
        let taken = t.session.game().current().clone();
        let answer = analysis(&taken, 12, &[(260, "d7c6 e1g1 c8g4")]);
        t.ui.tutor.hear(News {
            ply: ply + 1,
            position: taken.clone(),
            heard: Heard::Lines(Lines::One, answer),
        });
        t.ui.tutor_follow(&t.session, t.now);
        t
    }),
    ("setup", |l| at(l, [Command::OpenSetup])),
    ("setup-wrong", |l| {
        let mut t = at(l, [Command::OpenSetup]);
        let mut board = Board::empty();
        board.set_piece_at(Square::E1, Color::White.king());
        board.set_piece_at(Square::E8, Color::Black.king());
        board.set_piece_at(Square::A8, Color::White.pawn());
        t.show(&board);
        t.touch([Command::StartFromSetup]);
        t
    }),
    ("analysis", |l| analysing(l, Help::default())),
    ("analysis-lichess", |l| {
        let explorer = r#"{"white":520,"draws":80,"black":400,"moves":[{"uci":"e2e4","san":"e4","white":320,"draws":50,"black":250},{"uci":"g1f3","san":"Nf3","white":100,"draws":15,"black":75}]}"#;
        analysing(
            l,
            Help {
                explorer: Some(serde_json::from_str(explorer).expect("an explorer's answer")),
                ..Help::default()
            },
        )
    }),
    ("analysis-cloud", |l| {
        let cloud =
            r#"{"depth":60,"pvs":[{"moves":"e2e4 e7e5 g1f3 b8c6 f1b5 a7a6 b5a4","cp":21}]}"#;
        analysing(
            l,
            Help {
                cloud: Some(serde_json::from_str(cloud).expect("a cloud evaluation")),
                ..Help::default()
            },
        )
    }),
    ("games", |l| at(l, [Command::OpenGames])),
    ("replay", |l| {
        at(l, [Command::OpenGames, Command::PickGame(0)])
    }),
    ("replay-stepped", |l| {
        at(
            l,
            [
                Command::OpenGames,
                Command::PickGame(0),
                Command::StepForward,
                Command::StepForward,
            ],
        )
    }),
    ("puzzles", |l| at(l, [Command::OpenPuzzles])),
    ("puzzles-themes", |l| {
        at(l, [Command::OpenPuzzles, Command::OpenThemes])
    }),
    ("puzzle", |l| {
        at(l, [Command::OpenPuzzles, Command::NextPuzzle])
    }),
    ("openings", |l| at(l, [Command::OpenOpenings])),
    ("openings-repertoires", |l| {
        at(l, [Command::OpenOpenings, Command::ChooseRepertoire])
    }),
    ("opening-line", |l| {
        at(
            l,
            [
                Command::OpenOpenings,
                Command::ChooseRepertoire,
                Command::PickRepertoire(0),
                Command::NextLine,
            ],
        )
    }),
    ("more", |l| {
        let mut t = Table::set(l);
        t.moves(RUY_LOPEZ);
        t.touch([Command::OpenMore]);
        t
    }),
    ("observe", |l| {
        let mut t = Table::set(l);
        t.touch([Command::SetMode(Mode::Observe)]);
        t.play("e2e4");
        t.play("e7e5");
        t
    }),
];

const ONLINE: [Sample; 9] = [
    ("lichess-sign-in", |l| {
        let mut t = Table::set(l);
        t.lichess(Event::Account(Account::SignedOut));
        t.touch([Command::OpenLichess]);
        t.lichess(Event::Account(Account::Waiting {
            qr_text: "HTTP://192.168.100.200:8645/K7QX2M".into(),
            address: "http://192.168.100.200:8645/K7QX2M".into(),
        }));
        t
    }),
    ("lichess-account", |l| {
        let mut t = signed_in(l);
        t.touch([Command::OpenLichessAccount]);
        t
    }),
    ("lichess-lobby", signed_in),
    ("lichess-ai", |l| {
        let mut t = signed_in(l);
        t.touch([Command::OpenAi]);
        t
    }),
    ("lichess-seeking", |l| {
        let mut t = signed_in(l);
        t.touch([Command::Seek(1)]);
        t
    }),
    ("lichess-challenge", |l| {
        let mut t = signed_in(l);
        let challenge = r#"{"id":"c1","challenger":{"id":"friend","name":"Friend","rating":1600},"destUser":{"id":"tester","name":"Tester"},"variant":{"key":"standard"},"rated":false,"speed":"rapid","timeControl":{"type":"clock","limit":600,"increment":5},"color":"white"}"#;
        let challenge = serde_json::from_str(challenge).expect("a challenge");
        t.lichess(Event::Challenge(challenge));
        t
    }),
    ("lichess-game", |l| {
        let mut t = signed_in(l);
        t.lichess(lichess_game("", "started", ""));
        t
    }),
    ("lichess-draw-offered", |l| {
        let mut t = signed_in(l);
        t.lichess(lichess_game("", "started", ""));
        t.lichess(lichess_game("e2e4", "started", r#","wdraw":true"#));
        let board = after(&Chess::default(), "e2e4").board().clone();
        t.show(&board);
        t
    }),
    ("phone-app", |l| {
        let mut t = Table::set(l);
        t.ui.phone_connected(&mut t.session, t.now);
        t.ui.phone_lights(vec![Square::E7, Square::E5]);
        t
    }),
];

fn profile_details(lang: Language) -> Table {
    let mut table = at(lang, [Command::OpenSettings, Command::OpenProfiles]);
    let mut draft = table.ui.current_profile();
    draft.name = "B90".into();
    table.tell(HostEvent::Profiles(crate::ProfileNews::Kept(vec![draft])));
    table.run(Command::Profile(crate::ProfileTouch::Open(0)));
    table
}

const SETTINGS: [Sample; 23] = [
    ("settings", |l| at(l, [Command::OpenSettings])),
    ("languages", |l| {
        at(l, [Command::OpenSettings, Command::OpenLanguages])
    }),
    ("sound", |l| {
        at(l, [Command::OpenSettings, Command::OpenSoundSettings])
    }),
    ("books", |l| {
        at(l, [Command::OpenSettings, Command::OpenBooks])
    }),
    ("profile-details", profile_details),
    ("profile-edit", |l| {
        let mut table = profile_details(l);
        table.run(Command::Profile(crate::ProfileTouch::Edit));
        table
    }),
    ("profile-name", |l| {
        at(
            l,
            [
                Command::OpenSettings,
                Command::OpenProfiles,
                Command::Profile(crate::ProfileTouch::New),
                Command::Profile(crate::ProfileTouch::Key(0)),
            ],
        )
    }),
    ("profiles", |l| {
        at(l, [Command::OpenSettings, Command::OpenProfiles])
    }),
    ("tutor", |l| {
        at(l, [Command::OpenSettings, Command::OpenTutor])
    }),
    ("wifi", |l| {
        at(l, [Command::OpenSettings, Command::OpenWifi])
    }),
    ("wifi-setup", |l| {
        let mut t = at(l, [Command::OpenSettings, Command::OpenWifi]);
        t.ui.on_wifi(wifi_setup(false));
        t
    }),
    ("wifi-failed", |l| {
        let mut t = at(l, [Command::OpenSettings, Command::OpenWifi]);
        t.ui.on_wifi(wifi_setup(true));
        t
    }),
    ("web", |l| {
        let mut t = at(l, [Command::OpenSettings, Command::OpenWeb]);
        t.ui.web_status(Some("http://192.168.1.20:8647/"), Some("4f1c22ab90"), false);
        t
    }),
    ("computers", |l| {
        let mut t = at(l, [Command::OpenSettings, Command::OpenComputers]);
        t.ui.on_computers(ComputerEvent::Found(vec![Computer {
            id: "b1d9e".into(),
            name: "Study PC".into(),
            engine: "Stockfish 18".into(),
            host: "192.168.1.30".into(),
            port: 8648,
            pairing: Pairing::None,
        }]));
        t.touch([Command::UseComputer(Some(0))]);
        t.ui.on_computers(ComputerEvent::Code {
            id: "b1d9e".into(),
            code: "123456".into(),
        });
        t
    }),
    ("date-time", |l| {
        at(l, [Command::OpenSettings, Command::OpenDateTime])
    }),
    ("time-zones", |l| {
        at(
            l,
            [
                Command::OpenSettings,
                Command::OpenDateTime,
                Command::OpenTimeZones,
            ],
        )
    }),
    ("set-time", |l| {
        at(
            l,
            [
                Command::OpenSettings,
                Command::OpenDateTime,
                Command::OpenSetTime,
            ],
        )
    }),
    ("rating", |l| {
        at(l, [Command::OpenSettings, Command::OpenRating])
    }),
    ("voice-recorder", |l| {
        at(l, [Command::OpenSettings, Command::OpenVoiceRecorder])
    }),
    ("updates", |l| {
        at(l, [Command::OpenSettings, Command::OpenUpdates])
    }),
    ("updates-available", |l| {
        let mut t = at(l, [Command::OpenSettings, Command::OpenUpdates]);
        t.ui.on_update(UpdateState::Available(Box::new(release())), t.now);
        t
    }),
    ("updates-downloading", |l| {
        let mut t = at(l, [Command::OpenSettings, Command::OpenUpdates]);
        t.ui.on_update(UpdateState::Available(Box::new(release())), t.now);
        t.ui.on_update(
            UpdateState::Downloading {
                done: 9_000_000,
                total: 17_060_984,
                file: "voices/en-al.opus".into(),
            },
            t.now,
        );
        t
    }),
    ("updates-ready", |l| {
        let mut t = at(l, [Command::OpenSettings, Command::OpenUpdates]);
        t.ui.on_update(UpdateState::Available(Box::new(release())), t.now);
        t.ui.on_update(UpdateState::Ready { firmware: true }, t.now);
        t
    }),
];

/// The samples reachable with Table commands, in order.
pub fn names() -> Vec<&'static str> {
    all().map(|(name, _)| name).collect()
}

/// Every sample in `language`: its name and what it shows.
pub fn views(language: Language) -> impl Iterator<Item = (&'static str, View)> {
    all()
        .map(move |(name, scene)| (name, scene(language).view()))
        .chain(panels::views(language))
}

fn all() -> impl Iterator<Item = Sample> {
    HOME.into_iter()
        .chain(PLAY)
        .chain(STUDY)
        .chain(ONLINE)
        .chain(SETTINGS)
        .chain(spoken::SPOKEN)
}
