use super::*;
use crate::{Found, Opponent, Restored, view};
use femtochess_core::board::codes_from_board;
use femtochess_core::books::Books;
use femtochess_core::openings::Openings;
use femtochess_core::preferences::Preferences;
use femtochess_core::session::{Announcement, Settings};
use femtochess_core::shakmaty::san::San;
use femtochess_core::shakmaty::{Chess, Move};

const EN: Language = Language::En;

const ITALIAN: &str = "1. e4 e5 2. Nf3 Nc6 3. Bc4 Nf6 ( 3... Bc5 4. c3 ) \
    4. Ng5 { Attacks f7 a second time. } d5 5. exd5 Na5 ( 5... Nxd5 6. Nxf7 ) 6. Bb5+ *";

fn t(s: u64) -> Duration {
    Duration::from_secs(s)
}

/// A book of one move, for White.
fn one_move(position: &Chess) -> Vec<(Move, u16)> {
    let e4 = "e4".parse::<San>().expect("san");
    let start = position == &Chess::default();
    let m = e4.to_move(position).ok().filter(|_| start);
    m.into_iter().map(|m| (m, 1)).collect()
}

struct Table {
    s: Session,
    ui: Ui,
    at: u64,
    side: Orientation,
    changed: u32,
    pgn: &'static str,
}

impl Table {
    fn new(side: Orientation) -> Table {
        let available = vec![Opponent::HumanLike, Opponent::Strong];
        let mut ui = Ui::new(Preferences::default(), available, 1);
        ui.found(Found::Books(Books::from_ini(
            "[a-nobook.bin]\nlarge = No_book\n[h-varied.bin]\nlarge = Varied\n",
        )));
        ui.found(Found::Openings(
            Openings::from_tsv(
                "C50\tItalian Game\t1. e4 e5 2. Nf3 Nc6 3. Bc4\n\
                 C55\tItalian Game: Two Knights Defense\t1. e4 e5 2. Nf3 Nc6 3. Bc4 Nf6\n",
            )
            .0,
        ));
        let mut table = Table {
            s: Session::new(Settings::default()),
            ui,
            at: 0,
            side,
            changed: 0,
            pgn: ITALIAN,
        };
        table.show(&Board::new());
        table
    }

    /// A command, and the card's answers.
    fn run(&mut self, command: Command, files: &[&str]) {
        let applied = self.ui.apply(&mut self.s, command, t(self.at));
        self.changed += u32::from(applied.repertoires_changed);
        self.read_the_book(applied.book);
        let mut request = applied.repertoire;
        while let Some(asked) = request {
            request = self.ui.on_repertoire(match asked {
                RepertoireRequest::Files => RepertoireNews::Files(
                    files.iter().map(std::string::ToString::to_string).collect(),
                ),
                RepertoireRequest::Open(source) => {
                    let opened = match &source {
                        Source::File(name) if name.starts_with("bad") => Opened::Unreadable,
                        Source::File(_) => {
                            let tree =
                                Tree::read(self.pgn.as_bytes()).expect("a valid test repertoire");
                            Opened::File(Arc::new(tree))
                        }
                        Source::Book(_) => Opened::Book,
                    };
                    RepertoireNews::Opened(source, opened)
                }
            });
        }
    }

    /// The book's answers, as long as something is to be read of it.
    fn read_the_book(&mut self, mut asked: Option<BookRequest>) -> Vec<Effect> {
        let mut effects = Vec::new();
        while let Some(request) = asked {
            let moves = one_move(&request.position);
            let news = BookNews { request, moves };
            let applied = self.ui.on_book(&mut self.s, news, t(self.at));
            effects.extend(applied.effects);
            asked = applied.book;
        }
        effects
    }

    /// The board shows this, for a while.
    fn show(&mut self, board: &Board) -> Vec<Effect> {
        self.at += 10;
        let codes = codes_from_board(board, self.side);
        let mut effects = self.s.on_board(&codes, t(self.at));
        self.ui.on_board(&self.s);
        for _ in 0..2 {
            let applied = self.ui.opening_follow(&mut self.s, t(self.at));
            effects.extend(applied.effects);
            self.changed += u32::from(applied.repertoires_changed);
            effects.extend(self.read_the_book(applied.book));
            self.at += 5;
        }
        effects
    }

    fn line(&self) -> &Exercise<Guide> {
        self.ui.opening_line().expect("a line")
    }

