//! The player's openings, trained on the board (#101): a repertoire read from a PGN file with its
//! variations ([`Tree`]), or an opening book; the lines asked for, one after the other
//! ([`Lines`], [`FromBook`]), as [`Exercise`]s; and what the player knows of them, kept on the
//! card ([`Progress`]).
//!
//! A line is a branch of the file up to the player's last move in it. All the moves the file has
//! for the player in a position are accepted, however the position came about: another one than
//! the line's leads to a line that has it.

use std::collections::BTreeMap;
use std::fmt::Debug;
use std::io::{ErrorKind, Read};
use std::ops::ControlFlow;
use std::sync::Arc;

use femtochess_random::Xorshift64;
use pgn_reader::{RawComment, RawTag, Reader, SanPlus, Skip, Visitor};
use serde::{Deserialize, Serialize};
use shakmaty::fen::Fen;
use shakmaty::zobrist::Zobrist64;
use shakmaty::{CastlingMode, Chess, Color, EnPassantMode, Move, Position};

use crate::exercise::{Exercise, Script, Unread};
use crate::game::Game;
use crate::personal::{Problem, Record, by_name};
use crate::record::words;

/// The folder of the player's PGN files, on the card.
pub const DIR: &str = "repertoires";
/// Where the progress is kept on the card.
pub const PATH: &str = "config/repertoires.toml";

/// The most read of a file: a few seconds on the board.
pub const LONGEST: u64 = 2 * 1024 * 1024;
/// The most moves kept of a file, about 1 MB in memory.
const MOST: usize = 20_000;
/// Variations within variations: deeper ones are left out.
const DEEPEST: usize = 64;
/// The most of a comment that is kept, in characters: the screen shows three lines of it.
const COMMENT: usize = 240;
/// The player's moves in a line drawn from a book.
const BOOK_MOVES: usize = 10;

/// No node.
const NONE: u32 = u32::MAX;

/// A move of the repertoire, and the position after it. The first node is the start.
#[derive(Clone, Debug)]
struct Node {
    m: Option<Move>,
    parent: u32,
    /// The first move from here, and the next one from where this one is played.
    child: u32,
    next: u32,
    ply: u16,
    /// The position after it: those that transpose have the same.
    key: u64,
    comment: Option<Box<str>>,
}

/// A repertoire: the moves of a PGN file's games and variations, from the starting position.
#[derive(Clone, Debug)]
pub struct Tree {
    nodes: Vec<Node>,
    /// The file is too long, or stops being PGN: the rest is left out.
    cut: bool,
    /// Its games that start from another position, left out.
    others: u32,
    /// The side the file is for, when it says so.
    side: Option<Color>,
}

fn key(position: &Chess) -> u64 {
    position.zobrist_hash::<Zobrist64>(EnPassantMode::Legal).0
}

/// A line of a repertoire: up to the player's last move in a branch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Line {
    end: u32,
    /// The same as long as its moves are, whatever else changes in the file.
    pub id: u64,
}

impl Tree {
    /// Reads a PGN file. An error when nothing of it can be read.
    pub fn read(source: impl Read) -> std::io::Result<Tree> {
        let mut reading = Reading {
            tree: Tree {
                nodes: vec![Node {
                    m: None,
                    parent: NONE,
                    child: NONE,
                    next: NONE,
                    ply: 0,
                    key: key(&Chess::default()),
                    comment: None,
                }],
                cut: false,
                others: 0,
                side: None,
            },
        };
        let mut reader = Reader::build(source.take(LONGEST))
            .set_supported_tag_line_length(1024)
            .set_supported_comment_length(4096)
            .finish();
        loop {
            match reader.read_game(&mut reading) {
                Ok(Some(())) => {}
                Ok(None) => break,
                Err(e) if reading.tree.is_empty() => return Err(e),
                Err(_) => {
                    reading.tree.cut = true;
                    break;
                }
            }
        }
        let mut tree = reading.tree;
        tree.cut |= reader.into_inner().limit() == 0;
        if tree.is_empty() && tree.others == 0 {
            return Err(ErrorKind::InvalidData.into());
        }
        Ok(tree)
    }

