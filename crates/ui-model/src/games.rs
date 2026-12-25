//! The recorded games (#91): the card's `games/`, in two lists, those the board saved (newest
//! first) and the PGN files copied there; a game stepped through on the screen, with the marks
//! and comments of its PGN; and the same game replayed on the board, each move guided, until the
//! player takes it over.
//!
//! The application reads the card: a command asks with a [`GamesRequest`], the answer comes back
//! through [`Ui::on_games`], which may ask for more. A game is read whole only when its row is
//! listed, a few rows at a time: a card may hold hundreds of files, and a file thousands of
//! games.

use std::sync::Arc;
use std::time::Duration;

use femtochess_core::commands::Mode;
use femtochess_core::game::Game;
use femtochess_core::preferences::Opponent;
use femtochess_core::record::Record;
use femtochess_core::session::{Effect, Phase, Session};
use femtochess_core::shakmaty::uci::UciMove;
use femtochess_core::shakmaty::{Board, Color, Move, Position, Square};

use crate::analysis::line_text;
use crate::rating::{GUEST, PLAYER};
use crate::vintage::{RowSide, VintageItem, VintageRow};
use crate::{
    Action, BoardView, Choice, Command, CorrectionLine, Language, Mark, Ui, board_view, figurine,
    fix_view, squares_of, text,
};

/// How many rows are read at a time.
const ROWS: usize = 12;

/// The two lists.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GamesTab {
    /// The games the board saved.
    #[default]
    Played,
    /// The PGN files copied to the card.
    Files,
}

/// What the screens need read from the card.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GamesRequest {
    /// The files' names.
    Files,
    /// The first game of each of these files.
    Firsts(Vec<String>),
    /// Up to `count` games of a file, from the byte `from`, where a game starts.
    Of {
        file: String,
        from: u64,
        count: usize,
    },
}

/// The card's answer.
#[derive(Clone, Debug)]
pub enum GamesNews {
    /// The files the board saved, newest first, and the others.
    Files {
        played: Vec<String>,
        others: Vec<String>,
    },
    Firsts(Vec<Entry>),
    /// The games read, and where the next one starts.
    Of {
        entries: Vec<Entry>,
        next: Option<u64>,
    },
}

/// A file of the card, or a game of a file.
#[derive(Clone, Debug)]
pub struct Entry {
    pub file: String,
    /// The game; none when it cannot be read.
    pub record: Option<Arc<Record>>,
    /// The file holds other games after this one.
    pub several: bool,
}

/// The games' screens, while they are open.
#[derive(Clone, Debug, Default)]
pub(crate) struct Library {
    played: Vec<String>,
    others: Vec<String>,
    tab: GamesTab,
    /// The tab's files read so far.
    entries: Vec<Entry>,
    /// A file of several games, opened.
    file: Option<OpenFile>,
    /// The game on the screen.
    open: Option<Open>,
}

#[derive(Clone, Debug)]
struct OpenFile {
    name: String,
    entries: Vec<Entry>,
    next: Option<u64>,
}

#[derive(Clone, Debug)]
struct Open {
    record: Arc<Record>,
    /// The moves played in the position shown.
    ply: usize,
    /// The side at the bottom of the screen.
    facing: Color,
    /// It is replayed on the board.
    on_board: bool,
}

/// The lists' screen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GamesView {
    pub title: String,
    /// The two lists; none over a file's games.
    pub tabs: Vec<Choice>,
    pub tab_commands: Vec<Command>,
    pub items: Vec<VintageItem>,
    /// Another list when it changes: shown from its top.
    pub key: String,
    /// What the title's arrow does.
    pub back: Command,
}

/// How a replay's screen looks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    /// On the screen alone, or the game's end.
    Step,
    /// A move to play on the board (amber).
    Play,
    /// Pieces to put right (coral).
    Fix,
    /// A puzzle solved, an opening's line finished (blue).
    Good,
}

/// A recorded game, on the screen or on the board; a puzzle or an opening's line too.
#[derive(Clone, Debug, PartialEq)]
pub struct ReplayView {
    pub tone: Tone,
    /// The players; what to do on the board.
    pub title: String,
    /// At the title's right: the result; on the board, where the game is ("10 / 61").
    pub status: String,
    pub board: BoardView,
    /// Above the move: where the game is; who plays it.
    pub caption: String,
    /// The move: "5.♘xe5"; on the board, the one to play: "♞xe5".
    pub headline: String,
    /// Its mark, after it: "?".
    pub mark: String,
    /// "c6 → e5", on the board.
    pub from_to: String,
    /// The move that the text is about, when it is not the one above: "4.♘g5".
    pub about: String,
    /// The move's comment, else the opening; on the board, the move in words.
    pub text: String,
    /// What to change on the board.
    pub fixes: Vec<CorrectionLine>,
    /// On the screen: the previous move and the next one, each when there is one.
    pub steps: Option<(bool, bool)>,
    pub actions: Vec<Action>,
    /// The one that goes on, by its place: in blue.
    pub main: Option<usize>,
    /// In the buttons' place, without any.
    pub note: String,
    /// What the title's arrow does.
    pub back: Command,
}

