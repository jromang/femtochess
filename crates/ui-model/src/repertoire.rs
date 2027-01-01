//! The openings' screens (#101): the repertoire (a PGN file of the card, with its variations, or
//! an opening book), the side played, the moves found from memory or shown; then its lines, one
//! after the other, on the board: the position to set up, the move to find, the reply to play,
//! the line finished.
//!
//! The application reads the card: a command asks with a [`RepertoireRequest`], the answer comes
//! back through [`Ui::on_repertoire`], which may ask for more. While a line is on the board the
//! session is suspended, as for the puzzles: its board is read here ([`Ui::opening_follow`]).

use std::sync::Arc;
use std::time::Duration;

use femtochess_core::board::Orientation;
use femtochess_core::books;
use femtochess_core::exercise::{Exercise, Help, News, Stage, Unread};
use femtochess_core::game::Game;
use femtochess_core::repertoire::{FromBook, Guide, Line, Lines, Progress, Source, Tree};
use femtochess_core::session::{Effect, Session};
use femtochess_core::shakmaty::{Board, Chess, Color, Move, Position, Square};

use crate::analysis::line_text;
use crate::command::OpeningCommand;
use crate::games::stem;
use crate::navigation::Touch;
use crate::training::{
    TrainingChoice, TrainingView, fixing_view, position_view, said, show_last, show_move,
    show_piece,
};
use crate::vintage::{RowSide, VintageItem, VintageRow};
use crate::{
    Action, Applied, Choice, Command, GamesView, Language, ReplayView, Tone, Ui, View, text,
};

/// The two lists.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RepertoireTab {
    /// The player's PGN files.
    #[default]
    Files,
    /// The card's opening books.
    Books,
}

/// What the screens need read from the card.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RepertoireRequest {
    /// The names of the PGN files.
    Files,
    /// What is trained: a file whole, a book opened.
    Open(Source),
}

/// What the card holds.
#[derive(Clone, Debug)]
pub enum RepertoireNews {
    Files(Vec<String>),
    Opened(Source, Opened),
}

/// A position to look up in the opening book trained, by its file's name.
#[derive(Clone, Debug, PartialEq)]
pub struct BookRequest {
    pub book: String,
    pub position: Chess,
}

/// The book's moves there, with their weights: none when it has none, or cannot be read.
#[derive(Clone, Debug)]
pub struct BookNews {
    pub request: BookRequest,
    pub moves: Vec<(Move, u16)>,
}

/// A repertoire read.
#[derive(Clone, Debug)]
pub enum Opened {
    File(Arc<Tree>),
    /// It stays with the host, which reads it a position at a time ([`BookRequest`]).
    Book,
    /// It is not there, or not what it should be.
    Unreadable,
}

/// The openings' screens, while they are open.
#[derive(Clone, Debug, Default)]
pub(crate) struct Study {
    /// The PGN files on the card, by name.
    files: Vec<String>,
    /// The list is open, on this tab.
    list: Option<RepertoireTab>,
    opened: Option<Opened>,
    /// The file's lines for the side played.
    lines: Arc<Vec<Line>>,
    /// The book has no move for the side played: said until another choice.
    nothing: bool,
    /// The line on the board.
    running: Option<Exercise<Guide>>,
    /// The line being drawn from the book, while what it takes is read.
    drawing: Option<Drawing>,
}

/// A line being drawn from a book.
#[derive(Clone, Debug)]
struct Drawing {
    script: FromBook,
    /// After this one, from another reply on the way; else from the first move.
    before: Option<Game>,
    then: Then,
}

/// What a line drawn is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Then {
    /// The first line on the board, or the next one.
    Next,
    /// The board shows the starting position: from there, in place of the line on it.
    FromStart,
}

impl Study {
    /// Something to train.
    fn ready(&self) -> bool {
        match &self.opened {
            Some(Opened::File(_)) => !self.lines.is_empty(),
            Some(Opened::Book) => !self.nothing,
            Some(Opened::Unreadable) | None => false,
        }
    }
}

/// Whether the board shows the starting position, whichever way it is turned.
fn at_start(session: &Session) -> bool {
    [Orientation::WhiteBottom, Orientation::BlackBottom]
        .into_iter()
        .any(|o| session.board_seen(o) == Some(Board::new()))
}