    /// Without a move.
    pub fn is_empty(&self) -> bool {
        self.nodes.len() == 1
    }

    /// How many moves.
    pub fn len(&self) -> usize {
        self.nodes.len() - 1
    }

    /// Whether a part of the file was left out: too long, or not PGN.
    pub fn cut(&self) -> bool {
        self.cut
    }

    /// The file's games that start from another position, left out.
    pub fn others(&self) -> u32 {
        self.others
    }

    /// Whether `side` can be trained in the whole of it: nothing was left out, and it has a move
    /// to find.
    pub fn trains(&self, side: Color) -> bool {
        !self.cut && self.others == 0 && !self.lines(side).is_empty()
    }

    /// The side the file says it is for.
    pub fn side(&self) -> Option<Color> {
        self.side
    }

    fn node(&self, at: u32) -> &Node {
        &self.nodes[at as usize]
    }

    /// The moves from a node, as the file has them.
    fn children(&self, at: u32) -> impl Iterator<Item = u32> + '_ {
        let some = |n: u32| Some(n).filter(|&n| n != NONE);
        std::iter::successors(some(self.node(at).child), move |&n| some(self.node(n).next))
    }

    /// The moves from a node's position, however it came about: the node's own first.
    fn choices(&self, at: u32) -> impl Iterator<Item = u32> + '_ {
        let key = self.node(at).key;
        let same =
            (0..self.nodes.len() as u32).filter(move |&n| n != at && self.node(n).key == key);
        std::iter::once(at)
            .chain(same)
            .flat_map(|n| self.children(n))
    }

    /// The nodes from the start to `end`.
    fn path(&self, end: u32) -> Vec<u32> {
        let mut path: Vec<u32> = std::iter::successors(Some(end), |&n| {
            Some(self.node(n).parent).filter(|&p| p != NONE)
        })
        .collect();
        path.reverse();
        path
    }

    /// Whether the move that leads to a node is `side`'s.
    fn is_of(&self, at: u32, side: Color) -> bool {
        let ply = self.node(at).ply;
        ply > 0 && (ply % 2 == 1) == side.is_white()
    }

    /// `side`'s lines, in the file's order, those that share the most moves together.
    pub fn lines(&self, side: Color) -> Vec<Line> {
        // A node's moves come after it.
        let mut goes_on = vec![false; self.nodes.len()];
        for at in (1..self.nodes.len()).rev() {
            if goes_on[at] || self.is_of(at as u32, side) {
                goes_on[self.nodes[at].parent as usize] = true;
            }
        }
        let mut lines = Vec::new();
        let mut at = 0;
        loop {
            if self.is_of(at, side) && !goes_on[at as usize] {
                lines.push(Line {
                    end: at,
                    id: self.id(at),
                });
            }
            // The next node: deeper, else beside, else beside the closest one above.
            let node = self.node(at);
            if node.child != NONE {
                at = node.child;
                continue;
            }
            while self.node(at).next == NONE {
                at = self.node(at).parent;
                if at == NONE || at == 0 {
                    return lines;
                }
            }
            at = self.node(at).next;
        }
    }

    /// The moves up to a node, as a number (FNV-1a).
    fn id(&self, end: u32) -> u64 {
        let mut hash = 0xcbf2_9ce4_8422_2325u64;
        let mut at = end;
        while let Some(m) = self.node(at).m {
            let promotion = m.promotion().map_or(0, |role| role as u8);
            for byte in [
                m.from().map_or(0, |s| s.to_u32() as u8),
                m.to().to_u32() as u8,
                promotion,
            ] {
                hash = (hash ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3);
            }
            at = self.node(at).parent;
        }
        hash
    }

    /// `m` played from `at`: its node, a new one when the file had not it there yet; none when
    /// the tree is full.
    fn add(&mut self, at: u32, m: Move, after: &Chess) -> Option<u32> {
        let mut last = NONE;
        for child in self.children(at) {
            if self.node(child).m == Some(m) {
                return Some(child);
            }
            last = child;
        }
        if self.nodes.len() > MOST {
            self.cut = true;
            return None;
        }
        let new = self.nodes.len() as u32;
        self.nodes.push(Node {
            m: Some(m),
            parent: at,
            child: NONE,
            next: NONE,
            ply: self.node(at).ply.checked_add(1)?,
            key: key(after),
            comment: None,
        });
        if last == NONE {
            self.nodes[at as usize].child = new;
        } else {
            self.nodes[last as usize].next = new;
        }
        Some(new)
    }
}

