//! The texts of the game on the board: its moves, its end, a position set up, a phone app, Gaia
//! watching.

use femtochess_core::books::BookShare;
use femtochess_core::game::GameEnd;
use femtochess_core::session::{Failure, Note};
use femtochess_core::shakmaty::{CastlingSide, Chess, Color, Move, Position, Role};

use super::{Arg, Language, message, new_game};

// The game's other actions (#214).
texts! {
    /// The button that makes the opponent play at once.
    move_now = "move-now";
    switch_sides = "switch-sides";
    /// The button that undoes the change just made.
    switch_back = "switch-back";
    /// Beside the opponent's first move after it.
    now_white = "now-white";
    now_black = "now-black";
    /// Under "Set up a position" in the menu.
    set_up_detail = "set-up-detail";
}

/// The opponent takes White, the player Black.
pub fn takes_white(lang: Language, opponent: &str) -> String {
    message!(lang, "takes-white", who = opponent)
}

/// The opponent takes Black, the player White.
pub fn takes_black(lang: Language, opponent: &str) -> String {
    message!(lang, "takes-black", who = opponent)
}

/// In the saved game, where the sides changed.
pub fn sides_switched(lang: Language, player: Color) -> String {
    match player {
        Color::White => message!(lang, "sides-switched-white"),
        Color::Black => message!(lang, "sides-switched-black"),
    }
}

// The set-up screen, and a game a power cut interrupted.
texts! {
    set_up_title = "set-up-title";
    set_up_hint = "set-up-hint";
    board_disconnected = "board-disconnected";
    /// The set-up screen while the link to the board is lost.
    board_lost_set_up = "board-lost-set-up";
    /// A game a power cut interrupted, offered when the board is switched on again.
    interrupted_title = "interrupted-title";
    interrupted_hint = "interrupted-hint";
    resume = "resume";
    /// The button that opens the position setup.
    set_up_a_position_button = "set-up-a-position-button";
}

/// The interrupted game: its move and the player's side.
pub fn interrupted_detail(lang: Language, move_number: u32, human: Color) -> String {
    let side = match human {
        Color::White => "white",
        Color::Black => "black",
    };
    message!(lang, "interrupted-detail", move = move_number, side = side)
}

// The game.
texts! {
    to_move = "to-move";
    you_play_white = "you-play-white";
    you_play_black = "you-play-black";
    /// The link to the board is lost: in a local game, the clock waits for it.
    board_lost = "board-lost";
    /// The link to the board is lost in an online game: the server's clock runs.
    board_lost_online = "board-lost-online";
    clocks_paused = "clocks-paused";
    undo_my_move = "undo-my-move";
    fix_the_board = "fix-the-board";
    put = "put";
    clear = "clear";
    /// Under the board to fix.
    fix_the_board_hint = "fix-the-board-hint";
}

/// The player's last move: "You played · move 12".
pub fn you_played(lang: Language, move_number: u32) -> String {
    message!(lang, "you-played", move = move_number)
}

/// The opponent's last move: "Maia 1500 played · move 12".
pub fn played(lang: Language, who: &str, move_number: u32) -> String {
    message!(lang, "played", who = who, move = move_number)
}

pub fn plays(lang: Language, who: &str) -> String {
    message!(lang, "plays", who = who)
}

pub fn thinking(lang: Language, who: &str) -> String {
    message!(lang, "thinking", who = who)
}

/// The machine goes through a game that it did not play so far.
pub fn taking_up(lang: Language, who: &str) -> String {
    message!(lang, "engine-taking-up", who = who)
}

/// Why the game waits for its engine.
pub fn engine_lost(lang: Language, who: &str, why: Failure) -> String {
    match why {
        Failure::NoAnswer => message!(lang, "engine-lost", who = who),
        Failure::OtherGame => message!(lang, "engine-other-game", who = who),
    }
}

pub fn note(lang: Language, note: Note) -> String {
    match note {
        Note::NewGame => new_game(lang),
        Note::TakenBack(n) => message!(lang, "note-taken-back", count = Arg::Count(n as u64)),
        Note::OtherMoveAccepted => message!(lang, "note-other-move-accepted"),
        Note::BoardFixed => message!(lang, "note-board-fixed"),
        Note::BoardBack => message!(lang, "note-board-back"),
        Note::GameResumed => message!(lang, "note-game-resumed"),
    }
}

pub fn game_end(lang: Language, end: GameEnd, human: Color) -> String {
    let outcome = match end.winner() {
        None => message!(lang, "outcome-draw"),
        Some(winner) if winner == human => message!(lang, "outcome-you-win"),
        Some(_) => message!(lang, "outcome-you-lose"),
    };
    let reason = match end {
        GameEnd::Checkmate { .. } => message!(lang, "game-end-checkmate"),
        GameEnd::Stalemate => message!(lang, "game-end-stalemate"),
        GameEnd::InsufficientMaterial => message!(lang, "game-end-insufficient-material"),
        GameEnd::Timeout { .. } => message!(lang, "game-end-timeout"),
        GameEnd::Resignation { .. } => message!(lang, "game-end-resignation"),
        GameEnd::Draw => return message!(lang, "game-end-draw"),
        GameEnd::Abandoned { .. } => message!(lang, "game-end-abandoned"),
        GameEnd::Aborted => return message!(lang, "game-end-aborted"),
    };
    format!("{reason} · {outcome}")
}

