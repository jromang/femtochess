//! All that may be said at a given time, in the words of a language: the legal moves of a
//! position, each in all the ways to say it, and the orders.
//!
//! "Knight f3", or "knight foxtrot 3" with a radio word for the letter; "bishop takes b4", or
//! "bishop b4"; "d4" for a pawn. Two knights that go to the same square are told apart by their
//! file or their rank, "knight g f3", but "knight f3" is understood too: it means both, and
//! [`crate::Recogniser`] then asks which.

use std::ops::Range;

use shakmaty::{CastlingSide, Chess, File, Move, MoveList, Position, Rank, Role, Square};

use crate::network::Error;
use crate::words::Lines;

/// An order, or a question to the device.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Order {
    Yes,
    No,
    Hint,
    TakeBack,
    MoveNow,
    Repeat,
    Draw,
    Resign,
    Cancel,
    TimeLeft,
    WhereIsTheQueen,
    LastMove,
}

impl Order {
    pub const ALL: [Order; 12] = [
        Order::Yes,
        Order::No,
        Order::Hint,
        Order::TakeBack,
        Order::MoveNow,
        Order::Repeat,
        Order::Draw,
        Order::Resign,
        Order::Cancel,
        Order::TimeLeft,
        Order::WhereIsTheQueen,
        Order::LastMove,
    ];

    /// The ways to say it, by their places among the commands of the lines.
    pub(crate) fn commands(self) -> &'static [usize] {
        match self {
            Order::Yes => &[5],
            Order::No => &[6],
            Order::Hint => &[7, 18],
            Order::TakeBack => &[8, 19],
            Order::MoveNow => &[9],
            Order::Repeat => &[10],
            Order::Draw => &[11],
            Order::Resign => &[12],
            Order::Cancel => &[13],
            Order::TimeLeft => &[14],
            Order::WhereIsTheQueen => &[15],
            Order::LastMove => &[16],
        }
    }
}

/// What a phrase means.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Meaning {
    Move(Move),
    Order(Order),
}

/// What is listened for.
#[derive(Clone, Debug, PartialEq)]
pub enum Question {
    /// The player's turn: a move of the position, or one of the orders.
    Turn(Chess, Vec<Order>),
    /// One of the orders: it is not the player's turn, or the pieces of an e-board say the moves.
    Orders(Vec<Order>),
    /// Which of these two moves of the position, or neither ([`Order::No`]).
    Which(Chess, [Move; 2]),
}

/// What tells two moves apart, at once: their pieces, else the square they go to, else the one
/// they come from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Difference {
    Pieces([Role; 2]),
    Files([File; 2]),
    Ranks([Rank; 2]),
    /// Nothing that one word says: a castling, a promotion.
    Other,
}

impl Difference {
    pub fn between([a, b]: [Move; 2]) -> Difference {
        if a.is_castle() || b.is_castle() {
            return Difference::Other;
        }
        if a.role() != b.role() {
            return Difference::Pieces([a.role(), b.role()]);
        }
        let places = if a.to() == b.to() {
            a.from().zip(b.from())
        } else {
            Some((a.to(), b.to()))
        };
        match places {
            Some((a, b)) if a.file() != b.file() => Difference::Files([a.file(), b.file()]),
            Some((a, b)) if a.rank() != b.rank() => Difference::Ranks([a.rank(), b.rank()]),
            _ => Difference::Other,
        }
    }
}

/// A phrase as the network's tokens, and what it means.
#[derive(Clone, Debug, PartialEq)]
pub struct Phrase {
    pub(crate) tokens: Vec<u8>,
    pub meaning: Meaning,
}

/// A word: its token.
type Word = u8;