impl Ui {
    /// The player's progress in their openings, to keep on the card.
    pub fn repertoires(&self) -> &Progress {
        &self.repertoires
    }

    /// The web worker has already parsed the file. Use the same line selection,
    /// physical board guidance and saved scores as the touchscreen.
    pub(crate) fn prepare_web_opening(&mut self, name: String, tree: Tree, side: Color) {
        if !tree.trains(side) {
            return;
        }
        let lines = self.repertoires.opened_for(&name, &tree, side);
        self.show_web_game();
        self.repertoires.source = Some(Source::File(name.clone()));
        self.stack.openings = Some(Study {
            files: vec![name],
            opened: Some(Opened::File(Arc::new(tree))),
            lines: Arc::new(lines),
            ..Study::default()
        });
    }

    /// The openings' line on Home: what is trained.
    pub(crate) fn openings_tile(&self) -> String {
        match &self.repertoires.source {
            Some(source) => self.source_name(source),
            None => text::openings_detail(self.language()),
        }
    }

    fn source_name(&self, source: &Source) -> String {
        match source {
            Source::File(name) => stem(name).to_string(),
            Source::Book(file) => self.card.books.name_of(file).to_string(),
        }
    }

    /// A line is being set up or played: the clock at rest stays away.
    pub(crate) fn opening_on_board(&self) -> bool {
        self.opening_line()
            .is_some_and(|line| line.stage() != Stage::Solved)
    }

    /// The line on the board.
    pub fn opening_line(&self) -> Option<&Exercise<Guide>> {
        self.stack.openings.as_ref()?.running.as_ref()
    }

    /// The card's answer to a [`RepertoireRequest`]: what to read next, if anything.
    pub(crate) fn on_repertoire(&mut self, news: RepertoireNews) -> Option<RepertoireRequest> {
        let study = self.stack.openings.as_mut()?;
        match news {
            RepertoireNews::Files(mut files) => {
                files.sort_by_key(|name| name.to_lowercase());
                study.files = files;
                // The one trained last; else a file of the player's, else the book chosen for
                // the engines, or the first one.
                let kept = self
                    .repertoires
                    .source
                    .take()
                    .filter(|source| match source {
                        Source::File(name) => study.files.contains(name),
                        Source::Book(file) => self.card.books.position(file).is_some(),
                    });
                let some = |file: &&str| *file != books::EMPTY;
                self.repertoires.source = kept
                    .or_else(|| study.files.first().cloned().map(Source::File))
                    .or_else(|| {
                        let chosen = self.prefs.book.as_deref().filter(some);
                        let chosen = chosen.filter(|file| self.card.books.position(file).is_some());
                        let mut all = self.card.books.iter().map(|b| b.file.as_str());
                        let file = chosen.or_else(|| all.find(some))?;
                        Some(Source::Book(file.to_string()))
                    });
                match &self.repertoires.source {
                    Some(source) => return Some(RepertoireRequest::Open(source.clone())),
                    // Nothing yet: the list says where to put files.
                    None => study.list = Some(RepertoireTab::Files),
                }
            }
            // Another one was chosen meanwhile.
            RepertoireNews::Opened(source, _)
                if self.repertoires.source.as_ref() != Some(&source) => {}
            RepertoireNews::Opened(source, opened) => {
                if let (Source::File(name), Opened::File(tree)) = (&source, &opened) {
                    study.lines = Arc::new(self.repertoires.opened(name, tree));
                }
                study.opened = Some(opened);
            }
        }
        None
    }