/// A piece's name: "Knight".
fn piece(lang: Language, role: Role) -> String {
    match role {
        Role::Pawn => message!(lang, "piece-pawn"),
        Role::Knight => message!(lang, "piece-knight"),
        Role::Bishop => message!(lang, "piece-bishop"),
        Role::Rook => message!(lang, "piece-rook"),
        Role::Queen => message!(lang, "piece-queen"),
        Role::King => message!(lang, "piece-king"),
    }
}

/// The move as said aloud: "Knight f6", "d takes e5", "Castles kingside", ", check".
pub fn spoken(lang: Language, before: &Chess, m: Move) -> String {
    let mut text = match m {
        Move::Castle { .. } => match m.castling_side() {
            Some(CastlingSide::KingSide) => message!(lang, "spoken-castles-kingside"),
            _ => message!(lang, "spoken-castles-queenside"),
        },
        _ => {
            let square = m.to().to_string();
            match (m.role(), m.is_capture(), m.from()) {
                (Role::Pawn, true, Some(from)) => {
                    let file = from.file().to_string();
                    message!(lang, "spoken-pawn-takes", file = &file, square = &square)
                }
                (Role::Pawn, false, _) => square,
                (role, true, _) => {
                    let piece = piece(lang, role);
                    message!(lang, "spoken-piece-takes", piece = &piece, square = &square)
                }
                (role, false, _) => {
                    let piece = piece(lang, role);
                    message!(lang, "spoken-piece-moves", piece = &piece, square = &square)
                }
            }
        }
    };
    if let Some(role) = m.promotion() {
        let key = match role {
            Role::Queen => "queen",
            Role::Rook => "rook",
            Role::Bishop => "bishop",
            _ => "knight",
        };
        text.push_str(&message!(lang, "spoken-promotes", piece = key));
    }
    let mut after = before.clone();
    after.play_unchecked(m);
    if after.is_checkmate() {
        text.push_str(&message!(lang, "spoken-checkmate"));
    } else if after.is_check() {
        text.push_str(&message!(lang, "spoken-check"));
    }
    text
}

// Position setup.
texts! {
    set_up_position = "set-up-position";
    to_move_label = "to-move-label";
    castling = "castling";
    flip = "flip";
    setup_hint = "setup-hint";
}

/// What is wrong with a position, for the setup screen.
pub fn position_error(
    lang: Language,
    kinds: femtochess_core::shakmaty::PositionErrorKinds,
) -> String {
    use femtochess_core::shakmaty::PositionErrorKinds as K;
    if kinds.contains(K::EMPTY_BOARD) {
        message!(lang, "position-empty-board")
    } else if kinds.contains(K::MISSING_KING) {
        message!(lang, "position-missing-king")
    } else if kinds.contains(K::TOO_MANY_KINGS) {
        message!(lang, "position-too-many-kings")
    } else if kinds.contains(K::PAWNS_ON_BACKRANK) {
        message!(lang, "position-pawns-on-backrank")
    } else if kinds.contains(K::OPPOSITE_CHECK) {
        message!(lang, "position-opposite-check")
    } else if kinds.contains(K::IMPOSSIBLE_CHECK) {
        message!(lang, "position-impossible-check")
    } else if kinds.contains(K::TOO_MUCH_MATERIAL) {
        message!(lang, "position-too-much-material")
    } else {
        message!(lang, "position-illegal")
    }
}

// A phone app on the board.
texts! {
    phone_app = "phone-app";
    /// The app's state, under its title.
    phone_app_connected = "phone-app-connected";
    app_asks = "app-asks";
    phone_hint = "phone-hint";
    phone_lights = "phone-lights";
}

// Gaia watching, and the hint.
texts! {
    hint = "hint";
    analysis = "analysis";
    /// Back to a game against the engine, from a mode where Gaia watches.
    play = "play";
    mode = "mode";
    best_move = "best-move";
    white_to_move = "white-to-move";
    black_to_move = "black-to-move";
    thinking_short = "thinking-short";
    lichess_cloud = "lichess-cloud";
    /// The opening tree's section of the analysis: "Players 1400–1599 · 1 234 games".
    players = "players";
}

/// "Hint: ♘f3".
pub fn hint_move(lang: Language, san: &str) -> String {
    message!(lang, "hint-move", move = san)
}

/// Gaia's search, after its name: "depth 22".
pub fn depth_value(lang: Language, depth: u32) -> String {
    message!(lang, "depth-value", depth = depth)
}

/// "12 345 games".
pub fn games(lang: Language, games: u64) -> String {
    message!(lang, "games", count = Arg::Count(games))
}

/// A share, in percent and rounded: "38%".
pub fn percent(lang: Language, percent: f32) -> String {
    percent_of(lang, f64::from(percent), 0)
}

/// Keep the book's name beside the percentage to distinguish it from the tutor's figures.
pub fn book_move(lang: Language, share: BookShare) -> String {
    let book = message!(lang, "key-book");
    match share {
        BookShare::Unweighted => book,
        BookShare::Percent(value) => {
            format!("{book} {}", percent(lang, f32::from(value.percent())))
        }
    }
}

/// The same, with `places` decimals.
pub fn percent_of(lang: Language, percent: f64, places: usize) -> String {
    message!(lang, "percent", percent = Arg::Decimal(percent, places))
}