/// The words of a language, as the tokens of its network.
#[derive(Debug)]
pub(crate) struct Vocabulary {
    /// In the order of the lines: king, queen, rook, bishop, knight, pawn.
    pieces: Vec<Vec<Word>>,
    letters: Vec<Vec<Word>>,
    radio: Vec<Vec<Word>>,
    digits: Vec<Vec<Word>>,
    takes: Vec<Word>,
    check: Vec<Word>,
    short: Vec<Word>,
    long: Vec<Word>,
    /// Between the square and the new piece: "promotes to".
    becomes: Vec<Word>,
    orders: Vec<(Order, Vec<Word>)>,
    /// How each token is written: "König", "Alpha".
    written: Vec<String>,
}

impl Vocabulary {
    /// The words of `lines` among the `tokens` of a network.
    pub(crate) fn new(lines: &Lines, tokens: &[String]) -> Result<Vocabulary, Error> {
        let find = |text: &str| -> Result<Vec<Word>, Error> {
            let place = |word: String| {
                let at = tokens.iter().position(|token| *token == word);
                at.and_then(|at| Word::try_from(at).ok())
                    .filter(|&token| token != 0)
                    .ok_or(Error::Word(word))
            };
            lines.split(text).into_iter().map(place).collect()
        };
        let words = |places: Range<usize>| -> Result<Vec<Vec<Word>>, Error> {
            let words = lines.words.get(places).unwrap_or_default();
            words.iter().map(|word| find(word)).collect()
        };
        let command = |at: usize| find(lines.commands.get(at).map_or("", String::as_str));
        let mut orders = Vec::new();
        for order in Order::ALL {
            for &at in order.commands() {
                orders.push((order, command(at)?));
            }
        }
        // "e8, promotes to queen": without its square nor its piece.
        let promotion = command(2)?;
        let becomes = promotion.get(2..promotion.len().saturating_sub(1));
        let mut written = tokens.to_vec();
        for word in &lines.words {
            if let [token] = find(word)?[..]
                && word.parse::<u8>().is_err()
            {
                written[usize::from(token)].clone_from(word);
            }
        }
        Ok(Vocabulary {
            pieces: words(0..6)?,
            letters: words(6..14)?,
            radio: words(14..22)?,
            digits: words(22..30)?,
            takes: words(30..31)?.concat(),
            check: words(31..32)?.concat(),
            short: command(0)?,
            long: command(1)?,
            becomes: becomes.unwrap_or_default().to_vec(),
            orders,
            written,
        })
    }

    /// The phrase as it is written: "knight Foxtrot 3", "knight f3".
    pub(crate) fn write(&self, tokens: &[Word]) -> String {
        let mut out = String::new();
        let mut letter = false;
        for &token in tokens {
            let digit = self.digits.concat().contains(&token);
            if !(out.is_empty() || digit && letter) {
                out.push(' ');
            }
            letter = self.letters.concat().contains(&token);
            out.push_str(&self.written[usize::from(token)]);
        }
        out
    }

    /// All that answers `question`.
    pub(crate) fn phrases(&self, question: &Question) -> Vec<Phrase> {
        match question {
            Question::Turn(position, orders) => {
                let mut phrases = self.moves(position, &position.legal_moves());
                phrases.extend(self.orders(orders));
                phrases
            }
            Question::Orders(orders) => self.orders(orders).collect(),
            Question::Which(position, moves) => {
                let mut phrases = self.moves(position, moves);
                phrases.extend(self.differences(*moves));
                phrases.extend(self.orders(&[Order::No, Order::Cancel]));
                phrases
            }
        }
    }

    fn orders<'a>(&'a self, among: &'a [Order]) -> impl Iterator<Item = Phrase> + 'a {
        let asked = self
            .orders
            .iter()
            .filter(|(order, _)| among.contains(order));
        asked.map(|(order, tokens)| Phrase {
            tokens: tokens.clone(),
            meaning: Meaning::Order(*order),
        })
    }

    fn moves(&self, position: &Chess, moves: &[Move]) -> Vec<Phrase> {
        let legal = position.legal_moves();
        let mut phrases = Vec::new();
        for &m in moves {
            let mut after = position.clone();
            after.play_unchecked(m);
            for mut tokens in self.ways(m, &legal) {
                let meaning = Meaning::Move(m);
                phrases.push(Phrase {
                    tokens: tokens.clone(),
                    meaning,
                });
                if after.is_check() {
                    tokens.extend(&self.check);
                    phrases.push(Phrase { tokens, meaning });
                }
            }
        }
        phrases
    }