    /// A command of the openings' screens, while they are open.
    pub(crate) fn opening_command(&mut self, command: OpeningCommand, touch: &mut Touch<'_>) {
        let (session, now) = (&mut *touch.session, touch.now);
        let applied = &mut touch.applied;
        let Some(study) = self.stack.openings.as_mut() else {
            return;
        };
        match command {
            OpeningCommand::CloseOpenings => {
                study.drawing = None;
                if study.running.take().is_some() {
                    applied.effects = session.leave(self.prefs.mode, now);
                    self.enter_home(session);
                } else if study.list.take().is_none() || study.opened.is_none() {
                    self.stack.openings = None;
                }
            }
            OpeningCommand::ChooseRepertoire => {
                study.list = Some(match self.repertoires.source {
                    Some(Source::Book(_)) => RepertoireTab::Books,
                    _ => RepertoireTab::Files,
                });
            }
            OpeningCommand::RepertoireTab(tab) => study.list = Some(tab),
            OpeningCommand::PickRepertoire(i) => self.pick_repertoire(i, applied),
            OpeningCommand::OpeningSide(side) => {
                let tree = match &study.opened {
                    Some(Opened::File(tree)) => Some(tree.clone()),
                    _ => None,
                };
                study.nothing = false;
                self.repertoires.set_side(side, tree.as_deref());
                if let Some(tree) = tree {
                    study.lines = Arc::new(tree.lines(side));
                }
                applied.repertoires_changed = true;
            }
            OpeningCommand::OpeningShown(shown) => {
                self.repertoires.shown = shown;
                applied.repertoires_changed = true;
            }
            OpeningCommand::NextLine => *applied = self.next_line(session, now),
            OpeningCommand::OpeningHint | OpeningCommand::OpeningMove => {
                if let Some(line) = study.running.as_mut() {
                    let news = if command == OpeningCommand::OpeningHint {
                        line.hint()
                    } else {
                        line.solution()
                    };
                    *applied = self.opening_news(news);
                }
            }
            OpeningCommand::PlayOn => {
                if let Some(line) = study.running.as_ref()
                    && line.stage() == Stage::Solved
                    && line.game().end().is_none()
                {
                    let (game, side) = (line.game().clone(), line.player());
                    session.set_cadence(self.prefs.game_cadence());
                    let orientation = session.orientation();
                    applied.effects =
                        session.play_on(&game, side, orientation, self.playing_mode(), now);
                    self.stack.openings = None;
                    self.show_game();
                }
            }
        }
    }

    /// A row of the list: what it names is trained, once the card has given it.
    fn pick_repertoire(&mut self, i: usize, applied: &mut Applied) {
        let Some(study) = self.stack.openings.as_mut() else {
            return;
        };
        let source = match study.list {
            Some(RepertoireTab::Files) => study.files.get(i).cloned().map(Source::File),
            Some(RepertoireTab::Books) => {
                let book = self.card.books.get(i);
                book.map(|b| Source::Book(b.file.clone()))
            }
            None => None,
        };
        if let Some(source) = source {
            *study = Study {
                files: std::mem::take(&mut study.files),
                ..Study::default()
            };
            self.repertoires.source = Some(source.clone());
            applied.repertoires_changed = true;
            applied.repertoire = Some(RepertoireRequest::Open(source));
        }
    }

    /// The first line on the board, or the next one: the file's first due, or one drawn from the
    /// book.
    fn next_line(&mut self, session: &mut Session, now: Duration) -> Applied {
        let Some(study) = self.stack.openings.as_ref() else {
            return Applied::default();
        };
        let before = study.running.clone();
        if let Some(Opened::Book) = study.opened {
            let before = before.map(|line| line.game().clone());
            return self.draw_line(before, Then::Next, session, now);
        }
        let line = self.due(before.as_ref());
        Applied {
            effects: self.on_the_board(line, session, now),
            ..Applied::default()
        }
    }

    /// The next line on the board: the session is suspended while it lasts. None: there is
    /// nothing to train.
    fn on_the_board(
        &mut self,
        line: Option<Exercise<Guide>>,
        session: &mut Session,
        now: Duration,
    ) -> Vec<Effect> {
        let Some(study) = self.stack.openings.as_mut() else {
            return Vec::new();
        };
        let first = study.running.is_none();
        study.nothing = line.is_none();
        study.running = line;
        match &study.running {
            Some(line) => {
                let effects = session.suspend(now);
                if first {
                    session.turn_to(&line.expected(), line.player());
                }
                self.show_game();
                effects
            }
            None if first => Vec::new(),
            None => {
                let effects = session.leave(self.prefs.mode, now);
                self.enter_home(session);
                effects
            }
        }
    }

