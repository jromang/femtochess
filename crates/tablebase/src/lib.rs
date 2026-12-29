//! The Syzygy endgame tables on the card (`tablebases/syzygy/`, the 3-4-5 piece WDL and DTZ
//! tables): the verdict of a position, of each of its moves, and the move to play.
//!
//! Read with Niklas Fiekas's `shakmaty-syzygy` through positioned reads (`pread`): only the
//! blocks a probe needs leave the card. With them, the strong engine plays the tables' move as
//! soon as the position is in them, and its analysis is theirs: [`WithTablebases`]. Never for
//! the human-like engine, which plays like a person; never in an online game, where the session
//! asks no engine.

// Outside data: an index is one that was checked, and a number keeps its value.
#![cfg_attr(
    not(test),
    warn(
        clippy::cast_possible_truncation,
        clippy::cast_possible_wrap,
        clippy::cast_sign_loss,
        clippy::indexing_slicing,
        clippy::string_slice
    )
)]

use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use femtochess_engines::{
    Analysis, Choice, Engine, EngineError, Limits, Line, Reporter, Score, SearchResult,
};
use log::warn;
use shakmaty::{Chess, Color, Move, Position};
use shakmaty_syzygy::filesystem::{Filesystem, OsFilesystem, RandomAccessFile};
use shakmaty_syzygy::{
    AmbiguousWdl, Dtz, Material, MaybeRounded, Metric, ProbeError, SyzygyError, Tablebase,
};

/// Where the tables are on the card.
pub const DIR: &str = "tablebases/syzygy";

/// A table of the card that does not answer for a position it covers.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum TableError {
    /// Its bytes are not a table's: another file, or one cut short. (The probe's own words are left
    /// out: they may hold a backtrace.)
    #[error("the {metric} table {material} is damaged")]
    Damaged {
        metric: Metric,
        material: Material,
        source: Box<ProbeError>,
    },
    #[error("the {metric} table {material} is not read: {source}")]
    Unread {
        metric: Metric,
        material: Material,
        source: io::Error,
    },
}

/// What a probe found; `None` for a position that the tables of the card do not cover.
fn covered<T>(found: Result<T, SyzygyError>) -> Result<Option<T>, TableError> {
    match found {
        Ok(found) => Ok(Some(found)),
        Err(SyzygyError::ProbeFailed {
            metric,
            material,
            error,
        }) => Err(match *error {
            ProbeError::Read { error: source } => TableError::Unread {
                metric,
                material,
                source,
            },
            damaged => TableError::Damaged {
                metric,
                material,
                source: Box::new(damaged),
            },
        }),
        Err(
            SyzygyError::Castling | SyzygyError::TooManyPieces | SyzygyError::MissingTable { .. },
        ) => Ok(None),
    }
}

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

