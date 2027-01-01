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
use crate::board::{board_view, squares_of};
use crate::command::{GamesCommand, ReplayCommand};
use crate::game::fix_view;
use crate::navigation::Touch;
use crate::rating::{GUEST, PLAYER};
use crate::vintage::{RowSide, VintageItem, VintageRow};
use crate::{
    Account, Action, BoardView, Choice, Command, CorrectionLine, Language, Mark, Ui, View,
    figurine, text,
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
    Share(String),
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
    Share(Result<String, crate::sharing::ReadError>),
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
    file: String,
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
    /// The family of the current position, below the instruction during opening practice.
    pub opening: Option<String>,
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
            opening: None,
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

    /// A row touched: its game, from its first position, or its file's games to read. `account`
    /// tells which side was the player's.
    fn pick(&mut self, i: usize, account: &Account) -> Option<GamesRequest> {
        let entry = self.entries().get(i)?.clone();
        if entry.several && self.file.is_none() {
            self.file = Some(OpenFile {
                name: entry.file,
                entries: Vec::new(),
                next: Some(0),
            });
            return self.more();
        }
        let record = entry.record?;
        let black = record.tags.black.as_str();
        let user = matches!(account, Account::SignedIn { user } if user == black);
        let facing = if [PLAYER, GUEST].contains(&black) || user {
            Color::Black
        } else {
            Color::White
        };
        self.open = Some(Open {
            file: entry.file,
            record,
            ply: 0,
            facing,
            on_board: false,
        });
        None
    }

    fn entries(&self) -> &[Entry] {
        self.file.as_ref().map_or(&self.entries, |f| &f.entries)
    }
}

