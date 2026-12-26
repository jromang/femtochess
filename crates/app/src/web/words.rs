//! The application's values in the words of the Web API, and back.

use femtochess_core::preferences::{ColorChoice, Opponent, SoundLevel, Speak, TutorLevel};
use femtochess_web::api::{self, Engine, Sound, Talk, Tutor};

pub(crate) fn engine(opponent: Opponent) -> Engine {
    match opponent {
        Opponent::HumanLike => Engine::HumanLike,
        Opponent::Strong => Engine::Strong,
        Opponent::Vintage => Engine::Vintage,
    }
}

pub(crate) fn opponent(engine: Engine) -> Opponent {
    match engine {
        Engine::HumanLike => Opponent::HumanLike,
        Engine::Strong => Opponent::Strong,
        Engine::Vintage => Opponent::Vintage,
    }
}

pub(crate) fn color(choice: ColorChoice) -> api::ColorChoice {
    match choice {
        ColorChoice::White => api::ColorChoice::White,
        ColorChoice::Black => api::ColorChoice::Black,
        ColorChoice::Random => api::ColorChoice::Random,
    }
}

pub(crate) fn color_choice(color: api::ColorChoice) -> ColorChoice {
    match color {
        api::ColorChoice::White => ColorChoice::White,
        api::ColorChoice::Black => ColorChoice::Black,
        api::ColorChoice::Random => ColorChoice::Random,
    }
}

pub(crate) fn tutor(level: TutorLevel) -> Tutor {
    match level {
        TutorLevel::Off => Tutor::Off,
        TutorLevel::Mistakes => Tutor::Mistakes,
        TutorLevel::Players => Tutor::Players,
    }
}

pub(crate) fn tutor_level(tutor: Tutor) -> TutorLevel {
    match tutor {
        Tutor::Off => TutorLevel::Off,
        Tutor::Mistakes => TutorLevel::Mistakes,
        Tutor::Players => TutorLevel::Players,
    }
}

pub(crate) fn sound(level: SoundLevel) -> Sound {
    match level {
        SoundLevel::Off => Sound::Off,
        SoundLevel::Essential => Sound::Essential,
        SoundLevel::All => Sound::All,
    }
}

pub(crate) fn sound_level(sound: Sound) -> SoundLevel {
    match sound {
        Sound::Off => SoundLevel::Off,
        Sound::Essential => SoundLevel::Essential,
        Sound::All => SoundLevel::All,
    }
}

pub(crate) fn talk(speak: Speak) -> Talk {
    match speak {
        Speak::Opponent => Talk::Opponent,
        Speak::Both => Talk::Both,
    }
}

pub(crate) fn speak(talk: Talk) -> Speak {
    match talk {
        Talk::Opponent => Speak::Opponent,
        Talk::Both => Speak::Both,
    }
}