/// A file being read.
struct Reading {
    tree: Tree,
}

/// Where a game's moves, or a variation's, are.
#[derive(Clone)]
struct Place {
    at: u32,
    position: Chess,
    /// A move could not be read: what follows it is left out.
    lost: bool,
}

struct Variation {
    now: Place,
    /// Before its last move: where a variation on that move starts.
    before: Place,
    /// A move was read: a comment is this move's.
    moved: bool,
}

impl Variation {
    fn at(place: Place) -> Variation {
        Variation {
            now: place.clone(),
            before: place,
            moved: false,
        }
    }
}

struct Moves {
    /// The variation being read, last, in those around it.
    open: Vec<Variation>,
    /// One too deep is being passed over.
    passing: bool,
}

#[derive(Default)]
struct Head {
    fen: Option<String>,
    side: Option<Color>,
}

impl Visitor for Reading {
    type Tags = Head;
    type Movetext = Moves;
    type Output = ();

    fn begin_tags(&mut self) -> ControlFlow<(), Head> {
        ControlFlow::Continue(Head::default())
    }

    fn tag(&mut self, head: &mut Head, name: &[u8], value: RawTag<'_>) -> ControlFlow<()> {
        let value = || String::from_utf8_lossy(&value.decode()).trim().to_string();
        match name {
            b"FEN" => head.fen = Some(value()),
            // Lichess's studies.
            b"Orientation" => head.side = value().to_ascii_lowercase().parse().ok(),
            _ => {}
        }
        ControlFlow::Continue(())
    }

    fn begin_movetext(&mut self, head: Head) -> ControlFlow<(), Moves> {
        let start = Chess::default();
        let elsewhere = head.fen.is_some_and(|fen| {
            let position = fen
                .parse::<Fen>()
                .ok()
                .and_then(|fen| fen.into_position::<Chess>(CastlingMode::Standard).ok());
            position.as_ref() != Some(&start)
        });
        if elsewhere {
            self.tree.others += 1;
            return ControlFlow::Break(());
        }
        self.tree.side = self.tree.side.or(head.side);
        ControlFlow::Continue(Moves {
            open: vec![Variation::at(Place {
                at: 0,
                position: start,
                lost: false,
            })],
            passing: false,
        })
    }

    fn san(&mut self, moves: &mut Moves, san: SanPlus) -> ControlFlow<()> {
        let Some(variation) = moves.open.last_mut() else {
            return ControlFlow::Continue(());
        };
        variation.before = variation.now.clone();
        variation.moved = true;
        let now = &mut variation.now;
        if now.lost {
            return ControlFlow::Continue(());
        }
        let node = san.san.to_move(&now.position).ok().and_then(|m| {
            now.position.play_unchecked(m);
            self.tree.add(now.at, m, &now.position)
        });
        match node {
            Some(node) => now.at = node,
            None => {
                now.lost = true;
                self.tree.cut = true;
            }
        }
        ControlFlow::Continue(())
    }

    fn comment(&mut self, moves: &mut Moves, comment: RawComment<'_>) -> ControlFlow<()> {
        if let Some(variation) = moves.open.last()
            && variation.moved
            && !variation.now.lost
        {
            let text = words(&String::from_utf8_lossy(comment.as_bytes()));
            let place = &mut self.tree.nodes[variation.now.at as usize].comment;
            if place.is_none() && !text.is_empty() {
                *place = Some(text.chars().take(COMMENT).collect::<String>().into());
            }
        }
        ControlFlow::Continue(())
    }

    fn begin_variation(&mut self, moves: &mut Moves) -> ControlFlow<(), Skip> {
        match moves.open.last() {
            Some(variation) if moves.open.len() < DEEPEST => {
                let place = variation.before.clone();
                moves.open.push(Variation::at(place));
                ControlFlow::Continue(Skip(false))
            }
            _ => {
                self.tree.cut = true;
                moves.passing = true;
                ControlFlow::Continue(Skip(true))
            }
        }
    }

