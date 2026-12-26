use super::*;
use crate::exercise::{Help, News, Stage};
use shakmaty::Board;
use shakmaty::san::San;
use std::time::Duration;

/// An Italian repertoire for White; the last game transposes into the second one.
const ITALIAN: &str = "[Event \"Italian\"]\n\n1. e4 e5 2. Nf3 Nc6 3. Bc4 Nf6 \
    ( 3... Bc5 4. c3 { Prepares\n d4. } Nf6 5. d3 ( 5. d4 exd4 ) d6 ) \
    4. Ng5 { [%cal Gg5f7] Attacks f7 a second time. } d5 5. exd5 Na5 ( 5... Nxd5 6. Nxf7 ) \
    6. Bb5+ *\n\n\
    [Event \"Moves in another order\"]\n\n1. e4 e5 2. Bc4 Nf6 3. Nf3 Nc6 4. d3 *\n\n\
    [Event \"An endgame\"]\n[FEN \"4k3/8/8/8/8/8/4P3/4K3 w - - 0 1\"]\n\n1. e4 *\n";

fn tree(pgn: &str) -> Arc<Tree> {
    Arc::new(Tree::read(pgn.as_bytes()).expect("a repertoire"))
}

fn sans(moves: &[Move]) -> String {
    let mut position = Chess::default();
    let sans: Vec<String> = moves
        .iter()
        .map(|&m| {
            let san = San::from_move(&position, m).to_string();
            position.play_unchecked(m);
            san
        })
        .collect();
    sans.join(" ")
}

fn texts(tree: &Tree, side: Color) -> Vec<String> {
    tree.lines(side)
        .iter()
        .map(|line| {
            let path = tree.path(line.end);
            sans(
                &path
                    .iter()
                    .filter_map(|&n| tree.node(n).m)
                    .collect::<Vec<_>>(),
            )
        })
        .collect()
}

/// An exercise and its board, played by the test.
struct Player {
    e: Exercise<Guide>,
    at: u64,
    /// What a line drawn from a book reads.
    book: Few,
}

impl Player {
    fn show(&mut self, board: &Board) -> Vec<News> {
        let mut news = Vec::new();
        for _ in 0..2 {
            self.at += 5;
            news.extend(self.e.follow(board, Duration::from_secs(self.at)));
            while let Some(News::Unread(position)) = news.last() {
                let position = position.clone();
                news.pop();
                let moves = self.book.moves(&position);
                news.extend(self.e.told(|guide| guide.learn(position, moves)));
            }
        }
        news
    }

    /// The position as it should be: set up, or the reply played.
    fn right(&mut self) -> Vec<News> {
        let board = self.e.expected();
        self.show(&board)
    }

    fn play(&mut self, san: &str) -> Vec<News> {
        let mut position = self.e.game().current().clone();
        let m = san.parse::<San>().expect("san").to_move(&position);
        position.play_unchecked(m.expect("legal"));
        self.show(position.board())
    }

    /// The rest of the line, as it is asked for.
    fn finish(&mut self) {
        while self.e.stage() != Stage::Solved {
            match self.e.answer() {
                Some(m) => {
                    let san = San::from_move(self.e.game().current(), m).to_string();
                    self.play(&san);
                }
                None => {
                    self.right();
                }
            }
        }
    }

    fn moves(&self) -> String {
        sans(self.e.game().moves())
    }
}

fn start(tree: &Arc<Tree>, side: Color, order: &[usize], before: Option<&Game>) -> Player {
    let all = Arc::new(tree.lines(side));
    let e = Lines::start(tree.clone(), side, all, order.to_vec(), before, false);
    Player {
        e: e.expect("a line"),
        at: 0,
        book: Few(tree.clone()),
    }
}

/// The variations are lines, up to the player's last move; games from elsewhere are left out.
#[test]
fn a_file_is_read_into_its_lines() {
    let tree = tree(ITALIAN);
    assert_eq!((tree.others(), tree.cut(), tree.side()), (1, false, None));
    assert_eq!(
        texts(&tree, Color::White),
        [
            "e4 e5 Nf3 Nc6 Bc4 Nf6 Ng5 d5 exd5 Na5 Bb5",
            "e4 e5 Nf3 Nc6 Bc4 Nf6 Ng5 d5 exd5 Nxd5 Nxf7",
            "e4 e5 Nf3 Nc6 Bc4 Bc5 c3 Nf6 d3",
            "e4 e5 Nf3 Nc6 Bc4 Bc5 c3 Nf6 d4",
            "e4 e5 Bc4 Nf6 Nf3 Nc6 d3",
        ]
    );
    assert_eq!(texts(&tree, Color::Black).len(), 5);
    let ids: std::collections::BTreeSet<u64> =
        tree.lines(Color::White).iter().map(|l| l.id).collect();
    assert_eq!(ids.len(), 5);
}

