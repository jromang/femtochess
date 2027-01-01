use super::{Board, Chess, Command, Language, Position, Table, after, at};

pub(super) fn line(language: Language) -> Table {
    at(
        language,
        [
            Command::OpenOpenings,
            Command::ChooseRepertoire,
            Command::PickRepertoire(0),
            Command::NextLine,
        ],
    )
}

pub(super) fn named(language: Language) -> Table {
    let mut table = line(language);
    table.show(&Board::new());
    let mut position = Chess::default();
    for uci in ["e2e4", "e7e5", "g1f3", "b8c6", "f1c4", "g8f6"] {
        position = after(&position, uci);
        table.show(position.board());
    }
    table
}
