//! The player's openings, trained on the board (#101): a repertoire read from a PGN file with its
//! variations ([`Tree`]), or an opening book; the lines asked for, one after the other
//! ([`Lines`], [`FromBook`]), as [`Exercise`]s; and what the player knows of them, kept on the
//! card ([`Progress`]).
//!
//! A line is a branch of the file up to the player's last move in it. All the moves the file has
//! for the player in a position are accepted, however the position came about: another one than
//! the line's leads to a line that has it.

use std::fmt::Debug;
use std::io::{ErrorKind, Read};
use std::ops::ControlFlow;
use std::sync::Arc;

use femtochess_random::Xorshift64;
use pgn_reader::{RawComment, RawTag, Reader, SanPlus, Skip, Visitor};
use shakmaty::fen::Fen;
use shakmaty::zobrist::Zobrist64;
use shakmaty::{CastlingMode, Chess, Color, EnPassantMode, Move, Position};

use crate::exercise::{Exercise, Script, Unread};
use crate::game::Game;
use crate::record::words;

pub use progress::{Progress, Source};

mod progress;
#[cfg(test)]
mod tests;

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
