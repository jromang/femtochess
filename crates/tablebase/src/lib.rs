//! The Syzygy endgame tables on the card (`tablebases/syzygy/`, the 3-4-5 piece WDL and DTZ
//! tables): the verdict of a position, of each of its moves, and the move to play.
//!
//! Read with Niklas Fiekas's `shakmaty-syzygy` through positioned reads (`pread`): only the
//! blocks a probe needs leave the card. With them, the strong engine plays the tables' move as
//! soon as the position is in them, and its analysis is theirs: [`WithTablebases`]. Never for
//! the human-like engine, which plays like a person; never in an online game, where the session
//! asks no engine.

use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use femtochess_engines::{Analysis, Engine, Limits, Line, Score, SearchResult};
use shakmaty::{CastlingMode, Chess, Move, Position};
use shakmaty_syzygy::filesystem::{Filesystem, OsFilesystem, RandomAccessFile};
use shakmaty_syzygy::{AmbiguousWdl, Dtz, MaybeRounded, Tablebase};

/// Where the tables are on the card.
pub const DIR: &str = "tablebases/syzygy";

/// What a folder holds, in one walk: `None` when it cannot be read this way.
pub type ListFolder = fn(&Path) -> Option<Vec<Listed>>;

/// A file or a folder of a folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Listed {
    pub name: String,
    pub size: u64,
    pub folder: bool,
}

/// The files with the sizes their folder gives. The prober asks the size of each table it finds,
/// and FAT looks a file up by reading its folder again from the start: on the CoreP4X's card, 290
/// tables took 6 s.
struct ListedFiles {
    list: ListFolder,
    sizes: Mutex<HashMap<PathBuf, u64>>,
    files: OsFilesystem,
}

impl Filesystem for ListedFiles {
    fn regular_file_size(&self, path: &Path) -> io::Result<u64> {
        let known = self
            .sizes
            .lock()
            .ok()
            .and_then(|sizes| sizes.get(path).copied());
        known.map_or_else(|| self.files.regular_file_size(path), Ok)
    }

    fn read_dir(&self, path: &Path) -> io::Result<Vec<PathBuf>> {
        let Some(entries) = (self.list)(path) else {
            return self.files.read_dir(path);
        };
        let files: Vec<(PathBuf, u64)> = entries
            .into_iter()
            .filter(|entry| !entry.folder)
            .map(|entry| (path.join(entry.name), entry.size))
            .collect();
        if let Ok(mut sizes) = self.sizes.lock() {
            sizes.extend(files.iter().cloned());
        }
        Ok(files.into_iter().map(|(path, _)| path).collect())
    }

    fn open(&self, path: &Path) -> io::Result<Box<dyn RandomAccessFile>> {
        self.files.open(path)
    }
}

/// A verdict of the tables, for the side to move.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Verdict {
    /// 2 a win, 1 a win the fifty-move rule spoils, 0 a draw, −1 a loss it saves, −2 a loss.
    pub wdl: i8,
    /// Plies to the next capture or pawn move, on the best line; none for a draw.
    pub dtz: Option<u32>,
}

impl Verdict {
    /// The engines' score for it.
    pub fn score(self) -> Score {
        Score::Tablebase {
            wdl: self.wdl,
            dtz: self.dtz,
        }
    }
}

/// The tables found on the card.
pub struct Tablebases {
    tables: Tablebase<Chess>,
    count: usize,
}

impl std::fmt::Debug for Tablebases {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Tablebases")
            .field("count", &self.count)
            .field("max_pieces", &self.tables.max_pieces())
            .finish()
    }
}

fn wdl_value(wdl: AmbiguousWdl) -> i8 {
    match wdl {
        AmbiguousWdl::Loss => -2,
        AmbiguousWdl::MaybeLoss | AmbiguousWdl::BlessedLoss => -1,
        AmbiguousWdl::Draw => 0,
        AmbiguousWdl::CursedWin | AmbiguousWdl::MaybeWin => 1,
        AmbiguousWdl::Win => 2,
    }
}