/// What cannot be read is left out, the rest kept.
#[test]
fn files_with_mistakes() {
    let broken = tree(
        "[Orientation \"black\"]\n\n1. e4 e5 ( 1... c5 2. Ke3 { no } Nc6 ) ) 2. Nf3 ( 2. -- d5 ) Nc6 *",
    );
    assert!(broken.cut());
    assert_eq!(broken.side(), Some(Color::Black));
    assert_eq!(texts(&broken, Color::Black), ["e4 e5 Nf3 Nc6", "e4 c5"]);
    // An unfinished comment: what came before it.
    let cut = tree("1. d4 d5 2. c4 { never closed");
    assert!(cut.cut());
    assert_eq!(texts(&cut, Color::White), ["d4 d5 c4"]);
    assert!(Tree::read(&b""[..]).is_err());
    assert!(Tree::read(&b"no moves here"[..]).is_err());
    let deep = format!("1. e4 {} e5 *", "( 1. d4 ".repeat(5000));
    assert!(tree(&deep).cut());
    // Too long: cut there.
    let long = format!("1. e4 e5 *\n\n{}", "; nothing\n".repeat(300_000));
    assert!(tree(&long).cut());
}

/// A line from the starting position to its end, without a mistake.
#[test]
fn a_line_from_its_first_move() {
    let tree = tree(ITALIAN);
    let mut p = start(&tree, Color::White, &[0, 1, 2, 3, 4], None);
    assert_eq!(p.e.expected(), Board::new());
    p.right();
    assert_eq!(p.e.stage(), Stage::Find);
    for san in ["e4", "Nf3", "Bc4"] {
        p.play(san);
        assert!(matches!(p.e.stage(), Stage::Reply(_)));
        assert_eq!(p.e.comment(), None);
        p.right();
    }
    p.play("Ng5");
    assert_eq!(p.e.comment(), Some("Attacks f7 a second time."));
    p.right();
    assert!(p.play("exd5").len() == 2, "the move and the reply");
    p.right();
    let news = p.play("Bb5+");
    assert!(matches!(
        news[..],
        [News::Right(_), News::Solved, News::Scored(true)]
    ));
    assert_eq!(p.e.score(), (6, 0));
    assert_eq!(p.moves(), texts(&tree, Color::White)[0]);
}

/// Black's first is the opponent's move.
#[test]
fn a_line_for_black() {
    let tree = tree(ITALIAN);
    let mut p = start(&tree, Color::Black, &[2, 0], None);
    let news = p.right();
    assert!(matches!(news[..], [News::Ready, News::Reply(_)]));
    p.finish();
    assert_eq!(p.moves(), texts(&tree, Color::Black)[2]);
    assert!(!p.e.failed());
}

/// A move of none of the lines is wrong; another of the file's is not, and its line is the
/// one asked for from there, the first due.
#[test]
fn another_move_of_the_repertoire() {
    let tree = tree(ITALIAN);
    let mut p = start(&tree, Color::White, &[3, 2, 0, 1, 4], None);
    p.right();
    for san in ["e4", "Nf3", "Bc4"] {
        p.play(san);
        p.right();
    }
    p.play("c3");
    assert_eq!(p.e.comment(), Some("Prepares d4."));
    p.right();
    // The file's first move here is 5. d3.
    let other = p.e.other().map(|m| San::from_move(p.e.game().current(), m));
    assert_eq!(other.map(|s| s.to_string()), Some("d3".into()));
    assert!(matches!(
        p.play("O-O")[..],
        [News::Wrong, News::Scored(false)]
    ));
    p.right();
    assert!(matches!(p.play("d3")[..], [News::Right(_), News::Solved]));
    assert_eq!(p.e.score(), (5, 1));
    let Guide::File(lines) = p.e.script() else {
        panic!("a file's")
    };
    let all = tree.lines(Color::White);
    assert_eq!(lines.line(), all[2]);
    assert_eq!(lines.left().collect::<Vec<_>>(), [all[3]]);
}