    fn end_variation(&mut self, moves: &mut Moves) -> ControlFlow<()> {
        // One closed without having been opened is a mistake of the file.
        if !std::mem::take(&mut moves.passing) && moves.open.len() > 1 {
            moves.open.pop();
        }
        ControlFlow::Continue(())
    }

    fn end_game(&mut self, _: Moves) {}
}

/// The lines of a file, asked one at a time: the script of one of them.
#[derive(Clone, Debug)]
pub struct Lines {
    tree: Arc<Tree>,
    side: Color,
    all: Arc<Vec<Line>>,
    /// The lines' places in `all`, the first to ask for first.
    order: Arc<Vec<usize>>,
    /// The one asked for, and its nodes from the start.
    line: usize,
    path: Vec<u32>,
    /// The game's position in `path`: before the move to find, or after the reply to play.
    at: usize,
    /// It leaves the line before it by the opponent's move, not by the player's.
    theirs: bool,
    /// The lines asked for before the player took another one.
    left: Vec<usize>,
}

impl Lines {
    /// The first line of `order` as an exercise. After another one, whose moves are `before`, it
    /// starts where the two part: few pieces to move.
    pub fn start(
        tree: Arc<Tree>,
        side: Color,
        all: Arc<Vec<Line>>,
        order: Vec<usize>,
        before: Option<&Game>,
        shown: bool,
    ) -> Option<Exercise<Guide>> {
        let line = *order.first()?;
        let path = tree.path(all.get(line)?.end);
        let moves: Vec<Move> = path.iter().filter_map(|&n| tree.node(n).m).collect();
        let same = before.map_or(0, |game| {
            let pairs = game.moves().iter().zip(&moves);
            pairs.take_while(|(a, b)| a == b).count()
        });
        // The opponent's other move is on the board already.
        let theirs = same > 0 && same.is_multiple_of(2) != side.is_white();
        let plies = (same + usize::from(theirs)).min(moves.len() - 1);
        let mut game = Game::new();
        for &m in &moves[..plies] {
            game.play(m);
        }
        let script = Lines {
            tree,
            side,
            all,
            order: Arc::new(order),
            line,
            path,
            at: plies,
            theirs,
            left: Vec::new(),
        };
        Some(Exercise::start(game, side, Guide::File(script), shown))
    }

    /// The line asked for, or the one the player chose in its place.
    pub fn line(&self) -> Line {
        self.all[self.line]
    }

    /// The lines asked for before the player took another one.
    pub fn left(&self) -> impl Iterator<Item = Line> + '_ {
        self.left.iter().map(|&i| self.all[i])
    }

    fn asked(&self) -> Option<&Node> {
        Some(self.tree.node(*self.path.get(self.at + 1)?))
    }

    /// The first move the file has here, when the one asked for is another.
    fn other(&self) -> Option<Move> {
        let first = self
            .tree
            .node(self.tree.choices(self.path[self.at]).next()?)
            .m;
        (first != self.asked()?.m).then_some(first)?
    }

    /// The comment of the player's last move.
    fn comment(&self) -> Option<&str> {
        let last = self.path[..=self.at]
            .iter()
            .rev()
            .find(|&&n| self.tree.is_of(n, self.side))?;
        self.tree.node(*last).comment.as_deref()
    }

    /// The player played `m`: the line's move, or another one's, which is asked for instead.
    fn played(&mut self, m: Move) {
        if self.asked().is_some_and(|node| node.m == Some(m)) {
            self.at += 1;
            return;
        }
        let nodes: Vec<u32> = self
            .tree
            .choices(self.path[self.at])
            .filter(|&n| self.tree.node(n).m == Some(m))
            .collect();
        for &line in self.order.iter() {
            let path = self.tree.path(self.all[line].end);
            if let Some(at) = path.iter().position(|n| nodes.contains(n)) {
                self.left.push(self.line);
                (self.line, self.path, self.at) = (line, path, at);
                return;
            }
        }
    }

    fn reply(&mut self, game: &Game) -> Option<Move> {
        let here = self.path[self.at];
        let to_find = self.tree.node(here).ply.is_multiple_of(2) == self.side.is_white();
        if to_find {
            self.played(*game.moves().last()?);
        }
        let reply = self.asked()?.m;
        self.at += 1;
        reply
    }
}