fn dtz_value(dtz: MaybeRounded<Dtz>) -> Option<u32> {
    let Dtz(n) = dtz.ignore_rounding();
    (n != 0).then_some(n.unsigned_abs())
}

impl Tablebases {
    /// The tables of `dir` and of its folders (`wdl/`, `dtz/`…); `None` without any. `list`:
    /// a board's quicker way to walk a folder.
    pub fn open(dir: &Path, list: Option<ListFolder>) -> Option<Tablebases> {
        let mut tables = match list {
            Some(list) => Tablebase::with_filesystem(Arc::new(ListedFiles {
                list,
                sizes: Mutex::default(),
                files: OsFilesystem::new(),
            })),
            None => Tablebase::new(),
        };
        let folders: Vec<PathBuf> = match list.and_then(|list| list(dir)) {
            Some(entries) => entries
                .into_iter()
                .filter(|entry| entry.folder)
                .map(|entry| dir.join(entry.name))
                .collect(),
            None => std::fs::read_dir(dir)
                .map(|entries| {
                    let folder = |e: &std::fs::DirEntry| e.path().is_dir();
                    entries.flatten().filter(folder).map(|e| e.path()).collect()
                })
                .unwrap_or_default(),
        };
        let mut count = tables.add_directory(dir).unwrap_or(0);
        for folder in folders {
            count += tables.add_directory(folder).unwrap_or(0);
        }
        (count > 0).then_some(Tablebases { tables, count })
    }

    /// How many table files were found.
    pub fn count(&self) -> usize {
        self.count
    }

    pub fn max_pieces(&self) -> usize {
        self.tables.max_pieces()
    }

    /// Whether `position` can be in the tables: few enough pieces, no castling right.
    fn covers(&self, position: &Chess) -> bool {
        position.board().occupied().count() <= self.max_pieces()
            && position.castles().castling_rights().is_empty()
    }

    /// The verdict of `position`, for its side to move.
    pub fn verdict(&self, position: &Chess) -> Option<Verdict> {
        if !self.covers(position) {
            return None;
        }
        let wdl = wdl_value(self.tables.probe_wdl(position).ok()?);
        let dtz = self.tables.probe_dtz(position).ok().and_then(dtz_value);
        Some(Verdict {
            wdl,
            dtz: if wdl == 0 { None } else { dtz },
        })
    }

    /// The tables' move, keeping the best result under the fifty-move rule, and the verdict.
    pub fn best(&self, position: &Chess) -> Option<(Move, Verdict)> {
        if !self.covers(position) {
            return None;
        }
        let (m, _) = self.tables.best_move(position).ok()??;
        Some((m, self.verdict(position)?))
    }

    /// Every legal move with its verdict for the player who makes it, the tables' move first,
    /// then the best results, the quickest wins and slowest losses first.
    pub fn moves(&self, position: &Chess) -> Option<Vec<(Move, Verdict)>> {
        let (best, _) = self.best(position)?;
        let mut moves: Vec<(Move, Verdict)> = position
            .legal_moves()
            .into_iter()
            .filter_map(|m| {
                let after = position.clone().play(m).ok()?;
                // Mated: a win at once.
                if after.is_checkmate() {
                    return Some((
                        m,
                        Verdict {
                            wdl: 2,
                            dtz: Some(1),
                        },
                    ));
                }
                let theirs = self.verdict(&after)?;
                Some((
                    m,
                    Verdict {
                        wdl: -theirs.wdl,
                        dtz: theirs.dtz.map(|d| d + 1),
                    },
                ))
            })
            .collect();
        let rank = |(m, v): &(Move, Verdict)| {
            let speed = match (v.wdl, v.dtz) {
                (w, Some(d)) if w > 0 => i64::from(d),
                (w, Some(d)) if w < 0 => -i64::from(d),
                _ => 0,
            };
            (*m != best, -i64::from(v.wdl), speed)
        };
        moves.sort_by_key(rank);
        Some(moves)
    }
}

