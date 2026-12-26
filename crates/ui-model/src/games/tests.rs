use super::*;
use crate::view;
use femtochess_core::board::{Orientation, codes_from_board};
use femtochess_core::preferences::Preferences;
use femtochess_core::session::Settings;
use femtochess_core::shakmaty::Board;

const EN: Language = Language::En;

const T: Duration = Duration::ZERO;
const GAME: &str = "[White \"Player\"]\n[Black \"Maia 1500\"]\n[Date \"2026.12.23\"]\n\
    [Opening \"Ruy Lopez\"]\n[Result \"0-1\"]\n\n\
    { A lesson. } 1. e4 e5 2. Nf3 Nc6 3. Bc4 $6 { Better: Bb5. } Nf6 0-1";

fn entry(file: &str, pgn: &str, several: bool) -> Entry {
    Entry {
        file: file.into(),
        record: Record::read(pgn.as_bytes()).map(Arc::new),
        several,
    }
}

fn start(gaia: bool) -> (Session, Ui) {
    let mut available = vec![Opponent::HumanLike];
    if gaia {
        available.push(Opponent::Strong);
    }
    let mut s = Session::new(Settings::default());
    let mut ui = Ui::new(Preferences::default(), available, 1);
    read(&mut s, &mut ui, &Board::new());
    (s, ui)
}

fn read(s: &mut Session, ui: &mut Ui, board: &Board) -> Vec<Effect> {
    let effects = s.on_board(&codes_from_board(board, Orientation::WhiteBottom), T);
    ui.on_board(s);
    effects
}

/// The lists open, `files` saved by the board, all of them holding `GAME`.
fn listed(s: &mut Session, ui: &mut Ui, files: usize) {
    let asked = ui.apply(s, Command::OpenGames, T).games;
    assert_eq!(asked, Some(GamesRequest::Files));
    let played = (0..files).map(|i| format!("games/{i}.pgn")).collect();
    let others = vec!["games/many.pgn".into()];
    let next = ui.on_games(GamesNews::Files { played, others });
    answer(ui, next);
}

fn answer(ui: &mut Ui, request: Option<GamesRequest>) {
    let news = match request {
        Some(GamesRequest::Firsts(files)) => GamesNews::Firsts(
            files
                .iter()
                .map(|f| entry(f, GAME, f.contains("many")))
                .collect(),
        ),
        Some(GamesRequest::Of { file, from, count }) => GamesNews::Of {
            entries: (0..count).map(|_| entry(&file, GAME, false)).collect(),
            next: (from == 0).then_some(900),
        },
        other => panic!("{other:?}"),
    };
    assert_eq!(ui.on_games(news), None);
}

fn list(s: &Session, ui: &Ui) -> GamesView {
    match view(s, ui, "Maia 1500", T) {
        View::Games(v) => v,
        other => panic!("not the lists: {other:?}"),
    }
}

fn replay(s: &Session, ui: &Ui) -> ReplayView {
    match view(s, ui, "Maia 1500", T) {
        View::Replay(v) => *v,
        other => panic!("not a replay: {other:?}"),
    }
}

fn commands(v: &ReplayView) -> Vec<Command> {
    v.actions.iter().map(|a| a.command).collect()
}

/// Rows a few at a time, the rest on demand; a file of several games opens their list; Back
/// goes up one screen at a time, to Home.
#[test]
fn the_lists() {
    let (mut s, mut ui) = start(false);
    listed(&mut s, &mut ui, 15);
    let shown = list(&s, &ui);
    assert_eq!(shown.items.len(), ROWS + 1);
    let VintageItem::Row(row) = &shown.items[0] else {
        panic!("a row")
    };
    assert_eq!(
        (row.name.as_str(), row.detail.as_str(), row.elo.as_str()),
        (
            "Player – Maia 1500",
            format!("{} · Ruy Lopez", text::game_date(EN, 2026, 12, 23)).as_str(),
            "0-1"
        )
    );
    let more = ui.apply(&mut s, Command::MoreGames, T).games;
    answer(&mut ui, more);
    assert_eq!(list(&s, &ui).items.len(), 15, "all read: no more to ask");

    let files = ui
        .apply(&mut s, Command::GamesTab(GamesTab::Files), T)
        .games;
    answer(&mut ui, files);
    assert_eq!(list(&s, &ui).items.len(), 1);
    let games = ui.apply(&mut s, Command::PickGame(0), T).games;
    answer(&mut ui, games);
    let shown = list(&s, &ui);
    assert_eq!((shown.title.as_str(), shown.tabs.len()), ("many", 0));
    assert_eq!(shown.items.len(), ROWS + 1);
    let more = ui.apply(&mut s, Command::MoreGames, T).games;
    answer(&mut ui, more);
    assert_eq!(list(&s, &ui).items.len(), 2 * ROWS);
    ui.apply(&mut s, Command::PickGame(3), T);
    assert_eq!(replay(&s, &ui).title, "Player – Maia 1500");
    ui.apply(&mut s, Command::CloseGames, T);
    assert_eq!(list(&s, &ui).title, "many");
    ui.apply(&mut s, Command::CloseGames, T);
    assert_eq!(list(&s, &ui).tabs.len(), 2);
    ui.apply(&mut s, Command::CloseGames, T);
    assert!(matches!(view(&s, &ui, "Maia", T), View::Home(_)));
}