    /// The file's next line to ask for: the first due, after `before`.
    fn due(&self, before: Option<&Exercise<Guide>>) -> Option<Exercise<Guide>> {
        let study = self.stack.openings.as_ref()?;
        let progress = &self.repertoires;
        let (Opened::File(tree), Source::File(name)) =
            (study.opened.as_ref()?, progress.source.as_ref()?)
        else {
            return None;
        };
        let just: Vec<Line> = match before.map(Exercise::script) {
            Some(Guide::File(lines)) => lines.left().chain([lines.line()]).collect(),
            _ => Vec::new(),
        };
        let order = progress.order(name, &study.lines, &just);
        let (lines, game) = (study.lines.clone(), before.map(Exercise::game));
        Lines::start(
            tree.clone(),
            progress.side(),
            lines,
            order,
            game,
            progress.shown,
        )
    }

    /// Draws a line from the book: what it takes is read a position at a time.
    fn draw_line(
        &mut self,
        before: Option<Game>,
        then: Then,
        session: &mut Session,
        now: Duration,
    ) -> Applied {
        let script = FromBook::new(self.repertoires.side(), self.random.draw());
        if let Some(study) = self.stack.openings.as_mut() {
            study.drawing = Some(Drawing {
                script,
                before,
                then,
            });
        }
        self.go_on_drawing(session, now)
    }

    fn go_on_drawing(&mut self, session: &mut Session, now: Duration) -> Applied {
        let shown = self.repertoires.shown;
        let study = self.stack.openings.as_mut();
        let Some((study, drawing)) = study.and_then(|s| s.drawing.take().map(|d| (s, d))) else {
            return Applied::default();
        };
        match drawing.script.start(drawing.before.as_ref(), shown) {
            Err(Unread(position)) => {
                study.drawing = Some(drawing);
                Applied {
                    book: self.in_the_book(*position),
                    ..Applied::default()
                }
            }
            Ok(line) => Applied {
                effects: match drawing.then {
                    Then::Next => self.on_the_board(line, session, now),
                    Then::FromStart => {
                        if line.is_some() {
                            study.running = line;
                        }
                        Vec::new()
                    }
                },
                ..Applied::default()
            },
        }
    }

    /// What to read of the book trained.
    fn in_the_book(&self, position: Chess) -> Option<BookRequest> {
        match &self.repertoires.source {
            Some(Source::Book(book)) => Some(BookRequest {
                book: book.clone(),
                position,
            }),
            _ => None,
        }
    }

    /// The card's answer to a [`BookRequest`]: nothing when another repertoire was chosen
    /// meanwhile.
    pub(crate) fn on_book(
        &mut self,
        session: &mut Session,
        news: BookNews,
        now: Duration,
    ) -> Applied {
        let BookRequest { book, position } = news.request;
        let trained = self.repertoires.source == Some(Source::Book(book));
        let Some(study) = self.stack.openings.as_mut().filter(|_| trained) else {
            return Applied::default();
        };
        if let Some(drawing) = study.drawing.as_mut() {
            drawing.script.learn(position, news.moves);
            return self.go_on_drawing(session, now);
        }
        let Some(line) = study.running.as_mut() else {
            return Applied::default();
        };
        let news = line.told(|guide| guide.learn(position, news.moves));
        self.opening_news(news)
    }

    /// The board as it was last read, for the line on it, as time passes: what happened, and
    /// whether the progress changed. The starting position set up asks for the line from its
    /// first move; once a line is finished, for the next one from there.
    pub(crate) fn opening_follow(&mut self, session: &mut Session, now: Duration) -> Applied {
        let nothing = Applied::default();
        let study = self.stack.openings.as_ref();
        let running = study
            .filter(|study| study.drawing.is_none() && !session.board_lost())
            .and_then(|study| study.running.as_ref());
        let Some(running) = running else {
            return nothing;
        };
        let stage = running.stage();
        let begins = stage == Stage::SetUp || stage == Stage::Solved;
        if begins && at_start(session) {
            session.turn_to(&Board::new(), running.player());
            if stage == Stage::Solved || running.game().ply_count() > 0 {
                if let Guide::Book(_) = running.script() {
                    return self.draw_line(None, Then::FromStart, session, now);
                }
                let line = match stage {
                    Stage::Solved => self.due(Some(running)),
                    _ => Some(running.clone()),
                };
                let shown = self.repertoires.shown;
                if let Some(line) = line.and_then(|line| line.from_the_start(shown))
                    && let Some(study) = self.stack.openings.as_mut()
                {
                    study.running = Some(line);
                }
            }
        }
        let study = self.stack.openings.as_mut();
        let Some(running) = study.and_then(|study| study.running.as_mut()) else {
            return nothing;
        };
        let Some(seen) = session.board_seen(session.orientation()) else {
            return nothing;
        };
        let news = running.follow(&seen, now);
        self.opening_news(news)
    }