/// An engine that plays the tables' move as soon as the position is in them, and whose analysis
/// is theirs; elsewhere, `E`.
pub struct WithTablebases<E> {
    engine: E,
    tables: Arc<Tablebases>,
}

impl<E> std::fmt::Debug for WithTablebases<E> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WithTablebases")
            .field("tables", &self.tables)
            .finish_non_exhaustive()
    }
}

impl<E> WithTablebases<E> {
    pub fn new(engine: E, tables: Arc<Tablebases>) -> WithTablebases<E> {
        WithTablebases { engine, tables }
    }
}

impl<E: Engine> Engine for WithTablebases<E> {
    fn name(&self) -> &str {
        self.engine.name()
    }

    fn set_option(&mut self, name: &str, value: &str) {
        self.engine.set_option(name, value);
    }

    fn new_game(&mut self) {
        self.engine.new_game();
    }

    fn idle(&mut self) -> Option<std::time::Duration> {
        self.engine.idle()
    }

    fn hurried_by(&mut self, hurry: &femtochess_engines::StopFlag) -> bool {
        self.engine.hurried_by(hurry)
    }

    fn go(&mut self, position: &Chess, history: &[Chess], limits: &Limits) -> Option<SearchResult> {
        match self.tables.best(position) {
            Some((best, verdict)) => Some(SearchResult {
                best,
                ponder: None,
                score: Some(verdict.score()),
            }),
            None => self.engine.go(position, history, limits),
        }
    }

    /// As [`Engine::go`]: the tables' move, telling their verdict, else the engine's search.
    fn go_reporting(
        &mut self,
        position: &Chess,
        history: &[Chess],
        limits: &Limits,
        report: &mut (dyn FnMut(Analysis) + Send),
    ) -> Option<SearchResult> {
        match self.tables.best(position) {
            Some((best, verdict)) => {
                report(Analysis {
                    depth: 0,
                    lines: vec![Line {
                        score: Some(verdict.score()),
                        moves: vec![best],
                    }],
                });
                Some(SearchResult {
                    best,
                    ponder: None,
                    score: Some(verdict.score()),
                })
            }
            None => self.engine.go_reporting(position, history, limits, report),
        }
    }

    /// The tables' verdict of each move, the best first, at once.
    fn analyze(
        &mut self,
        position: &Chess,
        history: &[Chess],
        limits: &Limits,
        lines: usize,
        report: &mut (dyn FnMut(Analysis) + Send),
    ) -> Option<SearchResult> {
        let Some(moves) = self.tables.moves(position) else {
            return self
                .engine
                .analyze(position, history, limits, lines, report);
        };
        report(Analysis {
            depth: 0,
            lines: moves
                .iter()
                .take(lines.max(1))
                .map(|&(m, v)| Line {
                    score: Some(v.score()),
                    moves: vec![m],
                })
                .collect(),
        });
        let &(best, verdict) = moves.first()?;
        Some(SearchResult {
            best,
            ponder: None,
            score: Some(verdict.score()),
        })
    }
}