/// A position reached in another order has all the file's moves for it.
#[test]
fn transpositions() {
    let tree = tree(ITALIAN);
    let mut p = start(&tree, Color::White, &[4, 1, 0, 2, 3], None);
    p.right();
    for san in ["e4", "Bc4", "Nf3"] {
        p.play(san);
        p.right();
    }
    assert!(p.e.other().is_none(), "d3 is this node's own");
    // Not in this game of the file, but in the other one.
    p.play("Ng5");
    p.finish();
    assert_eq!(p.moves(), "e4 e5 Bc4 Nf6 Nf3 Nc6 Ng5 d5 exd5 Nxd5 Nxf7");
    assert!(!p.e.failed());
}

/// The next line starts where it leaves the one before: after the opponent's other move, or
/// before the player's; from its first move when the pieces are back at the start.
#[test]
fn the_next_line_starts_where_they_part() {
    let tree = tree(ITALIAN);
    let mut p = start(&tree, Color::White, &[0], None);
    p.right();
    p.finish();
    let next = start(&tree, Color::White, &[1], Some(p.e.game()));
    assert_eq!(next.moves(), "e4 e5 Nf3 Nc6 Bc4 Nf6 Ng5 d5 exd5 Nxd5");
    let next = start(&tree, Color::White, &[4], Some(p.e.game()));
    assert_eq!(next.moves(), "e4 e5");
    let mut again = Player {
        e: next.e.from_the_start(false).expect("the line"),
        at: 0,
        book: next.book,
    };
    again.right();
    again.finish();
    assert_eq!(again.moves(), texts(&tree, Color::White)[4]);
    // The only line, again.
    let next = start(&tree, Color::White, &[0], Some(p.e.game()));
    assert_eq!(next.moves(), "e4 e5 Nf3 Nc6 Bc4 Nf6 Ng5 d5 exd5 Na5");
}

/// Shown, the moves are told and nothing counts.
#[test]
fn the_moves_shown() {
    let tree = tree(ITALIAN);
    let all = Arc::new(tree.lines(Color::White));
    let book = Few(tree.clone());
    let e = Lines::start(tree, Color::White, all, vec![0], None, true).expect("a line");
    let mut p = Player { e, at: 0, book };
    p.right();
    assert_eq!((p.e.help(), p.e.lights().len()), (Help::Move, 2));
    assert!(matches!(p.play("a3")[..], [News::Wrong]));
    p.right();
    assert_eq!(p.e.help(), Help::Move);
    p.finish();
    assert!(!p.e.failed());
}

#[test]
fn what_is_known_is_kept() {
    let tree = tree(ITALIAN);
    let mut progress = Progress::default();
    progress.source = Some(Source::File("Italian.pgn".into()));
    let lines = progress.opened("Italian.pgn", &tree);
    assert_eq!(progress.order("Italian.pgn", &lines, &[]), [0, 1, 2, 3, 4]);
    progress.score("Italian.pgn", lines[0], true, &lines);
    progress.score("Italian.pgn", lines[1], false, &lines);
    progress.score("Italian.pgn", lines[2], true, &lines);
    progress.seen("Italian.pgn", lines[3], &lines);
    // Missed, new, then the oldest; the one just done after all.
    assert_eq!(progress.order("Italian.pgn", &lines, &[]), [1, 4, 0, 2, 3]);
    assert_eq!(
        progress.order("Italian.pgn", &lines, &[lines[1]]),
        [4, 0, 2, 3, 1]
    );
    assert_eq!(
        progress.of_file("Italian.pgn"),
        Some((Color::White, 2, 5)),
        "seen is not known"
    );
    // Shown again, a line stays as it was.
    progress.seen("Italian.pgn", lines[0], &lines);
    progress.seen("Italian.pgn", lines[1], &lines);
    assert_eq!(progress.of_file("Italian.pgn"), Some((Color::White, 2, 5)));
    assert_eq!(progress.order("Italian.pgn", &lines, &[])[0], 1);
    assert_eq!(
        Progress::from_toml(&progress.to_toml()),
        (progress.clone(), Vec::new())
    );

    // The other side has its own; the first one's come back with it.
    progress.set_side(Color::Black, Some(&tree));
    assert_eq!(progress.of_file("Italian.pgn"), Some((Color::Black, 0, 5)));
    progress.set_side(Color::White, Some(&tree));
    assert_eq!(progress.of_file("Italian.pgn"), Some((Color::White, 2, 5)));

    // The file changed: the lines it still has are still known.
    let shorter = Tree::read(&b"1. e4 e5 2. Nf3 Nc6 3. Bc4 Bc5 4. c3 Nf6 5. d3 *"[..]);
    progress.opened("Italian.pgn", &shorter.expect("read"));
    assert_eq!(progress.of_file("Italian.pgn"), Some((Color::White, 1, 1)));

    for odd in ["turn = 'x'", "no toml"] {
        let (read, problems) = Progress::from_toml(odd);
        assert_eq!((read, problems.len()), (Progress::default(), 1));
    }
    let odd = "[files.\"a.pgn\"]\ndone = \"é 0123456789abcdefk 0123456789abcdefm7\"";
    let (read, problems) = Progress::from_toml(odd);
    assert_eq!(read.of_file("a.pgn"), Some((Color::White, 0, 0)));
    assert_eq!(
        problems.len(),
        2,
        "a line's words, a turn missing: {problems:?}"
    );
}

