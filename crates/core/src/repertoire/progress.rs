//! What the player trains, and what they know of it: kept on the card.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use shakmaty::Color;

use super::{Line, Tree};
use crate::personal::{Problem, Record, by_name};

/// What the player trains.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Source {
    /// A PGN file of [`DIR`](super::DIR), by its name.
    File(String),
    /// A book of [`crate::books::DIR`], by its file's name.
    Book(String),
}

/// How a line went the last time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    /// All its moves found, without help nor mistake.
    Known,
    Missed,
    /// Its moves shown, or left for another line.
    Seen,
}

impl State {
    fn letter(self) -> char {
        match self {
            State::Known => 'k',
            State::Missed => 'm',
            State::Seen => 's',
        }
    }
}

/// What is kept of a file.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Kept {
    side: Color,
    /// Its lines for that side, and how many the player knows.
    lines: u32,
    known: u32,
    /// By line, how it went, and when: the exercises are counted, the time not being always
    /// known.
    done: BTreeMap<u64, (State, u32)>,
}

/// The player's openings: what they train, and the lines they know.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Progress {
    pub source: Option<Source>,
    /// The player's moves are shown, to learn them.
    pub shown: bool,
    /// The side played with a book.
    book_side: Color,
    files: BTreeMap<String, Kept>,
    /// The lines done so far.
    turn: u32,
}

impl Default for Progress {
    fn default() -> Progress {
        Progress {
            source: None,
            shown: false,
            book_side: Color::White,
            files: BTreeMap::new(),
            turn: 0,
        }
    }
}

impl Progress {
    /// The side played with what is chosen.
    pub fn side(&self) -> Color {
        match &self.source {
            Some(Source::File(name)) => self.files.get(name).map_or(Color::White, |k| k.side),
            _ => self.book_side,
        }
    }

    /// The side to play with what is chosen; `tree` is the file's.
    pub fn set_side(&mut self, side: Color, tree: Option<&Tree>) {
        match self.source.clone() {
            Some(Source::File(name)) => {
                if let Some(kept) = self.files.get_mut(&name) {
                    kept.side = side;
                }
                if let Some(tree) = tree {
                    self.opened(&name, tree);
                }
            }
            _ => self.book_side = side,
        }
    }

    /// A file as it was last seen: its side, the lines known, and all.
    pub fn of_file(&self, name: &str) -> Option<(Color, u32, u32)> {
        let kept = self.files.get(name)?;
        Some((kept.side, kept.known, kept.lines))
    }

    /// The file was read: its lines counted, those it no longer has forgotten. Its lines for
    /// the side played.
    pub fn opened(&mut self, name: &str, tree: &Tree) -> Vec<Line> {
        let side = self
            .files
            .get(name)
            .map(|k| k.side)
            .or(tree.side())
            .unwrap_or(Color::White);
        self.opened_for(name, tree, side)
    }

    /// Open a file with an explicit training colour, retaining scores on both sides.
    pub fn opened_for(&mut self, name: &str, tree: &Tree, side: Color) -> Vec<Line> {
        let kept = self.files.entry(name.to_string()).or_insert_with(|| Kept {
            side,
            lines: 0,
            known: 0,
            done: BTreeMap::new(),
        });
        kept.side = side;
        let lines = tree.lines(kept.side);
        let others = tree.lines(!kept.side);
        let ids: std::collections::BTreeSet<u64> =
            lines.iter().chain(&others).map(|l| l.id).collect();
        kept.done.retain(|id, _| ids.contains(id));
        kept.count(&lines);
        lines
    }

    /// The places of `lines` in the order to ask for them: those missed, those never seen, then
    /// the others, the oldest first; `just`, those done just now, after all. Those missed wait for
    /// their turn when the moves are shown.
    pub fn order(&self, name: &str, lines: &[Line], just: &[Line]) -> Vec<usize> {
        let kept = self.files.get(name);
        let place = |line: &Line| {
            let done = kept.and_then(|k| k.done.get(&line.id));
            let (rank, turn) = match done {
                Some((State::Missed, turn)) if !self.shown => (0, *turn),
                None => (1, 0),
                Some((_, turn)) => (2, *turn),
            };
            (just.contains(line), rank, turn)
        };
        let mut order: Vec<usize> = (0..lines.len()).collect();
        order.sort_by_key(|&i| place(&lines[i]));
        order
    }

    /// A line of the file was done, or missed; `lines` are the file's.
    pub fn score(&mut self, name: &str, line: Line, known: bool, lines: &[Line]) {
        let state = if known { State::Known } else { State::Missed };
        self.done(name, line, Some(state), lines);
    }

