//! The English texts of the screens, in one place until the translation files exist.

use femtochess_core::game::GameEnd;
use femtochess_core::session::Note;
use femtochess_core::shakmaty::{CastlingSide, Chess, Color, Move, Position, Role};

pub const YOU: &str = "You";
pub const TO_MOVE: &str = "to move";
pub const NEW_GAME: &str = "New game";
pub const HUMAN_LIKE: &str = "Human-like";
pub const STRONG: &str = "Strong";
pub const VINTAGE: &str = "Vintage";
pub const ELO: &str = "Elo";
pub const WHITE: &str = "White";
pub const BLACK: &str = "Black";
pub const RANDOM: &str = "Random";
pub const CLOCK: &str = "Clock";
pub const START: &str = "Start";
pub const SET_UP_POSITION: &str = "Set up a position";
pub const TO_MOVE_LABEL: &str = "To move";
pub const CASTLING: &str = "Castling";
pub const FLIP: &str = "Flip board";
pub const SETUP_HINT: &str = "Place the pieces on the board.";
pub const PHONE_APP: &str = "Phone app";
pub const CONNECTED: &str = "Connected";
pub const APP_ASKS: &str = "The app asks";
pub const PHONE_HINT: &str = "Play on the board: the app follows.";
pub const PHONE_LIGHTS: &str = "The board's lights, drawn here.";
pub const LICHESS: &str = "Lichess";
pub const SIGNED_IN: &str = "Signed in";
pub const SCAN: &str = "Scan with your phone";
pub const SCAN_HINT: &str = "Then tap Authorize on Lichess. Same Wi-Fi as the board.";
pub const CHECKING: &str = "Connecting to Lichess…";
pub const NOT_SIGNED_IN: &str = "Not signed in";
pub const SIGN_IN: &str = "Sign in";
pub const SIGN_OUT: &str = "Sign out";
pub const TRY_AGAIN: &str = "Try again";
pub const CANNOT_SIGN_IN: &str = "Could not sign in";
pub const READY_ONLINE: &str = "This board can play on Lichess.";

/// Why signing in to Lichess failed.
pub fn failure(why: &crate::Failure) -> String {
    match why {
        crate::Failure::Denied => "Access was refused on Lichess.".to_string(),
        crate::Failure::NoNetwork => "The board is not on a network.".to_string(),
        crate::Failure::Unreachable => "Lichess cannot be reached.".to_string(),
        crate::Failure::Other(detail) => detail.clone(),
    }
}

/// The board's sign-in page, for a computer: "On a computer: 192.168.1.20:8645".
pub fn or_open(address: &str) -> String {
    let short = address.trim_start_matches("http://").trim_end_matches('/');
    format!("On a computer: {short}")
}

/// What is wrong with a position, for the setup screen.
pub fn position_error(kinds: femtochess_core::shakmaty::PositionErrorKinds) -> String {
    use femtochess_core::shakmaty::PositionErrorKinds as K;
    let text = if kinds.contains(K::EMPTY_BOARD) {
        "The board is empty"
    } else if kinds.contains(K::MISSING_KING) {
        "A king is missing"
    } else if kinds.contains(K::TOO_MANY_KINGS) {
        "Too many kings"
    } else if kinds.contains(K::PAWNS_ON_BACKRANK) {
        "A pawn is on the first or last rank"
    } else if kinds.contains(K::OPPOSITE_CHECK) {
        "The side not to move is in check"
    } else if kinds.contains(K::IMPOSSIBLE_CHECK) {
        "This check cannot happen"
    } else if kinds.contains(K::TOO_MUCH_MATERIAL) {
        "Too many pieces"
    } else {
        "This position is not legal"
    };
    text.to_string()
}
pub const YOU_PLAY_WHITE: &str = "You play White";
pub const YOU_PLAY_BLACK: &str = "You play Black";
pub const CLOCKS_PAUSED: &str = "Clocks paused";
pub const FIX_THE_BOARD: &str = "Fix the board";
pub const PUT: &str = "Put";
pub const CLEAR: &str = "Clear";
pub const SET_UP_TITLE: &str = "Set up the pieces";
pub const SET_UP_HINT: &str = "Start position: you play White.\nTurned round: you play Black.";

pub fn played(who: &str, move_number: u32) -> String {
    format!("{who} played · move {move_number}")
}

pub fn plays(who: &str) -> String {
    format!("{who} plays")
}

pub fn thinking(who: &str) -> String {
    format!("{who} is thinking…")
}

pub fn note(note: Note) -> String {
    match note {
        Note::NewGame => NEW_GAME.to_string(),
        Note::TakenBack(1) => "One move taken back".to_string(),
        Note::TakenBack(n) => format!("{n} moves taken back"),
        Note::OtherMoveAccepted => "Your move for the engine was kept".to_string(),
        Note::BoardFixed => "Board OK".to_string(),
    }
}

pub fn game_end(end: GameEnd, human: Color) -> String {
    let outcome = match end.winner() {
        None => "draw",
        Some(winner) if winner == human => "you win",
        Some(_) => "you lose",
    };
    let reason = match end {
        GameEnd::Checkmate { .. } => "Checkmate",
        GameEnd::Stalemate => "Stalemate",
        GameEnd::InsufficientMaterial => "Insufficient material",
        GameEnd::Timeout { .. } => "Time",
    };
    format!("{reason} · {outcome}")
}

fn role_name(role: Role) -> &'static str {
    match role {
        Role::Pawn => "Pawn",
        Role::Knight => "Knight",
        Role::Bishop => "Bishop",
        Role::Rook => "Rook",
        Role::Queen => "Queen",
        Role::King => "King",
    }
}

/// The move as said aloud: "Knight f6", "d takes e5", "Castles kingside", ", check".
pub fn spoken(before: &Chess, m: Move) -> String {
    let mut text = match m {
        Move::Castle { .. } => match m.castling_side() {
            Some(CastlingSide::KingSide) => "Castles kingside".to_string(),
            _ => "Castles queenside".to_string(),
        },
        _ => {
            let to = m.to();
            match (m.role(), m.is_capture(), m.from()) {
                (Role::Pawn, true, Some(from)) => format!("{} takes {to}", from.file()),
                (Role::Pawn, false, _) => to.to_string(),
                (role, true, _) => format!("{} takes {to}", role_name(role)),
                (role, false, _) => format!("{} {to}", role_name(role)),
            }
        }
    };
    if let Some(role) = m.promotion() {
        text.push_str(&format!(", promotes to {}", role_name(role).to_lowercase()));
    }
    let mut after = before.clone();
    after.play_unchecked(m);
    if after.is_checkmate() {
        text.push_str(", checkmate");
    } else if after.is_check() {
        text.push_str(", check");
    }
    text
}