impl Ui {
    /// The card's answer to a [`GamesRequest`]: what to read next, if anything.
    pub(crate) fn on_games(&mut self, news: GamesNews) -> Option<GamesRequest> {
        // The opening's name of the games whose PGN does not give it.
        let openings = &self.card.openings;
        let named = |mut entry: Entry| {
            if let Some(record) = entry.record.as_mut().map(Arc::make_mut)
                && record.tags.opening.is_none()
                && let Some(opening) = openings.of_game(record.game.positions())
            {
                record.tags.opening = Some(opening.name.clone());
            }
            entry
        };
        let library = self.stack.games.as_mut()?;
        match news {
            GamesNews::Share(answer) => self.offer_saved(answer),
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

    /// A command of the games' screens, while they are open.
    pub(crate) fn games_command(&mut self, command: GamesCommand, touch: &mut Touch<'_>) {
        let (session, now) = (&mut *touch.session, touch.now);
        let applied = &mut touch.applied;
        let gaia = self.offers(Opponent::Strong);
        let share = self.share_file();
        let Some(library) = self.stack.games.as_mut() else {
            return;
        };
        match command {
            GamesCommand::ShareGame => applied.games = share.map(GamesRequest::Share),
            GamesCommand::GamesTab(tab) => {
                if library.tab != tab {
                    library.tab = tab;
                    library.entries.clear();
                    applied.games = library.more();
                }
            }
            GamesCommand::MoreGames => applied.games = library.more(),
            GamesCommand::PickGame(i) => applied.games = library.pick(i, &self.lichess.account),
            GamesCommand::StepBack => {
                if let Some(open) = library.open.as_mut() {
                    open.ply = open.ply.saturating_sub(1);
                }
            }
            GamesCommand::StepForward => {
                if let Some(open) = library.open.as_mut() {
                    open.ply = (open.ply + 1).min(open.record.game.ply_count());
                }
            }
            GamesCommand::ReplayOnBoard => {
                if !session.board_lost()
                    && let Some(open) = library.open.as_mut()
                {
                    // From the last move there is nothing to replay: from the first.
                    if open.ply == open.record.game.ply_count() {
                        open.ply = 0;
                    }
                    open.on_board = true;
                    applied.effects =
                        session.start_replay(&open.record.game, open.ply, open.facing, now);
                    self.show_game();
                }
            }
            GamesCommand::AnalyseFromHere => {
                if gaia
                    && let Some(open) = library.open.clone()
                    && !open.record.game.positions()[open.ply]
                        .legal_moves()
                        .is_empty()
                {
                    self.stack.games = None;
                    applied.effects =
                        self.analyse_game(session, &open.record.game, open.ply, open.facing, now);
                }
            }
        }
    }

    /// A command to the game replayed on the board, whether the card's lists are open under it
    /// or not (a browser replays one too).
    pub(crate) fn replay_command(&mut self, command: ReplayCommand, touch: &mut Touch<'_>) {
        let (session, now) = (&mut *touch.session, touch.now);
        touch.applied.effects = match command {
            ReplayCommand::CloseGames => self.close_games(session, now),
            ReplayCommand::TakeOver if session.replaying() && session.game().end().is_none() => {
                session.set_cadence(self.prefs.game_cadence());
                let effects = session.take_over(self.playing_mode(), now);
                self.stack.games = None;
                self.show_game();
                effects
            }
            ReplayCommand::TakeOver => Vec::new(),
        };
    }

    /// The preferences' mode for a game against the engine: Gaia watching gives way to playing.
    pub(crate) fn playing_mode(&self) -> Mode {
        match self.prefs.mode {
            mode if mode.watching() => Mode::Normal,
            mode => mode,
        }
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
        self.close_analysis();
        self.show_game();
        session.analyse_from(game, ply, facing, now)
    }

    /// Back: from the board to the screen, from a game to its list, from a file's games to the
    /// files, then Home.
    fn close_games(&mut self, session: &mut Session, now: Duration) -> Vec<Effect> {
        if session.replaying() {
            // Where the board was in the game.
            let ply = session.game().ply_count();
            if let Some(open) = self.stack.games.as_mut().and_then(|l| l.open.as_mut()) {
                open.ply = ply;
                open.on_board = false;
            }
            let effects = session.leave(self.prefs.mode, now);
            self.enter_home(session);
            return effects;
        }
        if let Some(library) = self.stack.games.as_mut()
            && library.open.take().is_none()
            && library.file.take().is_none()
        {
            self.stack.games = None;
        }
        Vec::new()
    }

    /// The board was read: a game started or played on it shows, the lists closed; so does the
    /// new game that replaces one replayed.
    pub(crate) fn games_on_board(&mut self, session: &Session) {
        let replayed = self
            .stack
            .games
            .as_ref()
            .and_then(|l| l.open.as_ref())
            .is_some_and(|open| open.on_board);
        if !session.replaying() && (replayed || self.game_in_progress(session)) {
            self.stack.games = None;
        }
    }

    /// The lists, or the game stepped through on the screen.
    pub(crate) fn games_screen(&self, library: &Library, session: &Session) -> View {
        match &library.open {
            Some(open) => View::Replay(Box::new(self.step_view(session, open))),
            None => View::Games(self.list_view(library)),
        }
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

    fn share_file(&self) -> Option<String> {
        let library = self.stack.games.as_ref()?;
        let open = library.open.as_ref()?;
        (library.tab == GamesTab::Played
            && library.file.is_none()
            && !open.on_board
            && self.can_share_record(&open.record))
        .then(|| open.file.clone())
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
        if self.share_file().is_some() {
            actions.push(Action::new(lang.text("share-send"), Command::ShareGame));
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
                .map_or_default(|i| line_text(&game.positions()[i], &game.moves()[i..=i], 1)),
            mark: sign(annotation.and_then(|a| a.nag)).to_string(),
            // The text's font has no arrow (the tutor's "+0.2 → −2.3").
            text: comment
                .map(|c| c.replace('→', "›"))
                .or_else(|| (at_end && !record.complete).then(|| text::replay_cut(lang)))
                .or_else(|| {
                    self.card
                        .openings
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
        let open = self.stack.games.as_ref().and_then(|l| l.open.as_ref());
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
                        .map_or_default(|(from, to)| format!("{from} → {to}")),
                    text: text::spoken(lang, position, m),
                    actions: take_over(),
                    ..view
                }
            }
            _ => ReplayView {
                tone: Tone::Step,
                title: text::replay_end(lang),
                headline: open.map_or_default(|o| result(&o.record)),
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
mod tests;