impl ReplayView {
    /// Nothing on it yet, not even the pieces.
    pub(crate) fn empty(back: Command) -> ReplayView {
        let board = Board::empty();
        ReplayView {
            tone: Tone::Step,
            title: String::new(),
            status: String::new(),
            board: board_view(&board, Color::White, &[], &[], None),
            caption: String::new(),
            headline: String::new(),
            mark: String::new(),
            from_to: String::new(),
            about: String::new(),
            text: String::new(),
            fixes: Vec::new(),
            steps: None,
            actions: Vec::new(),
            main: None,
            note: String::new(),
            back,
        }
    }
}

/// A NAG's sign: "?".
fn sign(nag: Option<u8>) -> &'static str {
    match nag {
        Some(1) => "!",
        Some(2) => "?",
        Some(3) => "!!",
        Some(4) => "??",
        Some(5) => "!?",
        Some(6) => "?!",
        _ => "",
    }
}

/// A file's name without its folder and extension.
pub(crate) fn stem(file: &str) -> &str {
    let name = file.rsplit('/').next().unwrap_or(file);
    name.rsplit_once('.').map_or(name, |(stem, _)| stem)
}

/// "Player – Maia 1500".
fn players(entry: &Entry, record: &Record) -> String {
    let (white, black) = (&record.tags.white, &record.tags.black);
    if white.is_empty() && black.is_empty() {
        return stem(&entry.file).to_string();
    }
    let name = |name: &String| if name.is_empty() { "?" } else { name }.to_string();
    format!("{} – {}", name(white), name(black))
}

/// A result, short: "½-½".
fn result(record: &Record) -> String {
    match record.result {
        "1/2-1/2" => "½-½".to_string(),
        "*" => String::new(),
        result => result.to_string(),
    }
}

/// A move's squares: a castling's are the king's.
fn squares(m: Move) -> (Option<Square>, Option<Square>) {
    squares_of(&UciMove::from_standard(m).to_string())
}

impl Library {
    fn files(&self) -> &[String] {
        match self.tab {
            GamesTab::Played => &self.played,
            GamesTab::Files => &self.others,
        }
    }

    /// The rows after those read, if any.
    fn more(&self) -> Option<GamesRequest> {
        if let Some(file) = &self.file {
            return file.next.map(|from| GamesRequest::Of {
                file: file.name.clone(),
                from,
                count: ROWS,
            });
        }
        let next: Vec<String> = self
            .files()
            .iter()
            .skip(self.entries.len())
            .take(ROWS)
            .cloned()
            .collect();
        (!next.is_empty()).then_some(GamesRequest::Firsts(next))
    }

    fn entries(&self) -> &[Entry] {
        self.file.as_ref().map_or(&self.entries, |f| &f.entries)
    }
}

impl Ui {
    /// The card's answer to a [`GamesRequest`]: what to read next, if anything.
    pub fn on_games(&mut self, news: GamesNews) -> Option<GamesRequest> {
        // The opening's name of the games whose PGN does not give it.
        let openings = &self.openings;
        let named = |mut entry: Entry| {
            if let Some(record) = entry.record.as_mut().map(Arc::make_mut)
                && record.tags.opening.is_none()
                && let Some(opening) = openings.of_game(record.game.positions())
            {
                record.tags.opening = Some(opening.name.clone());
            }
            entry
        };
        let library = self.games.as_mut()?;
        match news {
            GamesNews::Files { played, others } => {
                // Nothing saved yet, but files copied: those.
                if played.is_empty() && !others.is_empty() {
                    library.tab = GamesTab::Files;
                }
                library.played = played;
                library.others = others;
                return library.more();
            }
            GamesNews::Firsts(entries) => library.entries.extend(entries.into_iter().map(named)),
            GamesNews::Of { entries, next } => {
                if let Some(file) = library.file.as_mut() {
                    file.entries.extend(entries.into_iter().map(named));
                    file.next = next;
                }
            }
        }
        None
    }