    fn opening_news(&mut self, news: Vec<News>) -> Applied {
        let mut applied = Applied::default();
        for news in news {
            match news {
                // At once, whether the line is finished or not.
                News::Scored(false) => applied.repertoires_changed |= self.line_done(false),
                News::Solved => applied.repertoires_changed |= self.line_done(true),
                News::Unread(position) => {
                    applied.book = self.in_the_book(position);
                    continue;
                }
                _ => {}
            }
            applied.effects.extend(said(&news).map(Effect::Announce));
        }
        applied
    }

    /// The line on the board is `finished`, or missed already: whether there is something to
    /// keep.
    fn line_done(&mut self, finished: bool) -> bool {
        let Some(study) = &self.stack.openings else {
            return false;
        };
        let (Some(running), Some(Source::File(name))) =
            (&study.running, self.repertoires.source.clone())
        else {
            return false;
        };
        let Guide::File(lines) = running.script() else {
            return false;
        };
        let progress = &mut self.repertoires;
        if finished {
            for left in lines.left() {
                progress.seen(&name, left, &study.lines);
            }
        }
        if running.shown() {
            progress.seen(&name, lines.line(), &study.lines);
        } else {
            let known = finished && !running.failed();
            progress.score(&name, lines.line(), known, &study.lines);
        }
        true
    }

    /// The squares the board's lights show for the line.
    pub fn opening_lights(&self) -> Option<Vec<Square>> {
        Some(self.opening_line()?.lights())
    }

    /// The openings' screen, while one is open.
    pub(crate) fn openings_screen(&self, study: &Study, session: &Session) -> View {
        match (&study.running, study.list) {
            (Some(line), _) => View::Replay(Box::new(self.line_view(session, line))),
            (None, Some(tab)) => View::Games(self.repertoires_view(study, tab)),
            (None, None) => View::Training(self.openings_start(study)),
        }
    }

    fn openings_start(&self, study: &Study) -> TrainingView {
        let lang = self.language();
        let progress = &self.repertoires;
        let (side, shown) = (progress.side(), progress.shown);
        let label = text::repertoire(lang);
        let known = match &progress.source {
            Some(Source::File(name)) => progress.of_file(name).filter(|_| study.ready()),
            _ => None,
        };
        TrainingView {
            title: text::openings(lang),
            status: String::new(),
            subject_label: match known {
                Some((_, known, all)) => {
                    format!("{label} · {}", text::repertoire_known(lang, known, all))
                }
                None => label,
            },
            subject: progress
                .source
                .as_ref()
                .map_or_default(|s| self.source_name(s)),
            choose: Command::ChooseRepertoire,
            choices: [
                TrainingChoice::new(
                    text::opening_side(lang),
                    [
                        (
                            text::white(lang),
                            side.is_white(),
                            Command::OpeningSide(Color::White),
                        ),
                        (
                            text::black(lang),
                            side.is_black(),
                            Command::OpeningSide(Color::Black),
                        ),
                    ],
                ),
                TrainingChoice::new(
                    text::opening_moves(lang),
                    [
                        (
                            text::opening_from_memory(lang),
                            !shown,
                            Command::OpeningShown(false),
                        ),
                        (text::opening_show(lang), shown, Command::OpeningShown(true)),
                    ],
                ),
            ],
            start: text::start(lang),
            begin: Command::NextLine,
            note: match &study.opened {
                _ if study.ready() => String::new(),
                None => String::new(),
                Some(Opened::File(tree)) if !tree.is_empty() => text::repertoire_no_line(lang),
                Some(Opened::Book) => text::repertoire_no_line(lang),
                _ => text::repertoire_unreadable(lang),
            },
            back: Command::CloseOpenings,
        }
    }