/// A line drawn from a book as it is played: the replies by their weights, any of the book's
/// moves accepted from the player. The book is elsewhere: what it lacks of it, it says
/// ([`Unread`]), and is told ([`FromBook::learn`]).
#[derive(Clone, Debug)]
pub struct FromBook {
    side: Color,
    chance: Xorshift64,
    /// The book's moves for the player, the best first.
    right: Vec<Move>,
    /// The positions read since the last reply, with the book's moves and their weights, the best
    /// first.
    read: Vec<(Chess, Vec<(Move, u16)>)>,
}

impl FromBook {
    /// For `side`, which plays the moves to find.
    pub fn new(side: Color, seed: u64) -> FromBook {
        FromBook {
            side,
            chance: Xorshift64::new(seed),
            right: Vec::new(),
            read: Vec::new(),
        }
    }

    /// The book's moves in `position`, with their weights: those of no weight are not to be
    /// played, but when there are no others.
    pub fn learn(&mut self, position: Chess, mut moves: Vec<(Move, u16)>) {
        moves.sort_by_key(|m| std::cmp::Reverse(m.1));
        if moves.first().is_some_and(|m| m.1 > 0) {
            moves.retain(|m| m.1 > 0);
        }
        self.read.push((position, moves));
    }

    /// A line of the book; none when it has no move for the side. After another one, whose moves
    /// are `before`, it starts from another reply on the way. Asked again once what it lacks is
    /// learnt, it draws the same.
    pub fn start(
        &self,
        before: Option<&Game>,
        shown: bool,
    ) -> Result<Option<Exercise<Guide>>, Unread> {
        let mut script = self.clone();
        let elsewhere = match before {
            Some(before) => script.elsewhere(before)?,
            None => None,
        };
        let game = match elsewhere {
            Some(game) => game,
            None => {
                let game = Game::new();
                script.right = script.moves(game.current())?.iter().map(|m| m.0).collect();
                let any = if script.side.is_white() {
                    !script.right.is_empty()
                } else {
                    script.clone().draw(&game, None)?.is_some()
                };
                if !any {
                    return Ok(None);
                }
                game
            }
        };
        let side = script.side;
        Ok(Some(Exercise::start(
            game,
            side,
            Guide::Book(script),
            shown,
        )))
    }

    /// The book's moves, the best first.
    fn moves(&self, position: &Chess) -> Result<Vec<(Move, u16)>, Unread> {
        let read = self.read.iter().find(|(read, _)| read == position);
        read.map(|(_, moves)| moves.clone())
            .ok_or_else(|| Unread(Box::new(position.clone())))
    }

    /// The opponent's move, once what it takes to draw it is read.
    fn reply(&mut self, game: &Game) -> Result<Option<Move>, Unread> {
        let mut script = self.clone();
        let reply = script.draw(game, None)?;
        script.read.clear();
        *self = script;
        Ok(reply)
    }

    /// The opponent's move, drawn among those after which the book has one for the player; not
    /// `but`.
    fn draw(&mut self, game: &Game, but: Option<Move>) -> Result<Option<Move>, Unread> {
        let mut moves = self.moves(game.current())?;
        moves.retain(|m| Some(m.0) != but);
        while !moves.is_empty() {
            // One more each: a book without weights has them all alike.
            let total: u64 = moves.iter().map(|m| u64::from(m.1) + 1).sum();
            let mut target = self.chance.draw() % total;
            let place = moves.iter().position(|m| {
                let weight = u64::from(m.1) + 1;
                let here = target < weight;
                target = target.saturating_sub(weight);
                here
            });
            let Some(place) = place else {
                break;
            };
            let (m, _) = moves.remove(place);
            let mut after = game.current().clone();
            after.play_unchecked(m);
            let right = self.moves(&after)?;
            if !right.is_empty() {
                self.right = right.iter().map(|m| m.0).collect();
                return Ok(Some(m));
            }
        }
        Ok(None)
    }