    /// Whether the command is one of these screens', done here.
    pub(crate) fn games_command(
        &mut self,
        session: &mut Session,
        command: Command,
        now: Duration,
    ) -> (Vec<Effect>, Option<GamesRequest>) {
        let mut effects = Vec::new();
        let mut request = None;
        match command {
            Command::OpenGames => {
                self.games = Some(Library::default());
                request = Some(GamesRequest::Files);
            }
            Command::CloseGames => effects = self.close_games(session, now),
            Command::GamesTab(tab) => {
                if let Some(library) = self.games.as_mut()
                    && library.tab != tab
                {
                    library.tab = tab;
                    library.entries.clear();
                    request = library.more();
                }
            }
            Command::MoreGames => request = self.games.as_ref().and_then(Library::more),
            Command::PickGame(i) => request = self.pick_game(i),
            Command::StepBack | Command::StepForward => {
                if let Some(open) = self.open_game() {
                    open.ply = if command == Command::StepBack {
                        open.ply.saturating_sub(1)
                    } else {
                        (open.ply + 1).min(open.record.game.ply_count())
                    };
                }
            }
            Command::ReplayOnBoard => {
                if !session.board_lost()
                    && let Some(open) = self.open_game()
                {
                    // From the last move there is nothing to replay: from the first.
                    if open.ply == open.record.game.ply_count() {
                        open.ply = 0;
                    }
                    open.on_board = true;
                    effects = session.start_replay(&open.record.game, open.ply, open.facing, now);
                    self.home = None;
                }
            }
            Command::AnalyseFromHere => {
                if self.offers(Opponent::Strong)
                    && let Some(open) = self.open_game().cloned()
                    && !open.record.game.positions()[open.ply]
                        .legal_moves()
                        .is_empty()
                {
                    self.games = None;
                    effects =
                        self.analyse_game(session, &open.record.game, open.ply, open.facing, now);
                }
            }
            Command::TakeOver if session.replaying() && session.game().end().is_none() => {
                let mode = match self.prefs.mode {
                    mode if mode.watching() => Mode::Normal,
                    mode => mode,
                };
                session.set_cadence(self.prefs.game_cadence());
                effects = session.take_over(mode, now);
                self.games = None;
                self.home = None;
            }
            _ => {}
        }
        (effects, request)
    }

    /// Gaia analyses a position of `game` for once, as Home's Analyse does, without its pieces.
    pub(crate) fn analyse_game(
        &mut self,
        session: &mut Session,
        game: &Game,
        ply: usize,
        facing: Color,
        now: Duration,
    ) -> Vec<Effect> {
        self.analysing_once = session.mode() != Mode::Analysis;
        self.show_analysis = false;
        self.home = None;
        session.analyse_from(game, ply, facing, now)
    }

    fn open_game(&mut self) -> Option<&mut Open> {
        self.games.as_mut()?.open.as_mut()
    }

    /// Back: from the board to the screen, from a game to its list, from a file's games to the
    /// files, then Home.
    fn close_games(&mut self, session: &mut Session, now: Duration) -> Vec<Effect> {
        if session.replaying() {
            // Where the board was in the game.
            let ply = session.game().ply_count();
            if let Some(open) = self.open_game() {
                open.ply = ply;
                open.on_board = false;
            }
            let effects = session.leave(self.prefs.mode, now);
            self.enter_home(session);
            return effects;
        }
        if let Some(library) = self.games.as_mut()
            && library.open.take().is_none()
            && library.file.take().is_none()
        {
            self.games = None;
        }
        Vec::new()
    }

    /// A row touched: its game, from its first position, or its file's games.
    fn pick_game(&mut self, i: usize) -> Option<GamesRequest> {
        let user = match &self.lichess {
            crate::Account::SignedIn { user } => Some(user.clone()),
            _ => None,
        };
        let library = self.games.as_mut()?;
        let entry = library.entries().get(i)?.clone();
        if entry.several && library.file.is_none() {
            library.file = Some(OpenFile {
                name: entry.file,
                entries: Vec::new(),
                next: Some(0),
            });
            return library.more();
        }
        let record = entry.record?;
        let black = record.tags.black.as_str();
        let facing = if [PLAYER, GUEST].contains(&black) || user.is_some_and(|u| u == black) {
            Color::Black
        } else {
            Color::White
        };
        library.open = Some(Open {
            record,
            ply: 0,
            facing,
            on_board: false,
        });
        None
    }

