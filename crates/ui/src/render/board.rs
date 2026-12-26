//! A board: its squares, their marks, its arrow.

use std::fmt::Write as _;

use femtochess_ui_model::{BoardView, CorrectionLine, Mark};
use slint::{ModelRc, SharedString};

use super::list;
use crate::{BoardData, FixLine, SquareData, SquareMark};

/// The corrections that fit beside the board.
const CORRECTIONS: usize = 3;

impl From<&BoardView> for BoardData {
    fn from(board: &BoardView) -> BoardData {
        let figure = |figure: Option<char>| -> SharedString {
            figure.map(String::from).unwrap_or_default().into()
        };
        BoardData {
            squares: list(&board.squares, |s| SquareData {
                col: i32::from(s.col),
                row: i32::from(s.row),
                dark: s.dark,
                solid: figure(s.piece.map(|p| p.solid)),
                outline: figure(s.piece.and_then(|p| p.outline)),
                white: s.piece.is_some_and(|p| p.white),
                ghost: s.piece.is_some_and(|p| p.ghost),
                mark: match s.mark {
                    Mark::None => SquareMark::None,
                    Mark::Last => SquareMark::Last,
                    Mark::Target => SquareMark::Target,
                    Mark::Wrong => SquareMark::Wrong,
                },
            }),
            has_arrow: board.arrow.is_some(),
            arrow: board.arrow.map(arrow_path).unwrap_or_default(),
        }
    }
}

/// The first corrections, as many as fit.
pub(super) fn fixes(corrections: &[CorrectionLine]) -> ModelRc<FixLine> {
    let first = corrections.get(..CORRECTIONS).unwrap_or(corrections);
    list(first, |c| FixLine {
        verb: c.verb.as_str().into(),
        target: c.target.as_str().into(),
    })
}

/// A filled arrow from one square centre to another, as SVG path commands in square units.
fn arrow_path(((x1, y1), (x2, y2)): ((f32, f32), (f32, f32))) -> SharedString {
    let (dx, dy) = (x2 - x1, y2 - y1);
    let len = dx.hypot(dy).max(f32::EPSILON);
    let (ux, uy) = (dx / len, dy / len);
    let (nx, ny) = (-uy, ux);
    let (shaft, head_half, head_len) = (0.12, 0.30, 0.42);
    let (sx, sy) = (x1 + ux * 0.2, y1 + uy * 0.2);
    let (ex, ey) = (x2 - ux * 0.12, y2 - uy * 0.12);
    let (bx, by) = (ex - ux * head_len, ey - uy * head_len);
    let points = [
        (sx + nx * shaft, sy + ny * shaft),
        (bx + nx * shaft, by + ny * shaft),
        (bx + nx * head_half, by + ny * head_half),
        (ex, ey),
        (bx - nx * head_half, by - ny * head_half),
        (bx - nx * shaft, by - ny * shaft),
        (sx - nx * shaft, sy - ny * shaft),
    ];
    let mut path = String::new();
    for (i, (x, y)) in points.iter().enumerate() {
        // Writing to a string cannot fail.
        let _ = write!(path, "{} {x:.3} {y:.3} ", if i == 0 { "M" } else { "L" });
    }
    path.push('Z');
    path.into()
}