/// No game: a note; the copied files first when they are the only ones; a file that is no
/// game greyed, its touch without effect.
#[test]
fn empty_and_unreadable() {
    let (mut s, mut ui) = start(false);
    ui.apply(&mut s, Command::OpenGames, T);
    ui.on_games(GamesNews::Files {
        played: Vec::new(),
        others: Vec::new(),
    });
    assert!(matches!(list(&s, &ui).items[..], [VintageItem::Note(_)]));
    ui.apply(&mut s, Command::OpenGames, T);
    let next = ui.on_games(GamesNews::Files {
        played: Vec::new(),
        others: vec!["games/bad.pgn".into()],
    });
    assert_eq!(
        next,
        Some(GamesRequest::Firsts(vec!["games/bad.pgn".into()]))
    );
    ui.on_games(GamesNews::Firsts(vec![entry("games/bad.pgn", "", false)]));
    let shown = list(&s, &ui);
    assert!(shown.tabs[1].selected);
    let VintageItem::Row(row) = &shown.items[0] else {
        panic!("a row")
    };
    assert!(row.missing && row.name == "bad");
    ui.apply(&mut s, Command::PickGame(0), T);
    assert_eq!(list(&s, &ui), shown);
}

/// On the screen: the moves one by one within the game, the comments and the marks; the
/// buttons the device allows.
#[test]
fn a_game_step_by_step() {
    let (mut s, mut ui) = start(true);
    listed(&mut s, &mut ui, 1);
    ui.apply(&mut s, Command::PickGame(0), T);
    let first = replay(&s, &ui);
    assert_eq!(
        (first.text.as_str(), first.status.as_str(), first.steps),
        ("A lesson.", "0-1", Some((false, true)))
    );
    ui.apply(&mut s, Command::StepBack, T);
    assert_eq!(replay(&s, &ui), first);
    for _ in 0..5 {
        ui.apply(&mut s, Command::StepForward, T);
    }
    let fifth = replay(&s, &ui);
    assert_eq!(
        (
            fifth.caption.as_str(),
            fifth.headline.as_str(),
            fifth.mark.as_str(),
            fifth.text.as_str()
        ),
        ("5 / 6", "3.♗c4", "?!", "Better: Bb5.")
    );
    assert_eq!(
        commands(&fifth),
        [Command::ReplayOnBoard, Command::AnalyseFromHere]
    );
    for _ in 0..9 {
        ui.apply(&mut s, Command::StepForward, T);
    }
    assert_eq!(replay(&s, &ui).caption, "6 / 6");
    assert_eq!(replay(&s, &ui).steps, Some((true, false)));
    // Without the board nor Gaia: the screen alone.
    let (mut s, mut ui) = start(false);
    s.on_board_lost(T);
    listed(&mut s, &mut ui, 1);
    ui.apply(&mut s, Command::PickGame(0), T);
    assert!(replay(&s, &ui).actions.is_empty());
}