    fn as_expected(&mut self) {
        let board = self.line().expected();
        self.show(&board);
    }

    fn play(&mut self, san: &str) -> Vec<Effect> {
        let mut position = self.line().game().current().clone();
        let m = san.parse::<San>().expect("san").to_move(&position);
        position.play_unchecked(m.expect("legal"));
        self.show(position.board())
    }

    fn view(&self) -> View {
        view(&self.s, &self.ui, "Maia", t(self.at))
    }

    fn shown(&self) -> ReplayView {
        match self.view() {
            View::Replay(v) => *v,
            other => panic!("no line: {other:?}"),
        }
    }

    fn start(&self) -> TrainingView {
        match self.view() {
            View::Training(v) => v,
            other => panic!("not the first screen: {other:?}"),
        }
    }

    fn list(&self) -> GamesView {
        match self.view() {
            View::Games(v) => v,
            other => panic!("no list: {other:?}"),
        }
    }
}

/// "Repertoire · 0 of 3 lines".
fn known_label(known: u32, all: u32) -> String {
    format!(
        "{} · {}",
        text::repertoire(EN),
        text::repertoire_known(EN, known, all)
    )
}

fn commands(v: &ReplayView) -> Vec<Command> {
    v.actions.iter().map(|a| a.command).collect()
}

#[test]
fn opening_names_follow_the_position_and_language_even_with_a_shared_code() {
    let mut table = Table::new(Orientation::WhiteBottom);
    table.pgn = "1. c4 g6 2. Nc3 *";
    table.run(Command::SetLanguage(Language::Fr), &[]);
    let family = "English Opening";
    let custom = "Club: 1";
    let data = format!("A10\t{family}\t1. c4\nA10\t{custom}\t1. c4 g6\n");
    let (openings, problems) = Openings::from_tsv(&data);
    assert!(problems.is_empty());
    table.ui.found(Found::Openings(openings));
    table.run(Command::OpenOpenings, &["A10.pgn"]);
    table.run(Command::NextLine, &[]);
    table.show(&Board::new());
    table.play("c4");
    let shown = table.shown();
    assert_eq!(shown.status, "A10");
    assert!(shown.opening.is_some());
    assert_eq!(
        shown.opening.as_deref(),
        Language::Fr.opening_family(family)
    );
    assert_ne!(shown.opening.as_deref(), Some(family));
    table.as_expected();
    let shown = table.shown();
    assert_eq!(shown.status, "A10");
    assert_eq!(shown.opening.as_deref(), Some(custom));
    assert!(shown.text.is_empty());
}

/// The file trained first, the side and how, the lists.
#[test]
fn what_to_train() {
    let mut table = Table::new(Orientation::WhiteBottom);
    assert_eq!(table.ui.openings_tile(), text::openings_detail(EN));
    table.run(Command::OpenOpenings, &["Italian.pgn", "bad.pgn"]);
    let start = table.start();
    assert_eq!(start.subject, "bad", "the first by name");
    assert!(!start.note.is_empty());
    table.run(Command::ChooseRepertoire, &[]);
    let list = table.list();
    assert_eq!((list.tabs.len(), list.items.len()), (2, 2));
    table.run(Command::PickRepertoire(1), &[]);
    let start = table.start();
    assert_eq!(
        (start.subject_label, start.subject.as_str()),
        (known_label(0, 3), "Italian")
    );
    assert!(start.note.is_empty());
    assert!(start.choices[0].options[0].selected && start.choices[1].options[0].selected);
    table.run(Command::OpeningSide(Color::Black), &[]);
    table.run(Command::OpeningShown(true), &[]);
    let start = table.start();
    assert!(start.choices[0].options[1].selected && start.choices[1].options[1].selected);
    assert_eq!(table.changed, 3);
    table.run(Command::ChooseRepertoire, &[]);
    table.run(Command::RepertoireTab(RepertoireTab::Books), &[]);
    let list = table.list();
    assert_eq!(list.items.len(), 1, "not the empty one");
    table.run(Command::PickRepertoire(1), &[]);
    assert_eq!(table.start().subject, "Varied");
    assert_eq!(table.ui.openings_tile(), "Varied");
    // Black has no move in that book.
    table.run(Command::OpeningSide(Color::Black), &[]);
    table.run(Command::NextLine, &[]);
    assert_eq!(table.start().note, text::repertoire_no_line(EN));
    table.run(Command::OpeningSide(Color::White), &[]);
    assert!(table.start().note.is_empty());
    table.run(Command::CloseOpenings, &[]);
    assert!(matches!(table.view(), View::Home(_)));

    // Nothing at all on the card: the list says what to do.
    let mut table = Table::new(Orientation::WhiteBottom);
    table.ui.found(Found::Books(Books::default()));
    table.run(Command::OpenOpenings, &[]);
    assert!(matches!(table.list().items[..], [VintageItem::Note(_)]));
    table.run(Command::CloseOpenings, &[]);
    assert!(matches!(table.view(), View::Home(_)));
}