/// A book of a few moves, by position.
#[derive(Clone, Debug)]
struct Few(Arc<Tree>);

impl Few {
    fn moves(&self, position: &Chess) -> Vec<(Move, u16)> {
        let tree = &self.0;
        let key = key(position);
        let mut moves: Vec<(Move, u16)> = Vec::new();
        for at in (0..tree.nodes.len() as u32).filter(|&n| tree.node(n).key == key) {
            for child in tree.children(at) {
                let m = tree.node(child).m.expect("a move");
                if !moves.iter().any(|known| known.0 == m) {
                    moves.push((m, 10 - moves.len() as u16));
                }
            }
        }
        moves
    }

    /// A line drawn, the book read as it goes.
    fn draw(&self, side: Color, seed: u64, before: Option<&Game>) -> Option<Player> {
        let mut script = FromBook::new(side, seed);
        loop {
            match script.start(before, false) {
                Err(Unread(position)) => {
                    let moves = self.moves(&position);
                    script.learn(*position, moves);
                }
                Ok(line) => {
                    return Some(Player {
                        e: line?,
                        at: 0,
                        book: self.clone(),
                    });
                }
            }
        }
    }
}

#[test]
fn lines_from_a_book() {
    let book = Few(tree(ITALIAN));
    let lines = texts(&tree(ITALIAN), Color::White);
    for seed in 1..20 {
        let mut p = book.draw(Color::White, seed, None).expect("a line");
        p.right();
        // Any of the book's moves.
        p.play("e4");
        p.right();
        p.play("Bc4");
        p.finish();
        assert!(!p.e.failed());
        assert_eq!(
            p.moves().split(' ').count() % 2,
            1,
            "ends with the player's"
        );
        // Another reply on the way; there is one in these lines after 2. Nf3 or 2. Bc4 only
        // when the game went through it.
        let before = p.e.game().clone();
        let next = book.draw(Color::White, seed, Some(&before));
        let next = next.expect("a line");
        assert_ne!(next.e.game().moves(), before.moves());
    }
    assert!(!lines.is_empty());
    let mut p = book.draw(Color::Black, 5, None).expect("a line");
    p.right();
    p.finish();
    assert_eq!(p.moves().split(' ').count() % 2, 0);
    let nothing = Few(tree("1. e4 *"));
    assert!(nothing.draw(Color::Black, 1, None).is_none());
    assert!(nothing.draw(Color::White, 1, None).is_some());
}

/// A book goes on longer than a line: ten moves of the player's.
#[test]
fn a_long_book() {
    let shuffle = "Nf3 Nf6 Ng1 Ng8 ".repeat(8);
    let book = Few(tree(&format!("{shuffle} *")));
    for side in Color::ALL {
        let mut p = book.draw(side, 1, None).expect("a line");
        p.right();
        p.finish();
        assert_eq!(p.e.score(), (BOOK_MOVES, 0));
    }
}