    /// `before` up to one of the opponent's moves, another one played there.
    fn elsewhere(&mut self, before: &Game) -> Result<Option<Game>, Unread> {
        let mut plies: Vec<usize> = (0..before.ply_count())
            .filter(|ply| before.positions()[*ply].turn() != self.side)
            .collect();
        while !plies.is_empty() {
            let place = self.chance.draw() % plies.len() as u64;
            let ply = plies.remove(place as usize);
            let mut game = before.clone();
            game.undo(before.ply_count() - ply);
            if let Some(m) = self.draw(&game, before.moves().get(ply).copied())? {
                game.play(m);
                return Ok(Some(game));
            }
        }
        Ok(None)
    }
}

/// What a repertoire asks for: a line of a file, or one drawn from a book.
#[derive(Clone, Debug)]
pub enum Guide {
    File(Lines),
    Book(FromBook),
}

impl Script for Guide {
    fn answer(&self, _: &Game) -> Option<Move> {
        match self {
            Guide::File(lines) => lines.asked()?.m,
            Guide::Book(book) => book.right.first().copied(),
        }
    }

    fn right(&self, _: &Game, m: Move) -> bool {
        match self {
            Guide::File(lines) => {
                let tree = &lines.tree;
                tree.choices(lines.path[lines.at])
                    .any(|n| tree.node(n).m == Some(m))
            }
            Guide::Book(book) => book.right.contains(&m),
        }
    }

    fn reply(&mut self, game: &Game) -> Result<Option<Move>, Unread> {
        match self {
            Guide::File(lines) => Ok(lines.reply(game)),
            Guide::Book(book) => {
                let theirs = usize::from(!book.side.is_white());
                let found = (game.ply_count() + 1 - theirs) / 2;
                if found < BOOK_MOVES {
                    book.reply(game)
                } else {
                    Ok(None)
                }
            }
        }
    }
}

impl Guide {
    /// The book's moves in `position`, as [`FromBook::learn`]; a file is known whole.
    pub fn learn(&mut self, position: Chess, moves: Vec<(Move, u16)>) {
        if let Guide::Book(book) = self {
            book.learn(position, moves);
        }
    }
}

impl Exercise<Guide> {
    /// The same line from its first move, the starting position being on the board; none for a
    /// book's, to be drawn again.
    pub fn from_the_start(&self, shown: bool) -> Option<Exercise<Guide>> {
        match self.script() {
            Guide::File(lines) => {
                let script = Lines {
                    at: 0,
                    left: Vec::new(),
                    ..lines.clone()
                };
                let guide = Guide::File(script);
                Some(Exercise::start(Game::new(), self.player(), guide, shown))
            }
            Guide::Book(_) => None,
        }
    }

    /// Whether the line leaves the one before it by the opponent's move, which is on the board to
    /// set up; else by the player's, the first to find.
    pub fn another_reply(&self) -> bool {
        match self.script() {
            Guide::File(lines) => lines.theirs,
            Guide::Book(_) => true,
        }
    }

    /// While a move is looked for: the file's first move here, when it asks for another.
    pub fn other(&self) -> Option<Move> {
        match self.script() {
            Guide::File(lines) => {
                self.answer()?;
                lines.other()
            }
            Guide::Book(_) => None,
        }
    }

    /// The file's comment on the player's last move.
    pub fn comment(&self) -> Option<&str> {
        match self.script() {
            Guide::File(lines) => lines.comment(),
            Guide::Book(_) => None,
        }
    }

    /// And on the move to find.
    pub fn answer_comment(&self) -> Option<&str> {
        self.answer()?;
        match self.script() {
            Guide::File(lines) => lines.asked()?.comment.as_deref(),
            Guide::Book(_) => None,
        }
    }
}

/// What the player trains.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Source {
    /// A PGN file of [`DIR`], by its name.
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

#[cfg(test)]
mod tests {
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
        let mut progress = Progress {
            source: Some(Source::File("Italian.pgn".into())),
            ..Progress::default()
        };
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
}