/// The first line ends with a missed move, hints and a comment from the repertoire.
fn first_line() -> Table {
    let mut table = Table::new(Orientation::WhiteBottom);
    table.run(Command::OpenOpenings, &["Italian.pgn"]);
    table.run(Command::NextLine, &[]);
    table.show(&Board::new());
    let v = table.shown();
    assert_eq!(
        (v.tone, &v.title),
        (Tone::Step, &text::opening_your_move(EN))
    );
    assert_eq!(commands(&v), [Command::OpeningHint, Command::OpeningMove]);
    assert!(v.opening.is_none());
    assert_eq!(table.ui.opening_lights(), Some(Vec::new()));
    table.play("e4");
    let v = table.shown();
    assert_eq!((v.tone, v.headline.as_str()), (Tone::Play, "e5"));
    assert_eq!(v.title, text::puzzle_right(EN));
    table.as_expected();
    table.play("Nf3");
    table.as_expected();
    table.play("Bc4");
    let family = EN.opening_family("Italian Game");
    assert!(family.is_some());
    assert_eq!(table.shown().opening.as_deref(), family);
    table.as_expected();
    let v = table.shown();
    assert_eq!(
        (v.status.as_str(), v.caption, v.headline.as_str()),
        ("C55", text::puzzle_black_played(EN), "♞f6")
    );
    assert_eq!(v.opening.as_deref(), family);
    let variation = v.text;
    assert!(!variation.is_empty());
    assert!(!variation.contains(':'));

    table.play("d3");
    let v = table.shown();
    assert_eq!(v.opening.as_deref(), family);
    assert_eq!(
        (v.tone, v.title, v.fixes.len()),
        (Tone::Fix, text::opening_wrong(EN), 2)
    );
    assert_eq!(table.changed, 1, "missed at once");
    table.as_expected();
    table.run(Command::OpeningHint, &[]);
    assert_eq!(table.shown().opening.as_deref(), family);
    assert_eq!(table.ui.opening_lights(), Some(vec![Square::F3]));
    table.run(Command::OpeningMove, &[]);
    let v = table.shown();
    assert_eq!((v.tone, v.from_to.as_str()), (Tone::Play, "f3 → g5"));
    assert_eq!(v.opening.as_deref(), family);
    assert_eq!(v.text, "Attacks f7 a second time.");
    table.play("Ng5");
    let v = table.shown();
    assert_eq!(v.opening.as_deref(), family);
    assert_eq!(
        (v.about.as_str(), v.text.as_str()),
        ("4.♘g5", "Attacks f7 a second time.")
    );
    table.as_expected();
    table.play("exd5");
    table.as_expected();
    let effects = table.play("Bb5+");
    assert!(
        effects
            .iter()
            .any(|e| matches!(e, Effect::Announce(Announcement::TrainingDone)))
    );
    let v = table.shown();
    assert_eq!((v.tone, &v.title), (Tone::Good, &text::opening_done(EN)));
    assert_eq!(
        (v.status.as_str(), &v.caption, v.headline.as_str()),
        ("5 / 6", &text::opening_missed(EN, 1), "6.♗b5+")
    );
    assert_eq!(v.opening.as_deref(), family);
    assert_eq!(v.text, format!("{} {variation}", text::opening_again(EN)));
    assert_eq!(commands(&v), [Command::PlayOn, Command::NextLine]);
    table
}