    /// The ways to say a move.
    fn ways(&self, m: Move, legal: &MoveList) -> Vec<Vec<Word>> {
        let (Some(from), Some(to)) = (m.from(), said_to(m)) else {
            return vec![match m.castling_side() {
                Some(CastlingSide::QueenSide) => self.long.clone(),
                _ => self.short.clone(),
            }];
        };
        let piece = &self.pieces[piece(m.role())];
        let mut ways = Vec::new();
        for files in [&self.letters, &self.radio] {
            let file = |file: File| &files[usize::from(file)];
            let to = [&file(to.file())[..], &self.digits[usize::from(to.rank())]].concat();
            let mut who = vec![piece.clone()];
            if m.role() == Role::Pawn {
                if m.is_capture() {
                    ways.push([&file(from.file())[..], &self.takes, &to].concat());
                }
                ways.push(to.clone());
            } else {
                who.extend(self.origins(m, legal).map(|origin| {
                    let origin = match origin {
                        Origin::File => file(from.file()),
                        Origin::Rank => &self.digits[usize::from(from.rank())],
                    };
                    [&piece[..], origin].concat()
                }));
            }
            for who in who {
                if m.is_capture() {
                    ways.push([&who[..], &self.takes, &to].concat());
                }
                ways.push([who, to.clone()].concat());
            }
        }
        match m.promotion() {
            None => ways,
            Some(role) => self.promoted(ways, role),
        }
    }

    /// The ways to say a promotion: a new piece that is not said is a queen.
    fn promoted(&self, ways: Vec<Vec<Word>>, role: Role) -> Vec<Vec<Word>> {
        let new = &self.pieces[piece(role)];
        let mut said = Vec::new();
        for way in ways {
            said.push([&way[..], &self.becomes, new].concat());
            said.push([&way[..], new].concat());
            if role == Role::Queen {
                said.push(way);
            }
        }
        said
    }

    /// What tells a piece from the others of its kind that go to the same square, if there are any.
    fn origins(&self, m: Move, legal: &MoveList) -> impl Iterator<Item = Origin> + use<> {
        let alike = legal.iter().any(|other| {
            other.role() == m.role() && other.to() == m.to() && other.from() != m.from()
        });
        let origins = if alike {
            &[Origin::File, Origin::Rank][..]
        } else {
            &[]
        };
        origins.iter().copied()
    }

    /// What is enough to tell one move from the other once they were asked about: "Bravo".
    fn differences(&self, moves: [Move; 2]) -> Vec<Phrase> {
        let words: Vec<[&Vec<Word>; 2]> = match Difference::between(moves) {
            Difference::Pieces(roles) => vec![roles.map(|role| &self.pieces[piece(role)])],
            Difference::Files(files) => [&self.letters, &self.radio]
                .map(|names| files.map(|file| &names[usize::from(file)]))
                .to_vec(),
            Difference::Ranks(ranks) => vec![ranks.map(|rank| &self.digits[usize::from(rank)])],
            Difference::Other => Vec::new(),
        };
        let phrases = words.into_iter().flat_map(|words| {
            moves.into_iter().zip(words).map(|(m, word)| Phrase {
                tokens: word.clone(),
                meaning: Meaning::Move(m),
            })
        });
        phrases.collect()
    }
}

#[derive(Clone, Copy)]
enum Origin {
    File,
    Rank,
}

/// The square a move is said to go to: none when it castles.
fn said_to(m: Move) -> Option<Square> {
    (!m.is_castle()).then(|| m.to())
}

/// Its place in the lines.
pub(crate) fn piece(role: Role) -> usize {
    match role {
        Role::King => 0,
        Role::Queen => 1,
        Role::Rook => 2,
        Role::Bishop => 3,
        Role::Knight => 4,
        Role::Pawn => 5,
    }
}
