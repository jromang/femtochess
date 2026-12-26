//! How the puzzles of a file follow one another: the pieces to handle between two, and what is
//! read for each (`cargo run -p femtochess-puzzles --example picks -- FILE`).

use std::cell::Cell;
use std::io::{Read, Seek, SeekFrom};
use std::rc::Rc;

use femtochess_puzzles::{Puzzles, THEMES, Wanted, handled};
use femtochess_random::Xorshift64;
use shakmaty::{Board, Position};

/// A file that counts what is read of it.
struct Counting(std::fs::File, Rc<Cell<usize>>);

impl Read for Counting {
    fn read(&mut self, into: &mut [u8]) -> std::io::Result<usize> {
        let n = self.0.read(into)?;
        self.1.set(self.1.get() + n);
        Ok(n)
    }
}

impl Seek for Counting {
    fn seek(&mut self, to: SeekFrom) -> std::io::Result<u64> {
        self.0.seek(to)
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path = std::env::args().nth(1).ok_or("a file of puzzles")?;
    let read = Rc::new(Cell::new(0));
    let mut puzzles = Puzzles::open(Counting(std::fs::File::open(path)?, read.clone()))?;
    println!(
        "{} puzzles, {} bytes read to open",
        puzzles.len(),
        read.get()
    );
    let all = std::iter::once(None).chain((0..THEMES.len()).map(Some));
    for theme in all {
        let name = theme.map_or("all", |i| THEMES[i]);
        print!("{name:18}");
        for (rating, pieces) in [(800, None), (1500, None), (2200, None), (1500, Some(10))] {
            let wanted = Wanted {
                rating,
                themes: theme.map_or(0, |i| 1 << i),
                pieces,
            };
            let (mut board, mut random) = (Board::new(), Xorshift64::new(7));
            let mut done: Vec<String> = Vec::new();
            let (mut hands, mut most, mut off) = (0, 0, 0);
            for i in 0..21 {
                read.set(0);
                let seen = |id: &[u8]| done.iter().any(|d| d.as_bytes() == id);
                let Some(puzzle) = puzzles.pick(&wanted, &board, &seen, &mut random)? else {
                    break;
                };
                most = most.max(read.get());
                let mut position = puzzle.start.clone();
                position.play_unchecked(puzzle.moves[0]);
                if i > 0 {
                    hands += handled(&board, position.board());
                    off += u32::from(puzzle.rating.abs_diff(rating));
                }
                for &m in &puzzle.moves[1..] {
                    position.play_unchecked(m);
                }
                board = position.board().clone();
                done.push(puzzle.id);
            }
            match done.len() {
                21 => print!(
                    " | {:4.1} pieces {:3} KB ±{:3}",
                    f64::from(hands) / 20.0,
                    most / 1024,
                    off / 20
                ),
                n => print!(" | {n} found, {:4} KB      ", most.max(read.get()) / 1024),
            }
        }
        println!();
    }
    Ok(())
}