    /// The board was read: a game started or played on it shows, the lists closed; so does the
    /// new game that replaces one replayed.
    pub(crate) fn games_on_board(&mut self, session: &Session) {
        let replayed = self
            .games
            .as_ref()
            .and_then(|l| l.open.as_ref())
            .is_some_and(|open| open.on_board);
        if !session.replaying() && (replayed || self.game_in_progress(session)) {
            self.games = None;
        }
    }

    /// The lists, or the game stepped through on the screen.
    pub(crate) fn games_view(&self, session: &Session) -> Option<crate::View> {
        let library = self.games.as_ref()?;
        Some(match &library.open {
            Some(open) => crate::View::Replay(Box::new(self.step_view(session, open))),
            None => crate::View::Games(self.list_view(library)),
        })
    }

    fn list_view(&self, library: &Library) -> GamesView {
        let lang = self.language();
        let mut items: Vec<VintageItem> = library
            .entries()
            .iter()
            .enumerate()
            .map(|(i, entry)| {
                let list = entry.several && library.file.is_none();
                let (name, detail, result) = match &entry.record {
                    _ if list => (
                        stem(&entry.file).to_string(),
                        text::several_games(lang),
                        String::new(),
                    ),
                    Some(record) => (players(entry, record), detail(lang, record), result(record)),
                    None => (
                        stem(&entry.file).to_string(),
                        text::unreadable_game(lang),
                        String::new(),
                    ),
                };
                VintageItem::Row(VintageRow {
                    name,
                    detail,
                    elo: result,
                    side: RowSide::More,
                    selected: false,
                    missing: !list && entry.record.is_none(),
                    command: Command::PickGame(i),
                })
            })
            .collect();
        if library.more().is_some() {
            items.push(VintageItem::Row(VintageRow {
                name: text::more_games(lang),
                detail: String::new(),
                elo: String::new(),
                side: RowSide::None,
                selected: false,
                missing: false,
                command: Command::MoreGames,
            }));
        }
        if items.is_empty() {
            items.push(VintageItem::Note(match library.tab {
                GamesTab::Played => text::no_games_played(lang),
                GamesTab::Files => text::no_games_files(lang),
            }));
        }
        let tab = |tab, label| Choice {
            label,
            selected: library.tab == tab,
            enabled: true,
        };
        GamesView {
            title: library
                .file
                .as_ref()
                .map_or_else(|| text::games_title(lang), |f| stem(&f.name).to_string()),
            tabs: if library.file.is_some() {
                Vec::new()
            } else {
                vec![
                    tab(GamesTab::Played, text::games_played(lang)),
                    tab(GamesTab::Files, text::games_files(lang)),
                ]
            },
            tab_commands: vec![
                Command::GamesTab(GamesTab::Played),
                Command::GamesTab(GamesTab::Files),
            ],
            items,
            key: format!(
                "{:?} {}",
                library.tab,
                library.file.as_ref().map_or("", |f| &f.name)
            ),
            back: Command::CloseGames,
        }
    }

    /// The game on the screen: the position after the move, its mark and comment.
    fn step_view(&self, session: &Session, open: &Open) -> ReplayView {
        let lang = self.language();
        let record = &open.record;
        let game = &record.game;
        let position = &game.positions()[open.ply];
        let last = open.ply.checked_sub(1);
        let annotation = last.and_then(|i| record.annotations.get(i));
        let marks: Vec<(Square, Mark)> = last
            .map(|i| squares(game.moves()[i]))
            .into_iter()
            .flat_map(|(from, to)| [from, to])
            .flatten()
            .map(|s| (s, Mark::Last))
            .collect();
        let at_end = open.ply == game.ply_count();
        let comment = match last {
            None => record.intro.clone(),
            Some(_) => annotation.and_then(|a| a.comment.clone()),
        };
        let mut actions = Vec::new();
        if !session.board_lost() && game.ply_count() > 0 {
            actions.push(Action::new(text::replay(lang), Command::ReplayOnBoard));
        }
        if self.offers(Opponent::Strong) && !position.legal_moves().is_empty() {
            actions.push(Action::new(text::analyse(lang), Command::AnalyseFromHere));
        }
        ReplayView {
            tone: Tone::Step,
            title: match (record.tags.white.as_str(), record.tags.black.as_str()) {
                ("", "") => text::games_title(lang),
                (white, black) => format!(
                    "{} – {}",
                    if white.is_empty() { "?" } else { white },
                    if black.is_empty() { "?" } else { black }
                ),
            },
            status: result(record),
            board: board_view(position.board(), open.facing, &marks, &[], None),
            caption: progress(open.ply, game.ply_count()),
            headline: last
                .map(|i| line_text(&game.positions()[i], &game.moves()[i..=i], 1))
                .unwrap_or_default(),
            mark: sign(annotation.and_then(|a| a.nag)).to_string(),
            // The text's font has no arrow (the tutor's "+0.2 → −2.3").
            text: comment
                .map(|c| c.replace('→', "›"))
                .or_else(|| (at_end && !record.complete).then(|| text::replay_cut(lang)))
                .or_else(|| {
                    self.openings
                        .of_game(&game.positions()[..=open.ply])
                        .map(|o| o.name.clone())
                })
                .unwrap_or_default(),
            steps: Some((open.ply > 0, !at_end)),
            main: (!session.board_lost()).then_some(0),
            actions,
            ..ReplayView::empty(Command::CloseGames)
        }
    }