    fn repertoires_view(&self, study: &Study, tab: RepertoireTab) -> GamesView {
        let lang = self.language();
        let row = |name: String, detail, source: Source, command| {
            let selected = self.repertoires.source.as_ref() == Some(&source);
            VintageItem::Row(VintageRow {
                name,
                detail,
                elo: String::new(),
                side: if selected {
                    RowSide::Chosen
                } else {
                    RowSide::None
                },
                selected,
                missing: false,
                command,
            })
        };
        let mut items: Vec<VintageItem> = match tab {
            RepertoireTab::Files => study
                .files
                .iter()
                .enumerate()
                .map(|(i, name)| {
                    let detail = match self.repertoires.of_file(name) {
                        Some((side, known, all)) => {
                            let side = match side {
                                Color::White => text::white(lang),
                                Color::Black => text::black(lang),
                            };
                            format!("{side} · {}", text::repertoire_known(lang, known, all))
                        }
                        None => text::repertoire_new(lang),
                    };
                    let source = Source::File(name.clone());
                    let command = Command::PickRepertoire(i);
                    row(stem(name).to_string(), detail, source, command)
                })
                .collect(),
            RepertoireTab::Books => self
                .card
                .books
                .iter()
                .enumerate()
                .filter(|(_, book)| book.file != books::EMPTY)
                .map(|(i, book)| {
                    let source = Source::Book(book.file.clone());
                    let command = Command::PickRepertoire(i);
                    row(book.name.clone(), String::new(), source, command)
                })
                .collect(),
        };
        if items.is_empty() {
            items.push(VintageItem::Note(match tab {
                RepertoireTab::Files => text::repertoire_no_files(lang),
                RepertoireTab::Books => text::no_books_on_card(lang),
            }));
        }
        let choice = |of, label| Choice {
            label,
            selected: tab == of,
            enabled: true,
        };
        GamesView {
            title: text::repertoire(lang),
            tabs: vec![
                choice(RepertoireTab::Files, text::games_files(lang)),
                choice(RepertoireTab::Books, text::repertoire_books(lang)),
            ],
            tab_commands: vec![
                Command::RepertoireTab(RepertoireTab::Files),
                Command::RepertoireTab(RepertoireTab::Books),
            ],
            items,
            key: format!("repertoires {tab:?}"),
            back: Command::CloseOpenings,
        }
    }

    fn line_view(&self, session: &Session, line: &Exercise<Guide>) -> ReplayView {
        let lang = self.language();
        let back = Command::CloseOpenings;
        let game = line.game();
        let plies = game.ply_count();
        let opening = self.card.openings.of_game(game.positions());
        let label = opening.map(|o| OpeningLabel::new(lang, &o.name));
        let family = label.as_ref().map(|name| name.family.to_owned());
        if let Some(mut view) = self.line_to_fix(session, line) {
            view.opening = family;
            return view;
        }
        let mut view = position_view(session, line, back);
        view.opening = family;
        let variation = label.and_then(|name| name.variation);
        if line.stage() != Stage::Solved
            && let Some(opening) = opening
        {
            view.status.clone_from(&opening.eco);
        }
        let leave = Action::new(text::opening_leave(lang), back);
        match line.stage() {
            Stage::Reply(m) => {
                show_move(lang, session, line, &mut view, m);
                view.title = if plies == 0 || line.shown() {
                    text::replay_play(lang)
                } else {
                    text::puzzle_right(lang)
                };
                // The player's last move, numbered, over its comment.
                if let (Some(last), Some(comment)) = (plies.checked_sub(1), line.comment()) {
                    view.about = line_text(&game.positions()[last], &game.moves()[last..], 1);
                    view.text = without_arrows(comment);
                }
                view.actions = vec![leave];
            }
            Stage::Solved => show_finished(lang, line, variation, &mut view),
            _ => {
                if let (Help::Move, Some(m)) = (line.help(), line.answer()) {
                    show_move(lang, session, line, &mut view, m);
                    view.title = text::replay_play(lang);
                    if let Some(comment) = line.answer_comment() {
                        view.text = without_arrows(comment);
                    }
                    view.actions = vec![leave];
                } else {
                    view.title = text::opening_your_move(lang);
                    show_last(lang, line, &mut view);
                    view.text = variation.map_or_default(str::to_owned);
                    if let Some(other) = line.other() {
                        view.about = line_text(game.current(), &[other], 1);
                        view.text = text::opening_other(lang);
                    }
                    if line.help() == Help::Piece {
                        view.about = String::new();
                        show_piece(lang, session, line, &mut view);
                    }
                    view.actions = help(lang);
                }
            }
        }
        view
    }

