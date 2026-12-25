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
use femtochess_core::commands::Mode;
use femtochess_core::exercise::{Exercise, Help, News, Stage};
use femtochess_core::game::Game;
use femtochess_core::repertoire::{
    FromBook, Guide, Line, Lines, Progress, SharedBook, Source, Tree,
};
use femtochess_core::session::{Effect, Session};
use femtochess_core::shakmaty::{Board, Color, Position, Square};

use crate::analysis::line_text;
use crate::games::stem;
use crate::training::{
    TrainingChoice, TrainingView, fixing_view, position_view, said, show_last, show_move,
    show_piece,
};
use crate::vintage::{RowSide, VintageItem, VintageRow};
use crate::{Action, Applied, Choice, Command, GamesView, ReplayView, Tone, Ui, View, text};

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

/// A repertoire read.
#[derive(Clone, Debug)]
pub enum Opened {
    File(Arc<Tree>),
    Book(SharedBook),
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
}

impl Study {
    /// Something to train.
    fn ready(&self) -> bool {
        match &self.opened {
            Some(Opened::File(_)) => !self.lines.is_empty(),
            Some(Opened::Book(_)) => !self.nothing,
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
    /// The player's progress in their openings, as it was kept (its text), if any.
    pub fn set_repertoires(&mut self, kept: Option<&str>) {
        self.repertoires = kept.map(Progress::from_toml).unwrap_or_default();
    }

    /// The player's progress in their openings, to keep on the card.
    pub fn repertoires(&self) -> &Progress {
        &self.repertoires
    }

    /// The web worker has already parsed the file. Use the same line selection,
    /// physical board guidance and saved scores as the touchscreen.
    pub fn prepare_web_opening(&mut self, name: String, tree: Tree, side: Color) -> bool {
        if tree.is_empty() || tree.cut() || tree.others() != 0 || tree.lines(side).is_empty() {
            return false;
        }
        let lines = self.repertoires.opened_for(&name, &tree, side);
        self.show_web_game();
        self.repertoires.source = Some(Source::File(name.clone()));
        self.study = Some(Study {
            files: vec![name],
            opened: Some(Opened::File(Arc::new(tree))),
            lines: Arc::new(lines),
            ..Study::default()
        });
        true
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
            Source::Book(file) => self.books.name_of(file).to_string(),
        }
    }

    /// A line is being set up or played: the clock at rest stays away.
    pub(crate) fn opening_on_board(&self) -> bool {
        self.opening_line()
            .is_some_and(|line| line.stage() != Stage::Solved)
    }

    /// The line on the board.
    pub fn opening_line(&self) -> Option<&Exercise<Guide>> {
        self.study.as_ref()?.running.as_ref()
    }

    /// The card's answer to a [`RepertoireRequest`]: what to read next, if anything.
    pub fn on_repertoire(&mut self, news: RepertoireNews) -> Option<RepertoireRequest> {
        let study = self.study.as_mut()?;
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
                        Source::Book(file) => self.books.position(file).is_some(),
                    });
                let some = |file: &&str| *file != books::EMPTY;
                self.repertoires.source = kept
                    .or_else(|| study.files.first().cloned().map(Source::File))
                    .or_else(|| {
                        let chosen = self.prefs.book.as_deref().filter(some);
                        let chosen = chosen.filter(|file| self.books.position(file).is_some());
                        let mut all = self.books.iter().map(|b| b.file.as_str());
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

    #[expect(clippy::too_many_lines, reason = "to be split by #287")]
    pub(crate) fn opening_command(
        &mut self,
        session: &mut Session,
        command: Command,
        now: Duration,
        applied: &mut Applied,
    ) {
        if command == Command::OpenOpenings {
            self.study = Some(Study::default());
            applied.repertoire = Some(RepertoireRequest::Files);
            return;
        }
        let Some(study) = self.study.as_mut() else {
            return;
        };
        match command {
            Command::CloseOpenings => {
                if study.running.take().is_some() {
                    applied.effects = session.leave(self.prefs.mode, now);
                    self.enter_home(session);
                } else if study.list.take().is_none() || study.opened.is_none() {
                    self.study = None;
                }
            }
            Command::ChooseRepertoire => {
                study.list = Some(match self.repertoires.source {
                    Some(Source::Book(_)) => RepertoireTab::Books,
                    _ => RepertoireTab::Files,
                });
            }
            Command::RepertoireTab(tab) => study.list = Some(tab),
            Command::PickRepertoire(i) => {
                let source = match study.list {
                    Some(RepertoireTab::Files) => study.files.get(i).cloned().map(Source::File),
                    Some(RepertoireTab::Books) => {
                        self.books.get(i).map(|b| Source::Book(b.file.clone()))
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
            Command::OpeningSide(side) => {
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
            Command::OpeningShown(shown) => {
                self.repertoires.shown = shown;
                applied.repertoires_changed = true;
            }
            Command::NextLine => {
                let before = study.running.take();
                let first = before.is_none();
                match self.line(before.as_ref()) {
                    Some(line) => {
                        self.home = None;
                        self.set_up = false;
                        applied.effects = session.suspend(now);
                        if first {
                            session.turn_to(&line.expected(), line.player());
                        }
                        if let Some(study) = self.study.as_mut() {
                            study.running = Some(line);
                        }
                    }
                    None => {
                        if let Some(study) = self.study.as_mut() {
                            study.nothing = true;
                        }
                        if !first {
                            applied.effects = session.leave(self.prefs.mode, now);
                            self.enter_home(session);
                        }
                    }
                }
            }
            Command::OpeningHint | Command::OpeningMove => {
                if let Some(line) = study.running.as_mut() {
                    let news = if command == Command::OpeningHint {
                        line.hint()
                    } else {
                        line.solution()
                    };
                    (applied.effects, applied.repertoires_changed) = self.opening_news(news);
                }
            }
            Command::PlayOn => {
                if let Some(line) = study.running.as_ref()
                    && line.stage() == Stage::Solved
                    && line.game().end().is_none()
                {
                    let (game, side) = (line.game().clone(), line.player());
                    let mode = match self.prefs.mode {
                        mode if mode.watching() => Mode::Normal,
                        mode => mode,
                    };
                    session.set_cadence(self.prefs.game_cadence());
                    let orientation = session.orientation();
                    applied.effects = session.play_on(&game, side, orientation, mode, now);
                    self.study = None;
                    self.home = None;
                }
            }
            _ => {}
        }
    }

    /// The next line to ask for: the first due, after `before`.
    fn line(&mut self, before: Option<&Exercise<Guide>>) -> Option<Exercise<Guide>> {
        let study = self.study.as_ref()?;
        let progress = &self.repertoires;
        let (side, shown) = (progress.side(), progress.shown);
        let game: Option<&Game> = before.map(Exercise::game);
        match (study.opened.as_ref()?, progress.source.as_ref()?) {
            (Opened::File(tree), Source::File(name)) => {
                let just: Vec<Line> = match before.map(Exercise::script) {
                    Some(Guide::File(lines)) => lines.left().chain([lines.line()]).collect(),
                    _ => Vec::new(),
                };
                let order = progress.order(name, &study.lines, &just);
                Lines::start(tree.clone(), side, study.lines.clone(), order, game, shown)
            }
            (Opened::Book(book), _) => {
                self.rng ^= self.rng << 13;
                self.rng ^= self.rng >> 7;
                self.rng ^= self.rng << 17;
                FromBook::start(book.clone(), side, self.rng, game, shown)
            }
            _ => None,
        }
    }

    /// The board as it was last read, for the line on it, as time passes: what happened, and
    /// whether the progress changed. The starting position set up asks for the line from its
    /// first move; once a line is finished, for the next one from there.
    pub fn opening_follow(&mut self, session: &mut Session, now: Duration) -> (Vec<Effect>, bool) {
        let nothing = (Vec::new(), false);
        if session.board_lost() {
            return nothing;
        }
        let shown = self.repertoires.shown;
        let Some(running) = self.study.as_ref().and_then(|s| s.running.as_ref()) else {
            return nothing;
        };
        let restart = match running.stage() {
            Stage::SetUp if at_start(session) => {
                session.turn_to(&Board::new(), running.player());
                (running.game().ply_count() > 0).then(|| running.from_the_start(shown))
            }
            Stage::Solved if at_start(session) => {
                session.turn_to(&Board::new(), running.player());
                let before = running.clone();
                Some(
                    self.line(Some(&before))
                        .and_then(|line| line.from_the_start(shown)),
                )
            }
            _ => None,
        };
        let Some(running) = self.study.as_mut().and_then(|s| s.running.as_mut()) else {
            return nothing;
        };
        if let Some(Some(line)) = restart {
            *running = line;
        }
        let Some(seen) = session.board_seen(session.orientation()) else {
            return nothing;
        };
        let news = running.follow(&seen, now);
        self.opening_news(news)
    }

    fn opening_news(&mut self, news: Vec<News>) -> (Vec<Effect>, bool) {
        let mut changed = false;
        for news in &news {
            changed |= match news {
                // At once, whether the line is finished or not.
                News::Scored(false) => self.line_done(false),
                News::Solved => self.line_done(true),
                _ => false,
            };
        }
        let effects = news.iter().filter_map(said).map(Effect::Announce).collect();
        (effects, changed)
    }

    /// The line on the board is `finished`, or missed already: whether there is something to
    /// keep.
    fn line_done(&mut self, finished: bool) -> bool {
        let Some(study) = &self.study else {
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
    pub(crate) fn openings_view(&self, session: &Session) -> Option<View> {
        let study = self.study.as_ref()?;
        Some(match (&study.running, study.list) {
            (Some(line), _) => View::Replay(Box::new(self.line_view(session, line))),
            (None, Some(tab)) => View::Games(self.repertoires_view(study, tab)),
            (None, None) => View::Training(self.openings_start(study)),
        })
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
                .map(|s| self.source_name(s))
                .unwrap_or_default(),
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
                Some(Opened::Book(_)) => text::repertoire_no_line(lang),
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

    #[expect(clippy::too_many_lines, reason = "to be split by #287")]
    fn line_view(&self, session: &Session, line: &Exercise<Guide>) -> ReplayView {
        let lang = self.language();
        let back = Command::CloseOpenings;
        let game = line.game();
        let plies = game.ply_count();
        let hint = Action::new(text::hint(lang), Command::OpeningHint);
        let show = Action::new(text::opening_show(lang), Command::OpeningMove);
        if let Some(mut view) = fixing_view(lang, session, line, back) {
            match line.stage() {
                _ if session.board_lost() => {}
                Stage::SetUp => {
                    if let Some(Source::File(name)) = &self.repertoires.source
                        && let Some((_, known, all)) = self.repertoires.of_file(name)
                    {
                        view.status = format!("{known} / {all}");
                    }
                    let number = game.current().fullmoves().get();
                    // The opponent's last move is what changes, or the player's next one.
                    let theirs = line.another_reply();
                    let (title, note) = if plies == 0 {
                        (text::opening_set_up(lang), text::opening_from_start(lang))
                    } else if theirs {
                        let number = game.positions()[plies - 1].fullmoves().get();
                        (
                            text::opening_next_set_up(lang),
                            text::opening_back_reply(lang, number),
                        )
                    } else {
                        (
                            text::opening_next_set_up(lang),
                            text::opening_back_move(lang, number),
                        )
                    };
                    view.title = title;
                    view.note = note;
                }
                Stage::Wrong => {
                    view.title = text::opening_wrong(lang);
                    if view.fixes.len() < 3 {
                        view.text = text::puzzle_wrong_text(lang);
                    }
                    view.actions = vec![hint, show];
                }
                _ => {}
            }
            return view;
        }
        let mut view = position_view(session, line, back);
        let opening = self.openings.of_game(game.positions());
        let name = opening.map(|o| o.name.clone()).unwrap_or_default();
        let eco = opening.map(|o| o.eco.clone()).unwrap_or_default();
        let leave = Action::new(text::opening_leave(lang), back);
        // The player's last move, numbered, over its comment.
        let comment = |view: &mut ReplayView, ply: Option<usize>, text: Option<&str>| {
            if let (Some(ply), Some(text)) = (ply, text) {
                view.about = line_text(&game.positions()[ply], &game.moves()[ply..], 1);
                // The text's font has no arrow.
                view.text = text.replace('→', "›");
            }
        };
        match line.stage() {
            Stage::Reply(m) => {
                show_move(lang, session, line, &mut view, m);
                view.title = if plies == 0 || line.shown() {
                    text::replay_play(lang)
                } else {
                    text::puzzle_right(lang)
                };
                view.status = eco;
                comment(&mut view, plies.checked_sub(1), line.comment());
                view.actions = vec![leave];
            }
            Stage::Solved => {
                let (moves, missed) = line.score();
                view.tone = Tone::Good;
                view.title = text::opening_done(lang);
                let last = plies.saturating_sub(1);
                view.headline = line_text(&game.positions()[last], &game.moves()[last..], 1);
                view.text = match line.comment() {
                    Some(comment) => comment.replace('→', "›"),
                    None => name,
                };
                if !line.shown() {
                    view.status = format!("{} / {moves}", moves - missed);
                }
                if missed > 0 {
                    view.caption = text::opening_missed(lang, missed);
                    if matches!(line.script(), Guide::File(_)) {
                        // First: an opening's name can be long, and is cut at the end.
                        view.text = format!("{} {}", text::opening_again(lang), view.text);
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
            _ => {
                view.status = eco;
                if let (Help::Move, Some(m)) = (line.help(), line.answer()) {
                    show_move(lang, session, line, &mut view, m);
                    view.title = text::replay_play(lang);
                    if let Some(comment) = line.answer_comment() {
                        view.text = comment.replace('→', "›");
                    }
                    view.actions = vec![leave];
                } else {
                    view.title = text::opening_your_move(lang);
                    show_last(lang, line, &mut view);
                    view.text = name;
                    if let Some(other) = line.other() {
                        view.about = line_text(game.current(), &[other], 1);
                        view.text = text::opening_other(lang);
                    }
                    if line.help() == Help::Piece {
                        view.about = String::new();
                        show_piece(lang, session, line, &mut view);
                    }
                    view.actions = vec![hint, show];
                }
            }
        }
        view
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Opponent, view};
    use femtochess_core::board::codes_from_board;
    use femtochess_core::books::Books;
    use femtochess_core::openings::Openings;
    use femtochess_core::preferences::Preferences;
    use femtochess_core::repertoire::BookMoves;
    use femtochess_core::session::{Announcement, Settings};
    use femtochess_core::shakmaty::san::San;
    use femtochess_core::shakmaty::{Chess, Move};
    use std::sync::Mutex;

    const EN: crate::Language = crate::Language::En;

    const ITALIAN: &str = "1. e4 e5 2. Nf3 Nc6 3. Bc4 Nf6 ( 3... Bc5 4. c3 ) \
        4. Ng5 { Attacks f7 a second time. } d5 5. exd5 Na5 ( 5... Nxd5 6. Nxf7 ) 6. Bb5+ *";

    fn t(s: u64) -> Duration {
        Duration::from_secs(s)
    }

    /// A book of one move, for White.
    #[derive(Debug)]
    struct One;

    impl BookMoves for One {
        fn moves(&mut self, position: &Chess) -> Vec<(Move, u16)> {
            let e4 = "e4".parse::<San>().expect("san");
            let start = position == &Chess::default();
            let m = e4.to_move(position).ok().filter(|_| start);
            m.into_iter().map(|m| (m, 1)).collect()
        }
    }

    struct Table {
        s: Session,
        ui: Ui,
        at: u64,
        side: Orientation,
        changed: u32,
    }

    impl Table {
        fn new(side: Orientation) -> Table {
            let available = vec![Opponent::HumanLike, Opponent::Strong];
            let mut ui = Ui::new(Preferences::default(), available, 1);
            ui.set_books(Books::from_ini(
                "[a-nobook.bin]\nlarge = No_book\n[h-varied.bin]\nlarge = Varied\n",
            ));
            ui.set_openings(
                Openings::from_tsv(
                    "C50\tItalian Game\t1. e4 e5 2. Nf3 Nc6 3. Bc4\n\
                     C55\tItalian Game: Two Knights Defense\t1. e4 e5 2. Nf3 Nc6 3. Bc4 Nf6\n",
                )
                .0,
            );
            let mut table = Table {
                s: Session::new(Settings::default()),
                ui,
                at: 0,
                side,
                changed: 0,
            };
            table.show(&Board::new());
            table
        }

        /// A command, and the card's answers.
        fn run(&mut self, command: Command, files: &[&str]) {
            let applied = self.ui.apply(&mut self.s, command, t(self.at));
            self.changed += u32::from(applied.repertoires_changed);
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
                                let tree = Tree::read(ITALIAN.as_bytes()).expect("read");
                                Opened::File(Arc::new(tree))
                            }
                            Source::Book(_) => Opened::Book(Arc::new(Mutex::new(One))),
                        };
                        RepertoireNews::Opened(source, opened)
                    }
                });
            }
        }

        /// The board shows this, for a while.
        fn show(&mut self, board: &Board) -> Vec<Effect> {
            self.at += 10;
            let codes = codes_from_board(board, self.side);
            let mut effects = self.s.on_board(&codes, t(self.at));
            self.ui.on_board(&self.s);
            for _ in 0..2 {
                let (more, changed) = self.ui.opening_follow(&mut self.s, t(self.at));
                effects.extend(more);
                self.changed += u32::from(changed);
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
        table.ui.set_books(Books::default());
        table.run(Command::OpenOpenings, &[]);
        assert!(matches!(table.list().items[..], [VintageItem::Note(_)]));
        table.run(Command::CloseOpenings, &[]);
        assert!(matches!(table.view(), View::Home(_)));
    }

    /// A line on the board, a mistake, the next line from where they part, then the first one
    /// again from the starting position.
    #[test]
    fn lines_on_the_board() {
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
        assert_eq!(table.ui.opening_lights(), Some(Vec::new()));
        table.play("e4");
        let v = table.shown();
        assert_eq!((v.tone, v.headline.as_str()), (Tone::Play, "e5"));
        assert_eq!(v.title, text::puzzle_right(EN));
        table.as_expected();
        table.play("Nf3");
        table.as_expected();
        table.play("Bc4");
        table.as_expected();
        let v = table.shown();
        assert_eq!(
            (v.status.as_str(), v.caption, v.headline.as_str()),
            ("C55", text::puzzle_black_played(EN), "♞f6")
        );
        assert_eq!(v.text, "Italian Game: Two Knights Defense");

        table.play("d3");
        let v = table.shown();
        assert_eq!(
            (v.tone, v.title, v.fixes.len()),
            (Tone::Fix, text::opening_wrong(EN), 2)
        );
        assert_eq!(table.changed, 1, "missed at once");
        table.as_expected();
        table.run(Command::OpeningHint, &[]);
        assert_eq!(table.ui.opening_lights(), Some(vec![Square::F3]));
        table.run(Command::OpeningMove, &[]);
        let v = table.shown();
        assert_eq!((v.tone, v.from_to.as_str()), (Tone::Play, "f3 → g5"));
        assert_eq!(v.text, "Attacks f7 a second time.");
        table.play("Ng5");
        let v = table.shown();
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
        assert_eq!(
            v.text,
            format!(
                "{} Italian Game: Two Knights Defense",
                text::opening_again(EN)
            )
        );
        assert_eq!(commands(&v), [Command::PlayOn, Command::NextLine]);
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
        again.ui.set_repertoires(Some(&kept));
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
        assert!(effects.iter().any(|e| matches!(e, Effect::Search { .. })));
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
}