/// The next line from where the lines part, then the missed one from the starting position.
#[test]
fn lines_on_the_board() {
    let mut table = first_line();
    let known = |ui: &Ui| ui.repertoires().of_file("Italian.pgn");
    assert_eq!(known(&table.ui), Some((Color::White, 0, 3)));

    // Black takes with the knight this time.
    table.run(Command::NextLine, &[]);
    let v = table.shown();
    assert_eq!(
        (v.title, v.status.as_str()),
        (text::opening_next_set_up(EN), "0 / 3")
    );
    assert_eq!(v.note, text::opening_back_reply(EN, 5));
    table.as_expected();
    assert_eq!(table.shown().headline, "♞xd5");
    table.play("Nxf7");
    assert_eq!(table.shown().status, "1 / 1");
    assert_eq!(known(&table.ui), Some((Color::White, 1, 3)));

    // The pieces put back at the start: the line missed, from its first move.
    table.show(&Board::new());
    let v = table.shown();
    assert_eq!(
        (v.title, v.headline.as_str()),
        (text::opening_your_move(EN), "")
    );
    assert_eq!(table.line().game().ply_count(), 0);
    let kept = table.ui.repertoires().to_toml();
    let mut again = Table::new(Orientation::WhiteBottom);
    let (kept, _) = Progress::from_toml(&kept);
    again.ui.restored(Restored::Openings(kept));
    assert_eq!(again.ui.repertoires(), table.ui.repertoires());

    // Back to what to train, then Home: no game started.
    table.run(Command::CloseOpenings, &[]);
    assert_eq!(table.start().subject_label, known_label(1, 3));
    assert!(!table.s.suspended());
    table.run(Command::CloseOpenings, &[]);
    assert!(matches!(table.view(), View::Home(_)));
}

/// Black, sitting on their side of the board: the first move is the opponent's; shown moves
/// count for nothing.
#[test]
fn black_from_their_side() {
    let mut table = Table::new(Orientation::BlackBottom);
    table.run(Command::OpenOpenings, &["Italian.pgn"]);
    table.run(Command::OpeningSide(Color::Black), &[]);
    table.run(Command::OpeningShown(true), &[]);
    table.run(Command::NextLine, &[]);
    table.show(&Board::new());
    assert_eq!(table.s.orientation(), Orientation::BlackBottom);
    let v = table.shown();
    assert_eq!(
        (v.title, v.headline.as_str()),
        (text::replay_play(EN), "e4")
    );
    table.as_expected();
    let v = table.shown();
    assert_eq!(
        (v.title, v.from_to.as_str()),
        (text::replay_play(EN), "e7 → e5")
    );
    assert_eq!(
        table.ui.opening_lights(),
        Some(vec![Square::E7, Square::E5])
    );
    while table.line().stage() != Stage::Solved {
        match table.line().answer() {
            Some(m) => {
                let san = San::from_move(table.line().game().current(), m).to_string();
                table.play(&san);
            }
            None => table.as_expected(),
        }
    }
    assert_eq!(table.shown().status, "");
    assert_eq!(
        table.ui.repertoires().of_file("Italian.pgn"),
        Some((Color::Black, 0, 3))
    );
}

/// The game goes on from the line's end, the player keeping their side.
#[test]
fn play_on() {
    let mut table = Table::new(Orientation::WhiteBottom);
    table.run(Command::OpenOpenings, &[]);
    assert_eq!(table.start().subject, "Varied");
    table.run(Command::NextLine, &[]);
    table.show(&Board::new());
    table.play("e4");
    assert_eq!(table.shown().title, text::opening_done(EN));
    assert_eq!(table.changed, 0, "nothing is kept of a book");
    let effects = {
        let at = t(table.at);
        table.ui.apply(&mut table.s, Command::PlayOn, at).effects
    };
    assert!(effects.iter().any(|e| matches!(e, Effect::TakeUp { .. })));
    assert_eq!(table.s.human(), Color::White);
    assert_eq!(table.s.game().ply_count(), 1);
    assert!(matches!(table.view(), View::Game(_)));
}

/// The board lost and back; the clock at rest; a phone app.
#[test]
fn interrupted() {
    let mut table = Table::new(Orientation::WhiteBottom);
    table.run(Command::OpenOpenings, &["Italian.pgn"]);
    table.run(Command::NextLine, &[]);
    table.show(&Board::new());
    table.s.on_board_lost(t(table.at));
    assert_eq!(table.shown().title, text::board_disconnected(EN));
    table.show(&Board::new());
    assert_eq!(table.shown().title, text::opening_your_move(EN));
    table.ui.activity(t(table.at));
    table.ui.rest(&table.s, t(1_000_000));
    assert!(!table.ui.resting(), "thinking");
    table.ui.phone_connected(&mut table.s, t(table.at));
    assert!(table.ui.opening_line().is_none());
}