    /// The board lost, the line's position to set up, or a move to take back.
    fn line_to_fix(&self, session: &Session, line: &Exercise<Guide>) -> Option<ReplayView> {
        let lang = self.language();
        let mut view = fixing_view(lang, session, line, Command::CloseOpenings)?;
        match line.stage() {
            _ if session.board_lost() => {}
            Stage::SetUp => {
                if let Some(Source::File(name)) = &self.repertoires.source
                    && let Some((_, known, all)) = self.repertoires.of_file(name)
                {
                    view.status = format!("{known} / {all}");
                }
                let game = line.game();
                // The opponent's last move is what changes, or the player's next one.
                (view.title, view.note) = match game.ply_count().checked_sub(1) {
                    None => (text::opening_set_up(lang), text::opening_from_start(lang)),
                    Some(last) if line.another_reply() => {
                        let number = game.positions()[last].fullmoves().get();
                        let note = text::opening_back_reply(lang, number);
                        (text::opening_next_set_up(lang), note)
                    }
                    Some(_) => {
                        let number = game.current().fullmoves().get();
                        let note = text::opening_back_move(lang, number);
                        (text::opening_next_set_up(lang), note)
                    }
                };
            }
            Stage::Wrong => {
                view.title = text::opening_wrong(lang);
                if view.fixes.len() < 3 {
                    view.text = text::puzzle_wrong_text(lang);
                }
                view.actions = help(lang);
            }
            _ => {}
        }
        Some(view)
    }
}

/// A custom card may use colons for something other than separating a family and a variation.
struct OpeningLabel<'a> {
    family: &'a str,
    variation: Option<&'a str>,
}

impl<'a> OpeningLabel<'a> {
    fn new(lang: Language, name: &'a str) -> Self {
        if let Some((family, variation)) = name.split_once(": ")
            && let Some(local) = lang.opening_family(family)
        {
            return Self {
                family: local,
                variation: Some(variation),
            };
        }
        Self {
            family: lang.opening_family(name).unwrap_or(name),
            variation: None,
        }
    }
}

/// The buttons that help with the move to find.
fn help(lang: Language) -> Vec<Action> {
    vec![
        Action::new(text::hint(lang), Command::OpeningHint),
        Action::new(text::opening_show(lang), Command::OpeningMove),
    ]
}

/// The text's font has no arrow.
fn without_arrows(comment: &str) -> String {
    comment.replace('→', "›")
}

/// A comment on the final move takes priority over the variation.
fn show_finished(
    lang: Language,
    line: &Exercise<Guide>,
    variation: Option<&str>,
    view: &mut ReplayView,
) {
    let game = line.game();
    let (moves, missed) = line.score();
    view.tone = Tone::Good;
    view.title = text::opening_done(lang);
    let last = game.ply_count().saturating_sub(1);
    view.headline = line_text(&game.positions()[last], &game.moves()[last..], 1);
    view.text = line.comment().or(variation).map_or_default(without_arrows);
    if !line.shown() {
        view.status = format!("{} / {moves}", moves - missed);
    }
    if missed > 0 {
        view.caption = text::opening_missed(lang, missed);
        if matches!(line.script(), Guide::File(_)) {
            // A long comment may be cut at the end, so the instruction comes first.
            let again = text::opening_again(lang);
            view.text = if view.text.is_empty() {
                again
            } else {
                format!("{again} {}", view.text)
            };
        }
    }
    if game.end().is_none() {
        view.actions
            .push(Action::new(text::opening_play_on(lang), Command::PlayOn));
    }
    view.main = Some(view.actions.len());
    view.actions
        .push(Action::new(text::opening_next(lang), Command::NextLine));
}

#[cfg(test)]
mod tests;
