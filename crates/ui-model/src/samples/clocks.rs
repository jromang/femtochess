use super::{Command, Language, Table, at};

pub(super) fn custom(language: Language) -> Table {
    at(
        language,
        [
            Command::OpenNewGame,
            Command::OpenClock,
            Command::OpenCustom,
        ],
    )
}

pub(super) fn odds(language: Language) -> Table {
    let mut table = custom(language);
    table.touch(std::iter::repeat_n(Command::CustomUp, 5));
    table.touch([Command::CustomField(2)]);
    table.touch(std::iter::repeat_n(Command::CustomDown, 19));
    table
}

pub(super) fn tournament(language: Language) -> Table {
    at(
        language,
        [
            Command::OpenNewGame,
            Command::OpenClock,
            Command::ClockMode(1),
            Command::OpenCustom,
            Command::CustomField(4),
            Command::CustomDown,
        ],
    )
}

pub(super) fn setup(language: Language) -> Table {
    let mut table = tournament(language);
    table.touch([Command::UseCustom]);
    table
}
