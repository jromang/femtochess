//! The texts of the voice commands: on the game's screen, and their settings' pages. The words to
//! say are not here: they are those that are understood (`femtochess_voice_commands`).

use super::{Language, message};

texts! {
    voice_commands = "voice-commands";
    /// Their row, greyed: the card has no network of the language.
    voice_commands_missing = "voice-commands-missing";
    touch_to_speak = "touch-to-speak";
    touch_to_speak_about = "touch-to-speak-about";
    after_femto = "after-femto";
    always_listening = "always-listening";
    later = "later";
    voice_commands_off = "voice-commands-off";
    voice_commands_off_about = "voice-commands-off-about";
    what_to_say = "what-to-say";
    say_a_move = "say-a-move";
    say_letters = "say-letters";
    say_a_question = "say-a-question";
    say_an_order = "say-an-order";
    /// The microphone's button, in a game.
    touch_and_speak = "touch-and-speak";
    listening = "listening";
    not_understood = "not-understood";
    neither_move = "neither-move";
    not_what_i_said = "not-what-i-said";
    resign_sure = "resign-sure";
    resign_yes = "resign-yes";
    draw_sure = "draw-sure";
    draw_yes = "draw-yes";
    voice_no = "voice-no";
}

/// Three things that may be said.
pub fn may_say(lang: Language, one: &str, two: &str, three: &str) -> String {
    message!(lang, "may-say", one = one, two = two, three = three)
}

pub fn try_radio(lang: Language, phrase: &str) -> String {
    message!(lang, "try-radio", phrase = phrase)
}

/// "Bravo or Delta?"
pub fn which_move(lang: Language, first: &str, second: &str) -> String {
    message!(lang, "which-move", first = first, second = second)
}

/// What was understood, between quotation marks.
pub fn said_words(lang: Language, phrase: &str) -> String {
    message!(lang, "said-words", phrase = phrase)
}

pub fn yes_or_no(lang: Language, yes: &str, no: &str) -> String {
    message!(lang, "yes-or-no", yes = yes, no = no)
}

/// "You have 12:47 left".
pub fn time_left(lang: Language, clock: &str) -> String {
    message!(lang, "time-left", clock = clock)
}

/// Where the queens stand.
pub fn queens(lang: Language, yours: &str, theirs: &str) -> String {
    message!(lang, "queens", yours = yours, theirs = theirs)
}