impl ListedFiles {
    /// Whole even after a panic: each size is put in at once.
    fn sizes(&self) -> MutexGuard<'_, HashMap<PathBuf, u64>> {
        self.sizes.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Filesystem for ListedFiles {
    fn regular_file_size(&self, path: &Path) -> io::Result<u64> {
        let known = self.sizes().get(path).copied();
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
        self.sizes().extend(files.iter().cloned());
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
    /// The tables of `dir` and of its folders (`wdl/`, `dtz/`…); `None` without any. A file that
    /// cannot be one of them, by its size, is logged and left out. `list`: a board's quicker way
    /// to walk a folder.
    pub fn open(dir: &Path, list: Option<ListFolder>) -> Option<Tablebases> {
        let files: Arc<dyn Filesystem> = match list {
            Some(list) => Arc::new(ListedFiles {
                list,
                sizes: Mutex::default(),
                files: OsFilesystem::new(),
            }),
            None => Arc::new(OsFilesystem::new()),
        };
        let folders: Vec<PathBuf> = match list.and_then(|list| list(dir)) {
            Some(entries) => entries
                .into_iter()
                .filter(|entry| entry.folder)
                .map(|entry| dir.join(entry.name))
                .collect(),
            // What else is wrong with `dir` shows as its files are read.
            None => std::fs::read_dir(dir).map_or_default(|entries| {
                let folder = |e: &std::fs::DirEntry| e.path().is_dir();
                entries.flatten().filter(folder).map(|e| e.path()).collect()
            }),
        };
        let mut tables = Tablebase::with_filesystem(files.clone());
        let mut count = 0;
        for folder in std::iter::once(dir.to_path_buf()).chain(folders) {
            let entries = match files.read_dir(&folder) {
                Ok(entries) => entries,
                Err(e) => {
                    // Most cards have no tables.
                    if e.kind() != io::ErrorKind::NotFound {
                        warn!("endgame tables: {}: {e}", folder.display());
                    }
                    continue;
                }
            };
            for file in entries {
                match tables.add_file(&file) {
                    Ok(()) => count += 1,
                    // By its name, not a table.
                    Err(e) if e.kind() == io::ErrorKind::InvalidInput => {}
                    Err(e) => warn!("endgame tables: {} left out: {e}", file.display()),
                }
            }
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

    /// The verdict of `position`, for its side to move; `None` when the tables do not cover it.
    pub fn verdict(&self, position: &Chess) -> Result<Option<Verdict>, TableError> {
        if !self.covers(position) {
            return Ok(None);
        }
        let Some(wdl) = covered(self.tables.probe_wdl(position))?.map(wdl_value) else {
            return Ok(None);
        };
        let dtz = covered(self.tables.probe_dtz(position))?.and_then(dtz_value);
        Ok(Some(Verdict {
            wdl,
            dtz: if wdl == 0 { None } else { dtz },
        }))
    }

    /// The tables' move, keeping the best result under the fifty-move rule, and the verdict;
    /// `None` when the tables do not cover the position, or it has no move.
    pub fn best(&self, position: &Chess) -> Result<Option<(Move, Verdict)>, TableError> {
        if !self.covers(position) {
            return Ok(None);
        }
        let Some((m, _)) = covered(self.tables.best_move(position))?.flatten() else {
            return Ok(None);
        };
        Ok(self.verdict(position)?.map(|verdict| (m, verdict)))
    }

    /// The verdict of `m`, a legal move of `position`, for the player who makes it.
    fn after(&self, position: &Chess, m: Move) -> Result<Option<Verdict>, TableError> {
        let mut after = position.clone();
        after.play_unchecked(m);
        // Mated: a win at once.
        if after.is_checkmate() {
            return Ok(Some(Verdict {
                wdl: 2,
                dtz: Some(1),
            }));
        }
        let theirs = self.verdict(&after)?;
        Ok(theirs.map(|theirs| Verdict {
            wdl: -theirs.wdl,
            dtz: theirs.dtz.map(|d| d + 1),
        }))
    }

    /// Every legal move that the tables cover with its verdict for the player who makes it, the
    /// tables' move first, then the best results, the quickest wins and slowest losses first;
    /// `None` as [`Tablebases::best`].
    pub fn moves(&self, position: &Chess) -> Result<Option<Vec<(Move, Verdict)>>, TableError> {
        let Some((best, _)) = self.best(position)? else {
            return Ok(None);
        };
        let mut moves: Vec<(Move, Verdict)> = Vec::new();
        for m in position.legal_moves() {
            if let Some(verdict) = self.after(position, m)? {
                moves.push((m, verdict));
            }
        }
        let rank = |(m, v): &(Move, Verdict)| {
            let speed = match (v.wdl, v.dtz) {
                (w, Some(d)) if w > 0 => i64::from(d),
                (w, Some(d)) if w < 0 => -i64::from(d),
                _ => 0,
            };
            (*m != best, -i64::from(v.wdl), speed)
        };
        moves.sort_by_key(rank);
        Ok(Some(moves))
    }
}

/// An engine that plays the tables' move as soon as the position is in them, and whose analysis
/// is theirs; elsewhere, and when a table fails, `E`.
pub struct WithTablebases<E> {
    engine: E,
    tables: Arc<Tablebases>,
    /// The last table's failure, logged once: an ending asks the same ones at each move.
    failed: Option<String>,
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
        WithTablebases {
            engine,
            tables,
            failed: None,
        }
    }

    /// What the tables found; `None` when the engine is to search.
    fn told<T>(&mut self, found: Result<Option<T>, TableError>) -> Option<T> {
        found.unwrap_or_else(|e| {
            let e = e.to_string();
            if self.failed.as_ref() != Some(&e) {
                warn!("endgame tables: {e}: the engine searches");
                self.failed = Some(e);
            }
            None
        })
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

    fn take_up(
        &mut self,
        history: &[Chess],
        side: Color,
        limits: &Limits,
    ) -> Result<(), EngineError> {
        self.engine.take_up(history, side, limits)
    }

    fn idle(&mut self) -> Option<std::time::Duration> {
        self.engine.idle()
    }

    fn hurried_by(&mut self, hurry: &femtochess_engines::StopFlag) -> bool {
        self.engine.hurried_by(hurry)
    }

    fn failure(&self) -> Option<EngineError> {
        self.engine.failure()
    }

    fn go(&mut self, position: &Chess, history: &[Chess], limits: &Limits) -> Option<SearchResult> {
        self.choose(position, history, limits, None)
            .map(Choice::result)
    }

    /// As [`Engine::go`]: the tables' move, telling their verdict, else the engine's search.
    fn go_reporting(
        &mut self,
        position: &Chess,
        history: &[Chess],
        limits: &Limits,
        report: &mut (dyn FnMut(Analysis) + Send),
    ) -> Option<SearchResult> {
        self.choose(position, history, limits, Some(report))
            .map(Choice::result)
    }

    fn choose(
        &mut self,
        position: &Chess,
        history: &[Chess],
        limits: &Limits,
        report: Option<Reporter<'_>>,
    ) -> Option<Choice> {
        let best = self.tables.best(position);
        match self.told(best) {
            Some((best, verdict)) => {
                if let Some(report) = report {
                    report(Analysis {
                        depth: 0,
                        lines: vec![Line {
                            score: Some(verdict.score()),
                            moves: vec![best],
                        }],
                    });
                }
                Some(Choice::Calculated(SearchResult {
                    best,
                    ponder: None,
                    score: Some(verdict.score()),
                }))
            }
            None => self.engine.choose(position, history, limits, report),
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
        let moves = self.tables.moves(position);
        let Some(moves) = self.told(moves) else {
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

#[cfg(test)]
mod tests {
    use super::*;
    use femtochess_test_support::position;
    use shakmaty::uci::UciMove;

    /// The three-piece tables.
    fn tables() -> Tablebases {
        Tablebases::open(&femtochess_test_support::data(DIR), None).expect("tables")
    }

    #[test]
    fn a_table_score_keeps_the_distance_and_the_side_of_the_verdict() {
        for (wdl, dtz) in [(-2, Some(7)), (0, None), (1, Some(115))] {
            assert_eq!(Verdict { wdl, dtz }.score(), Score::Tablebase { wdl, dtz });
        }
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
        let mut engine = WithTablebases::new(First, Arc::new(tables));
        let start = Chess::default();
        let limits = Limits::default();
        let history = std::slice::from_ref(&start);
        engine.new_game();
        engine
            .take_up(history, start.turn(), &limits)
            .expect("starting position");
        assert!(engine.failure().is_none());
        assert!(engine.idle().is_none());
        let found = engine
            .go_reporting(&start, history, &limits, &mut |_| {})
            .expect("engine reply");
        assert_eq!(found.best, start.legal_moves()[0]);
        assert_eq!(found.score, None);
        assert!(Tablebases::open(Path::new("/nowhere/other"), Some(list)).is_none());
    }

    fn uci(m: Move) -> String {
        UciMove::from_standard(m).to_string()
    }

    #[test]
    #[ignore = "needs the fetched data"]
    fn verdicts_and_moves() {
        let tables = tables();
        assert!(tables.max_pieces() >= 3, "{tables:?}");
        // King and rook against king: a win for White, a draw without the rook.
        let krk = position("8/8/8/4k3/8/8/8/R3K3 w - - 0 1");
        let verdict = tables.verdict(&krk).expect("read").expect("covered");
        assert_eq!(verdict.wdl, 2);
        assert!(verdict.dtz.is_some());
        let kk = position("8/8/8/4k3/8/8/8/4K3 w - - 0 1");
        let verdict = tables.verdict(&kk).expect("read");
        assert_eq!(verdict.map(|v| v.wdl), Some(0));
        // A black rook left alone next to the white king: taking it draws, all else loses.
        let hanging = position("7k/8/8/8/8/8/3r4/4K3 w - - 0 1");
        let moves = tables.moves(&hanging).expect("read").expect("covered");
        assert_eq!(
            (uci(moves[0].0).as_str(), moves[0].1.wdl),
            ("e1d2", 0),
            "{moves:?}"
        );
        assert!(moves[1..].iter().all(|(_, v)| v.wdl == -2));
        // A mate in one comes first, as a win.
        let mate = position("6k1/8/6K1/8/8/8/8/R7 w - - 0 1");
        let moves = tables.moves(&mate).expect("read").expect("covered");
        assert_eq!((uci(moves[0].0).as_str(), moves[0].1.wdl), ("a1a8", 2));
        // Too many pieces, or castling rights: not in the tables.
        assert!(matches!(tables.verdict(&Chess::default()), Ok(None)));
    }

    /// A folder of the build's own, empty.
    fn folder(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("femtochess-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&folder).expect("a folder");
        folder
    }

    /// A file of a table's size that is no table: the position it covers is an error, not one that
    /// the tables do not cover. The engine plays, and the log says it once.
    #[test]
    fn a_damaged_table_is_an_error_and_the_engine_plays() {
        let folder = folder("damaged-tables");
        for file in ["KRvK.rtbw", "KRvK.rtbz"] {
            std::fs::write(folder.join(file), [0; 80]).expect("written");
        }
        let tables = Tablebases::open(&folder, None).expect("two files");
        let krk = position("8/8/8/4k3/8/8/8/R3K3 w - - 0 1");
        for error in [
            tables.verdict(&krk).map(drop),
            tables.best(&krk).map(drop),
            tables.moves(&krk).map(drop),
        ] {
            let error = error.expect_err("damaged");
            assert!(matches!(error, TableError::Damaged { .. }), "{error}");
            assert!(std::error::Error::source(&error).is_some());
        }
        // Of a table that is not on the card, nothing is wrong.
        let kqk = position("8/4k3/8/8/8/8/8/Q3K3 w - - 0 1");
        assert!(matches!(tables.verdict(&kqk), Ok(None)));

        let mut engine = WithTablebases::new(First, Arc::new(tables));
        let history = std::slice::from_ref(&krk);
        let ((), logged) = femtochess_test_support::warnings(|| {
            for _ in 0..2 {
                assert!(engine.go(&krk, history, &Limits::default()).is_some());
            }
            engine.analyze(&krk, history, &Limits::default(), 3, &mut |_| {});
        });
        assert_eq!(logged.len(), 1, "{logged:?}");
        std::fs::remove_dir_all(folder).expect("removed");
    }

    /// A file cut short is left out, and logged; the tables beside it stay.
    #[test]
    fn a_table_cut_short_leaves_the_others() {
        let folder = folder("cut-tables");
        for (file, size) in [("KBvK.rtbw", 80), ("KQvK.rtbw", 79), ("KRvK.rtbw", 80)] {
            std::fs::write(folder.join(file), vec![0; size]).expect("written");
        }
        let (tables, logged) =
            femtochess_test_support::warnings(|| Tablebases::open(&folder, None));
        assert_eq!(tables.expect("the others").count(), 2);
        assert_eq!(logged.len(), 1, "{logged:?}");
        assert!(logged[0].contains("KQvK.rtbw"), "{logged:?}");
        std::fs::remove_dir_all(folder).expect("removed");
    }

    /// An engine that plays its first move.
    struct First;

    impl Engine for First {
        fn name(&self) -> &'static str {
            "First"
        }

        fn go(&mut self, position: &Chess, _: &[Chess], _: &Limits) -> Option<SearchResult> {
            position.legal_moves().first().map(|&best| SearchResult {
                best,
                ponder: None,
                score: None,
            })
        }
    }

    /// The engine wrapped: the tables' move, and their analysis.
    #[test]
    #[ignore = "needs the fetched data"]
    fn the_engine_plays_the_tables() {
        let tables = tables();
        let mut engine = WithTablebases::new(First, Arc::new(tables));
        let mate = position("6k1/8/6K1/8/8/8/8/R7 w - - 0 1");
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
        let outside = engine
            .go(&Chess::default(), &[Chess::default()], &Limits::default())
            .expect("its move");
        assert_eq!(outside.score, None);
    }
}