/// On the board: each move to play, Back to the screen where the board was; taken over, the
/// game against the opponent.
#[test]
fn a_game_on_the_board() {
    let (mut s, mut ui) = start(false);
    listed(&mut s, &mut ui, 1);
    ui.apply(&mut s, Command::PickGame(0), T);
    ui.apply(&mut s, Command::ReplayOnBoard, T);
    let to_play = replay(&s, &ui);
    assert_eq!(
        (
            to_play.tone,
            to_play.headline.as_str(),
            to_play.from_to.as_str(),
            to_play.status.as_str()
        ),
        (Tone::Play, "e4", "e2 → e4", "1 / 6")
    );
    let game = Record::read(GAME.as_bytes()).expect("a game").game;
    for position in &game.positions()[1..=3] {
        read(&mut s, &mut ui, position.board());
    }
    assert_eq!(replay(&s, &ui).headline, "♞c6");
    ui.apply(&mut s, Command::CloseGames, T);
    assert!(!s.replaying());
    assert_eq!(replay(&s, &ui).caption, "3 / 6");

    // Again from there: the pieces are in place.
    ui.apply(&mut s, Command::ReplayOnBoard, T);
    assert_eq!(replay(&s, &ui).tone, Tone::Play);
    read(&mut s, &mut ui, game.positions()[4].board());
    let effects = ui.apply(&mut s, Command::TakeOver, T).effects;
    assert!(
        effects
            .iter()
            .any(|e| matches!(e, Effect::Persist(Some(_))))
    );
    assert_eq!((s.phase(), s.human()), (Phase::HumanToMove, Color::White));
    assert!(matches!(view(&s, &ui, "Maia", T), View::Game(_)));
}

/// The position of a later move to set up first; to the end, then the starting position: a
/// new game, which shows.
#[test]
fn set_up_first_and_a_new_game_after() {
    let (mut s, mut ui) = start(false);
    listed(&mut s, &mut ui, 1);
    ui.apply(&mut s, Command::PickGame(0), T);
    for _ in 0..5 {
        ui.apply(&mut s, Command::StepForward, T);
    }
    ui.apply(&mut s, Command::ReplayOnBoard, T);
    let set_up = replay(&s, &ui);
    assert_eq!(set_up.tone, Tone::Fix);
    assert!(!set_up.fixes.is_empty() && set_up.actions.is_empty());
    let game = Record::read(GAME.as_bytes()).expect("a game").game;
    read(&mut s, &mut ui, game.positions()[5].board());
    read(&mut s, &mut ui, game.positions()[6].board());
    let end = replay(&s, &ui);
    assert_eq!(
        (end.headline.as_str(), commands(&end)),
        ("0-1", vec![Command::TakeOver])
    );
    read(&mut s, &mut ui, &Board::new());
    assert!(matches!(view(&s, &ui, "Maia", T), View::Game(_)));
    assert!(ui.stack.games.is_none());
}

/// Analysed from the screen: Gaia's view at once, Home after it with the mode as it was.
#[test]
fn analysed_from_here() {
    let (mut s, mut ui) = start(true);
    listed(&mut s, &mut ui, 1);
    ui.apply(&mut s, Command::PickGame(0), T);
    ui.apply(&mut s, Command::StepForward, T);
    let effects = ui.apply(&mut s, Command::AnalyseFromHere, T).effects;
    assert!(effects.iter().any(|e| matches!(e, Effect::Analyze { .. })));
    s.on_tick(Duration::from_secs(60));
    assert!(matches!(view(&s, &ui, "Maia", T), View::Analysis(_)));
    let effects = ui.apply(&mut s, Command::Home, T).effects;
    assert!(!effects.iter().any(|e| matches!(e, Effect::GameFinished(_))));
    assert_eq!(s.mode(), Mode::Normal);
    assert!(matches!(view(&s, &ui, "Maia", T), View::Home(_)));
}

/// The tutor does not judge a replay, nor the recorded moves of the game taken over.
#[test]
fn the_tutor_leaves_recorded_moves_alone() {
    use femtochess_core::preferences::TutorLevel;
    let (mut s, mut ui) = start(true);
    ui.apply(&mut s, Command::SetTutor(TutorLevel::Mistakes), T);
    listed(&mut s, &mut ui, 1);
    ui.apply(&mut s, Command::PickGame(0), T);
    ui.apply(&mut s, Command::ReplayOnBoard, T);
    assert!(!ui.tutor_on(&s));
    let game = Record::read(GAME.as_bytes()).expect("a game").game;
    for position in &game.positions()[1..=4] {
        read(&mut s, &mut ui, position.board());
        ui.tutor_follow(&s, T);
    }
    ui.apply(&mut s, Command::TakeOver, T);
    ui.tutor_follow(&s, T);
    assert!(ui.tutor_on(&s));
    assert!((0..4).all(|ply| ui.tutor.moved(ply).is_none()));
}