    /// The game replayed on the board: the position to set up, the move to play, a board to put
    /// right, or the end.
    pub(crate) fn replay_view(&self, session: &Session) -> ReplayView {
        let lang = self.language();
        let open = self.games.as_ref().and_then(|l| l.open.as_ref());
        let game = session.game();
        let position = game.current();
        let plies = game.ply_count();
        let total = open.map_or(plies, |o| o.record.game.ply_count());
        let take_over = || vec![Action::new(text::take_over(lang), Command::TakeOver)];
        let view = ReplayView {
            tone: Tone::Fix,
            status: progress(plies, total),
            board: board_view(position.board(), session.human(), &[], &[], None),
            ..ReplayView::empty(Command::CloseGames)
        };
        if session.board_lost() {
            return ReplayView {
                title: text::board_disconnected(lang),
                ..view
            };
        }
        if session.to_set_up() || session.corrections().is_some() {
            let fix = fix_view(lang, session, session.corrections().unwrap_or(&[]));
            let (title, note) = if session.to_set_up() {
                (text::replay_set_up(lang), text::replay_set_up_note(lang))
            } else {
                (fix.title, fix.hint)
            };
            return ReplayView {
                title,
                board: fix.board,
                fixes: fix.corrections,
                note,
                ..view
            };
        }
        match session.phase() {
            Phase::EngineMoveToPlay(m) => {
                let (from, to) = squares(m);
                let marks: Vec<(Square, Mark)> = [from, to]
                    .into_iter()
                    .flatten()
                    .map(|s| (s, Mark::Target))
                    .collect();
                let mover = position.turn();
                let san = femtochess_core::shakmaty::san::SanPlus::from_move(position.clone(), m);
                ReplayView {
                    tone: Tone::Play,
                    title: text::replay_play(lang),
                    status: progress(plies + 1, total),
                    board: board_view(position.board(), session.human(), &marks, &[], from.zip(to)),
                    caption: match mover {
                        Color::White => text::white(lang),
                        Color::Black => text::black(lang),
                    },
                    headline: figurine(&san.to_string(), mover),
                    from_to: from
                        .zip(to)
                        .map(|(from, to)| format!("{from} → {to}"))
                        .unwrap_or_default(),
                    text: text::spoken(lang, position, m),
                    actions: take_over(),
                    ..view
                }
            }
            _ => ReplayView {
                tone: Tone::Step,
                title: text::replay_end(lang),
                headline: open.map(|o| result(&o.record)).unwrap_or_default(),
                text: match (game.end(), open) {
                    (_, Some(open)) if !open.record.complete => text::replay_cut(lang),
                    _ => String::new(),
                },
                actions: if game.end().is_none() {
                    take_over()
                } else {
                    Vec::new()
                },
                ..view
            },
        }
    }
}

/// "9 / 61": the moves played, White's and Black's each counted.
fn progress(ply: usize, total: usize) -> String {
    format!("{ply} / {total}")
}

/// "23 Dec 2026 · Ruy Lopez": the date as far as it is known, then the opening, else the event.
fn detail(lang: Language, record: &Record) -> String {
    let mut date = record.tags.date.split('.').map(|n| n.parse::<u16>().ok());
    let (year, month, day) = (
        date.next().flatten(),
        date.next().flatten().filter(|m| (1..=12).contains(m)),
        date.next().flatten().filter(|d| (1..=31).contains(d)),
    );
    let date = match (year, month, day) {
        (Some(year), Some(month), Some(day)) => text::game_date(lang, year, month as u8, day as u8),
        (Some(year), _, _) => year.to_string(),
        _ => String::new(),
    };
    let about = record.tags.opening.as_ref().unwrap_or(&record.tags.event);
    [date.as_str(), about.as_str()]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" · ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{View, view};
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
        assert!(ui.games.is_none());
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
        assert!((0..4).all(|ply| !ui.tutor_judging(ply)));
    }
}