/// A position from its FEN, for the tests and the tools.
pub fn position(fen: &str) -> Option<Chess> {
    fen.parse::<shakmaty::fen::Fen>()
        .ok()?
        .into_position(CastlingMode::Standard)
        .ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use shakmaty::uci::UciMove;

    /// The tables: `$FEMTOCHESS_SYZYGY`, else the simulator's card. Without them the tests say
    /// so and pass.
    fn tables() -> Option<Tablebases> {
        let dir = std::env::var_os("FEMTOCHESS_SYZYGY")
            .map(std::path::PathBuf::from)
            .or_else(|| {
                std::env::var_os("HOME").map(|h| {
                    std::path::PathBuf::from(h)
                        .join(".local/share/femtochess/sd")
                        .join(DIR)
                })
            })?;
        let found = Tablebases::open(&dir, None);
        if found.is_none() {
            eprintln!("no Syzygy tables in {}: skipped", dir.display());
        }
        found
    }

    /// The folder's own sizes: tables found in it and its folders without asking each file's,
    /// other files left aside; the usual way when the folder cannot be walked.
    #[test]
    fn tables_from_their_folders_list() {
        fn list(path: &Path) -> Option<Vec<Listed>> {
            let entry = |name: &str, size, folder| Listed {
                name: name.into(),
                size,
                folder,
            };
            match path.file_name()?.to_str()? {
                "syzygy" => Some(vec![
                    entry("KRvK.rtbw", 80, false),
                    entry("dtz", 0, true),
                    entry("README.txt", 12, false),
                ]),
                "dtz" => Some(vec![entry("KRvK.rtbz", 144, false)]),
                _ => None,
            }
        }
        // None of these files exists: nothing else is asked of the disk.
        let tables = Tablebases::open(Path::new("/nowhere/syzygy"), Some(list)).expect("tables");
        assert_eq!((tables.count(), tables.max_pieces()), (2, 3));
        assert!(Tablebases::open(Path::new("/nowhere/other"), Some(list)).is_none());
    }

    fn uci(m: Move) -> String {
        UciMove::from_standard(m).to_string()
    }

    #[test]
    fn verdicts_and_moves() {
        let Some(tables) = tables() else { return };
        assert!(tables.max_pieces() >= 5, "{tables:?}");
        // King and rook against king: a win for White, a draw without the rook.
        let krk = position("8/8/8/4k3/8/8/8/R3K3 w - - 0 1").expect("FEN");
        let verdict = tables.verdict(&krk).expect("in the tables");
        assert_eq!(verdict.wdl, 2);
        assert!(verdict.dtz.is_some());
        let kk = position("8/8/8/4k3/8/8/8/4K3 w - - 0 1").expect("FEN");
        assert_eq!(tables.verdict(&kk).map(|v| v.wdl), Some(0));
        // A black rook left alone next to the white king: taking it draws, all else loses.
        let hanging = position("7k/8/8/8/8/8/3r4/4K3 w - - 0 1").expect("FEN");
        let moves = tables.moves(&hanging).expect("in the tables");
        assert_eq!(
            (uci(moves[0].0).as_str(), moves[0].1.wdl),
            ("e1d2", 0),
            "{moves:?}"
        );
        assert!(moves[1..].iter().all(|(_, v)| v.wdl == -2));
        // A mate in one comes first, as a win.
        let mate = position("6k1/8/6K1/8/8/8/8/R7 w - - 0 1").expect("FEN");
        let moves = tables.moves(&mate).expect("in the tables");
        assert_eq!((uci(moves[0].0).as_str(), moves[0].1.wdl), ("a1a8", 2));
        // Too many pieces, or castling rights: not in the tables.
        assert!(tables.verdict(&Chess::default()).is_none());
    }

    /// The engine wrapped: the tables' move, and their analysis.
    #[test]
    fn the_engine_plays_the_tables() {
        let Some(tables) = tables() else { return };
        struct Nothing;
        impl Engine for Nothing {
            fn name(&self) -> &str {
                "Nothing"
            }
            fn go(&mut self, _: &Chess, _: &[Chess], _: &Limits) -> Option<SearchResult> {
                None
            }
        }
        let mut engine = WithTablebases::new(Nothing, Arc::new(tables));
        let mate = position("6k1/8/6K1/8/8/8/8/R7 w - - 0 1").expect("FEN");
        let result = engine
            .go(&mate, std::slice::from_ref(&mate), &Limits::default())
            .expect("the tables' move");
        assert_eq!(uci(result.best), "a1a8");
        let mut seen = Vec::new();
        engine.analyze(
            &mate,
            std::slice::from_ref(&mate),
            &Limits::default(),
            3,
            &mut |a| seen.push(a),
        );
        let analysis = &seen[0];
        assert_eq!(analysis.lines.len(), 3);
        assert_eq!(
            analysis.lines[0].score,
            Some(Score::Tablebase {
                wdl: 2,
                dtz: Some(1)
            })
        );
        // Outside the tables, the engine.
        assert!(
            engine
                .go(&Chess::default(), &[Chess::default()], &Limits::default())
                .is_none()
        );
    }
}