    /// A line of the file was shown, or left for another.
    pub fn seen(&mut self, name: &str, line: Line, lines: &[Line]) {
        self.done(name, line, None, lines);
    }

    fn done(&mut self, name: &str, line: Line, state: Option<State>, lines: &[Line]) {
        if let Some(kept) = self.files.get_mut(name) {
            self.turn = self.turn.saturating_add(1);
            let done = kept.done.entry(line.id).or_insert((State::Seen, 0));
            *done = (state.unwrap_or(done.0), self.turn);
            kept.count(lines);
        }
    }

    pub fn to_toml(&self) -> String {
        let (file, book) = match &self.source {
            Some(Source::File(name)) => (Some(name.clone()), None),
            Some(Source::Book(name)) => (None, Some(name.clone())),
            None => (None, None),
        };
        ProgressFile {
            file,
            book,
            show_moves: self.shown,
            book_side: self.book_side,
            turn: self.turn,
            files: self
                .files
                .iter()
                .map(|(name, kept)| (name.clone(), KeptFile::from(kept)))
                .collect(),
        }
        .to_text()
    }

    /// Reads [`Progress::to_toml`]'s text, and the problems found; what is missing or wrong is as
    /// at the beginning.
    pub fn from_toml(text: &str) -> (Progress, Vec<Problem>) {
        let (file, mut problems) = ProgressFile::from_text(text);
        let mut files = BTreeMap::new();
        for (name, kept) in file.files {
            let mut done = BTreeMap::new();
            for word in kept.done.split_whitespace() {
                match done_line(word) {
                    Some((id, how)) => {
                        done.insert(id, how);
                    }
                    None => problems.push(Problem::value(format!("files.{name}.done"), word)),
                }
            }
            let kept = Kept {
                side: kept.side,
                lines: kept.lines,
                known: kept.known,
                done,
            };
            files.insert(name, kept);
        }
        let progress = Progress {
            source: file
                .file
                .map(Source::File)
                .or_else(|| file.book.map(Source::Book)),
            shown: file.show_moves,
            book_side: file.book_side,
            files,
            turn: file.turn,
        };
        (progress, problems)
    }
}

/// The file.
#[derive(Serialize, Deserialize)]
#[serde(default)]
struct ProgressFile {
    /// What is trained: a file, or a book.
    #[serde(skip_serializing_if = "Option::is_none")]
    file: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    book: Option<String>,
    show_moves: bool,
    #[serde(with = "by_name")]
    book_side: Color,
    turn: u32,
    files: BTreeMap<String, KeptFile>,
}

impl Default for ProgressFile {
    fn default() -> ProgressFile {
        ProgressFile {
            file: None,
            book: None,
            show_moves: false,
            book_side: Color::White,
            turn: 0,
            files: BTreeMap::new(),
        }
    }
}

impl Record for ProgressFile {}

/// A [`Kept`] in the file.
#[derive(Serialize, Deserialize)]
#[serde(default)]
struct KeptFile {
    #[serde(with = "by_name")]
    side: Color,
    lines: u32,
    known: u32,
    /// The lines done, separated by spaces: the id in 16 digits, how it went, when.
    done: String,
}

impl Default for KeptFile {
    fn default() -> KeptFile {
        KeptFile {
            side: Color::White,
            lines: 0,
            known: 0,
            done: String::new(),
        }
    }
}

impl From<&Kept> for KeptFile {
    fn from(kept: &Kept) -> KeptFile {
        let done = kept.done.iter();
        let done: Vec<String> = done
            .map(|(id, (state, turn))| format!("{id:016x}{}{turn}", state.letter()))
            .collect();
        KeptFile {
            side: kept.side,
            lines: kept.lines,
            known: kept.known,
            done: done.join(" "),
        }
    }
}

/// A line done, as [`KeptFile::done`] writes it.
fn done_line(word: &str) -> Option<(u64, (State, u32))> {
    let (id, how) = word.split_at_checked(16)?;
    let state = [State::Known, State::Missed, State::Seen]
        .into_iter()
        .find(|s| how.starts_with(s.letter()))?;
    let id = u64::from_str_radix(id, 16).ok()?;
    Some((id, (state, how[1..].parse().ok()?)))
}

impl Kept {
    fn count(&mut self, lines: &[Line]) {
        let known = |line: &&Line| matches!(self.done.get(&line.id), Some((State::Known, _)));
        self.known = lines.iter().filter(known).count() as u32;
        self.lines = lines.len() as u32;
    }
}
